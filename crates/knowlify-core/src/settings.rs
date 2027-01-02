//! Remembering the vault folder between two starts.

use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

/// Name of the file that holds the last vault's path.
const LAST_VAULT: &str = "last-vault.txt";

/// Name of the file that holds the path of the vault that is kept alike with other devices.
const SYNCED_VAULT: &str = "synced-vault.txt";

/// Name of the file that holds the path of a folder the user's notes are still to be fetched from.
const FETCH: &str = "fetch-from.txt";

/// Name of the file that says whether Timesaver may watch.
const MONITOR: &str = "timesaver.txt";
/// Its content if so.
const ON: &str = "on";

/// Name of the file that holds what was picked in the pen case.
const PENS: &str = "pens.txt";

/// Name of the file that holds the order of the notes.
const SORTING: &str = "sorting.txt";

/// Name of the file that holds the language of the app.
const LANGUAGE: &str = "language.txt";

/// A language the app speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    /// English.
    English,
    /// German.
    German,
}

/// Name of the file that holds pinned notes and colours of folders.
const MARKS: &str = "marks.txt";

/// The user's folder for Knowlify's settings.
pub fn default_folder() -> Option<PathBuf> {
    if cfg!(windows) {
        return std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("Knowlify"));
    }
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .map(|p| p.join("knowlify"))
}

/// Writes one of the files. It is always either the old or the new one, also after a crash or a full disk.
fn write(folder: &Path, file: &str, text: impl AsRef<[u8]>) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let mut temp = tempfile::NamedTempFile::new_in(folder)?;
    temp.write_all(text.as_ref())?;
    temp.as_file().sync_all()?;
    temp.persist(folder.join(file)).map_err(|e| e.error)?;
    Ok(())
}

/// The vault that was open last. It may no longer exist.
pub fn last_vault(folder: &Path) -> Option<PathBuf> {
    read_path(&folder.join(LAST_VAULT))
}

fn read_path(file: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(file).ok()?;
    let path = text.trim_end_matches(['\r', '\n']);
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// Remembers `vault`.
pub fn remember_vault(folder: &Path, vault: &Path) -> io::Result<()> {
    write_path(folder, LAST_VAULT, vault)
}

/// The vault that is kept alike with other devices, if the user wants that.
pub fn synced_vault(folder: &Path) -> Option<PathBuf> {
    read_path(&folder.join(SYNCED_VAULT))
}

/// Remembers which vault is kept alike with other devices; `None` = none.
pub fn remember_synced(folder: &Path, vault: Option<&Path>) -> io::Result<()> {
    write_path(folder, SYNCED_VAULT, vault.unwrap_or(Path::new("")))
}

/// The folder the user's notes are still to be fetched from.
pub fn to_fetch(folder: &Path) -> Option<PathBuf> {
    read_path(&folder.join(FETCH))
}

/// Remembers from where the user's notes are to be fetched; `None` = done.
pub fn remember_fetch(folder: &Path, from: Option<&Path>) -> io::Result<()> {
    write_path(folder, FETCH, from.unwrap_or(Path::new("")))
}

fn write_path(folder: &Path, file: &str, path: &Path) -> io::Result<()> {
    let path = path
        .to_str()
        .ok_or_else(|| io::Error::other("the folder name is not valid text"))?;
    write(folder, file, format!("{path}\n"))
}

/// Whether Timesaver may watch how fast Knowlify works. Yes, unless the user turned it off; no if
/// the answer cannot be read.
pub fn monitor(folder: &Path) -> bool {
    match fs::read_to_string(folder.join(MONITOR)) {
        Ok(text) => text.trim() == ON,
        Err(e) => e.kind() == io::ErrorKind::NotFound,
    }
}

/// Remembers whether Timesaver may watch.
pub fn remember_monitor(folder: &Path, on: bool) -> io::Result<()> {
    write(folder, MONITOR, if on { ON } else { "off" })
}

/// What was last picked in the pen case, in the app's own words.
pub fn pens(folder: &Path) -> Option<String> {
    fs::read_to_string(folder.join(PENS)).ok()
}

/// Remembers it.
pub fn remember_pens(folder: &Path, pens: &str) -> io::Result<()> {
    write(folder, PENS, pens)
}

/// The order of the notes, in the app's own words.
pub fn sorting(folder: &Path) -> Option<String> {
    fs::read_to_string(folder.join(SORTING)).ok()
}

/// Remembers it.
pub fn remember_sorting(folder: &Path, sorting: &str) -> io::Result<()> {
    write(folder, SORTING, sorting)
}

/// The language the user chose; `None` = that of the system.
pub fn language(folder: &Path) -> Option<Language> {
    match fs::read_to_string(folder.join(LANGUAGE)).ok()?.trim() {
        "en" => Some(Language::English),
        "de" => Some(Language::German),
        _ => None,
    }
}

/// Remembers it.
pub fn remember_language(folder: &Path, language: Option<Language>) -> io::Result<()> {
    let name = match language {
        Some(Language::English) => "en",
        Some(Language::German) => "de",
        None => "",
    };
    write(folder, LANGUAGE, name)
}

/// Pinned notes and colours of folders, in the app's own words.
pub fn marks(folder: &Path) -> Option<String> {
    fs::read_to_string(folder.join(MARKS)).ok()
}

/// Remembers them.
pub fn remember_marks(folder: &Path, marks: &str) -> io::Result<()> {
    write(folder, MARKS, marks)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timesaver_may_watch_until_it_is_turned_off() {
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("settings");
        assert!(monitor(&settings));
        remember_monitor(&settings, false).unwrap();
        assert!(!monitor(&settings));
        fs::write(settings.join(MONITOR), "").unwrap();
        assert!(!monitor(&settings), "half written");
        remember_monitor(&settings, true).unwrap();
        assert!(monitor(&settings));
    }

    #[test]
    fn a_file_is_replaced_and_never_rewritten_in_place() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "a", "old").unwrap();
        // A second name for the old file keeps its content only if the new one is another file.
        fs::hard_link(dir.path().join("a"), dir.path().join("b")).unwrap();
        write(dir.path(), "a", "new").unwrap();
        let read = |name: &str| fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!((read("a"), read("b")), ("new".to_owned(), "old".to_owned()));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn the_language_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("settings");
        for chosen in [None, Some(Language::German), Some(Language::English), None] {
            remember_language(&settings, chosen).unwrap();
            assert_eq!(language(&settings), chosen);
        }
    }

    #[test]
    fn the_last_vault_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("settings");
        assert_eq!(last_vault(&settings), None);
        let vault = dir.path().join("Meine Notizen ü");
        remember_vault(&settings, &vault).unwrap();
        assert_eq!(last_vault(&settings), Some(vault.clone()));
        assert_eq!(synced_vault(&settings), None);
        remember_synced(&settings, Some(&vault)).unwrap();
        assert_eq!(synced_vault(&settings), Some(vault));
        remember_synced(&settings, None).unwrap();
        assert_eq!(synced_vault(&settings), None);
        fs::write(settings.join(LAST_VAULT), "\n").unwrap();
        assert_eq!(last_vault(&settings), None);
    }
}
