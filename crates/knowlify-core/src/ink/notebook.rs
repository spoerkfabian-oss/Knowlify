//! An open pen note: writing, erasing, undo and redo, and bringing two versions together.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use super::edit::{is_in_loop, Place};
use super::file::{Content, Head, InkError, PageEntry};
use super::model::{Background, Body, Extra, Id, Item, Page, Stroke};

/// Undo steps kept.
const MAX_STEPS: usize = 1000;

/// One change: these items of a page had this content before. Doing it swaps them.
#[derive(Debug, Clone, PartialEq)]
struct Step {
    page: Id,
    bodies: Vec<(Id, Body)>,
}

/// What undo or redo changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changed {
    /// The page.
    pub page: Id,
    /// The items that appeared or disappeared.
    pub items: Vec<Id>,
}

impl Step {
    fn changed(&self) -> Changed {
        Changed {
            page: self.page.clone(),
            items: self.bodies.iter().map(|(id, _)| id.clone()).collect(),
        }
    }
}

/// An open pen note.
#[derive(Debug, Clone, PartialEq)]
pub struct Notebook {
    content: Content,
    undo: Vec<Step>,
    redo: Vec<Step>,
}

/// A page for [`Notebook::from_pages`].
#[derive(Debug, Clone, PartialEq)]
pub struct NewPage {
    /// Width.
    pub width: u32,
    /// Height; `None` = endless.
    pub height: Option<u32>,
    /// The paper.
    pub background: Background,
    /// What is on it, from bottom to top.
    pub items: Vec<Body>,
}

impl Notebook {
    /// A new note with these pages, made at the time `at` (milliseconds since 1970). `media` are the
    /// pictures and PDFs by their [`super::media_name`].
    pub fn from_pages(
        pages: Vec<NewPage>,
        media: BTreeMap<String, Arc<[u8]>>,
        at: i64,
    ) -> Result<Self, InkError> {
        let mut head = Head::new(Id::random()?);
        let mut made = BTreeMap::new();
        for (pos, new) in (0..).zip(pages) {
            let mut page = Page::endless(Id::random()?);
            page.width = new.width;
            page.height = new.height;
            page.background = new.background;
            for (above, body) in (0..).zip(new.items) {
                page.items.push(Item {
                    id: Id::random()?,
                    rev: 1,
                    at: at.saturating_add(above),
                    body,
                });
            }
            head.pages.push(PageEntry {
                id: page.id.clone(),
                pos,
                rev: 1,
                deleted: false,
                extra: serde_json::Map::new(),
            });
            made.insert(page.id.clone(), page);
        }
        Ok(Notebook {
            content: Content {
                head,
                pages: made,
                other: media,
            },
            undo: Vec::new(),
            redo: Vec::new(),
        })
    }

    /// A new note with one empty endless page.
    pub fn new() -> Result<Self, InkError> {
        let page = Page::endless(Id::random()?);
        let mut head = Head::new(Id::random()?);
        head.pages.push(PageEntry {
            id: page.id.clone(),
            pos: 0,
            rev: 1,
            deleted: false,
            extra: serde_json::Map::new(),
        });
        Ok(Notebook {
            content: Content {
                head,
                pages: BTreeMap::from([(page.id.clone(), page)]),
                other: BTreeMap::new(),
            },
            undo: Vec::new(),
            redo: Vec::new(),
        })
    }

    /// Reads a file's content.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, InkError> {
        Ok(Notebook {
            content: Content::from_bytes(bytes)?,
            undo: Vec::new(),
            redo: Vec::new(),
        })
    }

    /// The file's content. The same note always gives the same bytes.
    pub fn to_bytes(&self) -> Result<Vec<u8>, InkError> {
        self.content.to_bytes()
    }

    /// The pages in order.
    pub fn pages(&self) -> Vec<&Page> {
        let mut list: Vec<&PageEntry> = self
            .content
            .head
            .pages
            .iter()
            .filter(|e| !e.deleted)
            .collect();
        list.sort_by_key(|e| (e.pos, &e.id));
        list.into_iter()
            .filter_map(|e| self.content.pages.get(&e.id))
            .collect()
    }

    fn page_mut(&mut self, page: &Id) -> Result<&mut Page, InkError> {
        self.content.pages.get_mut(page).ok_or(InkError::NoPage)
    }

    /// Puts a stroke on top of everything on the page. `now` is in milliseconds since 1970.
    pub fn add_stroke(&mut self, page: &Id, stroke: Stroke, now: i64) -> Result<Id, InkError> {
        let id = Id::random()?;
        let target = self.page_mut(page)?;
        // On top even if the clock was set back.
        let top = target.items.last().map_or(i64::MIN, |i| i.at);
        target.items.push(Item {
            id: id.clone(),
            rev: 1,
            at: now.max(top.saturating_add(1)),
            body: Body::Stroke(Arc::new(stroke)),
        });
        self.remember(Step {
            page: page.clone(),
            bodies: vec![(id.clone(), Body::Erased(Extra::new()))],
        });
        Ok(id)
    }

    /// Changes strokes in one undo step: puts others in the place of some (none = erased) and `add` on
    /// top of the page. A stroke replaced by exactly one stays the same item, so that two devices
    /// changing it do not end up with two. Strokes already gone stay gone. `None` if nothing changed.
    pub fn change(
        &mut self,
        page: &Id,
        replace: Vec<(Id, Vec<Stroke>)>,
        add: Vec<Stroke>,
        now: i64,
    ) -> Result<Option<Changed>, InkError> {
        let items = &mut self.page_mut(page)?.items;
        let top = items.last().map_or(i64::MIN, |i| i.at);
        let mut bodies = Vec::new();
        let mut new = Vec::new();
        let there = items.iter().filter(|i| !i.body.is_erased());
        let there: HashMap<Id, i64> = there.map(|i| (i.id.clone(), i.at)).collect();
        for (id, strokes) in replace {
            let Some(&at) = there.get(&id) else {
                continue;
            };
            if strokes.len() == 1 {
                let bodies_now = strokes.into_iter().map(|s| Body::Stroke(Arc::new(s)));
                bodies.extend(bodies_now.map(|body| (id.clone(), body)));
                continue;
            }
            // The same time keeps them between the same neighbours.
            new.extend(strokes.into_iter().map(|s| (at, s)));
            bodies.push((id, Body::Erased(Extra::new())));
        }
        let above = now.max(top.saturating_add(1));
        new.extend((0..).zip(add).map(|(i, s)| (above.saturating_add(i), s)));
        for (at, stroke) in new {
            let id = Id::random()?;
            // Appears when the step is done.
            items.push(Item {
                id: id.clone(),
                rev: 0,
                at,
                body: Body::Erased(Extra::new()),
            });
            bodies.push((id, Body::Stroke(Arc::new(stroke))));
        }
        items.sort_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)));
        if bodies.is_empty() {
            return Ok(None);
        }
        let page = page.clone();
        let back = self.swap(Step { page, bodies });
        let changed = back.changed();
        self.remember(back);
        Ok(Some(changed))
    }

    /// The strokes of `page` that a loop drawn along `way` takes: those with half of their points in it.
    pub fn strokes_in(&self, page: &Id, way: &[Place]) -> Vec<Id> {
        let items = self.content.pages.get(page).map(|p| p.items.as_slice());
        let hit = |item: &&Item| matches!(&item.body, Body::Stroke(s) if is_in_loop(s, way));
        let hits = items.unwrap_or_default().iter().filter(hit);
        hits.map(|i| i.id.clone()).collect()
    }

    fn remember(&mut self, step: Step) {
        self.redo.clear();
        self.undo.push(step);
        if self.undo.len() > MAX_STEPS {
            self.undo.remove(0);
        }
    }

    /// Gives the step's items their content and returns the step that takes it back.
    fn swap(&mut self, mut step: Step) -> Step {
        if let Some(page) = self.content.pages.get_mut(&step.page) {
            let mut bodies: HashMap<&Id, &mut Body> = step
                .bodies
                .iter_mut()
                .map(|(id, body)| (&*id, body))
                .collect();
            for item in &mut page.items {
                if let Some(body) = bodies.get_mut(&item.id) {
                    std::mem::swap(&mut item.body, *body);
                    item.rev = item.rev.saturating_add(1);
                }
            }
        }
        step
    }

    /// Takes back the last change.
    pub fn undo(&mut self) -> Option<Changed> {
        let step = self.undo.pop()?;
        let back = self.swap(step);
        let changed = back.changed();
        self.redo.push(back);
        Some(changed)
    }

    /// Does the last undone change again.
    pub fn redo(&mut self) -> Option<Changed> {
        let step = self.redo.pop()?;
        let back = self.swap(step);
        let changed = back.changed();
        self.undo.push(back);
        Some(changed)
    }

    /// The picture or PDF file called `name`.
    pub fn media(&self, name: &str) -> Option<&Arc<[u8]>> {
        self.content.other.get(name)
    }

    /// Whether there is something to undo.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether there is something to redo.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Whether `other` is a version of the same note, so [`Self::merge`] makes sense.
    pub fn is_same_note(&self, other: &Notebook) -> bool {
        self.content.head.id == other.content.head.id
    }

    /// Adds what was written in `other`, a version of the same note from another device. Every
    /// stroke of both sides stays; the result is the same whichever side merges. Undo steps are
    /// forgotten, because they may no longer fit.
    pub fn merge(&mut self, other: Notebook) {
        self.undo.clear();
        self.redo.clear();
        let mine = &mut self.content;
        for entry in other.content.head.pages {
            match mine.head.pages.iter_mut().find(|e| e.id == entry.id) {
                None => mine.head.pages.push(entry),
                Some(old) => match entry.rev.cmp(&old.rev) {
                    Ordering::Greater => *old = entry,
                    Ordering::Less => {}
                    Ordering::Equal => {
                        old.deleted &= entry.deleted;
                        old.pos = old.pos.max(entry.pos);
                        keep_larger(&mut old.extra, entry.extra);
                    }
                },
            }
        }
        mine.head
            .pages
            .sort_by(|a, b| (a.pos, &a.id).cmp(&(b.pos, &b.id)));
        keep_larger(&mut mine.head.extra, other.content.head.extra);
        for (id, page) in other.content.pages {
            match mine.pages.get_mut(&id) {
                None => {
                    mine.pages.insert(id, page);
                }
                Some(old) => merge_page(old, page),
            }
        }
        for (name, data) in other.content.other {
            // Media is named after its content, so equal names mean equal data.
            let old = mine.other.entry(name).or_insert_with(|| data.clone());
            if *old < data {
                *old = data;
            }
        }
    }
}

/// Any fixed order will do, as long as both devices use the same.
fn by_text<T: serde::Serialize>(a: &T, b: &T) -> Ordering {
    let text = |v: &T| serde_json::to_string(v).unwrap_or_default();
    text(a).cmp(&text(b))
}

/// Brings together fields this version does not know: those of both sides stay.
fn keep_larger(mine: &mut Extra, theirs: Extra) {
    for (key, value) in theirs {
        match mine.get(&key) {
            Some(old) if by_text(old, &value) != Ordering::Less => {}
            _ => {
                mine.insert(key, value);
            }
        }
    }
}

fn merge_page(mine: &mut Page, theirs: Page) {
    let mut known: BTreeMap<Id, Item> = std::mem::take(&mut mine.items)
        .into_iter()
        .map(|i| (i.id.clone(), i))
        .collect();
    for item in theirs.items {
        match known.get_mut(&item.id) {
            None => {
                known.insert(item.id.clone(), item);
            }
            Some(old) => {
                let gone = |i: &Item| i.body.is_erased();
                let order = item
                    .rev
                    .cmp(&old.rev)
                    // Equally new: what was kept beats what was erased.
                    .then(gone(old).cmp(&gone(&item)))
                    .then_with(|| by_text(&item, old));
                if order == Ordering::Greater {
                    *old = item;
                }
            }
        }
    }
    (mine.width, mine.height) = (mine.width, mine.height).max((theirs.width, theirs.height));
    let paper = |b: &Background| (b.kind.clone(), b.spacing);
    match paper(&theirs.background).cmp(&paper(&mine.background)) {
        Ordering::Greater => mine.background = theirs.background,
        Ordering::Less => {}
        Ordering::Equal => keep_larger(&mut mine.background.extra, theirs.background.extra),
    }
    keep_larger(&mut mine.extra, theirs.extra);
    mine.items = known.into_values().collect();
    mine.items.sort_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)));
}
