//! Save preprocessed scene files: prepared high-poly ray trees on disk, keyed by file contents, checked on read, oldest evicted first

use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use texturecraft_core::{fingerprint, fingerprint_words};
use texturecraft_geom::{Bvh, Mesh};

use super::BakeMesh;

/// The folder in use; None: off (the default until the app or CLI turns it on)
static FOLDER: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Start of every entry: the entry format, changed with it
const MAGIC: &[u8; 8] = b"TCPREP01";

/// Largest total size of the entries kept
const CAP_BYTES: u64 = 2 << 30;

/// A temporary file left this long by a writer that stopped is removed
const STALE_TEMPORARY: Duration = Duration::from_secs(60 * 60);

const ENTRY_EXTENSION: &str = "bvh";
const TEMPORARY_EXTENSION: &str = "tmp";

/// Keep prepared high polys in `folder` (made when first needed), or keep none (`None`)
pub fn set_prepared_cache(folder: Option<PathBuf>) {
    *FOLDER.lock().unwrap_or_else(PoisonError::into_inner) = folder;
}

/// The ray tree of `mesh` (the high polys `high` merged): from the cache when it holds one, else built and stored
pub(crate) fn bvh_for(high: &[BakeMesh], mesh: &Mesh) -> Bvh {
    let folder = FOLDER.lock().unwrap_or_else(PoisonError::into_inner).clone();
    match folder {
        Some(folder) => PreparedCache { folder, cap: CAP_BYTES }.bvh(key(high, mesh), mesh).0,
        None => Bvh::new(mesh),
    }
}

/// A prepared tree's key: the high-poly files' contents in order, the merged mesh's size and the app version
fn key(high: &[BakeMesh], mesh: &Mesh) -> u64 {
    let header = [fingerprint(env!("CARGO_PKG_VERSION").as_bytes()), high.len() as u64, mesh.positions.len() as u64, mesh.triangle_count() as u64];
    let files = high.iter().flat_map(|source| [source.fingerprint, source.bytes.len() as u64]);
    fingerprint_words(header.into_iter().chain(files))
}

struct PreparedCache {
    folder: PathBuf,
    cap: u64,
}

impl PreparedCache {
    /// The tree for `mesh` stored under `key`, or a new one stored there; true when it was read
    fn bvh(&self, key: u64, mesh: &Mesh) -> (Bvh, bool) {
        if mesh.triangle_count() == 0 {
            return (Bvh::new(mesh), false);
        }

        if let Some(bvh) = self.load(key, mesh) {
            return (bvh, true);
        }

        let bvh = Bvh::new(mesh);
        self.store(key, &bvh);
        (bvh, false)
    }

    fn entry(&self, key: u64) -> PathBuf {
        self.folder.join(format!("{key:016x}.{ENTRY_EXTENSION}"))
    }

    /// The tree stored under `key` when it is there and fits `mesh`; an entry that does not is deleted
    fn load(&self, key: u64, mesh: &Mesh) -> Option<Bvh> {
        let path = self.entry(key);
        let file = File::open(&path).ok()?;
        let read = (|| {
            let len = file.metadata()?.len();
            let mut input = BufReader::new(&file);
            let mut magic = [0; MAGIC.len()];
            input.read_exact(&mut magic)?;
            if &magic != MAGIC {
                return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "another entry format"));
            }

            Bvh::read_for(mesh, &mut input, len.saturating_sub(MAGIC.len() as u64))
        })();

        match read {
            Ok(bvh) => {
                // Mark it as just used, for the cap
                let _ = File::options().write(true).open(&path).and_then(|file| file.set_modified(SystemTime::now()));
                Some(bvh)
            }
            Err(_) => {
                drop(file);
                let _ = fs::remove_file(&path);
                None
            }
        }
    }

    /// Store `bvh` under `key` through a temporary file (a reader never sees half an entry), unless it takes over half the cap
    fn store(&self, key: u64, bvh: &Bvh) {
        let size = MAGIC.len() as u64 + bvh.stored_len();
        if size > self.cap / 2 || fs::create_dir_all(&self.folder).is_err() {
            return;
        }

        let temporary = self.folder.join(format!("{key:016x}.{}.{TEMPORARY_EXTENSION}", std::process::id()));
        let written = File::create(&temporary).and_then(|file| {
            let mut out = BufWriter::new(file);
            out.write_all(MAGIC)?;
            bvh.write_to(&mut out)?;
            out.into_inner().map_err(std::io::IntoInnerError::into_error).map(drop)
        });

        // Another process may hold the entry open (Windows): it keeps its copy
        if written.and_then(|()| fs::rename(&temporary, self.entry(key))).is_err() {
            let _ = fs::remove_file(&temporary);
        }

        self.trim();
    }

    /// Delete the least recently used entries until they fit the cap, and temporary files left behind
    fn trim(&self) {
        let Ok(listing) = fs::read_dir(&self.folder) else { return };
        let now = SystemTime::now();
        let mut entries = Vec::new();
        for item in listing.flatten() {
            let path = item.path();
            let Ok(meta) = item.metadata() else { continue };
            let used = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            match path.extension().and_then(|extension| extension.to_str()) {
                Some(ENTRY_EXTENSION) => entries.push((used, meta.len(), path)),
                Some(TEMPORARY_EXTENSION) if now.duration_since(used).is_ok_and(|age| age > STALE_TEMPORARY) => {
                    let _ = fs::remove_file(&path);
                }
                _ => {}
            }
        }

        entries.sort_by(|(used, _, path), (other_used, _, other_path)| used.cmp(other_used).then_with(|| path.cmp(other_path)));
        let mut total: u64 = entries.iter().map(|(_, len, _)| len).sum();
        for (_, len, path) in entries {
            if total <= self.cap {
                break;
            }

            if fs::remove_file(&path).is_ok() {
                total -= len;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use texturecraft_geom::glam::Vec3;
    use texturecraft_geom::primitives;

    /// The entries in `folder`
    fn entries(folder: &Path) -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = fs::read_dir(folder)
            .map(|listing| listing.flatten().map(|item| item.path()).filter(|path| path.extension().is_some_and(|e| e == ENTRY_EXTENSION)).collect())
            .unwrap_or_default();
        found.sort();
        found
    }

    fn cache(folder: &Path) -> PreparedCache {
        PreparedCache { folder: folder.join("prepared"), cap: CAP_BYTES }
    }

    #[test]
    fn a_second_prepare_of_the_same_mesh_reads_the_stored_tree() {
        let root = tempfile::tempdir().unwrap();
        let mesh = primitives::material_ball();

        let (built, first_read) = cache(root.path()).bvh(7, &mesh);
        let (read, second_read) = cache(root.path()).bvh(7, &mesh);

        assert!(!first_read && second_read);
        let origin = Vec3::new(0.3, 0.8, 6.0);
        assert_eq!(read.closest(origin, Vec3::NEG_Z, 100.0), built.closest(origin, Vec3::NEG_Z, 100.0));
    }

    #[test]
    fn changed_files_or_a_damaged_entry_prepare_again() {
        let root = tempfile::tempdir().unwrap();
        let mesh = primitives::material_ball();
        let cache = cache(root.path());
        cache.bvh(7, &mesh);

        // Other contents have another key
        assert!(!cache.bvh(8, &mesh).1);
        // An entry for another mesh, a truncated one and one of another format are deleted and rebuilt
        let mut moved = mesh.clone();
        moved.positions[0] += Vec3::splat(50.0);
        assert!(!cache.bvh(7, &moved).1);
        let entry = cache.entry(8);
        let bytes = fs::read(&entry).unwrap();
        fs::write(&entry, &bytes[..bytes.len() / 2]).unwrap();
        assert!(!cache.bvh(8, &mesh).1);
        fs::write(&entry, [b"TCPREP00".as_slice(), &bytes[MAGIC.len()..]].concat()).unwrap();
        assert!(!cache.bvh(8, &mesh).1);
        assert!(cache.bvh(8, &mesh).1, "the rebuilt entry is stored again");
    }

    #[test]
    fn the_cap_drops_the_least_recently_used_entries() {
        let root = tempfile::tempdir().unwrap();
        let mesh = primitives::material_ball();
        let entry_bytes = Bvh::new(&mesh).stored_len() + MAGIC.len() as u64;
        let cache = PreparedCache { folder: root.path().join("prepared"), cap: entry_bytes * 2 + entry_bytes / 2 };

        cache.bvh(1, &mesh);
        cache.bvh(2, &mesh);
        let old = SystemTime::now() - Duration::from_secs(600);
        for key in [1, 2] {
            File::options().write(true).open(cache.entry(key)).unwrap().set_modified(old + Duration::from_secs(key)).unwrap();
        }
        // Reading 1 makes 2 the least recently used, so storing 3 drops 2
        assert!(cache.bvh(1, &mesh).1);
        cache.bvh(3, &mesh);

        assert_eq!(entries(&cache.folder), [cache.entry(1), cache.entry(3)]);
    }

    #[test]
    fn rebuilding_the_high_polys_stores_them_only_while_the_cache_is_on() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("prepared");
        let mesh = std::sync::Arc::new(primitives::sphere(1.0, 24, 12));
        let high = BakeMesh {
            name: "high.obj".into(),
            folder: None,
            bytes: std::sync::Arc::new(vec![1, 2, 3]),
            mesh: mesh.clone(),
            base_color: Vec::new(),
            fingerprint: 0x51ce,
        };
        let mut meshes = super::super::BakeMeshes { high: vec![high.clone()], ..Default::default() };

        set_prepared_cache(None);
        meshes.rebuild().unwrap();
        assert!(!folder.exists(), "off: nothing is written");

        set_prepared_cache(Some(folder.clone()));
        meshes.rebuild().unwrap();
        set_prepared_cache(None);
        // Other tests may rebuild meanwhile, so only this mesh's entry is looked for
        let entry = PreparedCache { folder: folder.clone(), cap: CAP_BYTES }.entry(key(&[high], &mesh));
        assert!(entries(&folder).contains(&entry));
    }
}
