//! Names of notes inside the vault.

use std::fmt;

/// Longest name of one file or folder in bytes; leaves room for ` (copy 99)` and the temp file.
const MAX_PART: usize = 200;

/// What kind of note a file is, told by its ending.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteKind {
    /// Markdown text, `.md`.
    Text,
    /// Handwriting, `.knowlify` (see [`crate::ink`]).
    Pen,
}

impl NoteKind {
    /// The kind of the file `name`; any case, and something must stand before the ending.
    pub(crate) fn of(name: &str) -> Option<Self> {
        [NoteKind::Text, NoteKind::Pen]
            .into_iter()
            .find(|kind| kind.stem(name).is_some_and(|stem| !stem.ends_with('/')))
    }

    fn ending(self) -> &'static str {
        match self {
            NoteKind::Text => ".md",
            NoteKind::Pen => ".knowlify",
        }
    }

    /// `name` without the ending of this kind.
    fn stem(self, name: &str) -> Option<&str> {
        let (stem, end) = name.split_at_checked(name.len().checked_sub(self.ending().len())?)?;
        (!stem.is_empty() && end.eq_ignore_ascii_case(self.ending())).then_some(stem)
    }
}

/// A note's place inside the vault: relative, parts separated by `/`, ending in `.md` or
/// `.knowlify`.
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
    #[error("Only files ending in .md or .knowlify are notes.")]
    NoNote,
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

/// Whether Windows refuses `c` in names.
fn is_bad(c: char) -> bool {
    c.is_control() || "<>:\"\\|?*".contains(c)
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
            return Err(PathError::NoNote);
        }
        Ok(NotePath(path))
    }

    /// The path for a new note called `name` (may contain `/` for folders; the ending is added).
    /// Only accepts names that work on Windows, Linux and Android and in `[[links]]`.
    pub fn for_new(name: &str, kind: NoteKind) -> Result<Self, PathError> {
        let name = name.trim();
        let name = kind.stem(name).unwrap_or(name);
        if name.is_empty() {
            return Err(PathError::Empty);
        }
        for part in name.split('/') {
            if part.is_empty() || part == "." || part == ".." {
                return Err(PathError::Outside);
            }
            if let Some(c) = part.chars().find(|c| is_bad(*c) || "#^[]".contains(*c)) {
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

    /// The path for a note called `name` in `folder` (empty = the vault itself), which is there already
    /// and may have a name that new folders may not have.
    pub fn new_in(folder: &str, name: &str, kind: NoteKind) -> Result<Self, PathError> {
        if name.contains('/') {
            return Err(PathError::BadCharacter('/'));
        }
        let name = NotePath::for_new(name, kind)?;
        if folder.is_empty() {
            return Ok(name);
        }
        NotePath::existing(&format!("{folder}/{name}"))
    }

    /// The path with `/` between folders.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether Windows can have a file with exactly this path. It would take `NUL.md` for a device, where
    /// everything written is lost, and leave out a dot at the end of a folder's name.
    pub fn works_on_windows(&self) -> bool {
        let works = |part: &str| {
            !is_reserved(part) && !part.ends_with(['.', ' ']) && !part.contains(is_bad)
        };
        self.0.split('/').all(works)
    }

    /// The same name in `folder` (empty = the vault itself), which is there already.
    pub fn in_folder(&self, folder: &str) -> Result<Self, PathError> {
        let name = self.0.rsplit('/').next().unwrap_or(&self.0);
        if folder.is_empty() {
            return NotePath::existing(name);
        }
        NotePath::existing(&format!("{folder}/{name}"))
    }

    /// Text or handwriting.
    pub fn kind(&self) -> NoteKind {
        NoteKind::of(&self.0).unwrap_or(NoteKind::Text)
    }

    /// The path without its ending.
    pub fn stem(&self) -> &str {
        self.kind().stem(&self.0).unwrap_or(&self.0)
    }

    /// The file name without its ending.
    pub fn title(&self) -> &str {
        self.stem().rsplit('/').next().unwrap_or_default()
    }

    /// The folder inside the vault, empty for the vault folder itself.
    pub fn folder(&self) -> &str {
        self.0.rsplit_once('/').map_or("", |(folder, _)| folder)
    }

    /// The name for copy number `n` (from 1): `Plan (copy).md`, `Plan (copy 2).md`, …
    pub fn copy(&self, n: u32) -> Self {
        let (stem, end) = (self.stem(), self.kind().ending());
        NotePath(if n <= 1 {
            format!("{stem} (copy){end}")
        } else {
            format!("{stem} (copy {n}){end}")
        })
    }
}

/// A folder inside the vault, never the vault itself; parts separated by `/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderPath(String);

impl FolderPath {
    /// The folder `name`, with the same rules as for a new note.
    pub fn new(name: &str) -> Result<Self, PathError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(PathError::Empty);
        }
        let note = NotePath::for_new(&format!("{name}/x"), NoteKind::Text)?;
        Ok(FolderPath(note.folder().to_owned()))
    }

    /// The folder `name` in `outer` (empty = the vault itself), which is there already.
    pub fn new_in(outer: &str, name: &str) -> Result<Self, PathError> {
        if name.contains('/') {
            return Err(PathError::BadCharacter('/'));
        }
        let name = FolderPath::new(name)?;
        if outer.is_empty() {
            return Ok(name);
        }
        FolderPath::existing(&format!("{outer}/{name}"))
    }

    /// A folder that is there already, whatever it is called.
    pub fn existing(name: &str) -> Result<Self, PathError> {
        let note = NotePath::existing(&format!("{name}/x.md"))?;
        Ok(FolderPath(note.folder().to_owned()))
    }

    /// The path with `/` between folders.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether this is somewhere below `other`.
    pub fn is_inside(&self, other: &FolderPath) -> bool {
        let rest = self.0.strip_prefix(&other.0);
        rest.is_some_and(|rest| rest.starts_with('/'))
    }
}

impl fmt::Display for FolderPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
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

    fn text(name: &str) -> Result<NotePath, PathError> {
        NotePath::for_new(name, NoteKind::Text)
    }

    #[test]
    fn paths_never_leave_the_vault() {
        for bad in ["../a.md", "a/../../b.md", "/etc/a.md", "a//b.md", "./a.md"] {
            assert_eq!(NotePath::existing(bad), Err(PathError::Outside), "{bad}");
            assert_eq!(text(bad), Err(PathError::Outside), "{bad}");
        }
        #[cfg(windows)]
        for bad in ["C:\\a.md", "..\\a.md", "C:a.md", "a.md:stream.md"] {
            assert_eq!(NotePath::existing(bad), Err(PathError::Outside), "{bad}");
        }
    }

    #[test]
    fn names_that_windows_cannot_have_are_known() {
        for good in ["a.md", "F/Nul and void.md", "ü/.a b.knowlify"] {
            assert!(
                NotePath::existing(good).unwrap().works_on_windows(),
                "{good}"
            );
        }
        #[cfg(not(windows))]
        for bad in [
            "NUL.md", "con/a.md", "F./a.md", "F /a.md", "a:b.md", "a?.md",
        ] {
            assert!(
                !NotePath::existing(bad).unwrap().works_on_windows(),
                "{bad}"
            );
        }
    }

    #[test]
    fn only_text_and_pen_files_are_notes() {
        assert_eq!(NotePath::existing("a.txt"), Err(PathError::NoNote));
        assert_eq!(NotePath::existing(".md"), Err(PathError::NoNote));
        assert_eq!(NotePath::existing("ü"), Err(PathError::NoNote));
        assert_eq!(NotePath::existing("a/.knowlify"), Err(PathError::NoNote));
        assert_eq!(NotePath::existing("A.MD").unwrap().kind(), NoteKind::Text);
        let pen = NotePath::existing("Ordner/Skizze.Knowlify").unwrap();
        assert_eq!((pen.kind(), pen.title()), (NoteKind::Pen, "Skizze"));
        assert_eq!(pen.copy(2).as_str(), "Ordner/Skizze (copy 2).knowlify");
        let new = NotePath::for_new("Skizze.knowlify", NoteKind::Pen).unwrap();
        assert_eq!(new.as_str(), "Skizze.knowlify");
    }

    #[test]
    fn new_names_work_everywhere() {
        let ok = text(" Spiele/Idee 1.5 ").unwrap();
        assert_eq!(ok.as_str(), "Spiele/Idee 1.5.md");
        assert_eq!((ok.title(), ok.folder()), ("Idee 1.5", "Spiele"));
        assert_eq!(text("Plan.md").unwrap().as_str(), "Plan.md");

        assert_eq!(text("  "), Err(PathError::Empty));
        assert_eq!(text("a?"), Err(PathError::BadCharacter('?')));
        assert_eq!(text("C:a"), Err(PathError::BadCharacter(':')));
        assert_eq!(text("a#b"), Err(PathError::BadCharacter('#')));
        assert_eq!(text(".git/a"), Err(PathError::DotOrSpace));
        assert_eq!(text("a./b"), Err(PathError::DotOrSpace));
        assert_eq!(text(&"x".repeat(201)), Err(PathError::TooLong));
        for bad in ["con", "NUL.txt", "a/Com1", "lpt9.md"] {
            assert!(matches!(text(bad), Err(PathError::Reserved(_))), "{bad}");
        }
        assert!(text("Console").is_ok());
        assert!(text("COM10").is_ok());
    }

    #[test]
    fn folder_names_follow_the_same_rules() {
        assert_eq!(FolderPath::new(" a/b.md ").unwrap().as_str(), "a/b.md");
        assert_eq!(FolderPath::new(""), Err(PathError::Empty));
        for bad in ["..", "a/../..", "/a", "a/"] {
            assert_eq!(FolderPath::new(bad), Err(PathError::Outside), "{bad}");
            assert_eq!(FolderPath::existing(bad), Err(PathError::Outside), "{bad}");
        }
        assert!(FolderPath::new(".bin").is_err());
        assert!(FolderPath::existing("a#b").is_ok());
        let inner = FolderPath::new_in("C# notes", " x ").unwrap();
        assert_eq!(inner.as_str(), "C# notes/x");
        let inner = NotePath::new_in("C# notes", "x", NoteKind::Pen).unwrap();
        assert_eq!(inner.as_str(), "C# notes/x.knowlify");
        for (outer, name) in [("a", "b/c"), ("a", ".."), ("..", "a"), ("", "a#"), ("", "")] {
            assert!(FolderPath::new_in(outer, name).is_err(), "{outer} {name}");
            assert!(NotePath::new_in(outer, name, NoteKind::Pen).is_err());
        }
        let (a, ab) = (
            FolderPath::new("a").unwrap(),
            FolderPath::new("ab").unwrap(),
        );
        assert!(!ab.is_inside(&a) && !a.is_inside(&a));
        assert!(FolderPath::new("a/b").unwrap().is_inside(&a));
    }

    #[test]
    fn copies_keep_the_folder() {
        let p = NotePath::existing("Ordner/Büro.md").unwrap();
        assert_eq!(p.copy(1).as_str(), "Ordner/Büro (copy).md");
        assert_eq!(p.copy(2).as_str(), "Ordner/Büro (copy 2).md");
    }
}
