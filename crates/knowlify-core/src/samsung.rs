//! Import of Samsung Notes files (`.sdocx`).
//!
//! The format is not documented by Samsung. What is known here comes from the MIT-licensed projects
//! `sdocx2pdf` and `samsung-notes-format`, checked against notes of a Galaxy Tab S6 Lite. The file is a
//! ZIP archive: `note.note` holds title and typed text, `pageIdInfo.dat` the order of the pages, and
//! each `<id>.page` what is on a page. Numbers are little-endian. Every object is a chain of blocks
//! that start with their size, so an unknown part can be skipped.

mod bytes;
mod page;
mod typed;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Seek};

use zip::result::ZipError;
use zip::ZipArchive;

use crate::ink::{Body, InkError, Notebook};
use crate::path::{NoteKind, NotePath, PathError};
use bytes::Bytes;
use typed::Typed;

/// Largest part that is read, unpacked. Stops files made to fill the memory.
const MAX_PART: u64 = 256 * 1024 * 1024;
/// Most that is read of one file, unpacked.
const MAX_TOTAL: u64 = 1024 * 1024 * 1024;
/// Most pages of one note.
const MAX_PAGES: usize = 5000;
/// Longest file name made from a title, in bytes.
const MAX_NAME: usize = 100;

/// Why a file could not be imported.
#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    /// The file could not be read.
    #[error("The file could not be read: {0}")]
    Io(#[from] std::io::Error),
    /// Another kind of file.
    #[error("This is not a Samsung Notes file (.sdocx).")]
    NotSamsung,
    /// Locked with a password.
    #[error("This note is locked. Unlock it in Samsung Notes and export it again.")]
    Locked,
    /// Broken, or a version that is not known yet; the place.
    #[error("This file is damaged or from an unknown version of Samsung Notes ({0}).")]
    Damaged(String),
    /// The pen note could not be made.
    #[error(transparent)]
    Ink(#[from] InkError),
    /// The note's name cannot be used.
    #[error(transparent)]
    Name(#[from] PathError),
}

/// What Knowlify cannot take over yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lost {
    /// Pictures.
    Pictures,
    /// Special paper: a colour, or a template other than lines, squares and dots.
    Paper,
    /// PDF pages to write on.
    PdfPages,
    /// Drawn shapes and straight lines.
    Shapes,
    /// Voice recordings.
    Recordings,
    /// Tape that hides something.
    Tape,
    /// Colours, bold and the like in typed text.
    TextStyles,
    /// Something else, or a part that could not be read.
    Other,
}

impl Lost {
    /// For the report, e.g. "3 pictures".
    pub fn describe(self, count: usize) -> String {
        let what = match (self, count) {
            (Lost::TextStyles, _) => return "colours and styles of typed text".to_owned(),
            (Lost::Pictures, 1) => "picture",
            (Lost::Pictures, _) => "pictures",
            (Lost::Paper, 1) => "special paper",
            (Lost::Paper, _) => "special papers",
            (Lost::PdfPages, 1) => "PDF page",
            (Lost::PdfPages, _) => "PDF pages",
            (Lost::Shapes, 1) => "shape",
            (Lost::Shapes, _) => "shapes",
            (Lost::Recordings, 1) => "voice recording",
            (Lost::Recordings, _) => "voice recordings",
            (Lost::Tape, 1) => "strip of tape",
            (Lost::Tape, _) => "strips of tape",
            (Lost::Other, 1) => "unknown item",
            (Lost::Other, _) => "unknown items",
        };
        format!("{count} {what}")
    }
}

/// How often something was lost.
pub type Losses = BTreeMap<Lost, usize>;

fn lose(lost: &mut Losses, what: Lost, count: u32) {
    if count > 0 {
        let sum = lost.entry(what).or_default();
        *sum = sum.saturating_add(count as usize);
    }
}

/// A converted note.
#[derive(Debug)]
pub struct Imported {
    /// Where it belongs in the vault; another note may have that name already.
    pub path: NotePath,
    /// The new file's content.
    pub bytes: Vec<u8>,
    /// What is missing in it.
    pub lost: Losses,
}

/// Converts the Samsung Notes file `file` called `name` (without its ending) to a note in `folder`.
/// Typed text alone becomes a text note, everything else a pen note.
pub fn import(file: impl Read + Seek, name: &str, folder: &str) -> Result<Imported, ImportError> {
    let mut zip = match ZipArchive::new(file) {
        Ok(zip) => zip,
        Err(ZipError::Io(e)) => return Err(e.into()),
        Err(_) => return Err(ImportError::NotSamsung),
    };
    let mut lost = Losses::new();
    let note = part(&mut zip, "note.note")?.ok_or(ImportError::NotSamsung)?;
    let head = Head::read(&note).map_err(|e| ImportError::Damaged(format!("note.note: {e}")))?;
    lose(&mut lost, Lost::Recordings, head.has_recordings.into());
    let pictures = head.title.objects.saturating_add(head.body.objects);
    lose(&mut lost, Lost::Pictures, pictures);
    let order = part(&mut zip, "pageIdInfo.dat")?
        .ok_or_else(|| ImportError::Damaged("no list of pages".to_owned()))?;
    let order =
        page_order(&order).map_err(|e| ImportError::Damaged(format!("list of pages: {e}")))?;
    let mut pages = Vec::new();
    let mut total = 0;
    for (i, id) in order.iter().enumerate() {
        let broken =
            |e: &dyn std::fmt::Display| ImportError::Damaged(format!("page {}: {e}", i + 1));
        let data = part(&mut zip, &format!("{id}.page"))?.ok_or_else(|| broken(&"missing"))?;
        total += data.len() as u64;
        if total > MAX_TOTAL {
            return Err(broken(&"the note is too large"));
        }
        pages.push(page::read(&data, &head.strings, &mut lost).map_err(|e| broken(&e))?);
    }
    // Samsung Notes always keeps an empty page at the end.
    while pages.last().is_some_and(|p| p.items.is_empty()) {
        pages.pop();
    }

    let title = head.title.text.trim();
    let name = if title.is_empty() { name } else { title };
    let handwriting = pages
        .iter()
        .flat_map(|p| &p.items)
        .any(|i| matches!(i, Body::Stroke(_)));
    let mut texts = vec![&head.body];
    let boxes: Vec<&Typed> = pages.iter().flat_map(|p| &p.typed).collect();
    texts.extend(&boxes);
    if texts.iter().any(|t| t.styled) {
        lose(&mut lost, Lost::TextStyles, 1);
    }
    let (kind, bytes) = if handwriting {
        let width = pages.first().map_or(0, |p| p.width);
        if let (Some(first), Some(body)) = (pages.first_mut(), head.body.on_page(width)) {
            first.items.insert(0, body);
        }
        let pages = pages.into_iter().map(page::Read::into_new).collect();
        let note = Notebook::from_pages(pages, head.created)?;
        (NoteKind::Pen, note.to_bytes()?)
    } else {
        let mut text = format!("# {}\n", one_line(name));
        for typed in texts.iter().filter(|t| !t.text.trim().is_empty()) {
            text.push('\n');
            text.push_str(typed.markdown().trim_end());
            text.push('\n');
        }
        (NoteKind::Text, text.into_bytes())
    };
    Ok(Imported {
        path: new_path(folder, name, kind)?,
        bytes,
        lost,
    })
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A path for `title`, which may contain anything.
fn new_path(folder: &str, title: &str, kind: NoteKind) -> Result<NotePath, PathError> {
    let mut name: String = one_line(title)
        .chars()
        .map(|c| match c {
            '/' | '<' | '>' | ':' | '"' | '\\' | '|' | '?' | '*' | '#' | '^' | '[' | ']' => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .collect();
    while name.len() > MAX_NAME {
        name.pop();
    }
    let name = name.trim_matches(['.', ' ']);
    NotePath::for_new(&format!("{folder}/{name}"), kind)
        .or_else(|_| NotePath::for_new(&format!("{folder}/Note {name}"), kind))
        .or_else(|_| NotePath::for_new(&format!("{folder}/Note"), kind))
}

/// Unpacks the part `name`, if there is one.
fn part(
    zip: &mut ZipArchive<impl Read + Seek>,
    name: &str,
) -> Result<Option<Vec<u8>>, ImportError> {
    let entry = match zip.by_name(name) {
        Ok(entry) => entry,
        Err(ZipError::FileNotFound) => return Ok(None),
        Err(ZipError::Io(e)) => return Err(e.into()),
        Err(ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED)) => {
            return Err(ImportError::Locked)
        }
        Err(e) => return Err(ImportError::Damaged(format!("{name}: {e}"))),
    };
    let mut data = Vec::new();
    let read = entry.take(MAX_PART + 1).read_to_end(&mut data);
    read.map_err(|e| ImportError::Damaged(format!("{name}: {e}")))?;
    if data.len() as u64 > MAX_PART {
        return Err(ImportError::Damaged(format!("{name} is too large")));
    }
    Ok(Some(data))
}

/// Something in the file is not as expected.
#[derive(Debug, thiserror::Error)]
enum Broken {
    #[error("it ends too early")]
    End,
    #[error("a text is not readable")]
    Text,
    #[error("unexpected {0}")]
    Unexpected(&'static str),
}

/// The ids of the pages in order.
fn page_order(data: &[u8]) -> Result<Vec<String>, Broken> {
    let mut b = Bytes::new(data);
    b.skip(32)?; // checksum of note.note
    let count = usize::from(b.u16()?);
    if count > MAX_PAGES {
        return Err(Broken::Unexpected("number of pages"));
    }
    let mut known = HashSet::new();
    (0..count)
        .map(|_| {
            let id = b.text16()?;
            if !known.insert(id.clone()) {
                return Err(Broken::Unexpected("second page of the same name"));
            }
            b.skip(32)?; // checksum of the page
            Ok(id)
        })
        .collect()
}

/// `note.note`: what belongs to the whole note.
struct Head {
    title: Typed,
    /// Typed text that is not in a box.
    body: Typed,
    /// When the note was made, in milliseconds since 1970.
    created: i64,
    has_recordings: bool,
    /// Names used on the pages, such as those of the pens.
    strings: HashMap<u32, String>,
}

impl Head {
    fn read(data: &[u8]) -> Result<Self, Broken> {
        let mut b = Bytes::new(data);
        let extra = b.u32()? as usize;
        b.flags()?;
        let fields = b.flags()?;
        b.skip(4)?; // version
        b.text16()?; // id
        b.skip(4)?; // revision
        let created = b.i64()? / 1000;
        b.skip(8)?; // last change
        b.skip(5 * 4)?; // width, height, two margins, oldest version that can read it
        let mut text = || {
            let size = b.u32()? as usize;
            Typed::of_note(b.take(size)?)
        };
        let title = text()?;
        let body = text()?;

        // The optional fields, in this order. Those after the names are not needed.
        b.seek(extra)?;
        let has = |bit: u32| fields & (1 << bit) != 0;
        if has(0) {
            b.text16()?; // name of the app
        }
        if has(1) {
            b.skip(8)?; // version of the app
            b.text16()?;
        }
        if has(2) {
            for _ in 0..3 {
                b.text16()?; // the author
            }
            b.skip(4)?;
        }
        if has(3) {
            b.skip(16)?; // place
        }
        if has(6) {
            b.text16()?; // template
        }
        if has(7) {
            b.skip(4)?; // last page edited
        }
        if has(9) {
            b.skip(12)?; // its picture and time
        }
        let mut strings = HashMap::new();
        if has(10) && b.u32()? > 0 {
            for _ in 0..b.u16()? {
                strings.insert(b.u32()?, b.text16()?);
            }
        }
        Ok(Head {
            title,
            body,
            created,
            has_recordings: has(13),
            strings,
        })
    }
}

#[cfg(test)]
mod tests;
