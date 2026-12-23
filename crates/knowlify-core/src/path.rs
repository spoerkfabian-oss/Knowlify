//! Names of notes inside the vault.

use std::fmt;

/// Longest name of one file or folder in bytes; leaves room for ` (copy 99)` and the temp file.
const MAX_PART: usize = 200;

/// What a note's file holds. The file ending says which.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NoteKind {
    /// Markdown text, `.md`.
    Text,
    /// Pages with handwriting, `.knote`.
    Pen,
}

impl NoteKind {
    /// The file ending with its dot.
    pub fn ending(self) -> &'static str {
        match self {
            NoteKind::Text => ".md",
            NoteKind::Pen => ".knote",
        }
    }

    /// The kind of the file `name`, if it is a note (any case, with something before the ending).
    pub(crate) fn of(name: &str) -> Option<Self> {
        [NoteKind::Text, NoteKind::Pen].into_iter().find(|kind| {
            let ending = kind.ending();
            name.len() > ending.len()
                && name
                    .get(name.len() - ending.len()..)
                    .is_some_and(|end| end.eq_ignore_ascii_case(ending))
        })
    }
}

/// A note's place inside the vault: relative, parts separated by `/`, ending in `.md` or `.knote`.
/// It can never point outside the vault.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NotePath(String);

/// Why a name cannot be used for a note.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PathError {
    /// Nothing was typed.
    #[error("Please type a name.")]
    Empty,
    /// The path leaves the vault or is not relative.
    #[error("The note must be inside the vault folder.")]
    Outside,
    /// Neither a text note nor a pen note.
    #[error("Only files ending in .md or .knote are notes.")]
    NotANote,
    /// A character that Windows, Linux or links cannot handle.
    #[error("The name must not contain {0:?}.")]
    BadCharacter(char),
    /// A name Windows keeps for itself.
    #[error("Windows does not allow the name {0:?}. Please choose another one.")]
    Reserved(String),
    /// Starts with a dot, or ends with a dot or space.
    #[error("A name must not start with a dot or end with a dot or space.")]
    DotOrSpace,
    /// Too long for some file systems.
    #[error("The name is too long.")]
    TooLong,
}

/// Whether Windows reserves `part` (a file or folder name) for a device.
fn is_reserved(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part).trim_end();
    let stem = stem.to_ascii_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return true;
    }
    let Some(rest) = stem.strip_prefix("COM").or(stem.strip_prefix("LPT")) else {
        return false;
    };
    matches!(
        rest,
        "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
    )
}

impl NotePath {
    /// The path of a file that may already exist, e.g. found on disk or given with `--open`.
    /// Only refuses what could leave the vault or is no note.
    pub fn existing(relative: &str) -> Result<Self, PathError> {
        let path = if cfg!(windows) {
            relative.replace('\\', "/")
        } else {
            relative.to_owned()
        };
        if path.is_empty() {
            return Err(PathError::Empty);
        }
        for part in path.split('/') {
            if part.is_empty() || part == "." || part == ".." || part.contains('\0') {
                return Err(PathError::Outside);
            }
            if cfg!(windows) && part.contains(':') {
                return Err(PathError::Outside);
            }
        }
        if NoteKind::of(&path).is_none() {
            return Err(PathError::NotANote);
        }
        Ok(NotePath(path))
    }

    /// The path for a new note called `name` (may contain `/` for folders; the ending is added).
    /// Only accepts names that work on Windows, Linux and Android and in `[[links]]`.
    pub fn for_new(name: &str, kind: NoteKind) -> Result<Self, PathError> {
        let name = name.trim();
        let name = if NoteKind::of(name) == Some(kind) {
            &name[..name.len() - kind.ending().len()]
        } else {
            name
        };
        if name.is_empty() {
            return Err(PathError::Empty);
        }
        for part in name.split('/') {
            if part.is_empty() || part == "." || part == ".." {
                return Err(PathError::Outside);
            }
            if let Some(c) = part
                .chars()
                .find(|c| c.is_control() || "<>:\"\\|?*#^[]".contains(*c))
            {
                return Err(PathError::BadCharacter(c));
            }
            if part.starts_with(['.', ' ']) || part.ends_with(['.', ' ']) {
                return Err(PathError::DotOrSpace);
            }
            if is_reserved(part) {
                return Err(PathError::Reserved(part.to_owned()));
            }
            if part.len() > MAX_PART {
                return Err(PathError::TooLong);
            }
        }
        Ok(NotePath(format!("{name}{}", kind.ending())))
    }

    /// The path with `/` between folders.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// What the file holds.
    pub fn kind(&self) -> NoteKind {
        NoteKind::of(&self.0).unwrap_or(NoteKind::Text)
    }

    /// The path without the file ending.
    pub fn stem(&self) -> &str {
        &self.0[..self.0.len() - self.kind().ending().len()]
    }

    /// The file name without its ending.
    pub fn title(&self) -> &str {
        let stem = self.stem();
        stem.rsplit('/').next().unwrap_or(stem)
    }

    /// The folder inside the vault, empty for the vault folder itself.
    pub fn folder(&self) -> &str {
        self.0.rsplit_once('/').map_or("", |(folder, _)| folder)
    }

    /// The name for copy number `n` (from 1): `Plan (copy).md`, `Plan (copy 2).md`, …
    pub fn copy(&self, n: u32) -> Self {
        let (stem, ending) = (self.stem(), self.kind().ending());
        NotePath(if n <= 1 {
            format!("{stem} (copy){ending}")
        } else {
            format!("{stem} (copy {n}){ending}")
        })
    }
}

impl fmt::Display for NotePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new(name: &str) -> Result<NotePath, PathError> {
        NotePath::for_new(name, NoteKind::Text)
    }

    #[test]
    fn pen_notes_have_their_own_ending() {
        let pen = NotePath::for_new("Ideen/Skizze 1.5", NoteKind::Pen).unwrap();
        assert_eq!(pen.as_str(), "Ideen/Skizze 1.5.knote");
        assert_eq!((pen.kind(), pen.title()), (NoteKind::Pen, "Skizze 1.5"));
        assert_eq!(pen.copy(1).as_str(), "Ideen/Skizze 1.5 (copy).knote");
        assert_eq!(NotePath::existing("A.KNOTE").unwrap().kind(), NoteKind::Pen);
        assert_eq!(new("a").unwrap().kind(), NoteKind::Text);
    }

    #[test]
    fn paths_never_leave_the_vault() {
        for bad in ["../a.md", "a/../../b.md", "/etc/a.md", "a//b.md", "./a.md"] {
            assert_eq!(NotePath::existing(bad), Err(PathError::Outside), "{bad}");
            assert_eq!(new(bad), Err(PathError::Outside), "{bad}");
        }
        #[cfg(windows)]
        for bad in ["C:\\a.md", "..\\a.md", "C:a.md", "a.md:stream.md"] {
            assert_eq!(NotePath::existing(bad), Err(PathError::Outside), "{bad}");
        }
    }

    #[test]
    fn only_markdown_files_are_notes() {
        assert_eq!(NotePath::existing("a.txt"), Err(PathError::NotANote));
        assert_eq!(NotePath::existing(".md"), Err(PathError::NotANote));
        assert_eq!(NotePath::existing("ü"), Err(PathError::NotANote));
        assert!(NotePath::existing("A.MD").is_ok());
    }

    #[test]
    fn new_names_work_everywhere() {
        let ok = new(" Spiele/Idee 1.5 ").unwrap();
        assert_eq!(ok.as_str(), "Spiele/Idee 1.5.md");
        assert_eq!((ok.title(), ok.folder()), ("Idee 1.5", "Spiele"));
        assert_eq!(new("Plan.md").unwrap().as_str(), "Plan.md");

        assert_eq!(new("  "), Err(PathError::Empty));
        assert_eq!(new("a?"), Err(PathError::BadCharacter('?')));
        assert_eq!(new("C:a"), Err(PathError::BadCharacter(':')));
        assert_eq!(new("a#b"), Err(PathError::BadCharacter('#')));
        assert_eq!(new(".git/a"), Err(PathError::DotOrSpace));
        assert_eq!(new("a./b"), Err(PathError::DotOrSpace));
        assert_eq!(new(&"x".repeat(201)), Err(PathError::TooLong));
        for bad in ["con", "NUL.txt", "a/Com1", "lpt9.md"] {
            assert!(matches!(new(bad), Err(PathError::Reserved(_))), "{bad}");
        }
        assert!(new("Console").is_ok());
        assert!(new("COM10").is_ok());
    }

    #[test]
    fn copies_keep_the_folder() {
        let p = NotePath::existing("Ordner/Büro.md").unwrap();
        assert_eq!(p.copy(1).as_str(), "Ordner/Büro (copy).md");
        assert_eq!(p.copy(2).as_str(), "Ordner/Büro (copy 2).md");
    }
}
