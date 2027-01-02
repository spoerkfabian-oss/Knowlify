//! Typing text on a page of a pen note.

use std::cell::Cell;

use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::{Key, Rect, Ui};
use knowlify_core::ink::{Body, Changed, Id, Notebook, Page, TextBox};

use crate::app::{Action, TextStep};
use crate::lang::tr;
use crate::pen_case::Look;
use crate::pen_view::text_layout;

/// A box to tick at the beginning of a line, as on the tablet.
const OPEN_BOX: char = '\u{2610}';
const TICKED_BOX: char = '\u{2611}';

/// The text that is being typed. Until it is put into the note, only this has the last changes.
#[derive(Debug, Clone, PartialEq)]
pub struct Typing {
    /// Its page.
    pub page: Id,
    /// The text in the note that this will replace; `None` = a new one.
    pub item: Option<Id>,
    /// How it looks now.
    pub text: TextBox,
    /// The note does not have the last changes.
    is_new: bool,
    /// Where typing began. Names the field, which must stay the same if the text moves.
    began: [i32; 2],
    /// The field should get the keyboard.
    pub wants_keys: Cell<bool>,
}

impl Typing {
    /// Goes on with a text that `page` has.
    pub fn existing(page: &Page, item: &Id) -> Option<Self> {
        let item = page.items().find(|i| i.id == *item)?;
        let Body::Text(text) = &item.body else {
            return None;
        };
        Some(Typing {
            page: page.id.clone(),
            item: Some(item.id.clone()),
            text: text.clone(),
            is_new: false,
            began: [text.x, text.y],
            wants_keys: Cell::new(true),
        })
    }

    /// An empty text at this place of `page`. On ruled paper it begins at a line.
    pub fn new(page: &Page, [x, y]: [i32; 2], look: Look) -> Self {
        let width = i32::try_from(page.width).unwrap_or(i32::MAX);
        let margin = width / 25;
        let left = x.clamp(margin, (width / 5).saturating_mul(3).max(margin));
        let spacing = page.background.spacing.unwrap_or(0) as i32;
        let top = if spacing > 0 {
            y / spacing * spacing
        } else {
            y
        };
        let room = width.saturating_sub(left).saturating_sub(margin).max(1);
        let text = TextBox::new([left, top], room as u32, 1, [0, 0, 0, 255], String::new());
        let mut typing = Typing {
            page: page.id.clone(),
            item: None,
            text,
            is_new: false,
            began: [left, top],
            wants_keys: Cell::new(true),
        };
        typing.restyle(None, look, spacing as u32);
        typing
    }

    /// The user typed.
    pub fn set(&mut self, text: String) {
        self.text.text = text;
        self.is_new = true;
    }

    /// The text was moved by this much on `page`. It stays on the page, and a text that reaches to the
    /// margin still does.
    pub fn shift(&mut self, page: &Page, [x, y]: [i32; 2]) {
        /// Narrowest text.
        const NARROW: i32 = 2_000;
        let all = i32::try_from(page.width).unwrap_or(i32::MAX);
        let margin = all / 25;
        let width = i32::try_from(self.text.width).unwrap_or(i32::MAX);
        // One from the tablet may reach further.
        let old_edge = self.text.x.saturating_add(width);
        let edge = old_edge.max(all - margin);
        let reaches_margin = old_edge >= all - margin - 1;
        if x != 0 {
            let last = edge - if reaches_margin { NARROW } else { width };
            let last = last.max(self.text.x).max(0);
            self.text.x = self.text.x.saturating_add(x).clamp(0, last);
            if reaches_margin {
                self.text.width = (edge - self.text.x).max(1) as u32;
            }
        }
        let letters = i32::try_from(self.text.size).unwrap_or(i32::MAX);
        let bottom = page.height.and_then(|h| i32::try_from(h).ok());
        let bottom = bottom.unwrap_or(i32::MAX).saturating_sub(letters);
        self.text.y = self.text.y.saturating_add(y).clamp(0, bottom.max(0));
        self.is_new = true;
    }

    /// Another colour or size was picked, on paper whose lines are `spacing` apart (0 = no lines). What stays
    /// as in `old` is left alone. Returns whether something changed.
    pub fn restyle(&mut self, old: Option<Look>, new: Look, spacing: u32) -> bool {
        let is_other_color = old.is_none_or(|old| old.color != new.color);
        if is_other_color {
            let [r, g, b] = new.color;
            self.text.color = [r, g, b, 255];
        }
        let is_other_size = old.is_none_or(|old| old.size != new.size);
        if is_other_size {
            let size = new.size.letters();
            self.text.size = size;
            // On every line of the paper or every second one.
            self.text.line = (spacing > 0).then(|| (size * 5 / 4).div_ceil(spacing) * spacing);
        }
        self.is_new |= is_other_color || is_other_size;
        is_other_color || is_other_size
    }

    /// Puts it into the note; without letters it is erased. `now` is in milliseconds since 1970.
    pub fn put(&mut self, note: &mut Notebook, now: i64) -> Result<(), String> {
        if !self.is_new {
            return Ok(());
        }
        let is_empty = self.text.text.trim().is_empty();
        let body: Vec<Body> = (!is_empty)
            .then(|| Body::Text(self.text.clone()))
            .into_iter()
            .collect();
        // Another device may have erased it meanwhile. Then it comes back as a new one.
        let item = self.item.take();
        let old = item.filter(|id| note.item(&self.page, id.as_str()).is_some());
        let done = match &old {
            Some(id) => note.change(&self.page, vec![(id.clone(), body)], Vec::new(), now),
            None => note.change(&self.page, Vec::new(), body, now),
        };
        let added = match done.map_err(|e| e.to_string())? {
            Some(Changed::Items { items, .. }) => items.into_iter().next(),
            _ => None,
        };
        self.item = old.or(added).filter(|_| !is_empty);
        self.is_new = false;
        Ok(())
    }

    /// The text as `note` has it.
    pub fn in_note(&self, note: &Notebook) -> Option<TextBox> {
        match &note.item(&self.page, self.item.as_ref()?.as_str())?.body {
            Body::Text(text) => Some(text.clone()),
            _ => None,
        }
    }

    /// Another device changed the text to `theirs` (`None` = erased it). If it was changed here, too, both stay:
    /// this one becomes a new text below. Returns whether typing goes on.
    pub fn follow(&mut self, theirs: Option<TextBox>) -> bool {
        if self.is_new {
            self.item = None;
            if theirs.is_some() {
                let line = self.text.line.unwrap_or(self.text.size * 3 / 2);
                let lines = self.text.text.split('\n').count();
                let down = (line as usize).saturating_mul(lines);
                let down = i32::try_from(down).unwrap_or(i32::MAX);
                self.text.y = self.text.y.saturating_add(down);
            }
            return true;
        }
        let Some(theirs) = theirs else {
            return false;
        };
        self.text = theirs;
        true
    }

    /// The field to type in.
    pub fn field(&self) -> egui::Id {
        egui::Id::unique(("typing", self.page.as_str(), self.began))
    }
}

/// The byte at which the `at`th character begins.
fn byte_at(text: &str, at: usize) -> usize {
    text.char_indices().nth(at).map_or(text.len(), |(i, _)| i)
}

/// Goes on with a check list: after Enter in a line with a box, the next line gets one, too. `at` is the
/// cursor in `new`, in characters. Returns the text and cursor instead, if they differ.
fn continue_list(old: &str, new: &str, at: usize) -> Option<(String, usize)> {
    let end = byte_at(new, at);
    let before = new[..end].strip_suffix('\n')?;
    if old.len() + 1 != new.len() || !old.starts_with(before) || old[before.len()..] != new[end..] {
        return None; // more than one Enter, e.g. something pasted
    }
    let line = before.rsplit('\n').next()?;
    let rest = line.strip_prefix([OPEN_BOX, TICKED_BOX])?;
    if rest.trim().is_empty() {
        // Enter in an empty line ends the list.
        let start = before.len() - line.len();
        let text = format!("{}{}", &new[..start], &new[end..]);
        return Some((text, new[..start].chars().count()));
    }
    let text = format!("{}{OPEN_BOX} {}", &new[..end], &new[end..]);
    Some((text, at + 2))
}

/// Puts a box in front of the line with the cursor `at` (in characters), or takes it away.
fn toggle_box(text: &str, at: usize) -> (String, usize) {
    let start = text[..byte_at(text, at)].rfind('\n').map_or(0, |i| i + 1);
    let (before, line) = text.split_at(start);
    match line.strip_prefix([OPEN_BOX, TICKED_BOX]) {
        Some(rest) => {
            let short = rest.strip_prefix(' ').unwrap_or(rest);
            let gone = line.chars().count() - short.chars().count();
            let first = before.chars().count();
            (
                format!("{before}{short}"),
                at.saturating_sub(gone).max(first),
            )
        }
        None => (format!("{before}{OPEN_BOX} {line}"), at + 2),
    }
}

/// The text with the box ticked, or no longer, that begins the line with the character `at`; `None` if there is
/// none.
pub fn ticked(text: &str, at: usize) -> Option<String> {
    let start = text[..byte_at(text, at)].rfind('\n').map_or(0, |i| i + 1);
    let (before, line) = text.split_at(start);
    if let Some(rest) = line.strip_prefix(OPEN_BOX) {
        return Some(format!("{before}{TICKED_BOX}{rest}"));
    }
    let rest = line.strip_prefix(TICKED_BOX)?;
    Some(format!("{before}{OPEN_BOX}{rest}"))
}

/// Where the cursor of `field` belongs as soon as its text is `text`. Not at once: the field still has the old
/// text in this frame.
fn plan_cursor(ui: &Ui, field: egui::Id, text: &str, at: usize) {
    let plan = (text.to_owned(), at);
    ui.data_mut(|d| d.insert_temp(field.with("cursor"), plan));
}

/// Puts the cursor where [`plan_cursor`] wanted it, if the field has that text now.
fn put_cursor(ui: &Ui, field: egui::Id, text: &str) {
    let key = field.with("cursor");
    let plan: Option<(String, usize)> = ui.data(|d| d.get_temp(key));
    let Some((_, at)) = plan.filter(|plan| plan.0 == text) else {
        return;
    };
    ui.data_mut(|d| d.remove::<(String, usize)>(key));
    let mut state = TextEditState::load(ui.ctx(), field).unwrap_or_default();
    let range = CCursorRange::one(CCursor::new(at));
    state.cursor.set_char_range(Some(range));
    state.store(ui.ctx(), field);
}

/// What belongs to the text tool in the toolbar.
pub fn tools(ui: &mut Ui, typing: Option<&Typing>, actions: &mut Vec<Action>) {
    let Some(typing) = typing else {
        ui.weak(tr("Click on the page to type"));
        return;
    };
    let button = ui.button(tr("Check box"));
    if button.on_hover_text(tr("For a list to tick off")).clicked() {
        let field = typing.field();
        let cursor = TextEditState::load(ui.ctx(), field).and_then(|s| s.cursor.char_range());
        let end = typing.text.text.chars().count();
        let at = cursor.map_or(end, |c| usize::from(c.primary.index).min(end));
        let (text, at) = toggle_box(&typing.text.text, at);
        plan_cursor(ui, field, &text, at);
        actions.push(Action::Type(TextStep::Typed(text)));
    }
}

/// Draws the handle to move the text by, above `place` or below it if there is no room. Returns where it is.
fn handle(ui: &Ui, typing: &Typing, place: Rect, scale: f32, actions: &mut Vec<Action>) -> Rect {
    let size = egui::vec2(44.0, 20.0);
    let above = place.left_top() + egui::vec2(-4.0, -8.0 - size.y);
    let at = if above.y >= ui.clip_rect().top() {
        above
    } else {
        place.left_bottom() + egui::vec2(-4.0, 8.0)
    };
    let handle = Rect::from_min_size(at, size);
    let response = ui.interact(handle, typing.field().with("move"), egui::Sense::drag());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr("Move text")));
    let visuals = ui.visuals();
    ui.painter()
        .rect_filled(handle, 10.0, visuals.hyperlink_color);
    for i in -1..=1 {
        let dot = handle.center() + egui::vec2(i as f32 * 8.0, 0.0);
        ui.painter().circle_filled(dot, 2.0, visuals.window_fill);
    }
    if response.dragged() {
        let by = response.drag_delta() / scale;
        if by != egui::Vec2::ZERO {
            actions.push(Action::Type(TextStep::Move([by.x as i32, by.y as i32])));
        }
    }
    if response.drag_stopped() {
        // Letting go takes the keyboard from the field.
        typing.wants_keys.set(true);
        ui.ctx().request_repaint();
    }
    response
        .on_hover_cursor(egui::CursorIcon::Grab)
        .on_hover_text(tr("Drag to move the text"));
    handle
}

/// The field to type in, at `place` on the screen, `scale` points per 1/100 mm. Returns where its handle is.
pub fn field(
    ui: &mut Ui,
    typing: &Typing,
    place: Rect,
    scale: f32,
    dark: bool,
    is_menu_open: bool,
    actions: &mut Vec<Action>,
) -> Rect {
    let mut text = typing.text.text.clone();
    let mut look = typing.text.clone();
    let mut layout = |ui: &Ui, text: &dyn egui::TextBuffer, _: f32| {
        look.text = text.as_str().to_owned();
        text_layout(ui.painter(), &look, scale, dark)
    };
    let id = typing.field();
    let edit = egui::TextEdit::multiline(&mut text)
        .id(id)
        .frame(egui::Frame::NONE)
        .margin(0.0)
        .desired_rows(1)
        .desired_width(place.width())
        .layouter(&mut layout);
    put_cursor(ui, id, &typing.text.text);
    let line = egui::Stroke::new(1.0, ui.visuals().hyperlink_color);
    let around = place.expand(4.0);
    ui.painter()
        .rect_stroke(around, 3.0, line, egui::StrokeKind::Outside);
    let response = ui.put(place, edit);
    if response.changed() {
        let cursor = TextEditState::load(ui.ctx(), id).and_then(|s| s.cursor.char_range());
        let at = cursor.map_or(0, |c| usize::from(c.primary.index));
        if let Some((better, at)) = continue_list(&typing.text.text, &text, at) {
            text = better;
            plan_cursor(ui, id, &text, at);
        }
        actions.push(Action::Type(TextStep::Typed(text)));
    }
    if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
        actions.push(Action::Type(TextStep::End));
    } else if !is_menu_open && typing.wants_keys.take() {
        response.request_focus();
    }
    handle(ui, typing, place, scale, actions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enter_goes_on_with_a_check_list() {
        let enter = |old: &str, at: usize| {
            let end = byte_at(old, at);
            let new = format!("{}\n{}", &old[..end], &old[end..]);
            continue_list(old, &new, at + 1)
        };
        assert_eq!(enter("☐ Äpfel", 7), Some(("☐ Äpfel\n☐ ".into(), 10)));
        assert_eq!(enter("☑ a\nb", 3), Some(("☑ a\n☐ \nb".into(), 6)));
        assert_eq!(enter("☐ a\n☐ ", 6), Some(("☐ a\n".into(), 4)), "ends it");
        assert_eq!(enter("a", 1), None);
        assert_eq!(continue_list("☐ a", "☐ a\nb\n", 6), None, "pasted");
        assert_eq!(continue_list("☐ ab", "☐ a", 3), None);
    }

    #[test]
    fn a_moved_text_stays_on_the_page() {
        let note = Notebook::new().unwrap();
        let page = note.pages()[0];
        let look = crate::pen_case::PenCase::default().text;
        let mut typing = Typing::new(page, [3_000, 3_000], look);
        let right = |t: &Typing| t.text.x + t.text.width as i32;
        let (edge, top) = (right(&typing), typing.text.y);
        typing.shift(page, [1_000, 500]);
        assert_eq!([typing.text.x, typing.text.y], [4_000, top + 500]);
        assert_eq!(right(&typing), edge);
        typing.shift(page, [i32::MAX, i32::MAX]);
        assert_eq!(right(&typing), edge);
        typing.shift(page, [i32::MIN, i32::MIN]);
        assert_eq!([typing.text.x, typing.text.y], [0, 0]);
        // Straight down changes nothing else, also for one that reaches further.
        (typing.text.x, typing.text.width) = (19_500, 1_500);
        typing.shift(page, [0, 100]);
        assert_eq!((typing.text.x, typing.text.width), (19_500, 1_500));
        typing.text.x = 0;
        // One that does not reach to the margin keeps its width.
        typing.text.width = 5_000;
        typing.shift(page, [i32::MAX, 0]);
        assert_eq!((typing.text.width, right(&typing)), (5_000, edge));
    }

    #[test]
    fn boxes_come_and_go_and_are_ticked() {
        assert_eq!(toggle_box("a\nöb", 4), ("a\n☐ öb".into(), 6));
        assert_eq!(toggle_box("a\n☐ öb", 6), ("a\nöb".into(), 4));
        assert_eq!(toggle_box("☑", 0), (String::new(), 0));
        assert_eq!(ticked("a\n☐ b", 3).as_deref(), Some("a\n☑ b"));
        assert_eq!(ticked("☑ b", 0).as_deref(), Some("☐ b"));
        assert_eq!(ticked("b ☐", 2), None);
    }
}
