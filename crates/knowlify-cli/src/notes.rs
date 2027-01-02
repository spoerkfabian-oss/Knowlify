//! What the tools work on: the vault and the texts of its notes.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{bail, Context as _};
use knowlify_core::document::{decode, Document};
use knowlify_core::index::{Index, Query};
use knowlify_core::ink::typed_text;
use knowlify_core::path::{NoteKind, NotePath};
use knowlify_core::text::fold;
use knowlify_core::vault::{FileStamp, SaveError, ScanItem, Vault};
use knowlify_core::{parse, settings};

/// Longest quoted line in search results, in characters.
const MAX_QUOTE: usize = 200;

/// Largest text that replacing may make, in bytes. More than a note may have.
const MAX_TEXT: usize = 128 * 1024 * 1024;

/// Lines quoted per found note.
const MAX_QUOTES: usize = 3;

/// A found note.
pub struct Hit {
    /// The note.
    pub note: NotePath,
    /// Its tags.
    pub tags: Vec<String>,
    /// Lines with a searched word: number (from 1) and text.
    pub lines: Vec<(usize, String)>,
}

/// The links of a note.
pub struct Links {
    /// Notes it links to.
    pub to: Vec<NotePath>,
    /// Links to notes that do not exist.
    pub missing: Vec<String>,
    /// Notes that link to it.
    pub from: Vec<NotePath>,
}

/// An opened vault. Remembers the texts, so that only changed files are read again.
pub struct Notes {
    vault: Vault,
    index: Index,
    texts: HashMap<NotePath, String>,
    /// Files and folders the last scan could not read.
    pub unreadable: usize,
}

/// Identifies a file content.
fn version(bytes: &[u8]) -> String {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// The folder to use: `given`, or else the one open last in Knowlify.
pub fn vault_folder(given: Option<&Path>) -> anyhow::Result<PathBuf> {
    given
        .map(Path::to_owned)
        .or_else(|| {
            settings::default_folder()
                .as_deref()
                .and_then(settings::last_vault)
        })
        .context(
            "No notes folder is known. Open one in Knowlify first, or start with --vault <folder>.",
        )
}

fn explain(error: SaveError) -> anyhow::Error {
    match error {
        SaveError::ChangedOnDisk(_) => {
            anyhow::anyhow!("The note changed at this moment. Nothing was written; read it again.")
        }
        SaveError::Missing => anyhow::anyhow!("There is no such note."),
        other => other.into(),
    }
}

impl Notes {
    /// Opens the folder `root`.
    pub fn open(root: &Path) -> anyhow::Result<Self> {
        Ok(Notes {
            vault: Vault::open(root)?,
            index: Index::default(),
            texts: HashMap::new(),
            unreadable: 0,
        })
    }

    /// The folder.
    pub fn root(&self) -> &Path {
        self.vault.root()
    }

    /// Looks for changes on disk.
    pub fn refresh(&mut self) {
        self.unreadable = 0;
        let mut seen = HashSet::new();
        for item in self.vault.scan() {
            let ScanItem::Note(note, stamp) = item else {
                self.unreadable += 1;
                continue;
            };
            let known = self.index.stamp(&note) == Some(stamp) && stamp.modified.is_some();
            if !known {
                // Files that cannot be read are found by their name.
                let read = match note.kind() {
                    NoteKind::Text => self.vault.read(&note).map(|(bytes, stamp)| {
                        let text = decode(&bytes).unwrap_or_default();
                        (stamp, text)
                    }),
                    NoteKind::Pen => self.vault.open_note(&note).map(|(file, stamp)| {
                        let text = typed_text(BufReader::new(file)).unwrap_or_default();
                        (stamp, text)
                    }),
                };
                let (stamp, text) = match read {
                    Ok(read) => read,
                    // Without a time the next refresh tries again.
                    Err(_) => {
                        self.unreadable += 1;
                        let modified = None;
                        (FileStamp { modified, ..stamp }, String::new())
                    }
                };
                self.index.upsert(note.clone(), stamp, &text);
                self.texts.insert(note.clone(), text);
            }
            seen.insert(note);
        }
        self.index.retain(|note| seen.contains(note));
        self.texts.retain(|note, _| seen.contains(note));
    }

    /// Number of notes.
    pub fn len(&self) -> usize {
        self.index.len()
    }

    fn text(&self, note: &NotePath) -> &str {
        self.texts.get(note).map_or("", String::as_str)
    }

    /// The notes with every word and `#tag` of `query`, below `folder` if it is not empty.
    pub fn search(&self, query: &str, folder: &str) -> Vec<Hit> {
        let folder = folder.trim_matches('/');
        let folded = fold(query);
        let words: Vec<&str> = folded
            .split_whitespace()
            .filter(|w| !w.starts_with('#'))
            .collect();
        self.index
            .search(&Query::parse(query))
            .into_iter()
            .filter(|note| {
                folder.is_empty()
                    || note
                        .as_str()
                        .strip_prefix(folder)
                        .is_some_and(|rest| rest.starts_with('/'))
            })
            .map(|note| {
                let text = self.text(&note);
                let lines = text
                    .lines()
                    .enumerate()
                    .filter(|(_, line)| {
                        !words.is_empty() && {
                            let line = fold(line);
                            words.iter().any(|w| line.contains(w))
                        }
                    })
                    .take(MAX_QUOTES)
                    .map(|(i, line)| (i + 1, line.trim().chars().take(MAX_QUOTE).collect()))
                    .collect();
                Hit {
                    tags: parse::tags(text),
                    lines,
                    note,
                }
            })
            .collect()
    }

    /// All tags with the number of notes that have them.
    pub fn tags(&self) -> BTreeMap<String, usize> {
        let mut spelling: HashMap<String, String> = HashMap::new();
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut notes: Vec<_> = self.texts.iter().collect();
        notes.sort_unstable();
        for (_, text) in notes {
            let mut in_note = HashSet::new();
            for tag in parse::tags(text) {
                let key = fold(&tag);
                if in_note.insert(key.clone()) {
                    *counts
                        .entry(spelling.entry(key).or_insert(tag).clone())
                        .or_default() += 1;
                }
            }
        }
        counts
    }

    /// The note a `[[link]]` in `from` means: the one with this path, or else with this name.
    fn target(&self, link: &str, by_name: &HashMap<String, Vec<&NotePath>>) -> Option<NotePath> {
        let ending = NotePath::existing(link).ok();
        let wanted = fold(ending.as_ref().map_or(link, NotePath::stem));
        let name = wanted.rsplit('/').next().unwrap_or(&wanted);
        let candidates = by_name.get(name)?;
        let path = |note: &NotePath| fold(note.stem());
        candidates
            .iter()
            .find(|note| path(note) == wanted)
            .or_else(|| {
                candidates
                    .iter()
                    .find(|note| path(note).ends_with(&format!("/{wanted}")))
            })
            .map(|note| (*note).clone())
    }

    /// The links from and to a note.
    pub fn links(&self, note: &NotePath) -> anyhow::Result<Links> {
        if !self.texts.contains_key(note) {
            bail!("There is no note {note}.");
        }
        let mut notes: Vec<&NotePath> = self.texts.keys().collect();
        notes.sort_unstable();
        let mut by_name: HashMap<String, Vec<&NotePath>> = HashMap::new();
        for other in &notes {
            by_name.entry(fold(other.title())).or_default().push(other);
        }
        let mut links = Links {
            to: Vec::new(),
            missing: Vec::new(),
            from: Vec::new(),
        };
        for link in parse::links(self.text(note)) {
            match self.target(&link, &by_name) {
                Some(target) if links.to.contains(&target) => {}
                Some(target) => links.to.push(target),
                None => links.missing.push(link),
            }
        }
        links.from = notes
            .into_iter()
            .filter(|other| *other != note)
            .filter(|other| {
                parse::links(self.text(other))
                    .iter()
                    .any(|link| self.target(link, &by_name).as_ref() == Some(note))
            })
            .cloned()
            .collect();
        Ok(links)
    }

    /// A note's text and the version to give to [`Notes::replace`].
    pub fn read(&self, note: &NotePath) -> anyhow::Result<(String, String)> {
        let (bytes, _) = self.vault.read(note)?;
        Ok((decode(&bytes)?, version(&bytes)))
    }

    /// Writes a new note. Never replaces a file.
    pub fn create(&self, note: &NotePath, text: &str) -> anyhow::Result<()> {
        self.vault.create(note, text.as_bytes()).map_err(explain)?;
        Ok(())
    }

    /// Changes a note's text; `change` gets the current one. Line endings and BOM stay. The new
    /// version is not returned: only who read the whole note may replace it.
    fn change(
        &self,
        note: &NotePath,
        change: impl FnOnce(&str, &Arc<[u8]>) -> anyhow::Result<String>,
    ) -> anyhow::Result<()> {
        let (base, _) = self.vault.read(note)?;
        let mut document = Document::from_bytes(base.clone())?;
        let new = change(document.text(), &base)?;
        document.edit(&new, 0.0);
        if document.is_dirty() {
            let bytes = document.to_bytes();
            self.vault.save(note, &bytes, &base).map_err(explain)?;
        }
        Ok(())
    }

    /// Replaces `old` by `new`, which must occur exactly once unless `all`.
    pub fn edit(&self, note: &NotePath, old: &str, new: &str, all: bool) -> anyhow::Result<()> {
        let old = old.replace("\r\n", "\n");
        self.change(note, |text, _| {
            match text.matches(&old).count() {
                _ if old.is_empty() => bail!("old_text is empty. append_to_note adds text."),
                0 => bail!("old_text is not in the note. Read it again and copy the text exactly."),
                1 => {}
                _ if all => {}
                n => {
                    bail!("old_text occurs {n} times. Copy more of the text around it, or set all.")
                }
            }
            // A short old_text and a long new one could fill the memory.
            let count = text.matches(&old).count();
            let size = count.saturating_mul(new.len()).saturating_add(text.len());
            if size > MAX_TEXT {
                bail!("The note would get too large. Nothing was written.");
            }
            Ok(text.replace(&old, new))
        })
    }

    /// Adds `addition` at the end, on a line of its own.
    pub fn append(&self, note: &NotePath, addition: &str) -> anyhow::Result<()> {
        self.change(note, |text, _| {
            let gap = if text.is_empty() || text.ends_with('\n') {
                ""
            } else {
                "\n"
            };
            let end = if addition.ends_with('\n') { "" } else { "\n" };
            Ok(format!("{text}{gap}{addition}{end}"))
        })
    }

    /// Replaces the whole text, but only of the version that was read.
    pub fn replace(&self, note: &NotePath, text: &str, read: &str) -> anyhow::Result<()> {
        self.change(note, |_, base| {
            if version(base) != read {
                bail!("The note is not the version you read. Nothing was written; read it again.");
            }
            Ok(text.to_owned())
        })
    }
}
