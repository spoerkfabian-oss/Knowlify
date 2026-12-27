//! Tests of the whole window without a screen: clicks and keys in, files and texts out.

use std::fs;
use std::path::Path;

use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable as _;
use egui_kittest::Harness;

use super::*;

type Window = Harness<'static, App>;

fn note(path: &str) -> NotePath {
    NotePath::existing(path).unwrap()
}

/// A window showing a vault with these files.
fn window(files: &[(&str, &str)]) -> (tempfile::TempDir, Window) {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        fs::write(dir.path().join(path), text).unwrap();
    }
    let ctx = egui::Context::default();
    let mut app = App::new(ctx, None);
    app.open_vault(dir.path().to_owned());
    let mut window = Harness::new_ui_state(|ui, app: &mut App| app.frame(ui), app);
    wait(&mut window, |app| app.scanned.is_some());
    (dir, window)
}

/// Takes in replies (waiting for each one) until `done`, then draws.
fn wait(window: &mut Window, done: impl Fn(&App) -> bool) {
    while !done(window.state()) {
        let worker = window.state().worker.as_ref().expect("a worker");
        let reply = worker
            .rx
            .recv_timeout(Duration::from_secs(20))
            .expect("a reply");
        window.state_mut().take(reply);
    }
    window.run_steps(2);
}

fn click(window: &mut Window, label: &str) {
    window.run_steps(1); // the layout may just have changed
    window.get_by_label(label).click();
    window.run_steps(4);
}

/// Clicks a note's tile, after going back to the tiles if a note is open.
fn open(window: &mut Window, title: &str) {
    if window.state().current.is_some() || window.state().pen.is_some() {
        click(window, "‹ Notes");
    }
    click(window, title);
    wait(window, |app| {
        app.loading.is_none() && app.current.as_ref().is_some_and(|c| c.title() == title)
    });
}

/// Replaces the shown note's text as typing would.
fn write(window: &mut Window, text: &str) {
    window
        .state_mut()
        .execute(Action::Edit(text.to_owned()), 0.0);
}

fn text(window: &Window) -> String {
    window.state().shown().unwrap().doc.text().to_owned()
}

fn problem(window: &Window) -> Option<Problem> {
    window.state().shown().unwrap().problem.clone()
}

fn save(window: &mut Window) {
    window.key_press_modifiers(Modifiers::COMMAND, Key::S);
    window.run_steps(2);
    wait(window, |app| !app.notes.values().any(|n| n.saving));
}

fn read(dir: &tempfile::TempDir, path: impl AsRef<Path>) -> String {
    fs::read_to_string(dir.path().join(path)).unwrap()
}

#[test]
fn typing_and_saving_writes_the_file() {
    let (dir, mut w) = window(&[("a.md", "eins")]);
    open(&mut w, "a");
    let field = w.get_by_role(egui::accesskit::Role::MultilineTextInput);
    field.focus();
    w.run_steps(2);
    w.get_by_role(egui::accesskit::Role::MultilineTextInput)
        .type_text("zwei ");
    w.run_steps(2);
    assert!(text(&w).contains("zwei "), "{}", text(&w));
    w.get_by_label("Unsaved");
    save(&mut w);
    w.get_by_label("Saved");
    assert_eq!(read(&dir, "a.md"), text(&w));
}

#[test]
fn undo_belongs_to_the_shown_note() {
    let (_dir, mut w) = window(&[("a.md", "A"), ("b.md", "B")]);
    open(&mut w, "a");
    write(&mut w, "A!");
    open(&mut w, "b");
    w.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    w.run_steps(2);
    assert_eq!(text(&w), "B");
    open(&mut w, "a");
    click(&mut w, "Undo");
    assert_eq!(text(&w), "A");
    w.key_press_modifiers(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    w.run_steps(2);
    assert_eq!(text(&w), "A!");
}

#[test]
fn a_deleted_note_is_not_left_without_asking() {
    let (_dir, mut w) = deleted_with_unsaved_text();
    click(&mut w, "‹ Notes");
    assert_eq!(text(&w), "A!");
    click(&mut w, "Close without saving");
    assert!(w.state().current.is_none() && w.state().notes.is_empty());
}

#[test]
fn a_folder_shows_its_notes_and_takes_new_ones() {
    let (dir, mut w) = window(&[("a.md", "A")]);
    for (path, bytes) in [("S/b.md", "B"), ("S/K/c.md", "C"), ("Sa/d.md", "D")] {
        let bytes = Arc::from(bytes.as_bytes());
        w.state_mut().send(Command::Create(note(path), bytes));
        wait(&mut w, |app| {
            app.current.as_ref() == Some(&note(path))
                && app.folders.contains_key(note(path).folder())
        });
    }
    click(&mut w, "‹ Notes");
    click(&mut w, "S");
    let mut listed: Vec<_> = w
        .state()
        .listed
        .iter()
        .map(|n| n.path.to_string())
        .collect();
    listed.sort();
    assert_eq!(listed, ["S/K/c.md", "S/b.md"]);
    click(&mut w, "New note");
    w.state_mut()
        .execute(Action::NewNoteName("neu".to_owned()), 0.0);
    click(&mut w, "Create");
    wait(&mut w, |app| app.new_note.is_none());
    assert_eq!(read(&dir, "S/neu.md"), "# neu\n\n");
}

#[test]
fn switching_notes_saves_the_old_one() {
    let (dir, mut w) = window(&[("a.md", "A"), ("b.md", "B")]);
    open(&mut w, "a");
    write(&mut w, "A!");
    open(&mut w, "b");
    wait(&mut w, |app| !app.notes[&note("a.md")].saving);
    assert_eq!(read(&dir, "a.md"), "A!");
}

#[test]
fn notes_are_saved_by_themselves_after_a_pause() {
    let (_dir, mut w) = window(&[("a.md", "A")]);
    open(&mut w, "a");
    write(&mut w, "A!");
    let app = w.state_mut();
    assert!(app.autosave(1.0).is_some());
    assert!(!app.shown().unwrap().saving);
    assert!(app.autosave(2.0).is_none());
    assert!(app.shown().unwrap().saving);
}

#[test]
fn a_conflict_can_keep_both_versions() {
    let (dir, mut w) = window(&[("a.md", "A")]);
    open(&mut w, "a");
    write(&mut w, "mine");
    fs::write(dir.path().join("a.md"), "theirs").unwrap();
    save(&mut w);
    assert!(matches!(problem(&w), Some(Problem::Changed(_))));
    assert_eq!(read(&dir, "a.md"), "theirs");
    click(&mut w, "Keep both");
    wait(&mut w, |app| app.shown().unwrap().problem.is_none());
    assert_eq!(text(&w), "theirs");
    assert_eq!(read(&dir, "a (copy).md"), "mine");
    assert_eq!(read(&dir, "a.md"), "theirs");
}

#[test]
fn a_conflict_can_use_either_version() {
    let (dir, mut w) = window(&[("a.md", "A")]);
    open(&mut w, "a");
    write(&mut w, "mine");
    fs::write(dir.path().join("a.md"), "theirs").unwrap();
    save(&mut w);
    click(&mut w, "Use my version");
    wait(&mut w, |app| !app.shown().unwrap().saving);
    assert_eq!(read(&dir, "a.md"), "mine");

    write(&mut w, "mine again");
    fs::write(dir.path().join("a.md"), "theirs again").unwrap();
    save(&mut w);
    click(&mut w, "Use the other version");
    assert_eq!(text(&w), "theirs again");
    assert_eq!(problem(&w), None);
    // Nothing is lost: undo brings my text back.
    click(&mut w, "Undo");
    assert_eq!(text(&w), "mine again");
}

#[test]
fn a_change_from_outside_is_shown() {
    let (dir, mut w) = window(&[("a.md", "A")]);
    open(&mut w, "a");
    fs::write(dir.path().join("a.md"), "from outside").unwrap();
    w.key_press(Key::F5);
    w.run_steps(2);
    wait(&mut w, |app| {
        app.shown().unwrap().doc.text() == "from outside"
    });
    assert!(!w.state().shown().unwrap().doc.is_dirty());
}

#[test]
fn a_deleted_note_can_be_written_again() {
    let (dir, mut w) = window(&[("a.md", "A")]);
    open(&mut w, "a");
    write(&mut w, "A!");
    fs::remove_file(dir.path().join("a.md")).unwrap();
    save(&mut w);
    assert_eq!(problem(&w), Some(Problem::Missing));
    click(&mut w, "Save it again");
    wait(&mut w, |app| !app.shown().unwrap().saving);
    assert_eq!((problem(&w), read(&dir, "a.md")), (None, "A!".to_owned()));
}

#[test]
fn closing_waits_for_the_save() {
    let (dir, mut w) = window(&[("a.md", "A")]);
    open(&mut w, "a");
    write(&mut w, "A!");
    w.state_mut().leaving = Some(Leaving::Quit);
    w.run_steps(1);
    wait(&mut w, |app| !app.shown().unwrap().saving);
    assert!(w.state().may_quit);
    assert_eq!(read(&dir, "a.md"), "A!");
}

#[test]
fn closing_with_a_conflict_asks_first() {
    let (dir, mut w) = window(&[("a.md", "A")]);
    open(&mut w, "a");
    write(&mut w, "mine");
    fs::write(dir.path().join("a.md"), "theirs").unwrap();
    w.state_mut().leaving = Some(Leaving::Quit);
    w.run_steps(1);
    wait(&mut w, |app| !app.shown().unwrap().saving);
    assert!(!w.state().may_quit);
    w.get_by_label("Some notes are not saved");
    click(&mut w, "Go back");
    assert!(w.state().leaving.is_none());
    assert_eq!(text(&w), "mine");
    w.state_mut().leaving = Some(Leaving::Quit);
    w.run_steps(2);
    click(&mut w, "Close without saving");
    assert!(w.state().may_quit);
}

#[test]
fn a_lost_worker_keeps_the_text_and_can_be_restarted() {
    let (dir, mut w) = window(&[("a.md", "A")]);
    open(&mut w, "a");
    write(&mut w, "A!");
    let (tx, _) = mpsc::channel();
    let (_, rx) = mpsc::channel();
    w.state_mut().worker = Some(Worker { tx, rx });
    w.key_press_modifiers(Modifiers::COMMAND, Key::S);
    w.run_steps(2);
    assert!(matches!(problem(&w), Some(Problem::Failed(_))));
    w.key_press(Key::F5);
    w.run_steps(2);
    wait(&mut w, |app| app.scanned.is_some());
    click(&mut w, "Try again");
    wait(&mut w, |app| !app.shown().unwrap().saving);
    assert_eq!(read(&dir, "a.md"), "A!");
}

#[test]
fn new_notes_are_created_and_shown() {
    let (dir, mut w) = window(&[("a.md", "A")]);
    click(&mut w, "New note");
    w.state_mut()
        .execute(Action::NewNoteName("a".to_owned()), 0.0);
    click(&mut w, "Create");
    wait(&mut w, |app| {
        app.new_note.as_ref().is_some_and(|n| n.error.is_some())
    });
    assert_eq!(read(&dir, "a.md"), "A");
    w.state_mut()
        .execute(Action::NewNoteName("Ideen/Drache".to_owned()), 0.0);
    click(&mut w, "Create");
    wait(&mut w, |app| app.new_note.is_none());
    assert_eq!(text(&w), "# Drache\n\n");
    assert_eq!(read(&dir, "Ideen/Drache.md"), "# Drache\n\n");
}

#[test]
fn searching_filters_the_list() {
    let (_dir, mut w) = window(&[("a.md", "Drache #spiel"), ("b.md", "Musik")]);
    w.state_mut()
        .execute(Action::Search("#spiel".to_owned()), 0.0);
    wait(&mut w, |app| {
        app.listed.iter().map(|n| &n.path).eq([&note("a.md")])
    });
    w.get_by_label("1 note");
    assert!(w.query_by_label("b").is_none());
}

#[test]
fn a_missing_folder_gives_a_message() {
    let (dir, mut w) = window(&[]);
    let gone = dir.path().join("gone");
    w.state_mut().open_vault(gone);
    wait(&mut w, |app| app.notice.is_some());
    assert!(w.state().vault.is_none());
    w.get_by_label("Welcome to Knowlify");
}

#[test]
fn files_that_are_no_text_are_not_opened() {
    let (dir, mut w) = window(&[("a.md", "A")]);
    fs::write(dir.path().join("a.md"), [0xff, 0xfe, 0]).unwrap();
    click(&mut w, "a");
    wait(&mut w, |app| app.notice.is_some());
    assert!(w.state().current.is_none());
}

/// Shows note `a` with unsaved text whose file was deleted.
fn deleted_with_unsaved_text() -> (tempfile::TempDir, Window) {
    let (dir, mut w) = window(&[("a.md", "A")]);
    open(&mut w, "a");
    write(&mut w, "A!");
    fs::remove_file(dir.path().join("a.md")).unwrap();
    save(&mut w);
    assert_eq!(problem(&w), Some(Problem::Missing));
    (dir, w)
}

#[test]
fn a_new_note_never_replaces_unsaved_text_of_a_deleted_one() {
    let (dir, mut w) = deleted_with_unsaved_text();
    w.state_mut().execute(Action::NewNote, 0.0);
    w.run_steps(2); // The dialog measures itself before it is shown.
    w.state_mut()
        .execute(Action::NewNoteName("a".to_owned()), 0.0);
    click(&mut w, "Create");
    wait(&mut w, |app| app.new_note.is_none());
    assert_eq!(text(&w), "A!");
    assert_eq!(problem(&w), Some(Problem::Missing));
    assert!(w.state().notice.is_some());
    assert!(!dir.path().join("a.md").exists());
}

#[test]
fn opening_the_new_note_dialog_does_not_disturb_writing_a_note_again() {
    let (dir, mut w) = deleted_with_unsaved_text();
    w.state_mut().execute(Action::WriteAgain, 0.0);
    write(&mut w, "A! and more");
    w.state_mut().execute(Action::NewNote, 0.0);
    wait(&mut w, |app| !app.shown().unwrap().saving);
    assert_eq!(text(&w), "A! and more");
    assert!(w.state().new_note.is_some());
    assert_eq!(problem(&w), None);
    // Autosave may already have written the rest.
    assert!(read(&dir, "a.md").starts_with("A!"));
}

#[test]
fn closing_a_deleted_note_with_unsaved_text_asks_first() {
    let (_dir, mut w) = deleted_with_unsaved_text();
    click(&mut w, "Close note");
    assert_eq!(text(&w), "A!");
    click(&mut w, "Go back");
    assert_eq!(text(&w), "A!");
    click(&mut w, "Close note");
    click(&mut w, "Close without saving");
    assert!(w.state().current.is_none() && w.state().notes.is_empty());
}

/// Shows note `a`, saved, whose file was deleted afterwards.
fn deleted_after_saving() -> (tempfile::TempDir, Window) {
    let (dir, mut w) = window(&[("a.md", "A")]);
    open(&mut w, "a");
    fs::remove_file(dir.path().join("a.md")).unwrap();
    w.key_press(Key::F5);
    w.run_steps(2);
    wait(&mut w, |app| app.shown().unwrap().problem.is_some());
    assert_eq!(problem(&w), Some(Problem::Missing));
    assert!(!w.state().shown().unwrap().doc.is_dirty());
    (dir, w)
}

#[test]
fn the_last_copy_of_a_deleted_note_is_not_dropped_silently() {
    let (dir, mut w) = deleted_after_saving();
    click(&mut w, "Close note");
    w.get_by_label("This note has unsaved text");
    click(&mut w, "Go back");
    w.state_mut().leaving = Some(Leaving::Quit);
    w.run_steps(2);
    assert!(!w.state().may_quit);
    click(&mut w, "Try again");
    wait(&mut w, |app| !app.shown().unwrap().saving);
    assert!(w.state().may_quit);
    assert_eq!(read(&dir, "a.md"), "A");
}

#[test]
fn a_late_answer_does_not_replace_typed_text() {
    let (dir, mut w) = window(&[("a.md", "A")]);
    open(&mut w, "a");
    fs::remove_file(dir.path().join("a.md")).unwrap();
    let app = w.state_mut();
    app.execute(Action::NewNote, 0.0);
    app.execute(Action::NewNoteName("a".to_owned()), 0.0);
    app.execute(Action::CreateNote, 0.0);
    app.execute(Action::CancelNewNote, 0.0);
    app.execute(Action::Edit("typed".to_owned()), f64::MAX);
    while w.state().shown().unwrap().doc.base()[..] == *b"A" {
        let reply = w.state().worker.as_ref().unwrap().rx.recv().unwrap();
        w.state_mut().take(reply);
    }
    assert_eq!(text(&w), "typed");
    assert!(w.state().shown().unwrap().doc.is_dirty());
}

#[test]
fn a_new_note_in_place_of_a_deleted_one_keeps_the_old_text_in_undo() {
    let (dir, mut w) = window(&[("a.md", "A")]);
    open(&mut w, "a");
    fs::remove_file(dir.path().join("a.md")).unwrap();
    let app = w.state_mut();
    app.execute(Action::NewNote, 0.0);
    app.execute(Action::NewNoteName("a".to_owned()), 0.0);
    app.execute(Action::CreateNote, 0.0);
    wait(&mut w, |app| app.new_note.is_none());
    assert_eq!(text(&w), "# a\n\n");
    w.state_mut().execute(Action::Undo, 0.0);
    assert_eq!(text(&w), "A");
}

#[test]
fn a_copy_does_not_undo_a_save_that_is_on_its_way() {
    let (_dir, mut w) = window(&[("a.md", "A")]);
    open(&mut w, "a");
    write(&mut w, "mine");
    let app = w.state_mut();
    app.execute(Action::SaveAsCopy, 0.0);
    app.execute(Action::Save, 0.0);
    wait(&mut w, |app| !app.shown().unwrap().saving);
    assert_eq!(text(&w), "mine");
    assert!(!w.state().shown().unwrap().doc.is_dirty());
}

#[test]
fn the_choice_about_timesaver_is_remembered() {
    // Turning it on would look for Timesaver on this computer, so only the way off is tested.
    let (_dir, mut w) = window(&[("a.md", "x")]);
    let settings = tempfile::tempdir().unwrap();
    w.state_mut().settings = Some(settings.path().to_owned());
    click(&mut w, "Settings…");
    assert!(w.query_by_label("Let Timesaver measure Knowlify").is_some());
    w.state_mut().execute(Action::Monitor(false), 0.0);
    wait(&mut w, |_| {
        !knowlify_core::settings::monitor(settings.path())
    });
    click(&mut w, "Close");
    assert!(!w.state().show_settings);
}

#[test]
fn the_vault_is_remembered_with_its_full_path() {
    let mut app = App::new(egui::Context::default(), None);
    app.open_vault(PathBuf::from("notes"));
    assert!(app.vault.unwrap().is_absolute());
}

#[test]
fn a_failed_rewrite_keeps_the_last_copy() {
    let (dir, mut w) = deleted_after_saving();
    let root = dir.path().to_owned();
    dir.close().unwrap();
    click(&mut w, "Save it again");
    wait(&mut w, |app| !app.shown().unwrap().saving);
    assert_eq!(problem(&w), Some(Problem::Missing));
    assert!(w.state().notice.is_some());
    w.state_mut().leaving = Some(Leaving::Quit);
    w.run_steps(2);
    click(&mut w, "Try again");
    wait(&mut w, |app| !app.shown().unwrap().saving);
    assert!(!w.state().may_quit);
    assert_eq!(text(&w), "A");
    // Once the folder is back, it works.
    fs::create_dir(&root).unwrap();
    click(&mut w, "Try again");
    wait(&mut w, |app| !app.shown().unwrap().saving);
    assert!(w.state().may_quit);
    assert_eq!(fs::read_to_string(root.join("a.md")).unwrap(), "A");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_lost_worker_does_not_forget_that_the_file_is_gone() {
    let (_dir, mut w) = deleted_after_saving();
    let (tx, _) = mpsc::channel();
    let (_, rx) = mpsc::channel();
    w.state_mut().worker = Some(Worker { tx, rx });
    click(&mut w, "Save it again");
    let note = w.state().shown().unwrap();
    assert!(!note.saving && note.has_unsaved());
    assert_eq!(note.problem, Some(Problem::Missing));
}

#[test]
fn a_damaged_pen_note_gives_a_message() {
    let (dir, mut window) = window(&[("Plan.md", "text"), ("Plan.knowlify", "no text at all")]);
    open(&mut window, "Plan");
    write(&mut window, "neu");
    let damaged = NotePath::existing("Plan.knowlify").unwrap();
    window.state_mut().execute(Action::Open(damaged), 0.0);
    wait(&mut window, |app| app.notice.is_some());
    let app = window.state();
    assert!(app.loading.is_none() && app.pen.is_none());
    assert_eq!(text(&window), "neu", "the open note stays");
    assert_eq!(read(&dir, "Plan.knowlify"), "no text at all");
}

#[test]
fn samsung_notes_are_imported_and_shown() {
    let (dir, mut w) = window(&[("a.md", "A")]);
    open(&mut w, "a");
    write(&mut w, "typed");
    let example = include_bytes!("example.sdocx");
    let source = tempfile::tempdir().unwrap();
    let files = ["one.sdocx", "broken.sdocx"].map(|name| source.path().join(name));
    fs::write(&files[0], example).unwrap();
    fs::write(&files[1], "no zip").unwrap();
    let files = [files[0].clone(), files[1].clone(), files[0].clone()];
    w.state_mut().execute(Action::Import(files.into()), 0.0);
    w.state_mut().leaving = Some(Leaving::Quit);
    w.state_mut().try_leave();
    assert!(!w.state().may_quit, "the import is not cut short");
    wait(&mut w, |app| {
        app.import.as_ref().is_some_and(|i| i.waiting() == 0)
    });
    w.get_by_label_contains("2 imported");
    w.get_by_label_contains("Idea: without 1 picture");
    w.get_by_label_contains("broken.sdocx: This is not a Samsung Notes file");
    click(&mut w, "Close");
    assert!(w.state().import.is_none());
    assert_eq!(fs::read(source.path().join("one.sdocx")).unwrap(), example);
    let copy = dir.path().join("Samsung Notes/Idea (copy).knowlify");
    let before = fs::read(&copy).unwrap();

    // Opening it saves the text note, and the way back works too.
    let pen = NotePath::existing("Samsung Notes/Idea (copy).knowlify").unwrap();
    w.state_mut().execute(Action::Open(pen.clone()), 0.0);
    wait(&mut w, |app| app.pen.is_some());
    assert!(w.state().current.is_none());
    w.get_by_label("Pen note, only to look at here");
    wait(&mut w, |app| app.notes.values().all(|n| !n.has_unsaved()));
    assert_eq!(read(&dir, "a.md"), "typed");
    open(&mut w, "a");
    assert!(w.state().pen.is_none());
    assert_eq!(fs::read(copy).unwrap(), before, "looking changes nothing");
}

#[test]
fn connecting_claude_asks_first_and_reports_the_result() {
    let (_dir, mut w) = window(&[("a.md", "A")]);
    click(&mut w, "Claude Code…");
    w.get_by_label_contains("sent to Anthropic");
    click(&mut w, "Cancel");
    assert_eq!(w.state().claude, None);
    click(&mut w, "Claude Code…");
    click(&mut w, "Connect");
    // There is no knowlify-cli beside the test program, so nothing is really connected.
    while w.state().connecting.is_some() {
        std::thread::yield_now();
        w.run_steps(1);
    }
    w.run_steps(2);
    w.get_by_label_contains("Please install it again");
    click(&mut w, "Close");
    assert_eq!(w.state().claude, None);
    w.state_mut().claude = Some(Claude::Done(Ok(())));
    w.run_steps(2);
    w.get_by_label_contains("Connected.");
}

/// Tells the window how it stands with the other devices, as the sync would.
fn devices(window: &mut Window, status: knowlify_sync::engine::Status) {
    let state = devices::State::On(status);
    window.state_mut().take(Reply::Devices(state));
    window.run_steps(2);
}

#[test]
fn a_note_from_another_device_shows_up_at_once() {
    use knowlify_sync::engine::Status;
    let (dir, mut w) = window(&[("a.md", "alt")]);
    open(&mut w, "a");
    devices(&mut w, Status::default());
    fs::write(dir.path().join("a.md"), "neu").unwrap();
    fs::write(dir.path().join("b.md"), "B").unwrap();
    let changes = 1;
    devices(
        &mut w,
        Status {
            changes,
            ..Status::default()
        },
    );
    wait(&mut w, |app| {
        app.all == 2 && app.shown().unwrap().doc.text() == "neu"
    });
    // What is not saved yet is never replaced without asking.
    write(&mut w, "meins");
    fs::write(dir.path().join("a.md"), "neuer").unwrap();
    devices(
        &mut w,
        Status {
            changes: 2,
            ..Status::default()
        },
    );
    wait(&mut w, |app| app.shown().unwrap().problem.is_some());
    assert_eq!(text(&w), "meins");
}

#[test]
fn the_page_about_devices_connects_them() {
    use knowlify_sync::engine::{Contact, DeviceStatus, Pairing, Status};
    let (_dir, mut w) = window(&[]);
    assert!(
        w.query_by_label("Devices…").is_none(),
        "nothing to remember it in"
    );
    w.state_mut().take(Reply::Devices(devices::State::Off));
    click(&mut w, "Devices…");
    w.get_by_label("Turn on");
    devices(&mut w, Status::default());
    w.get_by_label("Show a code here");
    let code = |w: &Window| w.state().devices_page.as_ref().unwrap().code.clone();
    w.state_mut()
        .execute(Action::DevicesTyped("482 913".into(), String::new()), 0.0);
    click(&mut w, "Connect");
    assert_eq!(code(&w), "", "the code was sent");
    let mut status = Status {
        pairing: Pairing::Showing("482913".into()),
        addresses: vec!["192.168.0.7".into()],
        ..Status::default()
    };
    devices(&mut w, status.clone());
    w.get_by_label("482 913");
    status.pairing = Pairing::Done("Tablet".into());
    status.devices = vec![DeviceStatus {
        id: "1".into(),
        name: "Tablet".into(),
        contact: Contact::Present,
        last: None,
    }];
    devices(&mut w, status);
    w.get_by_label("connected");
    click(&mut w, "Close");
    assert!(w.query_by_label("My devices").is_none());
}
