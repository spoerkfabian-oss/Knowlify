//! The background thread that owns the vault and the search index.
//!
//! Commands are handled in order. While a scan runs, they are handled between two files, so the
//! window never waits for a scan and a scan never puts an old text over a newer save.

use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Cursor};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

use knowlify_core::document::decode;
use knowlify_core::index::{Index, Query};
use knowlify_core::ink::{typed_text, Notebook};
use knowlify_core::path::{FolderPath, NoteKind, NotePath};
use knowlify_core::samsung::{self, Losses};
use knowlify_core::vault::{
    Deleted, FileStamp, MoveError, ReadError, SaveError, SavedPen, Scan, ScanItem, Vault,
    VaultError,
};

use knowlify_core::settings::{self, Language};
use trace_client::zone;

use crate::devices::{self, Devices};
use crate::{monitor, own_folder};

/// While scanning, the visible list is refreshed after this many files.
const REFRESH_EVERY: usize = 500;

/// How often to see whether another window has stopped exchanging notes.
const TRY_AGAIN: Duration = Duration::from_secs(3);

/// Highest number tried for `Plan (copy 7).md`.
const MAX_COPIES: u32 = 99;

/// The folder in the vault for notes from Samsung Notes.
const SAMSUNG_FOLDER: &str = "Samsung Notes";

/// A note as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// The note.
    pub path: NotePath,
    /// The file's time and size: other ones mean that it has changed.
    pub stamp: Option<FileStamp>,
}

/// What the window asks for.
#[derive(Debug)]
pub enum Command {
    /// Look for changes on disk.
    Rescan,
    /// Read a note.
    Read(NotePath),
    /// Write `bytes` over a note that should still contain `base`.
    Save {
        /// The note.
        note: NotePath,
        /// New file content.
        bytes: Arc<[u8]>,
        /// File content the text is based on.
        base: Arc<[u8]>,
    },
    /// Write a new note.
    Create(NotePath, Arc<[u8]>),
    /// Write `bytes` beside the note under a free name.
    SaveCopy(NotePath, Arc<[u8]>),
    /// Read a pen note.
    ReadPen(NotePath),
    /// Write a pen note over the file that should still contain `base`.
    SavePen {
        /// The note.
        path: NotePath,
        /// Its content.
        note: Box<Notebook>,
        /// File content it is based on.
        base: Arc<[u8]>,
        /// Comes back with the reply: how many changes are in `note`.
        edits: u64,
    },
    /// Add this Samsung Notes file to the vault. The file itself stays as it is.
    Import(PathBuf),
    /// Copy the user's notes from an older folder into the vault, if this settings folder says so.
    Fetch(PathBuf),
    /// Remember the vault in this settings folder for the next start.
    Remember(PathBuf),
    /// Remember in this settings folder whether Timesaver may watch.
    RememberMonitor(PathBuf, bool),
    /// Remember in this folder for settings what is in the pen case. Answered like
    /// [`Command::RememberMonitor`].
    RememberPens(PathBuf, String),
    /// Remember in this folder for settings which notes are pinned and the colours of folders. Answered like
    /// [`Command::RememberMonitor`].
    RememberMarks(PathBuf, String),
    /// Remember in this folder for settings the order of the notes. Answered like
    /// [`Command::RememberMonitor`].
    RememberSorting(PathBuf, &'static str),
    /// Remember in this folder for settings which language the user chose. Answered like
    /// [`Command::RememberMonitor`].
    RememberLanguage(PathBuf, Option<Language>),
    /// Tidy up at this time (milliseconds since 1970).
    Tidy(Tidy, i64),
    /// Delete for good what has been in the bin for too long at this time.
    CleanBin(i64),
    /// Read which notes are in the bin.
    ReadBin,
    /// Show the notes matching this search from now on.
    Search(String),
    /// Exchange notes with other devices, if the user wants that; keys and so on are in this settings folder.
    StartDevices(PathBuf),
    /// Something about the other devices.
    Devices(devices::Ask),
}

/// Something that tidies up. Never replaces a note.
#[derive(Debug)]
pub enum Tidy {
    /// Give a note this other path.
    Note(NotePath, NotePath),
    /// Move a note into the bin.
    Delete(NotePath),
    /// Make a folder.
    NewFolder(FolderPath),
    /// Give a folder this other path.
    Folder(FolderPath, FolderPath),
    /// Move the notes in a folder into the bin and remove it.
    DeleteFolder(FolderPath),
    /// Put a note from the bin back.
    Restore(Deleted),
    /// Delete everything in the bin for good.
    EmptyBin,
}

/// What the background thread reports.
#[derive(Debug)]
pub enum Reply {
    /// The vault folder could not be opened; the thread has stopped.
    NoVault(VaultError),
    /// The notes matching the search text (also sent again when the vault changed).
    Found {
        /// The search text.
        search: String,
        /// The matches, best first.
        notes: Vec<Listed>,
        /// All folders, also empty ones, with the number of all notes in or below them.
        folders: BTreeMap<String, usize>,
        /// How many notes there are.
        all: usize,
    },
    /// Result of [`Command::Tidy`]; or what to tell the user.
    Tidied(Tidy, Result<(), String>),
    /// The notes in the bin, last deleted first. Sent again when it changed.
    Bin(Result<Vec<Deleted>, String>),
    /// Result of [`Command::RememberMonitor`]; or the reason why it failed.
    Remembered(Result<(), String>),
    /// [`Command::Remember`] failed; the reason.
    NotRemembered(String),
    /// A scan is through; so many files or folders could not be read.
    Scanned(usize),
    /// Result of [`Command::Read`].
    Read(NotePath, Result<Arc<[u8]>, ReadError>),
    /// Result of [`Command::Save`]; the bytes now in the file.
    Saved(NotePath, Result<Arc<[u8]>, SaveError>),
    /// Result of [`Command::Create`]; the bytes now in the file.
    Created(NotePath, Result<Arc<[u8]>, SaveError>),
    /// Result of [`Command::ReadPen`] with the file's content; or what to tell the user.
    ReadPen(NotePath, Result<(Box<Notebook>, Arc<[u8]>), String>),
    /// Result of [`Command::SavePen`] with its `edits`; or what to tell the user.
    SavedPen(NotePath, u64, Result<SavedPen, String>),
    /// Result of [`Command::Fetch`]: from where, how many notes were copied and how much could not be read, and
    /// whether the older folder was exchanged with other devices.
    Fetched(PathBuf, Result<(usize, usize), String>, bool),
    /// Result of [`Command::Import`]: the file's name; the new note and what is missing in it, or
    /// why it did not work.
    Imported(String, Result<(NotePath, Losses), String>),
    /// How it stands with the other devices.
    Devices(devices::State),
    /// Result of [`Command::SaveCopy`]: the original note, the bytes, and the copy's name.
    Copied(NotePath, Arc<[u8]>, Result<NotePath, SaveError>),
}

/// The window's end of the background thread. The thread finishes its commands and then stops
/// once this is dropped.
pub struct Worker {
    /// Where commands go.
    pub tx: mpsc::Sender<Command>,
    /// Where replies arrive.
    pub rx: mpsc::Receiver<Reply>,
}

impl Worker {
    /// Starts the thread for the folder `root` and its first scan. `wake` is called after every
    /// reply.
    pub fn start(root: PathBuf, wake: impl Fn() + Send + Sync + 'static) -> Self {
        let (tx, commands) = mpsc::channel();
        let (replies, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let reply = move |reply| {
                // Fails only when the window is gone; saves still finish then.
                let _ = replies.send(reply);
                wake();
            };
            let vault = match Vault::open(&root) {
                Ok(vault) => vault,
                Err(e) => return reply(Reply::NoVault(e)),
            };
            State {
                vault,
                index: Index::default(),
                search: String::new(),
                folders: Vec::new(),
                scan: None,
                scan_again: false,
                devices: None,
                reply: Arc::new(reply),
            }
            .run(&commands);
        });
        Worker { tx, rx }
    }
}

/// Every folder with the number of notes in or below it. `known` are those on disk, also empty ones.
fn folders<'a>(
    known: &[String],
    notes: impl Iterator<Item = &'a NotePath>,
) -> BTreeMap<String, usize> {
    let mut folders: BTreeMap<String, usize> = known.iter().map(|f| (f.clone(), 0)).collect();
    for note in notes {
        let mut folder = note.folder();
        while !folder.is_empty() {
            match folders.get_mut(folder) {
                Some(count) => *count += 1,
                None => {
                    folders.insert(folder.to_owned(), 1);
                }
            }
            folder = folder.rsplit_once('/').map_or("", |(above, _)| above);
        }
    }
    folders
}

/// A scan in progress.
struct Running {
    items: Scan,
    /// Notes known to exist: found by the scan or written since it began.
    seen: HashSet<NotePath>,
    failed_folders: Vec<String>,
    unreadable: usize,
    changed: usize,
}

struct State {
    vault: Vault,
    index: Index,
    search: String,
    /// The folders on disk, also empty ones.
    folders: Vec<String>,
    scan: Option<Running>,
    /// A rescan was asked for while one was running.
    scan_again: bool,
    devices: Option<Devices>,
    reply: Arc<dyn Fn(Reply) + Send + Sync>,
}

impl State {
    fn run(mut self, commands: &mpsc::Receiver<Command>) {
        self.start_scan();
        loop {
            monitor::thread("Notes");
            let command = if self.scan.is_some() {
                match commands.try_recv() {
                    Ok(command) => Some(command),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => return,
                }
            } else if self.devices.as_ref().is_some_and(Devices::is_waiting) {
                match commands.recv_timeout(TRY_AGAIN) {
                    Ok(command) => Some(command),
                    Err(RecvTimeoutError::Timeout) => {
                        self.devices.iter_mut().for_each(Devices::try_again);
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            } else {
                match commands.recv() {
                    Ok(command) => Some(command),
                    Err(_) => return,
                }
            };
            match command {
                Some(command) => self.handle(command),
                None => self.scan_step(),
            }
        }
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Rescan => {
                // Another program may have changed something; the other devices should not wait for it.
                if let Some(devices) = &self.devices {
                    devices.note_changed();
                }
                if self.scan.is_some() {
                    self.scan_again = true;
                } else {
                    self.start_scan();
                }
            }
            Command::Read(note) => {
                zone!("Read note");
                let result = self.vault.read(&note).map(|(bytes, _)| bytes);
                (self.reply)(Reply::Read(note, result));
            }
            Command::Save { note, bytes, base } => {
                zone!("Save note");
                let result = self.vault.save(&note, &bytes, &base);
                let result = self.written(&note, bytes, result);
                (self.reply)(Reply::Saved(note, result));
            }
            Command::Create(note, bytes) => {
                zone!("Save new note");
                let result = self.vault.create(&note, &bytes);
                let result = self.written(&note, bytes, result);
                (self.reply)(Reply::Created(note, result));
            }
            Command::SaveCopy(note, bytes) => {
                zone!("Save copy");
                let result = self.save_copy(&note, &bytes);
                (self.reply)(Reply::Copied(note, bytes, result));
            }
            Command::ReadPen(note) => {
                zone!("Read pen note");
                let result = self.vault.read(&note).map_err(|e| e.to_string());
                let result = result.and_then(|(bytes, _)| {
                    let notebook = Notebook::from_bytes(&bytes).map_err(|e| e.to_string())?;
                    Ok((Box::new(notebook), bytes))
                });
                (self.reply)(Reply::ReadPen(note, result));
            }
            Command::SavePen {
                path,
                note,
                base,
                edits,
            } => {
                zone!("Save pen note");
                let result = self.vault.save_pen(&path, &note, &base);
                if let Ok(saved) = &result {
                    self.noted(&saved.path, saved.stamp, &saved.bytes);
                }
                let result = result.map_err(|e| e.to_string());
                (self.reply)(Reply::SavedPen(path, edits, result));
            }
            Command::Import(file) => {
                zone!("Import");
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                let result = self.import(&file);
                (self.reply)(Reply::Imported(name.into_owned(), result));
            }
            Command::Fetch(settings) => {
                let Some(from) = settings::to_fetch(&settings) else {
                    return;
                };
                let (to, reply) = (self.vault.clone(), self.reply.clone());
                // Looking through a whole computer takes long; saving must not wait for it.
                std::thread::spawn(move || {
                    let result = own_folder::fetch(&from, &to);
                    if result.is_ok() {
                        // Once only, also if something was left: a second time would bring back what was deleted since.
                        let _ = settings::remember_fetch(&settings, None);
                    }
                    let synced = settings::synced_vault(&settings).as_ref() == Some(&from);
                    reply(Reply::Fetched(from, result, synced));
                });
            }
            Command::Remember(settings) => {
                if let Err(e) = settings::remember_vault(&settings, self.vault.root()) {
                    (self.reply)(Reply::NotRemembered(e.to_string()));
                }
            }
            Command::RememberPens(settings, pens) => {
                let result = settings::remember_pens(&settings, &pens);
                (self.reply)(Reply::Remembered(result.map_err(|e| e.to_string())));
            }
            Command::RememberMarks(settings, marks) => {
                let result = settings::remember_marks(&settings, &marks);
                (self.reply)(Reply::Remembered(result.map_err(|e| e.to_string())));
            }
            Command::RememberSorting(settings, sorting) => {
                let result = settings::remember_sorting(&settings, sorting);
                (self.reply)(Reply::Remembered(result.map_err(|e| e.to_string())));
            }
            Command::RememberLanguage(settings, language) => {
                let result = settings::remember_language(&settings, language);
                (self.reply)(Reply::Remembered(result.map_err(|e| e.to_string())));
            }
            Command::RememberMonitor(settings, on) => {
                let result = settings::remember_monitor(&settings, on);
                (self.reply)(Reply::Remembered(result.map_err(|e| e.to_string())));
            }
            Command::Search(search) => {
                self.search = search;
                self.send_found();
            }
            Command::Tidy(tidy, now) => {
                zone!("Tidy up");
                let result = self.tidy(&tidy, now).map_err(|e| e.to_string());
                self.tidied();
                let is_bin = matches!(tidy, Tidy::Restore(_) | Tidy::EmptyBin);
                (self.reply)(Reply::Tidied(tidy, result));
                // Only now: the window must know a folder's new name when the old one is gone.
                self.send_found();
                if is_bin {
                    self.send_bin();
                }
            }
            Command::CleanBin(now) => {
                // What cannot be deleted now stays for the next time.
                let _ = self.vault.clean_bin(now);
            }
            Command::ReadBin => self.send_bin(),
            Command::StartDevices(settings) => {
                let reply = self.reply.clone();
                let report = move |state| reply(Reply::Devices(state));
                self.devices = Some(Devices::start(settings, self.vault.clone(), report));
            }
            Command::Devices(ask) => {
                if let Some(devices) = &mut self.devices {
                    devices.handle(ask);
                }
            }
        }
    }

    fn send_bin(&self) {
        let notes = self.vault.deleted_notes().map_err(|e| e.to_string());
        (self.reply)(Reply::Bin(notes));
    }

    /// Changes files and index.
    fn tidy(&mut self, tidy: &Tidy, now: i64) -> Result<(), MoveError> {
        let below = |note: &NotePath, folder: &FolderPath| {
            let rest = note.as_str().strip_prefix(folder.as_str());
            let rest = rest.and_then(|rest| rest.strip_prefix('/'));
            rest.map(str::to_owned)
        };
        match tidy {
            Tidy::Note(from, to) => {
                self.vault.rename_note(from, to)?;
                self.index.retain(|note| note != from);
                self.look_at(to);
            }
            Tidy::Delete(note) => {
                self.vault.delete_note(note, now)?;
                self.index.retain(|known| known != note);
            }
            Tidy::NewFolder(folder) => self.vault.create_folder(folder)?,
            Tidy::Folder(from, to) => {
                self.vault.rename_folder(from, to)?;
                let inside = self.index.paths().filter_map(|note| below(note, from));
                let new = inside.map(|rest| NotePath::existing(&format!("{to}/{rest}")));
                let new: Vec<NotePath> = new.filter_map(Result::ok).collect();
                self.index.retain(|note| below(note, from).is_none());
                for note in new {
                    self.look_at(&note);
                }
            }
            Tidy::DeleteFolder(folder) => {
                let gone = self.delete_folder(folder, now);
                let vault = &self.vault;
                self.index
                    .retain(|note| below(note, folder).is_none() || !vault.is_gone(note));
                gone?;
            }
            Tidy::Restore(note) => {
                let back = self.vault.restore_note(note)?;
                self.look_at(&back);
            }
            Tidy::EmptyBin => self.vault.empty_bin()?,
        }
        Ok(())
    }

    fn delete_folder(&self, folder: &FolderPath, now: i64) -> Result<(), MoveError> {
        for kind in [NoteKind::Pen, NoteKind::Text] {
            if self.vault.delete_folder(folder, kind, now)? {
                return Ok(());
            }
        }
        Err(MoveError::OtherFiles)
    }

    /// Reads a note that has just come to this place.
    fn look_at(&mut self, note: &NotePath) {
        let Ok((bytes, stamp)) = self.vault.read(note) else {
            self.scan_again = true; // That lists it all the same.
            return;
        };
        self.put(note, stamp, &bytes);
        if let Some(scan) = &mut self.scan {
            scan.seen.insert(note.clone());
        }
    }

    /// Something has another place now.
    fn tidied(&mut self) {
        self.folders = self.vault.folders();
        // A scan under way may still find things where they were.
        self.scan_again |= self.scan.is_some();
        if self.scan_again && self.scan.is_none() {
            self.start_scan();
        }
        if let Some(devices) = &self.devices {
            devices.note_changed();
        }
    }

    /// Puts a note that was just written into the index.
    fn written(
        &mut self,
        note: &NotePath,
        bytes: Arc<[u8]>,
        result: Result<FileStamp, SaveError>,
    ) -> Result<Arc<[u8]>, SaveError> {
        self.noted(note, result?, &bytes);
        Ok(bytes)
    }

    /// This is now in the file.
    fn noted(&mut self, note: &NotePath, stamp: FileStamp, bytes: &[u8]) {
        self.put(note, stamp, bytes);
        if let Some(scan) = &mut self.scan {
            scan.seen.insert(note.clone());
        }
        if let Some(devices) = &self.devices {
            devices.note_changed();
        }
        self.send_found();
    }

    fn put(&mut self, note: &NotePath, stamp: FileStamp, bytes: &[u8]) {
        let text = match note.kind() {
            NoteKind::Text => decode(bytes).unwrap_or_default(),
            NoteKind::Pen => typed_text(Cursor::new(bytes)).unwrap_or_default(),
        };
        self.index.upsert(note.clone(), stamp, &text);
    }

    fn import(&mut self, file: &Path) -> Result<(NotePath, Losses), String> {
        let name = file.file_stem().unwrap_or_default().to_string_lossy();
        let open = File::open(file).map_err(|e| e.to_string())?;
        let new = samsung::import(open, &name, SAMSUNG_FOLDER).map_err(|e| e.to_string())?;
        let bytes: Arc<[u8]> = new.bytes.into();
        let path = match self.vault.create(&new.path, &bytes) {
            Err(SaveError::Exists) => self.save_copy(&new.path, &bytes),
            result => self
                .written(&new.path, bytes.clone(), result)
                .map(|_| new.path),
        };
        path.map(|path| (path, new.lost)).map_err(|e| e.to_string())
    }

    fn save_copy(&mut self, note: &NotePath, bytes: &Arc<[u8]>) -> Result<NotePath, SaveError> {
        for n in 1..=MAX_COPIES {
            let copy = note.copy(n);
            match self.vault.create(&copy, bytes) {
                Err(SaveError::Exists) => {}
                result => return self.written(&copy, bytes.clone(), result).map(|_| copy),
            }
        }
        Err(SaveError::Exists)
    }

    fn send_found(&self) {
        zone!("Search");
        let found = self.index.search(&Query::parse(&self.search));
        let listed = |path: NotePath| Listed {
            stamp: self.index.stamp(&path),
            path,
        };
        (self.reply)(Reply::Found {
            search: self.search.clone(),
            notes: found.into_iter().map(listed).collect(),
            folders: folders(&self.folders, self.index.paths()),
            all: self.index.len(),
        });
    }

    fn start_scan(&mut self) {
        self.scan_again = false;
        self.scan = Some(Running {
            items: self.vault.scan(),
            seen: HashSet::new(),
            failed_folders: Vec::new(),
            unreadable: 0,
            changed: 0,
        });
    }

    fn scan_step(&mut self) {
        zone!("Scan a file");
        let Some(scan) = &mut self.scan else {
            return;
        };
        match scan.items.next() {
            Some(ScanItem::Note(note, stamp)) => {
                // Without a time, a change of the same size could be missed: read it again.
                let known = self.index.stamp(&note) == Some(stamp) && stamp.modified.is_some();
                scan.seen.insert(note.clone());
                if known {
                    return;
                }
                scan.changed += 1;
                let refresh = scan.changed.is_multiple_of(REFRESH_EVERY);
                let read = match note.kind() {
                    NoteKind::Text => self.vault.read(&note).ok().map(|(bytes, stamp)| {
                        let text = decode(&bytes).unwrap_or_default();
                        (text, stamp)
                    }),
                    // Without its pictures and PDFs, which may be large.
                    NoteKind::Pen => self.vault.open_note(&note).ok().map(|(file, stamp)| {
                        let text = typed_text(BufReader::new(file)).unwrap_or_default();
                        (text, stamp)
                    }),
                };
                match read {
                    Some((text, stamp)) => self.index.upsert(note, stamp, &text),
                    // Listed all the same; opening it tells the reason.
                    None => self.index.upsert(note, stamp, ""),
                }
                if refresh {
                    self.send_found();
                }
            }
            Some(ScanItem::FolderFailed(folder)) => {
                scan.unreadable += 1;
                scan.failed_folders.push(folder);
            }
            Some(ScanItem::BadName(_)) => scan.unreadable += 1,
            None => self.finish_scan(),
        }
    }

    fn finish_scan(&mut self) {
        let Some(scan) = self.scan.take() else {
            return;
        };
        // Notes below a folder that could not be read may still exist.
        self.index.retain(|note| {
            scan.seen.contains(note)
                || scan.failed_folders.iter().any(|folder| {
                    folder.is_empty()
                        || note
                            .as_str()
                            .strip_prefix(folder.as_str())
                            .is_some_and(|rest| rest.starts_with('/'))
                })
        });
        self.folders = self.vault.folders();
        self.send_found();
        (self.reply)(Reply::Scanned(scan.unreadable));
        if self.scan_again {
            self.start_scan();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn note(path: &str) -> NotePath {
        NotePath::existing(path).unwrap()
    }

    /// Waits for the reply that `pick` accepts.
    fn wait<T>(worker: &Worker, mut pick: impl FnMut(Reply) -> Option<T>) -> T {
        loop {
            let reply = worker
                .rx
                .recv_timeout(Duration::from_secs(20))
                .expect("a reply");
            if let Some(found) = pick(reply) {
                return found;
            }
        }
    }

    fn scanned(worker: &Worker) -> usize {
        wait(worker, |r| match r {
            Reply::Scanned(n) => Some(n),
            _ => None,
        })
    }

    fn search(worker: &Worker, text: &str) -> Vec<String> {
        worker.tx.send(Command::Search(text.to_owned())).unwrap();
        wait(worker, |r| match r {
            Reply::Found { search, notes, .. } if search == text => {
                Some(notes.iter().map(|n| n.path.to_string()).collect())
            }
            _ => None,
        })
    }

    fn start(files: &[(&str, &[u8])]) -> (tempfile::TempDir, Worker) {
        let dir = tempfile::tempdir().unwrap();
        for (path, bytes) in files {
            fs::write(dir.path().join(path), bytes).unwrap();
        }
        let worker = Worker::start(dir.path().to_owned(), || {});
        (dir, worker)
    }

    #[test]
    fn a_folder_counts_the_notes_below_it() {
        let notes = ["a.md", "S/b.md", "S/K/c.md"].map(note);
        let counted = folders(&[], notes.iter());
        assert_eq!(counted, [("S".into(), 2), ("S/K".into(), 1)].into());
    }

    #[test]
    fn a_rescan_finds_new_changed_and_deleted_notes() {
        let (dir, worker) = start(&[("a.md", b"eins"), ("b.md", b"zwei")]);
        assert_eq!(scanned(&worker), 0);
        assert_eq!(search(&worker, ""), ["a.md", "b.md"]);
        fs::write(dir.path().join("a.md"), "geändert").unwrap();
        fs::remove_file(dir.path().join("b.md")).unwrap();
        fs::write(dir.path().join("c.md"), "neu").unwrap();
        worker.tx.send(Command::Rescan).unwrap();
        scanned(&worker);
        assert_eq!(search(&worker, ""), ["a.md", "c.md"]);
        assert_eq!(search(&worker, "geändert"), ["a.md"]);
        assert!(search(&worker, "eins").is_empty());
    }

    #[test]
    fn a_vault_that_vanished_keeps_its_list() {
        let (dir, worker) = start(&[("a.md", b"eins")]);
        scanned(&worker);
        dir.close().unwrap();
        worker.tx.send(Command::Rescan).unwrap();
        assert_eq!(scanned(&worker), 1);
        assert_eq!(search(&worker, "eins"), ["a.md"]);
    }

    #[test]
    fn a_note_written_during_the_scan_stays_in_the_index() {
        // The commands are queued before the first scan can have ended with certainty; whichever
        // comes first, the new text must win.
        let (_dir, worker) = start(&[("a.md", b"alt")]);
        worker
            .tx
            .send(Command::Save {
                note: note("a.md"),
                bytes: b"neu"[..].into(),
                base: b"alt"[..].into(),
            })
            .unwrap();
        worker
            .tx
            .send(Command::Create(note("b.md"), b"frisch"[..].into()))
            .unwrap();
        scanned(&worker);
        assert_eq!(search(&worker, "neu"), ["a.md"]);
        assert_eq!(search(&worker, "frisch"), ["b.md"]);
        assert!(search(&worker, "alt").is_empty());
    }

    #[test]
    fn copies_get_a_free_name() {
        let (dir, worker) = start(&[("a.md", b"x"), ("a (copy).md", b"y")]);
        worker
            .tx
            .send(Command::SaveCopy(note("a.md"), b"z"[..].into()))
            .unwrap();
        let copy = wait(&worker, |r| match r {
            Reply::Copied(_, _, result) => Some(result.unwrap()),
            _ => None,
        });
        assert_eq!(copy.as_str(), "a (copy 2).md");
        assert_eq!(fs::read(dir.path().join("a (copy 2).md")).unwrap(), b"z");
    }

    #[test]
    fn a_file_that_is_no_text_is_listed_by_name() {
        let (_dir, worker) = start(&[("bild.md", &[0xff, 0xfe, 0])]);
        scanned(&worker);
        assert_eq!(search(&worker, "bild"), ["bild.md"]);
    }
}
