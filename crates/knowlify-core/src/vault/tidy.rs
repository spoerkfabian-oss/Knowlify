//! Renaming, moving and deleting notes and folders. Nothing is ever replaced, and deleted notes
//! wait in a hidden bin.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::{finish, locked_or_io, Place, ReadError, SaveError, Vault};
use crate::path::{FolderPath, NoteKind, NotePath};

/// Deleted notes are at `.knowlify-bin/<milliseconds since 1970>/<their old path>`. Hidden, so the
/// scanner skips them.
const BIN: &str = ".knowlify-bin";

const DAY: i64 = 24 * 60 * 60 * 1000;

/// How long deleted notes are kept, in milliseconds.
pub const BIN_TIME: i64 = 30 * DAY;

/// Notes are deleted for good only after they were seen to be too old on this many different days. So a
/// clock that was wrong for a while, when deleting or later, costs no note.
const EXPIRED_DAYS: usize = 7;

/// Empty hidden file in a folder of the bin for each such day: `.expired-<days since 1970>`.
const EXPIRED: &str = ".expired-";

/// Highest number tried for `Plan (copy 7).md`.
const MAX_COPIES: u32 = 99;

/// Why a note or folder could not be renamed, moved or deleted. It is still where it was.
#[derive(Debug, thiserror::Error)]
pub enum MoveError {
    /// The note is gone or the folder cannot be reached.
    #[error(transparent)]
    File(#[from] SaveError),
    /// There is something with the new name.
    #[error("There is already something called {0:?}. Please choose another name.")]
    Taken(String),
    /// There is no such folder.
    #[error("The folder no longer exists.")]
    NoFolder,
    /// The notes of a deleted folder are in the bin, but it is not empty.
    #[error("The notes are in the bin. The folder stays, because there are other files in it.")]
    OtherFiles,
    /// A folder cannot be put into itself.
    #[error("A folder cannot be moved into itself.")]
    IntoItself,
}

impl From<io::Error> for MoveError {
    fn from(error: io::Error) -> Self {
        MoveError::File(locked_or_io(error))
    }
}

/// A note in the bin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deleted {
    /// Where the note was.
    pub was: NotePath,
    /// When it was deleted, in milliseconds since 1970.
    pub at: i64,
}

impl Deleted {
    fn in_bin(&self) -> String {
        format!("{BIN}/{}/{}", self.at, self.was)
    }
}

/// Looks at a folder of the bin made at the time `at`.
fn clean(at: i64, folder: &Path, now: i64) -> io::Result<()> {
    let is_old = now.saturating_sub(at) >= BIN_TIME;
    let mut days = 0;
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        if name.to_str().is_some_and(|n| n.starts_with(EXPIRED)) {
            if is_old {
                days += 1;
            } else {
                // The clock was wrong then or is wrong now.
                fs::remove_file(entry.path())?;
            }
        }
    }
    if days >= EXPIRED_DAYS {
        fs::remove_dir_all(folder)
    } else if is_old {
        fs::File::create(folder.join(format!("{EXPIRED}{}", now / DAY))).map(drop)
    } else {
        Ok(())
    }
}

/// Moves a file or folder to a name that is free.
fn rename_to_free(from: &Path, to: &Path, name: &str) -> Result<(), MoveError> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    let taken = |e: io::Error| match e.kind() {
        io::ErrorKind::AlreadyExists => MoveError::Taken(name.to_owned()),
        _ => e.into(),
    };
    if from.is_dir() {
        if fs::symlink_metadata(to).is_ok() {
            return Err(MoveError::Taken(name.to_owned()));
        }
        return Ok(fs::rename(from, to)?);
    }
    // Not every file system can rename without replacing. So the name is taken first with an empty
    // file, which fails if there is one already, and that is replaced.
    fs::File::create_new(to).map_err(taken)?;
    if let Err(e) = fs::rename(from, to) {
        // Only if it is still our empty file: someone may have written into it.
        if fs::metadata(to).is_ok_and(|m| m.len() == 0) {
            let _ = fs::remove_file(to);
        }
        return Err(e.into());
    }
    let _ = finish(to);
    Ok(())
}

/// `name`, then `name (copy)`, `name (copy 2)` and so on.
fn names(note: &NotePath) -> impl Iterator<Item = NotePath> + '_ {
    std::iter::once(note.clone()).chain((1..=MAX_COPIES).map(|n| note.copy(n)))
}

impl Vault {
    fn full(&self, relative: &str) -> PathBuf {
        let mut path = self.root.clone();
        path.extend(relative.split('/'));
        path
    }

    /// Makes sure that `relative` is there and neither a link nor inside one.
    fn must_exist(&self, relative: &str) -> Result<PathBuf, MoveError> {
        match self.look_at(relative)? {
            Place::File(_) => Ok(self.full(relative)),
            Place::Free => Err(SaveError::Missing.into()),
            Place::NoVault => Err(SaveError::NoVault.into()),
            Place::Link => Err(SaveError::Link.into()),
        }
    }

    fn put(&self, from: &str, to: &str) -> Result<(), MoveError> {
        let source = self.must_exist(from)?;
        if let Place::Link = self.look_at(to)? {
            return Err(SaveError::Link.into());
        }
        rename_to_free(&source, &self.full(to), to)
    }

    /// Moves `from` to `to`. If only capital letters differ, some systems think that the new name is
    /// taken by the old one; then it goes by way of `between`.
    fn rename(&self, from: &str, to: &str, between: &str) -> Result<(), MoveError> {
        if from == to {
            return Ok(());
        }
        if from.to_lowercase() != to.to_lowercase() {
            return self.put(from, to);
        }
        self.put(from, between)?;
        let result = self.put(between, to);
        if result.is_err() {
            self.put(between, from)?;
        }
        result
    }

    /// Gives a note another name or folder. Never replaces a file.
    pub fn rename_note(&self, from: &NotePath, to: &NotePath) -> Result<(), MoveError> {
        let between = names(to).skip(1).find(|n| !self.full(n.as_str()).exists());
        let between = between.unwrap_or_else(|| to.copy(MAX_COPIES));
        self.rename(from.as_str(), to.as_str(), between.as_str())
    }

    /// Removes the folder of `note` and those above it as long as they are empty.
    pub fn remove_empty_folders(&self, note: &NotePath) {
        let mut folder = note.folder();
        // Fails for the first one with something in it.
        while !folder.is_empty() && fs::remove_dir(self.full(folder)).is_ok() {
            folder = folder.rsplit_once('/').map_or("", |(outer, _)| outer);
        }
    }

    /// Moves a note into the bin. `now` is in milliseconds since 1970.
    pub fn delete_note(&self, note: &NotePath, now: i64) -> Result<Deleted, MoveError> {
        for at in now..now.saturating_add(i64::from(MAX_COPIES)) {
            let was = note.clone();
            let deleted = Deleted { was, at };
            match self.put(note.as_str(), &deleted.in_bin()) {
                // Deleted, made again and deleted within a moment.
                Err(MoveError::Taken(_)) => {}
                result => return result.map(|()| deleted),
            }
        }
        Err(MoveError::Taken(note.as_str().to_owned()))
    }

    /// The bin's folders with the time they were made; none if there is no bin.
    fn bin_folders(&self) -> io::Result<Vec<(i64, PathBuf)>> {
        let bin = self.root.join(BIN);
        match fs::symlink_metadata(&bin) {
            Ok(meta) if meta.is_dir() => {}
            _ => return Ok(Vec::new()),
        }
        let mut found = Vec::new();
        for entry in fs::read_dir(bin)? {
            let entry = entry?;
            let at = entry.file_name().to_str().and_then(|n| n.parse().ok());
            if let (Some(at), true) = (at, entry.file_type()?.is_dir()) {
                found.push((at, entry.path()));
            }
        }
        Ok(found)
    }

    /// The notes in the bin, last deleted first.
    pub fn deleted_notes(&self) -> io::Result<Vec<Deleted>> {
        let mut found = Vec::new();
        for (at, root) in self.bin_folders()? {
            for item in (Vault { root }).scan() {
                if let super::ScanItem::Note(was, _) = item {
                    found.push(Deleted { was, at });
                }
            }
        }
        found.sort_by(|a, b| (b.at, &a.was).cmp(&(a.at, &b.was)));
        Ok(found)
    }

    /// Reads a note in the bin.
    pub fn read_deleted(&self, note: &Deleted) -> Result<Arc<[u8]>, ReadError> {
        let path = NotePath::existing(&note.in_bin()).map_err(|_| ReadError::Missing)?;
        self.read(&path).map(|(bytes, _)| bytes)
    }

    /// Puts a deleted note back to where it was, or beside it if the name is taken now.
    pub fn restore_note(&self, note: &Deleted) -> Result<NotePath, MoveError> {
        for name in names(&note.was) {
            match self.put(&note.in_bin(), name.as_str()) {
                Err(MoveError::Taken(_)) => {}
                result => return result.map(|()| name),
            }
        }
        Err(MoveError::Taken(note.was.as_str().to_owned()))
    }

    /// Deletes everything in the bin for good.
    pub fn empty_bin(&self) -> io::Result<()> {
        for (_, path) in self.bin_folders()? {
            fs::remove_dir_all(path)?;
        }
        Ok(())
    }

    /// Deletes for good what has been in the bin for longer than [`BIN_TIME`], as seen on several days. To be
    /// called about once a day. What cannot be deleted stays for the next time.
    pub fn clean_bin(&self, now: i64) -> io::Result<()> {
        let mut result = Ok(());
        for (at, path) in self.bin_folders()? {
            if let Err(e) = clean(at, &path, now) {
                result = Err(e);
            }
        }
        result
    }

    /// All folders, also empty ones, but no hidden ones and no links.
    pub fn folders(&self) -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        let mut open = vec![String::new()];
        while let Some(folder) = open.pop() {
            let path = if folder.is_empty() {
                self.root.clone()
            } else {
                self.full(&folder)
            };
            // Those that cannot be read are reported by the scanner.
            for entry in fs::read_dir(path).into_iter().flatten().flatten() {
                let name = entry.file_name();
                let Some(name) = name.to_str().filter(|n| !n.starts_with('.')) else {
                    continue;
                };
                if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                    continue;
                }
                let inner = if folder.is_empty() {
                    name.to_owned()
                } else {
                    format!("{folder}/{name}")
                };
                open.push(inner.clone());
                found.push(inner);
            }
        }
        found.sort();
        found
    }

    /// Makes a folder.
    pub fn create_folder(&self, folder: &FolderPath) -> Result<(), MoveError> {
        match self.look_at(folder.as_str())? {
            Place::Free => Ok(fs::create_dir_all(self.full(folder.as_str()))?),
            Place::File(_) => Err(MoveError::Taken(folder.as_str().to_owned())),
            Place::Link => Err(SaveError::Link.into()),
            Place::NoVault => Err(SaveError::NoVault.into()),
        }
    }

    fn folder_must_exist(&self, folder: &FolderPath) -> Result<PathBuf, MoveError> {
        match self.must_exist(folder.as_str()) {
            Ok(path) if path.is_dir() => Ok(path),
            Ok(_) | Err(MoveError::File(SaveError::Missing)) => Err(MoveError::NoFolder),
            Err(e) => Err(e),
        }
    }

    /// Gives a folder another name or place, with everything in it.
    pub fn rename_folder(&self, from: &FolderPath, to: &FolderPath) -> Result<(), MoveError> {
        self.folder_must_exist(from)?;
        if to.is_inside(from) {
            return Err(MoveError::IntoItself);
        }
        let numbers = (1..=MAX_COPIES).map(|n| format!("{to} ({n})"));
        let between = numbers.into_iter().find(|n| !self.full(n).exists());
        let between = between.ok_or_else(|| MoveError::Taken(to.as_str().to_owned()))?;
        self.rename(from.as_str(), to.as_str(), &between)
    }

    /// Moves the notes of one kind in the folder and below it into the bin, then removes the folder if
    /// nothing else is in it. Returns whether it is gone.
    pub fn delete_folder(
        &self,
        folder: &FolderPath,
        kind: NoteKind,
        now: i64,
    ) -> Result<bool, MoveError> {
        let path = self.folder_must_exist(folder)?;
        for item in (Vault { root: path.clone() }).scan() {
            let super::ScanItem::Note(note, _) = item else {
                continue;
            };
            let note = NotePath::existing(&format!("{folder}/{note}"));
            // What the scanner finds is always a note.
            if let Some(note) = note.ok().filter(|n| n.kind() == kind) {
                self.delete_note(&note, now)?;
            }
        }
        let inner = self.folders().into_iter().rev();
        let inside = format!("{folder}/");
        for name in inner.filter(|n| n.starts_with(&inside) || n == folder.as_str()) {
            // Fails if something is in it, and that is right.
            let _ = fs::remove_dir(self.full(&name));
        }
        Ok(!path.exists())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(path: &str) -> NotePath {
        NotePath::existing(path).unwrap()
    }

    fn folder(name: &str) -> FolderPath {
        FolderPath::new(name).unwrap()
    }

    fn vault(files: &[&str]) -> (tempfile::TempDir, Vault) {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        for path in files {
            vault.create(&note(path), path.as_bytes()).unwrap();
        }
        (dir, vault)
    }

    /// Each note with its content, which tells where it was made.
    fn all(vault: &Vault) -> Vec<(String, String)> {
        let mut found = Vec::new();
        for item in vault.scan() {
            let super::super::ScanItem::Note(note, _) = item else {
                panic!("{item:?}");
            };
            let text = vault.read(&note).unwrap().0.to_vec();
            found.push((note.to_string(), String::from_utf8(text).unwrap()));
        }
        found.sort();
        found
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        let own = |(a, b): &(&str, &str)| ((*a).to_owned(), (*b).to_owned());
        list.iter().map(own).collect()
    }

    #[test]
    fn renaming_never_replaces_a_note() {
        let (_dir, vault) = vault(&["a.md", "b.md"]);
        let taken = vault.rename_note(&note("a.md"), &note("b.md"));
        assert!(matches!(taken, Err(MoveError::Taken(_))));
        let missing = vault.rename_note(&note("c.md"), &note("d.md"));
        let is_missing = matches!(missing, Err(MoveError::File(SaveError::Missing)));
        assert!(is_missing);
        assert_eq!(all(&vault), pairs(&[("a.md", "a.md"), ("b.md", "b.md")]));
        vault.rename_note(&note("a.md"), &note("x/y/c.md")).unwrap();
        vault.rename_note(&note("b.md"), &note("B.md")).unwrap();
        vault.rename_note(&note("B.md"), &note("B.md")).unwrap();
        let now = pairs(&[("B.md", "b.md"), ("x/y/c.md", "a.md")]);
        assert_eq!(all(&vault), now);
    }

    #[test]
    fn deleted_notes_come_back_until_the_bin_is_emptied() {
        let (dir, vault) = vault(&["x/a.md", "b.md"]);
        assert_eq!(vault.deleted_notes().unwrap(), []);
        vault.delete_note(&note("x/a.md"), 100).unwrap();
        vault.create(&note("x/a.md"), b"second").unwrap();
        let second = vault.delete_note(&note("x/a.md"), 100).unwrap();
        assert_eq!(second.at, 101, "the first one stays");
        vault.create(&note("x/a.md"), b"third").unwrap();
        vault.delete_note(&note("b.md"), 5000).unwrap();

        let bin = vault.deleted_notes().unwrap();
        assert_eq!(
            bin.iter().map(|d| d.at).collect::<Vec<_>>(),
            [5000, 101, 100]
        );
        assert_eq!(&vault.read_deleted(&bin[1]).unwrap()[..], b"second");
        let back = vault.restore_note(&bin[2]).unwrap();
        assert_eq!(back, note("x/a (copy).md"));
        assert!(vault.restore_note(&bin[2]).is_err());

        vault.restore_note(&bin[0]).unwrap();
        vault.empty_bin().unwrap();
        assert_eq!(vault.deleted_notes().unwrap(), []);
        let now = [
            ("b.md", "b.md"),
            ("x/a (copy).md", "x/a.md"),
            ("x/a.md", "third"),
        ];
        assert_eq!(all(&vault), pairs(&now));
        dir.close().unwrap();
        assert!(vault.delete_note(&note("b.md"), 1).is_err());
    }

    #[test]
    fn a_wrong_clock_costs_no_note() {
        let (_dir, vault) = vault(&["a.md", "b.md"]);
        let count = |now| {
            vault.clean_bin(now).unwrap();
            vault.clean_bin(now + 5).unwrap();
            vault.deleted_notes().unwrap().len()
        };
        let today = 1000 * DAY;
        vault.delete_note(&note("a.md"), 5).unwrap(); // a clock without battery
        vault.delete_note(&note("b.md"), today).unwrap();
        assert_eq!(count(today), 2);
        assert_eq!(count(9000 * DAY), 2, "a clock far ahead");
        for day in 1..5 {
            assert_eq!(count(today + day * DAY), 2);
        }
        assert_eq!(count(today + 7 * DAY), 1, "seen on seven days");
        for day in 30..36 {
            assert_eq!(count(today + day * DAY), 1);
        }
        assert_eq!(count(today + 36 * DAY), 0, "the seventh day");
    }

    #[test]
    fn folders_are_made_renamed_and_deleted() {
        let (dir, vault) = vault(&["x/a.knowlify", "x/y/b.knowlify", "z/c.md"]);
        vault.create_folder(&folder("x/new")).unwrap();
        let taken = vault.create_folder(&folder("z"));
        assert!(matches!(taken, Err(MoveError::Taken(_))));
        assert_eq!(vault.folders(), ["x", "x/new", "x/y", "z"]);
        let taken = vault.rename_folder(&folder("x"), &folder("z"));
        assert!(matches!(taken, Err(MoveError::Taken(_))));
        let inside = vault.rename_folder(&folder("x"), &folder("x/y/x"));
        assert!(matches!(inside, Err(MoveError::IntoItself)));
        vault.rename_folder(&folder("x"), &folder("X")).unwrap();
        vault.rename_folder(&folder("X"), &folder("z/x")).unwrap();
        assert_eq!(vault.folders(), ["z", "z/x", "z/x/new", "z/x/y"]);

        let gone = vault.delete_folder(&folder("z"), NoteKind::Pen, 7).unwrap();
        assert!(!gone, "a text note is still in it");
        assert_eq!(all(&vault), pairs(&[("z/c.md", "z/c.md")]));
        assert_eq!(vault.folders(), ["z"]);
        let bin = vault.deleted_notes().unwrap();
        assert_eq!(bin.len(), 2);
        assert_eq!(bin[0].was, note("z/x/a.knowlify"));
        assert!(vault
            .delete_folder(&folder("z"), NoteKind::Text, 8)
            .unwrap());
        assert!(!dir.path().join("z").exists());
        let gone = vault.delete_folder(&folder("z"), NoteKind::Text, 8);
        assert!(matches!(gone, Err(MoveError::NoFolder)));
    }

    #[cfg(unix)]
    #[test]
    fn links_are_left_alone() {
        let (dir, vault) = vault(&["a.md"]);
        let elsewhere = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(elsewhere.path(), dir.path().join("link")).unwrap();
        let into = vault.rename_note(&note("a.md"), &note("link/a.md"));
        assert!(matches!(into, Err(MoveError::File(SaveError::Link))));
        assert!(vault.create_folder(&folder("link/x")).is_err());
        assert!(vault.rename_folder(&folder("link"), &folder("l")).is_err());
        assert!(vault.folders().is_empty());
        std::os::unix::fs::symlink(elsewhere.path(), dir.path().join(BIN)).unwrap();
        fs::create_dir(elsewhere.path().join("1")).unwrap();
        vault.empty_bin().unwrap();
        vault.clean_bin(BIN_TIME * 2).unwrap();
        assert!(elsewhere.path().join("1").exists());
        assert!(vault.delete_note(&note("a.md"), 1).is_err());
        assert_eq!(all(&vault), pairs(&[("a.md", "a.md")]));
    }
}
