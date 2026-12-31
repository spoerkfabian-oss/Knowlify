//! What a pen note consists of.
//!
//! Lengths are whole numbers in 1/100 mm, measured from the page's top left corner.

use std::sync::Arc;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::value::RawValue;
use serde_json::{Map, Value};

/// Fields a newer version may have added; written back unchanged.
pub(super) type Extra = Map<String, Value>;

/// Width of an A4 page.
pub const A4_WIDTH: u32 = 21_000;

/// A random name for a page or an item, the same on all devices.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct Id(String);

impl Id {
    /// A new one: 96 random bits, so two devices never pick the same.
    pub(super) fn random() -> Result<Self, getrandom::Error> {
        let mut bytes = [0_u8; 12];
        getrandom::fill(&mut bytes)?;
        Ok(Id(bytes.iter().map(|b| format!("{b:02x}")).collect()))
    }

    /// The text form.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Id {
    type Error = &'static str;

    /// Ids become file names inside the archive, so only harmless characters are let in.
    fn try_from(text: String) -> Result<Self, Self::Error> {
        let fine = (1..=64).contains(&text.len())
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
        fine.then_some(Id(text)).ok_or("not a valid id")
    }
}

/// What a page looks like before anything is written on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Background {
    /// `blank`, `ruled`, `grid` or `dots`; anything else comes from a newer version.
    pub kind: String,
    /// Distance between lines or dots.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing: Option<u32>,
    /// Colour of the paper (red, green, blue, alpha); `None` = white, or dark while the app is dark.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        serialize_with = "write_paper_color",
        deserialize_with = "read_paper_color"
    )]
    pub color: Option<[u8; 4]>,
    /// Grows with each change; missing = never changed.
    #[serde(default, skip_serializing_if = "is_unchanged")]
    pub(super) rev: u64,
    #[serde(flatten)]
    pub(super) extra: Extra,
}

fn is_unchanged(rev: &u64) -> bool {
    *rev == 0
}

impl Background {
    /// Lines like in an exercise book.
    pub fn ruled() -> Self {
        Background {
            kind: "ruled".to_owned(),
            spacing: Some(840),
            color: None,
            rev: 0,
            extra: Extra::new(),
        }
    }

    /// Paper with nothing on it.
    pub fn blank() -> Self {
        Background {
            kind: "blank".to_owned(),
            spacing: None,
            color: None,
            rev: 0,
            extra: Extra::new(),
        }
    }

    /// Paper of this kind with this distance between lines or dots.
    pub fn new(kind: &str, spacing: u32) -> Self {
        Background {
            kind: kind.to_owned(),
            spacing: Some(spacing),
            color: None,
            rev: 0,
            extra: Extra::new(),
        }
    }

    /// The same paper in this colour.
    pub fn with_color(self, color: Option<[u8; 4]>) -> Self {
        Background { color, ..self }
    }

    /// Whether dark ink could not be read on the paper's own colour; `None` = it has none.
    pub fn is_dark(&self) -> Option<bool> {
        self.color.map(|[r, g, b, _]| {
            let light = 299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b);
            light < 110_000
        })
    }
}

/// A page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Page {
    /// Its name.
    pub id: Id,
    /// Width.
    pub width: u32,
    /// Height; `None` = the page grows as far as something is written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// The paper.
    pub background: Background,
    /// Everything on the page, from bottom to top, with traces of what was erased.
    pub(super) items: Vec<Item>,
    #[serde(flatten)]
    pub(super) extra: Extra,
}

impl Page {
    /// Whether it shows a page of a PDF. Such a page stays white.
    pub fn is_printed(&self) -> bool {
        let pdf = |i: &Item| matches!(&i.body, Body::Picture(p) if p.page.is_some());
        self.items().any(pdf)
    }

    pub(super) fn endless(id: Id) -> Self {
        Page {
            id,
            width: A4_WIDTH,
            height: None,
            background: Background::ruled(),
            items: Vec::new(),
            extra: Extra::new(),
        }
    }

    /// What is on the page, from bottom to top.
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| !i.body.is_erased())
    }

    /// The item `id`, unless it is erased.
    pub fn item(&self, id: &Id) -> Option<&Item> {
        self.items().find(|i| i.id == *id)
    }
}

/// Something on a page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Box<RawValue>", into = "Map<String, Value>")]
pub struct Item {
    /// Its name.
    pub id: Id,
    /// Grows with every change; the higher one wins when two devices are brought together.
    pub(super) rev: u64,
    /// When it was made, in milliseconds since 1970. Also the order from bottom to top.
    pub at: i64,
    /// What it is.
    pub body: Body,
}

/// The kinds of items.
#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    /// Handwriting. Shared, so copying a whole note to save it in the background is quick.
    Stroke(Arc<Stroke>),
    /// Typed text.
    Text(TextBox),
    /// A picture or the page of a PDF.
    Picture(Picture),
    /// It was erased. Remembered, so it does not come back from another device. Holds
    /// what a newer version added.
    Erased(Map<String, Value>),
    /// From a newer version of Knowlify. Kept, but not shown.
    Unknown(Map<String, Value>),
}

impl Body {
    pub(super) fn is_erased(&self) -> bool {
        matches!(self, Body::Erased(_))
    }
}

/// Typed text on a page. Lines are broken to fit the width; `\n` starts a new one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextBox {
    /// Left border.
    pub x: i32,
    /// Top border.
    pub y: i32,
    /// Width.
    pub width: u32,
    /// Size of the letters.
    pub size: u32,
    /// Height of a line. `None` = as the font wants it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// Red, green, blue and opacity, written as `rrggbbaa`.
    #[serde(serialize_with = "write_color", deserialize_with = "read_color")]
    pub color: [u8; 4],
    /// The text.
    pub text: String,
    #[serde(flatten)]
    extra: Extra,
}

impl TextBox {
    /// A new one with its top left corner at `place`.
    pub fn new(place: [i32; 2], width: u32, size: u32, color: [u8; 4], text: String) -> Self {
        TextBox {
            x: place[0],
            y: place[1],
            width,
            size,
            line: None,
            color,
            text,
            extra: Extra::new(),
        }
    }
}

/// A picture or the page of a PDF. The file itself is part of the note.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Picture {
    /// Left border, before turning.
    pub x: i32,
    /// Top border, before turning.
    pub y: i32,
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
    /// Turned clockwise around its middle, in 1/100 degrees.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub angle: i32,
    /// Name of the file in the note, see [`super::media_name`].
    pub media: String,
    /// Which page of a PDF, from 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    /// The visible part in pixels of the picture: left, top, right, bottom. `None` = all of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<[u32; 4]>,
    #[serde(flatten)]
    extra: Extra,
}

fn is_zero(n: &i32) -> bool {
    *n == 0
}

impl Picture {
    /// A whole, upright picture. `place` is left, top; `size` is width, height.
    pub fn new(place: [i32; 2], size: [u32; 2], media: String) -> Self {
        Picture {
            x: place[0],
            y: place[1],
            width: size[0],
            height: size[1],
            angle: 0,
            media,
            page: None,
            crop: None,
            extra: Extra::new(),
        }
    }
}

fn color_text(color: [u8; 4]) -> String {
    color.iter().map(|c| format!("{c:02x}")).collect()
}

fn parse_color(text: &str) -> Result<[u8; 4], &'static str> {
    (text.len() == 8)
        .then(|| u32::from_str_radix(text, 16).ok())
        .flatten()
        .map(u32::to_be_bytes)
        .ok_or("not a valid colour")
}

fn write_color<S: Serializer>(color: &[u8; 4], to: S) -> Result<S::Ok, S::Error> {
    to.serialize_str(&color_text(*color))
}

fn read_color<'de, D: Deserializer<'de>>(from: D) -> Result<[u8; 4], D::Error> {
    parse_color(&String::deserialize(from)?).map_err(D::Error::custom)
}

fn write_paper_color<S: Serializer>(color: &Option<[u8; 4]>, to: S) -> Result<S::Ok, S::Error> {
    color.map(color_text).serialize(to)
}

fn read_paper_color<'de, D: Deserializer<'de>>(from: D) -> Result<Option<[u8; 4]>, D::Error> {
    let text = Option::<String>::deserialize(from)?;
    let color = text.map(|text| parse_color(&text)).transpose();
    color.map_err(D::Error::custom)
}

/// What a stroke was written with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    /// Ink.
    Pen,
    /// See-through colour below the ink.
    Marker,
}

/// The tip of a [`Tool::Pen`]. Versions that do not know one draw it as a fountain pen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Nib {
    /// Wider with more pressure.
    #[default]
    Fountain,
    /// The same width everywhere.
    Ball,
    /// Broad and slanted: thin along a line that rises to the right, wide across it.
    Calligraphy,
    /// Darker with more pressure.
    Pencil,
}

/// Thickness of the calligraphy nib, as a part of its breadth.
const NIB_EDGE: f32 = 0.2;

/// How a stroke's file calls its nib.
const NIB: &str = "nib";

impl Nib {
    /// All of them.
    pub const ALL: [Nib; 4] = [Nib::Fountain, Nib::Ball, Nib::Calligraphy, Nib::Pencil];

    /// Its name in files.
    pub fn name(self) -> &'static str {
        match self {
            Nib::Fountain => "fountain",
            Nib::Ball => "ball",
            Nib::Calligraphy => "calligraphy",
            Nib::Pencil => "pencil",
        }
    }

    /// The nib with this name.
    pub fn from_name(name: &str) -> Option<Self> {
        Nib::ALL.into_iter().find(|nib| nib.name() == name)
    }

    /// Width and opacity, as parts of those of the stroke, where the pen goes from `from` to `to`. For
    /// [`Nib::Calligraphy`] the width of the thin edge that [`Stroke::edge`] sweeps along the line.
    pub fn look(self, from: &Point, to: &Point) -> (f32, f32) {
        let pressure = (from.pressure as f32 + to.pressure as f32) / 2_000.0;
        match self {
            Nib::Fountain => (pressure.clamp(0.4, 1.0), 1.0),
            Nib::Ball => (1.0, 1.0),
            Nib::Calligraphy => (NIB_EDGE, 1.0),
            Nib::Pencil => (1.0, (0.25 + 0.75 * pressure).clamp(0.3, 1.0)),
        }
    }
}

/// One line drawn without lifting the pen. Holds what the pen reported, not how it is drawn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "StrokeFile", into = "StrokeFile")]
pub struct Stroke {
    /// Pen or marker.
    pub tool: Tool,
    /// Tip of the pen; a marker has only one.
    pub nib: Nib,
    /// Red, green, blue and opacity.
    pub color: [u8; 4],
    /// Width at normal pressure.
    pub width: u32,
    /// The way of the pen.
    pub points: Vec<Point>,
    extra: Extra,
}

/// Where the pen was at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Point {
    /// Position from the left.
    pub x: i32,
    /// Position from the top.
    pub y: i32,
    /// Pressure from 0 to 1000.
    pub pressure: i32,
    /// Milliseconds since the stroke began.
    pub time: i32,
}

impl Stroke {
    /// A new stroke.
    pub fn new(tool: Tool, color: [u8; 4], width: u32, points: Vec<Point>) -> Self {
        Stroke {
            tool,
            nib: Nib::default(),
            color,
            width,
            points,
            extra: Extra::new(),
        }
    }

    /// The same stroke with another nib.
    pub fn with_nib(self, nib: Nib) -> Self {
        Stroke { nib, ..self }
    }

    /// From the middle of a calligraphy nib to its upper right end, in 1/100 mm; `None` = another nib.
    pub fn edge(&self) -> Option<[f32; 2]> {
        let half = self.width as f32 * (1.0 - NIB_EDGE) / 2.0 * std::f32::consts::FRAC_1_SQRT_2;
        (self.tool == Tool::Pen && self.nib == Nib::Calligraphy).then_some([half, -half])
    }

    /// The same pen along other points. Their time starts at 0 again.
    pub(super) fn with_points(&self, mut points: Vec<Point>) -> Self {
        let start = points.first().map_or(0, |p| p.time);
        for point in &mut points {
            point.time = point.time.saturating_sub(start);
        }
        Stroke {
            points,
            extra: self.extra.clone(),
            ..*self
        }
    }
}

/// How a stroke is written to the file: each number as the difference to the one before, which
/// packs to about a quarter.
#[derive(Serialize, Deserialize)]
struct StrokeFile {
    tool: Tool,
    /// `rrggbbaa`
    color: String,
    width: u32,
    x: Vec<i32>,
    y: Vec<i32>,
    p: Vec<i32>,
    t: Vec<i32>,
    #[serde(flatten)]
    extra: Extra,
}

fn differences(points: &[Point], part: fn(&Point) -> i32) -> Vec<i32> {
    let mut last = 0_i32;
    points
        .iter()
        .map(|p| {
            // Wrapping here and in `sums` cancels out, so every number survives.
            let step = part(p).wrapping_sub(last);
            last = part(p);
            step
        })
        .collect()
}

fn sums(steps: Vec<i32>) -> impl Iterator<Item = i32> {
    steps.into_iter().scan(0_i32, |sum, step| {
        *sum = sum.wrapping_add(step);
        Some(*sum)
    })
}

impl From<Stroke> for StrokeFile {
    fn from(mut s: Stroke) -> Self {
        if s.nib != Nib::default() {
            s.extra.insert(NIB.to_owned(), s.nib.name().into());
        }
        StrokeFile {
            tool: s.tool,
            color: color_text(s.color),
            width: s.width,
            x: differences(&s.points, |p| p.x),
            y: differences(&s.points, |p| p.y),
            p: differences(&s.points, |p| p.pressure),
            t: differences(&s.points, |p| p.time),
            extra: s.extra,
        }
    }
}

impl TryFrom<StrokeFile> for Stroke {
    type Error = &'static str;

    fn try_from(mut f: StrokeFile) -> Result<Self, Self::Error> {
        let color = parse_color(&f.color)?;
        if [f.y.len(), f.p.len(), f.t.len()] != [f.x.len(); 3] {
            return Err("a stroke's lists differ in length");
        }
        let points = sums(f.x)
            .zip(sums(f.y))
            .zip(sums(f.p).zip(sums(f.t)))
            .map(|((x, y), (pressure, time))| Point {
                x,
                y,
                pressure,
                time,
            })
            .collect();
        // One of a newer version stays where it is, to be written back.
        let nib = f.extra.get(NIB).and_then(Value::as_str);
        let nib = nib.and_then(Nib::from_name);
        if nib.is_some() {
            f.extra.remove(NIB);
        }
        Ok(Stroke {
            tool: f.tool,
            nib: nib.unwrap_or_default(),
            color,
            width: f.width,
            points,
            extra: f.extra,
        })
    }
}

const HEAD_KEYS: [&str; 3] = ["id", "rev", "at"];

/// The part of an item that every kind has: [`HEAD_KEYS`].
#[derive(Serialize, Deserialize)]
struct Head {
    id: Id,
    rev: u64,
    at: i64,
}

/// What decides how the rest of an item is read.
#[derive(Deserialize)]
struct Kind {
    #[serde(rename = "type")]
    kind: Option<Value>,
    tool: Option<Value>,
}

impl TryFrom<Box<RawValue>> for Item {
    type Error = serde_json::Error;

    /// Strokes are read straight into their lists: a detour through [`Value`] would take ten times
    /// the memory.
    fn try_from(raw: Box<RawValue>) -> Result<Self, Self::Error> {
        let json = raw.get();
        let head: Head = serde_json::from_str(json)?;
        let Kind { kind, tool } = serde_json::from_str(json)?;
        let rest = || -> Result<Extra, serde_json::Error> {
            let mut map: Extra = serde_json::from_str(json)?;
            map.retain(|key, _| !HEAD_KEYS.contains(&key.as_str()));
            Ok(map)
        };
        let body = match kind.as_ref().and_then(Value::as_str) {
            Some("erased") => {
                let mut extra = rest()?;
                extra.remove("type");
                Body::Erased(extra)
            }
            // An unknown pen is no damage: keep the stroke for the version that knows it.
            Some("stroke") if tool.is_some_and(|t| Tool::deserialize(t).is_ok()) => {
                let mut stroke: Stroke = serde_json::from_str(json)?;
                stroke
                    .extra
                    .retain(|key, _| key != "type" && !HEAD_KEYS.contains(&key.as_str()));
                Body::Stroke(Arc::new(stroke))
            }
            Some("picture") => {
                let mut fields = rest()?;
                fields.remove("type");
                match serde_json::from_value(Value::Object(fields)) {
                    Ok(picture) => Body::Picture(picture),
                    Err(_) => Body::Unknown(rest()?),
                }
            }
            Some("text") => {
                let mut fields = rest()?;
                fields.remove("type");
                match serde_json::from_value(Value::Object(fields)) {
                    Ok(text) => Body::Text(text),
                    Err(_) => Body::Unknown(rest()?),
                }
            }
            _ => Body::Unknown(rest()?),
        };
        Ok(Item {
            id: head.id,
            rev: head.rev,
            at: head.at,
            body,
        })
    }
}

impl From<Item> for Map<String, Value> {
    fn from(item: Item) -> Self {
        let mut map = Map::new();
        let kind = match item.body {
            Body::Unknown(all) => {
                map = all;
                None
            }
            Body::Erased(extra) => {
                map = extra;
                Some("erased")
            }
            Body::Picture(picture) => {
                if let Ok(Value::Object(fields)) = serde_json::to_value(picture) {
                    map = fields;
                }
                Some("picture")
            }
            Body::Text(text) => {
                if let Ok(Value::Object(fields)) = serde_json::to_value(text) {
                    map = fields;
                }
                Some("text")
            }
            Body::Stroke(stroke) => {
                // A stroke is made of numbers and texts only, which always fit into JSON.
                if let Ok(Value::Object(fields)) = serde_json::to_value(&*stroke) {
                    map = fields;
                }
                Some("stroke")
            }
        };
        if let Some(kind) = kind {
            map.insert("type".to_owned(), kind.into());
        }
        map.insert("id".to_owned(), item.id.0.into());
        map.insert("rev".to_owned(), item.rev.into());
        map.insert("at".to_owned(), item.at.into());
        map
    }
}
