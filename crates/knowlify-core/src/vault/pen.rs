//! Saving pen notes. Two versions of a pen note can always be brought together, so nobody has to be
//! asked and nothing in the file is ever lost.

use std::sync::Arc;

use super::{FileStamp, SaveError, Vault};
use crate::ink::{InkError, Notebook};
use crate::path::NotePath;

/// Highest number tried for `Sketch (copy 7).knowlify`.
const MAX_COPIES: u32 = 99;

/// How often a save starts again because the file changed meanwhile.
const MAX_TRIES: u32 = 10;

/// Why a pen note was not saved.
#[derive(Debug, thiserror::Error)]
pub enum PenError {
    /// It cannot be written in the file format.
    #[error(transparent)]
    Note(#[from] InkError),
    /// The file could not be written.
    #[error(transparent)]
    File(#[from] SaveError),
    /// Another program was quicker each time.
    #[error("Another program keeps changing this note. Please try again.")]
    Busy,
}

/// A pen note that was saved.
#[derive(Debug)]
pub struct SavedPen {
    /// Where it is now: a new place if the old file was gone or another note.
    pub path: NotePath,
    /// What is in the file.
    pub bytes: Arc<[u8]>,
    /// The file's time and size.
    pub stamp: FileStamp,
    /// The note with what others had written into the file; `None` = nothing new.
    pub merged: Option<Box<Notebook>>,
}

impl Vault {
    /// Writes a new file under `path`, or a copy's name if that is taken.
    pub fn create_free(
        &self,
        path: &NotePath,
        bytes: &[u8],
    ) -> Result<(NotePath, FileStamp), SaveError> {
        let names = std::iter::once(path.clone()).chain((1..=MAX_COPIES).map(|n| path.copy(n)));
        for name in names {
            match self.create(&name, bytes) {
                Err(SaveError::Exists) => {}
                result => return result.map(|stamp| (name, stamp)),
            }
        }
        Err(SaveError::Exists)
    }

    /// Writes a pen note over the file that should still contain `base`. If another device or program
    /// changed the note, both versions are brought together; if the file is now something else, this
    /// note goes into a new file; if the file is gone, it is made again.
    pub fn save_pen(
        &self,
        path: &NotePath,
        note: &Notebook,
        base: &Arc<[u8]>,
    ) -> Result<SavedPen, PenError> {
        let mut base = base.clone();
        let mut merged: Option<Box<Notebook>> = None;
        for _ in 0..MAX_TRIES {
            let note = merged.as_deref().unwrap_or(note);
            let bytes: Arc<[u8]> = note.to_bytes()?.into();
            let (path, stamp) = match self.save(path, &bytes, &base) {
                Ok(stamp) => (path.clone(), stamp),
                Err(SaveError::Missing) => self.create_free(path, &bytes)?,
                Err(SaveError::ChangedOnDisk(theirs)) => match Notebook::from_bytes(&theirs) {
                    Ok(theirs_note) if theirs_note.is_same_note(note) => {
                        let mut both = Box::new(note.clone());
                        both.merge(theirs_note);
                        merged = Some(both);
                        base = theirs;
                        continue;
                    }
                    _ => self.create_free(&path.copy(1), &bytes)?,
                },
                Err(e) => return Err(e.into()),
            };
            return Ok(SavedPen {
                path,
                bytes,
                stamp,
                merged,
            });
        }
        Err(PenError::Busy)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::ink::{Point, Stroke, Tool};
    use crate::path::NoteKind;

    fn write(note: &mut Notebook, x: i32) {
        let page = note.pages()[0].id.clone();
        let points = vec![Point {
            x,
            ..Point::default()
        }];
        let stroke = Stroke::new(Tool::Pen, [0, 0, 0, 255], 60, points);
        note.add_stroke(&page, stroke, i64::from(x)).unwrap();
    }

    fn strokes(bytes: &[u8]) -> usize {
        Notebook::from_bytes(bytes).unwrap().pages()[0]
            .items()
            .count()
    }

    /// A vault with one saved note.
    fn start() -> (tempfile::TempDir, Vault, NotePath, Notebook, Arc<[u8]>) {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let path = NotePath::for_new("Plan", NoteKind::Pen).unwrap();
        let mut note = Notebook::new().unwrap();
        write(&mut note, 1);
        let bytes: Arc<[u8]> = note.to_bytes().unwrap().into();
        vault.create(&path, &bytes).unwrap();
        (dir, vault, path, note, bytes)
    }

    #[test]
    fn what_others_wrote_stays() {
        let (_dir, vault, path, mut mine, base) = start();
        let mut theirs = mine.clone();
        write(&mut theirs, 2);
        let their_bytes = theirs.to_bytes().unwrap();
        vault.save(&path, &their_bytes, &base).unwrap();
        write(&mut mine, 3);
        let saved = vault.save_pen(&path, &mine, &base).unwrap();
        assert_eq!(saved.path, path);
        assert_eq!(strokes(&vault.read(&path).unwrap().0), 3);
        let merged = saved.merged.unwrap();
        assert_eq!(merged.to_bytes().unwrap(), *saved.bytes);
        // Nobody was in between this time.
        let again = vault.save_pen(&path, &merged, &saved.bytes).unwrap();
        assert!(again.merged.is_none());
    }

    #[test]
    fn a_deleted_or_replaced_file_costs_nothing() {
        let (dir, vault, path, mut note, base) = start();
        write(&mut note, 2);
        fs::remove_file(dir.path().join("Plan.knowlify")).unwrap();
        let saved = vault.save_pen(&path, &note, &base).unwrap();
        assert_eq!(saved.path, path);
        fs::write(dir.path().join("Plan.knowlify"), "something else").unwrap();
        let saved = vault.save_pen(&path, &note, &saved.bytes).unwrap();
        assert_ne!(saved.path, path);
        assert_eq!(strokes(&vault.read(&saved.path).unwrap().0), 2);
        let other = fs::read_to_string(dir.path().join("Plan.knowlify")).unwrap();
        assert_eq!(other, "something else");
    }
}
