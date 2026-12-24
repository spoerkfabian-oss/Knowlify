//! All files here are made by the tests; nobody's notes are used.

use std::io::{Cursor, Write as _};

use super::*;
use crate::ink::{Stroke, Tool};

/// Writes numbers as Samsung Notes does.
#[derive(Default, Clone)]
struct Out(Vec<u8>);

impl Out {
    fn raw(mut self, bytes: &[u8]) -> Self {
        self.0.extend(bytes);
        self
    }
    fn u8(self, n: u8) -> Self {
        self.raw(&[n])
    }
    fn u16(self, n: u16) -> Self {
        self.raw(&n.to_le_bytes())
    }
    fn u32(self, n: u32) -> Self {
        self.raw(&n.to_le_bytes())
    }
    fn i64(self, n: i64) -> Self {
        self.raw(&n.to_le_bytes())
    }
    fn f32(self, n: f32) -> Self {
        self.raw(&n.to_le_bytes())
    }
    fn f64(self, n: f64) -> Self {
        self.raw(&n.to_le_bytes())
    }
    fn flags(self, n: u32) -> Self {
        self.u8(4).u32(n)
    }
    fn text16(self, text: &str) -> Self {
        let units: Vec<u16> = text.encode_utf16().collect();
        let out = self.u16(units.len() as u16);
        units.into_iter().fold(out, Out::u16)
    }
    fn zeros(self, count: usize) -> Self {
        self.raw(&vec![0; count])
    }
    /// The size (which counts itself), then the content.
    fn sized(self, content: Out) -> Self {
        self.u32(content.0.len() as u32 + 4).raw(&content.0)
    }
    fn block(self, kind: u16, properties: u32, fields: u32, fixed: Out, optional: Out) -> Self {
        let head = 4 + 2 + 4 + 5 + 5;
        let content = Out::default()
            .u16(kind)
            .u32((head + fixed.0.len()) as u32)
            .flags(properties)
            .flags(fields)
            .raw(&fixed.0)
            .raw(&optional.0);
        self.sized(content)
    }
}

fn base(left: f64, top: f64, right: f64) -> Out {
    let fixed = Out::default().u32(4000).u16(2).raw(b"id").i64(0);
    let fixed = fixed.f64(left).f64(top).f64(right).f64(top + 50.0);
    Out::default().block(0, 8, 0, fixed, Out::default())
}

/// (kind, line, first value, second value)
type Property = (u32, u32, u32, u32);

fn typed(place: Out, text: &str, styles: &[(u32, [u8; 4])], lists: &[Property]) -> Out {
    typed_with(place, text, styles, lists, 0)
}

fn typed_with(
    place: Out,
    text: &str,
    styles: &[(u32, [u8; 4])],
    lists: &[Property],
    pictures: u32,
) -> Out {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut common = Out::default().u32(units.len() as u32);
    common = units.into_iter().fold(common, Out::u16);
    common = common.u32(styles.len() as u32);
    for (kind, value) in styles {
        common = common.u16(24).u32(*kind).u32(0).u32(1).u32(1);
        common = common.raw(value).u32(0);
    }
    common = common.u32(lists.len() as u32);
    for (kind, line, a, b) in lists {
        common = common.u16(20).u32(*kind).u32(*line).u32(line + 1);
        common = common.u32(*a).u32(*b);
    }
    common = common.zeros(4 * 4 + 1).u16(0);
    common = common.i64((pictures > 0).into()).u32(pictures);
    let common = Out::default().u32(common.0.len() as u32).raw(&common.0);
    place.block(6, 0, 0, Out::default(), Out::default()).block(
        7,
        0,
        1,
        Out::default().u32(4),
        common,
    )
}

/// A stroke in blue, 10 wide, from (100, 200) to the right and up.
fn stroke(packed: bool, pen: u32) -> Out {
    let mut fixed = Out::default().u16(3);
    if packed {
        fixed = fixed.f64(100.0).f64(200.0);
        fixed = fixed.u16(32).u16(0x8000 | 64).u16(48).u16(0);
        fixed = fixed.f32(0.5).u16(1024).u16(0x8000 | 2048);
        fixed = fixed.u32(70).u16(5).u16(6);
    } else {
        for (x, y) in [(100.0, 200.0), (101.0, 198.0), (102.5, 198.0)] {
            fixed = fixed.f64(x).f64(y);
        }
        fixed = fixed.f32(0.5).f32(0.75).f32(0.25).u32(70).u32(75).u32(81);
    }
    fixed = fixed.u16(2);
    let optional = Out::default().raw(&[255, 0, 0, 128]).f32(10.0).u32(pen);
    let fields = 1 << 2 | 1 << 3 | 1 << 7;
    base(100.0, 198.0, 103.0).block(1, packed.into(), fields, fixed, optional)
}

fn page(objects: &[(u8, Out)]) -> Out {
    let head = |layers: u32| {
        let head = Out::default().u32(layers).u32(0).flags(0).flags(1 << 9);
        head.u32(0)
            .u32(1000)
            .u32(2000)
            .zeros(8)
            .text16("p")
            .i64(0)
            .u32(4000)
            .u32(0)
    };
    let extra = head(0).0.len() as u32;
    let mut out = head(extra + 4).u32(5); // paper with squares
    out.0[4..8].copy_from_slice(&extra.to_le_bytes());
    out = out.u16(1).u16(0);
    out = out.sized(Out::default().u32(0).flags(0).flags(0));
    out = out.u32(objects.len() as u32);
    for (kind, object) in objects {
        out = out
            .u8(*kind)
            .u16(0)
            .u32(object.0.len() as u32)
            .raw(&object.0);
    }
    out.zeros(64)
}

fn note(title: &str, body: Out) -> Out {
    let title = typed(base(0.0, 0.0, 0.0), title, &[], &[]);
    let mut out = Out::default().u32(0).flags(0).flags(1 << 10).u32(4000);
    out = out
        .text16("n")
        .u32(1)
        .i64(1_700_000_000_000_000)
        .i64(0)
        .zeros(20);
    out = out.u32(title.0.len() as u32).raw(&title.0);
    out = out.u32(body.0.len() as u32).raw(&body.0);
    let extra = out.0.len() as u32;
    out.0[..4].copy_from_slice(&extra.to_le_bytes());
    let pens = ["a.FountainPen", "a.Marker4", "a.TapePen"];
    out = out.u32(1).u16(3);
    for (id, pen) in (0..).zip(pens) {
        out = out.u32(id).text16(pen);
    }
    out
}

fn no_text() -> Out {
    typed(base(0.0, 0.0, 0.0), "", &[], &[])
}

fn file(note: Out, pages: &[Out]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut add = |name: &str, bytes: &[u8]| {
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file(name, options).unwrap();
        zip.write_all(bytes).unwrap();
    };
    let mut order = Out::default().zeros(32).u16(pages.len() as u16);
    // The first page has the last name: the order must come from the list.
    for (i, page) in pages.iter().enumerate() {
        let id = format!("page{}", 9 - i);
        order = order.text16(&id).zeros(32);
        add(&format!("{id}.page"), &page.0);
    }
    add("pageIdInfo.dat", &order.0);
    add("note.note", &note.0);
    zip.finish().unwrap().into_inner()
}

fn run(file: Vec<u8>) -> Result<Imported, ImportError> {
    import(Cursor::new(file), "export_1", "Samsung Notes")
}

fn strokes(note: &Notebook, page: usize) -> Vec<Stroke> {
    let items = note.pages()[page].items();
    items
        .filter_map(|i| match &i.body {
            Body::Stroke(stroke) => Some(Stroke::clone(stroke)),
            _ => None,
        })
        .collect()
}

#[test]
fn handwriting_becomes_a_pen_note() {
    let pages = [
        page(&[(1, stroke(true, 0)), (1, stroke(false, 1))]),
        page(&[(1, stroke(true, 0))]),
        page(&[]),
    ];
    let new = run(file(note("Song: idea?", no_text()), &pages)).unwrap();
    assert_eq!(new.path.as_str(), "Samsung Notes/Song- idea-.knowlify");
    assert!(new.lost.is_empty());
    let note = Notebook::from_bytes(&new.bytes).unwrap();
    assert_eq!(note.pages().len(), 2, "the empty last page is left out");
    let first = note.pages()[0];
    assert_eq!((first.width, first.height), (21_000, Some(42_000)));
    assert_eq!(first.background.kind, "grid");
    assert_eq!(first.items().next().unwrap().at, 1_700_000_000_000);

    let found = strokes(&note, 0);
    assert_eq!(found[0].tool, Tool::Pen);
    assert_eq!(found[1].tool, Tool::Marker);
    assert_eq!(found[0].color, [0, 0, 255, 128]);
    assert_eq!(found[0].width, 210);
    let points: Vec<_> = found[0]
        .points
        .iter()
        .map(|p| (p.x, p.y, p.pressure, p.time))
        .collect();
    let wanted = [
        (2100, 4200, 500, 0),
        (2121, 4158, 750, 5),
        (2153, 4158, 250, 11),
    ];
    assert_eq!(points, wanted);
    assert_eq!(found[0].points, found[1].points, "packed or not");
    assert_eq!(strokes(&note, 1).len(), 1);
}

#[test]
fn typed_text_becomes_markdown() {
    let lists = [
        (5, 1, 2, 1),
        (5, 2, 2, 0),
        (5, 3, 4, 0),
        (5, 4, 4, 0),
        (5, 5, 8, 0),
    ];
    let body = typed(
        base(0.0, 0.0, 0.0),
        "Grüße\nmilk\neggs\none\ntwo\ndot",
        &[(5, [1, 0, 0, 0])],
        &lists,
    );
    let text_box = typed(base(10.0, 20.0, 500.0), "in a box", &[], &[]);
    let new = run(file(note("", body), &[page(&[(2, text_box)])])).unwrap();
    assert_eq!(new.path.as_str(), "Samsung Notes/export_1.md");
    assert_eq!(
        String::from_utf8(new.bytes).unwrap(),
        "# export_1\n\nGrüße\n- [x] milk\n- [ ] eggs\n1. one\n2. two\n- dot\n\nin a box\n"
    );
    assert_eq!(new.lost, Losses::from([(Lost::TextStyles, 1)]));
}

#[test]
fn text_beside_handwriting_stays_on_the_page() {
    let body = typed(base(0.0, 0.0, 0.0), "above", &[], &[]);
    let text_box = typed(
        base(100.0, 200.0, 500.0),
        "box",
        &[(3, 24_f32.to_le_bytes())],
        &[],
    );
    let pages = [page(&[(1, stroke(true, 0)), (2, text_box)])];
    let new = run(file(note("t", body), &pages)).unwrap();
    let note = Notebook::from_bytes(&new.bytes).unwrap();
    let texts: Vec<_> = note.pages()[0]
        .items()
        .filter_map(|i| match &i.body {
            Body::Text(t) => Some((t.text.as_str(), t.x, t.size)),
            _ => None,
        })
        .collect();
    assert_eq!(texts, [("above", 933, 992), ("box", 3033, 1400)]);
}

#[test]
fn what_is_missing_is_reported() {
    let other = || base(0.0, 0.0, 9.0);
    let pages = [page(&[
        (1, stroke(true, 0)),
        (1, stroke(true, 2)),
        (3, other()),
        (3, other()),
        (7, other()),
        (10, other()),
        (99, other()),
        (1, other()), // a stroke without its points
    ])];
    let new = run(file(note("t", no_text()), &pages)).unwrap();
    let wanted = [
        (Lost::Pictures, 2),
        (Lost::Shapes, 1),
        (Lost::Recordings, 1),
        (Lost::Tape, 1),
        (Lost::Other, 2),
    ];
    assert_eq!(new.lost, Losses::from(wanted));
    assert_eq!(Lost::Pictures.describe(2), "2 pictures");
    let note = Notebook::from_bytes(&new.bytes).unwrap();
    assert_eq!(strokes(&note, 0).len(), 1, "the rest is there");
}

#[test]
fn pictures_between_the_words_are_reported() {
    let place = || base(0.0, 0.0, 9.0);
    let body = typed_with(place(), "a\u{fffc}b", &[], &[], 3);
    let text_box = typed_with(place(), "c", &[], &[], u32::MAX);
    let new = run(file(note("t", body), &[page(&[(2, text_box)])])).unwrap();
    assert_eq!(String::from_utf8(new.bytes).unwrap(), "# t\n\nab\n\nc\n");
    assert_eq!(new.lost[&Lost::Pictures], u32::MAX as usize + 3);
}

#[test]
fn special_paper_is_reported() {
    let mut lost = Losses::new();
    let mut read = |fields, data: Out| {
        lost.clear();
        page::paper(&mut Bytes::new(&data.0), fields, 4000, &mut lost).unwrap();
        lost.clone()
    };
    let color = |c: [u8; 4]| Out::default().raw(&c);
    assert!(read(1 << 5, color([252, 252, 252, 255])).is_empty());
    let special = Losses::from([(Lost::Paper, 1)]);
    assert_eq!(read(1 << 5, color([9, 9, 9, 255])), special);
    assert_eq!(read(1 << 2, Out::default().text16("music")), special);
    assert_eq!(read(1 << 9, Out::default().u32(12)), special);
    let picture = Losses::from([(Lost::Pictures, 1)]);
    assert_eq!(read(1 << 3, Out::default().u32(7)), picture);
    let pdf = Out::default().u16(1).zeros(24).u32(16);
    let pdf_page = Losses::from([(Lost::PdfPages, 1)]);
    assert_eq!(read(1 << 8 | 1 << 9, pdf), pdf_page);
}

#[test]
fn a_page_cannot_be_listed_twice() {
    let id = |out: Out| out.text16("same").zeros(32);
    let list = id(id(Out::default().zeros(32).u16(2)));
    assert!(page_order(&list.0).is_err());
}

#[test]
fn other_files_are_refused() {
    let refused = run(b"hello".to_vec());
    assert!(matches!(refused, Err(ImportError::NotSamsung)));
    let zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let refused = run(zip.finish().unwrap().into_inner());
    assert!(matches!(refused, Err(ImportError::NotSamsung)));
}

#[test]
fn damaged_files_never_crash() {
    let whole = note("title", no_text());
    let ink = page(&[(1, stroke(true, 0))]);
    for end in 0..whole.0.len() {
        let cut = Out(whole.0[..end].to_vec());
        assert!(run(file(cut, std::slice::from_ref(&ink))).is_err(), "{end}");
    }
    for i in 0..ink.0.len() {
        let mut bad = ink.clone();
        bad.0[i] ^= 0xff;
        let _ = run(file(whole.clone(), &[bad, Out(ink.0[..i].to_vec())]));
    }
}

#[test]
fn any_title_gives_a_name() {
    let name = |title: &str| new_path("S", title, NoteKind::Pen).unwrap().to_string();
    assert_eq!(name(" a\n b "), "S/a b.knowlify");
    assert_eq!(name("../../x"), "S/-..-x.knowlify");
    assert_eq!(name("CON"), "S/Note CON.knowlify");
    assert_eq!(name("..."), "S/Note.knowlify");
    assert!(name(&"ü".repeat(500)).len() < 120);
}

/// Writes the file that the window's tests import. Run it by hand after changing the helpers above.
#[test]
#[ignore = "writes into the source folder"]
fn write_example() {
    let pages = [page(&[(1, stroke(true, 0)), (3, base(0.0, 0.0, 9.0))])];
    let target = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../knowlify-app/src/app/example.sdocx"
    );
    std::fs::write(target, file(note("Idea", no_text()), &pages)).unwrap();
}
