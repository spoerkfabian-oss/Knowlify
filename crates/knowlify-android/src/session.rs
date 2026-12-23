//! An open vault and an open pen note, as the Android app sees them. No Java here.

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::UNIX_EPOCH;

use knowlify_core::ink::{Id, Paper, PenNote, Point, Stroke, Tool};
use knowlify_core::knote::FormatError;
use knowlify_core::path::{NoteKind, NotePath, PathError};
use knowlify_core::vault::{ReadError, SaveError, ScanItem, Vault, VaultError};

/// Highest number tried for `Sketch (copy 7).knote`.
const MAX_COPIES: u32 = 99;

/// Numbers per point in [`Session::add_stroke`]: x, y, pressure, time.
const POINT_SIZE: usize = 4;

/// Something the user has to be told.
#[derive(Debug, thiserror::Error)]
#[allow(missing_docs)] // the texts say it
pub enum Error {
    #[error(transparent)]
    Vault(#[from] VaultError),
    #[error(transparent)]
    Path(#[from] PathError),
    #[error(transparent)]
    Read(#[from] ReadError),
    #[error(transparent)]
    Save(#[from] SaveError),
    #[error(transparent)]
    Format(#[from] FormatError),
    #[error("The note is no longer open.")]
    Closed,
    #[error("This stroke cannot be stored.")]
    BadStroke,
}

/// A pen note in the list.
#[derive(Debug, PartialEq, Eq)]
pub struct Listed {
    /// Its path.
    pub path: String,
    /// Last change in milliseconds since 1970; 0 = unknown.
    pub modified: i64,
}

/// The pen notes of `vault`, newest first.
pub fn list(vault: &Vault) -> Vec<Listed> {
    let mut notes: Vec<Listed> = vault
        .scan()
        .filter_map(|item| match item {
            ScanItem::Note(note, stamp) if note.kind() == NoteKind::Pen => Some(Listed {
                path: note.as_str().to_owned(),
                modified: stamp
                    .modified
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .and_then(|d| i64::try_from(d.as_millis()).ok())
                    .unwrap_or(0),
            }),
            _ => None,
        })
        .collect();
    notes.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.path.cmp(&b.path)));
    notes
}

/// Creates an empty pen note called `name` and returns its path.
pub fn create(vault: &Vault, name: &str) -> Result<String, Error> {
    let note = NotePath::for_new(name, NoteKind::Pen)?;
    vault.create(&note, &PenNote::new().to_bytes()?)?;
    Ok(note.as_str().to_owned())
}

/// Which file the note belongs to.
struct Target {
    path: NotePath,
    /// The file was deleted or never written: create it instead of replacing it.
    gone: bool,
}

/// An open pen note. Drawing and saving may happen on different threads; drawing never waits for
/// the disk.
pub struct Session {
    vault: Vault,
    note: Mutex<PenNote>,
    /// Held during a whole save, so saves happen one after the other.
    target: Mutex<Target>,
}

/// A panic elsewhere must not make the user's strokes unreachable.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Session {
    /// Opens the pen note `path`.
    pub fn open(vault: &Vault, path: &str) -> Result<Self, Error> {
        let path = NotePath::existing(path)?;
        let (bytes, _) = vault.read(&path)?;
        Ok(Session {
            vault: vault.clone(),
            note: Mutex::new(PenNote::from_bytes(bytes)?),
            target: Mutex::new(Target { path, gone: false }),
        })
    }

    /// Number of pages.
    pub fn page_count(&self) -> usize {
        lock(&self.note).pages().len()
    }

    /// One page for drawing it, little-endian: width f32, height f32, paper i32, number of
    /// strokes i32; per stroke: id i64, tool i32, colour i32 (ARGB), width f32, number of points
    /// i32; per point: x f32, y f32, pressure f32, time i32. Empty if there is no such page.
    pub fn page(&self, page: usize) -> Vec<u8> {
        let note = lock(&self.note);
        let Some(page) = note.pages().get(page) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        out.extend(page.width.to_le_bytes());
        out.extend(page.height.to_le_bytes());
        let paper: i32 = match page.paper {
            Paper::Blank => 0,
            Paper::Lines => 1,
            Paper::Grid => 2,
        };
        out.extend(paper.to_le_bytes());
        let count = page.strokes().count() as i32;
        out.extend(count.to_le_bytes());
        for stroke in page.strokes() {
            out.extend(stroke.id.0.to_le_bytes());
            let tool: i32 = match stroke.tool {
                Tool::Pen => 0,
                Tool::Marker => 1,
            };
            out.extend(tool.to_le_bytes());
            let [r, g, b, a] = stroke.color;
            out.extend(u32::from_be_bytes([a, r, g, b]).to_le_bytes());
            out.extend(stroke.width.to_le_bytes());
            out.extend((stroke.points.len() as i32).to_le_bytes());
            for point in &stroke.points {
                out.extend(point.x.to_le_bytes());
                out.extend(point.y.to_le_bytes());
                out.extend(point.pressure.to_le_bytes());
                out.extend(point.time.to_le_bytes());
            }
        }
        out
    }

    /// Adds a finished stroke; `tool` and `argb` as in [`Self::page`], `points` as x, y, pressure,
    /// time one after the other. Returns its id.
    pub fn add_stroke(
        &self,
        page: usize,
        tool: i32,
        argb: i32,
        width: f32,
        points: &[f32],
    ) -> Result<i64, Error> {
        let tool = match tool {
            0 => Tool::Pen,
            1 => Tool::Marker,
            _ => return Err(Error::BadStroke),
        };
        let [a, r, g, b] = argb.to_be_bytes();
        let points = points.chunks_exact(POINT_SIZE).map(|p| Point {
            x: p[0],
            y: p[1],
            pressure: p[2],
            time: p[3] as u32,
        });
        let stroke = Stroke::new(tool, [r, g, b, a], width, points);
        let id = stroke.id.0 as i64;
        if stroke.points.is_empty()
            || !width.is_finite()
            || !lock(&self.note).add_stroke(page, stroke)
        {
            return Err(Error::BadStroke);
        }
        Ok(id)
    }

    /// Removes strokes as one step.
    pub fn erase(&self, page: usize, ids: &[i64]) {
        let ids: Vec<Id> = ids.iter().map(|id| Id(*id as u64)).collect();
        lock(&self.note).erase(page, &ids);
    }

    /// Adds an empty page as number `at`.
    pub fn insert_page(&self, at: usize) {
        lock(&self.note).insert_page(at);
    }

    /// Removes page number `at`, unless it is the only one.
    pub fn remove_page(&self, at: usize) {
        lock(&self.note).remove_page(at);
    }

    /// Takes back the last step; the page to look at.
    pub fn undo(&self) -> Option<usize> {
        lock(&self.note).undo()
    }

    /// Does the last undone step again; the page to look at.
    pub fn redo(&self) -> Option<usize> {
        lock(&self.note).redo()
    }

    /// 1 = something is unsaved, 2 = undo is possible, 4 = redo is possible; added up.
    pub fn state(&self) -> i32 {
        let note = lock(&self.note);
        i32::from(note.is_dirty())
            | i32::from(note.can_undo()) << 1
            | i32::from(note.can_redo()) << 2
    }

    /// The path of the note's file.
    pub fn path(&self) -> String {
        lock(&self.target).path.as_str().to_owned()
    }

    /// Saves if something changed. If another program changed the file, that stays as it is and
    /// this note goes on under a new name, which is returned.
    pub fn save(&self) -> Result<Option<String>, Error> {
        let mut target = lock(&self.target);
        let (snapshot, base) = {
            let note = lock(&self.note);
            if !note.is_dirty() && !target.gone {
                return Ok(None);
            }
            (note.snapshot(), note.base().clone())
        };
        let bytes: Arc<[u8]> = snapshot.to_bytes()?.into();
        let result = if target.gone {
            self.vault.create(&target.path, &bytes)
        } else {
            self.vault.save(&target.path, &bytes, &base)
        };
        let mut renamed = None;
        match result {
            Ok(_) => {}
            Err(SaveError::Missing) => {
                target.gone = true;
                self.vault.create(&target.path, &bytes)?;
            }
            Err(SaveError::ChangedOnDisk(_) | SaveError::Exists) => {
                target.path = self.save_copy(&target.path, &bytes)?;
                renamed = Some(target.path.as_str().to_owned());
            }
            Err(e) => return Err(e.into()),
        }
        target.gone = false;
        lock(&self.note).set_saved(snapshot.revision(), bytes);
        Ok(renamed)
    }

    fn save_copy(&self, path: &NotePath, bytes: &[u8]) -> Result<NotePath, SaveError> {
        for n in 1..=MAX_COPIES {
            let copy = path.copy(n);
            match self.vault.create(&copy, bytes) {
                Err(SaveError::Exists) => {}
                result => return result.map(|_| copy),
            }
        }
        Err(SaveError::Exists)
    }
}

/// Opens the vault folder `path`; creates it if it does not exist.
pub fn open_vault(path: &str) -> Result<Vault, Error> {
    let path = Path::new(path);
    // An error here shows up again, with its reason, when the folder is opened.
    let _ = std::fs::create_dir_all(path);
    Ok(Vault::open(path)?)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const LINE: [f32; 8] = [10.0, 20.0, 0.5, 0.0, 15.0, 22.0, 0.75, 8.0];
    const BLUE: i32 = 0xff00_00ff_u32 as i32;

    fn open() -> (tempfile::TempDir, Vault, Session) {
        let dir = tempfile::tempdir().unwrap();
        let vault = open_vault(dir.path().join("Knowlify").to_str().unwrap()).unwrap();
        let path = create(&vault, "Skizze").unwrap();
        let session = Session::open(&vault, &path).unwrap();
        (dir, vault, session)
    }

    fn strokes(vault: &Vault, path: &str) -> usize {
        let (bytes, _) = vault.read(&NotePath::existing(path).unwrap()).unwrap();
        PenNote::from_bytes(bytes).unwrap().pages()[0]
            .strokes()
            .count()
    }

    #[test]
    fn a_stroke_is_stored_and_read_back() {
        let (_dir, vault, session) = open();
        assert_eq!(session.state(), 0);
        let id = session.add_stroke(0, 0, BLUE, 1.5, &LINE).unwrap();
        assert_eq!(session.state(), 1 | 2);
        assert_eq!(session.save().unwrap(), None);
        assert_eq!(session.state(), 2);

        let again = Session::open(&vault, "Skizze.knote").unwrap();
        let page = again.page(0);
        let int = |at: usize| i32::from_le_bytes(page[at..at + 4].try_into().unwrap());
        let float = |at: usize| f32::from_le_bytes(page[at..at + 4].try_into().unwrap());
        assert_eq!((float(0), float(4), int(8), int(12)), (595.0, 842.0, 1, 1));
        assert_eq!(i64::from_le_bytes(page[16..24].try_into().unwrap()), id);
        assert_eq!((int(24), int(28), float(32), int(36)), (0, BLUE, 1.5, 2));
        assert_eq!((float(56), float(60), int(68)), (15.0, 22.0, 8));
        assert_eq!(page.len(), 40 + 2 * 16);
        assert!(again.page(1).is_empty());
    }

    #[test]
    fn bad_strokes_are_refused() {
        let (_dir, _vault, session) = open();
        assert!(session.add_stroke(0, 0, BLUE, 1.0, &[]).is_err());
        assert!(session.add_stroke(0, 9, BLUE, 1.0, &LINE).is_err());
        assert!(session.add_stroke(5, 0, BLUE, 1.0, &LINE).is_err());
        assert!(session.add_stroke(0, 0, BLUE, f32::NAN, &LINE).is_err());
        assert_eq!(session.state(), 0);
    }

    #[test]
    fn a_change_from_elsewhere_is_never_overwritten() {
        let (dir, vault, session) = open();
        let file = dir.path().join("Knowlify/Skizze.knote");
        fs::write(&file, "theirs").unwrap();
        session.add_stroke(0, 0, BLUE, 1.0, &LINE).unwrap();
        let copy = session.save().unwrap().unwrap();
        assert_eq!(copy, "Skizze (copy).knote");
        assert_eq!(fs::read(&file).unwrap(), b"theirs");
        assert_eq!(strokes(&vault, &copy), 1);
        // From now on the copy is saved.
        session.add_stroke(0, 0, BLUE, 1.0, &LINE).unwrap();
        assert_eq!(session.save().unwrap(), None);
        assert_eq!(strokes(&vault, &session.path()), 2);
    }

    #[test]
    fn a_deleted_file_is_written_again() {
        let (dir, vault, session) = open();
        fs::remove_file(dir.path().join("Knowlify/Skizze.knote")).unwrap();
        session.add_stroke(0, 0, BLUE, 1.0, &LINE).unwrap();
        assert_eq!(session.save().unwrap(), None);
        assert_eq!(strokes(&vault, "Skizze.knote"), 1);
    }

    #[test]
    fn a_failed_save_stays_unsaved_and_can_be_repeated() {
        let (dir, vault, session) = open();
        let root = dir.path().join("Knowlify");
        let away = dir.path().join("away");
        session.add_stroke(0, 0, BLUE, 1.0, &LINE).unwrap();
        fs::rename(&root, &away).unwrap();
        assert!(session.save().is_err());
        assert_eq!(session.state() & 1, 1);
        fs::rename(&away, &root).unwrap();
        session.save().unwrap();
        assert_eq!(strokes(&vault, "Skizze.knote"), 1);
    }

    #[test]
    fn only_pen_notes_are_listed() {
        let (dir, vault, _session) = open();
        fs::write(dir.path().join("Knowlify/text.md"), "x").unwrap();
        create(&vault, "Ordner/Zwei").unwrap();
        let mut paths: Vec<String> = list(&vault).into_iter().map(|n| n.path).collect();
        paths.sort();
        assert_eq!(paths, ["Ordner/Zwei.knote", "Skizze.knote"]);
        assert!(list(&vault)[0].modified > 0);
        assert!(create(&vault, "Skizze").is_err());
        assert!(create(&vault, "a?").is_err());
    }
}
