//! Saves a pen note as a Samsung Notes file, outside of the vault's notes.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use knowlify_core::ink::Notebook;
use knowlify_core::samsung::{self, Losses};

use crate::lang::tr;

const ENDING: &str = "sdocx";

/// Asks where to save `note` and writes it there. Returns what to tell the user; `None` if they changed
/// their mind. Takes as long as the user does, so not for the UI thread.
pub fn ask_and_save(note: &Notebook, title: &str, now: i64) -> Option<String> {
    let target = rfd::FileDialog::new()
        .set_title(tr("Save as Samsung Notes file"))
        .set_file_name(format!("{title}.{ENDING}"))
        .add_filter("Samsung Notes", &[ENDING])
        .save_file()?;
    let (target, may_replace) = with_ending(target);
    Some(match save(note, title, now, &target, may_replace) {
        Ok(lost) => report(&target, &lost),
        Err(reason) => format!("The Samsung Notes file was not saved: {reason}"),
    })
}

/// `target` always gets the ending, so a note can never be replaced. Also returns whether it is the file
/// that the user agreed to replace, if it exists.
fn with_ending(target: PathBuf) -> (PathBuf, bool) {
    let is_right = |e: &std::ffi::OsStr| e.eq_ignore_ascii_case(ENDING);
    if target.extension().is_some_and(is_right) {
        return (target, true);
    }
    let mut name = target.into_os_string();
    name.push(".");
    name.push(ENDING);
    (name.into(), false)
}

/// Writes the file whole or not at all.
fn save(
    note: &Notebook,
    title: &str,
    now: i64,
    target: &Path,
    may_replace: bool,
) -> Result<Losses, String> {
    let file = samsung::export(note, title, now).map_err(|e| e.to_string())?;
    let folder = target.parent().ok_or("this is not a file")?;
    let write = || -> std::io::Result<()> {
        let mut new = tempfile::NamedTempFile::new_in(folder)?;
        new.write_all(&file.bytes)?;
        new.as_file().sync_all()?;
        if may_replace {
            new.persist(target)?;
        } else {
            new.persist_noclobber(target)?;
        }
        Ok(())
    };
    write().map_err(|e| e.to_string())?;
    Ok(file.lost)
}

fn report(target: &Path, lost: &Losses) -> String {
    let saved = format!("Saved as Samsung Notes file: {}", target.display());
    if lost.is_empty() {
        return saved;
    }
    let lost: Vec<String> = lost.iter().map(|(what, n)| tr(what.describe(*n))).collect();
    format!("{saved}, without {}", lost.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_is_saved_and_never_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let note = dir.path().join("Plan 1.5.knowlify");
        std::fs::write(&note, "mine").unwrap();
        let (target, may_replace) = with_ending(note.clone());
        assert!(!may_replace);
        let book = Notebook::new().unwrap();
        let lost = save(&book, "Plan 1.5", 0, &target, false).unwrap();
        assert!(save(&book, "Plan 1.5", 0, &target, false).is_err());
        assert!(save(&book, "Plan 1.5", 0, &target, true).is_ok());
        assert!(report(&target, &lost).ends_with("Plan 1.5.knowlify.sdocx"));
        assert_eq!(std::fs::read_to_string(note).unwrap(), "mine");
        assert!(std::fs::read(&target).unwrap().starts_with(b"PK"));
        assert_eq!(with_ending(target.clone()), (target, true));
    }

    #[test]
    fn a_failure_is_told() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("gone/a.sdocx");
        assert!(save(&Notebook::new().unwrap(), "a", 0, &target, true).is_err());
    }
}
