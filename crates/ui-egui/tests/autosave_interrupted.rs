//! After a run that did not quit normally, the app offers what it autosaved. This is a test binary of its own because
//! it points the process's data folder at a temporary one

#![cfg(not(target_arch = "wasm32"))]

use std::path::{Path, PathBuf};

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use texturecraft_engine::autosave_cmds::record_origin;
use texturecraft_engine::copy_claim::CopyClaim;
use texturecraft_engine::geom::primitives;
use texturecraft_engine::session_marker::SessionMarker;
use texturecraft_engine::{Session, execute};
use texturecraft_ui_egui::TextureCraftApp;

fn project(name: &str) -> Session {
    Session::new_project(name, primitives::cube(1.0), "builtin:cube", None, 128).unwrap()
}

/// An app that has looked for interrupted runs, as the desktop app does at startup
fn start() -> Harness<'static, TextureCraftApp> {
    start_with(Session::closed().unwrap())
}

fn start_with(session: Session) -> Harness<'static, TextureCraftApp> {
    let mut harness = build(session);
    harness.state_mut().watch_sessions();
    harness.run_steps(3);

    harness
}

fn build(session: Session) -> Harness<'static, TextureCraftApp> {
    let mut harness =
        Harness::builder().with_context_setup(texturecraft_ui_egui::framework::install_headless).build_eframe(|cc| TextureCraftApp::new(cc, session));

    // The buttons are found by their English names, whatever the system's language
    harness.state_mut().ui.prefs.language = "en".into();
    harness.step();

    harness
}

fn press(harness: &mut Harness<'_, TextureCraftApp>, name: &str) {
    harness.get_by_label(name).click();
    harness.run_steps(3);
}

fn settle_recovery(harness: &mut Harness<'_, TextureCraftApp>) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);

    while harness.state().ui.windows.unsaved.is_some() || harness.state().loading() {
        assert!(std::time::Instant::now() < deadline, "the save prompt or recovery did not finish");
        harness.step();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    harness.run_steps(3);
}

fn offers(harness: &Harness<'_, TextureCraftApp>, name: &str) -> bool {
    harness.query_by_label(&format!("Recover: {name}")).is_some()
}

/// The copy a run that ended unexpectedly left in `folder`
fn left_behind(folder: &Path, name: &str, run: &str) -> PathBuf {
    let copy = folder.join(format!("{name}-copy-0123456789abcdef.tcraft"));
    execute(&mut project(name), "file.saveCopy", &serde_json::json!({ "path": copy })).unwrap();
    record_origin(&copy, None, Some(run)).unwrap();
    copy
}

#[test]
fn an_interrupted_runs_copies_are_offered_until_answered() {
    // Use real archives and locks across windows to cover recovery through normal quit
    let data = tempfile::tempdir().unwrap();
    texturecraft_ui_egui::set_data_root(data.path().to_path_buf());
    let folder = data.path().join("autosave");

    let crashed = SessionMarker::start(&folder).unwrap();
    let kept = left_behind(&folder, "kept", crashed.id());
    let unwanted = left_behind(&folder, "unwanted", crashed.id());
    drop(crashed);
    let quit = SessionMarker::start(&folder).unwrap();
    left_behind(&folder, "quit", quit.id());
    quit.retire().unwrap();

    let mut first = start();

    assert!(offers(&first, "kept") && offers(&first, "unwanted"));
    assert!(!offers(&first, "quit"), "a run that quit normally left nothing to recover");

    first.state_mut().session.switch_to(project("active"));
    first.state_mut().ui.windows.export = true;
    first.state_mut().ui.export.ask = Some(texturecraft_ui_egui::export_templates::Ask::Delete("draft".into()));
    first.run_steps(3);

    assert!(first.state().ui.export.ask.is_some());

    let focused = first.ctx.memory(|memory| memory.focused());
    if let Some(focused) = focused {
        first.ctx.memory_mut(|memory| memory.surrender_focus(focused));
    }

    first.key_press(egui::Key::Escape);
    first.run_steps(3);

    assert!(offers(&first, "kept"), "the recovery dialog stays while Escape dismisses the export question");
    assert!(first.state().ui.export.ask.is_none(), "Escape dismisses the export question first");

    first.key_press(egui::Key::Escape);
    first.run_steps(3);

    assert!(!first.state().ui.windows.export && offers(&first, "kept"), "Escape closes Export before recovery");

    first.state_mut().session.tool.brush.symmetry.x = true;
    first.state_mut().picking_symmetry_plane = true;
    first.run_steps(2);
    first.key_press(egui::Key::Escape);
    first.run_steps(3);

    assert!(!first.state().picking_symmetry_plane && offers(&first, "kept"), "Escape cancels the armed pick before recovery");

    assert!(first.state_mut().run("file.close", serde_json::json!({})).is_some());
    first.run_steps(2);

    // With no widget holding the keyboard, Escape still closes the dialog, even when a shortcut binds it
    first.state_mut().ui.keymap.insert("ui.hideUi".into(), "Escape".into());
    first.run_steps(2);
    let focused = first.ctx.memory(|memory| memory.focused());
    if let Some(focused) = focused {
        first.ctx.memory_mut(|memory| memory.surrender_focus(focused));
    }

    first.run_steps(2);
    first.key_press(egui::Key::Escape);
    first.run_steps(3);

    assert!(!offers(&first, "kept"), "Escape closes the dialog");
    assert!(!first.state().ui.hide_ui, "and does not run the command bound to it");

    first.state_mut().finish_session();
    drop(first);

    let mut closed = start();
    press(&mut closed, "Not now");

    assert!(!offers(&closed, "kept"));

    closed.state_mut().finish_session();
    drop(closed);

    let mut second = start();
    let focused = |name: &str| second.get_by_label(&format!("Recover: {name}")).is_focused();

    assert!(focused("kept") || focused("unwanted"), "the dialog takes the keyboard");

    press(&mut second, "Discard: unwanted");

    assert!(unwanted.exists(), "discarding asks first");
    assert!(second.get_by_label("Cancel: unwanted").is_focused(), "the keyboard starts on the answer that keeps the copy");

    second.key_press(egui::Key::Escape);
    second.run_steps(3);

    assert!(offers(&second, "unwanted") && unwanted.exists(), "Escape keeps the copy and the dialog");

    press(&mut second, "Discard: unwanted");

    // The action checks the selected copy, even if the folder can no longer be listed
    let extra_copies: Vec<_> = (0..=10_000).map(|index| folder.join(format!("other-{index}.tcraft"))).collect();
    for path in &extra_copies {
        std::fs::File::create(path).unwrap();
    }

    check_startup_listing_error(&folder, &extra_copies);
    press(&mut second, "Delete copy: unwanted");

    assert!(!unwanted.exists());

    for path in extra_copies {
        std::fs::remove_file(path).unwrap();
    }

    let intact = std::fs::read(&kept).unwrap();
    std::fs::write(&kept, b"broken archive").unwrap();

    press(&mut second, "Recover: kept");
    second.run_steps(2);
    settle_recovery(&mut second);

    let failure = &second.state().toasts.iter().rev().find(|toast| toast.error).unwrap().text;
    assert!(second.query_all_by_label(failure).any(|node| node.accesskit_node().live() == egui::accesskit::Live::Polite), "announce the open error");
    assert!(second.get_by_label("Recover: kept").is_focused(), "return focus to the copy that failed");
    assert!(!second.state().session.project_open && kept.exists());

    second.state_mut().session.switch_to(project("work in progress"));
    second.state_mut().session.modified = true;

    press(&mut second, "Recover: kept");
    second.run_steps(2);
    second.get_by_label("Don't save").focus();
    second.run_steps(2);
    second.key_press(egui::Key::Enter);
    second.run_steps(4);
    settle_recovery(&mut second);

    assert!(second.state().ui.windows.unsaved.is_none(), "the replacement was attempted");
    assert_eq!(second.state().session.doc.project.name, "work in progress");
    assert!(second.state().session.modified, "a failed replacement must preserve unsaved changes");
    assert!(second.get_by_label("Recover: kept").is_focused());

    assert!(second.state_mut().run("file.close", serde_json::json!({})).is_some());
    std::fs::write(&kept, intact).unwrap();

    second.get_by_label("Recover: kept").click();

    // Both the dialog and the live notice precede the archive read
    let mut announced_before_open = false;
    for _ in 0..6 {
        second.step();
        announced_before_open |= second.query_all_by_label("Recovering kept...").count() >= 2 && second.state().session.doc.project.name != "kept";
    }

    settle_recovery(&mut second);

    assert!(announced_before_open, "the dialog said it was opening before the project was read");
    assert_eq!(second.state().session.path, None, "the recovered project is saved wherever the user chooses");
    assert_eq!(second.state().session.doc.project.name, "kept");
    assert!(kept.exists());

    second.state_mut().finish_session();
    drop(second);

    let mut third = start();

    assert!(!offers(&third, "kept"), "every copy was answered");

    third.state_mut().finish_session();
    drop(third);

    check_restarted_copy(&folder);
    check_paged_history(&folder);
    check_unrelated_archives(&folder);
    check_properties_escape(&folder);
    check_replaced_delete(&folder);
    check_shared_names(&folder);
    check_stale_after_prompt(&folder, false);
    check_stale_after_prompt(&folder, true);
    clear_autosaves(&folder);
    check_opened_project(&folder);
    check_launch_project(&folder);
    #[cfg(unix)]
    check_project_alias(&folder);
    check_late_interrupted_run(&folder);
    check_reused_name(&folder);
    check_sessionless_writer(&folder);
}

/// A copy of the saved project `saved` named `name`, written by the run `run`
fn copy_of(folder: &Path, name: &str, saved: &Path, run: Option<&str>) -> PathBuf {
    let copy = folder.join(format!("{name}-copy-0123456789abcdef.tcraft"));
    execute(&mut project(name), "file.saveCopy", &serde_json::json!({ "path": copy })).unwrap();
    record_origin(&copy, Some(saved), run).unwrap();

    copy
}

fn clear_autosaves(folder: &Path) {
    for entry in std::fs::read_dir(folder).unwrap() {
        std::fs::remove_file(entry.unwrap().path()).unwrap();
    }
}

fn save_project(folder: &Path, name: &str) -> PathBuf {
    let path = folder.join(format!("{name}.tcraft"));
    execute(&mut project(name), "file.save", &serde_json::json!({ "path": path })).unwrap();

    path
}

fn open_project(harness: &mut Harness<'_, TextureCraftApp>, path: &Path) {
    texturecraft_ui_egui::windows::open_path(harness.state_mut(), path.to_str().unwrap());
    if harness.state().ui.windows.unsaved.is_some() {
        harness.run_steps(3);
    } else {
        settle_recovery(harness);
    }
}

/// Opening a saved project offers only its eligible copies.
fn check_opened_project(folder: &Path) {
    let projects = tempfile::tempdir().unwrap();
    let desk = save_project(projects.path(), "desk");
    let other = save_project(projects.path(), "other");
    let finished = SessionMarker::start(folder).unwrap();
    let left = copy_of(folder, "left", &desk, Some(finished.id()));
    finished.retire().unwrap();
    let running = SessionMarker::start(folder).unwrap();
    let busy = copy_of(folder, "busy", &desk, Some(running.id()));
    let unavailable = copy_of(folder, "unavailable", &desk, None);
    std::fs::create_dir(unavailable.with_extension("claim")).unwrap();
    let covered = copy_of(folder, "covered", &desk, None);
    let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    std::fs::File::options().write(true).open(&covered).unwrap().set_modified(hour_ago).unwrap();
    let elsewhere = copy_of(folder, "elsewhere", &other, None);

    let mut harness = start();
    assert!(!offers(&harness, "left"), "nothing is offered before the project opens");

    open_project(&mut harness, &desk);

    assert_eq!(harness.state().session.path.as_deref(), desk.to_str(), "the saved project opened");
    assert!(harness.get_by_label("Recover: left").is_focused(), "the newer copy offered for this project takes keyboard focus");
    assert!(harness.query_by_label("These autosave copies of desk may hold work its saved file lacks.").is_some());
    assert!(!offers(&harness, "busy"), "a running app may still write its copy");
    assert!(!offers(&harness, "unavailable"), "a directory cannot serve as a copy lock");
    assert!(!offers(&harness, "covered"), "a later save covers an older copy");
    assert!(!offers(&harness, "elsewhere"), "another project's copy waits for that project");

    press(&mut harness, "Not now");

    assert!(!offers(&harness, "left"));

    harness.state_mut().finish_session();
    running.retire().unwrap();
    std::fs::remove_dir(unavailable.with_extension("claim")).unwrap();
    for copy in [left, busy, unavailable, covered, elsewhere] {
        std::fs::remove_file(&copy).unwrap();
    }
}

fn check_launch_project(folder: &Path) {
    let projects = tempfile::tempdir().unwrap();
    let saved = save_project(projects.path(), "launch");
    let copy = copy_of(folder, "launch edits", &saved, None);
    let load = || texturecraft_engine::file_cmds::open_path(saved.to_str().unwrap()).unwrap();

    let mut interactive = start_with(load());
    let scripted = build(load());

    assert!(offers(&interactive, "launch edits"));
    assert!(!offers(&scripted, "launch edits"));

    interactive.state_mut().finish_session();
    std::fs::remove_file(copy).unwrap();
}

#[cfg(unix)]
fn check_project_alias(folder: &Path) {
    let projects = tempfile::tempdir().unwrap();
    let directory = projects.path().join("projects");
    std::fs::create_dir(&directory).unwrap();
    let actual = save_project(&directory, "aliased");
    let alias = projects.path().join("alias");
    std::os::unix::fs::symlink(&directory, &alias).unwrap();
    let copy = copy_of(folder, "aliased edits", &alias.join(actual.file_name().unwrap()), None);
    let mut harness = start();

    open_project(&mut harness, &actual);

    assert!(offers(&harness, "aliased edits"), "the saved project and its alias name the same file");

    harness.state_mut().finish_session();
    std::fs::remove_file(copy).unwrap();
}

fn check_late_interrupted_run(folder: &Path) {
    let projects = tempfile::tempdir().unwrap();
    let saved = save_project(projects.path(), "late");
    let mut owner = start();
    let crashed = SessionMarker::start(folder).unwrap();
    let recovered = copy_of(folder, "late edits", &saved, Some(crashed.id()));
    let other = left_behind(folder, "other late edits", crashed.id());
    drop(crashed);

    open_project(&mut owner, &saved);
    let mut other_window = start();

    assert!(offers(&owner, "late edits"));
    assert!(!offers(&other_window, "late edits"), "only the window holding recovery may answer");
    assert!(!offers(&other_window, "other late edits"));
    assert!(offers(&owner, "other late edits"));

    owner.get_by_label("Recover: late edits").focus();
    owner.run_steps(2);
    assert!(owner.get_by_label("Recover: late edits").is_focused());
    owner.key_press(egui::Key::Enter);
    owner.run_steps(6);
    settle_recovery(&mut owner);

    assert_eq!(owner.state().session.doc.project.name, "late edits");
    assert!(owner.state().session.path.is_none());

    open_project(&mut owner, &saved);
    owner.get_by_label("Don't save").focus();
    owner.run_steps(2);
    owner.key_press(egui::Key::Enter);
    owner.run_steps(4);
    settle_recovery(&mut owner);

    assert_eq!(owner.state().session.path.as_deref(), saved.to_str(), "the original was reopened");
    assert!(!offers(&owner, "late edits"), "opening the original keeps the recovered row answered");
    assert!(offers(&owner, "other late edits"), "the other copy from that run remains unanswered");

    press(&mut owner, "Discard: other late edits");
    press(&mut owner, "Delete copy: other late edits");
    owner.state_mut().finish_session();

    assert!(SessionMarker::claim_interrupted(folder).unwrap().is_empty(), "the answered run was retired");
    assert!(recovered.exists());
    assert!(!other.exists());

    other_window.state_mut().finish_session();
    clear_autosaves(folder);
}

fn check_reused_name(folder: &Path) {
    let projects = tempfile::tempdir().unwrap();
    let saved = save_project(projects.path(), "original");
    let crashed = SessionMarker::start(folder).unwrap();
    let copy = copy_of(folder, "reused", &saved, Some(crashed.id()));
    drop(crashed);
    let mut harness = start();
    assert!(offers(&harness, "reused"));

    // A different process can discard a copy and reuse its name while the dialog is deferred
    press(&mut harness, "Not now");
    execute(&mut Session::closed().unwrap(), "project.autosave.discard", &serde_json::json!({ "dir": folder, "path": copy })).unwrap();
    copy_of(folder, "reused", &saved, None);
    open_project(&mut harness, &saved);

    assert_eq!(harness.query_all_by_label_contains("Recover: reused").count(), 1, "only the replacement should be offered");

    press(&mut harness, "Discard: reused");
    press(&mut harness, "Delete copy: reused");
    harness.state_mut().finish_session();

    assert!(!copy.exists());
    assert!(SessionMarker::claim_interrupted(folder).unwrap().is_empty(), "the deleted copy no longer holds its run open");
}

fn check_sessionless_writer(folder: &Path) {
    let projects = tempfile::tempdir().unwrap();
    let saved = save_project(projects.path(), "scripted");
    let copy = copy_of(folder, "scripted edits", &saved, None);
    let writer = CopyClaim::take(&copy).unwrap().unwrap();
    let mut harness = start();

    open_project(&mut harness, &saved);

    assert!(!offers(&harness, "scripted edits"), "a writer can hold the copy without a session marker");

    drop(writer);
    open_project(&mut harness, &saved);

    assert!(offers(&harness, "scripted edits"));

    let writer = CopyClaim::take(&copy).unwrap().unwrap();
    execute(&mut project("replacement"), "file.saveCopy", &serde_json::json!({ "path": copy })).unwrap();
    drop(writer);

    press(&mut harness, "Recover: scripted edits");
    harness.run_steps(3);

    assert_eq!(harness.state().session.path.as_deref(), saved.to_str(), "keep the current project when the offered copy has changed");
    assert!(harness.query_all_by_label_contains("has changed").any(|node| node.accesskit_node().live() == egui::accesskit::Live::Polite));

    harness.state_mut().finish_session();
}

fn check_restarted_copy(folder: &Path) {
    let crashed = SessionMarker::start(folder).unwrap();
    let opened = left_behind(folder, "restarted", crashed.id());
    left_behind(folder, "other", crashed.id());
    drop(crashed);

    let session = texturecraft_engine::file_cmds::open_path(opened.to_str().unwrap()).unwrap();
    let mut harness = start_with(session);

    assert!(harness.state().session.modified && harness.state().session.path.is_none());
    assert!(!offers(&harness, "restarted"), "the launcher already recovered this copy");
    assert!(offers(&harness, "other"), "the other copy still needs an answer");

    press(&mut harness, "Discard: other");
    press(&mut harness, "Delete copy: other");
    harness.state_mut().finish_session();
    assert!(SessionMarker::claim_interrupted(folder).unwrap().is_empty());
}

fn check_paged_history(folder: &Path) {
    let crashed = SessionMarker::start(folder).unwrap();
    for index in 0..17 {
        let copy = if index == 16 {
            let renamed = folder.join("renamed.tcraft");
            execute(&mut project("renamed project"), "file.saveCopy", &serde_json::json!({ "path": renamed })).unwrap();
            renamed
        } else {
            let path = folder.join(format!("history-{index}-copy-0123456789abcdef.tcraft"));
            std::fs::File::create(&path).unwrap();
            path
        };
        let file = std::fs::File::options().write(true).open(&copy).unwrap();
        file.set_modified(std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(index + 1)).unwrap();
        record_origin(&copy, None, Some(crashed.id())).unwrap();
    }

    drop(crashed);

    let mut harness = start();

    assert!(offers(&harness, "renamed"));
    assert!(!offers(&harness, "history-0"));

    harness.get_by_label("Next page").focus();
    harness.run_steps(2);
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);

    assert!(harness.get_by_label("Recover: history-0").is_focused());
    assert!(harness.query_by_label("No known saved project").is_some());

    press(&mut harness, "Previous page");

    assert!(harness.get_by_label("Recover: renamed").is_focused());

    press(&mut harness, "Next page");
    press(&mut harness, "Discard: history-0");
    press(&mut harness, "Delete copy: history-0");

    assert!(offers(&harness, "renamed"));
    assert!(harness.query_by_label("Next page").is_none());
    assert!(!folder.join("history-0-copy-0123456789abcdef.tcraft").exists());

    press(&mut harness, "Recover: renamed");
    harness.run_steps(2);
    settle_recovery(&mut harness);

    assert_eq!(harness.state().session.doc.project.name, "renamed project");
    assert!(harness.state().session.path.is_none(), "an offered copy is recovered as unsaved even after it was renamed");
    assert!(!offers(&harness, "renamed"));

    harness.state_mut().finish_session();
}

fn check_startup_listing_error(folder: &Path, copies: &[PathBuf]) {
    let crashed = SessionMarker::start(folder).unwrap();
    let marker = folder.join(format!("{}.running", crashed.id()));
    let record = serde_json::json!({"session": crashed.id()}).to_string();
    for copy in copies {
        std::fs::write(copy.with_extension("origin.json"), &record).unwrap();
    }
    drop(crashed);

    let mut harness = start();

    let announced =
        harness.query_all_by_label_contains("Could not look for unsaved work").any(|node| node.accesskit_node().live() == egui::accesskit::Live::Polite);
    assert!(announced, "a failed listing is announced at startup");
    harness.state_mut().finish_session();
    assert!(marker.exists(), "a failed listing leaves the marker for a retry");
    for copy in copies {
        std::fs::remove_file(copy.with_extension("origin.json")).unwrap();
    }
}

fn check_unrelated_archives(folder: &Path) {
    let crashed = SessionMarker::start(folder).unwrap();
    let copy = left_behind(folder, "only interrupted copy", crashed.id());
    drop(crashed);

    let projects = tempfile::tempdir().unwrap();
    let saved = save_project(projects.path(), "large history");
    let historical = copy_of(folder, "large history edits", &saved, None);
    for index in 0..10_000 {
        let archive = format!("other-{index}.tcraft");
        std::fs::File::create(folder.join(&archive)).unwrap();
        if index % 2 == 0 {
            std::fs::write(folder.join(&archive).with_extension("origin.json"), b"{\"session\":\"abc\",\"savedProject\":null}").unwrap();
        }
    }

    let mut harness = start();

    assert!(offers(&harness, "only interrupted copy"));
    assert!(harness.state_mut().run("project.autosaves", serde_json::json!({})).is_none(), "general listing still reports an incomplete result");

    open_project(&mut harness, &saved);

    assert!(offers(&harness, "large history edits"), "unrelated copies do not fill the project recovery list");

    press(&mut harness, "Discard: only interrupted copy");
    press(&mut harness, "Delete copy: only interrupted copy");
    harness.state_mut().finish_session();
    assert!(!copy.exists());
    std::fs::remove_file(historical).unwrap();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.file_name().unwrap().to_string_lossy().starts_with("other-") {
            std::fs::remove_file(path).unwrap();
        }
    }
}

fn check_properties_escape(folder: &Path) {
    use texturecraft_ui_egui::properties_popup::PropertiesPopup;

    let crashed = SessionMarker::start(folder).unwrap();
    let copy = left_behind(folder, "popup check", crashed.id());
    drop(crashed);
    let mut harness = start();
    harness.state_mut().session.switch_to(project("active"));
    harness.run_steps(2);
    harness.state_mut().properties_popup = Some(PropertiesPopup::Open { at: egui::pos2(15.0, 90.0), bounds: harness.ctx.content_rect() });
    harness.run_steps(2);
    let focused = harness.ctx.memory(|memory| memory.focused());
    if let Some(focused) = focused {
        harness.ctx.memory_mut(|memory| memory.surrender_focus(focused));
    }

    harness.key_press(egui::Key::Escape);
    harness.run_steps(3);

    assert!(harness.state().properties_popup.is_none(), "Escape closes Properties first");
    assert!(offers(&harness, "popup check"));
    harness.key_press(egui::Key::Escape);
    harness.run_steps(3);
    assert!(!offers(&harness, "popup check"));
    std::fs::remove_file(copy).unwrap();
    harness.state_mut().finish_session();
}

fn check_replaced_delete(folder: &Path) {
    let crashed = SessionMarker::start(folder).unwrap();
    let copy = left_behind(folder, "before delete", crashed.id());
    let record = copy.with_extension("origin.json");
    let original_record = std::fs::read(&record).unwrap();
    drop(crashed);
    let mut harness = start();

    press(&mut harness, "Discard: before delete");
    execute(&mut project("different archive"), "file.saveCopy", &serde_json::json!({ "path": copy })).unwrap();

    // Give the replacement a distinct version even on filesystems with coarse timestamps
    std::fs::File::options().write(true).open(&copy).unwrap().set_modified(std::time::SystemTime::UNIX_EPOCH).unwrap();
    let replacement = std::fs::read(&copy).unwrap();

    press(&mut harness, "Delete copy: before delete");

    assert_eq!(std::fs::read(&copy).expect("the replacement was not deleted"), replacement);
    assert_eq!(std::fs::read(&record).unwrap(), original_record);
    assert!(harness.get_by_label("Cancel: before delete").is_focused());

    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    press(&mut harness, "Discard: before delete");
    press(&mut harness, "Delete copy: before delete");

    assert!(!copy.exists(), "a fresh confirmation can delete the replacement");
    assert!(!record.exists(), "a fresh confirmation also removes the origin record");
    harness.state_mut().finish_session();
}

fn check_shared_names(folder: &Path) {
    let crashed = SessionMarker::start(folder).unwrap();
    let first = left_behind(folder, "Scene", crashed.id());
    let second = folder.join("Scene-copy-0123456789abcdee.tcraft");
    execute(&mut project("different scene"), "file.saveCopy", &serde_json::json!({ "path": second })).unwrap();
    record_origin(&second, None, Some(crashed.id())).unwrap();
    drop(crashed);
    let mut harness = start();

    for path in [&first, &second] {
        let copy_name = path.file_stem().unwrap().to_str().unwrap();
        for action in ["Recover", "Discard"] {
            let name = format!("{action}: {copy_name}");
            let button = harness.get_by_label(&name);
            assert_eq!(button.accesskit_node().role(), egui::accesskit::Role::Button);
        }
    }

    harness.get_by_label("Discard: Scene-copy-0123456789abcdee").focus();
    harness.run_steps(2);
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);

    assert!(harness.query_by_label("Delete copy: Scene-copy-0123456789abcdee").is_some());
    assert!(harness.get_by_label("Cancel: Scene-copy-0123456789abcdee").is_focused());
    press(&mut harness, "Delete copy: Scene-copy-0123456789abcdee");
    assert!(first.exists() && !second.exists());
    std::fs::remove_file(first).unwrap();
    harness.state_mut().finish_session();
}

fn check_stale_after_prompt(folder: &Path, save: bool) {
    let name = if save { "after save" } else { "after discard changes" };
    let crashed = SessionMarker::start(folder).unwrap();
    let copy = left_behind(folder, name, crashed.id());
    drop(crashed);
    let mut harness = start();
    let saved = tempfile::tempdir().unwrap();
    let saved_path = saved.path().join("original.tcraft");
    harness.state_mut().session.switch_to(project("original"));
    harness.state_mut().session.path = Some(saved_path.to_str().unwrap().to_owned());
    harness.state_mut().session.modified = true;
    harness.run_steps(2);
    press(&mut harness, &format!("Recover: {name}"));
    harness.run_steps(2);

    assert!(harness.state().ui.windows.unsaved.is_some(), "the recovery selection reached the save prompt");

    execute(&mut project("replacement"), "file.saveCopy", &serde_json::json!({ "path": copy })).unwrap();
    std::fs::remove_file(copy.with_extension("origin.json")).unwrap();

    press(&mut harness, if save { "Save" } else { "Don't save" });
    settle_recovery(&mut harness);

    assert_eq!(harness.state().session.doc.project.name, "original");
    assert_eq!(harness.state().session.modified, !save);
    assert_eq!(saved_path.is_file(), save);
    assert!(harness.get_by_label(&format!("Recover: {name}")).is_focused(), "keep and refocus the original recovery row");
    assert!(harness.query_all_by_label_contains("has changed").any(|node| node.accesskit_node().live() == egui::accesskit::Live::Polite));

    std::fs::remove_file(copy).unwrap();
    harness.state_mut().finish_session();
}
