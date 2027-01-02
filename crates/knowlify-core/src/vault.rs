//! The folder with the notes. The only code that reads and writes notes on disk.

mod pen;
mod tidy;

use std::fs;
use std::io::{self, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use crate::path::{NoteKind, NotePath};

pub use pen::{PenError, SavedPen};
pub use tidy::{Deleted, MoveError, BIN_TIME};

/// Notes larger than this many megabytes are listed, but not opened or searched, and never written.
const fn max_megabytes(kind: NoteKind) -> u64 {
    match kind {
        NoteKind::Text => 64,
        NoteKind::Pen => crate::ink::MAX_FILE_MEGABYTES,
    }
}

/// Longest such name in bytes; the file is made by Knowlify, but others could change it.
const MAX_ID: u64 = 1024;

/// Opens a file to read it. Refuses pipes, devices and folders: reading from a pipe may never end.
pub fn open_file(path: &Path) -> io::Result<fs::File> {
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::other("this is not a file"));
    }
    fs::File::open(path)
}

/// Hidden file with a random name for this vault, made by [`Vault::id`].
const ID: &str = ".knowlify-id";

/// Start of the names of temporary files. Hidden, so the scanner skips leftovers of a crash.
const TEMP_PREFIX: &str = ".knowlify-";

/// Locked while a note's file is compared and replaced: the window and the sync may save at the same time.
static REPLACING: Mutex<()> = Mutex::new(());

/// How often a vault that another program has locked is tried again, and how long after: 5 seconds in all. A
/// program that hangs must not stop all others.
const LOCK_TRIES: u32 = 500;
const LOCK_PAUSE: Duration = Duration::from_millis(10);

/// Keeps other programs (a second window, Claude) from replacing notes of the vault `root` until the result
/// is dropped. `None` if this does not work here, for example on some network drives.
fn lock(root: &Path) -> Option<fs::File> {
    let file = lock_file(root).ok()?;
    for _ in 0..LOCK_TRIES {
        match file.try_lock() {
            Ok(()) => return Some(file),
            Err(fs::TryLockError::WouldBlock) => std::thread::sleep(LOCK_PAUSE),
            Err(fs::TryLockError::Error(_)) => return None,
        }
    }
    None
}

/// The folder itself: nothing has to be written for it.
#[cfg(unix)]
fn lock_file(root: &Path) -> io::Result<fs::File> {
    fs::File::open(root)
}

/// Windows cannot lock folders: an empty file among the user's temporary ones.
#[cfg(not(unix))]
fn lock_file(root: &Path) -> io::Result<fs::File> {
    use sha2::{Digest as _, Sha256};
    use std::fmt::Write as _;

    let root = fs::canonicalize(root)?;
    let print = Sha256::digest(root.as_os_str().as_encoded_bytes());
    let mut name = "knowlify-".to_owned();
    for byte in &print[..16] {
        let _ = write!(name, "{byte:02x}");
    }
    name.push_str(".lock");
    let mut options = fs::OpenOptions::new();
    let options = options.write(true).create(true).truncate(false);
    options.open(std::env::temp_dir().join(name))
}

/// Time and size of a file; if both are unchanged, the file is taken as unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStamp {
    /// Last change, if the file system knows it.
    pub modified: Option<SystemTime>,
    /// Size in bytes.
    pub len: u64,
}

impl FileStamp {
    fn of(meta: &fs::Metadata) -> Self {
        FileStamp {
            modified: meta.modified().ok(),
            len: meta.len(),
        }
    }
}

/// The folder cannot be used as a vault.
#[derive(Debug, thiserror::Error)]
#[error("The folder {} cannot be opened: {source}", .path.display())]
pub struct VaultError {
    path: PathBuf,
    source: io::Error,
}

/// Why a note could not be read.
#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    /// There is no such file.
    #[error("The note no longer exists.")]
    Missing,
    /// The vault folder itself is gone.
    #[error("The notes folder cannot be reached. Is its drive connected?")]
    NoVault,
    /// Larger than this many megabytes.
    #[error("The note is larger than {0} MB and cannot be opened here.")]
    TooLarge(u64),
    /// A symbolic link, or inside one.
    #[error("The note is a link to another place. Please open the original file.")]
    Link,
    /// A folder, or something like a pipe, that only has a note's name.
    #[error("This is not a file, only its name looks like a note.")]
    NoFile,
    /// Anything else.
    #[error("The note could not be read: {0}")]
    Io(io::Error),
}

/// Why a note could not be saved. The file on disk is unchanged in every case.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    /// Another program changed the file; its content now.
    #[error("Another program changed this note.")]
    ChangedOnDisk(Arc<[u8]>),
    /// The file was deleted or moved.
    #[error("The file of this note was deleted or moved.")]
    Missing,
    /// The vault folder itself is gone.
    #[error("The notes folder cannot be reached. Connect its drive, then try again.")]
    NoVault,
    /// A new note would replace an existing file.
    #[error("A note with this name already exists.")]
    Exists,
    /// The file is marked read-only.
    #[error("The file is read-only. Remove the write protection, then try again.")]
    ReadOnly,
    /// Another program holds the file open.
    #[error("Another program is using the file. Close it there, then try again.")]
    Locked,
    /// A symbolic link, or inside one.
    #[error("The note is a link to another place and cannot be saved here.")]
    Link,
    /// A folder, or something like a pipe, that only has a note's name.
    #[error("This is not a file, only its name looks like a note.")]
    NoFile,
    /// It would be larger than this many megabytes and could not be opened again.
    #[error("The note would be larger than {0} MB and could not be opened again. Please make it shorter.")]
    TooLarge(u64),
    /// Anything else, e.g. a full disk.
    #[error("The note could not be saved: {0}")]
    Io(io::Error),
}

/// An opened vault folder.
#[derive(Debug, Clone)]
pub struct Vault {
    root: PathBuf,
}

/// Where a path stands with regard to symbolic links.
enum Place {
    Free,
    File(fs::Metadata),
    Link,
    /// Not even the vault folder is there, e.g. an unplugged drive.
    NoVault,
}

impl Vault {
    /// Opens the folder `root`.
    pub fn open(root: &Path) -> Result<Self, VaultError> {
        let open = || {
            let root = std::path::absolute(root)?;
            fs::read_dir(&root)?;
            Ok(root)
        };
        match open() {
            Ok(root) => Ok(Vault { root }),
            Err(source) => Err(VaultError {
                path: root.to_owned(),
                source,
            }),
        }
    }

    /// The folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Looks at the note's file and its folders without following links.
    fn look(&self, note: &NotePath) -> io::Result<Place> {
        self.look_at(note.as_str())
    }

    /// The same for anything in the vault, parts separated by `/`.
    fn look_at(&self, relative: &str) -> io::Result<Place> {
        let mut path = self.root.clone();
        let mut last = None;
        for part in relative.split('/') {
            path.push(part);
            match fs::symlink_metadata(&path) {
                Ok(meta) if meta.is_symlink() => return Ok(Place::Link),
                Ok(meta) => last = Some(meta),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    return Ok(if self.root.is_dir() {
                        Place::Free
                    } else {
                        Place::NoVault
                    });
                }
                Err(e) => return Err(e),
            }
        }
        Ok(last.map_or(Place::Free, Place::File))
    }

    fn file(&self, note: &NotePath) -> PathBuf {
        let mut path = self.root.clone();
        path.extend(note.as_str().split('/'));
        path
    }

    /// Opens a note to read parts of it.
    pub fn open_note(&self, note: &NotePath) -> Result<(fs::File, FileStamp), ReadError> {
        let stamp = match self.look(note).map_err(ReadError::Io)? {
            Place::Free => return Err(ReadError::Missing),
            Place::NoVault => return Err(ReadError::NoVault),
            Place::Link => return Err(ReadError::Link),
            Place::File(meta) if !meta.is_file() => return Err(ReadError::NoFile),
            Place::File(meta) => FileStamp::of(&meta),
        };
        let megabytes = max_megabytes(note.kind());
        let limit = megabytes * 1024 * 1024;
        if stamp.len > limit {
            return Err(ReadError::TooLarge(megabytes));
        }
        let file = fs::File::open(self.file(note)).map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => ReadError::Missing,
            _ => ReadError::Io(e),
        })?;
        Ok((file, stamp))
    }

    /// Reads a note.
    pub fn read(&self, note: &NotePath) -> Result<(Arc<[u8]>, FileStamp), ReadError> {
        let (file, stamp) = self.open_note(note)?;
        let megabytes = max_megabytes(note.kind());
        let limit = megabytes * 1024 * 1024;
        let mut bytes = Vec::new();
        file.take(limit + 1)
            .read_to_end(&mut bytes)
            .map_err(ReadError::Io)?;
        if bytes.len() as u64 > limit {
            return Err(ReadError::TooLarge(megabytes));
        }
        Ok((bytes.into(), stamp))
    }

    /// Replaces the note's file by `bytes`, but only if it still contains `base`.
    /// The file is never half-written: it has either the old or the new content.
    pub fn save(&self, note: &NotePath, bytes: &[u8], base: &[u8]) -> Result<FileStamp, SaveError> {
        check_size(note, bytes)?;
        let meta = match self.look(note).map_err(SaveError::Io)? {
            Place::Free => return Err(SaveError::Missing),
            Place::NoVault => return Err(SaveError::NoVault),
            Place::Link => return Err(SaveError::Link),
            Place::File(meta) if !meta.is_file() => return Err(SaveError::NoFile),
            Place::File(meta) => meta,
        };
        if meta.permissions().readonly() {
            return Err(SaveError::ReadOnly);
        }
        let target = self.file(note);
        let temp = write_temp(&target, bytes, Some(meta.permissions())).map_err(SaveError::Io)?;
        // Two threads that both found `base` in the file must not both replace it.
        let _one_at_a_time = REPLACING.lock().unwrap_or_else(PoisonError::into_inner);
        let _nor_two_programs = lock(&self.root);
        replace(temp, &target, base, || {
            std::thread::sleep(Duration::from_millis(100));
        })?;
        finish(&target)
    }

    /// Writes a new note, with its folders. Never replaces an existing file.
    pub fn create(&self, note: &NotePath, bytes: &[u8]) -> Result<FileStamp, SaveError> {
        check_size(note, bytes)?;
        match self.look(note).map_err(SaveError::Io)? {
            Place::Free => {}
            Place::NoVault => return Err(SaveError::NoVault),
            Place::Link => return Err(SaveError::Link),
            Place::File(_) => return Err(SaveError::Exists),
        }
        let target = self.file(note);
        if let Some(folder) = target.parent() {
            fs::create_dir_all(folder).map_err(SaveError::Io)?;
        }
        let temp = write_temp(&target, bytes, None).map_err(SaveError::Io)?;
        match temp.persist_noclobber(&target) {
            Ok(_) => {}
            Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => {
                return Err(SaveError::Exists)
            }
            Err(e) if cannot_keep(&e.error) => reserve_and_replace(e.file, &target)?,
            Err(e) => return Err(SaveError::Io(e.error)),
        }
        finish(&target)
    }

    /// A name for this folder that stays with it: the content of a hidden file, `new` if there is none yet.
    /// If the name is another one than before, or there is none, then this is not the folder it was, for
    /// example because a drive is not connected, and missing notes were not deleted.
    pub fn id(&self, new: &str) -> io::Result<String> {
        if let Some(id) = self.known_id()? {
            return Ok(id);
        }
        let path = self.root.join(ID);
        let temp = write_temp(&path, new.as_bytes(), None)?;
        temp.persist(&path).map_err(|e| e.error)?;
        Ok(new.to_owned())
    }

    /// Like [`Self::id`], but writes nothing: `None` = the folder has no name.
    pub fn known_id(&self) -> io::Result<Option<String>> {
        let read = open_file(&self.root.join(ID)).and_then(|file| {
            let mut id = String::new();
            file.take(MAX_ID).read_to_string(&mut id).map(|_| id)
        });
        match read {
            Ok(id) => Ok(Some(id.trim().to_owned()).filter(|id| !id.is_empty())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Whether the note's file is certainly not there, while the vault is.
    pub fn is_gone(&self, note: &NotePath) -> bool {
        matches!(self.look(note), Ok(Place::Free))
    }

    /// Walks through the vault, one item at a time.
    pub fn scan(&self) -> Scan {
        Scan {
            root: self.root.clone(),
            folders: vec![String::new()],
            current: None,
        }
    }
}

/// Whatever is written must open again.
fn check_size(note: &NotePath, bytes: &[u8]) -> Result<(), SaveError> {
    let megabytes = max_megabytes(note.kind());
    if bytes.len() as u64 > megabytes * 1024 * 1024 {
        return Err(SaveError::TooLarge(megabytes));
    }
    Ok(())
}

/// Writes `bytes` to a new temporary file beside `target` and makes sure they are on the disk.
fn write_temp(
    target: &Path,
    bytes: &[u8],
    permissions: Option<fs::Permissions>,
) -> io::Result<tempfile::NamedTempFile> {
    let folder = target.parent().unwrap_or(Path::new("."));
    let mut builder = tempfile::Builder::new();
    builder.prefix(TEMP_PREFIX).suffix(".tmp");
    #[cfg(unix)]
    {
        // Like any new file: readable as the user's settings (umask) say.
        use std::os::unix::fs::PermissionsExt as _;
        builder.permissions(fs::Permissions::from_mode(0o666));
    }
    let mut temp = builder.tempfile_in(folder)?;
    temp.write_all(bytes)?;
    if let Some(permissions) = permissions {
        temp.as_file().set_permissions(permissions)?;
    }
    temp.as_file().sync_all()?;
    Ok(temp)
}

/// Whether the file system may be unable to rename without replacing, like the shared storage of
/// Android and some network drives.
fn cannot_keep(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::PermissionDenied | io::ErrorKind::InvalidInput | io::ErrorKind::Unsupported
    )
}

/// Moves `temp` to the free name `target`: first takes the name with an empty file, which fails if
/// there is one already, then replaces that.
fn reserve_and_replace(temp: tempfile::NamedTempFile, target: &Path) -> Result<(), SaveError> {
    fs::File::create_new(target).map_err(|e| match e.kind() {
        io::ErrorKind::AlreadyExists => SaveError::Exists,
        _ => SaveError::Io(e),
    })?;
    let result = replace(temp, target, b"", || {
        std::thread::sleep(std::time::Duration::from_millis(100));
    });
    // Only if it is still our empty file: someone may have written into it.
    if result.is_err() && fs::metadata(target).is_ok_and(|m| m.len() == 0) {
        let _ = fs::remove_file(target);
    }
    result
}

/// Windows: sharing violation, lock violation or "access denied" because the file is open.
fn is_locked(error: &io::Error) -> bool {
    cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32 | 33))
}

fn locked_or_io(error: io::Error) -> SaveError {
    if is_locked(&error) {
        SaveError::Locked
    } else {
        SaveError::Io(error)
    }
}

/// Moves `temp` over `target` if that still contains `base`. Virus scanners and sync programs often
/// hold a file for a moment on Windows, so that is tried again up to ten times, after `pause`.
fn replace(
    mut temp: tempfile::NamedTempFile,
    target: &Path,
    base: &[u8],
    mut pause: impl FnMut(),
) -> Result<(), SaveError> {
    let mut tries = 0;
    loop {
        // Compared before every try, as late as possible: whoever held the file may have
        // changed it.
        let on_disk = match fs::read(target) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(SaveError::Missing),
            Err(e) if is_locked(&e) && tries < 10 => {
                tries += 1;
                pause();
                continue;
            }
            Err(e) => return Err(locked_or_io(e)),
        };
        if on_disk != base {
            return Err(SaveError::ChangedOnDisk(on_disk.into()));
        }
        match temp.persist(target) {
            Ok(_) => return Ok(()),
            Err(e) if is_locked(&e.error) && tries < 10 => {
                tries += 1;
                temp = e.file;
                pause();
            }
            Err(e) => return Err(locked_or_io(e.error)),
        }
    }
}

/// Makes the rename itself permanent (Unix) and returns the new file's stamp.
fn finish(target: &Path) -> Result<FileStamp, SaveError> {
    #[cfg(unix)]
    if let Some(folder) = target.parent() {
        // The content is safe already; some network drives cannot sync folders.
        let _ = fs::File::open(folder).and_then(|f| f.sync_all());
    }
    // The note is written. If its time cannot be read, the next scan simply reads it again.
    Ok(fs::metadata(target).map_or(
        FileStamp {
            modified: None,
            len: 0,
        },
        |m| FileStamp::of(&m),
    ))
}

/// Something the scanner found.
#[derive(Debug, PartialEq)]
pub enum ScanItem {
    /// A note.
    Note(NotePath, FileStamp),
    /// A folder (inside the vault, `/` separated) that could not be read completely.
    FolderFailed(String),
    /// A note whose name is not valid text.
    BadName(PathBuf),
}

/// A walk through the vault. Skips hidden files and folders and symbolic links.
pub struct Scan {
    root: PathBuf,
    /// Folders still to visit.
    folders: Vec<String>,
    current: Option<(String, fs::ReadDir)>,
}

impl Iterator for Scan {
    type Item = ScanItem;

    fn next(&mut self) -> Option<ScanItem> {
        loop {
            let Some((folder, entries)) = &mut self.current else {
                let folder = self.folders.pop()?;
                let mut path = self.root.clone();
                path.extend(folder.split('/').filter(|p| !p.is_empty()));
                match fs::read_dir(path) {
                    Ok(entries) => self.current = Some((folder, entries)),
                    // Deleted since it was listed.
                    Err(e) if e.kind() == io::ErrorKind::NotFound && !folder.is_empty() => {}
                    Err(_) => return Some(ScanItem::FolderFailed(folder)),
                }
                continue;
            };
            let entry = match entries.next() {
                None => {
                    self.current = None;
                    continue;
                }
                Some(Err(_)) => {
                    let folder = folder.clone();
                    self.current = None;
                    return Some(ScanItem::FolderFailed(folder));
                }
                Some(Ok(entry)) => entry,
            };
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                if NoteKind::of(&name.to_string_lossy()).is_some() {
                    return Some(ScanItem::BadName(entry.path()));
                }
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            let relative = if folder.is_empty() {
                name.to_owned()
            } else {
                format!("{folder}/{name}")
            };
            // Neither call follows links. A file deleted in between is simply left out.
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                self.folders.push(relative);
            } else if kind.is_file() {
                if let (Ok(note), Ok(meta)) = (NotePath::existing(&relative), entry.metadata()) {
                    return Some(ScanItem::Note(note, FileStamp::of(&meta)));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(path: &str) -> NotePath {
        NotePath::existing(path).unwrap()
    }

    fn vault(files: &[(&str, &str)]) -> (tempfile::TempDir, Vault) {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let path = dir.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let vault = Vault::open(dir.path()).unwrap();
        (dir, vault)
    }

    /// All file names in the vault folder, to prove that no temporary file is left.
    fn names(dir: &tempfile::TempDir) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn what_is_no_file_is_refused() {
        let (dir, vault) = vault(&[]);
        fs::create_dir(dir.path().join("folder.md")).unwrap();
        let mut names = vec!["folder.md"];
        #[cfg(unix)]
        {
            // Opening a pipe waits until somebody writes into it.
            let pipe = dir.path().join("pipe.md");
            let made = std::process::Command::new("mkfifo").arg(pipe).status();
            assert!(made.unwrap().success());
            names.push("pipe.md");
        }
        for name in names {
            let read = vault.read(&note(name));
            assert!(matches!(read, Err(ReadError::NoFile)), "{name}");
            let saved = vault.save(&note(name), b"new", b"");
            assert!(matches!(saved, Err(SaveError::NoFile)), "{name}");
            assert!(open_file(&dir.path().join(name)).is_err(), "{name}");
        }
    }

    #[test]
    fn save_replaces_the_content() {
        let (dir, vault) = vault(&[("a.md", "old")]);
        let (base, _) = vault.read(&note("a.md")).unwrap();
        let stamp = vault.save(&note("a.md"), b"new!", &base).unwrap();
        assert_eq!(stamp.len, 4);
        assert_eq!(fs::read(dir.path().join("a.md")).unwrap(), b"new!");
        assert_eq!(names(&dir), ["a.md"]);
        assert_eq!(vault.read(&note("a.md")).unwrap().1, stamp);
    }

    #[test]
    fn changes_by_others_are_never_overwritten() {
        let (dir, vault) = vault(&[("a.md", "theirs")]);
        match vault.save(&note("a.md"), b"mine", b"old") {
            Err(SaveError::ChangedOnDisk(now)) => assert_eq!(&now[..], b"theirs"),
            other => panic!("{other:?}"),
        }
        assert_eq!(fs::read(dir.path().join("a.md")).unwrap(), b"theirs");
        assert_eq!(names(&dir), ["a.md"]);
    }

    #[test]
    fn a_deleted_note_is_reported() {
        let (dir, vault) = vault(&[]);
        let missing = note("a.md");
        assert!(matches!(
            vault.save(&missing, b"x", b""),
            Err(SaveError::Missing)
        ));
        assert!(matches!(vault.read(&missing), Err(ReadError::Missing)));
        assert!(names(&dir).is_empty());
    }

    #[test]
    fn read_only_files_are_left_alone() {
        let (dir, vault) = vault(&[("a.md", "old")]);
        let path = dir.path().join("a.md");
        let writable = fs::metadata(&path).unwrap().permissions();
        let mut locked = writable.clone();
        locked.set_readonly(true);
        fs::set_permissions(&path, locked).unwrap();
        assert!(matches!(
            vault.save(&note("a.md"), b"new", b"old"),
            Err(SaveError::ReadOnly)
        ));
        assert_eq!(fs::read(&path).unwrap(), b"old");
        assert_eq!(names(&dir), ["a.md"]);
        fs::set_permissions(&path, writable).unwrap();
    }

    #[test]
    fn create_makes_folders_and_never_overwrites() {
        let (dir, vault) = vault(&[("a.md", "old")]);
        vault.create(&note("x/y/b.md"), b"b").unwrap();
        assert_eq!(fs::read(dir.path().join("x/y/b.md")).unwrap(), b"b");
        assert!(matches!(
            vault.create(&note("a.md"), b"new"),
            Err(SaveError::Exists)
        ));
        assert_eq!(fs::read(dir.path().join("a.md")).unwrap(), b"old");
        assert_eq!(names(&dir), ["a.md", "x"]);
    }

    #[test]
    fn a_new_note_never_overwrites_even_without_help_of_the_file_system() {
        let (dir, _) = vault(&[("a.md", "alt")]);
        let put = |name: &str| {
            let target = dir.path().join(name);
            let temp = write_temp(&target, b"neu", None).unwrap();
            let result = reserve_and_replace(temp, &target);
            (result, fs::read(&target).unwrap())
        };
        let (result, bytes) = put("a.md");
        assert!(matches!(result, Err(SaveError::Exists)));
        assert_eq!(bytes, b"alt");
        let (result, bytes) = put("b.md");
        assert!(result.is_ok());
        assert_eq!(bytes, b"neu");
        assert_eq!(
            fs::read_dir(dir.path()).unwrap().count(),
            2,
            "nothing left over"
        );
    }

    #[test]
    fn whatever_is_saved_opens_again() {
        let (dir, vault) = vault(&[("a.md", "old")]);
        let limit = 64 * 1024 * 1024;
        let mut text = vec![b'x'; limit + 1];
        let saved = vault.save(&note("a.md"), &text, b"old");
        assert!(matches!(saved, Err(SaveError::TooLarge(64))));
        let created = vault.create(&note("b.md"), &text);
        assert!(matches!(created, Err(SaveError::TooLarge(64))));
        assert_eq!(fs::read(dir.path().join("a.md")).unwrap(), b"old");
        assert!(vault.is_gone(&note("b.md")));

        text.pop();
        vault.save(&note("a.md"), &text, b"old").unwrap();
        vault.create(&note("b.md"), &text).unwrap();
        for path in ["a.md", "b.md"] {
            assert_eq!(vault.read(&note(path)).unwrap().0.len(), limit);
        }
    }

    #[test]
    fn very_large_notes_are_not_read() {
        let (dir, vault) = vault(&[("a.md", "")]);
        let file = fs::File::create(dir.path().join("a.md")).unwrap();
        file.set_len(64 * 1024 * 1024 + 1).unwrap();
        assert!(matches!(
            vault.read(&note("a.md")),
            Err(ReadError::TooLarge(64))
        ));
    }

    #[test]
    fn scan_finds_notes_and_skips_the_rest() {
        let (_dir, vault) = vault(&[
            ("a.md", "1"),
            ("Ordner/tief/B.MD", "22"),
            ("bild.png", ""),
            (".git/c.md", ""),
            (".hidden.md", ""),
        ]);
        let mut found: Vec<(String, u64)> = vault
            .scan()
            .map(|item| match item {
                ScanItem::Note(path, stamp) => (path.as_str().to_owned(), stamp.len),
                other => panic!("{other:?}"),
            })
            .collect();
        found.sort();
        assert_eq!(
            found,
            [("Ordner/tief/B.MD".to_owned(), 2), ("a.md".to_owned(), 1)]
        );
    }

    #[test]
    fn a_vanished_vault_is_reported_not_shown_as_empty() {
        let (dir, vault) = vault(&[("a.md", "")]);
        dir.close().unwrap();
        let items: Vec<ScanItem> = vault.scan().collect();
        assert_eq!(items, [ScanItem::FolderFailed(String::new())]);
        assert!(Vault::open(vault.root()).is_err());
        // Nor is it quietly made anew, which would hide the note from the real drive.
        let a = note("x/a.md");
        assert!(matches!(vault.read(&a), Err(ReadError::NoVault)));
        assert!(matches!(vault.create(&a, b"x"), Err(SaveError::NoVault)));
        assert!(matches!(vault.save(&a, b"x", b""), Err(SaveError::NoVault)));
        assert!(!vault.root().exists());
    }

    #[cfg(unix)]
    #[test]
    fn links_are_not_followed() {
        let (outside, _) = vault(&[("secret.md", "secret")]);
        let (dir, vault) = vault(&[]);
        std::os::unix::fs::symlink(outside.path(), dir.path().join("folder")).unwrap();
        std::os::unix::fs::symlink(outside.path().join("secret.md"), dir.path().join("l.md"))
            .unwrap();
        assert_eq!(vault.scan().count(), 0);
        for path in ["folder/secret.md", "l.md"] {
            assert!(matches!(vault.read(&note(path)), Err(ReadError::Link)));
            assert!(matches!(
                vault.save(&note(path), b"x", b"secret"),
                Err(SaveError::Link)
            ));
        }
        assert!(matches!(
            vault.create(&note("folder/new.md"), b"x"),
            Err(SaveError::Link)
        ));
        assert_eq!(names(&outside), ["secret.md"]);
    }

    #[cfg(unix)]
    #[test]
    fn permissions_survive_a_save() {
        use std::os::unix::fs::PermissionsExt as _;
        let (dir, vault) = vault(&[("a.md", "old")]);
        let path = dir.path().join("a.md");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        vault.save(&note("a.md"), b"new", b"old").unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o640);
    }

    #[cfg(windows)]
    #[test]
    fn a_change_made_while_waiting_for_the_file_is_not_overwritten() {
        use std::os::windows::fs::OpenOptionsExt as _;
        let (dir, _) = vault(&[("a.md", "old")]);
        let path = dir.path().join("a.md");
        let mut held = Some(
            fs::OpenOptions::new()
                .write(true)
                .share_mode(1 | 2)
                .open(&path)
                .unwrap(),
        );
        let temp = write_temp(&path, b"mine", None).unwrap();
        let result = replace(temp, &path, b"old", || {
            if let Some(mut file) = held.take() {
                file.write_all(b"theirs").unwrap();
            }
        });
        assert!(held.is_none());
        assert!(matches!(result, Err(SaveError::ChangedOnDisk(_))));
        assert_eq!(fs::read(&path).unwrap(), b"theirs");
    }

    #[cfg(windows)]
    #[test]
    fn a_file_held_open_elsewhere_is_locked() {
        use std::os::windows::fs::OpenOptionsExt as _;
        let (dir, vault) = vault(&[("a.md", "old")]);
        // 1 = others may read, but not replace it.
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(dir.path().join("a.md"))
            .unwrap();
        assert!(matches!(
            vault.save(&note("a.md"), b"new", b"old"),
            Err(SaveError::Locked)
        ));
        drop(held);
        assert_eq!(names(&dir), ["a.md"]);
        vault.save(&note("a.md"), b"new", b"old").unwrap();
    }
}
