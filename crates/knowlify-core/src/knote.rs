//! The file format of pen notes, `.knote`: a ZIP file with
//!
//! - `manifest.cbor`: format name, version, and the pages in order (id, size, paper),
//! - `pages/<id>.cbor`: what is on a page, lowest first,
//! - anything else a newer Knowlify put there.
//!
//! Unknown fields, items and files are written back unchanged, so an older Knowlify does not
//! destroy what a newer one added. A change that older versions must not touch raises
//! `min_reader`; they then refuse the file.

use std::collections::BTreeMap;
use std::io::{self, Cursor, Read as _, Write as _};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;

pub use ciborium::Value;

use crate::ink::{Id, Item, Page, Paper, Point, Stroke, Tool};

/// Version of the format written by this program. 0 = draft until the first public release.
const VERSION: u32 = 0;

const FORMAT: &str = "knowlify-pen-note";
const MANIFEST: &str = "manifest.cbor";

/// More than this many unpacked bytes are not read (a damaged or malicious file).
const MAX_UNPACKED: u64 = 2 * 1024 * 1024 * 1024;

/// Positions are stored in 1/100 point, up to this far from the page's corner (10 metres).
const MAX_POSITION: f32 = 28_346.0;

/// Fields that this version does not know.
pub type Extra = BTreeMap<String, Value>;

/// Why a pen note could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum FormatError {
    /// Not a pen note, or damaged.
    #[error("This file is damaged or not a Knowlify pen note ({0}).")]
    Damaged(String),
    /// Written by a newer version that this one must not touch.
    #[error("This note was made with a newer Knowlify. Please update Knowlify to open it.")]
    TooNew,
}

fn damaged(reason: impl ToString) -> FormatError {
    FormatError::Damaged(reason.to_string())
}

/// Parts of a file that are kept but not understood.
#[derive(Debug, Default)]
pub struct Rest {
    version: u32,
    manifest: Extra,
    /// Per page: fields of its file besides the items.
    pages: BTreeMap<Id, Extra>,
    files: Vec<(String, Arc<[u8]>)>,
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    format: String,
    version: u32,
    /// Programs that only know older versions must not open the file.
    min_reader: u32,
    pages: Vec<PageEntry>,
    #[serde(flatten)]
    extra: Extra,
}

#[derive(Serialize, Deserialize)]
struct PageEntry {
    id: u64,
    width: f32,
    height: f32,
    paper: String,
    #[serde(flatten)]
    extra: Extra,
}

#[derive(Serialize, Deserialize)]
struct PageFile {
    items: Vec<Value>,
    #[serde(flatten)]
    extra: Extra,
}

#[derive(Serialize, Deserialize)]
struct StrokeItem {
    kind: String,
    id: u64,
    tool: String,
    #[serde(with = "serde_bytes")]
    color: Vec<u8>,
    width: f32,
    #[serde(with = "serde_bytes")]
    points: Vec<u8>,
    #[serde(flatten)]
    extra: Extra,
}

/// `point` as the file can hold it; `None` if it is no usable position.
pub(crate) fn rounded(point: Point) -> Option<Point> {
    let usable = |v: f32| v.is_finite() && v.abs() <= MAX_POSITION;
    (usable(point.x) && usable(point.y)).then(|| from_units(to_units(point)))
}

/// Position in 1/100 point, pressure in 1/1023, time in ms.
fn to_units(p: Point) -> [i64; 4] {
    let pressure = if p.pressure.is_nan() { 0.0 } else { p.pressure };
    [
        (f64::from(p.x) * 100.0).round() as i64,
        (f64::from(p.y) * 100.0).round() as i64,
        (f64::from(pressure.clamp(0.0, 1.0)) * 1023.0).round() as i64,
        i64::from(p.time),
    ]
}

fn from_units([x, y, pressure, time]: [i64; 4]) -> Point {
    Point {
        x: (x as f64 / 100.0) as f32,
        y: (y as f64 / 100.0) as f32,
        pressure: (pressure as f64 / 1023.0) as f32,
        time: u32::try_from(time).unwrap_or(0),
    }
}

/// Packs points: every value as the difference to the point before, small numbers in few bytes.
fn pack(points: &[Point]) -> Vec<u8> {
    let mut out = Vec::with_capacity(points.len() * 6);
    let mut last = [0_i64; 4];
    for point in points {
        let now = to_units(*point);
        for (now, last) in now.iter().zip(last) {
            let difference = now - last;
            // Zigzag: the sign goes into the lowest bit.
            let mut rest = ((difference << 1) ^ (difference >> 63)) as u64;
            while rest >= 0x80 {
                out.push(rest as u8 | 0x80);
                rest >>= 7;
            }
            out.push(rest as u8);
        }
        last = now;
    }
    out
}

/// The reverse of [`pack`]; `None` if the data is damaged.
fn unpack(bytes: &[u8]) -> Option<Vec<Point>> {
    let mut points = Vec::with_capacity(bytes.len() / 5);
    let mut last = [0_i64; 4];
    let mut bytes = bytes.iter();
    while !bytes.as_slice().is_empty() {
        for value in &mut last {
            let (mut rest, mut shift) = (0_u64, 0);
            loop {
                let byte = *bytes.next()?;
                rest |= u64::from(byte & 0x7f).checked_shl(shift)?;
                if byte & 0x80 == 0 {
                    break;
                }
                shift += 7;
            }
            let difference = (rest >> 1) as i64 ^ -((rest & 1) as i64);
            *value = value.checked_add(difference)?;
        }
        let limit = (MAX_POSITION * 100.0) as i64;
        if last[0].abs() > limit || last[1].abs() > limit {
            return None;
        }
        points.push(from_units(last));
    }
    Some(points)
}

const TOOLS: [(&str, Tool); 2] = [("pen", Tool::Pen), ("marker", Tool::Marker)];
const PAPERS: [(&str, Paper); 3] = [
    ("blank", Paper::Blank),
    ("lines", Paper::Lines),
    ("grid", Paper::Grid),
];

/// The value called `name`.
fn named<T: Copy>(table: &[(&str, T)], name: &str) -> Option<T> {
    table.iter().find(|(n, _)| *n == name).map(|(_, v)| *v)
}

/// The name of `value`.
fn name_of<T: PartialEq>(table: &[(&'static str, T)], value: &T) -> &'static str {
    table
        .iter()
        .find(|(_, v)| v == value)
        .map_or("", |(name, _)| name)
}

/// Reads an item; what is not understood stays as it is.
fn read_item(value: Value) -> Item {
    let known = || {
        let item: StrokeItem = value.deserialized().ok()?;
        if item.kind != "stroke" || !item.width.is_finite() {
            return None;
        }
        Some(Item::Stroke(Arc::new(Stroke {
            id: Id(item.id),
            tool: named(&TOOLS, &item.tool)?,
            color: item.color.try_into().ok()?,
            width: item.width,
            points: unpack(&item.points)?,
            extra: item.extra,
        })))
    };
    known().unwrap_or(Item::Unknown(value))
}

fn write_item(item: &Item) -> Result<Value, FormatError> {
    match item {
        Item::Unknown(value) => Ok(value.clone()),
        Item::Stroke(stroke) => Value::serialized(&StrokeItem {
            kind: "stroke".to_owned(),
            id: stroke.id.0,
            tool: name_of(&TOOLS, &stroke.tool).to_owned(),
            color: stroke.color.to_vec(),
            width: stroke.width,
            points: pack(&stroke.points),
            extra: stroke.extra.clone(),
        })
        .map_err(damaged),
    }
}

fn page_name(id: Id) -> String {
    format!("pages/{:016x}.cbor", id.0)
}

/// Reads a pen note's pages, and what has to be kept.
pub(crate) fn read(bytes: &[u8]) -> Result<(Vec<Page>, Rest), FormatError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(damaged)?;
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut left = MAX_UNPACKED;
    for i in 0..archive.len() {
        let file = archive.by_index(i).map_err(damaged)?;
        let name = file.name().to_owned();
        let mut content = Vec::new();
        file.take(left + 1)
            .read_to_end(&mut content)
            .map_err(damaged)?;
        left = left
            .checked_sub(content.len() as u64)
            .ok_or_else(|| damaged("too large"))?;
        files.insert(name, content);
    }

    let manifest = files
        .remove(MANIFEST)
        .ok_or_else(|| damaged("no manifest"))?;
    let manifest: Manifest = ciborium::from_reader(&manifest[..]).map_err(damaged)?;
    if manifest.format != FORMAT {
        return Err(damaged("another format"));
    }
    if manifest.min_reader > VERSION {
        return Err(FormatError::TooNew);
    }
    let mut rest = Rest {
        version: manifest.version,
        manifest: manifest.extra,
        ..Rest::default()
    };
    let mut pages = Vec::with_capacity(manifest.pages.len());
    for entry in manifest.pages {
        let id = Id(entry.id);
        let size_ok = |v: f32| v.is_finite() && v > 0.0 && v <= MAX_POSITION;
        if !size_ok(entry.width) || !size_ok(entry.height) {
            return Err(damaged("page size"));
        }
        let file = files
            .remove(&page_name(id))
            .ok_or_else(|| damaged("a page is missing"))?;
        let file: PageFile = ciborium::from_reader(&file[..]).map_err(damaged)?;
        rest.pages.insert(id, file.extra);
        let mut extra = entry.extra;
        let paper = named(&PAPERS, &entry.paper).unwrap_or_else(|| {
            // Shown blank, but written back as it was.
            extra.insert("paper".to_owned(), Value::Text(entry.paper));
            Paper::Blank
        });
        pages.push(Page {
            id,
            width: entry.width,
            height: entry.height,
            paper,
            items: file.items.into_iter().map(read_item).collect(),
            extra,
        });
    }
    rest.files = files.into_iter().map(|(n, c)| (n, c.into())).collect();
    Ok((pages, rest))
}

/// Writes a pen note.
pub(crate) fn write(pages: &[Page], rest: &Rest) -> Result<Vec<u8>, FormatError> {
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let mut put = |name: &str, content: &[u8]| -> Result<(), FormatError> {
        // Fast: saving happens every few seconds while writing. The time stays at its default,
        // so equal notes give equal files.
        let options = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .compression_level(Some(1))
            .large_file(content.len() as u64 >= u64::from(u32::MAX));
        archive.start_file(name, options).map_err(damaged)?;
        archive
            .write_all(content)
            .map_err(|e: io::Error| damaged(e))
    };
    let entries = pages.iter().map(|page| {
        let mut extra = page.extra.clone();
        let paper = match extra.remove("paper") {
            Some(Value::Text(unknown)) => unknown,
            _ => name_of(&PAPERS, &page.paper).to_owned(),
        };
        PageEntry {
            id: page.id.0,
            width: page.width,
            height: page.height,
            paper,
            extra,
        }
    });
    let manifest = Manifest {
        format: FORMAT.to_owned(),
        // A newer version's number stays, because its additions stay too.
        version: rest.version,
        min_reader: 0,
        pages: entries.collect(),
        extra: rest.manifest.clone(),
    };
    put(MANIFEST, &to_cbor(&manifest)?)?;
    for page in pages {
        let items: Result<Vec<Value>, FormatError> = page.items.iter().map(write_item).collect();
        let file = PageFile {
            items: items?,
            extra: rest.pages.get(&page.id).cloned().unwrap_or_default(),
        };
        put(&page_name(page.id), &to_cbor(&file)?)?;
    }
    for (name, content) in &rest.files {
        put(name, content)?;
    }
    Ok(archive.finish().map_err(damaged)?.into_inner())
}

fn to_cbor(value: &impl Serialize) -> Result<Vec<u8>, FormatError> {
    let mut out = Vec::new();
    ciborium::into_writer(value, &mut out).map_err(damaged)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ink::PenNote;

    /// A stroke like handwriting: small steps, 8 ms apart.
    fn scribble(seed: usize, len: usize) -> Stroke {
        let point = |i: usize| Point {
            x: 50.0 + (seed % 40) as f32 * 12.0 + (i as f32 * 0.7).sin() * 6.0,
            y: 50.0 + (seed / 40 % 60) as f32 * 12.0 + (i as f32 * 0.4).cos() * 5.0,
            pressure: 0.4 + (i as f32 * 0.1).sin() * 0.3,
            time: i as u32 * 8,
        };
        Stroke::new(Tool::Pen, [20, 30, 200, 255], 1.6, (0..len).map(point))
    }

    fn reopen(note: &PenNote) -> PenNote {
        PenNote::from_bytes(note.to_bytes().unwrap().into()).unwrap()
    }

    /// Unpacks a file, lets `change` edit its parts, and packs it again.
    fn tamper(bytes: &[u8], change: impl Fn(&str, Value) -> Value) -> Vec<u8> {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for i in 0..archive.len() {
            let file = archive.by_index(i).unwrap();
            let name = file.name().to_owned();
            let value = change(&name, ciborium::from_reader(file).unwrap());
            out.start_file(&*name, SimpleFileOptions::default())
                .unwrap();
            out.write_all(&to_cbor(&value).unwrap()).unwrap();
        }
        out.start_file("media/new", SimpleFileOptions::default())
            .unwrap();
        out.write_all(b"from the future").unwrap();
        out.finish().unwrap().into_inner()
    }

    fn set(value: &mut Value, key: &str, to: Value) {
        let map = value.as_map_mut().unwrap();
        map.retain(|(k, _)| k.as_text() != Some(key));
        map.push((Value::Text(key.to_owned()), to));
    }

    #[test]
    fn a_note_survives_saving_and_loading() {
        let mut note = PenNote::new();
        note.add_stroke(0, scribble(1, 50));
        note.add_stroke(0, Stroke::new(Tool::Marker, [255, 255, 0, 128], 12.0, []));
        note.insert_page(1);
        note.add_stroke(1, scribble(2, 1));
        let again = reopen(&note);
        assert_eq!(again.pages(), note.pages());
        assert!(!again.is_dirty());
        assert_eq!(again.to_bytes().unwrap(), note.to_bytes().unwrap());
    }

    #[test]
    fn extreme_points_are_rounded_or_left_out() {
        let point = |x: f32, pressure: f32| Point {
            x,
            y: -3.004,
            pressure,
            time: u32::MAX,
        };
        let points = [
            point(f32::NAN, 0.5),
            point(1e9, 0.5),
            point(28_000.0, 7.0),
            point(-1.0, f32::NAN),
        ];
        let stroke = Stroke::new(Tool::Pen, [0; 4], 1.0, points);
        assert_eq!(stroke.points.len(), 2);
        assert_eq!(stroke.points[0].pressure, 1.0);
        assert_eq!(unpack(&pack(&stroke.points)).unwrap(), stroke.points);
    }

    #[test]
    fn what_a_newer_version_added_is_kept() {
        let mut note = PenNote::new();
        note.add_stroke(0, scribble(1, 5));
        let newer = tamper(&note.to_bytes().unwrap(), |name, mut value| {
            set(&mut value, "future", Value::Bool(true));
            if name == MANIFEST {
                set(&mut value, "version", 9.into());
                let pages = value.as_map_mut().unwrap();
                for (key, pages) in pages {
                    if key.as_text() == Some("pages") {
                        let page = &mut pages.as_array_mut().unwrap()[0];
                        set(page, "paper", Value::Text("music".to_owned()));
                    }
                }
            } else {
                for (key, items) in value.as_map_mut().unwrap() {
                    if key.as_text() == Some("items") {
                        let items = items.as_array_mut().unwrap();
                        set(&mut items[0], "tilt", 3.into());
                        items.push(Value::Text("a hologram".to_owned()));
                    }
                }
            }
            value
        });
        let mut note = PenNote::from_bytes(newer.into()).unwrap();
        assert_eq!(note.pages()[0].strokes().count(), 1);
        note.add_stroke(0, scribble(2, 5));
        let saved = note.to_bytes().unwrap();
        let mut seen = Vec::new();
        let mut archive = zip::ZipArchive::new(Cursor::new(&saved)).unwrap();
        for i in 0..archive.len() {
            let mut file = archive.by_index(i).unwrap();
            let mut content = Vec::new();
            file.read_to_end(&mut content).unwrap();
            if file.name() == "media/new" {
                assert_eq!(content, b"from the future");
            } else {
                let value: Value = ciborium::from_reader(&content[..]).unwrap();
                seen.push(format!("{value:?}"));
            }
        }
        let seen = seen.join("\n");
        for kept in ["music", "tilt", "a hologram"] {
            assert!(seen.contains(kept), "{kept}");
        }
        assert_eq!(seen.matches("future").count(), 2);
        assert_eq!(reopen(&note).pages(), note.pages());
    }

    #[test]
    fn a_file_for_newer_programs_only_is_refused() {
        let bytes = tamper(&PenNote::new().to_bytes().unwrap(), |name, mut value| {
            if name == MANIFEST {
                set(&mut value, "min_reader", (VERSION + 1).into());
            }
            value
        });
        assert!(matches!(
            PenNote::from_bytes(bytes.into()),
            Err(FormatError::TooNew)
        ));
    }

    #[test]
    fn damaged_files_give_an_error() {
        let mut note = PenNote::new();
        note.add_stroke(0, scribble(1, 50));
        let good = note.to_bytes().unwrap();
        for cut in (1..good.len()).step_by(7) {
            assert!(PenNote::from_bytes(good[..cut].into()).is_err());
        }
        // Wrong bytes anywhere: an error or another note, but never a crash.
        for at in 0..good.len() {
            let mut bad = good.clone();
            bad[at] ^= 0x55;
            let _ = PenNote::from_bytes(bad.into());
        }
        assert!(PenNote::from_bytes(b"# text"[..].into()).is_err());
        assert_eq!(unpack(&[0x80]), None);
        assert_eq!(unpack(&[0xff; 40]), None);
        assert_eq!(PenNote::from_bytes([].into()).unwrap().pages().len(), 1);
    }

    /// Files in this format exist since 2026-12-23 and must stay readable.
    #[test]
    fn the_stored_sample_still_opens() {
        let sample = include_bytes!("../tests/samples/draft-0.knote");
        let note = PenNote::from_bytes(sample[..].into()).unwrap();
        assert_eq!(note.pages().len(), 2);
        let strokes: Vec<_> = note.pages()[0].strokes().collect();
        assert_eq!(strokes.len(), 3);
        assert_eq!(strokes[0].points.len(), 40);
        assert_eq!(strokes[2].tool, Tool::Marker);
    }

    /// Run with `cargo test --release -p knowlify-core -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement"]
    fn measure_a_very_large_note() {
        let mut note = PenNote::new();
        for page in 0..200 {
            note.insert_page(page + 1);
            for n in 0..500 {
                note.add_stroke(page, scribble(n, 40));
            }
        }
        let start = std::time::Instant::now();
        let bytes = note.to_bytes().unwrap();
        println!("write: {:?}, {} KB", start.elapsed(), bytes.len() / 1024);
        let start = std::time::Instant::now();
        PenNote::from_bytes(bytes.into()).unwrap();
        println!("read: {:?}", start.elapsed());
    }

    /// Writes the sample for [`the_stored_sample_still_opens`]; only for a new format version.
    #[test]
    #[ignore = "writes a sample file"]
    fn write_sample() {
        let mut note = PenNote::new();
        note.add_stroke(0, scribble(1, 40));
        note.add_stroke(0, scribble(2, 40));
        note.add_stroke(
            0,
            Stroke::new(
                Tool::Marker,
                [255, 220, 0, 120],
                14.0,
                scribble(3, 9).points,
            ),
        );
        note.insert_page(1);
        let path = format!(
            "{}/tests/samples/draft-{VERSION}.knote",
            env!("CARGO_MANIFEST_DIR")
        );
        std::fs::write(path, note.to_bytes().unwrap()).unwrap();
    }
}
