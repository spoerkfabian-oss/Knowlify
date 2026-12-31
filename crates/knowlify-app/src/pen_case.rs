//! What is in the hand while writing on a pen note, and the line that is being drawn.

use std::collections::HashMap;
use std::sync::Arc;

use egui::{Color32, Ui};
use knowlify_core::ink::{
    clean_shape, Body, Id, Nib, Notebook, Place, Point, Rubber, Stroke, Tool,
};

use crate::app::Action;
use crate::icons;
use crate::pen_view::ink_on_paper;

/// The colours everyone has, as on the tablet.
const COLORS: [(&str, [u8; 3]); 5] = [
    ("Black", [0, 0, 0]),
    ("Blue", [0x1E, 0x5B, 0xD0]),
    ("Red", [0xD3, 0x2F, 0x2F]),
    ("Green", [0x2E, 0x7D, 0x32]),
    ("Yellow", [0xFF, 0xC1, 0x07]),
];

/// Widths in 1/100 mm and the opacity of the marker, as on the tablet.
const PEN_WIDTH: f32 = 63.0;
const CALLIGRAPHY_WIDTH: f32 = 150.0;
const MARKER_WIDTH: f32 = 588.0;
const MARKER_OPACITY: u8 = 0x70;
/// Half the eraser's width in 1/100 mm.
const ERASER_RADIUS: f32 = 200.0;

/// How often a finished line is evened out: a mouse only knows whole pixels.
const SMOOTHINGS: usize = 2;

/// Holding the pen still at the end of a stroke for this long (seconds) makes a clean shape of it.
const HOLD: f64 = 0.6;
/// How far a pen held still may move, in 1/100 mm.
const TREMBLE: i32 = 80;

/// What the pointer does on the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    /// Writes.
    Pen,
    /// Marks below the ink.
    Marker,
    /// Erases.
    Eraser,
    /// Types text where it clicks.
    Text,
}

/// How wide something is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    /// Narrow.
    Thin,
    /// Usual.
    Medium,
    /// Broad.
    Thick,
}

impl Size {
    fn factor(self) -> f32 {
        match self {
            Size::Thin => 0.6,
            Size::Medium => 1.0,
            Size::Thick => 2.0,
        }
    }

    /// Size of typed letters in 1/100 mm, as on the tablet.
    pub fn letters(self) -> u32 {
        match self {
            Size::Thin => 420,
            Size::Medium => 560,
            Size::Thick => 900,
        }
    }
}

/// Colour and width of a pen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    /// Red, green and blue.
    pub color: [u8; 3],
    /// Width of the line, or size of the letters.
    pub size: Size,
}

/// What was picked in the toolbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PenCase {
    /// The tool in the hand.
    pub held: Held,
    pen: Look,
    nib: Nib,
    marker: Look,
    /// For typed text.
    pub text: Look,
    eraser: Size,
    /// The eraser takes only what it touches, not whole strokes.
    exact: bool,
}

impl Default for PenCase {
    fn default() -> Self {
        let look = |color| Look {
            color,
            size: Size::Medium,
        };
        PenCase {
            held: Held::Pen,
            pen: look([0, 0, 0]),
            nib: Nib::Fountain,
            marker: look([0xFF, 0xC1, 0x07]),
            text: look([0, 0, 0]),
            eraser: Size::Medium,
            exact: false,
        }
    }
}

impl PenCase {
    fn look(&mut self) -> Option<&mut Look> {
        match self.held {
            Held::Pen => Some(&mut self.pen),
            Held::Marker => Some(&mut self.marker),
            Held::Text => Some(&mut self.text),
            Held::Eraser => None,
        }
    }

    /// Half the eraser's width in 1/100 mm.
    pub fn eraser_radius(&self) -> f32 {
        ERASER_RADIUS * self.eraser.factor()
    }

    /// The pointer went down on `page` at the time `now` (seconds).
    /// `None` = the tool does not draw.
    pub fn start(&self, page: Id, point: Point, note: &Notebook, now: f64) -> Option<Drawing> {
        let nib = if self.held == Held::Pen {
            self.nib
        } else {
            Nib::default()
        };
        let ink = |tool, look: Look, width: f32, opacity| {
            let [r, g, b] = look.color;
            let width = (width * look.size.factor()).round() as u32;
            let stroke = Stroke::new(tool, [r, g, b, opacity], width, vec![point]);
            Drawing::Ink {
                page: page.clone(),
                stroke: stroke.with_nib(nib),
                began: now,
                resting: None,
            }
        };
        Some(match self.held {
            Held::Text => return None,
            Held::Pen if nib == Nib::Calligraphy => {
                ink(Tool::Pen, self.pen, CALLIGRAPHY_WIDTH, 255)
            }
            Held::Pen => ink(Tool::Pen, self.pen, PEN_WIDTH, 255),
            Held::Marker => ink(Tool::Marker, self.marker, MARKER_WIDTH, MARKER_OPACITY),
            Held::Eraser => {
                let mut rubber = Drawing::Rubber {
                    radius: self.eraser_radius(),
                    exact: self.exact,
                    last: None,
                    left: HashMap::new(),
                };
                rubber.go_on(page, point, note, now);
                rubber
            }
        })
    }
}

/// What the pointer has done since it went down. The note changes when it goes up.
#[derive(Debug)]
pub enum Drawing {
    /// A new stroke.
    Ink {
        /// Its page.
        page: Id,
        /// As far as it is drawn.
        stroke: Stroke,
        /// When it began, in seconds.
        began: f64,
        /// Where it rests and since when; `None` = it was held already, or has not moved yet.
        resting: Option<(Point, f64)>,
    },
    /// The eraser.
    Rubber {
        /// Half its width.
        radius: f32,
        /// It takes only what it touches.
        exact: bool,
        /// Where it was last.
        last: Option<(Id, Place)>,
        /// What is left of the strokes it touched, for each page.
        left: HashMap<Id, HashMap<Id, Vec<Stroke>>>,
    },
}

impl Drawing {
    /// The pointer moved.
    pub fn go_on(&mut self, page: Id, mut point: Point, note: &Notebook, now: f64) {
        match self {
            Drawing::Ink {
                stroke,
                began,
                resting,
                ..
            } => {
                let trembles = |(at, _): &(Point, f64)| {
                    (at.x - point.x).abs().max((at.y - point.y).abs()) <= TREMBLE
                };
                if !resting.as_ref().is_some_and(trembles) {
                    *resting = Some((point, now));
                }
                point.time = ((now - *began) * 1000.0) as i32;
                let last = stroke.points.last();
                if last.is_none_or(|last| (last.x, last.y) != (point.x, point.y)) {
                    stroke.points.push(point);
                }
            }
            Drawing::Rubber {
                radius,
                exact,
                last,
                left,
            } => {
                let to = [point.x as f32, point.y as f32];
                let from = last.take().filter(|(before, _)| *before == page);
                let way = Rubber {
                    from: from.map_or(to, |(_, from)| from),
                    to,
                    radius: *radius,
                };
                rub(
                    note,
                    &page,
                    way,
                    *exact,
                    left.entry(page.clone()).or_default(),
                );
                *last = Some((page, to));
            }
        }
    }

    /// The seconds until the pen was held still long enough; `None` = it is not held.
    pub fn hold(&self, now: f64) -> Option<f64> {
        match self {
            Drawing::Ink { resting, .. } => resting.map(|(_, since)| since + HOLD - now),
            Drawing::Rubber { .. } => None,
        }
    }

    /// The pen was held still. If that makes a clean shape, the stroke goes into the note with it, so that
    /// undo first brings back what the hand drew. If not, the drawing goes on.
    pub fn snap(mut self, note: &mut Notebook, now: i64) -> Result<Option<Self>, String> {
        if let Drawing::Ink {
            page,
            stroke,
            resting,
            ..
        } = &mut self
        {
            *resting = None;
            if let Some(points) = clean_shape(&stroke.points) {
                let mut clean = stroke.clone();
                clean.points = points;
                let id = note.add_stroke(page, evened(stroke.clone()), now);
                let id = id.map_err(|e| e.to_string())?;
                let clean = vec![(id, vec![Body::Stroke(Arc::new(clean))])];
                note.change(page, clean, Vec::new(), now)
                    .map_err(|e| e.to_string())?;
                return Ok(None);
            }
        }
        Ok(Some(self))
    }

    /// What is left of the stroke `item`; `None` = all of it.
    pub fn left_of(&self, page: &Id, item: &Id) -> Option<&[Stroke]> {
        match self {
            Drawing::Ink { .. } => None,
            Drawing::Rubber { left, .. } => Some(left.get(page)?.get(item)?),
        }
    }

    /// Puts it into the note at the time `now` (milliseconds since 1970). Returns whether that changed
    /// something.
    pub fn finish(self, note: &mut Notebook, now: i64) -> Result<bool, String> {
        match self {
            Drawing::Ink { page, stroke, .. } => {
                note.add_stroke(&page, evened(stroke), now)
                    .map_err(|e| e.to_string())?;
                Ok(true)
            }
            Drawing::Rubber { left, .. } => {
                let mut changed = false;
                for (page, strokes) in left {
                    let body = |s| Body::Stroke(Arc::new(s));
                    let pieces = |s: Vec<Stroke>| s.into_iter().map(body).collect();
                    let strokes = strokes.into_iter().map(|(id, s)| (id, pieces(s)));
                    let done = note.change(&page, strokes.collect(), Vec::new(), now);
                    changed |= done.map_err(|e| e.to_string())?.is_some();
                }
                Ok(changed)
            }
        }
    }
}

fn rub(note: &Notebook, page: &Id, way: Rubber, exact: bool, left: &mut HashMap<Id, Vec<Stroke>>) {
    let page = note.pages().into_iter().find(|p| p.id == *page);
    for item in page.into_iter().flat_map(|p| p.items()) {
        let Body::Stroke(stroke) = &item.body else {
            continue;
        };
        let before = left.get(&item.id).map(Vec::as_slice);
        let before = before.unwrap_or(std::slice::from_ref(stroke.as_ref()));
        let mut is_touched = false;
        let mut after = Vec::new();
        for piece in before {
            match way.cut(piece) {
                Some(rest) => {
                    is_touched = true;
                    after.extend(rest);
                }
                None => after.push(piece.clone()),
            }
        }
        if is_touched {
            left.insert(item.id.clone(), if exact { after } else { Vec::new() });
        }
    }
}

/// The stroke as the note gets it.
fn evened(mut stroke: Stroke) -> Stroke {
    for _ in 0..SMOOTHINGS {
        smooth(&mut stroke.points);
    }
    stroke
}

/// Evens out a line; its ends stay where they are.
fn smooth(points: &mut [Point]) {
    let middle = |a: i32, b: i32, c: i32| {
        let sum = i64::from(a) + 2 * i64::from(b) + i64::from(c);
        (sum / 4) as i32
    };
    let Some(mut before) = points.first().copied() else {
        return;
    };
    for i in 1..points.len().saturating_sub(1) {
        let (point, after) = (points[i], points[i + 1]);
        points[i].x = middle(before.x, point.x, after.x);
        points[i].y = middle(before.y, point.y, after.y);
        before = point;
    }
}

/// Draws the tools to choose from.
pub fn toolbar(ui: &mut Ui, case: &PenCase, dark: bool, actions: &mut Vec<Action>) {
    let mut new = *case;
    for (name, icon, held) in [
        ("Pen", icons::PEN, Held::Pen),
        ("Marker", icons::MARKER, Held::Marker),
        ("Eraser", icons::ERASER, Held::Eraser),
        ("Text", icons::TEXT, Held::Text),
    ] {
        let is_held = new.held == held;
        let button = icon.button(name).selected(is_held);
        let button = button.frame_when_inactive(is_held);
        if ui.add(button).on_hover_text(name).clicked() {
            new.held = held;
        }
    }
    ui.separator();
    if new.held == Held::Pen {
        const NIBS: [(&str, Nib); 4] = [
            ("Fountain pen", Nib::Fountain),
            ("Ballpoint", Nib::Ball),
            ("Calligraphy", Nib::Calligraphy),
            ("Pencil", Nib::Pencil),
        ];
        let name = NIBS.iter().find(|(_, nib)| *nib == new.nib);
        let name = name.map_or("", |(name, _)| *name);
        ui.menu_button(format!("{name} ⏷"), |ui| {
            for (name, nib) in NIBS {
                if ui.selectable_label(new.nib == nib, name).clicked() {
                    new.nib = nib;
                    ui.close();
                }
            }
        });
        ui.separator();
    }
    if new.held == Held::Eraser {
        ui.selectable_value(&mut new.exact, false, "Whole strokes")
            .on_hover_text("Erases every stroke it touches");
        ui.selectable_value(&mut new.exact, true, "Exact")
            .on_hover_text("Erases only what it touches");
        ui.separator();
    }
    let (small, large) = match new.held {
        Held::Text => ("Small", "Large"),
        _ => ("Thin", "Thick"),
    };
    let size = match new.held {
        Held::Pen => &mut new.pen.size,
        Held::Marker => &mut new.marker.size,
        Held::Eraser => &mut new.eraser,
        Held::Text => &mut new.text.size,
    };
    for (name, value, radius) in [
        (small, Size::Thin, 2.5),
        ("Medium", Size::Medium, 4.5),
        (large, Size::Thick, 7.0),
    ] {
        let color = ui.visuals().text_color();
        if dot(ui, name, radius, color, *size == value).clicked() {
            *size = value;
        }
    }
    if let Some(look) = new.look() {
        ui.separator();
        for (name, color) in COLORS {
            if swatch(ui, name, color, look.color == color, dark).clicked() {
                look.color = color;
            }
        }
        let [r, g, b] = look.color;
        let mut own = Color32::from_rgb(r, g, b);
        let button = ui.color_edit_button_srgba(&mut own);
        if button.on_hover_text("Another colour").changed() {
            look.color = [own.r(), own.g(), own.b()];
        }
    }
    if new != *case {
        actions.push(Action::PickPen(new));
    }
}

/// A round button in the colour as it looks on the paper.
pub fn swatch(
    ui: &mut Ui,
    name: &str,
    [r, g, b]: [u8; 3],
    chosen: bool,
    dark: bool,
) -> egui::Response {
    dot(ui, name, 9.0, ink_on_paper([r, g, b, 255], dark), chosen)
}

/// A round button that shows a dot; a ring marks the chosen one.
fn dot(ui: &mut Ui, name: &str, radius: f32, color: Color32, chosen: bool) -> egui::Response {
    let size = egui::Vec2::splat(ui.spacing().interact_size.y);
    let (place, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, chosen, name));
    let painter = ui.painter();
    painter.circle_filled(place.center(), radius, color);
    if chosen || response.hovered() || response.has_focus() {
        let line = egui::Stroke::new(2.0, ui.visuals().hyperlink_color);
        painter.circle_stroke(place.center(), 12.0, line);
    }
    response.on_hover_text(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(x: i32, y: i32) -> Point {
        Point {
            x,
            y,
            pressure: 700,
            time: 0,
        }
    }

    /// Draws along `way`.
    fn draw(case: &PenCase, note: &mut Notebook, way: &[(i32, i32)]) -> bool {
        let page = note.pages()[0].id.clone();
        let mut drawing = case
            .start(page.clone(), point(way[0].0, way[0].1), note, 1.0)
            .unwrap();
        for (x, y) in &way[1..] {
            drawing.go_on(page.clone(), point(*x, *y), note, 1.5);
        }
        drawing.finish(note, 7).unwrap()
    }

    fn strokes(note: &Notebook) -> Vec<Stroke> {
        let strokes = note.pages()[0].items().filter_map(|i| match &i.body {
            Body::Stroke(s) => Some(Stroke::clone(s)),
            _ => None,
        });
        strokes.collect()
    }

    #[test]
    fn a_line_is_written_and_evened_out() {
        let mut note = Notebook::new().unwrap();
        let way = [(0, 0), (400, 0), (400, 0), (400, 400)];
        assert!(draw(&PenCase::default(), &mut note, &way));
        let stroke = &strokes(&note)[0];
        assert_eq!((stroke.tool, stroke.width), (Tool::Pen, 63));
        let points: Vec<_> = stroke.points.iter().map(|p| (p.x, p.y, p.time)).collect();
        // The corner is rounded twice, the ends stay.
        assert_eq!(points, [(0, 0, 0), (250, 150, 500), (400, 400, 500)]);
    }

    #[test]
    fn a_line_held_at_its_end_becomes_straight() {
        let mut note = Notebook::new().unwrap();
        let page = note.pages()[0].id.clone();
        let mut line = PenCase::default()
            .start(page.clone(), point(0, 0), &note, 1.0)
            .unwrap();
        assert_eq!(line.hold(9.0), None);
        for (x, y, time) in [(2_000, 60, 1.2), (4_000, 0, 1.4), (4_050, 9, 1.7)] {
            line.go_on(page.clone(), point(x, y), &note, time);
        }
        assert!(
            (line.hold(1.5).unwrap() - 0.5).abs() < 1e-9,
            "trembling counts as still"
        );
        assert!(line.snap(&mut note, 5).unwrap().is_none());
        assert!(strokes(&note)[0].points.len() > 10);
        note.undo();
        assert_eq!(strokes(&note)[0].points.len(), 4, "what the hand drew");
        note.undo();
        assert!(strokes(&note).is_empty());
        // Writing goes on after a rest.
        let mut hook = PenCase::default()
            .start(page.clone(), point(0, 0), &note, 1.0)
            .unwrap();
        hook.go_on(page.clone(), point(2_000, 0), &note, 1.1);
        hook.go_on(page.clone(), point(2_000, 2_000), &note, 1.2);
        let hook = hook.snap(&mut note, 5).unwrap().unwrap();
        assert_eq!(hook.hold(3.0), None, "asked only once");
    }

    #[test]
    fn the_eraser_takes_strokes_or_parts_in_one_step() {
        let mut note = Notebook::new().unwrap();
        let mut case = PenCase::default();
        draw(&case, &mut note, &[(0, 5_000), (9_000, 5_000)]);
        case.held = Held::Marker;
        draw(&case, &mut note, &[(0, 9_000), (9_000, 9_000)]);
        case.held = Held::Eraser;
        assert!(!draw(&case, &mut note, &[(4_500, 1_000), (4_600, 1_000)]));
        case.exact = true;
        assert!(draw(&case, &mut note, &[(4_500, 4_000), (4_500, 6_000)]));
        assert_eq!(strokes(&note).len(), 3);
        note.undo();
        case.exact = false;
        assert!(draw(&case, &mut note, &[(4_500, 1_000), (4_500, 12_000)]));
        assert!(strokes(&note).is_empty());
        note.undo();
        assert_eq!(strokes(&note).len(), 2);
    }
}
