//! What is in the hand while writing on a pen note, and the line that is being drawn.

use std::collections::HashMap;
use std::fmt;
use std::ops::RangeInclusive;
use std::sync::Arc;

use knowlify_core::ink::{
    clean_shape, Body, Id, Nib, Notebook, Place, Point, Rubber, Stroke, Tool,
};

use crate::lasso::{Choice, Pull};

/// The widths to choose from, as on the tablet.
pub const WIDTHS: RangeInclusive<u32> = 1..=100;
/// The usual one.
const USUAL_WIDTH: u32 = 30;

/// The usual widths in 1/100 mm and the opacity of the marker, as on the tablet.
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
/// A loop that stays this close to its start is only a click, in 1/100 mm.
const CLICK: f32 = 150.0;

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
    /// Chooses things.
    Lasso,
}

/// How large typed letters are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    /// Small.
    Thin,
    /// Usual.
    Medium,
    /// Large.
    Thick,
}

impl Size {
    /// Size of typed letters in 1/100 mm, as on the tablet.
    pub fn letters(self) -> u32 {
        match self {
            Size::Thin => 420,
            Size::Medium => 560,
            Size::Thick => 900,
        }
    }
}

/// Colour and size of typed text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    /// Red, green and blue.
    pub color: [u8; 3],
    /// Size of the letters.
    pub size: Size,
}

/// Colour and width of a pen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Ink {
    color: [u8; 3],
    width: u32,
}

/// How many pens can be kept for quick use, as on the tablet.
const MAX_FAVORITES: usize = 6;

/// A pen or marker kept for quick use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Favorite {
    /// A marker, not a pen.
    pub is_marker: bool,
    /// The tip; always the usual one for a marker.
    pub nib: Nib,
    ink: Ink,
}

impl Favorite {
    /// Its colour.
    pub fn color(&self) -> [u8; 3] {
        self.ink.color
    }

    /// Its width, one of [`WIDTHS`].
    pub fn width(&self) -> u32 {
        self.ink.width
    }
}

/// What was picked in the toolbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PenCase {
    /// The tool in the hand.
    pub held: Held,
    pen: Ink,
    /// The tip of the pen.
    pub nib: Nib,
    marker: Ink,
    /// For typed text.
    pub text: Look,
    eraser: u32,
    /// The eraser takes only what it touches, not whole strokes.
    pub is_exact: bool,
    /// The eraser leaves what pens wrote.
    pub only_marker: bool,
    /// Pen and marker draw only straight lines. Not remembered: the next day it would surprise.
    pub is_straight: bool,
    /// The colours next to the tools.
    pub quick: [[u8; 3]; 3],
    /// Pens kept for quick use, without gaps.
    favorites: [Option<Favorite>; MAX_FAVORITES],
}

impl Default for PenCase {
    fn default() -> Self {
        let ink = |color| Ink {
            color,
            width: USUAL_WIDTH,
        };
        PenCase {
            held: Held::Pen,
            pen: ink([0, 0, 0]),
            nib: Nib::Fountain,
            marker: ink([0xFF, 0xC1, 0x07]),
            text: Look {
                color: [0, 0, 0],
                size: Size::Medium,
            },
            eraser: USUAL_WIDTH,
            is_exact: false,
            only_marker: false,
            is_straight: false,
            favorites: [None; MAX_FAVORITES],
            quick: [[0, 0, 0], [0x1E, 0x5B, 0xD0], [0xD3, 0x2F, 0x2F]],
        }
    }
}

/// As it is remembered for the next start: one thing per line.
impl fmt::Display for PenCase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let size = match self.text.size {
            Size::Thin => "small",
            Size::Medium => "medium",
            Size::Thick => "large",
        };
        let Ink { color, width } = self.pen;
        writeln!(f, "pen {} {width} {}", hex(color), self.nib.name())?;
        let Ink { color, width } = self.marker;
        writeln!(f, "marker {} {width}", hex(color))?;
        writeln!(f, "text {} {size}", hex(self.text.color))?;
        let part = if self.is_exact { "exact" } else { "strokes" };
        let what = if self.only_marker { "marker" } else { "all" };
        writeln!(f, "eraser {} {part} {what}", self.eraser)?;
        let [a, b, c] = self.quick.map(hex);
        writeln!(f, "quick {a} {b} {c}")?;
        for favorite in self.favorites() {
            let kind = if favorite.is_marker { "marker" } else { "pen" };
            let (color, width) = (hex(favorite.color()), favorite.width());
            writeln!(f, "favorite {kind} {color} {width} {}", favorite.nib.name())?;
        }
        Ok(())
    }
}

/// Writes a colour as `#1E5BD0`.
pub fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// The colour written as `#1E5BD0`.
pub fn color_of(text: &str) -> Option<[u8; 3]> {
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

fn width_of(text: &str) -> Option<u32> {
    text.parse().ok().filter(|w| WIDTHS.contains(w))
}

impl PenCase {
    /// What [`PenCase::to_string`] wrote. Lines that cannot be read leave things as usual.
    pub fn read(text: &str) -> Self {
        let mut case = PenCase::default();
        for line in text.lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            // A line counts only as a whole.
            let _ = case.read_line(&words);
        }
        case
    }

    fn read_line(&mut self, words: &[&str]) -> Option<()> {
        let ink = |color, width| {
            let (color, width) = (color_of(color)?, width_of(width)?);
            Some(Ink { color, width })
        };
        match words {
            ["pen", color, width, nib] => {
                let nib = Nib::from_name(nib)?;
                self.pen = ink(color, width)?;
                self.nib = nib;
            }
            ["marker", color, width] => self.marker = ink(color, width)?,
            ["text", color, size] => {
                let size = match *size {
                    "small" => Size::Thin,
                    "medium" => Size::Medium,
                    "large" => Size::Thick,
                    _ => return None,
                };
                let color = color_of(color)?;
                self.text = Look { color, size };
            }
            ["eraser", width, part, what] => {
                self.eraser = width_of(width)?;
                self.is_exact = *part == "exact";
                self.only_marker = *what == "marker";
            }
            ["favorite", kind @ ("pen" | "marker"), color, width, nib] => {
                let favorite = Favorite {
                    is_marker: *kind == "marker",
                    nib: Nib::from_name(nib)?,
                    ink: ink(color, width)?,
                };
                if !self.is_favorite(&favorite) {
                    self.toggle(favorite);
                }
            }
            ["quick", a, b, c] => self.quick = [color_of(a)?, color_of(b)?, color_of(c)?],
            _ => {}
        }
        Some(())
    }

    /// The pens kept for quick use.
    pub fn favorites(&self) -> impl Iterator<Item = Favorite> + '_ {
        self.favorites.iter().flatten().copied()
    }

    /// The pen or marker in the hand; `None` = another tool.
    pub fn in_hand(&self) -> Option<Favorite> {
        let (is_marker, nib, ink) = match self.held {
            Held::Pen => (false, self.nib, self.pen),
            Held::Marker => (true, Nib::default(), self.marker),
            Held::Eraser | Held::Text | Held::Lasso => return None,
        };
        Some(Favorite {
            is_marker,
            nib,
            ink,
        })
    }

    /// Whether this pen is kept.
    pub fn is_favorite(&self, pen: &Favorite) -> bool {
        self.favorites().any(|kept| kept == *pen)
    }

    /// Whether there is room for one more.
    pub fn can_keep(&self) -> bool {
        self.favorites().count() < MAX_FAVORITES
    }

    /// Keeps this pen, or no longer. Nothing happens if there is no room.
    pub fn toggle(&mut self, pen: Favorite) {
        let was_kept = self.is_favorite(&pen);
        let others: Vec<_> = self.favorites().filter(|kept| *kept != pen).collect();
        let new = (!was_kept).then_some(pen);
        let mut kept = others.into_iter().chain(new);
        self.favorites = std::array::from_fn(|_| kept.next());
    }

    /// Takes a kept pen into the hand.
    pub fn take(&mut self, pen: Favorite) {
        if pen.is_marker {
            self.held = Held::Marker;
            self.marker = pen.ink;
        } else {
            self.held = Held::Pen;
            self.pen = pen.ink;
            self.nib = pen.nib;
        }
    }

    /// The colour of the tool in the hand; `None` = it has none.
    pub fn color(&self) -> Option<[u8; 3]> {
        match self.held {
            Held::Pen => Some(self.pen.color),
            Held::Marker => Some(self.marker.color),
            Held::Text => Some(self.text.color),
            Held::Eraser | Held::Lasso => None,
        }
    }

    /// Gives the tool in the hand this colour.
    pub fn set_color(&mut self, color: [u8; 3]) {
        match self.held {
            Held::Pen => self.pen.color = color,
            Held::Marker => self.marker.color = color,
            Held::Text => self.text.color = color,
            Held::Eraser | Held::Lasso => {}
        }
    }

    /// The width of the tool in the hand, one of [`WIDTHS`]; `None` = it has none.
    pub fn width(&mut self) -> Option<&mut u32> {
        match self.held {
            Held::Pen => Some(&mut self.pen.width),
            Held::Marker => Some(&mut self.marker.width),
            Held::Eraser => Some(&mut self.eraser),
            Held::Text | Held::Lasso => None,
        }
    }

    /// Half the eraser's width in 1/100 mm.
    pub fn eraser_radius(&self) -> f32 {
        ERASER_RADIUS * self.eraser as f32 / USUAL_WIDTH as f32
    }

    /// The pointer went down on `page` at the time `now` (seconds).
    /// `None` = the tool does not draw.
    pub fn start(&self, page: Id, point: Point, note: &Notebook, now: f64) -> Option<Drawing> {
        let nib = if self.held == Held::Pen {
            self.nib
        } else {
            Nib::default()
        };
        let ink = |tool, look: Ink, width: f32, opacity| {
            let [r, g, b] = look.color;
            let width = width * look.width as f32 / USUAL_WIDTH as f32;
            let width = width.round().max(1.0) as u32;
            let stroke = Stroke::new(tool, [r, g, b, opacity], width, vec![point]);
            Drawing::Ink {
                page: page.clone(),
                stroke: stroke.with_nib(nib),
                began: now,
                resting: None,
                is_straight: self.is_straight,
            }
        };
        Some(match self.held {
            Held::Text | Held::Lasso => return None,
            Held::Pen if nib == Nib::Calligraphy => {
                ink(Tool::Pen, self.pen, CALLIGRAPHY_WIDTH, 255)
            }
            Held::Pen => ink(Tool::Pen, self.pen, PEN_WIDTH, 255),
            Held::Marker => ink(Tool::Marker, self.marker, MARKER_WIDTH, MARKER_OPACITY),
            Held::Eraser => {
                let mut rubber = Drawing::Rubber {
                    radius: self.eraser_radius(),
                    exact: self.is_exact,
                    only_marker: self.only_marker,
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
        /// Only its two ends count.
        is_straight: bool,
    },
    /// The eraser.
    Rubber {
        /// Half its width.
        radius: f32,
        /// It takes only what it touches.
        exact: bool,
        /// It leaves what pens wrote.
        only_marker: bool,
        /// Where it was last.
        last: Option<(Id, Place)>,
        /// What is left of the strokes it touched, for each page.
        left: HashMap<Id, HashMap<Id, Vec<Stroke>>>,
    },
    /// The lasso's loop.
    Loop {
        /// Its page.
        page: Id,
        /// As far as it is drawn.
        way: Vec<Place>,
        /// What a click without a loop chooses.
        hit: Option<Id>,
        /// What was chosen before.
        before: Option<Choice>,
    },
    /// Chosen things are moved, scaled or turned.
    Pull(Pull),
}

impl Drawing {
    /// The pointer moved.
    pub fn go_on(&mut self, page: Id, mut point: Point, note: &Notebook, now: f64) {
        match self {
            Drawing::Ink {
                stroke,
                began,
                resting,
                is_straight,
                ..
            } => {
                let trembles = |(at, _): &(Point, f64)| {
                    (at.x - point.x).abs().max((at.y - point.y).abs()) <= TREMBLE
                };
                if *is_straight {
                    stroke.points.truncate(1);
                } else if !resting.as_ref().is_some_and(trembles) {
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
                only_marker,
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
                let left = left.entry(page.clone()).or_default();
                rub(note, &page, way, (*exact, *only_marker), left);
                *last = Some((page, to));
            }
            Drawing::Loop { way, .. } => way.push([point.x as f32, point.y as f32]),
            Drawing::Pull(pull) => pull.to = [point.x, point.y],
        }
    }

    /// The seconds until the pen was held still long enough; `None` = it is not held.
    pub fn hold(&self, now: f64) -> Option<f64> {
        match self {
            Drawing::Ink { resting, .. } => resting.map(|(_, since)| since + HOLD - now),
            Drawing::Rubber { .. } | Drawing::Loop { .. } | Drawing::Pull(_) => None,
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

    /// The page it stays on; `None` = it goes where it is moved.
    pub fn page(&self) -> Option<&Id> {
        match self {
            Drawing::Ink { page, .. } | Drawing::Loop { page, .. } => Some(page),
            Drawing::Pull(pull) => Some(&pull.choice.page),
            Drawing::Rubber { .. } => None,
        }
    }

    /// What the finished loop takes; `None` = it is no loop.
    pub fn chosen(&self, note: &Notebook) -> Option<Choice> {
        let Drawing::Loop { page, way, hit, .. } = self else {
            return None;
        };
        let start = way.first()?;
        let is_far = |at: &Place| (0..2).any(|i| (at[i] - start[i]).abs() > CLICK);
        let ids = if way.iter().any(is_far) {
            note.items_in(page, way)
        } else {
            hit.iter().cloned().collect()
        };
        let page = page.clone();
        Some(Choice { page, ids })
    }

    /// What is left of the stroke `item`; `None` = all of it.
    pub fn left_of(&self, page: &Id, item: &Id) -> Option<&[Stroke]> {
        match self {
            Drawing::Ink { .. } | Drawing::Loop { .. } | Drawing::Pull(_) => None,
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
            Drawing::Loop { .. } => Ok(false),
            Drawing::Pull(pull) => {
                let Some(by) = pull.movement() else {
                    return Ok(false);
                };
                let Choice { page, ids } = &pull.choice;
                let done = note.transform(page, ids, &by);
                Ok(done.map_err(|e| e.to_string())?.is_some())
            }
        }
    }
}

/// Takes away what lies in the `way` on `page`.
fn rub(
    note: &Notebook,
    page: &Id,
    way: Rubber,
    (exact, only_marker): (bool, bool),
    left: &mut HashMap<Id, Vec<Stroke>>,
) {
    let page = note.pages().into_iter().find(|p| p.id == *page);
    for item in page.into_iter().flat_map(|p| p.items()) {
        let Body::Stroke(stroke) = &item.body else {
            continue;
        };
        if only_marker && stroke.tool != Tool::Marker {
            continue;
        }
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

/// The stroke as the note gets it, and as it is shown while it is drawn.
pub fn evened(mut stroke: Stroke) -> Stroke {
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
        case.is_exact = true;
        assert!(draw(&case, &mut note, &[(4_500, 4_000), (4_500, 6_000)]));
        assert_eq!(strokes(&note).len(), 3);
        note.undo();
        case.is_exact = false;
        assert!(draw(&case, &mut note, &[(4_500, 1_000), (4_500, 12_000)]));
        assert!(strokes(&note).is_empty());
        note.undo();
        assert_eq!(strokes(&note).len(), 2);
    }

    #[test]
    fn straight_lines_keep_only_their_ends() {
        let mut note = Notebook::new().unwrap();
        let case = PenCase {
            is_straight: true,
            ..PenCase::default()
        };
        draw(&case, &mut note, &[(0, 0), (900, 4_000), (5_000, 1_000)]);
        let points = &strokes(&note)[0].points;
        let ends: Vec<_> = points.iter().map(|p| (p.x, p.y)).collect();
        assert_eq!(ends, [(0, 0), (5_000, 1_000)]);
    }

    #[test]
    fn the_eraser_can_leave_what_pens_wrote() {
        let mut note = Notebook::new().unwrap();
        let mut case = PenCase::default();
        draw(&case, &mut note, &[(0, 5_000), (9_000, 5_000)]);
        case.held = Held::Marker;
        draw(&case, &mut note, &[(0, 5_000), (9_000, 5_000)]);
        case.held = Held::Eraser;
        case.only_marker = true;
        assert!(draw(&case, &mut note, &[(4_500, 1_000), (4_500, 9_000)]));
        let left = strokes(&note);
        assert_eq!((left.len(), left[0].tool), (1, Tool::Pen));
    }

    #[test]
    fn the_pens_are_remembered() {
        let mut case = PenCase {
            pen: Ink {
                color: [1, 2, 0xFF],
                width: 100,
            },
            nib: Nib::Pencil,
            text: Look {
                color: [9, 9, 9],
                size: Size::Thick,
            },
            eraser: 1,
            is_exact: true,
            only_marker: true,
            quick: [[1, 1, 1], [2, 2, 2], [3, 3, 3]],
            ..PenCase::default()
        };
        case.toggle(case.in_hand().unwrap());
        case.held = Held::Marker;
        case.toggle(case.in_hand().unwrap());
        case.held = Held::Pen;
        assert_eq!(PenCase::read(&case.to_string()), case);
        let odd = "pen #000000 101 ball\nmarker #12345\nmarker #+12345 9\nquick\n\u{0}\neraser 7 exact all";
        let expected = PenCase {
            eraser: 7,
            is_exact: true,
            ..PenCase::default()
        };
        assert_eq!(PenCase::read(odd), expected);
    }

    #[test]
    fn favourite_pens_are_kept_taken_and_let_go() {
        let mut case = PenCase::default();
        let kept: Vec<_> = (1..=7)
            .map(|width| {
                *case.width().unwrap() = width;
                let pen = case.in_hand().unwrap();
                case.toggle(pen);
                pen
            })
            .collect();
        assert!(!case.can_keep());
        assert_eq!(case.favorites().collect::<Vec<_>>(), kept[..6]);

        case.held = Held::Marker;
        case.take(kept[2]);
        assert_eq!((case.held, case.in_hand()), (Held::Pen, Some(kept[2])));
        case.toggle(kept[2]);
        assert!(!case.is_favorite(&kept[2]) && case.can_keep());
        assert_eq!(case.favorites().nth(2), Some(kept[3]), "without a gap");

        case.held = Held::Marker;
        let marker = case.in_hand().unwrap();
        case.held = Held::Pen;
        case.take(marker);
        assert_eq!(case.held, Held::Marker);
        case.held = Held::Eraser;
        assert_eq!(case.in_hand(), None);
    }
}
