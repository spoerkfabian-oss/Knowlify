//! Marked text becomes a note of its own, and a link to it takes its place.

use std::ops::Range;

use super::*;

/// Longest name taken from the text, in characters.
const MAX_NAME: usize = 40;

/// Highest number tried for `Plan 7`.
const MAX_NUMBER: u32 = 99;

/// A new note whose file is being made from marked text.
#[derive(Debug)]
pub(super) struct Extract {
    from: NotePath,
    /// Where the marked text is, in bytes.
    place: Range<usize>,
    marked: String,
    name: String,
    number: u32,
    to: NotePath,
}

/// A name for a note with this text: the beginning of its first line with words.
fn name_for(text: &str) -> String {
    let words = |line: &str| {
        let line = line.trim_start_matches(|c: char| c.is_whitespace() || "#>-*+".contains(c));
        let line = ["[ ]", "[x]", "[X]"]
            .iter()
            .find_map(|b| line.strip_prefix(b));
        line.map(str::to_owned)
    };
    for line in text.lines() {
        let line = words(line).unwrap_or_else(|| line.to_owned());
        let line: String = line
            .chars()
            .map(|c| match c {
                c if c.is_alphanumeric() => c,
                '-' | '_' | ',' | '(' | ')' | '&' | '+' | '!' | '\'' => c,
                _ => ' ',
            })
            .collect();
        let mut name = String::new();
        for word in line.split_whitespace() {
            if !name.is_empty() && name.chars().count() + 1 + word.chars().count() > MAX_NAME {
                break;
            }
            if !name.is_empty() {
                name.push(' ');
            }
            name.extend(word.chars().take(MAX_NAME));
        }
        let name = name.trim_start_matches(['-', ' ']);
        if name.chars().any(char::is_alphanumeric) {
            return name.to_owned();
        }
    }
    "Note".to_owned()
}

/// From places counted in characters to places counted in bytes.
fn in_bytes(text: &str, chars: Range<usize>) -> Option<Range<usize>> {
    let mut places = text.char_indices().map(|(at, _)| at).chain([text.len()]);
    let start = places.nth(chars.start)?;
    let length = chars.end.checked_sub(chars.start)?.checked_sub(1)?;
    Some(start..places.nth(length)?)
}

impl App {
    /// Makes a note from these characters of the shown one.
    pub(super) fn extract(&mut self, chars: Range<usize>) {
        let (Some(from), Some(note)) = (self.current.clone(), self.shown()) else {
            return;
        };
        let text = note.doc.text();
        let Some(place) = in_bytes(text, chars).filter(|_| self.extract.is_none()) else {
            return;
        };
        let marked = text[place.clone()].to_owned();
        if marked.trim().is_empty() {
            return;
        }
        let name = name_for(&marked);
        self.make_extract(Extract {
            to: from.clone(),
            from,
            place,
            marked,
            name,
            number: 0,
        });
    }

    /// Asks for the file under the next name that is not in use here.
    fn make_extract(&mut self, mut extract: Extract) {
        while extract.number < MAX_NUMBER {
            extract.number += 1;
            let name = match extract.number {
                1 => extract.name.clone(),
                n => format!("{} {n}", extract.name),
            };
            let to = NotePath::new_in(extract.from.folder(), &name, NoteKind::Text);
            let to = match to {
                Ok(to) => to,
                Err(_) if extract.name != "Note" => {
                    // Such as a name that Windows keeps for itself.
                    extract.name = "Note".to_owned();
                    extract.number = 0;
                    continue;
                }
                Err(e) => {
                    self.notice = Some(e.to_string());
                    return;
                }
            };
            // A pen note of this name would be meant by the link, too.
            let is_named =
                |note: &NotePath| note.folder() == to.folder() && note.title() == to.title();
            let is_taken = self.notes.contains_key(&to)
                || self.found.iter().any(|note| is_named(&note.path))
                || self.pens.keys().any(is_named);
            if !is_taken {
                let mut text = extract.marked.trim_matches('\n').to_owned();
                text.push('\n');
                self.send(Command::Create(to.clone(), text.into_bytes().into()));
                extract.to = to;
                self.extract = Some(extract);
                return;
            }
        }
        self.notice = Some("No free name was found for the new note.".to_owned());
    }

    /// Whether the file `path` is being made from marked text.
    pub(super) fn is_extract(&self, path: &NotePath) -> bool {
        self.extract.as_ref().is_some_and(|e| e.to == *path)
    }

    /// Only now that the text is safe in its own file, the link takes its place.
    pub(super) fn take_extracted(&mut self, result: Result<Arc<[u8]>, SaveError>) {
        let Some(extract) = self.extract.take() else {
            return;
        };
        match result {
            Ok(_) => {}
            Err(SaveError::Exists) => {
                self.make_extract(extract);
                return;
            }
            Err(e) => {
                self.notice = Some(format!("The new note could not be made: {e}"));
                return;
            }
        }
        let Extract {
            from,
            place,
            marked,
            to,
            ..
        } = extract;
        let title = to.title();
        let now = self.ctx.input(|i| i.time);
        let note = self.notes.get_mut(&from);
        let Some(note) = note.filter(|n| n.doc.text().get(place.clone()) == Some(marked.as_str()))
        else {
            self.notice = Some(format!(
                "\"{title}\" was made, but the text here was changed meanwhile and stays."
            ));
            return;
        };
        // With its folder, so that it is clear which note is meant; but some old names would end the link.
        let whole = to.as_str();
        let link = match to.folder().contains(['#', '|', '[', ']', '\\', '^']) {
            true => title,
            false => whole.strip_suffix(".md").unwrap_or(whole),
        };
        // Line breaks around the marked text stay where they are.
        let inner = marked.trim_matches('\n');
        let before = marked.len() - marked.trim_start_matches('\n').len();
        let start = place.start + before;
        let mut text = note.doc.text().to_owned();
        text.replace_range(start..start + inner.len(), &format!("[[{link}]]"));
        note.doc.edit(&text, now);
        note.last_edit = now;
        if self.current.as_ref() == Some(&from) {
            let end = start + link.len() + 4;
            self.cursor = Some(text[..end].chars().count());
        }
        self.notice = Some(format!("The marked text is now the note \"{title}\"."));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_come_from_the_first_line_with_words() {
        for (text, name) in [
            ("Der Drache wohnt im Wald.", "Der Drache wohnt im Wald"),
            ("\n---\n## Ziele: [[Plan]] #a\nmehr", "Ziele Plan a"),
            ("- [x] Äpfel/Birnen", "Äpfel Birnen"),
            ("- [ ] Brot", "Brot"),
            ("...\n", "Note"),
            ("🐉", "Note"),
        ] {
            assert_eq!(name_for(text), name);
        }
        let long = "ein sehr langer Satz der nicht ganz in einen Namen passt";
        assert_eq!(name_for(long), "ein sehr langer Satz der nicht ganz in");
        assert_eq!(name_for(&"ä".repeat(99)).chars().count(), MAX_NAME);
    }

    #[test]
    fn places_are_counted_in_bytes() {
        assert_eq!(in_bytes("äbc", 0..1), Some(0..2));
        assert_eq!(in_bytes("äbc", 1..3), Some(2..4));
        assert_eq!(in_bytes("äbc", 1..1), None);
        assert_eq!(in_bytes("äbc", 2..9), None);
    }
}
