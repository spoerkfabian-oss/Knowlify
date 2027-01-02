//! Renaming, moving and deleting notes and folders, and the bin.

use knowlify_core::path::FolderPath;
use knowlify_core::vault::Deleted;

use super::*;
use crate::worker::Tidy;

/// What the user is asked about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Question {
    /// Another name for this note.
    NoteName(NotePath),
    /// Another folder for this note.
    NoteFolder(NotePath),
    /// The name of a new folder in the shown one.
    NewFolder,
    /// Another name for this folder.
    FolderName(String),
    /// Whether to delete this folder.
    DeleteFolder(String),
    /// Whether to empty the bin.
    EmptyBin,
}

/// A question with what was answered so far.
#[derive(Debug)]
pub struct Asked {
    /// The question.
    pub question: Question,
    /// The typed name.
    pub name: String,
    /// Why it did not work.
    pub error: Option<String>,
}

/// What can be done to tidy up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TidyStep {
    /// Ask this.
    Ask(Question),
    /// The typed name.
    Typed(String),
    /// Do it. For [`Question::NoteFolder`] the folder is given; empty = into none.
    Answer(String),
    /// Leave everything as it is.
    Cancel,
    /// Move this note into the bin.
    Delete(NotePath),
    /// Show the bin.
    ShowBin,
    /// Put this note back.
    Restore(Deleted),
}

/// The bin while it is shown.
#[derive(Debug, Default)]
pub struct Bin {
    /// Last deleted first; `None` = not read yet.
    pub notes: Option<Vec<Deleted>>,
}

/// Where `note` is after `from` became `to`; `None` = it is somewhere else.
fn moved(note: &NotePath, from: &FolderPath, to: &FolderPath) -> Option<NotePath> {
    let rest = note.as_str().strip_prefix(from.as_str())?;
    let rest = rest.strip_prefix('/')?;
    NotePath::existing(&format!("{to}/{rest}")).ok()
}

impl App {
    pub(super) fn tidy(&mut self, step: TidyStep) {
        if self.vault.is_none() {
            return;
        }
        match step {
            TidyStep::Ask(question) => {
                let name = match &question {
                    Question::NoteName(note) => note.title().to_owned(),
                    Question::FolderName(folder) => folders::title(Some(folder)).to_owned(),
                    _ => String::new(),
                };
                let error = None;
                self.asked = Some(Asked {
                    question,
                    name,
                    error,
                });
            }
            TidyStep::Typed(name) => {
                if let Some(asked) = &mut self.asked {
                    asked.name = name;
                    asked.error = None;
                }
            }
            TidyStep::Answer(folder) => match self.answer(&folder) {
                Ok(tidy) => self.start_tidying(tidy),
                Err(reason) => self.tidy_failed(reason),
            },
            TidyStep::Cancel => self.asked = None,
            TidyStep::Delete(note) => self.start_tidying(Tidy::Delete(note)),
            TidyStep::ShowBin => {
                self.bin = Some(Bin::default());
                self.send(Command::ReadBin);
            }
            TidyStep::Restore(note) => self.start_tidying(Tidy::Restore(note)),
        }
    }

    /// What the answered question leads to.
    fn answer(&self, folder: &str) -> Result<Tidy, String> {
        let asked = self.asked.as_ref().ok_or_else(String::new)?;
        let bad = |e: knowlify_core::path::PathError| e.to_string();
        Ok(match &asked.question {
            Question::NoteName(from) => {
                let to = NotePath::new_in(from.folder(), &asked.name, from.kind());
                Tidy::Note(from.clone(), to.map_err(bad)?)
            }
            Question::NoteFolder(from) => {
                Tidy::Note(from.clone(), from.in_folder(folder).map_err(bad)?)
            }
            Question::NewFolder => {
                let outer = self.folder.as_deref().unwrap_or_default();
                Tidy::NewFolder(FolderPath::new_in(outer, &asked.name).map_err(bad)?)
            }
            Question::FolderName(from) => {
                let to = FolderPath::new_in(folders::outer(from), &asked.name);
                Tidy::Folder(FolderPath::existing(from).map_err(bad)?, to.map_err(bad)?)
            }
            Question::DeleteFolder(folder) => {
                Tidy::DeleteFolder(FolderPath::existing(folder).map_err(bad)?)
            }
            Question::EmptyBin => Tidy::EmptyBin,
        })
    }

    fn start_tidying(&mut self, tidy: Tidy) {
        let is_in = |note: &NotePath, folder: &FolderPath| moved(note, folder, folder).is_some();
        let is_touched = |note: &NotePath| match &tidy {
            // A note that waits for its file must not lose its name to another one.
            Tidy::Note(from, to) => note == from || note == to,
            Tidy::Delete(path) => note == path,
            Tidy::Folder(from, to) => is_in(note, from) || is_in(note, to),
            Tidy::DeleteFolder(folder) => is_in(note, folder),
            Tidy::NewFolder(_) | Tidy::Restore(_) | Tidy::EmptyBin => false,
        };
        let notes = self.notes.iter().filter(|(_, note)| note.has_unsaved());
        let pens = self.pens.iter().filter(|(_, note)| note.has_unsaved());
        let mut unsaved = notes
            .map(|(path, _)| path)
            .chain(pens.map(|(path, _)| path));
        if let Some(note) = unsaved.find(|note| is_touched(note)) {
            self.tidy_failed(format!(
                "\"{}\" has changes that are not saved yet. Please try again in a moment, or open it.",
                note.title()
            ));
            return;
        }
        self.notice = None;
        self.send(Command::Tidy(tidy, pens::milliseconds()));
    }

    fn tidy_failed(&mut self, reason: String) {
        match &mut self.asked {
            Some(asked) => asked.error = Some(reason),
            None => self.notice = Some(reason),
        }
    }

    pub(super) fn take_tidied(&mut self, tidy: Tidy, result: Result<(), String>) {
        // Some notes may be gone even if it did not work for all.
        if let Tidy::DeleteFolder(folder) = &tidy {
            self.forget(|note| moved(note, folder, folder).is_some());
        }
        if let Err(reason) = result {
            self.tidy_failed(reason);
            return;
        }
        self.asked = None;
        match tidy {
            Tidy::Note(from, to) => {
                self.mark(|marks| marks.renamed(from.as_str(), to.as_str()));
                self.follow(|note| (*note == from).then(|| to.clone()));
            }
            Tidy::Folder(from, to) => {
                self.mark(|marks| marks.renamed(from.as_str(), to.as_str()));
                self.follow(|note| moved(note, &from, &to));
                let new = |folder: &str| {
                    let rest = folder.strip_prefix(from.as_str())?;
                    let is_it = rest.is_empty() || rest.starts_with('/');
                    is_it.then(|| format!("{to}{rest}"))
                };
                let open = std::mem::take(&mut self.open_folders);
                let open = open.into_iter().map(|f| new(&f).unwrap_or(f));
                self.open_folders = open.collect();
                if let Some(folder) = self.folder.as_deref().and_then(new) {
                    self.folder = Some(folder);
                }
            }
            // Its pin stays for when it comes back from the bin.
            Tidy::Delete(path) => self.forget(|note| *note == path),
            Tidy::DeleteFolder(folder) => {
                let is_shown = |shown: &String| {
                    let rest = shown.strip_prefix(folder.as_str());
                    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
                };
                if self.folder.as_ref().is_some_and(is_shown) {
                    self.folder = Some(folders::outer(folder.as_str()).to_owned());
                }
            }
            Tidy::NewFolder(folder) => {
                self.mark(|marks| marks.created(folder.as_str()));
                folders::reveal(&mut self.open_folders, folder.as_str());
            }
            Tidy::Restore(_) | Tidy::EmptyBin => {}
        }
    }

    /// Notes in memory go along with their files.
    fn follow(&mut self, new_path: impl Fn(&NotePath) -> Option<NotePath>) {
        let moved = |path: &NotePath| Some((path.clone(), new_path(path)?));
        for (from, to) in self.notes.keys().filter_map(moved).collect::<Vec<_>>() {
            // Two unsaved texts under one name: this one stays and will ask for a new file.
            if !self.notes.get(&to).is_some_and(OpenNote::has_unsaved) {
                if let Some(note) = self.notes.remove(&from) {
                    self.notes.insert(to, note);
                }
            }
        }
        for (from, to) in self.pens.keys().filter_map(moved).collect::<Vec<_>>() {
            if !self.pens.contains_key(&to) {
                if let Some(note) = self.pens.remove(&from) {
                    self.pens.insert(to, note);
                }
            }
        }
        self.inserts_follow(&new_path);
        let (notes, pens) = (&self.notes, &self.pens);
        if let Some(to) = self.current.as_ref().and_then(&new_path) {
            if notes.contains_key(&to) {
                self.current = Some(to);
            }
        }
        if let Some(to) = self.pen.as_ref().and_then(&new_path) {
            if pens.contains_key(&to) {
                self.pen = Some(to);
            }
        }
    }

    /// Takes deleted notes out of memory, but never unsaved text.
    fn forget(&mut self, is_gone: impl Fn(&NotePath) -> bool) {
        self.notes
            .retain(|path, note| !is_gone(path) || note.has_unsaved());
        let notes = &self.notes;
        self.current.take_if(|path| !notes.contains_key(path));
        if self.pen.as_ref().is_some_and(is_gone) {
            self.show_pen(None);
        }
    }

    pub(super) fn take_bin(&mut self, notes: Result<Vec<Deleted>, String>) {
        let Some(bin) = &mut self.bin else {
            return;
        };
        match notes {
            Ok(notes) => bin.notes = Some(notes),
            Err(e) => self.notice = Some(format!("The bin could not be read: {e}")),
        }
    }
}
