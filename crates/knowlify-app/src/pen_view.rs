//! Shows a pen note and tells what the pointer does on it.

use std::sync::Arc;

use egui::emath::Rot2;
use egui::{pos2, vec2, Color32, Galley, Pos2, Rect, Shape, Stroke as Line, Ui, Vec2};
use knowlify_core::ink::{
    Body, Id, Notebook, Page, Picture, Point, Rubber, Stroke, TextBox, Tool, A4_WIDTH,
};
use knowlify_core::path::NotePath;

use crate::app::{Action, PenMove, TextStep};
use crate::curve::bent;
use crate::lang::tr;
use crate::lasso::{self, Choice, Grip, Pull};
use crate::pen_case::{evened, Drawing, Held, PenCase};
use crate::pictures::{self, Pictures};
use crate::typing::{self, Typing};

/// Widest page on the screen.
const MAX_WIDTH: f32 = 900.0;
/// Thinnest line on the screen.
const MIN_WIDTH: f32 = 1.0;
/// Notches in a bent line that nobody sees, in points. Rounding every joint would double the work.
const MAX_GAP: f32 = 0.3;
/// Widths that differ less look the same, in points.
const SAME_WIDTH: f32 = 0.1;
const SAME_OPACITY: f32 = 0.02;
/// How close to a stroke a click with the lasso chooses it, in points.
const CLICK_RADIUS: f32 = 5.0;
/// Pages with fewer points per 1/100 mm are too small to see how a line bends and changes its width.
const SMALL: f32 = 0.01;
/// Gap between two pages.
const GAP: f32 = 12.0;
/// Space below the last line of an endless page, in 1/100 mm.
const ENDLESS_REST: i32 = 5_000;
/// Space below typed text that is longer than its page, in 1/100 mm.
const TEXT_REST: i32 = 500;
/// Longest page on the screen, in its widths.
const MAX_HEIGHT: f32 = 500.0;
/// The brightest ink on dark paper: a soft white that does not glare. The same as on the tablet.
const MAX_LIGHT: f32 = 0.93;

/// Pressure of a mouse and of pens that do not tell theirs, as in [`Point`].
const USUAL_PRESSURE: i32 = 700;

/// The hand that writes.
pub struct Hand<'a> {
    /// What it holds.
    pub case: &'a PenCase,
    /// What it is doing.
    pub drawing: Option<&'a Drawing>,
    /// The text that is being typed.
    pub typing: Option<&'a Typing>,
    /// What is chosen with the lasso.
    pub choice: Option<&'a Choice>,
    /// A page to scroll to.
    pub wanted: Option<Id>,
    /// A menu was open when this frame began: a press beside it only closes it.
    pub is_menu_open: bool,
}

/// A page on the screen.
struct Sheet<'a> {
    page: &'a Page,
    place: Rect,
    /// Points on the screen per 1/100 mm.
    scale: f32,
}

impl Sheet<'_> {
    /// Where a text is on the screen, and its letters.
    fn text_place(&self, ui: &Ui, text: &TextBox) -> (Rect, Arc<Galley>) {
        let letters = text_layout(ui.painter(), text, self.scale, false);
        let corner = self.place.min + vec2(text.x as f32, text.y as f32) * self.scale;
        let size = vec2(text.width as f32 * self.scale, letters.size().y);
        (Rect::from_min_size(corner, size), letters)
    }

    /// What a click with the text tool means.
    fn type_at(&self, ui: &Ui, at: Pos2, typing: Option<&Typing>) -> TextStep {
        let page = self.page.id.clone();
        for item in self.page.items().collect::<Vec<_>>().into_iter().rev() {
            let Body::Text(text) = &item.body else {
                continue;
            };
            let (place, letters) = self.text_place(ui, text);
            // To the right of short lines the page is free.
            let place = place.with_max_x(place.left() + letters.size().x);
            if !place.expand(8.0).contains(at) {
                continue;
            }
            let from = at - place.min;
            if from.x < text.size as f32 * self.scale * 1.2 {
                let letter = letters.cursor_from_pos(vec2(0.0, from.y)).index;
                if let Some(text) = typing::ticked(&text.text, letter.into()) {
                    return TextStep::Set(page, item.id.clone(), text);
                }
            }
            return TextStep::Begin(page, Some(item.id.clone()), [0, 0]);
        }
        match typing {
            Some(_) => TextStep::End,
            None => {
                let point = self.point(at, 0);
                TextStep::Begin(page, None, [point.x, point.y])
            }
        }
    }

    /// What a click with the lasso chooses: a text, a stroke or a picture, whichever lies on top of that.
    fn item_at(&self, ui: &Ui, at: Pos2) -> Option<Id> {
        let point = self.point(at, 0);
        let way = [point.x as f32, point.y as f32];
        let rubber = Rubber {
            from: way,
            to: way,
            radius: CLICK_RADIUS / self.scale,
        };
        let rank = |body: &Body| match body {
            Body::Text(text) => {
                let (place, letters) = self.text_place(ui, text);
                let place = place.with_max_x(place.left() + letters.size().x);
                place.contains(at).then_some(2)
            }
            Body::Stroke(stroke) => rubber.cut(stroke).map(|_| 1),
            Body::Picture(p) if p.page.is_none() => {
                let size = vec2(p.width as f32, p.height as f32) * self.scale;
                let corner = self.place.min + vec2(p.x as f32, p.y as f32) * self.scale;
                let place = Rect::from_min_size(corner, size);
                let turn = Rot2::from_angle((p.angle as f32 / 100.0).to_radians());
                let on_it = place.center() + turn.inverse() * (at - place.center());
                place.contains(on_it).then_some(0)
            }
            _ => None,
        };
        let hits = self.page.items().filter_map(|i| Some((rank(&i.body)?, i)));
        hits.max_by_key(|(rank, _)| *rank)
            .map(|(_, i)| i.id.clone())
    }

    /// What a press with the lasso means.
    fn lasso_at(&self, ui: &Ui, at: Pos2, choice: Option<&Choice>) -> PenMove {
        let point = self.point(at, 0);
        let framed = choice.and_then(|c| Some((c, lasso::frame(ui, self.page, c)?)));
        let grip = framed.and_then(|(choice, frame)| {
            let grip = lasso::grip_at(at, frame, self.place.min, self.scale)?;
            Some((choice.clone(), grip, frame.0))
        });
        let Some((choice, grip, frame)) = grip else {
            return PenMove::Loop(self.page.id.clone(), point, self.item_at(ui, at));
        };
        let size = self.place.size() / self.scale;
        PenMove::Grab(Pull {
            choice,
            grip,
            frame,
            page_size: [size.x as i32, size.y as i32],
            from: [point.x, point.y],
            to: [point.x, point.y],
        })
    }

    /// The place on the page, or the closest one on it.
    fn point(&self, at: Pos2, pressure: i32) -> Point {
        let at = (at - self.place.min) / self.scale;
        let bottom = self.page.height.map_or(f32::INFINITY, |h| h as f32);
        Point {
            x: at.x.clamp(0.0, self.page.width as f32) as i32,
            y: at.y.clamp(0.0, bottom) as i32,
            pressure,
            time: 0,
        }
    }
}

/// Where the window remembers the page in its middle.
fn shown_page() -> egui::Id {
    egui::Id::unique("shown page")
}

/// Frames until the window has scrolled to a page.
const SETTLING: u8 = 4;

/// The page the user touched last or was led to, where the note is scrolled to, and for how many frames
/// that may still change. It counts until the user scrolls on.
type Chosen = Option<(Id, f32, u8)>;

/// Where the window remembers it.
fn chosen_page() -> egui::Id {
    egui::Id::unique("chosen page")
}

/// The page of `note` that was touched last, or else the one in the middle of the window.
pub fn page_in_view<'a>(ui: &Ui, note: &'a Notebook) -> Option<&'a Page> {
    let shown: Option<Id> = ui.data(|d| d.get_temp(shown_page()));
    let pages = note.pages();
    let page = pages.iter().find(|p| Some(&p.id) == shown.as_ref());
    page.or(pages.first()).copied()
}

/// Draws the pages of `note` below each other. `path` keeps the places of the notes apart. [`Pictures::begin`]
/// comes before it.
pub fn show(
    ui: &mut Ui,
    path: &NotePath,
    note: &Notebook,
    pictures: &mut Pictures,
    hand: &Hand,
    actions: &mut Vec<Action>,
) {
    egui::ScrollArea::vertical()
        .id_salt(path.as_str())
        .auto_shrink(false)
        .show_viewport(ui, |ui, visible| {
            let room = ui.available_width();
            let width = room.min(MAX_WIDTH);
            let corner = ui.max_rect().min + vec2((room - width) / 2.0, 0.0);
            let mut top = 0.0;
            let mut sheets = Vec::new();
            let middle = visible.center().y;
            let mut chosen: Chosen = ui.data(|d| d.get_temp(chosen_page())).flatten();
            chosen.take_if(|(_, y, settling)| *settling == 0 && (*y - visible.min.y).abs() > 1.0);
            if let Some((_, y, settling)) = &mut chosen {
                *y = visible.min.y;
                *settling = settling.saturating_sub(1);
            }
            let mut in_view = None;
            for page in note.pages() {
                let scale = width / page.width.max(1) as f32;
                let size = vec2(width, page_height(ui, page, scale));
                if top < visible.max.y && top + size.y > visible.min.y {
                    let place = Rect::from_min_size(corner + vec2(0.0, top), size);
                    draw_page(ui, page, place, scale, hand, |media, page| {
                        pictures.get(ui.ctx(), note, media, page)
                    });
                    sheets.push(Sheet { page, place, scale });
                }
                if top <= middle {
                    in_view = Some(page.id.clone());
                    let y = (middle - top).min(size.y) / scale;
                    let place = [page.width as i32 / 2, y as i32];
                    lasso::remember_middle(ui, page.id.clone(), place);
                }
                if hand.wanted.as_ref() == Some(&page.id) {
                    let start = Rect::from_min_size(corner + vec2(0.0, top), vec2(width, 1.0));
                    let at_once = egui::style::ScrollAnimation::none();
                    ui.scroll_to_rect_animation(start, Some(egui::Align::Min), at_once);
                    chosen = Some((page.id.clone(), 0.0, SETTLING));
                }
                top += size.y + GAP;
            }
            let size = vec2(room, (top - GAP).max(0.0));
            let canvas = ui.allocate_response(size, egui::Sense::drag());
            let field = hand.typing.and_then(|typing| {
                let sheet = sheets.iter().find(|s| s.page.id == typing.page)?;
                Some((typing, sheet, sheet.text_place(ui, &typing.text).0))
            });
            let mut taken = Vec::new();
            if let Some((typing, sheet, place)) = field {
                let dark = is_dark(sheet.page, ui.visuals().dark_mode);
                let is_menu_open = hand.is_menu_open;
                // A press this close to the handle still takes hold of it.
                let near = ui.style().interaction.interact_radius;
                let handle =
                    typing::field(ui, typing, place, sheet.scale, dark, is_menu_open, actions);
                taken = vec![place.expand(4.0), handle.expand(near)];
            }
            if let Some(touched) = follow(ui, &canvas, &sheets, hand, &taken, actions) {
                chosen = Some((touched, visible.min.y, 0));
            }
            let shown = chosen.as_ref().map(|c| c.0.clone()).or(in_view);
            ui.data_mut(|d| {
                d.insert_temp(chosen_page(), chosen);
                if let Some(shown) = shown {
                    d.insert_temp(shown_page(), shown);
                }
            });
        });
}

/// Shows what a press with the lasso would do.
fn lasso_cursor(
    ui: &Ui,
    sheet: Option<&Sheet>,
    at: Pos2,
    choice: Option<&Choice>,
) -> egui::CursorIcon {
    let grip = sheet.zip(choice).and_then(|(sheet, choice)| {
        let frame = lasso::frame(ui, sheet.page, choice)?;
        lasso::grip_at(at, frame, sheet.place.min, sheet.scale)
    });
    match grip {
        Some(Grip::Move) => egui::CursorIcon::Move,
        Some(Grip::Scale) => egui::CursorIcon::ResizeNwSe,
        Some(Grip::Turn) => egui::CursorIcon::Grab,
        None => egui::CursorIcon::Crosshair,
    }
}

/// Tells what the pointer did on the pages since the last frame. Returns the page it pressed on.
fn follow(
    ui: &Ui,
    canvas: &egui::Response,
    sheets: &[Sheet],
    hand: &Hand,
    // Where the text field and its handle are.
    taken: &[Rect],
    actions: &mut Vec<Action>,
) -> Option<Id> {
    let under = |at: Pos2| sheets.iter().find(|s| s.place.contains(at));
    if let Some(at) = canvas.hover_pos().filter(|at| under(*at).is_some()) {
        ui.ctx().set_cursor_icon(match hand.case.held {
            Held::Text => egui::CursorIcon::Text,
            Held::Lasso => lasso_cursor(ui, under(at), at, hand.choice),
            _ => egui::CursorIcon::Crosshair,
        });
        if let (Held::Eraser, Some(sheet)) = (hand.case.held, sheets.first()) {
            let radius = hand.case.eraser_radius() * sheet.scale;
            let line = Line::new(1.5, Color32::from_gray(128));
            ui.painter().circle_stroke(at, radius, line);
        }
    }
    // A stroke stays on its page, the eraser goes where it is moved.
    let mut is_down = hand.drawing.is_some();
    let mut bound: Option<Id> = hand.drawing.and_then(Drawing::page).cloned();
    // The touch right before a pointer event is the one that moved the pointer; others are e.g. the palm.
    let mut touch: Option<(Pos2, Option<f32>, egui::TouchPhase)> = None;
    let pressure = |touch: Option<(Pos2, Option<f32>, egui::TouchPhase)>, at: Pos2| {
        let force = touch.filter(|t| t.0 == at).and_then(|t| t.1);
        force.map_or(USUAL_PRESSURE, |f| ((f * 1000.0) as i32).clamp(1, 1000))
    };
    let mut touched = None;
    let mut closes_menu = false;
    let mut clicked = None;
    // Measuring text needs the window, which `input` holds.
    let mut lassoed: Option<(usize, &Sheet, Pos2)> = None;
    let mut moves = Vec::new();
    ui.input(|input| {
        for event in &input.events {
            match event {
                egui::Event::Touch {
                    pos, force, phase, ..
                } => {
                    touch = Some((*pos, *force, *phase));
                    continue;
                }
                // A mouse may leave the window while it draws; a touch is only gone if it was cancelled.
                egui::Event::PointerGone
                    if is_down && matches!(touch, Some((.., egui::TouchPhase::Cancel))) =>
                {
                    is_down = false;
                    moves.push(PenMove::Cancel);
                }
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    ..
                } if canvas.contains_pointer() => {
                    let Some(sheet) = under(*pos) else {
                        continue;
                    };
                    touched = Some(sheet.page.id.clone());
                    if hand.is_menu_open {
                        closes_menu = true;
                        continue;
                    }
                    if hand.case.held == Held::Text {
                        if !taken.iter().any(|place| place.contains(*pos)) {
                            clicked = Some((sheet, *pos));
                        }
                        continue;
                    }
                    is_down = true;
                    bound = (hand.case.held != Held::Eraser).then(|| sheet.page.id.clone());
                    if hand.case.held == Held::Lasso {
                        lassoed = Some((moves.len(), sheet, *pos));
                        continue;
                    }
                    let point = sheet.point(*pos, pressure(touch, *pos));
                    moves.push(PenMove::Down(sheet.page.id.clone(), point));
                }
                egui::Event::PointerMoved(at) if is_down => {
                    let sheet = match &bound {
                        Some(page) => sheets.iter().find(|s| s.page.id == *page),
                        None => under(*at),
                    };
                    if let Some(sheet) = sheet {
                        let point = sheet.point(*at, pressure(touch, *at));
                        moves.push(PenMove::On(sheet.page.id.clone(), point));
                    }
                }
                egui::Event::PointerButton {
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    ..
                } if is_down => {
                    is_down = false;
                    moves.push(PenMove::Up);
                }
                _ => {}
            }
        }
        // The window lost the pointer without a word, e.g. because another one came to the front.
        if is_down && !input.pointer.primary_down() {
            moves.push(PenMove::Up);
        }
    });
    if let Some((index, sheet, at)) = lassoed {
        moves.insert(index, sheet.lasso_at(ui, at, hand.choice));
    }
    actions.extend(moves.into_iter().map(Action::Draw));
    if let Some((sheet, at)) = clicked {
        actions.push(Action::Type(sheet.type_at(ui, at, hand.typing)));
    }
    if closes_menu {
        egui::Popup::close_all(ui.ctx());
    }
    touched
}

/// On the screen. A page grows with typed text that does not fit on it.
fn page_height(ui: &Ui, page: &Page, scale: f32) -> f32 {
    let longest = page.width as f32 * scale * MAX_HEIGHT;
    let texts = page.items().filter_map(|item| match &item.body {
        Body::Picture(p) => {
            let bottom = i64::from(p.y) + i64::from(p.height);
            Some(if page.height.is_none() {
                bottom as f32 * scale
            } else {
                0.0
            })
        }
        Body::Text(text) => {
            let height = text_layout(ui.painter(), text, scale, false).size().y;
            Some(text.y.saturating_add(TEXT_REST) as f32 * scale + height)
        }
        _ => None,
    });
    let text = texts.fold(0.0, f32::max);
    if let Some(height) = page.height {
        return (height as f32 * scale).max(text).min(longest);
    }
    let bottom = page.items().map(|item| match &item.body {
        Body::Stroke(stroke) => stroke.points.iter().map(|p| p.y).max().unwrap_or(0),
        _ => 0,
    });
    let bottom = bottom.max().unwrap_or(0).saturating_add(ENDLESS_REST);
    (bottom.max(A4_WIDTH as i32) as f32 * scale)
        .max(text)
        .min(longest)
}

/// Whether `page` is drawn dark. Paper with a colour of its own keeps it in light and dark mode.
pub fn is_dark(page: &Page, dark_mode: bool) -> bool {
    page.background.is_dark().unwrap_or(dark_mode) && !page.is_printed()
}

/// The colours of the paper and of its lines.
fn paper_colors(page: &Page, dark: bool) -> (Color32, Color32) {
    match page.background.color {
        Some([r, g, b, _]) if !page.is_printed() => {
            let line = if dark {
                Color32::from_white_alpha(45)
            } else {
                Color32::from_black_alpha(40)
            };
            (Color32::from_rgb(r, g, b), line)
        }
        _ if dark => (Color32::from_gray(35), Color32::from_gray(58)),
        _ => (Color32::WHITE, Color32::from_gray(218)),
    }
}

/// Draws `page` only `width` wide from `corner` on.
pub fn draw_small(
    ui: &Ui,
    page: &Page,
    corner: Pos2,
    width: f32,
    hand: &Hand,
    get: impl FnMut(&str, Option<u32>) -> pictures::Picture,
) {
    let scale = width / page.width.max(1) as f32;
    let size = vec2(width, page_height(ui, page, scale));
    let place = Rect::from_min_size(corner, size);
    draw_page(ui, page, place, scale, hand, get);
}

fn draw_page(
    ui: &Ui,
    page: &Page,
    place: Rect,
    scale: f32,
    hand: &Hand,
    get: impl FnMut(&str, Option<u32>) -> pictures::Picture,
) {
    let drawing = hand.drawing;
    let pull = match drawing {
        Some(Drawing::Pull(pull)) if pull.choice.page == page.id => pull.movement().zip(Some(pull)),
        _ => None,
    };
    let moved = pull.map(|(by, pull)| page.with_moved(&pull.choice.ids, &by));
    let unmoved = page;
    let page = moved.as_ref().unwrap_or(page);
    draw_ground(ui, page, place, scale, get);
    let dark = is_dark(page, ui.visuals().dark_mode);
    let painter = ui.painter_at(place.intersect(ui.clip_rect()));
    let visible = painter.clip_rect();
    // The marker lies below the ink.
    for tool in [Tool::Marker, Tool::Pen] {
        let draw = |stroke: &Stroke| {
            if stroke.tool == tool {
                draw_stroke(&painter, stroke, place.min, scale, visible, dark);
            }
        };
        for item in page.items() {
            if let Body::Stroke(stroke) = &item.body {
                match drawing.and_then(|d| d.left_of(&page.id, &item.id)) {
                    Some(left) => left.iter().for_each(draw),
                    None => draw(stroke),
                }
            }
        }
        match drawing {
            Some(Drawing::Ink {
                page: on, stroke, ..
            }) if *on == page.id => draw(&evened(stroke.clone())),
            _ => {}
        }
    }
    let typed = hand.typing.and_then(|t| t.item.as_ref());
    draw_texts(ui, page, place, scale, typed);
    let color = ui.visuals().hyperlink_color;
    if let Some(Drawing::Loop { page: on, way, .. }) = drawing {
        if *on == page.id {
            let way = way.iter().map(|[x, y]| place.min + vec2(*x, *y) * scale);
            lasso::draw_loop(&painter, &way.collect::<Vec<_>>(), color);
        }
    }
    let frame = hand.choice.and_then(|c| lasso::frame(ui, unmoved, c));
    if let Some(frame) = frame {
        let by = pull.map(|(by, _)| by);
        lasso::draw_frame(&painter, frame, by, (place.min, scale), color);
    }
}

/// Draws what is below the strokes of `page` into `place`, `scale` points per 1/100 mm. `get` finds the
/// pictures.
pub fn draw_ground(
    ui: &Ui,
    page: &Page,
    place: Rect,
    scale: f32,
    mut get: impl FnMut(&str, Option<u32>) -> pictures::Picture,
) {
    let dark = is_dark(page, ui.visuals().dark_mode);
    let painter = ui.painter_at(place.intersect(ui.clip_rect()));
    let (paper, line) = paper_colors(page, dark);
    painter.rect_filled(place, 0.0, paper);
    draw_paper(&painter, page, place, scale, line);
    for item in page.items() {
        if let Body::Picture(picture) = &item.body {
            draw_picture(&painter, picture, place.min, scale, &mut get);
        }
    }
}

/// Draws the typed text of `page` without the one that is being changed.
pub fn draw_texts(ui: &Ui, page: &Page, place: Rect, scale: f32, without: Option<&Id>) {
    let dark = is_dark(page, ui.visuals().dark_mode);
    let painter = ui.painter_at(place.intersect(ui.clip_rect()));
    for item in page.items().filter(|i| Some(&i.id) != without) {
        if let Body::Text(text) = &item.body {
            draw_text(&painter, text, place.min, scale, dark);
        }
    }
}

fn draw_paper(painter: &egui::Painter, page: &Page, place: Rect, scale: f32, color: Color32) {
    let step = page.background.spacing.unwrap_or(0) as f32 * scale;
    if step < 3.0 {
        return; // nothing to draw, or only a gray area
    }
    let line = Line::new(1.0, color);
    let visible = painter.clip_rect();
    let steps = |from: f32, seen: egui::Rangef| {
        let first = ((seen.min - from) / step).ceil().max(1.0) as u32;
        let last = ((seen.max - from) / step).floor().max(0.0) as u32;
        (first..=last).map(move |i| from + i as f32 * step)
    };
    let kind = page.background.kind.as_str();
    if matches!(kind, "ruled" | "grid") {
        for y in steps(place.top(), visible.y_range()) {
            painter.hline(place.x_range(), y, line);
        }
    }
    if kind == "grid" {
        for x in steps(place.left(), visible.x_range()) {
            painter.vline(x, place.y_range(), line);
        }
    }
    if kind == "dots" {
        for y in steps(place.top(), visible.y_range()) {
            for x in steps(place.left(), visible.x_range()) {
                painter.circle_filled(pos2(x, y), 1.0, line.color);
            }
        }
    }
}

fn draw_stroke(
    painter: &egui::Painter,
    stroke: &Stroke,
    corner: Pos2,
    scale: f32,
    visible: Rect,
    dark: bool,
) {
    let full = (stroke.width as f32 * scale).max(MIN_WIDTH);
    let at = |p: &Point| corner + vec2(p.x as f32, p.y as f32) * scale;
    // Most strokes of a long page are off the screen: find that out without collecting points.
    let mut bounds = Rect::NOTHING;
    for point in &stroke.points {
        bounds.extend_with(at(point));
    }
    if !bounds.expand(full).intersects(visible) {
        return;
    }
    // Points that fall on the same spot of the screen only cost time.
    let mut points: Vec<(Pos2, Point)> = Vec::new();
    for (i, point) in stroke.points.iter().enumerate() {
        let place = at(point);
        let last = i + 1 == stroke.points.len();
        if last
            || points
                .last()
                .is_none_or(|(p, _)| p.distance_sq(place) > 0.5)
        {
            points.push((place, *point));
        }
    }
    let color = ink_on_paper(stroke.color, dark);
    if scale < SMALL && points.len() > 1 {
        let way = points.iter().map(|p| p.0).collect();
        painter.add(Shape::line(way, Line::new(full, color)));
        return;
    }
    let points = bent(&points);
    let Some((first, point)) = points.first() else {
        return;
    };
    // Thinner lines would look faded.
    let look = |from: &Point, to: &Point| {
        let (width, opacity) = stroke.nib.look(from, to);
        ((full * width).max(MIN_WIDTH), opacity)
    };
    if points.len() == 1 {
        painter.circle_filled(*first, look(point, point).0 / 2.0, color);
        return;
    }
    if stroke.tool == Tool::Marker || stroke.color[3] < 255 {
        // In one piece: where parts of see-through ink overlap, it would be darker.
        let way = points.iter().map(|p| p.0).collect();
        painter.add(Shape::line(way, Line::new(full, color)));
        return;
    }
    if let Some([x, y]) = stroke.edge() {
        let way: Vec<Pos2> = points.iter().map(|p| p.0).collect();
        let width = look(point, point).0;
        draw_broad(painter, &way, vec2(x, y) * scale, Line::new(width, color));
        return;
    }
    // In pieces of one look with round joints: a line gets spikes where the pen turns sharply.
    let looks: Vec<_> = points.windows(2).map(|p| look(&p[0].1, &p[1].1)).collect();
    let is_joint = |i: usize| gap([i - 1, i, i + 1].map(|i| points[i].0), looks[i].0) > MAX_GAP;
    let mut start = 0;
    for i in 1..points.len() {
        let (width, opacity) = looks[start];
        let is_new = |look: &(f32, f32)| {
            (look.0 - width).abs() > SAME_WIDTH || (look.1 - opacity).abs() > SAME_OPACITY
        };
        if looks.get(i).is_none_or(is_new) || is_joint(i) {
            let way = points[start..=i].iter().map(|p| p.0).collect();
            let line = Line::new(width, color.gamma_multiply(opacity));
            painter.add(Shape::line(way, line));
            start = i;
        }
    }
    for (i, &(place, _)) in points.iter().enumerate() {
        let (before, after) = (looks[i.saturating_sub(1)], looks[i.min(looks.len() - 1)]);
        let width = before.0.min(after.0);
        let is_end = i == 0 || i + 1 == points.len();
        // On see-through lines they would be seen.
        if width > 1.5 && before.1 == 1.0 && (is_end || is_joint(i)) {
            painter.circle_filled(place, width / 2.0, color);
        }
    }
}

/// Draws the way of a broad nib that reaches from `-edge` to `edge` around the pen and is as thick as `line`.
fn draw_broad(painter: &egui::Painter, way: &[Pos2], edge: Vec2, line: Line) {
    let mut area = egui::Mesh::default();
    for (i, place) in (0..).zip(way) {
        area.colored_vertex(*place - edge, line.color);
        area.colored_vertex(*place + edge, line.color);
        if i > 0 {
            let last = 2 * (i - 1);
            area.add_triangle(last, last + 1, last + 2);
            area.add_triangle(last + 1, last + 2, last + 3);
        }
    }
    painter.add(Shape::mesh(area));
    // The ends of the nib make smooth borders.
    for end in [-edge, edge] {
        let border = way.iter().map(|p| *p + end).collect();
        painter.add(Shape::line(border, line));
    }
    for place in way.first().into_iter().chain(way.last()) {
        painter.line_segment([*place - edge, *place + edge], line);
        painter.circle_filled(*place - edge, line.width / 2.0, line.color);
        painter.circle_filled(*place + edge, line.width / 2.0, line.color);
    }
}

/// How wide the notch is at the outside of the bend in the middle of these places of a line.
fn gap([before, middle, after]: [Pos2; 3], width: f32) -> f32 {
    let (before, after) = (
        (middle - before).normalized(),
        (after - middle).normalized(),
    );
    if before.dot(after) <= 0.0 {
        return f32::INFINITY;
    }
    let turn = before.x * after.y - before.y * after.x;
    width / 2.0 * turn.abs()
}

fn draw_picture(
    painter: &egui::Painter,
    picture: &Picture,
    corner: Pos2,
    scale: f32,
    get: impl FnOnce(&str, Option<u32>) -> pictures::Picture,
) {
    let left_top = corner + vec2(picture.x as f32, picture.y as f32) * scale;
    let size = vec2(picture.width as f32, picture.height as f32) * scale;
    let place = Rect::from_min_size(left_top, size);
    let turn = Rot2::from_angle((picture.angle as f32 / 100.0).to_radians());
    let corners = [
        place.left_top(),
        place.right_top(),
        place.right_bottom(),
        place.left_bottom(),
    ]
    .map(|p| place.center() + turn * (p - place.center()));
    if !Rect::from_points(&corners).intersects(painter.clip_rect()) {
        return;
    }
    let (texture, [width, height]) = match get(&picture.media, picture.page) {
        pictures::Picture::Shown(texture, size) => (texture, size),
        state => {
            let gray = Color32::from_gray(128);
            painter.add(Shape::closed_line(corners.into(), Line::new(1.0, gray)));
            if matches!(state, pictures::Picture::Failed) {
                let font = egui::FontId::proportional(14.0);
                let text = tr("This picture cannot be shown");
                painter.text(
                    place.center(),
                    egui::Align2::CENTER_CENTER,
                    text,
                    font,
                    gray,
                );
            }
            return;
        }
    };
    let [left, top, right, bottom] = picture.crop.unwrap_or([0, 0, width, height]);
    let part = |x: u32, y: u32| {
        let (x, y) = (x as f32 / width as f32, y as f32 / height as f32);
        pos2(x.min(1.0), y.min(1.0))
    };
    let parts = [
        part(left, top),
        part(right, top),
        part(right, bottom),
        part(left, bottom),
    ];
    let mut mesh = egui::Mesh::with_texture(texture.id());
    for (pos, uv) in corners.into_iter().zip(parts) {
        mesh.vertices.push(egui::epaint::Vertex {
            pos,
            uv,
            color: Color32::WHITE,
        });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

/// Longest text on a pen page that is shown completely and can be typed into, in bytes: about 100 printed pages.
/// Showing one needs 250 times its size in memory.
pub const MAX_TYPED: usize = 300_000;

/// The letters of `text`, broken into lines; of a text that is too long only the beginning.
pub fn text_layout(painter: &egui::Painter, text: &TextBox, scale: f32, dark: bool) -> Arc<Galley> {
    let size = (text.size as f32 * scale).clamp(1.0, 500.0);
    let mut job = egui::text::LayoutJob::simple(
        beginning(&text.text),
        egui::FontId::proportional(size),
        ink_on_paper(text.color, dark),
        text.width as f32 * scale,
    );
    if let (Some(line), Some(section)) = (text.line, job.sections.first_mut()) {
        section.format.line_height = Some((line as f32 * scale).clamp(1.0, 1000.0));
    }
    painter.layout_job(job)
}

fn beginning(text: &str) -> String {
    if text.len() <= MAX_TYPED {
        return text.to_owned();
    }
    format!("{} …", &text[..text.floor_char_boundary(MAX_TYPED)])
}

fn draw_text(painter: &egui::Painter, text: &TextBox, corner: Pos2, scale: f32, dark: bool) {
    let galley = text_layout(painter, text, scale, dark);
    let place: Vec2 = vec2(text.x as f32, text.y as f32) * scale;
    painter.galley(corner + place, galley, Color32::PLACEHOLDER);
}

/// How ink is shown: on dark paper, dark ink becomes light and keeps its hue, as on the tablet. The
/// note keeps the colour it was written with.
pub fn ink_on_paper([r, g, b, a]: [u8; 4], dark: bool) -> Color32 {
    let parts = [r, g, b].map(|p| f32::from(p) / 255.0);
    let high = parts.iter().copied().fold(0.0, f32::max);
    let low = parts.iter().copied().fold(1.0, f32::min);
    let light = (high + low) / 2.0;
    if !dark || light >= 0.5 {
        return Color32::from_rgba_unmultiplied(r, g, b, a);
    }
    let wanted = (1.0 - light).min(MAX_LIGHT);
    // Same hue and saturation at the new lightness: stretch each part's distance from the middle.
    let stretch = if light == 0.0 {
        0.0
    } else {
        (1.0 - wanted) / light
    };
    let [r, g, b] = parts.map(|p| {
        let part = (wanted + (p - light) * stretch).clamp(0.0, 1.0);
        (part * 255.0).round() as u8
    });
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use knowlify_core::ink::{Background, Notebook};

    #[test]
    fn coloured_paper_keeps_its_colour_in_dark_mode() {
        let mut note = Notebook::new().unwrap();
        let id = note.pages()[0].id.clone();
        for (color, dark) in [([255, 240, 200, 255], false), ([31, 61, 50, 255], true)] {
            let paper = Background::ruled().with_color(Some(color));
            note.set_paper(std::slice::from_ref(&id), &paper).unwrap();
            let page = &note.pages()[0];
            assert_eq!([is_dark(page, false), is_dark(page, true)], [dark; 2]);
            let [r, g, b, _] = color;
            assert_eq!(paper_colors(page, dark).0, Color32::from_rgb(r, g, b));
        }
    }

    #[test]
    fn a_page_grows_with_its_text() {
        use knowlify_core::ink::{Background, NewPage};
        let long = "line\n".repeat(100);
        let text = TextBox::new([0, 0], A4_WIDTH, 1000, [0, 0, 0, 255], long);
        let page = NewPage {
            width: A4_WIDTH,
            height: Some(29_700),
            background: Background::blank(),
            items: vec![Body::Text(text)],
        };
        let note = Notebook::from_pages(vec![page], Default::default(), 0).unwrap();
        egui::__run_test_ui(|ui| {
            assert!(page_height(ui, note.pages()[0], 0.04) > 100.0 * 40.0);
        });
    }

    #[test]
    fn dark_ink_is_light_on_dark_paper_only() {
        let black = [0, 0, 0, 255];
        assert_eq!(ink_on_paper(black, false), Color32::BLACK);
        assert_eq!(ink_on_paper(black, true), Color32::from_gray(237));
        let yellow = [255, 203, 48, 255];
        assert_eq!(ink_on_paper(yellow, true), Color32::from_rgb(255, 203, 48));
    }
}
