//! Notes kept at the top of the list, and the colours of folders. Known to this computer only, as on the tablet:
//! nothing of it goes into a note.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use crate::pen_case::{color_of, hex};

/// Pinned notes and colours of folders, by their paths inside the vault.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Marks {
    pins: BTreeSet<String>,
    colors: BTreeMap<String, [u8; 3]>,
}

/// As they are remembered for the next start: one per line.
impl fmt::Display for Marks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for path in &self.pins {
            writeln!(f, "pin {path}")?;
        }
        for (path, color) in &self.colors {
            writeln!(f, "color {} {path}", hex(*color))?;
        }
        Ok(())
    }
}

/// `path` after `from`, a note or a folder with everything in it, became `to`.
fn moved(path: &str, from: &str, to: &str) -> String {
    match path.strip_prefix(from) {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("{to}{rest}"),
        _ => path.to_owned(),
    }
}

fn is_in(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// The marks of every vault, by its folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AllMarks(BTreeMap<String, Marks>);

/// As they are remembered for the next start: after each vault its marks, one per line.
impl fmt::Display for AllMarks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (vault, marks) in &self.0 {
            write!(f, "vault {vault}\n{marks}")?;
        }
        Ok(())
    }
}

impl AllMarks {
    /// What [`AllMarks::to_string`] wrote, without the lines that cannot be read.
    pub fn read(text: &str) -> Self {
        let mut all = AllMarks::default();
        let mut vault = String::new();
        for line in text.lines() {
            if let Some(path) = line.strip_prefix("vault ") {
                path.clone_into(&mut vault);
            } else if !vault.is_empty() {
                all.0.entry(vault.clone()).or_default().read_line(line);
            }
        }
        all
    }

    /// Those of this vault.
    pub fn of(&self, vault: &Path) -> Marks {
        let marks = self.0.get(vault.to_string_lossy().as_ref());
        marks.cloned().unwrap_or_default()
    }

    /// Keeps `marks` for this vault.
    pub fn keep(&mut self, vault: &Path, marks: Marks) {
        let vault = vault.to_string_lossy().into_owned();
        if marks == Marks::default() {
            self.0.remove(&vault);
        } else {
            self.0.insert(vault, marks);
        }
    }
}

impl Marks {
    fn read_line(&mut self, line: &str) {
        if let Some(path) = line.strip_prefix("pin ") {
            self.pins.insert(path.to_owned());
        } else if let Some((color, path)) =
            line.strip_prefix("color ").and_then(|l| l.split_once(' '))
        {
            if let Some(color) = color_of(color) {
                self.colors.insert(path.to_owned(), color);
            }
        }
    }

    /// Whether the note is kept at the top.
    pub fn is_pinned(&self, note: &str) -> bool {
        self.pins.contains(note)
    }

    /// Keeps the note at the top, or no longer.
    pub fn toggle_pin(&mut self, note: &str) {
        if !self.pins.remove(note) {
            self.pins.insert(note.to_owned());
        }
    }

    /// The folder's colour; `None` = the usual one.
    pub fn color(&self, folder: &str) -> Option<[u8; 3]> {
        self.colors.get(folder).copied()
    }

    /// Gives the folder a colour, or takes it away.
    pub fn set_color(&mut self, folder: &str, color: Option<[u8; 3]>) {
        match color {
            Some(color) => self.colors.insert(folder.to_owned(), color),
            None => self.colors.remove(folder),
        };
    }

    /// The note or folder is a new one: marks of something deleted that had its name are not its.
    pub fn created(&mut self, path: &str) {
        self.pins.retain(|pin| !is_in(pin, path));
        self.colors.retain(|folder, _| !is_in(folder, path));
    }

    /// The note or folder `from` is now called `to`. Marks of something deleted that had this name are not its.
    pub fn renamed(&mut self, from: &str, to: &str) {
        if from == to {
            return;
        }
        self.created(to);
        let pins = std::mem::take(&mut self.pins).into_iter();
        self.pins = pins.map(|path| moved(&path, from, to)).collect();
        let colors = std::mem::take(&mut self.colors).into_iter();
        let colors = colors.map(|(path, color)| (moved(&path, from, to), color));
        self.colors = colors.collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_remembered_and_follow_their_notes() {
        let mut marks = Marks::default();
        marks.toggle_pin("Schule/Mathe 1.md");
        marks.toggle_pin("Schulen.md");
        marks.set_color("Schule", Some([1, 2, 255]));
        let mut all = AllMarks::default();
        let (here, there) = (Path::new("/Meine Notizen"), Path::new("/b"));
        all.keep(here, marks.clone());
        assert_eq!(AllMarks::read(&all.to_string()), all);
        assert_eq!(
            (all.of(here), all.of(there)),
            (marks.clone(), Marks::default())
        );
        let broken = AllMarks::read("pin x\nvault /b\npin\ncolor red A\ncolor\n\0");
        assert_eq!(broken.of(there), Marks::default());

        marks.renamed("Schule", "Uni/Alt");
        assert!(marks.is_pinned("Uni/Alt/Mathe 1.md") && marks.is_pinned("Schulen.md"));
        assert_eq!(marks.color("Uni/Alt"), Some([1, 2, 255]));
        assert_eq!(marks.color("Schule"), None);
        let old = marks.clone();
        marks.renamed("Uni", "Uni");
        assert_eq!(marks, old, "OK without another name");
        // `Schulen.md` was deleted, and another note gets its name.
        marks.renamed("x.md", "Schulen.md");
        assert!(!marks.is_pinned("Schulen.md"));
        marks.toggle_pin("Uni/Alt/Mathe 1.md");
        marks.set_color("Uni/Alt", None);
        all.keep(here, marks);
        assert_eq!(all, AllMarks::default());
    }
}
