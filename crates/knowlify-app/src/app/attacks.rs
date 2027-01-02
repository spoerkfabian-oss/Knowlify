//! Attacks on the whole window: damaged notes, absurd numbers and random clicks. Nothing may crash or hang.

use std::fs;
use std::io::{Cursor, Write as _};
use std::time::{Duration, Instant};

use egui::{Key, Modifiers};
use egui_kittest::Harness;
use serde_json::{json, Value};

use super::*;
use crate::pen_case::Held;

/// Random numbers, the same in every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides as u64) as usize
    }

    fn pick<T: Clone>(&mut self, from: &[T]) -> T {
        from[self.roll(from.len())].clone()
    }

    /// A coordinate, often an absurd one.
    fn place(&mut self) -> i64 {
        let odd = [
            0,
            1,
            -1,
            5000,
            i32::MAX.into(),
            i32::MIN.into(),
            21_000,
            -40,
        ];
        match self.roll(3) {
            0 => self.pick(&odd),
            _ => self.roll(25_000) as i64,
        }
    }

    fn size(&mut self) -> i64 {
        let odd = [0, 1, 7, u32::MAX.into(), i32::MAX.into(), 2_500_000_000];
        match self.roll(3) {
            0 => self.pick(&odd),
            _ => self.roll(9_000) as i64,
        }
    }
}

fn zip(parts: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in parts {
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file(name.as_str(), options).unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn item(dice: &mut Dice, n: usize) -> Value {
    let id = format!("i{n}");
    let color = dice.pick(&["ff0000ff", "00000000", "000000ff", "ffffff01"]);
    let mut item = match dice.roll(3) {
        0 => {
            let count = dice.pick(&[0, 1, 2, 3, 40]);
            let mut row = || (0..count).map(|_| dice.place()).collect::<Vec<_>>();
            let (x, y, p, t) = (row(), row(), row(), row());
            let tool = dice.pick(&["pen", "marker"]);
            let nib = dice.pick(&["fountain", "ball", "calligraphy", "pencil", "?"]);
            json!({"type": "stroke", "tool": tool, "nib": nib, "color": color,
                "width": dice.size(), "x": x, "y": y, "p": p, "t": t})
        }
        1 => {
            let text = dice.pick(&[
                "",
                "Hallo",
                "☐ a\n☑ b\n",
                "\u{202e}\u{0}\u{feff}👩‍👩‍👧",
                "a b c d e f g",
            ]);
            let text = text.repeat(dice.pick(&[1, 1, 300]));
            json!({"type": "text", "x": dice.place(), "y": dice.place(), "width": dice.size(),
                "size": dice.size(), "line": dice.size(), "color": color, "text": text})
        }
        _ => {
            let media = dice.pick(&["media/a.png", "media/b.pdf", "media/none", "../x"]);
            let edge: Vec<i64> = (0..4).map(|_| dice.size()).collect();
            let mut item = json!({"type": "picture", "x": dice.place(), "y": dice.place(), "width": dice.size(),
                "height": dice.size(), "angle": dice.place(), "media": media, "crop": edge});
            if dice.roll(2) == 0 {
                item["page"] = json!(dice.size());
            }
            item
        }
    };
    (item["id"], item["rev"], item["at"]) = (json!(id), json!(dice.size()), json!(dice.place()));
    item
}

fn note(dice: &mut Dice) -> Vec<u8> {
    let mut parts = Vec::new();
    let mut entries = Vec::new();
    for n in 0..1 + dice.roll(4) {
        let id = format!("p{n}");
        entries.push(json!({"id": id, "pos": dice.place(), "rev": dice.size()}));
        let items: Vec<Value> = (0..dice.roll(12)).map(|n| item(dice, n)).collect();
        let kind = dice.pick(&["ruled", "grid", "dots", "blank", "?"]);
        let mut page = json!({"id": id, "width": dice.size(), "items": items,
            "background": {"kind": kind, "spacing": dice.size()}});
        if dice.roll(2) == 0 {
            page["height"] = json!(dice.size());
        }
        parts.push((format!("pages/{id}.json"), page.to_string().into_bytes()));
    }
    let head = json!({"format": "knowlify-note", "version": 1, "id": "n", "pages": entries});
    parts.push(("note.json".to_owned(), head.to_string().into_bytes()));
    parts.push(("media/a.png".to_owned(), b"\x89PNG broken".to_vec()));
    parts.push(("media/b.pdf".to_owned(), b"%PDF-1.4 broken".to_vec()));
    zip(&parts)
}

/// How many rounds: more with `KNOWLIFY_ROUNDS`.
fn rounds(usual: usize) -> usize {
    let asked = std::env::var("KNOWLIFY_ROUNDS").ok();
    asked.and_then(|n| n.parse().ok()).unwrap_or(usual)
}

/// Where the random numbers begin: `KNOWLIFY_FIRST` tries others.
fn first() -> u64 {
    let asked = std::env::var("KNOWLIFY_FIRST").ok();
    asked.and_then(|n| n.parse().ok()).unwrap_or(0)
}

fn press(window: &mut Harness<App>, at: egui::Pos2, pressed: bool) {
    window.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
}

/// Does something a hand could do, right of and below `from`.
fn act(window: &mut Harness<App>, dice: &mut Dice, from: [usize; 2]) {
    let spot = |dice: &mut Dice| {
        let (x, y) = (dice.roll(800 - from[0]), dice.roll(600 - from[1]));
        egui::pos2((from[0] + x) as f32, (from[1] + y) as f32)
    };
    let at = spot(dice);
    match dice.roll(8) {
        0..=3 => {
            window.event(egui::Event::PointerMoved(at));
            window.step();
            press(window, at, true);
            window.step();
            let mut end = at;
            for _ in 0..dice.roll(4) {
                end = spot(dice);
                window.event(egui::Event::PointerMoved(end));
                window.step();
            }
            press(window, end, false);
        }
        4 => {
            let keys = [
                Key::Escape,
                Key::Delete,
                Key::Enter,
                Key::Tab,
                Key::Backspace,
                Key::ArrowDown,
            ];
            window.key_press(dice.pick(&keys));
        }
        5 => {
            let keys = [
                Key::Z,
                Key::Y,
                Key::S,
                Key::A,
                Key::C,
                Key::X,
                Key::N,
                Key::V,
            ];
            window.key_press_modifiers(Modifiers::COMMAND, dice.pick(&keys));
        }
        6 => {
            let text = dice.pick(&["a", "ß", "[[", "☐ ", "👩‍👩‍👧", "\u{202e}"]);
            window.event(egui::Event::Text(text.to_owned()));
        }
        _ => window.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, dice.roll(900) as f32 - 450.0),
            modifiers: Modifiers::NONE,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        }),
    }
    window.step();
}

/// Makes triangles of what is shown, as the real window does.
fn draw(window: &Harness<App>) {
    let shapes = window.output().shapes.clone();
    window.ctx.tessellate(shapes, 1.0);
}

#[test]
fn notes_with_absurd_numbers_are_shown() {
    for round in 0..rounds(25) {
        let mut dice = Dice(0x9e37_79b9_7f4a_7c15 ^ (first() + round as u64 + 1));
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("Bad.knowlify"), note(&mut dice)).unwrap();
        let mut app = App::new(egui::Context::default(), None);
        app.open_vault(dir.path().to_owned());
        let path = NotePath::existing("Bad.knowlify").unwrap();
        app.execute(Action::Open(path), 0.0);
        let mut window = Harness::new_ui_state(|ui, app: &mut App| app.frame(ui), app);
        let begin = Instant::now();
        while window.state().pen.is_none() && begin.elapsed() < Duration::from_secs(5) {
            window.step();
        }
        assert!(window.state().shown_pen().is_some(), "round {round}");
        for _ in 0..30 {
            if dice.roll(5) == 0 {
                let held = [
                    Held::Pen,
                    Held::Eraser,
                    Held::Text,
                    Held::Lasso,
                    Held::Lasso,
                ];
                let mut case = window.state().pen_case.clone();
                case.held = dice.pick(&held);
                window.state_mut().execute(Action::PickPen(case), 0.0);
            }
            let begin = Instant::now();
            // Only on the page: a button may open a file dialog of the system.
            act(&mut window, &mut dice, [320, 140]);
            draw(&window);
            let time = begin.elapsed();
            assert!(time < Duration::from_secs(5), "round {round}: {time:?}");
        }
        // Whatever was done to it: the file on the disk opens again.
        drop(window);
        for file in fs::read_dir(dir.path()).unwrap() {
            let file = file.unwrap().path();
            if file.extension().is_some_and(|e| e == "knowlify") {
                let note = Notebook::from_bytes(&fs::read(&file).unwrap());
                assert!(note.is_ok(), "round {round}: {:?}", note.err());
            }
        }
    }
}

/// Not among the usual tests: a click may open a file dialog of the system.
#[test]
#[ignore = "opens dialogs; run with --ignored"]
fn random_clicks_and_keys_harm_nothing() {
    for round in 0..rounds(4) {
        let mut dice = Dice(0x51_7cc1_b727_220a ^ (first() + round as u64 + 1));
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in [
            ("a", "# A [[b]]"),
            ("b", "b"),
            ("F/c", "- [ ] c"),
            ("F/G/d", "d"),
        ] {
            let file = dir.path().join(format!("{name}.md"));
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        let pen = Notebook::new().unwrap().to_bytes().unwrap();
        fs::write(dir.path().join("Pen.knowlify"), pen).unwrap();
        let mut app = App::new(egui::Context::default(), None);
        app.open_vault(dir.path().to_owned());
        let mut window = Harness::new_ui_state(|ui, app: &mut App| app.frame(ui), app);
        let begin = Instant::now();
        while window.state().scanned.is_none() && begin.elapsed() < Duration::from_secs(5) {
            window.step();
        }
        for _ in 0..150 {
            act(&mut window, &mut dice, [0, 0]);
            draw(&window);
        }
    }
}

#[test]
fn endless_text_on_a_page_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(egui::Context::default(), None);
    let path = NotePath::existing("Long.knowlify").unwrap();
    let item = json!({"id": "i", "rev": 1, "at": 1, "type": "text", "x": 100, "y": 100, "width": 9000,
        "size": 500, "color": "000000ff", "text": "ä".repeat(3_000_000)});
    let page = json!({"id": "p", "width": 21_000, "background": {"kind": "blank", "spacing": 800},
        "items": [item]});
    let head = json!({"format": "knowlify-note", "version": 1, "id": "n",
        "pages": [{"id": "p", "pos": 0, "rev": 1}]});
    let note = zip(&[
        ("note.json".to_owned(), head.to_string().into_bytes()),
        ("pages/p.json".to_owned(), page.to_string().into_bytes()),
    ]);
    fs::write(dir.path().join(path.as_str()), note).unwrap();
    app.open_vault(dir.path().to_owned());
    app.execute(Action::Open(path), 0.0);
    let mut window = Harness::new_ui_state(|ui, app: &mut App| app.frame(ui), app);
    let begin = Instant::now();
    while window.state().pen.is_none() && begin.elapsed() < Duration::from_secs(5) {
        window.step();
    }
    draw(&window);
    let app = window.state_mut();
    let page = app.shown_pen().unwrap().note.pages()[0].clone();
    let item = page.items().next().unwrap().id.clone();
    let page = page.id;
    app.execute(
        Action::Type(TextStep::Begin(page.clone(), Some(item), [0, 0])),
        0.0,
    );
    assert!(app.shown_pen().unwrap().typing.is_none());
    assert!(app.notice.take().unwrap().contains("too long"));

    app.execute(Action::Type(TextStep::Begin(page, None, [5000, 9000])), 0.0);
    app.execute(Action::Type(TextStep::Typed("short".to_owned())), 0.0);
    app.execute(Action::Type(TextStep::Typed("x".repeat(400_000))), 0.0);
    let typing = app.shown_pen().unwrap().typing.as_ref().unwrap();
    assert_eq!(typing.text.text, "short");
    assert!(app.notice.take().unwrap().contains("too long"));
}
