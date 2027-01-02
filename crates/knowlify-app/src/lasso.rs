//! Things chosen on a page with the lasso: what the pointer does to them, and the tools for them.

use std::collections::HashSet;

use egui::{pos2, Color32, Popup, Pos2, Rect, Shape, Stroke as Line, Ui, Vec2};
use knowlify_core::ink::{Body, Id, Item, Page, Place, Transform};

use crate::app::Action;
use crate::icons;
use crate::lang::tr;
use crate::pen_card;
use crate::pen_case::PenCase;
use crate::pen_view::text_layout;

/// Space between the chosen things and their frame, in 1/100 mm.
const FRAME_SPACE: f32 = 150.0;
/// The frame never gets smaller than this by scaling, in 1/100 mm.
const LEAST_FRAME: f32 = 500.0;
/// How close to a corner of the frame a press takes hold of it, in points.
const REACH: f32 = 12.0;
/// Radius of the handles, in points.
const HANDLE: f32 = 6.0;
/// Scale for measuring text without a page on the screen.
const MEASURE: f32 = 0.05;
/// What other programs get when something without text is copied.
const NO_TEXT: &str = "[Knowlify drawing]";

/// Things chosen on a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// The page.
    pub page: Id,
    /// The things. Some may be gone meanwhile.
    pub ids: Vec<Id>,
}

/// Left, top, right and bottom in 1/100 mm.
pub type Frame = [i32; 4];

/// What the pointer does to the chosen things.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grip {
    /// Moves them.
    Move,
    /// Makes them larger or smaller.
    Scale,
    /// Turns them.
    Turn,
}

/// Chosen things in the hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pull {
    /// The things.
    pub choice: Choice,
    /// What happens to them.
    pub grip: Grip,
    /// Their frame before.
    pub frame: Frame,
    /// Width and height of the page.
    pub page_size: [i32; 2],
    /// Where the pointer took hold of them.
    pub from: [i32; 2],
    /// Where it is now.
    pub to: [i32; 2],
}

impl Pull {
    /// What it does to the things; `None` = nothing.
    pub fn movement(&self) -> Option<Transform> {
        if self.from == self.to {
            return None;
        }
        let [left, top, right, bottom] = self.frame.map(|v| v as f32);
        let [width, height] = self.page_size.map(|v| v as f32);
        let ([from_x, from_y], [x, y]) = (self.from.map(|v| v as f32), self.to.map(|v| v as f32));
        let middle = [(left + right) / 2.0, (top + bottom) / 2.0];
        Some(match self.grip {
            Grip::Move => {
                // The middle stays on the page, so nothing gets out of reach.
                let stay = |by: f32, at: f32, size: f32| by.max(-at).min((size - at).max(-at));
                let by = [
                    stay(x - from_x, middle[0], width),
                    stay(y - from_y, middle[1], height),
                ];
                shift(by)
            }
            Grip::Scale => {
                let size = [right - left, bottom - top];
                let before = size[0].hypot(size[1]).max(1.0);
                let now = (size[0] + x - from_x).max(0.0);
                let now = now.hypot((size[1] + y - from_y).max(0.0));
                let least = (LEAST_FRAME / before).min(1.0);
                let s = (now / before).clamp(least, (width / before).max(1.0));
                Transform([s, 0.0, left - s * left, 0.0, s, top - s * top])
            }
            Grip::Turn => {
                let angle = |x: f32, y: f32| (y - middle[1]).atan2(x - middle[0]);
                let (sin, cos) = (angle(x, y) - angle(from_x, from_y)).sin_cos();
                let [mx, my] = middle;
                let (c, f) = (mx - cos * mx + sin * my, my - sin * mx - cos * my);
                Transform([cos, -sin, c, sin, cos, f])
            }
        })
    }
}

/// Moves by this much.
pub fn shift([x, y]: Place) -> Transform {
    Transform([1.0, 0.0, x, 0.0, 1.0, y])
}

/// What can be done with the chosen things. Every change is one undo step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LassoStep {
    /// Choose everything on this page.
    All(Id),
    /// Choose nothing.
    Nothing,
    /// Another colour.
    Color([u8; 3]),
    /// Erase them.
    Delete,
    /// Put a copy beside them, which has this frame.
    Duplicate(Frame),
    /// Remember them; this is their frame.
    Copy(Frame),
    /// Put what was copied on this page, with its middle here.
    Paste(Id, [i32; 2]),
}

/// The items `ids` on `page`.
fn chosen<'a>(page: &'a Page, ids: &[Id]) -> impl Iterator<Item = &'a Item> {
    let ids: HashSet<Id> = ids.iter().cloned().collect();
    page.items().filter(move |item| ids.contains(&item.id))
}

/// The frame around the chosen things on `page`; `None` = there are none (any more). The second value tells
/// whether they can be turned: text cannot.
pub fn frame(ui: &Ui, page: &Page, choice: &Choice) -> Option<(Frame, bool)> {
    if choice.page != page.id {
        return None;
    }
    let mut all = Rect::NOTHING;
    let mut can_turn = true;
    for item in chosen(page, &choice.ids) {
        match &item.body {
            Body::Stroke(stroke) => {
                for p in &stroke.points {
                    all.extend_with(pos2(p.x as f32, p.y as f32));
                }
            }
            Body::Text(text) => {
                can_turn = false;
                let size = text_layout(ui.painter(), text, MEASURE, false).size() / MEASURE;
                let corner = pos2(text.x as f32, text.y as f32);
                all = all.union(Rect::from_min_size(corner, size));
            }
            Body::Picture(p) => {
                let size = Vec2::new(p.width as f32, p.height as f32);
                let middle = Vec2::new(p.x as f32, p.y as f32) + size / 2.0;
                let turn = egui::emath::Rot2::from_angle((p.angle as f32 / 100.0).to_radians());
                let around_zero = Rect::from_center_size(Pos2::ZERO, size).rotate_bb(turn);
                all = all.union(around_zero.translate(middle));
            }
            Body::Erased(_) | Body::Unknown(_) => {}
        }
    }
    let all = all.expand(FRAME_SPACE);
    let frame = [all.left(), all.top(), all.right(), all.bottom()].map(|v| v as i32);
    all.is_finite().then_some((frame, can_turn))
}

/// What a press at `at` takes hold of. `corner` is the page's corner on the screen, `scale` points per
/// 1/100 mm.
pub fn grip_at(
    at: Pos2,
    (frame, can_turn): (Frame, bool),
    corner: Pos2,
    scale: f32,
) -> Option<Grip> {
    let [left, top, right, bottom] = frame.map(|v| v as f32 * scale);
    let place = Rect::from_min_max(pos2(left, top), pos2(right, bottom));
    let place = place.translate(corner.to_vec2());
    if at.distance(place.right_bottom()) <= REACH {
        Some(Grip::Scale)
    } else if can_turn && at.distance(place.left_bottom()) <= REACH {
        Some(Grip::Turn)
    } else {
        place.contains(at).then_some(Grip::Move)
    }
}

/// Draws the frame, moved as `by` tells. An open ring turns, a full dot scales.
pub fn draw_frame(
    painter: &egui::Painter,
    (frame, can_turn): (Frame, bool),
    by: Option<Transform>,
    (corner, scale): (Pos2, f32),
    color: Color32,
) {
    let [left, top, right, bottom] = frame.map(|v| v as f32);
    let corners = [[left, top], [right, top], [right, bottom], [left, bottom]];
    let corners = corners.map(|at| {
        let [x, y] = by.map_or(at, |by| by.place(at));
        corner + Vec2::new(x, y) * scale
    });
    let around: Vec<Pos2> = corners.into_iter().chain([corners[0]]).collect();
    draw_loop(painter, &around, color);
    painter.circle_filled(corners[2], HANDLE, color);
    if can_turn {
        painter.circle_stroke(corners[3], HANDLE, Line::new(1.5, color));
    }
}

/// Longest way that is dashed as a whole, in points.
const LONG: f32 = 20_000.0;

/// Draws a dashed line along `way`.
pub fn draw_loop(painter: &egui::Painter, way: &[Pos2], color: Color32) {
    let dashed = |way: &[Pos2]| Shape::dashed_line(way, Line::new(1.5, color), 6.0, 4.0);
    let long: f32 = way.windows(2).map(|p| p[0].distance(p[1])).sum();
    if long <= LONG {
        painter.extend(dashed(way));
        return;
    }
    // Around something huge: millions of dashes that nobody sees would fill the memory.
    let seen = painter.clip_rect().expand(20.0);
    for pair in way.windows(2) {
        if let Some(part) = part_in(seen, pair[0], pair[1]) {
            painter.extend(dashed(&part));
        }
    }
}

/// The part of the line from `a` to `b` that lies in `place`.
fn part_in(place: Rect, a: Pos2, b: Pos2) -> Option<[Pos2; 2]> {
    let way = b - a;
    let (mut from, mut to) = (0.0_f32, 1.0_f32);
    for axis in 0..2 {
        let (low, high) = (place.min[axis] - a[axis], place.max[axis] - a[axis]);
        if way[axis] == 0.0 {
            if low > 0.0 || high < 0.0 {
                return None;
            }
            continue;
        }
        let (one, other) = (low / way[axis], high / way[axis]);
        from = from.max(one.min(other));
        to = to.min(one.max(other));
    }
    // Rounding may leave the ends of very long lines a little outside.
    let at = |part: f32| place.clamp(a + way * part);
    (from < to).then(|| [at(from), at(to)])
}

/// What other programs get when `text` is copied with the chosen things.
pub fn text_to_copy(page: &Page, ids: &[Id]) -> String {
    let texts = chosen(page, ids).filter_map(|item| match &item.body {
        Body::Text(text) => Some(text.text.as_str()),
        _ => None,
    });
    let texts = texts.collect::<Vec<_>>().join("\n");
    if texts.trim().is_empty() {
        NO_TEXT.to_owned()
    } else {
        texts
    }
}

/// Where the window remembers the place in its middle.
fn middle_id() -> egui::Id {
    egui::Id::unique("middle of the window on its page")
}

/// Remembers the place in the middle of the window: what is pasted or inserted goes there.
pub fn remember_middle(ui: &Ui, page: Id, place: [i32; 2]) {
    ui.data_mut(|d| d.insert_temp(middle_id(), (page, place)));
}

/// The page and the place in the middle of the window.
pub fn middle(ui: &Ui) -> Option<(Id, [i32; 2])> {
    ui.data(|d| d.get_temp(middle_id()))
}

fn paste(ui: &Ui) -> Option<LassoStep> {
    middle(ui).map(|(page, place)| LassoStep::Paste(page, place))
}

/// The lasso's tools and keys. `chosen` is the page with the choice, `copied` the text that went to other
/// programs with the last copy.
pub fn tools(
    ui: &mut Ui,
    case: &PenCase,
    chosen: Option<(&Page, &Choice)>,
    copied: Option<&str>,
    shown: Option<&Page>,
    dark: bool,
    actions: &mut Vec<Action>,
) {
    let framed = chosen.and_then(|(page, choice)| Some((page, choice, frame(ui, page, choice)?.0)));
    let mut steps = Vec::new();
    let Some((_, _, frame)) = framed else {
        ui.label(tr("Draw around things, or click one"));
        paste_button(ui, copied, &mut steps);
        keys(ui, None, copied, shown, &mut steps);
        actions.extend(steps.into_iter().map(Action::Lasso));
        return;
    };
    for (i, color) in case.quick.into_iter().enumerate() {
        let name = format!("Quick colour {}", i + 1);
        if pen_card::swatch(ui, &tr(name), color, false, dark).clicked() {
            steps.push(LassoStep::Color(color));
        }
    }
    let more = ui.add(icons::DOWN.button("More colours"));
    let more = more.on_hover_text(tr("More colours"));
    pen_card::card(&more, more.clicked()).show(|ui| {
        ui.set_width(pen_card::WIDTH);
        pen_card::head(ui, &tr("Colour"));
        steps.extend(pen_card::palette(ui, None, dark).map(LassoStep::Color));
    });
    ui.separator();
    for (icon, name, keys, step) in [
        (
            icons::DUPLICATE,
            "Duplicate",
            "Ctrl+D",
            LassoStep::Duplicate(frame),
        ),
        (icons::COPY, "Copy", "Ctrl+C", LassoStep::Copy(frame)),
        (icons::BIN, "Delete", "Del", LassoStep::Delete),
    ] {
        let button = ui.add(icon.button(name));
        if button
            .on_hover_text(tr(format!("{name} ({keys})")))
            .clicked()
        {
            steps.push(step);
        }
    }
    paste_button(ui, copied, &mut steps);
    keys(ui, Some(frame), copied, shown, &mut steps);
    actions.extend(steps.into_iter().map(Action::Lasso));
}

fn paste_button(ui: &mut Ui, copied: Option<&str>, steps: &mut Vec<LassoStep>) {
    if copied.is_none() {
        return;
    }
    let button = ui.add(icons::PASTE.button("Paste"));
    if button.on_hover_text(tr("Paste (Ctrl+V)")).clicked() {
        steps.extend(paste(ui));
    }
}

fn keys(
    ui: &Ui,
    frame: Option<Frame>,
    copied: Option<&str>,
    shown: Option<&Page>,
    steps: &mut Vec<LassoStep>,
) {
    use egui::{Event, Key, Modifiers};
    let ctx = ui.ctx();
    let is_asked = ctx.memory(|m| m.top_modal_layer().is_some());
    if is_asked || ctx.text_edit_focused() || Popup::is_any_open(ctx) {
        return;
    }
    let pastes = ctx.input_mut(|i| {
        if i.consume_key(Modifiers::COMMAND, Key::A) {
            steps.extend(shown.map(|page| LassoStep::All(page.id.clone())));
        }
        if let Some(frame) = frame {
            if i.consume_key(Modifiers::COMMAND, Key::D) {
                steps.push(LassoStep::Duplicate(frame));
            }
            let cuts = i.events.contains(&Event::Cut);
            if cuts || i.events.contains(&Event::Copy) {
                steps.push(LassoStep::Copy(frame));
            }
            let deletes = i.consume_key(Modifiers::NONE, Key::Delete)
                || i.consume_key(Modifiers::NONE, Key::Backspace);
            if cuts || deletes {
                steps.push(LassoStep::Delete);
            }
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                steps.push(LassoStep::Nothing);
            }
        }
        // If another program copied something since, that is meant, not the old things from here.
        let is_ours = |event: &Event| matches!(event, Event::Paste(text) if copied == Some(text));
        i.events.iter().any(is_ours)
    });
    if pastes {
        steps.extend(paste(ui));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use knowlify_core::ink::Notebook;

    fn pull(grip: Grip, to: [i32; 2]) -> [f32; 2] {
        let page = Notebook::new().unwrap().pages()[0].id.clone();
        let choice = Choice { page, ids: vec![] };
        let pull = Pull {
            choice,
            grip,
            frame: [1_000, 1_000, 4_000, 5_000],
            page_size: [21_000, 29_700],
            from: [4_000, 5_000],
            to,
        };
        let by = pull.movement().unwrap();
        by.place([4_000.0, 5_000.0]).map(f32::round)
    }

    #[test]
    fn a_huge_frame_is_dashed_only_where_it_is_seen() {
        let count = |way: &[Pos2]| {
            let ctx = egui::Context::default();
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(500.0))),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| draw_loop(ui.painter(), way, Color32::RED));
            output.textures_delta.clear();
            output.shapes.len()
        };
        let far = 40_000_000.0;
        let crossing = count(&[pos2(-far, 100.0), pos2(far, 100.0)]);
        assert!((40..100).contains(&crossing), "{crossing}");
        assert_eq!(count(&[pos2(-far, 900.0), pos2(far, 900.0)]), 0);
        assert_eq!(count(&[pos2(0.0, 0.0), pos2(100.0, 0.0)]), 10);
    }

    #[test]
    fn chosen_things_follow_the_pointer() {
        assert_eq!(pull(Grip::Move, [4_300, 4_900]), [4_300.0, 4_900.0]);
        // The middle, 2 500 / 3 000 at first, stays on the page.
        assert_eq!(pull(Grip::Move, [-9_000, 60_000]), [1_500.0, 31_700.0]);
        assert_eq!(pull(Grip::Scale, [7_000, 9_000]), [7_000.0, 9_000.0]);
        // 5 000 is the diagonal, 500 the least one.
        assert_eq!(pull(Grip::Scale, [0, 0]), [1_300.0, 1_400.0]);
        // A quarter turn around the middle.
        assert_eq!(pull(Grip::Turn, [500, 4_500]), [500.0, 4_500.0]);
    }
}
