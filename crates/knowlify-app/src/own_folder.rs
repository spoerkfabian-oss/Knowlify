//! The folder for the user's own notes, and keeping folders full of other files out.
//!
//! Every `.md` file in the notes folder is a note. In a folder like the user's home that would be thousands of
//! files that came with programs, and with sync they would go to all devices.

use std::path::{Path, PathBuf};

use knowlify_core::path::NoteKind;
use knowlify_core::settings;
use knowlify_core::vault::{SaveError, ScanItem, Vault};

/// What to tell the user who chose a folder that [`is_too_wide`].
pub const TOO_WIDE: &str =
    "This folder holds all kinds of files, not only your notes. Please choose a folder \
                            that is only for notes, or make a new one in the dialog.";

/// `Knowlify` in the user's documents, as on the tablet.
pub fn own_folder() -> Option<PathBuf> {
    let documents = dirs::document_dir().or_else(dirs::home_dir)?;
    Some(documents.join("Knowlify"))
}

/// Whether `folder` is a drive, the user's home or something around it, or one of the big folders in it.
pub fn is_too_wide(folder: &Path) -> bool {
    let places = [
        dirs::desktop_dir(),
        dirs::document_dir(),
        dirs::download_dir(),
    ];
    is_wide(folder, dirs::home_dir().as_deref(), &places)
}

fn is_wide(folder: &Path, home: Option<&Path>, places: &[Option<PathBuf>]) -> bool {
    // The same folder can be written in several ways.
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let folder = real(folder);
    folder.parent().is_none()
        || home.is_some_and(|home| real(home).starts_with(&folder))
        || places
            .iter()
            .flatten()
            .any(|place| real(place).starts_with(&folder))
}

/// The folder to open at the start: the last one, or the user's own, which is made if needed. If the last one is
/// too wide, it is noted in `settings` that the user's notes are still to be fetched from there.
pub fn at_start(settings: &Path) -> Option<PathBuf> {
    let last = settings::last_vault(settings);
    let own = own_folder();
    choose(settings, last, own, is_too_wide)
}

fn choose(
    settings: &Path,
    last: Option<PathBuf>,
    own: Option<PathBuf>,
    is_too_wide: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let wide = match last {
        Some(last) if !is_too_wide(&last) => return Some(last),
        wide => wide,
    };
    let Some(own) = own.filter(|own| std::fs::create_dir_all(own).is_ok()) else {
        return wide;
    };
    if let Some(wide) = wide {
        // Without this note the old folder would be forgotten and its notes not fetched.
        if settings::remember_fetch(settings, Some(&wide)).is_err() {
            return Some(wide);
        }
    }
    Some(own)
}

/// Copies the notes the user made from the folder `from` to `to`: all pen notes, and text notes that lie directly in
/// it. Nothing is changed in `from`, and nothing replaced in `to`. Returns how many were copied, and how many
/// files and folders could not be read or copied. Can take a minute.
pub fn fetch(from: &Path, to: &Vault) -> Result<(usize, usize), String> {
    let old = Vault::open(from).map_err(|e| e.to_string())?;
    let (mut copied, mut failed) = (0, 0);
    for item in old.scan() {
        let note = match item {
            ScanItem::Note(note, _) => note,
            ScanItem::FolderFailed(_) | ScanItem::BadName(_) => {
                failed += 1;
                continue;
            }
        };
        let is_own = note.kind() == NoteKind::Pen || note.folder().is_empty();
        if !is_own || old.root().join(note.as_str()).starts_with(to.root()) {
            continue;
        }
        let bytes = old.read(&note).map(|(bytes, _)| bytes);
        match bytes.map(|bytes| to.create(&note, &bytes)) {
            Ok(Ok(_)) => copied += 1,
            // Fetched already, before the program was closed in the middle of it.
            Ok(Err(SaveError::Exists)) => {}
            _ => failed += 1,
        }
    }
    Ok((copied, failed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn folders_full_of_other_files_are_too_wide() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("me");
        let desktop = home.join("Desktop");
        let own = home.join("Documents/Knowlify");
        fs::create_dir_all(&desktop).unwrap();
        fs::create_dir_all(&own).unwrap();
        let wide = |folder: &Path| is_wide(folder, Some(&home), &[Some(desktop.clone()), None]);
        assert!(wide(&home));
        assert!(wide(&home.join("Desktop/..")));
        assert!(wide(dir.path()), "around the home");
        assert!(wide(&desktop));
        let cloud = dir.path().join("cloud");
        fs::create_dir_all(cloud.join("Documents")).unwrap();
        let places = [Some(cloud.join("Documents"))];
        assert!(
            is_wide(&cloud, Some(&home), &places),
            "around the documents"
        );
        assert!(wide(dir.path().ancestors().last().unwrap()), "a drive");
        assert!(!wide(&own));
        assert!(!wide(&desktop.join("Notes")));
    }

    #[test]
    fn the_start_leaves_a_wide_folder_and_keeps_a_good_one() {
        let dir = tempfile::tempdir().unwrap();
        let settings = dir.path().join("settings");
        let (wide, own) = (dir.path().join("me"), dir.path().join("me/Knowlify"));
        let start = |last: Option<&Path>| {
            choose(
                &settings,
                last.map(Path::to_owned),
                Some(own.clone()),
                |f| f == wide,
            )
        };
        assert_eq!(
            start(Some(&dir.path().join("good"))),
            Some(dir.path().join("good"))
        );
        assert!(!own.exists());
        assert_eq!(start(None), Some(own.clone()));
        assert!(own.is_dir());
        assert_eq!(settings::to_fetch(&settings), None);
        assert_eq!(start(Some(&wide)), Some(own.clone()));
        assert_eq!(settings::to_fetch(&settings), Some(wide.clone()));
    }

    #[test]
    fn only_own_notes_are_fetched_and_nothing_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path();
        let own = old.join("Documents/Knowlify");
        fs::create_dir_all(own.join("Samsung Notes")).unwrap();
        fs::create_dir_all(old.join("Samsung Notes")).unwrap();
        fs::create_dir_all(old.join("Desktop/source")).unwrap();
        for (path, text) in [
            ("Plan.md", "mine"),
            ("Twice.md", "old"),
            ("Samsung Notes/Pen.knowlify", "pen"),
            ("Desktop/source/README.md", "foreign"),
            ("Documents/Knowlify/Twice.md", "new"),
            ("Documents/Knowlify/Samsung Notes/There.knowlify", "there"),
        ] {
            fs::write(old.join(path), text).unwrap();
        }
        let to = Vault::open(&own).unwrap();
        assert_eq!(fetch(old, &to), Ok((2, 0)));
        let read = |path: &str| fs::read_to_string(own.join(path)).unwrap();
        assert_eq!(read("Plan.md"), "mine");
        assert_eq!(read("Samsung Notes/Pen.knowlify"), "pen");
        assert_eq!(read("Twice.md"), "new");
        assert!(!own.join("Desktop").exists() && !own.join("Documents").exists());
        assert!(old.join("Plan.md").exists());
        assert_eq!(fetch(old, &to), Ok((0, 0)), "again");
    }
}
