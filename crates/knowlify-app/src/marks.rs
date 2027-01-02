//! Notes kept at the top of the list, and the colours of folders. Known to this computer only, as on the tablet:
//! nothing of it goes into a note.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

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

impl Marks {
    /// What [`Marks::to_string`] wrote, without the lines that cannot be read.
    pub fn read(text: &str) -> Self {
        let mut marks = Marks::default();
        for line in text.lines() {
            if let Some(path) = line.strip_prefix("pin ") {
                marks.pins.insert(path.to_owned());
            } else if let Some((color, path)) =
                line.strip_prefix("color ").and_then(|l| l.split_once(' '))
            {
                if let Some(color) = color_of(color) {
                    marks.colors.insert(path.to_owned(), color);
                }
            }
        }
        marks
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

    /// The note or folder `from` is now called `to`.
    pub fn renamed(&mut self, from: &str, to: &str) {
        let pins = std::mem::take(&mut self.pins).into_iter();
        self.pins = pins.map(|path| moved(&path, from, to)).collect();
        let colors = std::mem::take(&mut self.colors).into_iter();
        let colors = colors.map(|(path, color)| (moved(&path, from, to), color));
        self.colors = colors.collect();
    }

    /// The note or folder is gone, with everything in it.
    pub fn deleted(&mut self, path: &str) {
        self.pins.retain(|pin| !is_in(pin, path));
        self.colors.retain(|folder, _| !is_in(folder, path));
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
        assert_eq!(Marks::read(&marks.to_string()), marks);
        assert_eq!(Marks::read("pin\ncolor red A\ncolor\n\0"), Marks::default());

        marks.renamed("Schule", "Uni/Alt");
        assert!(marks.is_pinned("Uni/Alt/Mathe 1.md") && marks.is_pinned("Schulen.md"));
        assert_eq!(marks.color("Uni/Alt"), Some([1, 2, 255]));
        assert_eq!(marks.color("Schule"), None);
        marks.deleted("Uni");
        assert_eq!(marks.to_string(), "pin Schulen.md\n");
        marks.toggle_pin("Schulen.md");
        marks.set_color("A", None);
        assert_eq!(marks, Marks::default());
    }
}
