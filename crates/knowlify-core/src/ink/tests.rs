use std::collections::BTreeMap;
use std::io::{Cursor, Write as _};
use std::sync::Arc;

use serde_json::{json, Value};

use super::*;

fn line(from: i32, to: i32) -> Stroke {
    let points = (0..20)
        .map(|i| Point {
            x: from + (to - from) * i / 19,
            y: 500 - i,
            pressure: 300 + i * 30,
            time: i * 8,
        })
        .collect();
    Stroke::new(Tool::Pen, [0, 0, 0, 255], 50, points)
}

fn ink(from: i32, to: i32) -> Body {
    Body::Stroke(Arc::new(line(from, to)))
}

fn first_page(n: &Notebook) -> Id {
    n.pages()[0].id.clone()
}

fn ids(n: &Notebook) -> Vec<Id> {
    n.pages()[0].items().map(|i| i.id.clone()).collect()
}

fn reopen(n: &Notebook) -> Notebook {
    Notebook::from_bytes(&n.to_bytes().unwrap()).unwrap()
}

/// A file with these parts.
fn archive(parts: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in parts {
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file(*name, options).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

const HEAD: &str =
    r#"{"format":"knowlify-note","version":1,"id":"n1","pages":[{"id":"p1","pos":0,"rev":1}]}"#;

fn page(items: &Value) -> String {
    json!({"id": "p1", "width": 21000, "background": {"kind": "ruled", "spacing": 840}, "items": items})
        .to_string()
}

#[test]
fn a_saved_note_comes_back_the_same() {
    let mut n = Notebook::new().unwrap();
    let p = first_page(&n);
    let odd = Point {
        x: i32::MIN,
        y: i32::MAX,
        pressure: 0,
        time: -1,
    };
    let a = n.add_stroke(&p, line(0, 9000), 10).unwrap();
    n.add_stroke(
        &p,
        Stroke::new(
            Tool::Marker,
            [255, 193, 7, 112],
            600,
            vec![odd, Point::default(), odd],
        ),
        20,
    )
    .unwrap();
    n.erase(&p, &[a]).unwrap();
    let back = reopen(&n);
    assert_eq!(back.pages(), n.pages());
    assert_eq!(back.to_bytes().unwrap(), n.to_bytes().unwrap());
}

#[test]
fn undo_and_redo_go_through_every_change() {
    let mut n = Notebook::new().unwrap();
    let p = first_page(&n);
    let a = n.add_stroke(&p, line(0, 1), 10).unwrap();
    let b = n.add_stroke(&p, line(1, 2), 5).unwrap(); // the clock was set back
    let c = n.add_stroke(&p, line(2, 3), 30).unwrap();
    assert_eq!(ids(&n), [a.clone(), b.clone(), c.clone()]);
    n.erase(&p, &[a.clone(), c.clone()]).unwrap();
    assert_eq!(ids(&n), std::slice::from_ref(&b));
    n.erase(&p, std::slice::from_ref(&a)).unwrap(); // already gone: no step
    let changed = n.undo().unwrap();
    let items = vec![a.clone(), c.clone()];
    let expected = Changed::Items {
        page: p.clone(),
        items,
        only_strokes: true,
    };
    assert_eq!(changed, expected);
    assert_eq!(ids(&n), [a.clone(), b.clone(), c.clone()]);
    n.undo();
    assert_eq!(ids(&n), [a.clone(), b.clone()]);
    n.redo();
    n.redo();
    assert_eq!(ids(&n), std::slice::from_ref(&b));
    assert!(!n.can_redo());
    n.undo();
    n.add_stroke(&p, line(3, 4), 40).unwrap();
    assert!(!n.can_redo());
    while n.undo().is_some() {}
    assert!(ids(&n).is_empty());
}

#[test]
fn two_devices_keep_every_stroke() {
    let mut tablet = Notebook::new().unwrap();
    let p = first_page(&tablet);
    let old = tablet.add_stroke(&p, line(0, 1), 10).unwrap();
    let gone = tablet.add_stroke(&p, line(1, 2), 20).unwrap();
    let mut laptop = reopen(&tablet);
    let a = tablet.add_stroke(&p, line(2, 3), 30).unwrap();
    let b = laptop.add_stroke(&p, line(3, 4), 25).unwrap();
    laptop.erase(&p, &[gone]).unwrap();

    let mut left = reopen(&tablet);
    left.merge(reopen(&laptop));
    let mut right = laptop;
    right.merge(tablet);
    assert!(left.is_same_note(&right));
    assert_eq!(left.to_bytes().unwrap(), right.to_bytes().unwrap());
    assert_eq!(ids(&left), [old, b, a]);
    let once = left.to_bytes().unwrap();
    left.merge(right);
    assert_eq!(
        left.to_bytes().unwrap(),
        once,
        "merging again changes nothing"
    );
}

#[test]
fn bringing_an_erased_stroke_back_wins() {
    let mut here = Notebook::new().unwrap();
    let p = first_page(&here);
    let s = here.add_stroke(&p, line(0, 1), 10).unwrap();
    here.erase(&p, std::slice::from_ref(&s)).unwrap();
    let there = reopen(&here);
    here.undo();
    let mut merged = there;
    merged.merge(here);
    assert_eq!(ids(&merged), [s]);
}

#[test]
fn things_from_a_newer_version_survive() {
    let items = json!([
        {"id": "i1", "rev": 1, "at": 1, "type": "hologram", "size": 994.1414234726625},
        {"id": "i0", "rev": 2, "at": 1, "type": "erased", "by": "tablet"},
        {"id": "i2", "rev": 1, "at": 2, "type": "stroke", "tool": "brush", "x": [1]},
        {"id": "i3", "rev": 1, "at": 3, "type": "stroke", "tool": "pen", "color": "000000ff",
         "width": 50, "x": [1, 1], "y": [2, 0], "p": [500, 0], "t": [0, 8], "tilt": [4, 4]}
    ]);
    let head = HEAD.replace("\"version\":1", "\"version\":1,\"cover\":\"red\"");
    let bytes = archive(&[
        ("note.json", &head),
        ("pages/p1.json", &page(&items)),
        ("media/x.png", "picture"),
    ]);
    let mut n = Notebook::from_bytes(&bytes).unwrap();
    let p = first_page(&n);
    n.add_stroke(&p, line(0, 1), 10).unwrap();
    let saved = n.to_bytes().unwrap();
    let mut zip = zip::ZipArchive::new(Cursor::new(&saved[..])).unwrap();
    let mut text = |name: &str| std::io::read_to_string(zip.by_name(name).unwrap()).unwrap();
    assert!(text("note.json").contains("\"cover\":\"red\""));
    assert_eq!(text("media/x.png"), "picture");
    let page: Value = serde_json::from_str(&text("pages/p1.json")).unwrap();
    for (i, item) in items.as_array().unwrap().iter().enumerate() {
        assert_eq!(page["items"][i], *item);
    }
}

#[test]
fn newer_and_damaged_files_are_refused() {
    let good = page(&json!([]));
    let open = |head: &str, page: &str| {
        Notebook::from_bytes(&archive(&[("note.json", head), ("pages/p1.json", page)]))
    };
    assert!(open(HEAD, &good).is_ok());
    let newer = HEAD.replace("\"version\":1", "\"version\":2");
    assert!(matches!(open(&newer, "?"), Err(InkError::Newer)));
    let needs = HEAD.replace("\"version\":1", "\"version\":1,\"needs\":[\"layers\"]");
    assert!(matches!(open(&needs, &good), Err(InkError::Newer)));

    let uneven = page(
        &json!([{"id": "i", "rev": 1, "at": 1, "type": "stroke", "tool": "pen",
        "color": "000000ff", "width": 5, "x": [1, 2], "y": [1], "p": [1], "t": [1]}]),
    );
    let evil = HEAD.replace("p1", "../p1");
    for (head, page) in [
        (HEAD, "{"),
        (HEAD, &uneven),
        (&evil, &good),
        ("[]", &good),
        ("{}", &good),
    ] {
        assert!(
            matches!(open(head, page), Err(InkError::Damaged(_))),
            "{head} {page}"
        );
    }
    assert!(Notebook::from_bytes(&archive(&[("note.json", HEAD)])).is_err());
    assert!(Notebook::from_bytes(b"").is_err());

    // Any single broken byte gives an error or a note, never a crash.
    let mut n = Notebook::new().unwrap();
    let p = first_page(&n);
    n.add_stroke(&p, line(0, 5000), 1).unwrap();
    let bytes = n.to_bytes().unwrap();
    for i in 0..bytes.len() {
        let mut broken = bytes.clone();
        broken[i] ^= 0xff;
        let _ = Notebook::from_bytes(&broken);
        let _ = Notebook::from_bytes(&bytes[..i]);
    }
}

#[test]
fn merging_keeps_fields_of_a_newer_version() {
    let plain = page(&json!([]));
    let new = plain
        .replace("\"width\"", "\"title\":\"Maths\",\"width\"")
        .replace("\"kind\"", "\"margin\":5,\"kind\"");
    let new_head = HEAD.replace("\"rev\":1", "\"rev\":1,\"mark\":true");
    let open = |head: &str, page: &str| {
        Notebook::from_bytes(&archive(&[("note.json", head), ("pages/p1.json", page)])).unwrap()
    };
    let (old, new) = (open(HEAD, &plain), open(&new_head, &new));
    for (mut a, b) in [(old.clone(), new.clone()), (new.clone(), old)] {
        a.merge(b);
        assert_eq!(a, new);
    }
}

#[test]
fn odd_items_do_no_harm() {
    let item = |rev: u64| json!({"id": "i", "rev": rev, "at": 1, "type": "hologram"});
    let open = |items: Value| {
        Notebook::from_bytes(&archive(&[
            ("note.json", HEAD),
            ("pages/p1.json", &page(&items)),
        ]))
    };
    let twice = open(json!([item(1), item(2)]));
    assert!(matches!(twice, Err(InkError::Damaged(_))));
    let mut n = open(json!([item(u64::MAX)])).unwrap();
    let (p, all) = (first_page(&n), ids(&n));
    n.erase(&p, &all).unwrap();
    assert!(ids(&n).is_empty());
}

#[test]
fn what_could_not_be_opened_is_not_saved() {
    let big = "x".repeat(9 * 1024 * 1024);
    let open = |id: &str| {
        let items = json!([{"id": id, "rev": 1, "at": 1, "type": "hologram", "data": &big}]);
        let parts = [("note.json", HEAD), ("pages/p1.json", &page(&items))];
        Notebook::from_bytes(&archive(&parts)).unwrap()
    };
    let mut n = open("a");
    assert!(n.to_bytes().is_ok());
    n.merge(open("b"));
    assert!(matches!(n.to_bytes(), Err(InkError::TooLarge)));
}

#[test]
fn a_huge_list_of_pages_is_refused() {
    // Packed it is tiny, taken apart it would need gigabytes.
    let junk = format!(r#","junk":[{}0]}}"#, "0,".repeat(5 * 1024 * 1024));
    let head = HEAD.strip_suffix('}').unwrap().to_owned() + &junk;
    let parts = [
        ("note.json", head.as_str()),
        ("pages/p1.json", &page(&json!([]))),
    ];
    let opened = Notebook::from_bytes(&archive(&parts));
    assert!(matches!(opened, Err(InkError::TooLarge)));
}

/// Made by version 1 and never changed: old notes must open forever.
#[test]
fn the_stored_sample_still_opens() {
    let n = Notebook::from_bytes(include_bytes!("../../testdata/ink-v1.knowlify")).unwrap();
    let page = n.pages()[0];
    let kinds: Vec<&Body> = page.items().map(|i| &i.body).collect();
    assert_eq!(
        kinds,
        [
            &Body::Stroke(line(0, 9000).into()),
            &Body::Stroke(line(9000, 100).into())
        ]
    );
    assert_eq!((page.width, page.height), (21_000, None));
}

/// Run with `cargo test --release -p knowlify-core -- --ignored --nocapture ink`.
#[test]
#[ignore = "a measurement"]
fn measure_a_long_note() {
    let mut n = Notebook::new().unwrap();
    let p = first_page(&n);
    for i in 0..25_000 {
        let points = (0..38)
            .map(|k: i32| Point {
                x: (i * 37) % 20_000 + (k * k * 7 + i) % 90 + k * 9,
                y: i * 12 + (k * 53 + i * k) % 70,
                pressure: 400 + (k * 17 + i) % 300,
                time: k * 4,
            })
            .collect();
        let stroke = Stroke::new(Tool::Pen, [0, 0, 0, 255], 50, points);
        n.add_stroke(&p, stroke, i64::from(i)).unwrap();
    }
    let start = std::time::Instant::now();
    let bytes = n.to_bytes().unwrap();
    println!("write {} KB: {:?}", bytes.len() / 1024, start.elapsed());
    let start = std::time::Instant::now();
    Notebook::from_bytes(&bytes).unwrap();
    println!("read: {:?}", start.elapsed());
    let all = n.pages()[0].items();
    let all = all.map(|i| (i.id.clone(), vec![ink(0, 9)])).collect();
    let start = std::time::Instant::now();
    n.change(&p, all, vec![], 0).unwrap();
    println!("change every stroke: {:?}", start.elapsed());
}

#[test]
fn typed_text_and_new_pages_survive() {
    let text = TextBox::new([10, -5], 900, 400, [1, 2, 3, 255], "Hé\n\"x\"".to_owned());
    let page = NewPage {
        width: A4_WIDTH,
        height: Some(29_700),
        background: Background::new("ruled", 800),
        items: vec![Body::Text(text), Body::Stroke(line(0, 900).into())],
    };
    let note = Notebook::from_pages(vec![page.clone(), page], BTreeMap::new(), 77).unwrap();
    let again = reopen(&note);
    assert_eq!(again.pages(), note.pages());
    assert_eq!(again.pages().len(), 2);
    let mut one_gone = reopen(&note);
    let first = one_gone.pages()[0].id.clone();
    one_gone.delete_page(&first).unwrap();
    let typed = |note: &Notebook| typed_text(Cursor::new(note.to_bytes().unwrap())).unwrap();
    assert_eq!(typed(&note), "Hé\n\"x\"\nHé\n\"x\"\n");
    assert_eq!(typed(&one_gone), "Hé\n\"x\"\n");
    assert!(typed_text(Cursor::new(b"PK")).is_err());
    let items: Vec<_> = again.pages()[0].items().collect();
    assert!(matches!(&items[0].body, Body::Text(t) if t.text.starts_with("Hé")));
    assert_eq!(items[0].at, 77);
}

#[test]
fn pictures_survive_and_come_along_when_merging() {
    let data: Arc<[u8]> = b"%PDF-".to_vec().into();
    let name = media_name(&data).unwrap();
    assert!(name.starts_with("media/") && name.ends_with(".pdf"));
    assert_eq!(media_name(b"text"), None);
    let mut picture = Picture::new([1, -2], [300, 400], name.clone());
    picture.page = Some(2);
    picture.angle = -9000;
    picture.crop = Some([0, 1, 2, 3]);
    let page = NewPage {
        width: A4_WIDTH,
        height: None,
        background: Background::blank(),
        items: vec![Body::Picture(picture)],
    };
    let media = BTreeMap::from([(name.clone(), data.clone())]);
    let note = Notebook::from_pages(vec![page], media, 0).unwrap();
    let again = reopen(&note);
    assert_eq!(again.pages(), note.pages());
    assert_eq!(again.media(&name), Some(&data));
    let mut merged = again.clone();
    merged.merge(note);
    assert_eq!(merged.media(&name), Some(&data));
}

#[test]
fn text_of_another_version_is_kept() {
    let note = Notebook::from_pages(
        vec![NewPage {
            width: A4_WIDTH,
            height: None,
            background: Background::blank(),
            items: vec![Body::Text(TextBox::new(
                [1, 2],
                3,
                4,
                [0; 4],
                "abc".to_owned(),
            ))],
        }],
        BTreeMap::new(),
        0,
    );
    let mut page = serde_json::to_value(note.unwrap().pages()[0]).unwrap();
    page["items"][0]["size"] = json!("huge");
    page["items"][0]["font"] = json!("new");
    let read: Page = serde_json::from_value(page.clone()).unwrap();
    assert_eq!(serde_json::to_value(&read).unwrap(), page);
}

#[test]
fn a_change_is_one_step_and_keeps_the_order() {
    let mut n = Notebook::new().unwrap();
    let p = first_page(&n);
    let a = n.add_stroke(&p, line(0, 1000), 10).unwrap();
    let b = n.add_stroke(&p, line(0, 2000), 20).unwrap();
    let gone = n.add_stroke(&p, line(0, 3000), 30).unwrap();
    n.erase(&p, std::slice::from_ref(&gone)).unwrap();
    let pieces = vec![ink(0, 100), ink(900, 1000)];
    let replace = vec![(a.clone(), pieces), (gone, vec![ink(5, 6)])];
    let changed = n.change(&p, replace, vec![ink(7, 8)], 5).unwrap();
    let Some(Changed::Items { items, .. }) = changed else {
        panic!("{changed:?}");
    };
    assert_eq!(items.len(), 4, "one gone, three new");
    let now = ids(&n);
    assert_eq!((now.len(), &now[2]), (4, &b), "pieces stay below b");
    assert_eq!(reopen(&n).pages(), n.pages());
    n.undo();
    assert_eq!(ids(&n), [a, b]);
    n.redo();
    assert_eq!(ids(&n), now);
    assert_eq!(n.change(&p, vec![], vec![], 50).unwrap(), None);
    n.undo();
    assert_eq!(ids(&n).len(), 2, "nothing changed: no step");
}

#[test]
fn a_stroke_moved_on_two_devices_stays_one() {
    let mut here = Notebook::new().unwrap();
    let p = first_page(&here);
    let a = here.add_stroke(&p, line(0, 1000), 10).unwrap();
    let mut there = reopen(&here);
    let to = |x| vec![(a.clone(), vec![ink(x, x + 1000)])];
    here.change(&p, to(50), vec![], 20).unwrap();
    there.change(&p, to(90), vec![], 30).unwrap();
    here.merge(there);
    assert_eq!(ids(&here), [a]);
}

/// The pages by the text on them.
fn titles(n: &Notebook) -> String {
    let title = |p: &&Page| match p.items().next().map(|i| &i.body) {
        Some(Body::Text(t)) => t.text.clone(),
        _ => "-".to_owned(),
    };
    n.pages().iter().map(title).collect()
}

fn titled(title: &str) -> NewPage {
    let text = TextBox::new([0, 0], 100, 400, [0, 0, 0, 255], title.to_owned());
    NewPage {
        width: A4_WIDTH,
        height: Some(29_700),
        background: Background::ruled(),
        items: vec![Body::Text(text)],
    }
}

fn page_called(n: &Notebook, title: &str) -> Id {
    let at = titles(n).find(title).unwrap();
    n.pages()[at].id.clone()
}

#[test]
fn pages_are_added_moved_and_deleted() {
    let first = vec![titled("a"), titled("b"), titled("c")];
    let mut n = Notebook::from_pages(first, BTreeMap::new(), 1).unwrap();
    let mut seen = vec![titles(&n)];
    // There is no room between pages of an imported note, so all are numbered anew.
    let a = page_called(&n, "a");
    let new = vec![titled("d"), titled("e")];
    assert_eq!(
        n.insert_pages(Some(&a), new, true, 2).unwrap(),
        Changed::Pages
    );
    seen.push(titles(&n));
    n.insert_pages(None, vec![titled("f")], true, 3).unwrap();
    seen.push(titles(&n));
    let (f, c) = (page_called(&n, "f"), page_called(&n, "c"));
    n.move_page(&f, Some(&c)).unwrap();
    seen.push(titles(&n));
    n.move_page(&c, None).unwrap();
    seen.push(titles(&n));
    n.delete_page(&a).unwrap();
    seen.push(titles(&n));
    assert_eq!(
        seen,
        ["abc", "adebc", "fadebc", "adebcf", "cadebf", "cdebf"]
    );
    assert_eq!(n.move_page(&c, Some(&c)), None);
    assert_eq!(n.move_page(&a, None), None, "it is deleted");
    for step in seen.iter().rev().skip(1) {
        assert_eq!(n.undo(), Some(Changed::Pages));
        assert_eq!(titles(&n), *step);
    }
    while n.redo().is_some() {}
    assert_eq!(titles(&n), "cdebf");
    assert_eq!(titles(&reopen(&n)), "cdebf");
    for title in ["c", "d", "e", "b"] {
        n.delete_page(&page_called(&n, title)).unwrap();
    }
    assert_eq!(n.delete_page(&f), None, "one page always stays");
}

#[test]
fn many_pages_fit_in_the_same_place() {
    let mut n = Notebook::from_pages(vec![titled("a"), titled("b")], BTreeMap::new(), 1).unwrap();
    let a = page_called(&n, "a");
    for _ in 0..60 {
        n.insert_pages(Some(&a), vec![titled("x")], false, 2)
            .unwrap();
    }
    let all = titles(&n);
    assert!(all.starts_with("ax") && all.ends_with("xb") && all.len() == 62);
}

#[test]
fn pages_take_the_place_of_an_empty_note_only() {
    let mut n = Notebook::new().unwrap();
    let p = first_page(&n);
    let new = || vec![titled("a"), titled("b")];
    n.insert_pages(Some(&p), new(), true, 2).unwrap();
    assert_eq!(titles(&n), "ab");
    n.undo();
    assert_eq!(first_page(&n), p);
    n.redo();
    assert_eq!(titles(&n), "ab");
    n.undo();
    n.add_stroke(&p, line(0, 9), 1).unwrap();
    n.insert_pages(Some(&p), new(), true, 2).unwrap();
    assert_eq!((n.pages().len(), first_page(&n)), (3, p));
}

#[test]
fn a_deleted_page_comes_back_when_written_on() {
    let first = vec![titled("a"), titled("b"), titled("c")];
    let mut n = Notebook::from_pages(first, BTreeMap::new(), 1).unwrap();
    let b = page_called(&n, "b");
    let mut there = reopen(&n);
    n.delete_page(&b).unwrap();
    n.insert_pages(Some(&b), vec![titled("d")], false, 2)
        .unwrap();
    assert_eq!(titles(&n), "adc", "in the place of the deleted one");

    // Seen by both: it stays deleted.
    let mut same = reopen(&n);
    same.merge(reopen(&there));
    assert_eq!(titles(&same), "adc");
    // Written on elsewhere in the meantime.
    there.add_stroke(&b, line(0, 9), 5).unwrap();
    let mut here = reopen(&n);
    here.merge(reopen(&there));
    there.merge(reopen(&n));
    assert_eq!(here.to_bytes().unwrap(), there.to_bytes().unwrap());
    assert_eq!(here.pages().len(), 4);
    let mut third = reopen(&n);
    third.merge(reopen(&here));
    assert_eq!(third.pages().len(), 4);
    here.delete_page(&b).unwrap();
    here.merge(reopen(&there));
    assert_eq!(titles(&here), "adc", "deleted again with the stroke");

    n.add_stroke(&b, line(0, 9), 5).unwrap();
    assert_eq!(n.pages().len(), 4);
}

#[test]
fn a_page_deleted_here_and_moved_there_is_in_the_same_place_on_both() {
    let first = vec![titled("a"), titled("b"), titled("c")];
    let mut here = Notebook::from_pages(first, BTreeMap::new(), 1).unwrap();
    let mut there = reopen(&here);
    let b = page_called(&here, "b");
    here.delete_page(&b).unwrap();
    let c = page_called(&there, "c");
    there.move_page(&b, Some(&c)).unwrap();
    there.add_stroke(&b, line(0, 9), 5).unwrap();
    let old = reopen(&here);
    here.merge(reopen(&there));
    there.merge(old);
    assert_eq!(here.to_bytes().unwrap(), there.to_bytes().unwrap());
    assert_eq!(here.pages()[2].id, b);
}

#[test]
fn the_newest_paper_wins_on_both_devices() {
    let mut here = Notebook::new().unwrap();
    let p = first_page(&here);
    let mut there = reopen(&here);
    let paper = |kind: &str| Background::new(kind, 500);
    let all = std::slice::from_ref(&p);
    here.set_paper(all, &paper("ruled")).unwrap();
    assert_eq!(here.set_paper(all, &paper("ruled")), None);
    here.set_paper(all, &paper("dots")).unwrap();
    there.set_paper(all, &paper("grid")).unwrap();
    let kind = |n: &Notebook| n.pages()[0].background.kind.clone();
    let mut left = reopen(&here);
    left.merge(reopen(&there));
    there.merge(reopen(&here));
    assert_eq!((&*kind(&left), &*kind(&there)), ("dots", "dots"));
    here.undo();
    assert_eq!(kind(&here), "ruled");
}

#[test]
fn nibs_are_kept_also_newer_ones() {
    let mut note = Notebook::new().unwrap();
    let page = first_page(&note);
    for nib in Nib::ALL {
        let stroke = line(0, 100).with_nib(nib);
        note.add_stroke(&page, stroke, 1).unwrap();
    }
    let pages = reopen(&note).pages()[0].clone();
    let nibs = |page: &Page| -> Vec<Nib> {
        let nib = |i: &Item| match &i.body {
            Body::Stroke(s) => Some(s.nib),
            _ => None,
        };
        page.items().filter_map(nib).collect()
    };
    let mut found = nibs(&pages);
    found.sort_by_key(|nib| *nib as u8);
    assert_eq!(found, Nib::ALL);
    let mut json = serde_json::to_value(line(0, 100)).unwrap();
    assert_eq!(json.get("nib"), None, "as in older versions");
    json["nib"] = "feather".into();
    let new: Stroke = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(new.nib, Nib::Fountain);
    assert_eq!(serde_json::to_value(&new).unwrap(), json);
}

#[test]
fn nibs_write_differently() {
    let at = |x, y, pressure| Point {
        x,
        y,
        pressure,
        time: 0,
    };
    let look = |nib: Nib, x, y, pressure| nib.look(&at(0, 0, pressure), &at(x, y, pressure));
    assert_eq!(look(Nib::Fountain, 9, 0, 500), (0.5, 1.0));
    assert_eq!(look(Nib::Ball, 9, 0, 100), (1.0, 1.0));
    let broad = line(0, 9).with_nib(Nib::Calligraphy).edge().unwrap();
    assert!(broad[0] > 10.0 && broad[1] == -broad[0]);
    assert_eq!(line(0, 9).edge(), None);
    assert!(look(Nib::Pencil, 9, 0, 200).1 < look(Nib::Pencil, 9, 0, 900).1);
}

#[test]
fn paper_has_a_colour() {
    let mut note = Notebook::new().unwrap();
    let page = first_page(&note);
    let blue = Background::ruled().with_color(Some([0xD6, 0xE8, 0xFA, 0xFF]));
    note.set_paper(std::slice::from_ref(&page), &blue).unwrap();
    assert_eq!(note.set_paper(std::slice::from_ref(&page), &blue), None);
    let paper = reopen(&note).pages()[0].background.clone();
    assert_eq!((paper.color, paper.is_dark()), (blue.color, Some(false)));
    let board = Background::blank().with_color(Some([0x1F, 0x3D, 0x32, 0xFF]));
    assert_eq!(board.is_dark(), Some(true));
    // Notes without a colour look as they always did.
    note.undo();
    let paper = serde_json::to_value(&note.pages()[0].background).unwrap();
    assert_eq!(paper.get("color"), None);
    assert_eq!(note.pages()[0].background.is_dark(), None);
}

#[test]
fn text_and_pictures_are_changed_like_strokes() {
    let mut n = Notebook::new().unwrap();
    let p = first_page(&n);
    let png = Media::new(b"\x89PNG\r\n\x1a\n".to_vec()).unwrap();
    let name = n.add_media(png).unwrap();
    assert!(matches!(
        Media::new(b"text".to_vec()),
        Err(InkError::NoMedia)
    ));
    let mut large = vec![0; 200 * 1024 * 1024];
    large[..4].copy_from_slice(b"GIF8");
    assert!(matches!(
        n.add_media(Media::new(large).unwrap()),
        Err(InkError::TooMuchMedia)
    ));
    let picture = Body::Picture(Picture::new([1, 2], [30, 40], name.clone()));
    let change = n.change(&p, vec![], vec![picture], 5).unwrap();
    let is_big = |change| {
        matches!(
            change,
            Some(Changed::Items {
                only_strokes: false,
                ..
            })
        )
    };
    assert!(is_big(change));
    assert!(reopen(&n).media(&name).is_some());
    let id = ids(&n).remove(0);
    let change = n.change(&p, vec![(id, vec![])], vec![], 6).unwrap();
    assert!(is_big(change));
    assert!(is_big(n.undo()));
    assert_eq!(ids(&n).len(), 1);
}
