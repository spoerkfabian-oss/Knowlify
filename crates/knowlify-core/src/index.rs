//! The search index: every note's text in memory, ready to be searched.

use std::collections::HashMap;

use memchr::memmem::Finder;

use crate::parse;
use crate::path::NotePath;
use crate::text::fold;
use crate::vault::FileStamp;

/// What the search needs to know about one note.
struct Entry {
    stamp: FileStamp,
    /// Folded path without its ending; also the sort order.
    name: String,
    /// Folded text.
    text: String,
    /// Folded tags.
    tags: Vec<String>,
}

/// All notes of a vault, searchable.
#[derive(Default)]
pub struct Index {
    notes: HashMap<NotePath, Entry>,
}

/// What to search for: every word and every `#tag` must be in the note.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    words: Vec<String>,
    tags: Vec<String>,
}

impl Query {
    /// Reads the search box: words and `#tags`, separated by spaces.
    pub fn parse(input: &str) -> Self {
        let mut query = Query::default();
        for part in fold(input).split_whitespace() {
            match part.strip_prefix('#').map(|t| t.trim_end_matches('/')) {
                Some("") => {} // the user is still typing the tag
                Some(tag) => query.tags.push(tag.to_owned()),
                None => query.words.push(part.to_owned()),
            }
        }
        query
    }
}

/// Whether `tag` is `wanted` or lies below it (`project/game` is below `project`).
fn tag_matches(tag: &str, wanted: &str) -> bool {
    tag.strip_prefix(wanted)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

impl Index {
    /// Number of notes.
    pub fn len(&self) -> usize {
        self.notes.len()
    }

    /// Whether there is no note.
    pub fn is_empty(&self) -> bool {
        self.notes.is_empty()
    }

    /// All notes, in no particular order.
    pub fn paths(&self) -> impl Iterator<Item = &NotePath> {
        self.notes.keys()
    }

    /// Time and size the note had when it was put in.
    pub fn stamp(&self, path: &NotePath) -> Option<FileStamp> {
        self.notes.get(path).map(|e| e.stamp)
    }

    /// Adds a note or replaces what was known about it. `text` is empty for a file that cannot
    /// be read as text; it is then found by its name only.
    pub fn upsert(&mut self, path: NotePath, stamp: FileStamp, text: &str) {
        let entry = Entry {
            stamp,
            name: fold(path.stem()),
            text: fold(text),
            tags: parse::tags(text).iter().map(|t| fold(t)).collect(),
        };
        self.notes.insert(path, entry);
    }

    /// Forgets every note for which `keep` says no.
    pub fn retain(&mut self, mut keep: impl FnMut(&NotePath) -> bool) {
        self.notes.retain(|path, _| keep(path));
    }

    /// The notes that match, sorted by name; notes with every word in their name come first.
    pub fn search(&self, query: &Query) -> Vec<NotePath> {
        let words: Vec<Finder<'_>> = query.words.iter().map(Finder::new).collect();
        let mut hits: Vec<(bool, &str, &NotePath)> = self
            .notes
            .iter()
            .filter(|(_, e)| {
                query
                    .tags
                    .iter()
                    .all(|w| e.tags.iter().any(|t| tag_matches(t, w)))
            })
            .filter_map(|(path, e)| {
                let in_name = |w: &Finder<'_>| w.find(e.name.as_bytes()).is_some();
                let mut text_only = false;
                for word in &words {
                    if !in_name(word) {
                        word.find(e.text.as_bytes())?;
                        text_only = true;
                    }
                }
                Some((text_only, e.name.as_str(), path))
            })
            .collect();
        hits.sort_unstable();
        hits.into_iter().map(|(_, _, p)| p.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAMP: FileStamp = FileStamp {
        modified: None,
        len: 0,
    };

    fn index(notes: &[(&str, &str)]) -> Index {
        let mut index = Index::default();
        for (path, text) in notes {
            index.upsert(NotePath::existing(path).unwrap(), STAMP, text);
        }
        index
    }

    fn find(index: &Index, query: &str) -> Vec<String> {
        index
            .search(&Query::parse(query))
            .iter()
            .map(|p| p.as_str().to_owned())
            .collect()
    }

    #[test]
    fn every_word_must_be_there_and_names_come_first() {
        let i = index(&[
            ("a.md", "Der Drache schläft im Wald"),
            ("z Drache.md", "leer"),
            ("b.md", "Wald"),
        ]);
        assert_eq!(find(&i, "drache"), ["z Drache.md", "a.md"]);
        assert_eq!(find(&i, "WALD SCHLÄF"), ["a.md"]);
        assert_eq!(find(&i, ""), ["a.md", "b.md", "z Drache.md"]);
        assert_eq!(find(&i, "fehlt"), Vec::<String>::new());
    }

    #[test]
    fn tags_filter_and_include_the_ones_below() {
        let i = index(&[
            ("a.md", "#Projekt/Spiel Drache"),
            ("b.md", "#projekt"),
            ("c.md", "#projekte und projekt"),
        ]);
        assert_eq!(find(&i, "#projekt"), ["a.md", "b.md"]);
        assert_eq!(find(&i, "#projekt/ drache"), ["a.md"]);
        assert_eq!(find(&i, "#"), ["a.md", "b.md", "c.md"]);
    }

    #[test]
    fn a_changed_note_loses_its_old_words_and_tags() {
        let mut i = index(&[("a.md", "alt #alt")]);
        i.upsert(NotePath::existing("a.md").unwrap(), STAMP, "neu #neu");
        assert_eq!(i.len(), 1);
        assert!(find(&i, "alt").is_empty() && find(&i, "#alt").is_empty());
        assert_eq!(find(&i, "neu #neu"), ["a.md"]);
        i.retain(|_| false);
        assert!(i.is_empty());
    }

    /// Run with `cargo test --release -p knowlify-core -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement"]
    fn measure_ten_thousand_notes() {
        let line = "Ein ganz normaler Satz über Wälder, Drachen und Musik im Projekt.\n";
        let text = line.repeat(5 * 1024 / line.len());
        let start = std::time::Instant::now();
        let mut i = Index::default();
        for n in 0..10_000 {
            let path = NotePath::existing(&format!("ordner/notiz {n}.md")).unwrap();
            i.upsert(path, STAMP, &format!("{text}#tag{}x zahl{n}x\n", n % 50));
        }
        println!("index: {:?}", start.elapsed());
        for query in ["zahl9999x", "drachen", "#tag7x", "fehlt überall", ""] {
            let start = std::time::Instant::now();
            let hits = i.search(&Query::parse(query)).len();
            println!("search {query:?}: {hits} hits in {:?}", start.elapsed());
        }
    }
}
