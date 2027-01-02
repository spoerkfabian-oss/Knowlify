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
        let file = dir.path().join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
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
        click(window, "Back");
        // A saved note moves to the front, which must not happen during the click.
        wait(window, |app| app.notes.values().all(|n| !n.saving));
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
    click(&mut w, "Back");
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
    click(&mut w, "Back");
    let listed = |w: &Window| -> Vec<String> {
        let notes = w.state().listed.iter();
        let mut notes: Vec<_> = notes.map(|n| n.path.to_string()).collect();
        notes.sort();
        notes
    };
    assert_eq!(listed(&w), ["a.md"]);
    click(&mut w, "S, folder");
    assert_eq!(listed(&w), ["S/b.md"]);
    // A search looks below it too.
    w.state_mut().execute(Action::Search("c".to_owned()), 0.0);
    wait(&mut w, |app| app.found.len() == 1);
    assert_eq!(listed(&w), ["S/K/c.md"]);
    assert!(w.query_by_label("K, folder").is_none());
    w.state_mut().execute(Action::Search(String::new()), 0.0);
    wait(&mut w, |app| app.found.len() == 4);
    click(&mut w, "K, folder");
    assert_eq!(listed(&w), ["S/K/c.md"]);
    click(&mut w, "Go to S");
    assert_eq!(listed(&w), ["S/b.md"]);
    // The tree shows what is inside of an open folder.
    w.get_by_label("K");
    click(&mut w, "Close S");
    assert!(w.query_by_label("K").is_none());
    click(&mut w, "Hide folders");
    click(&mut w, "All notes");
    assert_eq!(listed(&w).len(), 4);
    click(&mut w, "Show folders");
    click(&mut w, "S");
    click(&mut w, "New text file");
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
    click(&mut w, "New text file");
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
    w.state_mut().execute(Action::NewNote(NoteKind::Text), 0.0);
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
    w.state_mut().execute(Action::NewNote(NoteKind::Text), 0.0);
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
    app.execute(Action::NewNote(NoteKind::Text), 0.0);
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
    app.execute(Action::NewNote(NoteKind::Text), 0.0);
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

/// Presses at the first place, goes over the others and lifts. Places are on the screen.
fn drag(window: &mut Window, way: &[(f32, f32)]) {
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let way: Vec<_> = way.iter().map(|(x, y)| egui::pos2(*x, *y)).collect();
    window.event(egui::Event::PointerMoved(way[0]));
    window.run_steps(2);
    window.event(button(way[0], true));
    window.run_steps(1);
    for pos in &way[1..] {
        window.event(egui::Event::PointerMoved(*pos));
        window.run_steps(1);
    }
    window.event(button(way[way.len() - 1], false));
    window.run_steps(2);
}

fn strokes(bytes: &[u8]) -> usize {
    let note = Notebook::from_bytes(bytes).unwrap();
    note.pages().iter().map(|p| p.items().count()).sum()
}

/// A window with a new pen note, `Plan`, and one stroke on it.
fn drawn() -> (tempfile::TempDir, Window) {
    let (dir, mut w) = window(&[("a.md", "A")]);
    click(&mut w, "New note");
    w.state_mut()
        .execute(Action::NewNoteName("Plan".to_owned()), 0.0);
    click(&mut w, "Create");
    wait(&mut w, |app| app.pen.is_some());
    drag(&mut w, &[(200.0, 300.0), (300.0, 350.0), (400.0, 300.0)]);
    (dir, w)
}

fn saved(window: &mut Window) {
    // The save on its way may have begun before the last change. Then the next frame saves again.
    while window.state().pens.values().any(OpenPen::has_unsaved) {
        wait(window, |app| !app.pens.values().any(|p| p.saving));
    }
}

#[test]
fn a_new_pen_note_is_written_on_and_saved() {
    let (dir, mut w) = drawn();
    let file = dir.path().join("Plan.knowlify");
    assert!(w.state().shown_pen().unwrap().is_dirty());
    w.key_press_modifiers(Modifiers::COMMAND, Key::S);
    w.run_steps(2);
    saved(&mut w);
    assert_eq!(strokes(&fs::read(&file).unwrap()), 1);

    // Across the stroke with the eraser, and back.
    click(&mut w, "Eraser");
    drag(&mut w, &[(300.0, 250.0), (300.0, 400.0)]);
    click(&mut w, "Back");
    saved(&mut w);
    assert!(w.state().pens.is_empty(), "nothing to keep in memory");
    assert_eq!(strokes(&fs::read(&file).unwrap()), 0);
}

#[test]
fn the_card_of_a_tool_changes_it() {
    let (_dir, mut w) = drawn();
    let settings = tempfile::tempdir().unwrap();
    w.state_mut().settings = Some(settings.path().to_owned());
    click(&mut w, "Pen");
    click(&mut w, "Pencil");
    click(&mut w, "Thicker");
    click(&mut w, "Keep as favourite");
    click(&mut w, "Dark red");
    assert!(w.query_by_label("Keep as favourite").is_some());
    click(&mut w, "Favourite 1: Pencil, width 31");
    assert!(w.query_by_label("Remove from favourites").is_some());
    click(&mut w, "Dark red");
    wait(&mut w, |_| {
        let pens = fs::read_to_string(settings.path().join("pens.txt"));
        pens.is_ok_and(|pens| pens.starts_with("pen #7F0000 31 pencil\n"))
    });
    // A press beside the card closes it and leaves no dot.
    drag(&mut w, &[(200.0, 550.0), (300.0, 550.0)]);
    assert!(w.query_by_label("Pencil").is_none());
    // The colour in the hand gets another one in its place.
    click(&mut w, "Quick colour 2");
    click(&mut w, "Quick colour 2");
    click(&mut w, "Lime");
    assert_eq!(w.state().pen_case.quick[1], [0xCD, 0xDC, 0x39]);
    drag(&mut w, &[(200.0, 550.0), (300.0, 550.0)]);
    let count = |w: &Window| strokes(&w.state().shown_pen().unwrap().note.to_bytes().unwrap());
    assert_eq!(count(&w), 1);
    click(&mut w, "Eraser");
    click(&mut w, "Eraser");
    click(&mut w, "Erase the page");
    assert_eq!(count(&w), 0);
    click(&mut w, "Undo");
    assert_eq!(count(&w), 1);
}

#[test]
fn undo_takes_back_a_stroke() {
    let (_dir, mut w) = drawn();
    let count = |w: &Window| strokes(&w.state().shown_pen().unwrap().note.to_bytes().unwrap());
    assert_eq!(count(&w), 1);
    w.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    w.run_steps(2);
    assert_eq!(count(&w), 0);
    click(&mut w, "Redo");
    assert_eq!(count(&w), 1);
}

#[test]
fn pages_and_paper_are_changed_from_the_menu() {
    let (_dir, mut w) = drawn();
    let papers = |w: &Window| -> Vec<(String, Option<[u8; 4]>, usize)> {
        let pages = w.state().shown_pen().unwrap().note.pages();
        let look = |p: &&knowlify_core::ink::Page| {
            let paper = &p.background;
            (paper.kind.clone(), paper.color, p.items().count())
        };
        pages.iter().map(look).collect()
    };
    click(&mut w, "Page");
    click(&mut w, "Squares");
    click(&mut w, "Cream");
    let cream = Some([0xFB, 0xF3, 0xDC, 0xFF]);
    assert_eq!(papers(&w), [("grid".to_owned(), cream, 1)]);
    // A press beside the menu closes it and leaves no dot.
    drag(&mut w, &[(200.0, 550.0), (300.0, 550.0)]);
    assert!(w.query_by_label("Squares").is_none());
    assert_eq!(papers(&w)[0].2, 1);
    // The same when press and release come in one frame.
    click(&mut w, "Page");
    let button = |pressed| egui::Event::PointerButton {
        pos: egui::pos2(200.0, 550.0),
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let tap = [button(true), button(false)];
    w.input_mut().events.extend(tap);
    w.run_steps(4);
    assert!(w.query_by_label("Squares").is_none());
    assert_eq!(papers(&w)[0].2, 1);

    click(&mut w, "Page");
    click(&mut w, "New page");
    assert_eq!(papers(&w).len(), 2);
    assert_eq!(papers(&w)[1], ("grid".to_owned(), cream, 0));
    // The new page is shown now, so it is the one that moves up.
    click(&mut w, "Page");
    click(&mut w, "Move page up");
    assert_eq!(papers(&w)[0].2, 0);
    click(&mut w, "Page");
    click(&mut w, "On all pages");
    assert!(papers(&w).iter().all(|p| p.0 == "grid"), "nothing yet");
    click(&mut w, "Blank");
    assert!(papers(&w).iter().all(|p| p.0 == "blank"));
    click(&mut w, "Delete page");
    assert_eq!(papers(&w).len(), 1, "an empty page goes at once");
    assert_eq!(papers(&w)[0].2, 1);
    click(&mut w, "Page");
    click(&mut w, "New page");
    drag(&mut w, &[(200.0, 300.0), (300.0, 350.0)]);
    click(&mut w, "Page");
    click(&mut w, "Delete page");
    assert_eq!(papers(&w).len(), 2, "asks first");
    click(&mut w, "Delete with everything on it");
    assert_eq!(papers(&w).len(), 1);
    w.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    w.run_steps(2);
    assert_eq!(papers(&w).len(), 2);
}

#[test]
fn short_pages_are_chosen_by_touching_them() {
    use knowlify_core::ink::{Background, NewPage};
    let (dir, mut w) = window(&[("a.md", "A")]);
    let mut slides = Notebook::new().unwrap();
    let slide = |_| NewPage {
        width: 21_000,
        height: Some(5_000),
        background: Background::blank(),
        items: Vec::new(),
    };
    let pages = (0..3).map(slide).collect();
    slides.insert_pages(None, pages, true, 1).unwrap();
    let ids: Vec<_> = slides.pages().iter().map(|p| p.id.clone()).collect();
    fs::write(dir.path().join("S.knowlify"), slides.to_bytes().unwrap()).unwrap();
    w.state_mut().execute(Action::Open(note("S.knowlify")), 0.0);
    wait(&mut w, |app| app.pen.is_some());
    let left = |w: &Window| -> Vec<_> {
        let pages = w.state().shown_pen().unwrap().note.pages();
        pages.iter().map(|p| p.id.clone()).collect()
    };
    // The new page after the last one cannot be scrolled to the top, but it is the one meant.
    drag(&mut w, &[(200.0, 520.0), (210.0, 520.0)]);
    w.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    click(&mut w, "Page");
    click(&mut w, "New page");
    assert_eq!(left(&w)[..3], ids);
    click(&mut w, "Page");
    click(&mut w, "Delete page");
    assert_eq!(left(&w), ids);
}

/// The typed texts on the first page of the shown note, as they are in memory.
fn texts(note: &Notebook) -> Vec<knowlify_core::ink::TextBox> {
    let page = note.pages()[0];
    let text = |i: &knowlify_core::ink::Item| match &i.body {
        knowlify_core::ink::Body::Text(text) => Some(text.clone()),
        _ => None,
    };
    page.items().filter_map(text).collect()
}

/// Clicks at a place of the screen.
fn press(window: &mut Window, x: f32, y: f32) {
    drag(window, &[(x, y), (x, y)]);
}

fn key_in(window: &mut Window, text: &str) {
    window.event(egui::Event::Text(text.to_owned()));
    window.run_steps(2);
}

#[test]
fn text_is_typed_on_the_page_changed_and_saved() {
    let (dir, mut w) = drawn();
    let file = dir.path().join("Plan.knowlify");
    let on_disk = || texts(&Notebook::from_bytes(&fs::read(&file).unwrap()).unwrap());
    let shown = |w: &Window| texts(&w.state().shown_pen().unwrap().note);
    click(&mut w, "Text");
    press(&mut w, 200.0, 400.0);
    key_in(&mut w, "Hallo");
    assert_eq!(shown(&w).len(), 0);
    // Saving keeps the field open, and typing goes on in the same text.
    w.key_press_modifiers(Modifiers::COMMAND, Key::S);
    w.run_steps(2);
    saved(&mut w);
    assert_eq!(on_disk()[0].text, "Hallo");
    // The search knows it.
    w.state_mut().execute(Action::Search("hallo".into()), 0.0);
    wait(&mut w, |app| app.listed.len() == 1);
    assert_eq!(w.state().listed[0].path, note("Plan.knowlify"));
    key_in(&mut w, " Welt");
    click(&mut w, "Text");
    click(&mut w, "Large");
    click(&mut w, "Close");
    key_in(&mut w, "!");
    // Ctrl+Z takes back letters, not the whole text or a stroke.
    let strokes_before = w.state().shown_pen().unwrap().note.pages()[0]
        .items()
        .count();
    key_in(&mut w, "?");
    w.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    w.run_steps(2);
    let open = w.state().shown_pen().unwrap();
    let typing = open.typing.as_ref().expect("still typing");
    assert!("Hallo Welt!?".starts_with(&typing.text.text));
    assert_ne!(typing.text.text, "Hallo Welt!?");
    assert_eq!(open.note.pages()[0].items().count(), strokes_before);
    w.key_press_modifiers(Modifiers::COMMAND, Key::A);
    key_in(&mut w, "Hallo Welt!");
    // A click beside it ends typing.
    press(&mut w, 500.0, 200.0);
    assert!(w.state().shown_pen().unwrap().typing.is_none());
    let found = shown(&w);
    assert_eq!((found.len(), &*found[0].text), (1, "Hallo Welt!"));
    assert_eq!((found[0].size, found[0].line), (900, Some(1680)));

    // A click on it goes on; without letters it is gone. Leaving the note saves.
    press(&mut w, 210.0, 400.0);
    assert!(w.state().shown_pen().unwrap().typing.is_some());
    w.key_press_modifiers(Modifiers::COMMAND, Key::A);
    w.key_press(Key::Backspace);
    w.run_steps(2);
    click(&mut w, "Back");
    saved(&mut w);
    assert_eq!(on_disk().len(), 0);
}

#[test]
fn a_text_changed_on_another_device_while_typing_is_not_lost() {
    let (dir, mut w) = drawn();
    let file = dir.path().join("Plan.knowlify");
    let theirs = |text: &str| {
        let mut note = Notebook::from_bytes(&fs::read(&file).unwrap()).unwrap();
        let page = note.pages()[0].clone();
        let is_text =
            |i: &&knowlify_core::ink::Item| matches!(&i.body, knowlify_core::ink::Body::Text(_));
        let item = page.items().find(is_text).unwrap().id.clone();
        let mut typing = crate::typing::Typing::existing(&page, &item).unwrap();
        typing.set(text.to_owned());
        typing.put(&mut note, 5).unwrap();
        fs::write(&file, note.to_bytes().unwrap()).unwrap();
    };
    let typed = |w: &Window| {
        let typing = w.state().shown_pen().unwrap().typing.as_ref();
        typing.unwrap().text.text.clone()
    };
    click(&mut w, "Text");
    press(&mut w, 200.0, 400.0);
    key_in(&mut w, "A");
    w.state_mut().execute(Action::Save, 0.0);
    saved(&mut w);
    // Nothing new here: the field shows theirs, and typing goes on in it.
    theirs("A B");
    w.state_mut().execute(Action::Refresh, 0.0);
    wait(&mut w, |app| {
        let typing = app.shown_pen().unwrap().typing.as_ref();
        typing.is_none_or(|t| t.text.text == "A B")
    });
    w.key_press(Key::End);
    key_in(&mut w, "C");
    assert_eq!(typed(&w), "A BC");
    // Changed on both sides: both stay.
    theirs("other");
    w.state_mut().execute(Action::Refresh, 0.0);
    wait(&mut w, |app| {
        let typing = app.shown_pen().unwrap().typing.as_ref();
        typing.is_none_or(|t| t.item.is_none())
    });
    key_in(&mut w, "D");
    w.state_mut().execute(Action::Save, 0.0);
    saved(&mut w);
    let note = Notebook::from_bytes(&fs::read(&file).unwrap()).unwrap();
    let mut all: Vec<_> = texts(&note).into_iter().map(|t| t.text).collect();
    all.sort();
    assert_eq!(all, ["A BCD", "other"]);
}

#[test]
fn a_check_list_is_typed_and_ticked() {
    let (_dir, mut w) = drawn();
    let shown = |w: &Window| texts(&w.state().shown_pen().unwrap().note)[0].text.clone();
    click(&mut w, "Text");
    press(&mut w, 200.0, 400.0);
    click(&mut w, "Check box");
    key_in(&mut w, "Mil");
    // Away and back again: the cursor keeps its place in the word.
    click(&mut w, "Check box");
    click(&mut w, "Check box");
    key_in(&mut w, "ch");
    w.key_press(Key::Enter);
    w.run_steps(2);
    key_in(&mut w, "Brot");
    w.key_press(Key::Escape);
    w.run_steps(2);
    assert!(w.state().shown_pen().unwrap().typing.is_none());
    assert_eq!(shown(&w), "☐ Milch\n☐ Brot");
    let place = texts(&w.state().shown_pen().unwrap().note)[0].clone();
    assert!(place.x > 0);
    press(&mut w, 203.0, 400.0);
    assert_eq!(shown(&w), "☑ Milch\n☐ Brot");
    w.key_press_modifiers(Modifiers::COMMAND, Key::Z);
    w.run_steps(2);
    assert_eq!(shown(&w), "☐ Milch\n☐ Brot");
}

#[test]
fn strokes_from_another_device_and_mine_both_stay() {
    let (dir, mut w) = drawn();
    let file = dir.path().join("Plan.knowlify");
    let path = note("Plan.knowlify");
    let mut theirs = Notebook::from_bytes(&fs::read(&file).unwrap()).unwrap();
    let page = theirs.pages()[0].id.clone();
    let mut write = |at| {
        use knowlify_core::ink::{Point, Stroke, Tool};
        let line = Stroke::new(Tool::Pen, [0, 0, 0, 255], 60, vec![Point::default()]);
        theirs.add_stroke(&page, line, at).unwrap();
        fs::write(&file, theirs.to_bytes().unwrap()).unwrap();
    };
    // Found while saving.
    write(1);
    w.state_mut().execute(Action::Save, 0.0);
    saved(&mut w);
    assert_eq!(strokes(&fs::read(&file).unwrap()), 2);
    assert_eq!(
        w.state().shown_pen().unwrap().note.pages()[0]
            .items()
            .count(),
        2
    );
    // Found while looking, with something unsaved here.
    drag(&mut w, &[(200.0, 500.0), (300.0, 500.0)]);
    write(2);
    w.state_mut().execute(Action::Refresh, 0.0);
    wait(&mut w, |app| {
        app.pens[&path].note.pages()[0].items().count() == 4 || app.notice.is_some()
    });
    w.state_mut().execute(Action::Home, 0.0);
    saved(&mut w);
    assert_eq!(strokes(&fs::read(&file).unwrap()), 4);
}

#[test]
fn a_pen_note_left_unsaved_is_reported_and_saved_later() {
    let (dir, mut w) = drawn();
    let root = dir.path().to_owned();
    dir.close().unwrap();
    click(&mut w, "Back");
    wait(&mut w, |app| app.pens.values().all(|p| !p.saving));
    let notice = w.state().notice.clone().unwrap();
    assert!(notice.contains("Plan.knowlify is not saved"), "{notice}");
    // A new note of the same name must not hide it.
    w.state_mut().execute(Action::NewNote(NoteKind::Pen), 0.0);
    w.state_mut()
        .execute(Action::NewNoteName("Plan".to_owned()), 0.0);
    w.state_mut().execute(Action::CreateNote, 0.0);
    assert_eq!(w.state().pen, Some(note("Plan.knowlify")));
    w.state_mut().execute(Action::Home, 0.0);
    fs::create_dir(&root).unwrap();
    w.state_mut().execute(Action::Refresh, 0.0);
    saved(&mut w);
    assert_eq!(strokes(&fs::read(root.join("Plan.knowlify")).unwrap()), 1);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_cancelled_palm_does_not_stop_the_pen() {
    let (_dir, mut w) = drawn();
    let touch = |id, phase, x| egui::Event::Touch {
        device_id: egui::TouchDeviceId(0),
        id: egui::TouchId(id),
        phase,
        pos: egui::pos2(x, 500.0),
        force: Some(id as f32 / 10.0),
    };
    let button = |pressed| egui::Event::PointerButton {
        pos: egui::pos2(300.0, 500.0),
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let moved = egui::Event::PointerMoved(egui::pos2(300.0, 500.0));
    w.event(moved.clone());
    w.run_steps(2);
    use egui::TouchPhase::{Cancel, Start};
    // In one frame, as they come from the system.
    let press = [touch(4, Start, 300.0), moved.clone(), button(true)];
    w.input_mut().events.extend(press);
    w.run_steps(1);
    let palm = [touch(9, Start, 600.0), touch(9, Cancel, 600.0)];
    w.input_mut().events.extend(palm);
    w.run_steps(1);
    match &w.state().drawing {
        Some(Drawing::Ink { stroke, .. }) => assert_eq!(stroke.points[0].pressure, 400),
        other => panic!("{other:?}"),
    }
    let gone = [touch(4, Cancel, 300.0), egui::Event::PointerGone];
    w.input_mut().events.extend(gone);
    w.run_steps(1);
    assert!(w.state().drawing.is_none());
    let open = w.state().shown_pen().unwrap();
    assert_eq!(
        open.note.pages()[0].items().count(),
        1,
        "only the first stroke"
    );
}

#[test]
fn an_unsaved_pen_note_keeps_the_window_open() {
    let (dir, mut w) = drawn();
    let root = dir.path().to_owned();
    dir.close().unwrap();
    w.state_mut().leaving = Some(Leaving::Quit);
    w.run_steps(2);
    wait(&mut w, |app| app.pens.values().all(|p| !p.saving));
    assert!(!w.state().may_quit);
    w.get_by_label_contains("Plan.knowlify");
    fs::create_dir(&root).unwrap();
    w.state_mut().execute(Action::LeaveRetry, 0.0);
    saved(&mut w);
    assert!(w.state().may_quit);
    assert_eq!(strokes(&fs::read(root.join("Plan.knowlify")).unwrap()), 1);
    fs::remove_dir_all(root).unwrap();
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

#[test]
fn the_report_about_a_samsung_notes_file_is_shown_until_closed() {
    let (_dir, mut w) = window(&[("a.md", "A")]);
    w.state_mut().samsung_report = Some("Saved as Samsung Notes file: x.sdocx".to_owned());
    w.run_steps(2);
    w.get_by_label("Saved as Samsung Notes file: x.sdocx");
    click(&mut w, "Close");
    assert!(w.state().samsung_report.is_none());
}

#[test]
fn the_round_button_hides_no_note() {
    let names: Vec<String> = (10..70).map(|i| format!("n{i}.md")).collect();
    let files: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), "x")).collect();
    let (_dir, mut w) = window(&files);
    let last = w.state().listed.last().unwrap().path.title().to_owned();
    assert!(w.query_by_label(&last).is_none(), "further down");
    let first = w.state().listed[0].path.title().to_owned();
    w.get_by_label(&first).hover();
    w.run_steps(1);
    w.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -100_000.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    });
    w.run_steps(60);
    let tile = w.get_by_label(&last).rect();
    let button = w.get_by_label("New note").rect();
    assert!(tile.bottom() <= button.top(), "{tile} {button}");
}

fn listed(window: &Window) -> Vec<String> {
    let notes = window.state().found.iter();
    let mut notes: Vec<_> = notes.map(|n| n.path.to_string()).collect();
    notes.sort();
    notes
}

/// Types the name that is asked for.
fn answer(window: &mut Window, name: &str) {
    let typed = Action::Tidy(TidyStep::Typed(name.to_owned()));
    window.state_mut().execute(typed, 0.0);
    click(window, "OK");
}

/// A window with `a.md` and, in a folder, `S/b.md`.
fn with_folder() -> (tempfile::TempDir, Window) {
    let (dir, mut w) = window(&[("a.md", "A")]);
    fs::create_dir(dir.path().join("S")).unwrap();
    fs::write(dir.path().join("S/b.md"), "B").unwrap();
    w.state_mut().execute(Action::Refresh, 0.0);
    wait(&mut w, |app| app.all == 2);
    (dir, w)
}

#[test]
fn a_note_is_renamed_and_moved_and_stays_open_in_memory() {
    let (dir, mut w) = with_folder();
    open(&mut w, "a");
    write(&mut w, "A!");
    // Not while there is unsaved text.
    w.state_mut()
        .execute(Action::Tidy(TidyStep::Delete(note("a.md"))), 0.0);
    assert!(w.state().notice.as_ref().unwrap().contains("not saved yet"));
    click(&mut w, "Back");
    wait(&mut w, |app| app.notes.values().all(|n| !n.has_unsaved()));
    click(&mut w, "More: a");
    click(&mut w, "Rename…");
    answer(&mut w, "a/b");
    assert!(w.state().asked.as_ref().unwrap().error.is_some());
    answer(&mut w, "b");
    wait(&mut w, |app| app.asked.is_none());
    wait(&mut w, |app| {
        app.found.iter().any(|n| n.path == note("b.md"))
    });
    assert_eq!(listed(&w), ["S/b.md", "b.md"]);
    assert!(w.state().notes.contains_key(&note("b.md")));
    // Nothing is replaced.
    click(&mut w, "More: b");
    click(&mut w, "Move…");
    w.state_mut()
        .execute(Action::Tidy(TidyStep::Answer("S".to_owned())), 0.0);
    wait(&mut w, |app| {
        app.asked.as_ref().is_some_and(|a| a.error.is_some())
    });
    assert_eq!(read(&dir, "S/b.md"), "B");
    assert_eq!(read(&dir, "b.md"), "A!");
    click(&mut w, "Cancel");
    open(&mut w, "b");
    assert_eq!(text(&w), "A!");
    click(&mut w, "Undo");
    assert_eq!(text(&w), "A");
}

#[test]
fn a_deleted_note_comes_back_from_the_bin() {
    let (dir, mut w) = with_folder();
    click(&mut w, "More: a");
    click(&mut w, "Delete");
    wait(&mut w, |app| app.all == 1);
    assert!(!dir.path().join("a.md").exists());
    click(&mut w, "Bin");
    let in_bin = |app: &App| {
        let notes = app.bin.as_ref().and_then(|bin| bin.notes.as_ref());
        notes.map(Vec::len)
    };
    wait(&mut w, |app| in_bin(app) == Some(1));
    w.get_by_label("30 days left");
    click(&mut w, "Put back a");
    wait(&mut w, |app| in_bin(app) == Some(0));
    assert_eq!(read(&dir, "a.md"), "A");
    assert_eq!(listed(&w), ["S/b.md", "a.md"]);
    // For good only after asking.
    w.state_mut()
        .execute(Action::Tidy(TidyStep::Delete(note("a.md"))), 0.0);
    wait(&mut w, |app| app.all == 1);
    w.state_mut().execute(Action::Tidy(TidyStep::ShowBin), 0.0);
    wait(&mut w, |app| in_bin(app) == Some(1));
    click(&mut w, "Empty the bin…");
    click(&mut w, "Cancel");
    assert_eq!(in_bin(w.state()), Some(1));
    click(&mut w, "Empty the bin…");
    click(&mut w, "Delete for good");
    wait(&mut w, |app| in_bin(app) == Some(0));
    click(&mut w, "Folders");
    w.get_by_label("S, folder");
}

#[test]
fn folders_are_made_renamed_and_deleted() {
    let (dir, mut w) = with_folder();
    click(&mut w, "S, folder");
    click(&mut w, "More");
    click(&mut w, "New folder…");
    answer(&mut w, "Leer");
    wait(&mut w, |app| app.folders.contains_key("S/Leer"));
    w.get_by_label("Leer, folder");
    click(&mut w, "More");
    click(&mut w, "Rename folder…");
    answer(&mut w, "Schule");
    wait(&mut w, |app| app.folders.contains_key("Schule/Leer"));
    assert_eq!(w.state().folder.as_deref(), Some("Schule"));
    assert_eq!(listed(&w), ["Schule/b.md", "a.md"]);
    fs::write(dir.path().join("Schule/bild.png"), "x").unwrap();
    click(&mut w, "More");
    click(&mut w, "Delete folder…");
    click(&mut w, "Delete folder");
    wait(&mut w, |app| app.all == 1);
    // Other files are not touched, and the user is told.
    assert!(dir.path().join("Schule/bild.png").exists());
    assert!(w.state().asked.as_ref().unwrap().error.is_some());
    click(&mut w, "Cancel");
    fs::remove_file(dir.path().join("Schule/bild.png")).unwrap();
    click(&mut w, "More");
    click(&mut w, "Delete folder…");
    click(&mut w, "Delete folder");
    wait(&mut w, |app| app.folders.is_empty());
    assert!(!dir.path().join("Schule").exists());
    assert_eq!(w.state().folder.as_deref(), Some(""));
}

#[test]
fn an_open_menu_stays_with_its_note() {
    let (dir, mut w) = with_folder();
    click(&mut w, "All notes");
    click(&mut w, "More: a");
    // Another note comes first now.
    fs::write(dir.path().join("S/b.md"), "B, and newer").unwrap();
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
    let file = fs::File::options()
        .write(true)
        .open(dir.path().join("S/b.md"));
    file.unwrap().set_modified(later).unwrap();
    w.state_mut().execute(Action::Refresh, 0.0);
    wait(&mut w, |app| app.listed[0].path == note("S/b.md"));
    w.run();
    // Closed or still that of the same note, but never that of the other one.
    if w.query_by_label("Delete").is_some() {
        click(&mut w, "Delete");
        wait(&mut w, |app| app.all == 1);
    }
    assert!(dir.path().join("S/b.md").exists());
}

#[test]
fn marked_text_becomes_a_linked_note() {
    let before = "Vorher\n\nDer Drache\nist grün.\n\nNachher";
    let (dir, mut w) = window(&[("a.md", before), ("Der Drache.md", "schon da")]);
    open(&mut w, "a");
    let start = "Vorher\n\n".chars().count();
    let end = start + "Der Drache\nist grün.\n".chars().count();
    w.state_mut().execute(Action::Extract(start..end), 1.0);
    wait(&mut w, |app| app.extract.is_none());
    // No file is replaced, so it has a number.
    assert_eq!(text(&w), "Vorher\n\n[[Der Drache 2]]\n\nNachher");
    assert_eq!(read(&dir, "Der Drache 2.md"), "Der Drache\nist grün.\n");
    assert_eq!(read(&dir, "Der Drache.md"), "schon da");
    click(&mut w, "Undo");
    assert_eq!(text(&w), before);
    assert!(dir.path().join("Der Drache 2.md").exists());
}

#[test]
fn text_changed_meanwhile_is_not_replaced_by_a_link() {
    let (dir, mut w) = window(&[("a.md", "eins zwei")]);
    open(&mut w, "a");
    w.state_mut().execute(Action::Extract(0..4), 1.0);
    w.state_mut().execute(Action::Edit("zwei".to_owned()), 1.0);
    wait(&mut w, |app| app.extract.is_none());
    assert_eq!(text(&w), "zwei");
    assert_eq!(read(&dir, "eins.md"), "eins\n");
}

#[test]
fn the_button_takes_what_is_marked_in_the_window() {
    let (dir, mut w) = window(&[("C# a/a.md", "eins zwei"), ("C# a/zwei.md", "schon da")]);
    click(&mut w, "All notes");
    open(&mut w, "a");
    let field = w
        .get_by_role(egui::accesskit::Role::MultilineTextInput)
        .rect();
    w.drag_at(field.left_top() + egui::vec2(2.0, 8.0));
    w.run();
    w.hover_at(field.left_top() + egui::vec2(300.0, 8.0));
    w.run();
    w.drop_at(field.left_top() + egui::vec2(300.0, 8.0));
    w.run();
    click(&mut w, "New note from the marked text");
    wait(&mut w, |app| app.extract.is_none());
    w.run();
    // A `#` in the folder's name would end the link.
    assert_eq!(text(&w), "[[eins zwei]]");
    assert_eq!(read(&dir, "C# a/eins zwei.md"), "eins zwei\n");
}

#[test]
fn a_text_on_a_page_is_moved_by_its_handle() {
    let (_dir, mut w) = drawn();
    let text_of = |w: &Window| {
        let typing = w.state().shown_pen().unwrap().typing.as_ref();
        typing.map(|t| (t.text.x, t.text.y, t.text.text.clone()))
    };
    click(&mut w, "Text");
    press(&mut w, 200.0, 400.0);
    key_in(&mut w, "Hallo");
    let before = text_of(&w).unwrap();
    let handle = w.get_by_label("Move text").rect().center();
    w.drag_at(handle);
    w.run_steps(2);
    w.hover_at(handle + egui::vec2(60.0, 40.0));
    w.run_steps(2);
    w.drop_at(handle + egui::vec2(60.0, 40.0));
    w.run_steps(2);
    let after = text_of(&w).unwrap();
    assert!(after.0 > before.0 && after.1 > before.1, "{after:?}");
    // Typing goes on in it, also after only a click on the handle, and a click beside it ends that.
    press(&mut w, handle.x + 60.0, handle.y + 40.0);
    w.run_steps(2);
    key_in(&mut w, "!");
    assert!(text_of(&w).unwrap().2.contains('!'));
    press(&mut w, 200.0, 400.0);
    assert_eq!(text_of(&w), None);
    let note = &w.state().shown_pen().unwrap().note;
    assert_eq!((texts(note)[0].x, texts(note)[0].y), (after.0, after.1));
}

/// The first place of every stroke on the first page, and its colour.
fn starts(w: &Window) -> Vec<([i32; 2], [u8; 4])> {
    let note = &w.state().shown_pen().unwrap().note;
    let start = |i: &knowlify_core::ink::Item| match &i.body {
        knowlify_core::ink::Body::Stroke(s) => Some(([s.points[0].x, s.points[0].y], s.color)),
        _ => None,
    };
    note.pages()[0].items().filter_map(start).collect()
}

fn chosen(w: &Window) -> usize {
    w.state().choice.as_ref().map_or(0, |c| c.ids.len())
}

#[test]
fn the_lasso_chooses_moves_and_changes_things() {
    let (_dir, mut w) = drawn();
    let first = starts(&w)[0];
    click(&mut w, "Lasso");
    let around = [
        (180.0, 270.0),
        (430.0, 270.0),
        (430.0, 380.0),
        (180.0, 380.0),
    ];
    drag(&mut w, &around);
    assert_eq!(chosen(&w), 1);
    // Inside of the frame it is moved, in one undo step. Evened out, the line reaches down to 312 only.
    drag(&mut w, &[(300.0, 306.0), (320.0, 360.0), (350.0, 420.0)]);
    let moved = starts(&w)[0];
    assert!(
        moved.0[0] > first.0[0] && moved.0[1] > first.0[1],
        "{first:?} to {moved:?}"
    );
    click(&mut w, "Undo");
    assert_eq!(starts(&w), [first]);
    assert_eq!(chosen(&w), 1, "still chosen");
    click(&mut w, "Quick colour 3");
    assert_eq!(starts(&w)[0].1, [0xD3, 0x2F, 0x2F, 255]);
    w.key_press_modifiers(Modifiers::COMMAND, Key::D);
    w.run_steps(2);
    assert_eq!((starts(&w).len(), chosen(&w)), (2, 1), "the copy is chosen");
    w.key_press(Key::Delete);
    w.run_steps(2);
    assert_eq!((starts(&w).len(), chosen(&w)), (1, 0));
    w.key_press_modifiers(Modifiers::COMMAND, Key::A);
    w.run_steps(2);
    assert_eq!(chosen(&w), 1);
    w.key_press(Key::Escape);
    w.run_steps(2);
    assert_eq!(chosen(&w), 0);
    // A click on the line is enough; beside everything it chooses nothing.
    press(&mut w, 300.0, 312.0);
    assert_eq!(chosen(&w), 1);
    press(&mut w, 500.0, 560.0);
    assert_eq!(chosen(&w), 0);
    assert_eq!(starts(&w).len(), 1, "clicks leave no dots");
}

#[test]
fn things_are_copied_into_another_note() {
    let (_dir, mut w) = drawn();
    click(&mut w, "Lasso");
    w.key_press_modifiers(Modifiers::COMMAND, Key::A);
    w.run_steps(2);
    w.event(egui::Event::Copy);
    w.run_steps(2);
    click(&mut w, "Back");
    click(&mut w, "New note");
    w.state_mut()
        .execute(Action::NewNoteName("Zwei".to_owned()), 0.0);
    click(&mut w, "Create");
    wait(&mut w, |app| app.pen == Some(note("Zwei.knowlify")));
    assert_eq!((starts(&w).len(), chosen(&w)), (0, 0));
    // What another program copied since is not ours.
    w.event(egui::Event::Paste("something else".to_owned()));
    w.run_steps(2);
    assert_eq!(starts(&w).len(), 0);
    w.event(egui::Event::Paste("[Knowlify drawing]".to_owned()));
    w.run_steps(2);
    assert_eq!((starts(&w).len(), chosen(&w)), (1, 1));
    click(&mut w, "Paste");
    assert_eq!(starts(&w).len(), 2);
    w.event(egui::Event::Cut);
    w.run_steps(2);
    assert_eq!(starts(&w).len(), 1);
}

#[test]
fn a_copy_at_the_lower_edge_stays_on_the_page() {
    use knowlify_core::ink::{Background, Body, NewPage, Point, Stroke, Tool};
    let (_dir, mut w) = drawn();
    let places = [1_000, 9_000].map(|x| Point {
        x,
        y: 29_500,
        ..Point::default()
    });
    let stroke = Stroke::new(Tool::Pen, [0, 0, 0, 255], 63, places.to_vec());
    let page = NewPage {
        width: 21_000,
        height: Some(29_700),
        background: Background::blank(),
        items: vec![Body::Stroke(Arc::new(stroke))],
    };
    let note = Notebook::from_pages(vec![page], Default::default(), 0).unwrap();
    let path = w.state().pen.clone().unwrap();
    *w.state_mut().pens.get_mut(&path).unwrap().note = note;
    click(&mut w, "Lasso");
    w.key_press_modifiers(Modifiers::COMMAND, Key::A);
    w.run_steps(2);
    click(&mut w, "Duplicate");
    let heights: Vec<i32> = starts(&w).iter().map(|s| s.0[1]).collect();
    assert_eq!(heights, [29_500, 28_800]);
}

/// Inserts these files as if they had been dropped on the window.
fn insert(w: &mut Window, files: Vec<std::path::PathBuf>) {
    let page = w.state().shown_pen().unwrap().note.pages()[0].id.clone();
    let source = crate::insert::Source::Files(files);
    w.state_mut()
        .execute(Action::Insert(source, page, [10_500, 9_000]), 0.0);
    take_inserted(w);
}

fn take_inserted(w: &mut Window) {
    let inserting = &mut w.state_mut().inserting[0];
    let found = inserting.found.recv_timeout(Duration::from_secs(20));
    let (tx, rx) = mpsc::channel();
    tx.send(found.expect("an answer")).unwrap();
    inserting.found = rx;
    w.run_steps(3);
}

#[test]
fn pictures_and_pdfs_are_inserted() {
    use knowlify_core::ink::Body;
    let (dir, mut w) = drawn();
    let others = tempfile::tempdir().unwrap();
    let picture = others.path().join("a.png");
    image::RgbImage::new(40, 20).save(&picture).unwrap();
    let pdf = others.path().join("b.pdf");
    fs::write(&pdf, crate::pictures::tests::red_pdf()).unwrap();

    insert(&mut w, vec![picture.clone(), pdf.clone()]);
    let pages = |w: &Window| -> Vec<Vec<Body>> {
        let note = &w.state().shown_pen().unwrap().note;
        let bodies = |p: &&knowlify_core::ink::Page| p.items().map(|i| i.body.clone()).collect();
        note.pages().iter().map(bodies).collect()
    };
    let now = pages(&w);
    let ([_, Body::Picture(a)], [Body::Picture(b)]) = (&now[0][..], &now[1][..]) else {
        panic!("{now:?}");
    };
    // Six tenths of the page wide, its middle in the middle of the window.
    assert_eq!([a.x, a.y], [4_200, 9_000 - 3_150]);
    assert_eq!([a.width, a.height], [12_600, 6_300]);
    assert_eq!((b.page, b.width), (Some(0), 7_056));
    assert_eq!(chosen(&w), 1, "the picture can be moved at once");
    w.key_press_modifiers(Modifiers::COMMAND, Key::S);
    w.run_steps(2);
    saved(&mut w);
    let file = fs::read(dir.path().join("Plan.knowlify")).unwrap();
    assert_eq!(Notebook::from_bytes(&file).unwrap().pages().len(), 2);

    // Each one is an undo step.
    click(&mut w, "Undo");
    assert_eq!(pages(&w).len(), 1);
    click(&mut w, "Undo");
    assert_eq!(pages(&w)[0].len(), 1);

    fs::write(&picture, "no picture").unwrap();
    insert(&mut w, vec![picture]);
    let notice = w.state().notice.clone().unwrap();
    assert!(notice.starts_with("Not inserted: a.png: "), "{notice}");

    // An empty note becomes the PDF.
    click(&mut w, "Undo");
    insert(&mut w, vec![pdf.clone()]);
    assert_eq!(pages(&w).len(), 1);
    click(&mut w, "Undo");
    // But not if a picture goes on its page.
    let picture = others.path().join("c.png");
    image::RgbImage::new(40, 20).save(&picture).unwrap();
    insert(&mut w, vec![pdf, picture]);
    assert_eq!(pages(&w).iter().map(Vec::len).collect::<Vec<_>>(), [1, 1]);
}

#[test]
fn a_copied_picture_is_pasted() {
    let (_dir, mut w) = drawn();
    let image = egui::ColorImage::filled([8, 8], egui::Color32::RED);
    w.event(egui::Event::PasteImage(Arc::new(image)));
    w.run_steps(1);
    take_inserted(&mut w);
    assert_eq!(chosen(&w), 1);
    // What is being drawn is finished first.
    let page = w.state().shown_pen().unwrap().note.pages()[0].id.clone();
    let point = knowlify_core::ink::Point::default();
    let begin = Action::Draw(PenMove::Loop(page.clone(), point, None));
    w.state_mut().execute(begin, 0.0);
    let picture = Arc::new(egui::ColorImage::filled([8, 8], egui::Color32::BLUE));
    let source = crate::insert::Source::Image(picture);
    w.state_mut()
        .execute(Action::Insert(source, page, [0, 0]), 0.0);
    w.state_mut().take_inserts(0.0);
    assert_eq!(w.state().inserting.len(), 1);
    w.state_mut().execute(Action::Draw(PenMove::Cancel), 0.0);
    take_inserted(&mut w);
    assert!(w.state().inserting.is_empty());
    // Nothing is lost or put elsewhere if the note is left meanwhile.
    let page = w.state().shown_pen().unwrap().note.pages()[0].id.clone();
    let source = crate::insert::Source::Files(Vec::new());
    w.state_mut()
        .execute(Action::Insert(source, page, [0, 0]), 0.0);
    click(&mut w, "Back");
    assert!(w.state().notice.is_none());
}

#[test]
fn a_very_large_text_is_shown_but_not_edited() {
    let text = "A line of a very large text.\n".repeat(200_000);
    let (dir, mut w) = window(&[("Large.md", &text), ("Small.md", "small")]);
    open(&mut w, "Large");
    wait(&mut w, |app| app.current.is_some());
    assert!(w.query_by_label_contains("very large (5 MB)").is_some());
    assert!(w
        .query_by_role(egui::accesskit::Role::MultilineTextInput)
        .is_none());
    let rows = w.get_all_by_label("A line of a very large text.").count();
    assert!((5..200).contains(&rows), "only what is in view: {rows}");
    assert_eq!(
        fs::read_to_string(dir.path().join("Large.md")).unwrap(),
        text
    );

    open(&mut w, "Small");
    wait(&mut w, |app| app.current == Some(note("Small.md")));
    w.state_mut().execute(Action::Edit(text.clone()), 1.0);
    w.run_steps(2);
    assert!(w.query_by_label_contains("very large (5 MB)").is_some());
    click(&mut w, "Undo");
    assert!(w.query_by_label_contains("very large").is_none());
}

#[test]
fn a_very_large_copied_text_is_not_pasted() {
    let (_dir, mut w) = window(&[("Small.md", "small")]);
    open(&mut w, "Small");
    wait(&mut w, |app| app.current.is_some());
    w.get_by_role(egui::accesskit::Role::MultilineTextInput)
        .focus();
    w.run_steps(2);
    w.event(egui::Event::Paste("x".repeat(6 * 1024 * 1024)));
    w.run_steps(2);
    let text = |w: &Window| w.state().notes[&note("Small.md")].doc.text().to_owned();
    assert_eq!(text(&w), "small");
    assert!(w.query_by_label_contains("too large to paste").is_some());
    w.event(egui::Event::Paste(" and".to_owned()));
    w.run_steps(2);
    assert!(text(&w).contains(" and"));
}

#[test]
fn what_is_being_inserted_follows_its_note_and_holds_the_window() {
    let (_dir, mut w) = drawn();
    let page = w.state().shown_pen().unwrap().note.pages()[0].id.clone();
    let picture = Arc::new(egui::ColorImage::filled([8, 8], egui::Color32::RED));
    let source = crate::insert::Source::Image(picture);
    let app = w.state_mut();
    app.execute(Action::Insert(source, page, [9_000, 9_000]), 0.0);

    app.leaving = Some(Leaving::Quit);
    app.try_leave();
    assert!(app.leaving.is_none() && !app.may_quit);
    assert!(app.notice.take().unwrap().contains("still being inserted"));
    assert!(!app.holds_inserts(), "only once");

    let to = note("Other.knowlify");
    let from = app.pen.clone().unwrap();
    let open = app.pens.remove(&from).unwrap();
    app.pens.insert(to.clone(), open);
    app.pen = Some(to.clone());
    app.inserts_follow(|path| (*path == from).then(|| to.clone()));
    take_inserted(&mut w);
    assert!(w.state().notice.is_none());
    assert_eq!(chosen(&w), 1);
}

#[test]
fn a_picture_is_not_pasted_while_typing() {
    let (_dir, mut w) = drawn();
    click(&mut w, "Text");
    press(&mut w, 200.0, 400.0);
    key_in(&mut w, "Hallo");
    let image = egui::ColorImage::filled([8, 8], egui::Color32::RED);
    w.event(egui::Event::PasteImage(Arc::new(image)));
    w.run_steps(2);
    assert!(w.state().inserting.is_empty());
}

#[test]
fn notes_are_pinned_and_folders_coloured() {
    let (_dir, mut w) = with_folder();
    let settings = tempfile::tempdir().unwrap();
    w.state_mut().settings = Some(settings.path().to_owned());
    let marks = || fs::read_to_string(settings.path().join("marks.txt")).unwrap_or_default();
    w.state_mut().execute(Action::ShowFolder(None), 0.0);
    w.run_steps(2);
    let first = |w: &Window| w.state().listed[0].path.to_string();
    let last = w.state().listed[1].path.clone();
    let title = last.title().to_owned();
    click(&mut w, &format!("More: {title}"));
    click(&mut w, "Pin to the top");
    assert_eq!(first(&w), last.as_str());
    wait(&mut w, |_| marks().ends_with(&format!("\npin {last}\n")));
    // It comes back pinned from the bin.
    w.state_mut()
        .execute(Action::Tidy(TidyStep::Delete(last.clone())), 0.0);
    wait(&mut w, |app| app.all == 1);
    click(&mut w, "Bin");
    wait(&mut w, |app| {
        app.bin.as_ref().is_some_and(|b| b.notes.is_some())
    });
    click(&mut w, &format!("Put back {title}"));
    wait(&mut w, |app| app.all == 2);
    assert_eq!(first(&w), last.as_str());
    // Another vault has its own.
    let (root, other) = (
        w.state().vault.clone().unwrap(),
        tempfile::tempdir().unwrap(),
    );
    w.state_mut().open_vault(other.path().to_owned());
    assert!(!w.state().marks.is_pinned(last.as_str()));
    w.state_mut().open_vault(root);
    wait(&mut w, |app| app.all == 2);
    assert!(w.state().marks.is_pinned(last.as_str()));

    w.state_mut()
        .execute(Action::ShowFolder(Some("S".to_owned())), 0.0);
    w.run_steps(2);
    click(&mut w, "More");
    click(&mut w, "Folder colour");
    click(&mut w, "Green");
    assert_eq!(w.state().marks.color("S"), Some([0x2E, 0x7D, 0x32]));
    click(&mut w, "More");
    click(&mut w, "Rename folder…");
    answer(&mut w, "T");
    wait(&mut w, |app| app.folders.contains_key("T"));
    assert!(w.state().marks.color("T").is_some());
    click(&mut w, "More");
    click(&mut w, "Folder colour");
    click(&mut w, "Usual colour");
    assert_eq!(w.state().marks.color("T"), None);
}

#[test]
fn all_pages_are_shown_small_to_go_to_one() {
    let (_dir, mut w) = drawn();
    click(&mut w, "Page");
    click(&mut w, "New page");
    let id = |w: &Window, i: usize| w.state().shown_pen().unwrap().note.pages()[i].id.clone();
    let shown = |w: &Window| {
        w.ctx
            .data(|d| d.get_temp::<Id>(egui::Id::unique("shown page")))
    };
    w.run_steps(8);
    assert_eq!(shown(&w), Some(id(&w, 1)));
    click(&mut w, "All pages");
    click(&mut w, "Go to page 1");
    w.run_steps(8);
    assert_eq!(shown(&w), Some(id(&w, 0)));
    click(&mut w, "Go to page 2");
    w.run_steps(8);
    assert_eq!(shown(&w), Some(id(&w, 1)));
    click(&mut w, "All pages");
    assert!(w.query_by_label("Go to page 1").is_none());
}

#[test]
fn a_pen_note_has_the_whole_screen() {
    let (_dir, mut w) = drawn();
    click(&mut w, "Full screen");
    assert!(w.state().is_full);
    assert!(w.query_by_label("Back").is_none());
    click(&mut w, "Leave full screen");
    assert!(!w.state().is_full);
    w.key_press(Key::F11);
    w.run_steps(2);
    assert!(w.state().is_full);
    // First the question is left.
    w.key_press_modifiers(Modifiers::COMMAND, Key::N);
    w.run_steps(2);
    w.key_press(Key::Escape);
    w.run_steps(2);
    assert!(w.state().new_note.is_none() && w.state().is_full);
    w.key_press(Key::Escape);
    w.run_steps(2);
    assert!(!w.state().is_full);
    w.get_by_label("Back");
    // The list of notes is never shown without its window.
    w.key_press(Key::F11);
    w.run_steps(2);
    w.state_mut().execute(Action::Home, 0.0);
    assert!(!w.state().is_full);
}

#[test]
fn the_window_speaks_german() {
    let (_dir, mut w) = window(&[("a.md", "A")]);
    let settings = tempfile::tempdir().unwrap();
    w.state_mut().settings = Some(settings.path().to_owned());
    click(&mut w, "Settings…");
    click(&mut w, "Deutsch");
    w.get_by_label("Einstellungen");
    click(&mut w, "Schließen");
    w.get_by_label("Papierkorb");
    w.get_by_label("1 Notiz");
    wait(&mut w, |_| {
        let file = fs::read_to_string(settings.path().join("language.txt"));
        file.is_ok_and(|name| name == "de")
    });
}

#[test]
fn notes_are_sorted_as_the_user_likes() {
    let (_dir, mut w) = window(&[("b.md", "1"), ("A.md", "2"), ("c.md", "3")]);
    let settings = tempfile::tempdir().unwrap();
    w.state_mut().settings = Some(settings.path().to_owned());
    let titles = |w: &Window| -> Vec<String> {
        let listed = w.state().listed.iter();
        listed.map(|n| n.path.title().to_owned()).collect()
    };
    click(&mut w, "More");
    click(&mut w, "Sort");
    click(&mut w, "By name");
    assert_eq!(titles(&w), ["A", "b", "c"]);
    wait(&mut w, |_| {
        let file = fs::read_to_string(settings.path().join("sorting.txt"));
        file.is_ok_and(|word| word == "title")
    });
    w.state_mut().execute(Action::Sort(Sorting::Oldest), 0.0);
    let mut oldest = titles(&w);
    w.state_mut().execute(Action::Sort(Sorting::Newest), 0.0);
    let times = |w: &Window| w.state().listed.iter().map(|n| n.stamp).collect::<Vec<_>>();
    assert!(times(&w)
        .windows(2)
        .all(|t| t[0].unwrap().modified >= t[1].unwrap().modified));
    oldest.sort();
    assert_eq!(oldest, ["A", "b", "c"]);
}
