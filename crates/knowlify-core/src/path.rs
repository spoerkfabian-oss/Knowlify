//! Names of notes inside the vault.

use std::fmt;

use crate::text::fold_name;

/// Longest name of one file or folder in bytes; leaves room for ` (copy 99)` and the temp file.
const MAX_PART: usize = 200;

/// A note's place inside the vault: relative, parts separated by `/`, ending in `.md`.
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
    /// Not a Markdown file.
    #[error("Only files ending in .md are notes.")]
    NotMarkdown,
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

/// Whether `name` ends in `.md` (any case) and has something before it.
pub(crate) fn is_markdown(name: &str) -> bool {
    name.len() > 3
        && name
            .get(name.len() - 3..)
            .is_some_and(|end| end.eq_ignore_ascii_case(".md"))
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
        if !is_markdown(&path) {
            return Err(PathError::NotMarkdown);
        }
        Ok(NotePath(path))
    }

    /// The path for a new note called `name` (may contain `/` for folders; `.md` is added).
    /// Only accepts names that work on Windows and Linux and in `[[links]]`.
    pub fn for_new(name: &str) -> Result<Self, PathError> {
        let name = name.trim();
        let name = if is_markdown(name) {
            &name[..name.len() - 3]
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
        Ok(NotePath(format!("{name}.md")))
    }

    /// The path with `/` between folders.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The file name without `.md`.
    pub fn title(&self) -> &str {
        let name = self.0.rsplit('/').next().unwrap_or(&self.0);
        &name[..name.len() - 3]
    }

    /// The folder inside the vault, empty for the vault folder itself.
    pub fn folder(&self) -> &str {
        self.0.rsplit_once('/').map_or("", |(folder, _)| folder)
    }

    /// Equal for two paths that Windows would treat as the same file.
    pub fn key(&self) -> String {
        fold_name(&self.0)
    }

    /// The name for copy number `n` (from 1): `Plan (copy).md`, `Plan (copy 2).md`, …
    pub fn copy(&self, n: u32) -> Self {
        let stem = &self.0[..self.0.len() - 3];
        NotePath(if n <= 1 {
            format!("{stem} (copy).md")
        } else {
            format!("{stem} (copy {n}).md")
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

    #[test]
    fn paths_never_leave_the_vault() {
        for bad in ["../a.md", "a/../../b.md", "/etc/a.md", "a//b.md", "./a.md"] {
            assert_eq!(NotePath::existing(bad), Err(PathError::Outside), "{bad}");
            assert_eq!(NotePath::for_new(bad), Err(PathError::Outside), "{bad}");
        }
        #[cfg(windows)]
        for bad in ["C:\\a.md", "..\\a.md", "C:a.md", "a.md:stream.md"] {
            assert_eq!(NotePath::existing(bad), Err(PathError::Outside), "{bad}");
        }
    }

    #[test]
    fn only_markdown_files_are_notes() {
        assert_eq!(NotePath::existing("a.txt"), Err(PathError::NotMarkdown));
        assert_eq!(NotePath::existing(".md"), Err(PathError::NotMarkdown));
        assert_eq!(NotePath::existing("ü"), Err(PathError::NotMarkdown));
        assert!(NotePath::existing("A.MD").is_ok());
    }

    #[test]
    fn new_names_work_everywhere() {
        let ok = NotePath::for_new(" Spiele/Idee 1.5 ").unwrap();
        assert_eq!(ok.as_str(), "Spiele/Idee 1.5.md");
        assert_eq!((ok.title(), ok.folder()), ("Idee 1.5", "Spiele"));
        assert_eq!(NotePath::for_new("Plan.md").unwrap().as_str(), "Plan.md");

        assert_eq!(NotePath::for_new("  "), Err(PathError::Empty));
        assert_eq!(NotePath::for_new("a?"), Err(PathError::BadCharacter('?')));
        assert_eq!(NotePath::for_new("C:a"), Err(PathError::BadCharacter(':')));
        assert_eq!(NotePath::for_new("a#b"), Err(PathError::BadCharacter('#')));
        assert_eq!(NotePath::for_new(".git/a"), Err(PathError::DotOrSpace));
        assert_eq!(NotePath::for_new("a./b"), Err(PathError::DotOrSpace));
        assert_eq!(NotePath::for_new(&"x".repeat(201)), Err(PathError::TooLong));
        for bad in ["con", "NUL.txt", "a/Com1", "lpt9.md"] {
            assert!(
                matches!(NotePath::for_new(bad), Err(PathError::Reserved(_))),
                "{bad}"
            );
        }
        assert!(NotePath::for_new("Console").is_ok());
        assert!(NotePath::for_new("COM10").is_ok());
    }

    #[test]
    fn copies_and_keys() {
        let p = NotePath::existing("Ordner/Büro.md").unwrap();
        assert_eq!(p.copy(1).as_str(), "Ordner/Büro (copy).md");
        assert_eq!(p.copy(2).as_str(), "Ordner/Büro (copy 2).md");
        assert_eq!(
            p.key(),
            NotePath::existing("ordner/BU\u{308}RO.md").unwrap().key()
        );
    }
}
