//! One open note: its text, undo and redo, and what is saved on disk.

use std::sync::Arc;

const BOM: &[u8] = b"\xef\xbb\xbf";

/// Typing without a pause this long (in seconds) is undone in one step.
const GROUP_PAUSE: f64 = 1.0;

/// Undo history beyond this many bytes of text is forgotten, oldest first.
const MAX_HISTORY: usize = 16 * 1024 * 1024;

/// The file is not UTF-8 text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("This file is not UTF-8 text, so Knowlify does not open it (editing could damage it).")]
pub struct DecodeError;

/// The text of a note file, as it is searched and edited: no BOM, lines end with `\n`.
pub fn decode(bytes: &[u8]) -> Result<String, DecodeError> {
    let bytes = bytes.strip_prefix(BOM).unwrap_or(bytes);
    let text = std::str::from_utf8(bytes).map_err(|_| DecodeError)?;
    Ok(text.replace("\r\n", "\n"))
}

/// One change: at byte `at`, `removed` was replaced by `inserted`.
#[derive(Debug)]
struct Splice {
    at: usize,
    removed: String,
    inserted: String,
}

impl Splice {
    fn size(&self) -> usize {
        self.removed.len() + self.inserted.len()
    }
}

/// An open note.
#[derive(Debug)]
pub struct Document {
    text: String,
    /// The file as it was read or last written.
    base: Arc<[u8]>,
    /// `base`, decoded.
    base_text: String,
    dirty: bool,
    /// Another number after every change of the text.
    state: u64,
    undo: Vec<Splice>,
    redo: Vec<Splice>,
    undo_size: usize,
    /// When the last edit happened, if the next one may join it.
    group: Option<f64>,
}

/// Length of the common start of `a` and `b`, on a character boundary.
fn common_start(a: &str, b: &str) -> usize {
    let mut n = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    while !a.is_char_boundary(n) || !b.is_char_boundary(n) {
        n -= 1;
    }
    n
}

/// Length of the common end of `a` and `b`, on a character boundary.
fn common_end(a: &str, b: &str) -> usize {
    let mut n = a
        .bytes()
        .rev()
        .zip(b.bytes().rev())
        .take_while(|(x, y)| x == y)
        .count();
    while !a.is_char_boundary(a.len() - n) || !b.is_char_boundary(b.len() - n) {
        n -= 1;
    }
    n
}

impl Document {
    /// Opens the file content `bytes`.
    pub fn from_bytes(bytes: Arc<[u8]>) -> Result<Self, DecodeError> {
        let text = decode(&bytes)?;
        Ok(Document {
            base_text: text.clone(),
            text,
            base: bytes,
            dirty: false,
            state: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            undo_size: 0,
            group: None,
        })
    }

    /// The text; lines end with `\n`.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Another number after every change of the text.
    pub fn state(&self) -> u64 {
        self.state
    }

    /// Whether the text differs from the file.
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// The file content this note is based on.
    pub fn base(&self) -> &Arc<[u8]> {
        &self.base
    }

    /// Whether there is something to undo.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether there is something to redo.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Replaces the text by `new` at the time `now` (seconds). Quick typing or deleting in one
    /// place becomes one undo step.
    pub fn edit(&mut self, new: &str, now: f64) {
        let mut change = self.difference(new);
        // Pasted text may bring Windows line endings and a BOM. Only the new part is cleaned; the
        // rest of the file is not ours to change.
        if change.at == 0 {
            let clean = change.inserted.trim_start_matches('\u{feff}');
            change.inserted = clean.to_owned();
        }
        change.inserted = change.inserted.replace("\r\n", "\n");
        let after = change.at + change.removed.len();
        if change.inserted.ends_with('\r') && self.text[after..].starts_with('\n') {
            change.inserted.pop();
        }
        self.apply(change, now);
    }

    /// What turns the text into `new`.
    fn difference(&self, new: &str) -> Splice {
        let at = common_start(&self.text, new);
        let end = common_end(&self.text[at..], &new[at..]);
        Splice {
            at,
            removed: self.text[at..self.text.len() - end].to_owned(),
            inserted: new[at..new.len() - end].to_owned(),
        }
    }

    /// Carries out a new change and remembers it for undo.
    fn apply(&mut self, change: Splice, now: f64) {
        if change.removed == change.inserted {
            return;
        }
        self.text.replace_range(
            change.at..change.at + change.removed.len(),
            &change.inserted,
        );
        self.state += 1;
        self.redo.clear();
        let quick = self.group.is_some_and(|t| now - t < GROUP_PAUSE);
        self.group = Some(now);
        self.undo_size += change.size();
        match self.undo.last_mut() {
            // Typing on.
            Some(last)
                if quick
                    && change.removed.is_empty()
                    && change.at == last.at + last.inserted.len() =>
            {
                last.inserted.push_str(&change.inserted);
            }
            // Backspace after backspace.
            Some(last)
                if quick
                    && change.inserted.is_empty()
                    && last.inserted.is_empty()
                    && change.at + change.removed.len() == last.at =>
            {
                last.at = change.at;
                last.removed.insert_str(0, &change.removed);
            }
            _ => self.undo.push(change),
        }
        while self.undo_size > MAX_HISTORY && self.undo.len() > 1 {
            self.undo_size -= self.undo.remove(0).size();
        }
        self.update_dirty();
    }

    /// Takes back the last step. Returns where the cursor belongs (in characters).
    pub fn undo(&mut self) -> Option<usize> {
        let step = self.undo.pop()?;
        self.undo_size -= step.size();
        let cursor = self.replace(step.at, step.inserted.len(), &step.removed);
        self.redo.push(step);
        Some(cursor)
    }

    /// Does the last undone step again. Returns where the cursor belongs (in characters).
    pub fn redo(&mut self) -> Option<usize> {
        let step = self.redo.pop()?;
        self.undo_size += step.size();
        let cursor = self.replace(step.at, step.removed.len(), &step.inserted);
        self.undo.push(step);
        Some(cursor)
    }

    fn replace(&mut self, at: usize, len: usize, with: &str) -> usize {
        self.text.replace_range(at..at + len, with);
        self.state += 1;
        self.group = None;
        self.update_dirty();
        self.text[..at + with.len()].chars().count()
    }

    fn update_dirty(&mut self) {
        self.dirty = self.text != self.base_text;
    }

    /// The file content for the current text. Keeps the BOM and the line endings of all lines
    /// that did not change; changed lines get the file's usual ending. [`decode`] always gives
    /// back exactly the current text.
    pub fn to_bytes(&self) -> Vec<u8> {
        if !self.dirty {
            return self.base.to_vec();
        }
        let raw = self.base.strip_prefix(BOM).unwrap_or(&self.base);
        // Without a BOM, `decode` would take this character for one.
        let has_bom = raw.len() < self.base.len() || self.text.starts_with('\u{feff}');
        // For every line of the base: does it end with \r\n?
        let crlf: Vec<bool> = raw
            .iter()
            .enumerate()
            .filter(|(_, b)| **b == b'\n')
            .map(|(i, _)| i > 0 && raw[i - 1] == b'\r')
            .collect();
        let usual = crlf.iter().filter(|c| **c).count() * 2 > crlf.len();

        let start = common_start(&self.base_text, &self.text);
        let end = common_end(&self.base_text[start..], &self.text[start..]);
        let breaks = |s: &str| s.bytes().filter(|b| *b == b'\n').count();
        let same_start = breaks(&self.text[..start]);
        let same_end = breaks(&self.text[self.text.len() - end..]);
        let total = breaks(&self.text);

        let mut out = Vec::with_capacity(self.text.len() + total + BOM.len());
        if has_bom {
            out.extend_from_slice(BOM);
        }
        let mut after_cr = false;
        for (i, line) in self.text.split('\n').enumerate() {
            if i > 0 {
                let n = i - 1; // the line break before this line
                let with_cr = if n < same_start {
                    crlf[n]
                } else if n >= total - same_end {
                    crlf[crlf.len() - (total - n)]
                } else {
                    usual
                };
                // `decode` would swallow a lone \r at the end of the line otherwise.
                let with_cr = with_cr || after_cr;
                out.extend_from_slice(if with_cr { b"\r\n" } else { b"\n" });
            }
            after_cr = line.ends_with('\r');
            out.extend_from_slice(line.as_bytes());
        }
        out
    }

    /// The file now contains `bytes`; the text stays. It is still unsaved if it differs.
    pub fn set_base(&mut self, bytes: Arc<[u8]>) -> Result<(), DecodeError> {
        self.base_text = decode(&bytes)?;
        self.base = bytes;
        self.update_dirty();
        Ok(())
    }

    /// Shows the file content `bytes` instead of the current text. Can be undone.
    pub fn take_disk_version(&mut self, bytes: Arc<[u8]>) -> Result<(), DecodeError> {
        let text = decode(&bytes)?;
        self.group = None;
        self.apply(self.difference(&text), 0.0);
        self.group = None;
        self.set_base(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(bytes: &[u8]) -> Document {
        Document::from_bytes(bytes.into()).unwrap()
    }

    #[test]
    fn unchanged_files_stay_identical() {
        for file in [
            "",
            "a\nb\n",
            "a\r\nb\r\n",
            "a\r\nb\nc",
            "\u{feff}a\r\n",
            "a\rb",
        ] {
            let mut d = doc(file.as_bytes());
            assert_eq!(d.to_bytes(), file.as_bytes());
            // Also after typing and deleting something.
            let before = d.text().to_owned();
            d.edit(&format!("{before}x"), 0.0);
            assert!(d.is_dirty());
            d.edit(&before, 5.0);
            assert!(!d.is_dirty());
            assert_eq!(d.to_bytes(), file.as_bytes());
        }
    }

    #[test]
    fn line_endings_and_bom_survive_an_edit() {
        let mut d = doc("\u{feff}a\r\nb\r\n".as_bytes());
        d.edit("a\nnew\nb\n", 0.0);
        assert_eq!(d.to_bytes(), "\u{feff}a\r\nnew\r\nb\r\n".as_bytes());

        let mut mixed = doc(b"1\n2\r\n3\r\n4\n5\r\n");
        mixed.edit("1\n2\nX\nY\n4\n5\n", 0.0);
        assert_eq!(mixed.to_bytes(), b"1\n2\r\nX\r\nY\r\n4\n5\r\n");

        let mut shorter = doc(b"a\r\nb\nc\r\n");
        shorter.edit("a\nc\n", 0.0);
        assert_eq!(decode(&shorter.to_bytes()).unwrap(), "a\nc\n");
        shorter.edit("", 5.0);
        assert_eq!(shorter.to_bytes(), b"");
    }

    #[test]
    fn repeated_lines_do_not_confuse_the_endings() {
        let mut d = doc(b"\n\n\n");
        d.edit("\n\n", 0.0);
        assert_eq!(d.to_bytes(), b"\n\n");
        d.edit("\n\n\n\n\n", 0.0);
        assert_eq!(d.to_bytes(), b"\n\n\n\n\n");
    }

    #[test]
    fn typing_is_undone_in_groups() {
        let mut d = doc("ö".as_bytes());
        d.edit("öa", 0.0);
        d.edit("öab", 0.5);
        d.edit("öabc", 5.0);
        assert_eq!(d.undo(), Some(3));
        assert_eq!(d.text(), "öab");
        assert_eq!(d.undo(), Some(1));
        assert_eq!(d.text(), "ö");
        assert!(!d.is_dirty() && !d.can_undo());
        assert_eq!(d.undo(), None);
        assert_eq!(d.redo(), Some(3));
        assert_eq!(d.redo(), Some(4));
        assert_eq!(d.text(), "öabc");
        assert!(!d.can_redo());
        d.undo();
        d.edit("öabX", 9.0);
        assert!(!d.can_redo());
    }

    #[test]
    fn backspaces_are_undone_together() {
        let mut d = doc(b"abcd");
        d.edit("abc", 0.0);
        d.edit("ab", 0.1);
        d.undo();
        assert_eq!(d.text(), "abcd");
    }

    #[test]
    fn umlauts_sharing_a_byte_are_split_correctly() {
        // ä and ö share their first byte; é and ĩ share their last.
        let mut d = doc("ä é".as_bytes());
        d.edit("ö ĩ", 0.0);
        d.undo();
        assert_eq!(d.text(), "ä é");
    }

    #[test]
    fn text_typed_during_a_save_stays_unsaved() {
        let mut d = doc(b"a");
        d.edit("ab", 0.0);
        let written: Arc<[u8]> = d.to_bytes().into();
        d.edit("abc", 0.1);
        d.set_base(written.clone()).unwrap();
        assert!(d.is_dirty());
        d.edit("ab", 0.2);
        assert!(!d.is_dirty());
        assert_eq!(d.base(), &written);
    }

    #[test]
    fn pasted_windows_text_can_be_saved() {
        let mut d = doc(b"a\n");
        d.edit("\u{feff}a\nb\r\nc\r\n", 0.0);
        assert_eq!(d.text(), "a\nb\nc\n");
        d.set_base(d.to_bytes().into()).unwrap();
        assert!(!d.is_dirty());
    }

    #[test]
    fn odd_line_endings_are_left_alone() {
        let odd = b"a\r\r\nb\r\r\nc";
        let mut d = doc(b"x");
        d.take_disk_version(odd[..].into()).unwrap();
        assert!(!d.is_dirty());
        let mut text = d.text().to_owned();
        text.push('!');
        d.edit(&text, 0.0);
        assert_eq!(d.to_bytes(), b"a\r\r\nb\r\r\nc!");
        let mut bom = doc(b"x");
        bom.take_disk_version("\u{feff}\u{feff}a".as_bytes().into())
            .unwrap();
        assert!(!bom.is_dirty());
    }

    #[test]
    fn a_saved_text_always_counts_as_saved() {
        // Before the edit, after it. Each leaves \r or a BOM where `decode` treats it specially.
        for (before, after) in [
            ("a\rb\n", "a\r\n"),
            ("a\r", "a\r\nb"),
            ("x\u{feff}a", "\u{feff}a"),
            ("\n", "a\r\n"),
        ] {
            let mut d = doc(before.as_bytes());
            d.edit(after, 0.0);
            assert_eq!(decode(&d.to_bytes()).unwrap(), d.text(), "{before:?}");
            d.set_base(d.to_bytes().into()).unwrap();
            assert!(!d.is_dirty(), "{before:?}");
        }
    }

    #[test]
    fn taking_the_disk_version_can_be_undone() {
        let mut d = doc(b"mine");
        d.edit("mine!", 0.0);
        d.take_disk_version(b"theirs"[..].into()).unwrap();
        assert_eq!((d.text(), d.is_dirty()), ("theirs", false));
        d.undo();
        assert_eq!((d.text(), d.is_dirty()), ("mine!", true));
        assert_eq!(d.take_disk_version([0xff][..].into()), Err(DecodeError));
        assert_eq!(d.text(), "mine!");
    }

    #[test]
    fn other_encodings_are_refused() {
        assert!(Document::from_bytes([0xff, 0xfe, b'a', 0][..].into()).is_err());
        assert!(Document::from_bytes([b'B', 0xfc, b'r'][..].into()).is_err());
    }
}
