//! Reading and writing the `.knowlify` file.

use std::collections::{BTreeMap, HashSet};
use std::io::{Cursor, Read, Seek, Write as _};
use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest as _, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::model::{Body, Id, Page};

const FORMAT: &str = "knowlify-note";
const VERSION: u32 = 1;
const NOTE: &str = "note.json";

/// Largest file.
pub const MAX_FILE_MEGABYTES: u64 = 256;
/// Largest text part (the note or one page), unpacked.
const MAX_JSON: u64 = if cfg!(test) { 16 } else { 128 } * 1024 * 1024; // tests stay quick
/// Largest list of pages, unpacked: enough for 50 000 pages. It is taken apart completely, which needs 50 times
/// the memory.
const MAX_HEAD: u64 = 8 * 1024 * 1024;
/// Largest sum of all parts, unpacked. Stops files made to fill the memory.
const MAX_TOTAL: u64 = 1024 * 1024 * 1024;

/// Largest size of the part `name`, unpacked.
fn max_size(name: &str) -> u64 {
    match name {
        NOTE => MAX_HEAD,
        _ if name.ends_with(".json") => MAX_JSON,
        _ => MAX_TOTAL,
    }
}

/// Why a pen note could not be opened or changed.
#[derive(Debug, thiserror::Error)]
pub enum InkError {
    /// Not a picture or PDF this version knows.
    #[error("This kind of file cannot be put into a note.")]
    NoMedia,
    /// The note would get too large.
    #[error("The note would get too large with this file. Please make a new note for it.")]
    TooMuchMedia,
    /// Written by a newer version.
    #[error("This note was made with a newer Knowlify. Please update Knowlify to open it.")]
    Newer,
    /// Not a pen note, or broken; the reason.
    #[error("This pen note is damaged and was not opened: {0}")]
    Damaged(String),
    /// More than fits into memory.
    #[error("This pen note is too large. Please continue in a new note.")]
    TooLarge,
    /// The page is not in the note.
    #[error("This page no longer exists.")]
    NoPage,
    /// The system gave no random numbers.
    #[error("The system could not create a new name: {0}")]
    Random(#[from] getrandom::Error),
}

fn damaged(reason: impl ToString) -> InkError {
    InkError::Damaged(reason.to_string())
}

/// A page's entry in the list of pages.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct PageEntry {
    pub id: Id,
    /// Pages are sorted by this, then by id. There may be gaps.
    pub pos: i64,
    pub rev: u64,
    /// The page was thrown away; its content stays in the file.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// `note.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Head {
    format: String,
    version: u32,
    /// Abilities a program must have to open the note, for changes old versions must not ignore.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    needs: Vec<String>,
    pub id: Id,
    pub pages: Vec<PageEntry>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Head {
    pub fn new(id: Id) -> Self {
        Head {
            format: FORMAT.to_owned(),
            version: VERSION,
            needs: Vec::new(),
            id,
            pages: Vec::new(),
            extra: Map::new(),
        }
    }
}

/// Everything in the file.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Content {
    pub head: Head,
    pub pages: BTreeMap<Id, Page>,
    /// Pictures, PDFs and whatever a newer version put in, by name.
    pub other: BTreeMap<String, Arc<[u8]>>,
}

/// The name of a picture or PDF in the note, made from its content: the same file from two devices is
/// kept once. `None` for a kind of file that is not supported.
pub fn media_name(data: &[u8]) -> Option<String> {
    let ending = match data {
        [0xff, 0xd8, 0xff, ..] => "jpg",
        [0x89, b'P', b'N', b'G', ..] => "png",
        [b'G', b'I', b'F', b'8', ..] => "gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "webp",
        [b'%', b'P', b'D', b'F', ..] => "pdf",
        _ => return None,
    };
    let hash: String = Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Some(format!("media/{hash}.{ending}"))
}

/// A picture or PDF to put into a note. Making it takes a moment for large files.
#[derive(Debug, Clone, PartialEq)]
pub struct Media {
    pub(super) name: String,
    pub(super) data: Arc<[u8]>,
}

impl Media {
    /// Fails for a kind of file that is not supported.
    pub fn new(data: Vec<u8>) -> Result<Self, InkError> {
        let name = media_name(&data).ok_or(InkError::NoMedia)?;
        let data = data.into();
        Ok(Media { name, data })
    }

    /// The file.
    pub fn data(&self) -> &Arc<[u8]> {
        &self.data
    }
}

fn page_name(id: &Id) -> String {
    format!("pages/{}.json", id.as_str())
}

fn json<T: DeserializeOwned>(name: &str, bytes: &[u8]) -> Result<T, InkError> {
    serde_json::from_slice(bytes).map_err(|e| damaged(format!("{name}: {e}")))
}

/// The typed text of a pen note, page by page, to search in. Pictures and PDFs are not even read, and pages with
/// handwriting alone are not taken apart.
pub fn typed_text(file: impl Read + Seek) -> Result<String, InkError> {
    let mut zip = ZipArchive::new(file).map_err(damaged)?;
    let mut left = MAX_TOTAL;
    let mut part = |name: &str| {
        let entry = zip.by_name(name).map_err(damaged)?;
        let limit = max_size(name).min(left);
        let mut data = Vec::new();
        let read = entry.take(limit + 1).read_to_end(&mut data);
        if data.len() as u64 > limit {
            return Err(InkError::TooLarge);
        }
        read.map_err(damaged)?;
        left -= data.len() as u64;
        Ok(data)
    };
    let mut head: Head = json(NOTE, &part(NOTE)?)?;
    head.pages
        .sort_by(|a, b| (a.pos, &a.id).cmp(&(b.pos, &b.id)));
    let mut all = String::new();
    for entry in head.pages.iter().filter(|e| !e.deleted) {
        let name = page_name(&entry.id);
        let data = part(&name)?;
        let word = b"\"text\"";
        if !data.windows(word.len()).any(|w| w == word) {
            continue;
        }
        let page: Page = json(&name, &data)?;
        for item in page.items() {
            if let Body::Text(text) = &item.body {
                all.push_str(&text.text);
                all.push('\n');
            }
        }
    }
    Ok(all)
}

impl Content {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, InkError> {
        let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(damaged)?;
        let mut parts: BTreeMap<String, Arc<[u8]>> = BTreeMap::new();
        let mut left = MAX_TOTAL;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).map_err(damaged)?;
            if entry.is_dir() {
                continue;
            }
            let name = entry.name().to_owned();
            let limit = max_size(&name).min(left);
            // The size in the file's list may lie; what counts is what comes out.
            let mut data = Vec::new();
            let read = (&mut entry).take(limit + 1).read_to_end(&mut data);
            if data.len() as u64 > limit {
                return Err(InkError::TooLarge);
            }
            read.map_err(|e| damaged(format!("{name}: {e}")))?;
            left -= data.len() as u64;
            parts.insert(name, data.into());
        }
        let note = parts.remove(NOTE).ok_or_else(|| damaged("no note.json"))?;
        // Looked at first: the rest of a newer note may not make sense to this version.
        let raw: Value = json(NOTE, &note)?;
        if raw["format"] != FORMAT {
            return Err(damaged("not a Knowlify note"));
        }
        let needs_more = raw["needs"].as_array().is_some_and(|n| !n.is_empty());
        if raw["version"].as_u64() > Some(u64::from(VERSION)) || needs_more {
            return Err(InkError::Newer);
        }
        let head: Head = json(NOTE, &note)?;
        let mut pages = BTreeMap::new();
        for entry in &head.pages {
            let name = page_name(&entry.id);
            let data = parts
                .remove(&name)
                .ok_or_else(|| damaged(format!("{name} is missing")))?;
            let page: Page = json(&name, &data)?;
            if page.id != entry.id {
                return Err(damaged(format!("{name} is another page")));
            }
            let mut ids = HashSet::new();
            if !page.items.iter().all(|i| ids.insert(&i.id)) {
                return Err(damaged(format!("{name} has an item twice")));
            }
            pages.insert(page.id.clone(), page);
        }
        Ok(Content {
            head,
            pages,
            other: parts,
        })
    }

    /// Refuses what [`Self::from_bytes`] would refuse to read, so the old file stays.
    pub fn to_bytes(&self) -> Result<Vec<u8>, InkError> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        // No times inside: the same note always gives the same bytes.
        let packed = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        // Pictures and PDFs are packed already.
        let stored = packed.compression_method(CompressionMethod::Stored);
        let mut left = MAX_TOTAL;
        let mut put = |name: &str, data: &[u8], options| {
            let size = data.len() as u64;
            if size > max_size(name).min(left) {
                return Err(InkError::TooLarge);
            }
            left -= size;
            zip.start_file(name, options)
                .map_err(std::io::Error::from)
                .and_then(|()| zip.write_all(data))
                .map_err(damaged)
        };
        put(
            NOTE,
            &serde_json::to_vec(&self.head).map_err(damaged)?,
            packed,
        )?;
        for (id, page) in &self.pages {
            let data = serde_json::to_vec(page).map_err(damaged)?;
            put(&page_name(id), &data, packed)?;
        }
        for (name, data) in &self.other {
            put(name, data, stored)?;
        }
        let bytes = zip.finish().map_err(damaged)?.into_inner();
        if bytes.len() as u64 > MAX_FILE_MEGABYTES * 1024 * 1024 {
            return Err(InkError::TooLarge);
        }
        Ok(bytes)
    }
}
