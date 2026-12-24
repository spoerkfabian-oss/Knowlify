//! What the Android app uses of `knowlify-core`. Kotlin code is generated from the items marked
//! with `uniffi`.
//!
//! Everything that touches files must be called from a background thread. The rest is quick and
//! never waits for a running save.

use std::fmt::Display;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::UNIX_EPOCH;

use knowlify_core::ink::{Body, Changed, Id, Item, Notebook, Point, Stroke, Tool};
use knowlify_core::path::{NoteKind, NotePath};
use knowlify_core::vault::{SaveError, ScanItem, Vault};

uniffi::setup_scaffolding!();

/// Highest number tried for `Sketch (copy 7).knowlify`.
const MAX_COPIES: u32 = 99;

/// How often a save starts again because the file changed meanwhile.
const MAX_TRIES: u32 = 10;

/// Something went wrong; the message says what the user can do.
#[derive(Debug, thiserror::Error, uniffi::Error)]
#[uniffi(flat_error)]
pub enum Problem {
    /// The reason.
    #[error("{0}")]
    Failed(String),
}

fn failed(reason: impl Display) -> Problem {
    Problem::Failed(reason.to_string())
}

/// A pen note in the list.
#[derive(Debug, PartialEq, uniffi::Record)]
pub struct NoteInfo {
    /// Its place in the notes folder.
    pub path: String,
    /// Its name.
    pub title: String,
    /// The folder it is in, empty for the notes folder itself.
    pub folder: String,
    /// Last change in milliseconds since 1970; 0 = unknown.
    pub modified: i64,
}

/// The pen notes, and how many files or folders could not be read.
#[derive(Debug, PartialEq, uniffi::Record)]
pub struct NoteList {
    /// Newest first.
    pub notes: Vec<NoteInfo>,
    /// Files and folders that could not be read.
    pub unreadable: u32,
}

/// A stroke as the app draws it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PenStroke {
    /// Its name.
    pub id: String,
    /// Strokes are drawn in this order, then by id.
    pub at: i64,
    /// Marker or pen.
    pub marker: bool,
    /// `0xAARRGGBB`
    pub color: i32,
    /// Width in 1/100 mm.
    pub width: u32,
    /// For each point four numbers (32 bit, little endian): x and y in 1/100 mm, pressure from 0
    /// to 1000, milliseconds since the start.
    pub points: Vec<u8>,
}

/// What undo or redo changed on the page.
#[derive(Debug, Default, PartialEq, uniffi::Record)]
pub struct PageChange {
    /// Strokes that are there now.
    pub added: Vec<PenStroke>,
    /// Strokes that are gone.
    pub removed: Vec<String>,
}

fn pack(points: &[Point]) -> Vec<u8> {
    points
        .iter()
        .flat_map(|p| [p.x, p.y, p.pressure, p.time])
        .flat_map(i32::to_le_bytes)
        .collect()
}

fn unpack(bytes: &[u8]) -> Vec<Point> {
    let number = |b: &[u8]| i32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    bytes
        .chunks_exact(16)
        .map(|b| Point {
            x: number(&b[0..4]),
            y: number(&b[4..8]),
            pressure: number(&b[8..12]),
            time: number(&b[12..16]),
        })
        .collect()
}

fn pen_stroke(item: &Item) -> Option<PenStroke> {
    let Body::Stroke(stroke) = &item.body else {
        return None;
    };
    let [r, g, b, a] = stroke.color;
    Some(PenStroke {
        id: item.id.as_str().to_owned(),
        at: item.at,
        marker: stroke.tool == Tool::Marker,
        color: i32::from_be_bytes([a, r, g, b]),
        width: stroke.width,
        points: pack(&stroke.points),
    })
}

/// The folder with the notes.
#[derive(uniffi::Object)]
pub struct NotesFolder {
    vault: Vault,
}

#[uniffi::export]
impl NotesFolder {
    /// Opens the folder; makes it if it is not there.
    #[uniffi::constructor]
    pub fn open(path: String) -> Result<Arc<Self>, Problem> {
        std::fs::create_dir_all(&path)
            .map_err(|e| failed(format!("The folder {path} cannot be made: {e}")))?;
        let vault = Vault::open(Path::new(&path)).map_err(failed)?;
        Ok(Arc::new(NotesFolder { vault }))
    }

    /// Looks for all pen notes.
    pub fn pen_notes(&self) -> NoteList {
        let mut list = NoteList {
            notes: Vec::new(),
            unreadable: 0,
        };
        for item in self.vault.scan() {
            match item {
                ScanItem::Note(path, stamp) if path.kind() == NoteKind::Pen => {
                    let modified = stamp
                        .modified
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .and_then(|d| i64::try_from(d.as_millis()).ok());
                    list.notes.push(NoteInfo {
                        path: path.as_str().to_owned(),
                        title: path.title().to_owned(),
                        folder: path.folder().to_owned(),
                        modified: modified.unwrap_or_default(),
                    });
                }
                ScanItem::Note(..) => {}
                ScanItem::FolderFailed(_) | ScanItem::BadName(_) => list.unreadable += 1,
            }
        }
        list.notes
            .sort_by(|a, b| (b.modified, &a.path).cmp(&(a.modified, &b.path)));
        list
    }

    /// Makes an empty pen note called `name`, or `name (copy)` and so on if that exists.
    pub fn create_pen_note(&self, name: String) -> Result<Arc<PenNote>, Problem> {
        let path = NotePath::for_new(&name, NoteKind::Pen).map_err(failed)?;
        let note = Notebook::new().map_err(failed)?;
        let bytes: Arc<[u8]> = note.to_bytes().map_err(failed)?.into();
        let path = create_free(&self.vault, &path, &bytes).map_err(failed)?;
        PenNote::new(self.vault.clone(), path, note, bytes)
    }

    /// Opens a pen note of the list.
    pub fn open_pen_note(&self, path: String) -> Result<Arc<PenNote>, Problem> {
        let path = NotePath::existing(&path).map_err(failed)?;
        let (bytes, _) = self.vault.read(&path).map_err(failed)?;
        let note = Notebook::from_bytes(&bytes).map_err(failed)?;
        PenNote::new(self.vault.clone(), path, note, bytes)
    }
}

/// Writes a new file under `path`, or a copy's name if that is taken.
fn create_free(vault: &Vault, path: &NotePath, bytes: &[u8]) -> Result<NotePath, SaveError> {
    let names = std::iter::once(path.clone()).chain((1..=MAX_COPIES).map(|n| path.copy(n)));
    for name in names {
        match vault.create(&name, bytes) {
            Err(SaveError::Exists) => {}
            result => return result.map(|_| name),
        }
    }
    Err(SaveError::Exists)
}

/// An open pen note. Shows its first page.
#[derive(uniffi::Object)]
pub struct PenNote {
    vault: Vault,
    page: Id,
    open: Mutex<Open>,
    /// Held while saving, so two saves never overtake each other.
    saving: Mutex<()>,
}

struct Open {
    path: NotePath,
    note: Notebook,
    /// What the file should contain.
    base: Arc<[u8]>,
    /// Counts the changes.
    edits: u64,
    /// The value of `edits` that is in the file.
    saved: u64,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic elsewhere must not cost the user the note: its data is changed in whole steps.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl PenNote {
    fn new(
        vault: Vault,
        path: NotePath,
        note: Notebook,
        base: Arc<[u8]>,
    ) -> Result<Arc<Self>, Problem> {
        let page = note
            .pages()
            .first()
            .map(|p| p.id.clone())
            .ok_or_else(|| failed("This note has no pages."))?;
        Ok(Arc::new(PenNote {
            vault,
            page,
            open: Mutex::new(Open {
                path,
                note,
                base,
                edits: 0,
                saved: 0,
            }),
            saving: Mutex::new(()),
        }))
    }

    fn step(&self, step: fn(&mut Notebook) -> Option<Changed>) -> PageChange {
        let mut open = lock(&self.open);
        let Some(changed) = step(&mut open.note) else {
            return PageChange::default();
        };
        open.edits += 1;
        let mut change = PageChange::default();
        let pages = open.note.pages();
        if let Some(page) = pages.iter().find(|p| p.id == changed.page) {
            for id in changed.items {
                match page.item(&id) {
                    Some(item) => change.added.extend(pen_stroke(item)),
                    None => change.removed.push(id.as_str().to_owned()),
                }
            }
        }
        change
    }
}

#[uniffi::export]
impl PenNote {
    /// The note's name.
    pub fn title(&self) -> String {
        lock(&self.open).path.title().to_owned()
    }

    /// All strokes from bottom to top.
    pub fn strokes(&self) -> Vec<PenStroke> {
        let open = lock(&self.open);
        let pages = open.note.pages();
        pages
            .iter()
            .find(|p| p.id == self.page)
            .map(|p| p.items().filter_map(pen_stroke).collect())
            .unwrap_or_default()
    }

    /// Adds a finished stroke on top. Its `id` and `at` are ignored; the result has the real
    /// ones and no points. `now` is in milliseconds since 1970.
    pub fn add(&self, stroke: PenStroke, now: i64) -> Result<PenStroke, Problem> {
        let [a, r, g, b] = stroke.color.to_be_bytes();
        let tool = if stroke.marker {
            Tool::Marker
        } else {
            Tool::Pen
        };
        let new = Stroke::new(tool, [r, g, b, a], stroke.width, unpack(&stroke.points));
        let mut open = lock(&self.open);
        let id = open.note.add_stroke(&self.page, new, now).map_err(failed)?;
        open.edits += 1;
        let pages = open.note.pages();
        let item = pages.iter().find_map(|p| p.item(&id));
        Ok(PenStroke {
            id: id.as_str().to_owned(),
            at: item.map_or(now, |i| i.at),
            points: Vec::new(),
            ..stroke
        })
    }

    /// Erases strokes in one undo step.
    pub fn erase(&self, ids: Vec<String>) -> Result<(), Problem> {
        let ids: Result<Vec<Id>, _> = ids.into_iter().map(Id::try_from).collect();
        let mut open = lock(&self.open);
        open.note
            .erase(&self.page, &ids.map_err(failed)?)
            .map_err(failed)?;
        open.edits += 1;
        Ok(())
    }

    /// Takes back the last change.
    pub fn undo(&self) -> PageChange {
        self.step(Notebook::undo)
    }

    /// Does the last undone change again.
    pub fn redo(&self) -> PageChange {
        self.step(Notebook::redo)
    }

    /// Whether there is something to undo.
    pub fn can_undo(&self) -> bool {
        lock(&self.open).note.can_undo()
    }

    /// Whether there is something to redo.
    pub fn can_redo(&self) -> bool {
        lock(&self.open).note.can_redo()
    }

    /// Whether something is not in the file yet.
    pub fn is_unsaved(&self) -> bool {
        let open = lock(&self.open);
        open.edits != open.saved
    }

    /// Writes all changes to the file. Nothing in the file is ever lost: if another device or
    /// program changed the note, both versions are brought together; if the file is now something
    /// else, this note goes into a new file; if the file is gone, it is made again.
    /// Returns whether [`Self::strokes`] must be asked again, because strokes were added or
    /// erased elsewhere.
    pub fn save(&self) -> Result<bool, Problem> {
        let _one_at_a_time = lock(&self.saving);
        let mut merged = false;
        for _ in 0..MAX_TRIES {
            let (path, note, base, edits) = {
                let open = lock(&self.open);
                if open.edits == open.saved {
                    return Ok(merged);
                }
                (
                    open.path.clone(),
                    open.note.clone(),
                    open.base.clone(),
                    open.edits,
                )
            };
            let bytes: Arc<[u8]> = note.to_bytes().map_err(failed)?.into();
            let path = match self.vault.save(&path, &bytes, &base) {
                Ok(_) => path,
                Err(SaveError::Missing) => {
                    create_free(&self.vault, &path, &bytes).map_err(failed)?
                }
                Err(SaveError::ChangedOnDisk(theirs)) => match Notebook::from_bytes(&theirs) {
                    Ok(theirs_note) if theirs_note.is_same_note(&note) => {
                        let mut open = lock(&self.open);
                        open.note.merge(theirs_note);
                        open.base = theirs;
                        open.edits += 1;
                        merged = true;
                        continue;
                    }
                    _ => create_free(&self.vault, &path.copy(1), &bytes).map_err(failed)?,
                },
                Err(e) => return Err(failed(e)),
            };
            let mut open = lock(&self.open);
            open.path = path;
            open.base = bytes;
            open.saved = edits;
            return Ok(merged);
        }
        Err(failed(
            "Another program keeps changing this note. Please try again.",
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn folder() -> (tempfile::TempDir, Arc<NotesFolder>) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Documents/Knowlify");
        let notes = NotesFolder::open(path.to_str().unwrap().to_owned()).unwrap();
        (dir, notes)
    }

    fn stroke(x: i32) -> PenStroke {
        PenStroke {
            id: String::new(),
            at: 0,
            marker: x % 2 == 1,
            color: 0x70FF_C107,
            width: 63,
            points: [x, 2, 500, 0, x + 1, -3, 1000, 8]
                .into_iter()
                .flat_map(i32::to_le_bytes)
                .collect(),
        }
    }

    fn titles(notes: &NotesFolder) -> Vec<String> {
        let mut titles: Vec<String> = notes
            .pen_notes()
            .notes
            .into_iter()
            .map(|n| n.title)
            .collect();
        titles.sort();
        titles
    }

    /// The first numbers of the strokes tell them apart.
    fn firsts(note: &PenNote) -> Vec<i32> {
        note.strokes()
            .iter()
            .map(|s| unpack(&s.points)[0].x)
            .collect()
    }

    #[test]
    fn writing_is_there_after_opening_again() {
        let (_dir, notes) = folder();
        let note = notes.create_pen_note("Skizze".into()).unwrap();
        let first = note.add(stroke(1), 10).unwrap();
        note.add(stroke(2), 20).unwrap();
        note.erase(vec![first.id.clone()]).unwrap();
        assert!(note.is_unsaved());
        assert!(!note.save().unwrap());
        assert!(!note.is_unsaved());

        let again = notes.open_pen_note("Skizze.knowlify".into()).unwrap();
        let mut expected = stroke(2);
        let read = again.strokes();
        expected.id.clone_from(&read[0].id);
        expected.at = 20;
        assert_eq!(read, [expected]);
        assert_eq!(titles(&notes), ["Skizze"]);

        let change = note.undo();
        assert_eq!((change.added.len(), change.removed.len()), (1, 0));
        assert_eq!((&change.added[0].id, change.added[0].at), (&first.id, 10));
        assert_eq!(note.redo().removed, [first.id]);
    }

    #[test]
    fn a_new_note_gets_a_free_name() {
        let (_dir, notes) = folder();
        for title in ["A", "A (copy)", "A (copy 2)"] {
            let note = notes.create_pen_note("A".into()).unwrap();
            assert_eq!(note.title(), title);
        }
        assert!(notes.create_pen_note("a/../b".into()).is_err());
    }

    #[test]
    fn two_devices_writing_in_one_file_keep_all_strokes() {
        let (_dir, notes) = folder();
        let here = notes.create_pen_note("A".into()).unwrap();
        let there = notes.open_pen_note("A.knowlify".into()).unwrap();
        here.add(stroke(1), 1).unwrap();
        there.add(stroke(2), 2).unwrap();
        assert!(!there.save().unwrap());
        assert!(here.save().unwrap(), "the other stroke must be shown");
        assert_eq!(firsts(&here), [1, 2]);
        let read = notes.open_pen_note("A.knowlify".into()).unwrap();
        assert_eq!(firsts(&read), [1, 2]);
        assert_eq!(titles(&notes), ["A"]);
    }

    #[test]
    fn a_file_that_became_something_else_is_left_alone() {
        let (dir, notes) = folder();
        let note = notes.create_pen_note("A".into()).unwrap();
        let file = dir.path().join("Documents/Knowlify/A.knowlify");
        fs::write(&file, "something else").unwrap();
        note.add(stroke(1), 1).unwrap();
        note.save().unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"something else");
        assert_eq!(note.title(), "A (copy)");
        note.add(stroke(2), 2).unwrap();
        note.save().unwrap();
        let read = notes.open_pen_note("A (copy).knowlify".into()).unwrap();
        assert_eq!(firsts(&read), [1, 2]);
    }

    #[test]
    fn a_deleted_file_is_made_again_when_something_is_written() {
        let (dir, notes) = folder();
        let note = notes.create_pen_note("A".into()).unwrap();
        fs::remove_file(dir.path().join("Documents/Knowlify/A.knowlify")).unwrap();
        note.save().unwrap();
        assert!(titles(&notes).is_empty(), "nothing was written");
        note.add(stroke(1), 1).unwrap();
        note.save().unwrap();
        assert_eq!(titles(&notes), ["A"]);
        dir.close().unwrap();
        note.add(stroke(2), 2).unwrap();
        assert!(note.save().is_err());
        assert!(note.is_unsaved());
        assert_eq!(firsts(&note), [1, 2]);
    }
}
