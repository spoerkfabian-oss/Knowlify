//! What this device knows about its notes, and careful changes to them.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use knowlify_core::path::NotePath;
use knowlify_core::vault::{FileStamp, ReadError, SaveError, ScanItem, Vault};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::version::Version;
use crate::{hex, random_name};

/// Highest number tried for `Plan (copy 7).md`.
const MAX_COPIES: u32 = 99;

/// The fingerprint (SHA-256) of a note's content.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Print(String);

impl Print {
    /// The fingerprint of `bytes`.
    pub fn of(bytes: &[u8]) -> Self {
        Print(hex(&Sha256::digest(bytes)))
    }
}

/// What is known about a note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Its content; `None` = the note was deleted.
    pub print: Option<Print>,
    /// Which changes it includes.
    pub version: Version,
}

/// All notes of a device by their path, also deleted ones.
pub type Index = BTreeMap<String, Entry>;

/// Time (nanoseconds since 1970) and size of a file: if both are the same, it is not read again.
type Stamp = (u64, u64);

#[derive(Debug, Default, Serialize, Deserialize)]
struct Memory {
    /// Whether this is the folder the rest is about, see [`Vault::id`].
    vault: String,
    notes: Index,
    stamps: BTreeMap<String, Stamp>,
}

/// Why a note could not be changed for another device. It is as it was; the next round tries again.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// It is not in the state the change is meant for.
    #[error("The note {0:?} was just being changed.")]
    Changed(String),
    /// A name that is no note's.
    #[error("The name {0:?} cannot be used on this device.")]
    BadName(String),
    /// The disk or the file system says no.
    #[error("{0:?}: {1}")]
    File(String, String),
}

/// The notes of this device and what is known about them.
pub struct Store {
    vault: Vault,
    device: String,
    file: PathBuf,
    memory: Memory,
}

fn stamp(stamp: FileStamp) -> Option<Stamp> {
    let time = stamp.modified?.duration_since(UNIX_EPOCH).ok()?;
    Some((u64::try_from(time.as_nanos()).ok()?, stamp.len))
}

/// The path of a note from another device. Hidden files are none of its business.
fn path_of(path: &str) -> Result<NotePath, StoreError> {
    let is_hidden = path.split('/').any(|part| part.starts_with('.'));
    match NotePath::existing(path) {
        // The file would not be there afterwards, and the next round would delete the note on both devices.
        Ok(note) if cfg!(windows) && !note.works_on_windows() => {
            Err(StoreError::BadName(path.to_owned()))
        }
        Ok(note) if !is_hidden && note.as_str() == path => Ok(note),
        _ => Err(StoreError::BadName(path.to_owned())),
    }
}

/// Writes a file that is always either the old or the new one.
pub(crate) fn write_file(file: &Path, bytes: &[u8]) -> io::Result<()> {
    let folder = file.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(folder)?;
    let mut temp = tempfile::NamedTempFile::new_in(folder)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(file).map_err(|e| e.error)?;
    Ok(())
}

impl Store {
    /// The notes in `vault`, seen by the device called `device`. What is known is kept in the folder
    /// `memory`, outside the vault. If it is lost, no note is: the devices are then compared anew.
    pub fn open(vault: Vault, device: String, memory: &Path) -> Self {
        let place = Print::of(vault.root().to_string_lossy().as_bytes()).0;
        let file = memory.join(format!("notes-{}.json", &place[..16]));
        let memory = fs::read(&file).ok();
        let memory = memory.and_then(|bytes| serde_json::from_slice(&bytes).ok());
        Store {
            vault,
            device,
            file,
            memory: memory.unwrap_or_default(),
        }
    }

    /// Remembers what is known.
    pub fn keep(&self) -> io::Result<()> {
        write_file(&self.file, &serde_json::to_vec(&self.memory)?)
    }

    /// Everything known.
    pub fn index(&self) -> &Index {
        &self.memory.notes
    }

    /// The name of this device.
    pub fn device(&self) -> &str {
        &self.device
    }

    /// Changes whenever a note does; equal on two devices that are alike.
    pub fn digest(&self) -> String {
        let live = self.memory.notes.iter().filter(|(_, e)| e.print.is_some());
        let live: Vec<_> = live.collect();
        Print::of(&serde_json::to_vec(&live).unwrap_or_default()).0[..16].to_owned()
    }

    /// Looks what the user or other programs changed since the last time. `now` is in milliseconds since
    /// 1970. Returns whether there was something.
    pub fn look(&mut self, now: i64) -> io::Result<bool> {
        let id = self.vault.id(&random_name(16)?)?;
        if id != self.memory.vault {
            // Another folder than before: what is missing was not deleted.
            self.memory = Memory {
                vault: id.clone(),
                ..Memory::default()
            };
        }
        let mut found = BTreeMap::new();
        let mut is_complete = true;
        for item in self.vault.scan() {
            match item {
                ScanItem::Note(note, stamp) => drop(found.insert(note, stamp)),
                ScanItem::FolderFailed(_) => is_complete = false,
                ScanItem::BadName(_) => {}
            }
        }
        let mut is_new = false;
        for (note, file_stamp) in &found {
            let path = note.as_str();
            let stamp = stamp(*file_stamp);
            let known = self.memory.notes.get(path).and_then(|e| e.print.as_ref());
            if known.is_some() && stamp.is_some() && self.memory.stamps.get(path) == stamp.as_ref()
            {
                continue;
            }
            // Too large, or a program is using it: next time.
            let Ok((bytes, _)) = self.vault.read(note) else {
                continue;
            };
            let print = Print::of(&bytes);
            if known != Some(&print) {
                is_new = true;
                self.changed(path, Some(print), now);
            }
            self.stamped(path, stamp);
        }
        // Only while it is certainly still the same folder: the drive may have been unplugged meanwhile.
        if !is_complete || self.vault.known_id()? != Some(id) {
            return Ok(is_new);
        }
        // Where capital letters make no difference, a note renamed from "plan" to "Plan" still seems to be
        // there under its old name.
        let lower: HashSet<String> = found.keys().map(|n| n.as_str().to_lowercase()).collect();
        let is_gone = |note: &NotePath| {
            self.vault.is_gone(note) || lower.contains(&note.as_str().to_lowercase())
        };
        let live = self.memory.notes.iter().filter(|(_, e)| e.print.is_some());
        let missing: Vec<String> = live
            .filter_map(|(path, _)| NotePath::existing(path).ok())
            .filter(|note| !found.contains_key(note) && is_gone(note))
            .map(|note| note.as_str().to_owned())
            .collect();
        for path in missing {
            is_new = true;
            self.changed(&path, None, now);
            self.stamped(&path, None);
        }
        Ok(is_new)
    }

    fn changed(&mut self, path: &str, print: Option<Print>, now: i64) {
        let old = self.memory.notes.get(path);
        let mut version = old.map(|e| e.version.clone()).unwrap_or_default();
        version.changed_by(&self.device, now);
        let entry = Entry { print, version };
        self.memory.notes.insert(path.to_owned(), entry);
    }

    fn stamped(&mut self, path: &str, stamp: Option<Stamp>) {
        match stamp {
            Some(stamp) => self.memory.stamps.insert(path.to_owned(), stamp),
            None => self.memory.stamps.remove(path),
        };
    }

    fn set(&mut self, path: &str, print: Option<Print>, version: Version, stamp: Option<Stamp>) {
        self.stamped(path, stamp);
        let entry = Entry { print, version };
        self.memory.notes.insert(path.to_owned(), entry);
    }

    /// Reads the note if it still has this content.
    pub fn read(&self, path: &str, print: &Print) -> Result<Arc<[u8]>, StoreError> {
        let changed = || StoreError::Changed(path.to_owned());
        let bytes = match self.vault.read(&path_of(path)?) {
            Ok((bytes, _)) => bytes,
            Err(ReadError::Missing) => return Err(changed()),
            Err(e) => return Err(StoreError::File(path.to_owned(), e.to_string())),
        };
        if Print::of(&bytes) != *print {
            return Err(changed());
        }
        Ok(bytes)
    }

    /// Writes a note. `old` is what it must contain until now; `None` = it must not be there.
    pub fn put(
        &mut self,
        path: &str,
        old: Option<&Print>,
        bytes: &[u8],
        version: Version,
    ) -> Result<(), StoreError> {
        let note = path_of(path)?;
        let saved = match old {
            None => self.vault.create(&note, bytes),
            Some(old) => {
                let base = self.read(path, old)?;
                self.vault.save(&note, bytes, &base)
            }
        };
        saved.map_err(|e| match e {
            SaveError::ChangedOnDisk(_) | SaveError::Missing | SaveError::Exists => {
                StoreError::Changed(path.to_owned())
            }
            e => StoreError::File(path.to_owned(), e.to_string()),
        })?;
        // Without a stamp it is read again the next time: the user may have saved something right after.
        self.set(path, Some(Print::of(bytes)), version, None);
        Ok(())
    }

    /// Writes a note under the first free name like `Plan (copy).md` and returns that; `None` if there is
    /// such a copy already, for example from a round that broke off.
    pub fn put_copy(
        &mut self,
        path: &str,
        bytes: &[u8],
        now: i64,
    ) -> Result<Option<String>, StoreError> {
        let note = path_of(path)?;
        let print = Print::of(bytes);
        if (1..=MAX_COPIES).any(|n| {
            let copy = note.copy(n);
            let known = self.memory.notes.get(copy.as_str());
            known.is_some_and(|e| e.print.as_ref() == Some(&print))
                && self.read(copy.as_str(), &print).is_ok()
        }) {
            return Ok(None);
        }
        for n in 1..=MAX_COPIES {
            let copy = note.copy(n);
            let old = self.memory.notes.get(copy.as_str());
            let mut version = old.map(|e| e.version.clone()).unwrap_or_default();
            version.changed_by(&self.device, now);
            match self.put(copy.as_str(), None, bytes, version) {
                Err(StoreError::Changed(_)) => {}
                result => return result.map(|()| Some(copy.as_str().to_owned())),
            }
        }
        Err(StoreError::Changed(path.to_owned()))
    }

    /// Moves a note into the bin if it still has this content.
    pub fn delete(
        &mut self,
        path: &str,
        print: &Print,
        version: Version,
        now: i64,
    ) -> Result<(), StoreError> {
        self.read(path, print)?;
        let result = self.vault.delete_note(&path_of(path)?, now);
        result.map_err(|e| StoreError::File(path.to_owned(), e.to_string()))?;
        self.set(path, None, version, None);
        Ok(())
    }

    /// Gives a note another place if it still has this content. `versions` are those of the old place and
    /// of the new one.
    pub fn rename(
        &mut self,
        from: &str,
        to: &str,
        print: &Print,
        versions: [Version; 2],
    ) -> Result<(), StoreError> {
        self.read(from, print)?;
        let (old, new) = (path_of(from)?, path_of(to)?);
        let result = self.vault.rename_note(&old, &new);
        result.map_err(|e| StoreError::File(from.to_owned(), e.to_string()))?;
        self.vault.remove_empty_folders(&old);
        let [gone, there] = versions;
        self.set(from, None, gone, None);
        self.set(to, Some(print.clone()), there, None);
        Ok(())
    }

    /// Notes that this content is known under another version, too.
    pub fn agree(&mut self, path: &str, print: &Print, version: Version) {
        let entry = self.memory.notes.get_mut(path);
        if let Some(entry) = entry.filter(|e| e.print.as_ref() == Some(print)) {
            entry.version = version;
        }
    }
}
