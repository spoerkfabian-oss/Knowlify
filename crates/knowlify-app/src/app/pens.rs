//! Open pen notes: writing on them and saving them.

use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use knowlify_core::ink::{Background, Body, Changed, Clip, Id, InkError, Point, Transform};
use knowlify_core::vault::SavedPen;

use super::*;
use crate::lasso::{self, Frame, Pull};
use crate::pen_case::Held;
use crate::pen_view::MAX_TYPED;
use crate::typing::Typing;

/// A pen note in memory.
pub struct OpenPen {
    /// Its content.
    pub note: Box<Notebook>,
    /// Text that is being typed. Counts as a change; saving puts it into `note`.
    pub typing: Option<Typing>,
    /// What the file should contain.
    base: Arc<[u8]>,
    /// Counts the changes.
    edits: u64,
    /// The value of `edits` that is in the file.
    saved: u64,
    /// A save is on its way.
    pub saving: bool,
    /// Why the last save failed. It is not tried again by itself.
    pub problem: Option<String>,
    last_edit: f64,
}

/// Duplicates are put this far down and to the right, in 1/100 mm.
const COPY_SHIFT: f32 = 700.0;

impl OpenPen {
    fn new(note: Box<Notebook>, base: Arc<[u8]>) -> Self {
        OpenPen {
            note,
            typing: None,
            base,
            edits: 0,
            saved: 0,
            saving: false,
            problem: None,
            last_edit: 0.0,
        }
    }

    /// Whether something is not in the file yet.
    pub fn is_dirty(&self) -> bool {
        self.edits != self.saved
    }

    /// Whether closing the note now could lose something.
    pub(super) fn has_unsaved(&self) -> bool {
        self.saving || self.is_dirty()
    }

    pub(super) fn edited(&mut self, now: f64) {
        self.edits += 1;
        self.last_edit = now;
    }

    /// Puts the typed text into the note and ends typing. If that fails, both stay as they are.
    pub(super) fn end_typing(&mut self) {
        match self.put_typed() {
            Ok(()) => self.typing = None,
            Err(e) => self.problem = Some(e),
        }
    }

    fn put_typed(&mut self) -> Result<(), String> {
        match &mut self.typing {
            Some(typing) => typing.put(&mut self.note, milliseconds()),
            None => Ok(()),
        }
    }

    /// The note is changed by what another device wrote. The text being typed goes along.
    fn take_in(&mut self, change: impl FnOnce(&mut Notebook)) {
        let known = |open: &Self| open.typing.as_ref().and_then(|t| t.in_note(&open.note));
        let before = known(self);
        change(&mut self.note);
        let after = known(self);
        if before != after {
            self.typing.take_if(|typing| !typing.follow(after));
        }
    }

    /// The seconds until the note should save itself; `None` = nothing to save, or the user must decide.
    pub(super) fn wait(&self, now: f64) -> Option<f64> {
        let wants = self.is_dirty() && !self.saving && self.problem.is_none();
        wants.then_some(self.last_edit + AUTOSAVE_AFTER - now)
    }
}

/// What the pointer does on a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PenMove {
    /// It touches the page.
    Down(Id, Point),
    /// The lasso touches the page; a click chooses this.
    Loop(Id, Point, Option<Id>),
    /// The lasso takes hold of the chosen things.
    Grab(Pull),
    /// It is somewhere else on a page.
    On(Id, Point),
    /// It was lifted.
    Up,
    /// It was taken away; what it did does not count.
    Cancel,
}

/// Things copied with the lasso.
pub struct Copied {
    clip: Clip,
    frame: Frame,
    /// What other programs got.
    pub text: String,
}

/// Why a text on a page does not get longer.
const TOO_LONG: &str = "This text is too long for a page. Put it into a text note instead.";

/// What can be done with typed text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextStep {
    /// Type on this page: change the text that is there, or a new one at this place.
    Begin(Id, Option<Id>, [i32; 2]),
    /// The text is now this.
    Typed(String),
    /// The text is moved by this much, in 1/100 mm.
    Move([i32; 2]),
    /// Done.
    End,
    /// Give a text of a page these letters, without typing.
    Set(Id, Id, String),
}

/// What can be done with a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageStep {
    /// An empty one like it behind it.
    Add,
    /// One place up.
    Up,
    /// One place down.
    Down,
    /// Erase all strokes on it.
    EraseInk,
    /// Throw it away.
    Delete,
    /// Another paper.
    Paper {
        /// The new one.
        paper: Background,
        /// For all pages without a PDF, not only this one.
        everywhere: bool,
    },
}

/// Now, since 1970.
pub(super) fn milliseconds() -> i64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

impl App {
    /// The shown pen note.
    pub(crate) fn shown_pen(&self) -> Option<&OpenPen> {
        self.pens.get(self.pen.as_ref()?)
    }

    fn shown_pen_mut(&mut self) -> Option<&mut OpenPen> {
        self.pens.get_mut(self.pen.as_ref()?)
    }

    /// The pointer did something on the shown note.
    pub(super) fn draw(&mut self, what: PenMove, now: f64) {
        let Some(open) = self.pen.as_ref().and_then(|p| self.pens.get_mut(p)) else {
            return;
        };
        match what {
            PenMove::Down(page, point) => {
                open.end_typing();
                self.drawing = self.pen_case.start(page, point, &open.note, now);
            }
            PenMove::Loop(page, point, hit) => {
                open.end_typing();
                self.drawing = Some(Drawing::Loop {
                    page,
                    way: vec![[point.x as f32, point.y as f32]],
                    hit,
                    before: self.choice.take(),
                });
            }
            PenMove::Grab(pull) => self.drawing = Some(Drawing::Pull(pull)),
            PenMove::On(page, point) => {
                if let Some(drawing) = &mut self.drawing {
                    drawing.go_on(page, point, &open.note, now);
                }
            }
            PenMove::Up => {
                let done = self.drawing.take();
                if let Some(choice) = done.as_ref().and_then(|d| d.chosen(&open.note)) {
                    self.choice = Some(choice).filter(|c| !c.ids.is_empty());
                }
                match done.map(|d| d.finish(&mut open.note, milliseconds())) {
                    Some(Ok(true)) => open.edited(now),
                    Some(Ok(false)) | None => {}
                    Some(Err(e)) => self.notice = Some(format!("This was not written: {e}")),
                }
            }
            PenMove::Cancel => {
                if let Some(Drawing::Loop { before, .. }) = self.drawing.take() {
                    self.choice = before;
                }
            }
        }
    }

    /// Makes a clean shape if the pen is held still. Returns the seconds until that has to be asked again.
    pub(super) fn hold_pen(&mut self, now: f64) -> Option<f64> {
        let wait = self.drawing.as_ref()?.hold(now)?;
        if wait > 0.0 {
            return Some(wait);
        }
        let open = self.pens.get_mut(self.pen.as_ref()?)?;
        match self.drawing.take()?.snap(&mut open.note, milliseconds()) {
            Ok(Some(drawing)) => self.drawing = Some(drawing),
            Ok(None) => {
                open.edited(now);
                self.ctx.request_repaint();
            }
            Err(e) => self.notice = Some(format!("This was not written: {e}")),
        }
        None
    }

    /// Does something with what the lasso chose.
    pub(super) fn lasso(&mut self, step: LassoStep, now: f64) {
        self.drawing = None;
        let Some(open) = self.pen.as_ref().and_then(|p| self.pens.get_mut(p)) else {
            return;
        };
        let note = &mut open.note;
        let choice = self.choice.clone();
        let changed = match (step, choice) {
            (LassoStep::Nothing, _) => {
                self.choice = None;
                return;
            }
            (LassoStep::All(page), _) => {
                let pages = note.pages();
                let items = pages.iter().filter(|p| p.id == page);
                let items = items.flat_map(|p| p.items()).filter(|i| match &i.body {
                    Body::Stroke(_) | Body::Text(_) => true,
                    Body::Picture(p) => p.page.is_none(),
                    Body::Erased(_) | Body::Unknown(_) => false,
                });
                let ids: Vec<Id> = items.map(|i| i.id.clone()).collect();
                self.choice = (!ids.is_empty()).then_some(Choice { page, ids });
                return;
            }
            (LassoStep::Paste(page, [x, y]), _) => {
                let Some(copied) = &self.clip else { return };
                let [left, top, right, bottom] = copied.frame.map(|v| v as f32);
                let by = [
                    x as f32 - (left + right) / 2.0,
                    y as f32 - (top + bottom) / 2.0,
                ];
                // Something tall still begins on the page.
                let by = lasso::shift([by[0], by[1].max(-top)]);
                Self::put(note, &copied.clip, page, &by, &mut self.choice)
            }
            (_, None) => return,
            (LassoStep::Color(color), Some(c)) => note.recolor(&c.page, &c.ids, color),
            (LassoStep::Delete, Some(c)) => {
                self.choice = None;
                note.erase(&c.page, &c.ids)
            }
            (LassoStep::Duplicate([_, _, right, bottom]), Some(c)) => {
                let pages = note.pages();
                let Some(page) = pages.iter().find(|p| p.id == c.page) else {
                    return;
                };
                let free = (page.width as f32 - right as f32).clamp(0.0, COPY_SHIFT);
                // At the lower edge the copy goes up: below it, nobody could reach it.
                let lowest = page.height.map_or(f32::INFINITY, |h| h as f32);
                let is_low = bottom as f32 + COPY_SHIFT > lowest;
                let down = if is_low { -COPY_SHIFT } else { COPY_SHIFT };
                let by = lasso::shift([free, down]);
                let clip = note.copy(&c.page, &c.ids);
                Self::put(note, &clip, c.page, &by, &mut self.choice)
            }
            (LassoStep::Copy(frame), Some(c)) => {
                let pages = note.pages();
                let Some(page) = pages.iter().find(|p| p.id == c.page) else {
                    return;
                };
                let text = lasso::text_to_copy(page, &c.ids);
                self.ctx.copy_text(text.clone());
                let clip = note.copy(&c.page, &c.ids);
                self.clip = Some(Copied { clip, frame, text });
                return;
            }
        };
        match changed {
            Ok(Some(_)) => open.edited(now),
            Ok(None) => {}
            Err(e) => self.notice = Some(format!("This was not changed: {e}")),
        }
    }

    /// Puts copied things on `page` and chooses them.
    fn put(
        note: &mut Notebook,
        clip: &Clip,
        page: Id,
        by: &Transform,
        choice: &mut Option<Choice>,
    ) -> Result<Option<Changed>, InkError> {
        let ids = |note: &Notebook| -> Vec<Id> {
            let pages = note.pages();
            let page = pages.iter().filter(|p| p.id == page);
            page.flat_map(|p| p.items().map(|i| i.id.clone())).collect()
        };
        let before: HashSet<Id> = ids(note).into_iter().collect();
        let changed = note.paste(&page, clip, by, milliseconds())?;
        if changed.is_some() {
            let new = ids(note).into_iter().filter(|id| !before.contains(id));
            let ids = new.collect();
            *choice = Some(Choice { page, ids });
        }
        Ok(changed)
    }

    /// Takes something else into the hand. While typing, colour and size are those of the text.
    pub(super) fn pick_pen(&mut self, case: PenCase, now: f64) {
        let old = std::mem::replace(&mut self.pen_case, case);
        self.are_pens_new |= old.to_string() != self.pen_case.to_string();
        if case.held != Held::Lasso {
            self.choice = None;
        }
        let Some(open) = self.shown_pen_mut() else {
            return;
        };
        if case.held != Held::Text {
            open.end_typing();
            return;
        }
        let Some(typing) = &mut open.typing else {
            return;
        };
        typing.wants_keys.set(true); // the click took them away
        let pages = open.note.pages();
        let page = pages.iter().find(|p| p.id == typing.page);
        let spacing = page.and_then(|p| p.background.spacing).unwrap_or(0);
        if typing.restyle(Some(old.text), case.text, spacing) {
            open.edited(now);
        }
    }

    /// Something about typed text on the shown pen note.
    pub(super) fn type_text(&mut self, step: TextStep, now: f64) {
        let look = self.pen_case.text;
        let Some(open) = self.shown_pen_mut() else {
            return;
        };
        match step {
            TextStep::Begin(page, item, place) => {
                open.end_typing();
                if open.typing.is_some() {
                    return;
                }
                let pages = open.note.pages();
                let page = pages.iter().find(|p| p.id == page);
                let typing = page.and_then(|page| match item {
                    Some(item) => Typing::existing(page, &item),
                    None => Some(Typing::new(page, place, look)),
                });
                // Only its beginning is shown.
                if typing
                    .as_ref()
                    .is_some_and(|t| t.text.text.len() > MAX_TYPED)
                {
                    self.notice = Some(TOO_LONG.to_owned());
                } else {
                    open.typing = typing;
                }
            }
            TextStep::Typed(text) if text.len() > MAX_TYPED => {
                self.notice = Some(TOO_LONG.to_owned());
            }
            TextStep::Typed(text) => {
                if let Some(typing) = &mut open.typing {
                    typing.set(text);
                    typing.wants_keys.set(true);
                    open.edited(now);
                }
            }
            TextStep::Move(by) => {
                let pages = open.note.pages();
                let Some(typing) = &mut open.typing else {
                    return;
                };
                if let Some(page) = pages.iter().find(|p| p.id == typing.page) {
                    typing.shift(page, by);
                    typing.wants_keys.set(true);
                    open.edited(now);
                }
            }
            TextStep::End => open.end_typing(),
            TextStep::Set(page, item, text) => {
                open.end_typing();
                let pages = open.note.pages();
                let page = pages.iter().find(|p| p.id == page);
                let Some(mut typing) = page.and_then(|page| Typing::existing(page, &item)) else {
                    return;
                };
                typing.set(text);
                match typing.put(&mut open.note, milliseconds()) {
                    Ok(()) => open.edited(now),
                    Err(e) => self.notice = Some(format!("This was not written: {e}")),
                }
            }
        }
    }

    /// Does something with a page of the shown pen note.
    pub(super) fn change_page(&mut self, page: &Id, step: PageStep, now: f64) {
        self.drawing = None;
        let Some(open) = self.shown_pen_mut() else {
            return;
        };
        open.end_typing();
        let note = &mut open.note;
        let index = |note: &Notebook| note.pages().iter().position(|p| p.id == *page);
        let changed = match step {
            PageStep::Add => note.add_page_like(page, milliseconds()),
            PageStep::Up => Ok(note.shift_page(page, false)),
            PageStep::Down => Ok(note.shift_page(page, true)),
            PageStep::EraseInk => {
                let pages = note.pages();
                let items = pages
                    .iter()
                    .filter(|p| p.id == *page)
                    .flat_map(|p| p.items());
                let strokes = items.filter(|item| matches!(item.body, Body::Stroke(_)));
                let strokes = strokes.map(|item| (item.id.clone(), Vec::new())).collect();
                note.change(page, strokes, Vec::new(), milliseconds())
            }
            PageStep::Delete => Ok(note.delete_page(page)),
            PageStep::Paper {
                ref paper,
                everywhere,
            } => {
                let pages = note.pages();
                let all = pages.iter().filter(|p| !p.is_printed());
                let pages = if everywhere {
                    all.map(|p| p.id.clone()).collect()
                } else {
                    vec![page.clone()]
                };
                Ok(note.set_paper(&pages, paper))
            }
        };
        match changed {
            Ok(None) => {}
            Ok(Some(_)) => {
                let shown = match step {
                    PageStep::Add => index(note).map(|i| i + 1),
                    PageStep::Up | PageStep::Down => index(note),
                    PageStep::EraseInk | PageStep::Delete | PageStep::Paper { .. } => None,
                };
                let shown = shown.and_then(|i| note.pages().get(i).map(|p| p.id.clone()));
                open.edited(now);
                self.wanted_page.set(shown);
            }
            Err(e) => self.notice = Some(format!("The page was not changed: {e}")),
        }
    }

    /// Undo or redo on the shown pen note.
    pub(super) fn step_pen(&mut self, now: f64, redo: bool) {
        self.drawing = None;
        if let Some(open) = self.shown_pen_mut() {
            open.end_typing();
            let step = if redo { Notebook::redo } else { Notebook::undo };
            if step(&mut open.note).is_some() {
                open.edited(now);
            }
        }
    }

    /// Shows a pen note, or none, and saves the one shown before.
    pub(super) fn show_pen(&mut self, path: Option<NotePath>) {
        if self.pen == path {
            return;
        }
        self.drawing = None;
        self.choice = None;
        if let Some(open) = self.shown_pen_mut() {
            open.end_typing();
        }
        if let Some(old) = std::mem::replace(&mut self.pen, path) {
            self.save_pen(&old);
        }
        self.forget_pens();
    }

    /// Saves a pen note if it has changes and the last try did not fail.
    pub(super) fn save_pen(&mut self, path: &NotePath) {
        let Some(open) = self.pens.get_mut(path) else {
            return;
        };
        if !open.is_dirty() || open.saving || open.problem.is_some() {
            return;
        }
        if let Err(e) = open.put_typed() {
            open.problem = Some(e);
            return;
        }
        open.saving = true;
        let command = Command::SavePen {
            path: path.clone(),
            note: open.note.clone(),
            base: open.base.clone(),
            edits: open.edits,
        };
        self.send(command);
    }

    /// Like [`Self::save_pen`], also after a failure.
    pub(super) fn retry_pen(&mut self, path: &NotePath) {
        if let Some(open) = self.pens.get_mut(path) {
            open.problem = None;
        }
        self.save_pen(path);
    }

    /// Tries again to save notes that the user has left. Nobody sees a button for them.
    pub(super) fn retry_hidden_pens(&mut self) {
        let hidden = self
            .pens
            .iter()
            .filter(|(path, open)| open.problem.is_some() && self.pen.as_ref() != Some(path));
        let hidden: Vec<NotePath> = hidden.map(|(path, _)| path.clone()).collect();
        for path in hidden {
            self.retry_pen(&path);
        }
    }

    /// Notes that are neither shown nor waiting for their file need no memory.
    fn forget_pens(&mut self) {
        let shown = self.pen.as_ref();
        self.pens
            .retain(|path, open| shown == Some(path) || open.has_unsaved());
    }

    pub(super) fn take_saved_pen(
        &mut self,
        path: NotePath,
        edits: u64,
        result: Result<SavedPen, String>,
    ) {
        let Some(open) = self.pens.get_mut(&path) else {
            return;
        };
        open.saving = false;
        match result {
            Err(e) => {
                if self.pen.as_ref() != Some(&path) {
                    // Without a file it may have no tile that could show this.
                    self.notice = Some(format!("{path} is not saved yet. {e}"));
                }
                open.problem = Some(e);
            }
            Ok(done) => {
                open.base = done.bytes;
                open.saved = edits;
                if let Some(merged) = done.merged {
                    open.take_in(|note| note.merge(*merged));
                }
                if done.path != path {
                    self.rename_pen(path, done.path);
                }
            }
        }
        self.forget_pens();
    }

    /// The note had to be saved in another place.
    fn rename_pen(&mut self, from: NotePath, to: NotePath) {
        self.notice = Some(format!("{from} is now something else. Saved as {to}"));
        if self.pens.contains_key(&to) {
            return; // Also unsaved. The next save finds a free place for this one again.
        }
        if let Some(open) = self.pens.remove(&from) {
            self.pens.insert(to.clone(), open);
        }
        if self.pen.as_ref() == Some(&from) {
            self.pen = Some(to);
        }
    }

    pub(super) fn take_pen(
        &mut self,
        path: NotePath,
        result: Result<(Box<Notebook>, Arc<[u8]>), String>,
    ) {
        let wanted = self.loading.as_ref() == Some(&path);
        if !wanted && !self.pens.contains_key(&path) {
            return; // the user went on to another note
        }
        if wanted {
            self.loading = None;
        }
        let (note, bytes) = match result {
            Ok(read) => read,
            Err(e) => {
                self.notice = Some(format!("{path}: {e}"));
                return;
            }
        };
        match self.pens.get_mut(&path) {
            None => {
                self.pens.insert(path.clone(), OpenPen::new(note, bytes));
            }
            // A save compares with the file itself.
            Some(open) if open.saving || open.base == bytes => {}
            Some(open) if !open.is_dirty() => {
                open.take_in(|old| *old = *note);
                open.base = bytes;
            }
            Some(open) if note.is_same_note(&open.note) => {
                open.take_in(|old| old.merge(*note));
                open.base = bytes;
            }
            // The next save finds a place for both.
            Some(_) => {}
        }
        if wanted {
            self.current = None;
            self.show_pen(Some(path));
        }
    }
}
