//! An open pen note: writing, erasing, undo and redo, and bringing two versions together.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use super::file::{Content, Head, InkError, Media, PageEntry};
use super::model::{Background, Body, Extra, Id, Item, Page, Picture, Stroke};
use super::select::erased;

/// Undo steps kept.
const MAX_STEPS: usize = 1000;

/// Bytes of all pictures and PDFs in a note; leaves room for the writing in the largest file.
const MAX_MEDIA: usize = 200 * 1024 * 1024;

/// Free places between two pages, so that a new one between them changes no other.
const PAGE_GAP: i64 = 1 << 20;

/// One change. Doing it swaps what it holds with what is there, and so makes the way back.
#[derive(Debug, Clone, PartialEq)]
enum Step {
    /// Items of a page and their content.
    Items { page: Id, bodies: Vec<(Id, Body)> },
    /// Pages with their place and whether they are deleted.
    Pages(Vec<(Id, i64, bool)>),
    /// Pages with their paper.
    Paper(Vec<(Id, Background)>),
}

/// What a change did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Changed {
    /// Items of a page appeared, disappeared or changed.
    Items {
        /// Their page.
        page: Id,
        /// The items.
        items: Vec<Id>,
        /// All of them are strokes.
        only_strokes: bool,
    },
    /// Pages or their paper.
    Pages,
}

impl Step {
    /// What this step did, if it is the way back.
    fn changed(&self, content: &Content) -> Changed {
        let Step::Items { page, bodies } = self else {
            return Changed::Pages;
        };
        let is_ink = |body: &Body| matches!(body, Body::Stroke(_) | Body::Erased(_));
        let items: HashSet<&Id> = bodies.iter().map(|(id, _)| id).collect();
        let now = content.pages.get(page).map(|p| p.items.as_slice());
        let mut now = now
            .unwrap_or_default()
            .iter()
            .filter(|i| items.contains(&i.id));
        Changed::Items {
            page: page.clone(),
            items: bodies.iter().map(|(id, _)| id.clone()).collect(),
            only_strokes: bodies.iter().all(|(_, body)| is_ink(body))
                && now.all(|i| is_ink(&i.body)),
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

impl NewPage {
    /// The page, made at the time `at`.
    fn make(self, at: i64) -> Result<Page, InkError> {
        let mut page = Page::endless(Id::random()?);
        page.width = self.width;
        page.height = self.height;
        page.background = self.background;
        for (above, body) in (0..).zip(self.items) {
            page.items.push(Item {
                id: Id::random()?,
                rev: 1,
                at: at.saturating_add(above),
                body,
            });
        }
        Ok(page)
    }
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
            let page = new.make(at)?;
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
        let entries = self.entries().into_iter();
        entries
            .filter_map(|e| self.content.pages.get(&e.id))
            .collect()
    }

    /// What is on a page, also if that was thrown away.
    pub fn item(&self, page: &Id, id: &str) -> Option<&Item> {
        let mut items = self.content.pages.get(page)?.items();
        items.find(|i| i.id.as_str() == id)
    }

    fn page_mut(&mut self, page: &Id) -> Result<&mut Page, InkError> {
        self.content.pages.get_mut(page).ok_or(InkError::NoPage)
    }

    /// Brings a page back that was thrown away, because something is written on it: writing is never
    /// put where nobody sees it.
    fn revive(&mut self, page: &Id) {
        let entry = self.content.head.pages.iter_mut().find(|e| e.id == *page);
        if let Some(entry) = entry.filter(|e| e.deleted) {
            entry.deleted = false;
            entry.rev = entry.rev.saturating_add(1);
        }
    }

    /// Puts a stroke on top of everything on the page. `now` is in milliseconds since 1970. A page thrown
    /// away comes back.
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
        self.revive(page);
        self.remember(Step::Items {
            page: page.clone(),
            bodies: vec![(id.clone(), erased())],
        });
        Ok(id)
    }

    /// Does a step that was not done before.
    fn act(&mut self, step: Step) -> Changed {
        let back = self.swap(step);
        let changed = back.changed(&self.content);
        self.remember(back);
        changed
    }

    /// The entries of the pages that are there, in order.
    fn entries(&self) -> Vec<&PageEntry> {
        let head = self.content.head.pages.iter();
        let mut list: Vec<_> = head
            .filter(|e| !e.deleted && self.content.pages.contains_key(&e.id))
            .collect();
        list.sort_by_key(|e| (e.pos, &e.id));
        list
    }

    /// The place for `count` pages before the page number `index`; `None` if there is no room.
    fn room(entries: &[&PageEntry], index: usize, count: usize) -> Option<Vec<i64>> {
        let count = i64::try_from(count).ok()?;
        let before = index.checked_sub(1).and_then(|i| entries.get(i));
        let (first, step) = match (before, entries.get(index)) {
            (Some(a), Some(b)) => {
                let step = b.pos.checked_sub(a.pos)? / (count + 1);
                (a.pos.checked_add(step)?, step)
            }
            (Some(a), None) => (a.pos.checked_add(PAGE_GAP)?, PAGE_GAP),
            (None, Some(b)) => (b.pos.checked_sub(PAGE_GAP.checked_mul(count)?)?, PAGE_GAP),
            (None, None) => (0, PAGE_GAP),
        };
        first.checked_add(step.checked_mul(count)?)?;
        (step > 0).then(|| (0..count).map(|i| first + i * step).collect())
    }

    /// Puts pages between the page `after` and the next one (`None` = at the beginning).
    fn place(&self, after: Option<&Id>, ids: Vec<Id>) -> Vec<(Id, i64, bool)> {
        let entries = self.entries();
        let others: Vec<_> = entries
            .into_iter()
            .filter(|e| !ids.contains(&e.id))
            .collect();
        // Works also if the page `after` was thrown away in the meantime.
        let after = after.and_then(|after| self.content.head.pages.iter().find(|e| e.id == *after));
        let index = after.map_or(0, |a| {
            others.partition_point(|e| (e.pos, &e.id) <= (a.pos, &a.id))
        });
        match Self::room(&others, index, ids.len()) {
            Some(places) => ids
                .into_iter()
                .zip(places)
                .map(|(id, pos)| (id, pos, false))
                .collect(),
            None => {
                let mut order: Vec<Id> = others.iter().map(|e| e.id.clone()).collect();
                order.splice(index..index, ids);
                let places = (0..).step_by(PAGE_GAP as usize);
                order
                    .into_iter()
                    .zip(places)
                    .map(|(id, pos)| (id, pos, false))
                    .collect()
            }
        }
    }

    /// Puts new pages behind the page `after` (`None` = at the beginning), in one undo step. If the note is
    /// only one page with nothing on it and `replace_empty` is set, they take its place. `now` is in
    /// milliseconds since 1970.
    pub fn insert_pages(
        &mut self,
        after: Option<&Id>,
        pages: Vec<NewPage>,
        replace_empty: bool,
        now: i64,
    ) -> Result<Changed, InkError> {
        let empty = match self.pages()[..] {
            [only] if replace_empty && !pages.is_empty() && only.items().next().is_none() => {
                Some(only.id.clone())
            }
            _ => None,
        };
        let mut made = Vec::new();
        for new in pages {
            made.push(new.make(now)?);
        }
        let ids: Vec<Id> = made.iter().map(|p| p.id.clone()).collect();
        for page in made {
            self.content.head.pages.push(PageEntry {
                id: page.id.clone(),
                pos: 0,
                rev: 0,
                // Appears when the step is done.
                deleted: true,
                extra: serde_json::Map::new(),
            });
            self.content.pages.insert(page.id.clone(), page);
        }
        let mut step = self.place(after, ids);
        if let Some(empty) = empty {
            let pos = step.iter().position(|(id, ..)| *id == empty);
            let pos = pos.map(|i| step.remove(i).1);
            let old = self.entries().first().map(|e| e.pos);
            step.extend(pos.or(old).map(|pos| (empty, pos, true)));
        }
        Ok(self.act(Step::Pages(step)))
    }

    /// Puts all pages of a PDF behind the page `after`, or in the place of an empty note if `replace_empty` is
    /// set. `sizes` has the width and height of each page.
    pub fn insert_pdf(
        &mut self,
        after: &Id,
        pdf: Media,
        sizes: &[[u32; 2]],
        replace_empty: bool,
        now: i64,
    ) -> Result<Changed, InkError> {
        let name = self.add_media(pdf)?;
        let page = |(number, [width, height]): (u32, &[u32; 2])| {
            let mut picture = Picture::new([0, 0], [*width, *height], name.clone());
            picture.page = Some(number);
            NewPage {
                width: *width,
                height: Some(*height),
                background: Background::blank(),
                items: vec![Body::Picture(picture)],
            }
        };
        let pages = (0..).zip(sizes).map(page).collect();
        self.insert_pages(Some(after), pages, replace_empty, now)
    }

    /// Moves a page behind the page `after` (`None` = to the beginning).
    pub fn move_page(&mut self, page: &Id, after: Option<&Id>) -> Option<Changed> {
        let is_there = self.entries().iter().any(|e| e.id == *page);
        (is_there && after != Some(page)).then(|| {
            let step = self.place(after, vec![page.clone()]);
            self.act(Step::Pages(step))
        })
    }

    /// Puts an empty page of the same size and paper behind the page `after`.
    pub fn add_page_like(&mut self, after: &Id, now: i64) -> Result<Option<Changed>, InkError> {
        let pages = self.pages();
        let Some(like) = pages.iter().find(|p| p.id == *after) else {
            return Ok(None);
        };
        let page = NewPage {
            width: like.width,
            height: like.height,
            background: like.background.clone(),
            items: Vec::new(),
        };
        self.insert_pages(Some(after), vec![page], false, now)
            .map(Some)
    }

    /// Moves a page one place up or down.
    pub fn shift_page(&mut self, page: &Id, down: bool) -> Option<Changed> {
        let ids: Vec<Id> = self.pages().iter().map(|p| p.id.clone()).collect();
        let place = ids.iter().position(|id| id == page)?;
        let after = if down {
            Some(ids.get(place + 1)?)
        } else {
            let before = place.checked_sub(1)?;
            before.checked_sub(1).map(|i| &ids[i])
        };
        self.move_page(page, after)
    }

    /// Throws a page away. The last one stays: a note has at least one page.
    pub fn delete_page(&mut self, page: &Id) -> Option<Changed> {
        let entries = self.entries();
        let entry = entries.iter().find(|e| e.id == *page)?;
        let step = Step::Pages(vec![(page.clone(), entry.pos, true)]);
        (entries.len() > 1).then(|| self.act(step))
    }

    /// Gives these pages another paper.
    pub fn set_paper(&mut self, pages: &[Id], paper: &Background) -> Option<Changed> {
        let look = |b: &Background| (b.kind.clone(), b.spacing, b.color);
        let differs = |p: &Page| look(&p.background) != look(paper);
        let old = pages.iter().filter_map(|id| self.content.pages.get(id));
        let step: Vec<_> = old
            .filter(|p| differs(p))
            .map(|p| (p.id.clone(), paper.clone()))
            .collect();
        (!step.is_empty()).then(|| self.act(Step::Paper(step)))
    }

    /// Adds a picture or PDF and returns its name for a [`super::Picture`]. Refused if the note could then
    /// no longer be saved.
    pub fn add_media(&mut self, media: Media) -> Result<String, InkError> {
        let Media { name, data } = media;
        let other = &mut self.content.other;
        if !other.contains_key(&name) {
            let all: usize = other.values().map(|d| d.len()).sum();
            if all.saturating_add(data.len()) > MAX_MEDIA {
                return Err(InkError::TooMuchMedia);
            }
            other.insert(name.clone(), data);
        }
        Ok(name)
    }

    /// Changes items in one undo step: puts others in the place of some (none = erased) and `add` on
    /// top of the page. An item replaced by exactly one stays the same item, so that two devices
    /// changing it do not end up with two. Items already gone stay gone. `None` if nothing changed. A
    /// page thrown away comes back if something is written on it.
    pub fn change(
        &mut self,
        page: &Id,
        replace: Vec<(Id, Vec<Body>)>,
        add: Vec<Body>,
        now: i64,
    ) -> Result<Option<Changed>, InkError> {
        let items = &mut self.page_mut(page)?.items;
        let top = items.last().map_or(i64::MIN, |i| i.at);
        let mut bodies = Vec::new();
        let mut new = Vec::new();
        let there = items.iter().filter(|i| !i.body.is_erased());
        let there: HashMap<Id, i64> = there.map(|i| (i.id.clone(), i.at)).collect();
        for (id, mut others) in replace {
            let Some(&at) = there.get(&id) else {
                continue;
            };
            if others.len() == 1 {
                bodies.extend(others.pop().map(|body| (id, body)));
                continue;
            }
            // The same time keeps them between the same neighbours.
            new.extend(others.into_iter().map(|b| (at, b)));
            bodies.push((id, erased()));
        }
        let above = now.max(top.saturating_add(1));
        new.extend((0..).zip(add).map(|(i, b)| (above.saturating_add(i), b)));
        for (at, body) in new {
            let id = Id::random()?;
            // Appears when the step is done.
            items.push(Item {
                id: id.clone(),
                rev: 0,
                at,
                body: erased(),
            });
            bodies.push((id, body));
        }
        items.sort_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)));
        if bodies.is_empty() {
            return Ok(None);
        }
        if bodies.iter().any(|(_, body)| !body.is_erased()) {
            self.revive(page);
        }
        let page = page.clone();
        Ok(Some(self.act(Step::Items { page, bodies })))
    }

    fn remember(&mut self, step: Step) {
        self.redo.clear();
        self.undo.push(step);
        if self.undo.len() > MAX_STEPS {
            self.undo.remove(0);
        }
    }

    /// Does the step and returns the one that takes it back.
    fn swap(&mut self, mut step: Step) -> Step {
        let content = &mut self.content;
        match &mut step {
            Step::Items { page, bodies } => {
                let mut bodies: HashMap<&Id, &mut Body> =
                    bodies.iter_mut().map(|(id, body)| (&*id, body)).collect();
                let items = content.pages.get_mut(page).map(|p| &mut p.items);
                for item in items.into_iter().flatten() {
                    if let Some(body) = bodies.get_mut(&item.id) {
                        std::mem::swap(&mut item.body, *body);
                        item.rev = item.rev.saturating_add(1);
                    }
                }
            }
            Step::Pages(pages) => {
                for (id, pos, deleted) in pages {
                    if let Some(entry) = content.head.pages.iter_mut().find(|e| e.id == *id) {
                        std::mem::swap(&mut entry.pos, pos);
                        std::mem::swap(&mut entry.deleted, deleted);
                        entry.rev = entry.rev.saturating_add(1);
                    }
                }
            }
            Step::Paper(pages) => {
                for (id, paper) in pages {
                    if let Some(page) = content.pages.get_mut(id) {
                        std::mem::swap(&mut page.background, paper);
                        page.background.rev = paper.rev.saturating_add(1);
                    }
                }
            }
        }
        step
    }

    /// Takes back the last change.
    pub fn undo(&mut self) -> Option<Changed> {
        let step = self.undo.pop()?;
        let back = self.swap(step);
        let changed = back.changed(&self.content);
        self.redo.push(back);
        Some(changed)
    }

    /// Does the last undone change again.
    pub fn redo(&mut self) -> Option<Changed> {
        let step = self.redo.pop()?;
        let back = self.swap(step);
        let changed = back.changed(&self.content);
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
    /// stroke of both sides stays, and a page thrown away on one side comes back if the other side wrote on
    /// it; the result is the same whichever side merges. Undo steps are
    /// forgotten, because they may no longer fit.
    pub fn merge(&mut self, other: Notebook) {
        self.undo.clear();
        self.redo.clear();
        let mine = &mut self.content;
        for mut entry in other.content.head.pages {
            if let Some(old) = mine.head.pages.iter_mut().find(|e| e.id == entry.id) {
                let pages = (
                    mine.pages.get(&entry.id),
                    other.content.pages.get(&entry.id),
                );
                if let (Some(here), Some(there)) = pages {
                    let is_missed = (old.deleted && !entry.deleted && has_news(there, here))
                        || (!old.deleted && entry.deleted && has_news(here, there));
                    if is_missed {
                        // Newer than both, so that it also comes back on the third device.
                        let rev = old.rev.max(entry.rev).saturating_add(1);
                        old.deleted = false;
                        entry.deleted = false;
                        old.pos = match entry.rev.cmp(&old.rev) {
                            Ordering::Greater => entry.pos,
                            Ordering::Less => old.pos,
                            Ordering::Equal => old.pos.max(entry.pos),
                        };
                        (old.rev, entry.rev) = (rev, rev);
                        entry.pos = old.pos;
                    }
                }
            }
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

/// Whether something was written on the page `new` that `old` does not know.
fn has_news(new: &Page, old: &Page) -> bool {
    let known: HashMap<&Id, u64> = old.items.iter().map(|i| (&i.id, i.rev)).collect();
    new.items()
        .any(|i| known.get(&i.id).is_none_or(|rev| i.rev > *rev))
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
    let paper = |b: &Background| (b.rev, b.kind.clone(), b.spacing, b.color);
    match paper(&theirs.background).cmp(&paper(&mine.background)) {
        Ordering::Greater => mine.background = theirs.background,
        Ordering::Less => {}
        Ordering::Equal => keep_larger(&mut mine.background.extra, theirs.background.extra),
    }
    keep_larger(&mut mine.extra, theirs.extra);
    mine.items = known.into_values().collect();
    mine.items.sort_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)));
}
