//! All files here are made by the tests; nobody's notes are used.

use std::io::{Cursor, Write as _};

use super::out::Out;
use super::*;
use crate::ink::{Background, NewPage, Nib, Picture, Point, Stroke, TextBox, Tool};

/// More for files that are not as we write them.
impl Out {
    fn flags(self, n: u32) -> Self {
        self.u8(4).u32(n)
    }
    /// The size (which counts itself), then the content.
    fn sized(self, content: Out) -> Self {
        self.u32(content.0.len() as u32 + 4).raw(&content.0)
    }
    fn old_block(self, kind: u16, properties: u32, fields: u32, fixed: Out, optional: Out) -> Self {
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
    base_on(left, top, right, None)
}

/// With the number of the page it is on.
fn base_on(left: f64, top: f64, right: f64, page: Option<u32>) -> Out {
    let fixed = Out::default().u32(4000).u16(2).raw(b"id").i64(0);
    let fixed = fixed.f64(left).f64(top).f64(right).f64(top + 50.0);
    let (fields, optional) = match page {
        // Some fields before it, which must be skipped.
        Some(page) => (
            1 | 1 << 14 | 1 << 20,
            Out::default().f32(0.0).zeros(8).u32(page),
        ),
        None => (0, Out::default()),
    };
    Out::default().old_block(0, 8, fields, fixed, optional)
}

/// (kind, line, first value, second value)
type Property = (u32, u32, u32, u32);

fn typed(place: Out, text: &str, styles: &[(u32, [u8; 4])], lists: &[Property]) -> Out {
    typed_with(place, text, styles, lists, &[])
}

fn typed_with(
    place: Out,
    text: &str,
    styles: &[(u32, [u8; 4])],
    lists: &[Property],
    between: &[(u32, u32, Out)],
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
    common = common.i64((!between.is_empty()).into());
    common = common.u32(between.len() as u32);
    for (at, kind, object) in between {
        let entry = Out::default().u32(object.0.len() as u32).u32(*kind);
        let entry = entry.raw(&object.0).u32(*at);
        common = common.u32(entry.0.len() as u32).raw(&entry.0);
    }
    let common = Out::default().u32(common.0.len() as u32).raw(&common.0);
    place
        .old_block(6, 0, 0, Out::default(), Out::default())
        .old_block(7, 0, 1, Out::default().u32(4), common)
}

/// A picture 200 wide and 100 high, turned by 90 degrees, of which only a part is visible.
fn picture(place: Out, left: f64, top: f64, file: u32) -> Out {
    let shape = Out::default().u32(4);
    let shape = shape.f64(left).f64(top).f64(left + 200.0).f64(top + 100.0);
    let shape = shape.f32(90.0).u32(0).u8(0);
    let filling = Out::default().u32(0).u8(2).u8(0).u32(file).zeros(50);
    let crop = Out::default().u32(1).u32(2).u32(30).u32(40);
    place
        .old_block(6, 0, 0, Out::default(), Out::default())
        .old_block(7, 0, 1 << 5, shape, filling)
        .old_block(3, 0, 1 << 1, Out::default(), crop)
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
    base(100.0, 198.0, 103.0).old_block(1, packed.into(), fields, fixed, optional)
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
    note_with(typed(base(0.0, 0.0, 0.0), title, &[], &[]), body)
}

fn note_with(title: Out, body: Out) -> Out {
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
    file_with(note, pages, &[])
}

/// With these pictures, numbered from 0.
fn file_with(note: Out, pages: &[Out], media: &[&[u8]]) -> Vec<u8> {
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
    let mut list = Out::default().u32(4000).u16(media.len() as u16);
    for (id, data) in (0..).zip(media) {
        add(&format!("media/{id}@x"), data);
        let entry = Out::default().u32(id).text16(&format!("{id}@x"));
        let entry = entry.zeros(64 + 2 + 8 + 1);
        list = list.u32(entry.0.len() as u32).raw(&entry.0);
    }
    add("media/mediaInfo.dat", &list.raw(b"EOFX").0);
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

const PNG: &[u8] = b"\x89PNG and so on";
const PDF: &[u8] = b"%PDF-1.7 and so on";

fn pictures(page: &crate::ink::Page) -> Vec<Picture> {
    let items = page.items();
    items
        .filter_map(|i| match &i.body {
            Body::Picture(p) => Some(p.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn pictures_and_pdf_pages_come_over() {
    let place = || base(0.0, 0.0, 9.0);
    let mut with_pdf = page(&[
        (3, picture(place(), 100.0, 200.0, 0)),
        (3, picture(place(), 100.0, 200.0, 2)), // an unknown kind of file
        (3, picture(place(), 100.0, 200.0, 9)), // not there
        (3, picture(place(), 100.0, 200.0, 1)), // a PDF is no picture
    ]);
    // Puts one PDF page before the template: file 1, page 4, on the whole page.
    let extra = u32::from_le_bytes(with_pdf.0[4..8].try_into().unwrap()) as usize;
    let pdf = Out::default().u16(1).u32(1).u32(4);
    let pdf = pdf.u32(0).u32(0).u32(1000).u32(2000);
    with_pdf.0.splice(extra..extra, pdf.0.iter().copied());
    let layers = extra as u32 + 4 + pdf.0.len() as u32;
    with_pdf.0[..4].copy_from_slice(&layers.to_le_bytes());
    with_pdf.0[15] |= 1; // field 8

    let new = file_with(note("t", no_text()), &[with_pdf], &[PNG, PDF, b"SPI?"]);
    let new = run(new).unwrap();
    assert_eq!(new.lost, Losses::from([(Lost::Pictures, 3)]));
    assert_eq!(new.path.as_str(), "Samsung Notes/t.knowlify");
    let note = Notebook::from_bytes(&new.bytes).unwrap();
    let found = pictures(note.pages()[0]);
    let [pdf, png] = &found[..] else {
        panic!("{found:?}");
    };
    assert_eq!((pdf.page, pdf.width, pdf.height), (Some(4), 21_000, 42_000));
    assert_eq!(&note.media(&pdf.media).unwrap()[..], PDF);
    assert_eq!((png.x, png.y, png.angle), (2100, 4200, 9000));
    assert_eq!((png.width, png.height, png.page), (4200, 2100, None));
    assert_eq!(png.crop, Some([1, 2, 30, 40]));
    assert_eq!(&note.media(&png.media).unwrap()[..], PNG);
}

#[test]
fn text_goes_on_below_a_picture_between_the_words() {
    let on = |page| base_on(0.0, 0.0, 9.0, Some(page));
    let between = [
        (8, 3, picture(on(7), 0.0, 300.0, 0)), // no such page
        (2, 3, picture(on(1), 0.0, 300.0, 0)),
        (5, 10, on(0)),
    ];
    let text = "a\n\u{fffc}\nb\u{fffc}c\u{fffc}d";
    let body = typed_with(base(0.0, 0.0, 0.0), text, &[], &[], &between);
    let new = file_with(note("t", body), &[page(&[]), page(&[])], &[PNG]);
    let new = run(new).unwrap();
    let lost = [(Lost::Pictures, 1), (Lost::Recordings, 1)];
    assert_eq!(new.lost, Losses::from(lost));
    let note = Notebook::from_bytes(&new.bytes).unwrap();
    let texts: Vec<Vec<_>> = note
        .pages()
        .iter()
        .map(|page| {
            let texts = page.items().filter_map(|i| match &i.body {
                Body::Text(t) => Some((t.text.clone(), t.y / 1000)),
                _ => None,
            });
            texts.collect()
        })
        .collect();
    let text = |t: &str, y| (t.to_owned(), y);
    // The picture ends at 400, which is 8400 here.
    assert_eq!(texts[0], [text("a", 0)]);
    assert_eq!(texts[1], [text("b\nc\nd", 8)]);
    assert_eq!(pictures(note.pages()[1]).len(), 1);
}

#[test]
fn text_makes_room_for_pictures_and_goes_on_on_the_next_page() {
    // Until 500 the text makes room.
    let fixed = Out::default().u32(4000).u16(0).i64(0);
    let fixed = fixed.f64(0.0).f64(0.0).f64(200.0).f64(500.0);
    let wall = Out::default().old_block(0, 8, 1 << 15, fixed, Out::default().u8(2));
    let first = page(&[(1, stroke(true, 0)), (3, picture(wall, 0.0, 0.0, 0))]);
    // A line is 17 * 1.45 * 1000 / 360 = 68.5 high. From 500, 21 lines fit on the page.
    let text = format!("a\nb{}c", "\n".repeat(21));
    let body = typed(base(0.0, 0.0, 0.0), &text, &[], &[]);
    let new = file_with(note("t", body), &[first, page(&[])], &[PNG]);
    let new = run(new).unwrap();
    assert!(new.lost.is_empty());
    let note = Notebook::from_bytes(&new.bytes).unwrap();
    let text = |page: usize| match &note.pages()[page].items().next().unwrap().body {
        Body::Text(t) => (t.text.clone(), t.y, t.line),
        other => panic!("{other:?}"),
    };
    assert_eq!(text(0), ("a\nb".to_owned(), 10_500, Some(1438)));
    assert_eq!(text(1), ("c".to_owned(), 1438, Some(1438)));
}

#[test]
fn pictures_that_cannot_be_read_are_reported() {
    let broken = (0, 3, Out::default().zeros(3));
    let body = typed_with(base(0.0, 0.0, 0.0), "a\u{fffc}b", &[], &[], &[broken]);
    let new = run(file(note("t", body), &[page(&[])])).unwrap();
    assert_eq!(String::from_utf8(new.bytes).unwrap(), "# t\n\nab\n");
    assert_eq!(new.lost, Losses::from([(Lost::Pictures, 1)]));

    // Text after a sign without an entry stays, beside handwriting too.
    let body = typed(base(0.0, 0.0, 0.0), "a\n\u{fffc}b", &[], &[]);
    let ink = page(&[(1, stroke(true, 0))]);
    let new = run(file(note("t", body), &[ink])).unwrap();
    let note = Notebook::from_bytes(&new.bytes).unwrap();
    let first = &note.pages()[0].items().next().unwrap().body;
    assert!(matches!(first, Body::Text(t) if t.text == "a\nb"));
}

/// A table; each cell has its column and its text.
fn table(rows: &[&[(u32, &str)]]) -> Out {
    // Size without itself, then flags and content.
    let part = |content: Out| {
        let part = Out::default().u32(0).flags(0).flags(0).raw(&content.0);
        Out::default().u32(part.0.len() as u32).raw(&part.0)
    };
    let mut fields = Out::default().f32(10.0).u32(1).f32(50.0);
    fields = fields.u32(rows.len() as u32);
    for (i, row) in (0..).zip(rows) {
        let mut cells = Out::default().f32(20.0).u32(i).u32(row.len() as u32);
        for (column, text) in *row {
            let text = typed(base(0.0, 0.0, 0.0), text, &[], &[]);
            let cell = Out::default().u32(*column).u32(1).u32(1).zeros(4 + 32 + 1);
            let cell = cell.u32(text.0.len() as u32).raw(&text.0);
            cells = cells.raw(&part(cell).0);
        }
        fields = fields.raw(&part(cells).0);
    }
    let empty = Out::default;
    base(0.0, 0.0, 100.0)
        .old_block(6, 0, 0, empty(), empty())
        .old_block(7, 0, 0, empty(), empty())
        .old_block(22, 0, 1 | 1 << 2 | 1 << 3, empty(), fields)
}

#[test]
fn tables_become_markdown() {
    let rows: [&[(u32, &str)]; 3] = [&[(0, "a|b")], &[(0, "c\nd"), (1, "e")], &[(1, "f")]];
    let text = "x\n\u{fffc}\ny";
    let expected = "| a\\|b |  |\n| --- | --- |\n| c<br>d | e |\n|  | f |";
    let body = || {
        typed_with(
            base(0.0, 0.0, 0.0),
            text,
            &[],
            &[],
            &[(2, 22, table(&rows))],
        )
    };
    let new = run(file(note("t", body()), &[page(&[])])).unwrap();
    assert!(new.lost.is_empty());
    let all = String::from_utf8(new.bytes).unwrap();
    assert_eq!(all, format!("# t\n\nx\n\n\n{expected}\n\n\ny\n"));

    let ink = page(&[(1, stroke(true, 0))]);
    let new = run(file(note("t", body()), &[ink])).unwrap();
    assert!(new.lost.is_empty());
    let pen_note = Notebook::from_bytes(&new.bytes).unwrap();
    let mut items = pen_note.pages()[0].items();
    assert!(items.any(|i| matches!(&i.body, Body::Text(t) if t.text.contains(expected))));

    // One that cannot be read, has no rows, uses a column twice, or has no sign is reported.
    let twice: &[(u32, &str)] = &[(0, "a"), (0, "b")];
    let bad = [
        (2, base(0.0, 0.0, 100.0)),
        (2, table(&[])),
        (2, table(&[twice])),
        (0, table(&rows)),
    ];
    for (at, table) in bad {
        let body = typed_with(base(0.0, 0.0, 0.0), text, &[], &[], &[(at, 22, table)]);
        let new = run(file(note("t", body), &[page(&[])])).unwrap();
        assert_eq!(new.lost, Losses::from([(Lost::Other, 1)]));
    }

    // A picture without a sign does not take the table's place.
    let mixed = [(0, 3, base(0.0, 0.0, 9.0)), (2, 22, table(&rows))];
    let body = typed_with(base(0.0, 0.0, 0.0), text, &[], &[], &mixed);
    let new = run(file(note("t", body), &[page(&[])])).unwrap();
    assert_eq!(new.lost, Losses::from([(Lost::Pictures, 1)]));
    assert!(String::from_utf8(new.bytes).unwrap().contains(expected));
}

#[test]
fn a_title_with_a_picture_is_reported() {
    let between = [(1, 3, Out::default().zeros(3))];
    let title = typed_with(base(0.0, 0.0, 0.0), "t\u{fffc}", &[], &[], &between);
    let new = run(file(note_with(title, no_text()), &[page(&[])])).unwrap();
    assert_eq!(new.path.as_str(), "Samsung Notes/t.md");
    assert_eq!(new.lost, Losses::from([(Lost::Pictures, 1)]));
}

#[test]
fn an_endless_picture_does_not_stop_the_import() {
    let fixed = Out::default().u32(4000).u16(0).i64(0);
    let fixed = fixed.f64(0.0).f64(0.0).f64(200.0).f64(f64::INFINITY);
    let wall = Out::default().old_block(0, 8, 1 << 15, fixed, Out::default().u8(2));
    let body = typed(base(0.0, 0.0, 0.0), "a", &[], &[]);
    let pages = [page(&[(3, picture(wall, 0.0, 0.0, 0))])];
    let new = run(file_with(note("t", body), &pages, &[PNG])).unwrap();
    assert!(new.lost.is_empty());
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
    assert!(read(1 << 8 | 1 << 9, pdf).is_empty());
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

const NOW: i64 = 1_800_000_000_000;

/// Brings `pages` to Samsung's format and back.
fn there_and_back(pages: Vec<NewPage>, media: &[&[u8]]) -> (Notebook, Losses) {
    let media = media.iter().map(|m| (media_name(m).unwrap(), (*m).into()));
    let note = Notebook::from_pages(pages, media.collect(), 0).unwrap();
    let file = export(&note, "Mathe: 1", NOW).unwrap();
    let new = run(file.bytes).unwrap();
    assert!(new.lost.is_empty(), "{:?}", new.lost);
    assert_eq!(new.path.as_str(), "Samsung Notes/Mathe- 1.knowlify");
    (Notebook::from_bytes(&new.bytes).unwrap(), file.lost)
}

fn a4(items: Vec<Body>) -> NewPage {
    NewPage {
        width: 21_000,
        height: Some(29_692),
        background: Background::new("grid", 840),
        items,
    }
}

fn way(places: &[(i32, i32)]) -> Vec<Point> {
    let points = (0..).zip(places).map(|(i, (x, y))| Point {
        x: *x,
        y: *y,
        pressure: 400 + 10 * i,
        time: 8 * i,
    });
    points.collect()
}

#[test]
fn handwriting_survives_the_way_there_and_back() {
    let points = way(&[(2000, 3000), (2101, 2950), (2177, 2961), (2100, 3333)]);
    let mut even = points.clone();
    even.iter_mut().for_each(|p| p.pressure = 1000);
    let pens = [
        Stroke::new(Tool::Pen, [10, 20, 30, 255], 60, points.clone()),
        Stroke::new(Tool::Pen, [9, 9, 9, 255], 50, even).with_nib(Nib::Ball),
        Stroke::new(Tool::Pen, [1, 2, 3, 255], 60, points.clone()).with_nib(Nib::Pencil),
        Stroke::new(Tool::Pen, [1, 2, 3, 255], 90, points.clone()).with_nib(Nib::Calligraphy),
        Stroke::new(Tool::Marker, [255, 230, 0, 100], 500, points),
    ];
    let items = pens.iter().map(|s| Body::Stroke(s.clone().into()));
    let empty = a4(Vec::new());
    let pages = vec![empty, a4(items.collect())];
    let (note, lost) = there_and_back(pages, &[]);
    assert!(lost.is_empty());
    assert_eq!(note.pages().len(), 2, "without the spare page at the end");
    let page = note.pages()[1];
    assert_eq!((page.width, page.height), (21_000, Some(29_692)));
    assert_eq!(page.background, Background::new("grid", 840));
    assert_eq!(strokes(&note, 1), pens);
}

#[test]
fn dots_long_lines_and_endless_strokes_are_exported() {
    let stroke = |points| Body::Stroke(Stroke::new(Tool::Pen, [0, 0, 0, 255], 60, points).into());
    let many: Vec<_> = (0..70_000).map(|i| (5000 + i % 50, 9000)).collect();
    let mut page = a4(vec![
        stroke(way(&[(1000, 1000)])),
        stroke(way(&[(1000, 1000), (20_000, 50_000)])),
        stroke(way(&many)),
        stroke(Vec::new()),
    ]);
    page.height = None;
    let (note, lost) = there_and_back(vec![page], &[]);
    assert!(lost.is_empty());
    let height = note.pages()[0].height.unwrap();
    assert!((50_900..=51_100).contains(&height), "{height}");
    let found = strokes(&note, 0);
    assert_eq!(
        found.len(),
        4,
        "the long one in two parts, the empty one left out"
    );
    assert_eq!(found[0].points.len(), 2);
    let line = &found[1].points;
    let end = line.last().unwrap();
    assert_eq!((end.x, end.y, end.time), (20_000, 50_000, 8));
    let step = |p: &[Point]| (p[1].x - p[0].x).abs().max((p[1].y - p[0].y).abs());
    assert!(line.windows(2).all(|p| step(p) < 70), "it stays straight");
    assert_eq!(
        found[2].points.last(),
        found[3]
            .points
            .first()
            .map(|p| Point {
                time: found[2].points.last().unwrap().time,
                ..*p
            })
            .as_ref()
    );
}

#[test]
fn text_pictures_and_pdfs_survive_the_way_there_and_back() {
    let ink =
        || Body::Stroke(Stroke::new(Tool::Pen, [0, 0, 0, 255], 60, way(&[(1, 1), (9, 9)])).into());
    let png: &[u8] = b"\x89PNG picture";
    let pdf: &[u8] = b"%PDF-1";
    let text = "Einkauf 🛒\n- [x] Milch\n- [ ] Brot\n- Eier";
    let text = TextBox::new([3000, 4000], 9000, 1000, [200, 0, 0, 255], text.to_owned());
    let mut photo = Picture::new([5000, 6000], [4000, 3000], media_name(png).unwrap());
    photo.angle = 4500;
    photo.crop = Some([1, 2, 30, 40]);
    let mut sheet = Picture::new([0, 0], [21_000, 29_692], media_name(pdf).unwrap());
    sheet.page = Some(3);
    let missing = Picture::new([0, 0], [9, 9], "media/none.png".to_owned());
    let mut printed = a4(vec![Body::Picture(sheet.clone())]);
    printed.background = Background::blank();
    let pages = vec![
        a4(vec![
            Body::Text(text.clone()),
            Body::Picture(photo.clone()),
            Body::Picture(photo.clone()),
            Body::Picture(missing),
            ink(),
        ]),
        printed,
    ];
    let (note, lost) = there_and_back(pages, &[png, pdf]);
    assert_eq!(lost, Losses::from([(Lost::Pictures, 1)]));
    let bodies =
        |page: usize| -> Vec<Body> { note.pages()[page].items().map(|i| i.body.clone()).collect() };
    let first = bodies(0);
    let Body::Text(mut back) = first[0].clone() else {
        panic!("{first:?}");
    };
    assert_eq!(back.line.take(), Some(1450), "Samsung's usual distance");
    assert_eq!(back, text);
    assert_eq!(
        first[1..3],
        [Body::Picture(photo.clone()), Body::Picture(photo)]
    );
    let Body::Picture(back) = &bodies(1)[0] else {
        panic!("no PDF");
    };
    assert_eq!((back.page, &back.media), (Some(3), &sheet.media));
    assert_eq!(note.media(&sheet.media).map(|m| &m[..]), Some(pdf));
}

#[test]
fn the_checksums_belong_to_the_content() {
    let ink = Stroke::new(Tool::Pen, [0, 0, 0, 255], 60, way(&[(1, 1), (9, 9)]));
    let pages = vec![a4(vec![Body::Stroke(ink.into())])];
    let note = Notebook::from_pages(pages, BTreeMap::new(), 0).unwrap();
    let file = export(&note, "a", NOW).unwrap().bytes;
    let mut zip = ZipArchive::new(Cursor::new(&file)).unwrap();
    let mut part = |name: &str| {
        let mut data = Vec::new();
        zip.by_name(name).unwrap().read_to_end(&mut data).unwrap();
        data
    };
    let head = part("note.note");
    let (content, sum) = head.split_at(head.len() - 32);
    assert_eq!(out::checksum(content), sum);
    let order = part("pageIdInfo.dat");
    assert_eq!(order[..32], *sum);
    let ids = page_order(&order).unwrap();
    assert_eq!(ids.len(), 2);
    let page = part(&format!("{}.page", ids[0]));
    let sum = page.strip_suffix(b"Page for SAMSUNG S-Pen SDK").unwrap();
    let listed = 32 + 2 + 2 + 2 * ids[0].len();
    assert_eq!(order[listed..listed + 32], sum[sum.len() - 32..]);
    assert!(file.ends_with(&part("end_tag.bin")));
}

#[test]
fn odd_strokes_and_papers_are_exported_too() {
    let far = |i: i32| {
        (
            if i % 2 == 0 {
                -2_000_000_000
            } else {
                2_000_000_000
            },
            i,
        )
    };
    let wild: Vec<_> = (0..5000).map(far).collect();
    let wild = Stroke::new(Tool::Pen, [0, 0, 0, 255], 60, way(&wild));
    let mut page = a4(vec![Body::Stroke(wild.into())]);
    page.background = Background::new("music", 840);
    let note = Notebook::from_pages(vec![page], BTreeMap::new(), 0).unwrap();
    let file = export(&note, "a", NOW).unwrap();
    assert!(file.bytes.len() < 10_000_000);
    assert_eq!(file.lost, Losses::from([(Lost::Paper, 1)]));
    assert!(run(file.bytes).is_ok());
}
