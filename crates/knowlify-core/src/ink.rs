//! A pen note in memory: pages with strokes, undo and redo. Its file format is in [`crate::knote`].

use std::hash::{BuildHasher as _, Hasher as _, RandomState};
use std::sync::Arc;

use crate::knote::{self, FormatError};

/// Identifies a page or stroke, also between devices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id(pub u64);

impl Id {
    /// A new random id.
    pub fn random() -> Self {
        // The standard library seeds this from the system's random numbers.
        Id(RandomState::new().build_hasher().finish())
    }
}

/// What a stroke was drawn with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    /// A pen; pressing harder makes the line wider.
    Pen,
    /// A see-through marker of constant width.
    Marker,
}

/// One measured position of the pen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    /// Distance from the page's left edge in points (1/72 inch), kept to 1/100.
    pub x: f32,
    /// Distance from the page's top edge.
    pub y: f32,
    /// 0 to 1, kept to 1/1023.
    pub pressure: f32,
    /// Milliseconds since the stroke began.
    pub time: u32,
}

/// One line drawn without lifting the pen. Never changes once drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    /// Its id.
    pub id: Id,
    /// What it was drawn with.
    pub tool: Tool,
    /// Red, green, blue, opacity.
    pub color: [u8; 4],
    /// Width in points at full pressure.
    pub width: f32,
    /// The positions, in order.
    pub points: Vec<Point>,
    /// Fields written by a newer Knowlify; kept as they are.
    pub(crate) extra: knote::Extra,
}

impl Stroke {
    /// A new stroke. Points are rounded to what the file can hold; useless ones (not a number,
    /// far outside any page) are left out.
    pub fn new(
        tool: Tool,
        color: [u8; 4],
        width: f32,
        points: impl IntoIterator<Item = Point>,
    ) -> Self {
        Stroke {
            id: Id::random(),
            tool,
            color,
            width,
            points: points.into_iter().filter_map(knote::rounded).collect(),
            extra: knote::Extra::default(),
        }
    }
}

/// Something on a page.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// Handwriting.
    Stroke(Arc<Stroke>),
    /// Written by a newer Knowlify; not shown, but kept.
    Unknown(knote::Value),
}

/// What is printed on the paper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paper {
    /// Nothing.
    Blank,
    /// Horizontal lines.
    Lines,
    /// Squares.
    Grid,
}

/// One page.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    /// Its id.
    pub id: Id,
    /// Width in points.
    pub width: f32,
    /// Height in points.
    pub height: f32,
    /// What is printed on it.
    pub paper: Paper,
    /// What was drawn, lowest first.
    pub items: Vec<Item>,
    pub(crate) extra: knote::Extra,
}

impl Page {
    /// An empty A4 page.
    pub fn new(paper: Paper) -> Self {
        Page {
            id: Id::random(),
            width: 595.0,
            height: 842.0,
            paper,
            items: Vec::new(),
            extra: knote::Extra::default(),
        }
    }

    /// The strokes, lowest first.
    pub fn strokes(&self) -> impl Iterator<Item = &Arc<Stroke>> {
        self.items.iter().filter_map(|item| match item {
            Item::Stroke(stroke) => Some(stroke),
            Item::Unknown(_) => None,
        })
    }
}

/// One step that can be undone. Pages are named by id, because their numbers change.
#[derive(Debug)]
enum Change {
    /// These items were put at these places of the page.
    Added(Id, Vec<(usize, Item)>),
    /// These items were taken from these places of the page.
    Removed(Id, Vec<(usize, Item)>),
    PageAdded(usize, Box<Page>),
    PageRemoved(usize, Box<Page>),
}

/// The state of a pen note at one moment.
#[derive(Debug)]
pub struct Snapshot {
    pages: Vec<Page>,
    rest: Arc<knote::Rest>,
    revision: u64,
}

impl Snapshot {
    /// The file content.
    pub fn to_bytes(&self) -> Result<Vec<u8>, FormatError> {
        knote::write(&self.pages, &self.rest)
    }

    /// Which state this is; pass it to [`PenNote::set_saved`].
    pub fn revision(&self) -> u64 {
        self.revision
    }
}

/// An open pen note.
#[derive(Debug)]
pub struct PenNote {
    pages: Vec<Page>,
    rest: Arc<knote::Rest>,
    undo: Vec<Change>,
    redo: Vec<Change>,
    /// Counts every change.
    revision: u64,
    saved: u64,
    base: Arc<[u8]>,
}

impl PenNote {
    /// A new note with one empty page.
    pub fn new() -> Self {
        PenNote::with(
            vec![Page::new(Paper::Lines)],
            knote::Rest::default(),
            Arc::from([]),
        )
    }

    fn with(pages: Vec<Page>, rest: knote::Rest, base: Arc<[u8]>) -> Self {
        PenNote {
            pages,
            rest: Arc::new(rest),
            undo: Vec::new(),
            redo: Vec::new(),
            revision: 0,
            saved: 0,
            base,
        }
    }

    /// Opens the file content `bytes`. An empty file (left by a crash while creating a note) is a
    /// new note.
    pub fn from_bytes(bytes: Arc<[u8]>) -> Result<Self, FormatError> {
        if bytes.is_empty() {
            return Ok(PenNote::new());
        }
        let (mut pages, rest) = knote::read(&bytes)?;
        if pages.is_empty() {
            pages.push(Page::new(Paper::Lines));
        }
        Ok(PenNote::with(pages, rest, bytes))
    }

    /// The file content for the note as it is now.
    pub fn to_bytes(&self) -> Result<Vec<u8>, FormatError> {
        self.snapshot().to_bytes()
    }

    /// The note as it is now, to be written while drawing goes on. Cheap.
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            pages: self.pages.clone(),
            rest: self.rest.clone(),
            revision: self.revision,
        }
    }

    /// The pages in order; never empty.
    pub fn pages(&self) -> &[Page] {
        &self.pages
    }

    /// Whether something changed since the last save.
    pub fn is_dirty(&self) -> bool {
        self.revision != self.saved
    }

    /// The file content this note is based on.
    pub fn base(&self) -> &Arc<[u8]> {
        &self.base
    }

    /// The state `revision` was written as `bytes`.
    pub fn set_saved(&mut self, revision: u64, bytes: Arc<[u8]>) {
        self.saved = revision;
        self.base = bytes;
    }

    /// Whether there is something to undo.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether there is something to redo.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Puts a stroke on top of page number `page`. `false` if there is no such page.
    pub fn add_stroke(&mut self, page: usize, stroke: Stroke) -> bool {
        let Some(page) = self.pages.get(page) else {
            return false;
        };
        let item = (page.items.len(), Item::Stroke(Arc::new(stroke)));
        self.change(Change::Added(page.id, vec![item]));
        true
    }

    /// Removes the strokes with these ids from page number `page`, as one step.
    pub fn erase(&mut self, page: usize, ids: &[Id]) {
        let Some(page) = self.pages.get(page) else {
            return;
        };
        let gone: Vec<(usize, Item)> = page
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| matches!(item, Item::Stroke(s) if ids.contains(&s.id)))
            .map(|(at, item)| (at, item.clone()))
            .collect();
        if !gone.is_empty() {
            self.change(Change::Removed(page.id, gone));
        }
    }

    /// Adds an empty page like the one before it, as page number `at`.
    pub fn insert_page(&mut self, at: usize) {
        let at = at.min(self.pages.len());
        let like = at.checked_sub(1).and_then(|before| self.pages.get(before));
        let mut page = Page::new(like.map_or(Paper::Lines, |p| p.paper));
        if let Some(like) = like {
            (page.width, page.height) = (like.width, like.height);
        }
        self.change(Change::PageAdded(at, Box::new(page)));
    }

    /// Removes page number `at`. The last page stays.
    pub fn remove_page(&mut self, at: usize) {
        if self.pages.len() > 1 {
            if let Some(page) = self.pages.get(at) {
                self.change(Change::PageRemoved(at, Box::new(page.clone())));
            }
        }
    }

    fn change(&mut self, change: Change) {
        self.apply(&change);
        self.undo.push(change);
        self.redo.clear();
    }

    /// Takes back the last step. Returns the number of the page to look at.
    pub fn undo(&mut self) -> Option<usize> {
        let change = self.undo.pop()?;
        let back = match change {
            Change::Added(page, items) => Change::Removed(page, items),
            Change::Removed(page, items) => Change::Added(page, items),
            Change::PageAdded(at, page) => Change::PageRemoved(at, page),
            Change::PageRemoved(at, page) => Change::PageAdded(at, page),
        };
        let page = self.apply(&back);
        self.redo.push(back);
        Some(page)
    }

    /// Does the last undone step again. Returns the number of the page to look at.
    pub fn redo(&mut self) -> Option<usize> {
        let back = self.redo.pop()?;
        let change = match back {
            Change::Added(page, items) => Change::Removed(page, items),
            Change::Removed(page, items) => Change::Added(page, items),
            Change::PageAdded(at, page) => Change::PageRemoved(at, page),
            Change::PageRemoved(at, page) => Change::PageAdded(at, page),
        };
        let page = self.apply(&change);
        self.undo.push(change);
        Some(page)
    }

    /// Carries out `change`. Returns the number of the page it concerns.
    fn apply(&mut self, change: &Change) -> usize {
        self.revision += 1;
        match change {
            Change::Added(id, items) => {
                let at = self.page_number(*id);
                for (place, item) in items {
                    let list = &mut self.pages[at].items;
                    list.insert((*place).min(list.len()), item.clone());
                }
                at
            }
            Change::Removed(id, items) => {
                let at = self.page_number(*id);
                // From the end, so the earlier places stay right.
                for (place, _) in items.iter().rev() {
                    self.pages[at].items.remove(*place);
                }
                at
            }
            Change::PageAdded(at, page) => {
                self.pages.insert(*at, (**page).clone());
                *at
            }
            Change::PageRemoved(at, page) => {
                // Unknown items or strokes cannot have changed: later steps were undone first.
                debug_assert_eq!(self.pages[*at].id, page.id);
                self.pages.remove(*at);
                (*at).min(self.pages.len() - 1)
            }
        }
    }

    /// Steps are undone in order, so the page of a step always exists.
    fn page_number(&self, id: Id) -> usize {
        self.pages.iter().position(|p| p.id == id).unwrap_or(0)
    }
}

impl Default for PenNote {
    fn default() -> Self {
        PenNote::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(x: f32) -> Stroke {
        let point = |x, time| Point {
            x,
            y: 10.0,
            pressure: 0.5,
            time,
        };
        Stroke::new(
            Tool::Pen,
            [0, 0, 0, 255],
            2.0,
            [point(x, 0), point(x + 5.0, 8)],
        )
    }

    fn ids(note: &PenNote, page: usize) -> Vec<Id> {
        note.pages()[page].strokes().map(|s| s.id).collect()
    }

    #[test]
    fn drawing_and_erasing_can_be_undone() {
        let mut note = PenNote::new();
        for x in 0..4_u8 {
            assert!(note.add_stroke(0, stroke(f32::from(x))));
        }
        let all = ids(&note, 0);
        note.erase(0, &[all[2], all[0]]);
        assert_eq!(ids(&note, 0), [all[1], all[3]]);
        assert_eq!(note.undo(), Some(0));
        assert_eq!(ids(&note, 0), all);
        assert_eq!(note.redo(), Some(0));
        assert_eq!(ids(&note, 0), [all[1], all[3]]);
        while note.undo().is_some() {}
        assert!(ids(&note, 0).is_empty());
        while note.redo().is_some() {}
        assert_eq!(ids(&note, 0), [all[1], all[3]]);
        note.erase(0, &[Id(1)]);
        assert!(!note.can_redo());
        assert!(!note.add_stroke(7, stroke(0.0)));
    }

    #[test]
    fn pages_can_be_added_and_removed_with_undo() {
        let mut note = PenNote::new();
        note.remove_page(0);
        assert_eq!(note.pages().len(), 1);
        note.insert_page(1);
        note.add_stroke(1, stroke(1.0));
        note.insert_page(0);
        note.remove_page(2);
        assert_eq!(note.pages().len(), 2);
        assert_eq!(note.undo(), Some(2));
        assert_eq!(ids(&note, 2).len(), 1);
        note.undo();
        // The stroke is found again although its page has another number now.
        assert_eq!(note.undo(), Some(1));
        assert!(ids(&note, 1).is_empty());
        while note.redo().is_some() {}
        assert_eq!(note.pages().len(), 2);
    }

    #[test]
    fn drawing_during_a_save_stays_unsaved() {
        let mut note = PenNote::new();
        note.add_stroke(0, stroke(1.0));
        let snapshot = note.snapshot();
        note.add_stroke(0, stroke(2.0));
        let bytes: Arc<[u8]> = snapshot.to_bytes().unwrap().into();
        note.set_saved(snapshot.revision(), bytes.clone());
        assert!(note.is_dirty());
        assert_eq!(note.base(), &bytes);
        note.set_saved(note.snapshot().revision(), bytes);
        assert!(!note.is_dirty());
    }

    #[test]
    fn ids_differ() {
        let ids: std::collections::HashSet<Id> = (0..1000).map(|_| Id::random()).collect();
        assert_eq!(ids.len(), 1000);
    }
}
