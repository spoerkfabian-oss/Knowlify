//! Typed text.

use super::bytes::Bytes;
use super::picture::{Placed, PICTURE};
use super::Broken;
use crate::ink::{Body, TextBox, A4_WIDTH};

/// The screen that text sizes and margins are meant for is always this wide.
pub(super) const TEXT_WIDTH: f64 = 360.0;
/// Text size if none is given.
const DEFAULT_SIZE: f32 = 17.0;
/// Height of a line as a multiple of the text size, if none is given. Found by comparing a note's text
/// with the handwriting around it.
const DEFAULT_SPACING: f32 = 1.45;
/// Distance of the text from the border of the page or box.
pub(super) const MARGIN: (f64, f64) = (16.0, 10.0);

// Kinds of styles for a part of the text.
const COLOR: u32 = 1;
const SIZE: u32 = 3;
const BOLD: u32 = 5;
const ITALIC: u32 = 6;
const UNDERLINE: u32 = 7;
const BACKGROUND: u32 = 17;
const STRIKETHROUGH: u32 = 20;
// Kinds of properties of a paragraph.
const SPACING: u32 = 4;
const LIST: u32 = 5;

/// Stands in the text for a thing between the words.
pub(super) const OBJECT: char = '\u{fffc}';

/// A thing between the words.
#[derive(Debug)]
pub(super) struct Between {
    /// Place in the text.
    at: u32,
    pub kind: u8,
    /// Only for a picture that could be read.
    pub picture: Option<Placed>,
}

impl Between {
    fn read(b: &mut Bytes) -> Result<Self, Broken> {
        let size = b.u32()? as usize;
        let mut entry = Bytes::new(b.take(size)?);
        let size = entry.u32()? as usize;
        let kind = u8::try_from(entry.u32()?).map_err(|_| Broken::Unexpected("kind"))?;
        let object = Bytes::new(entry.take(size)?);
        let picture = if kind == PICTURE {
            Placed::read(object).ok()
        } else {
            None
        };
        Ok(Between {
            at: entry.u32()?,
            kind,
            picture,
        })
    }
}

/// What stands before a line.
#[derive(Debug, Clone, Copy, PartialEq)]
enum List {
    Task { done: bool },
    Number,
    Dot,
}

/// A piece of typed text.
#[derive(Debug)]
pub(super) struct Typed {
    pub text: String,
    pub size: f32,
    color: [u8; 4],
    /// By number of the line.
    lists: Vec<(usize, List)>,
    /// Heights of lines by number of the line.
    spacings: Vec<(usize, f32)>,
    /// Has colours or styles that are not taken over.
    pub styled: bool,
    /// Pictures and other things between the words, in the order of the text.
    pub objects: Vec<Between>,
    /// How many more of them could not be read.
    pub unread: u32,
}

impl Typed {
    /// The title or the text of a whole note.
    pub fn of_note(object: &[u8]) -> Result<Self, Broken> {
        let mut b = Bytes::new(object);
        b.block(0)?;
        Self::of_shape(&mut b)
    }

    /// The text in a shape; `b` is at the shape's first own block.
    pub fn of_shape(b: &mut Bytes) -> Result<Self, Broken> {
        b.block(6)?;
        let mut shape = b.block(7)?;
        let mut typed = Typed {
            text: String::new(),
            size: DEFAULT_SIZE,
            color: [0, 0, 0, 255],
            lists: Vec::new(),
            spacings: Vec::new(),
            styled: false,
            objects: Vec::new(),
            unread: 0,
        };
        if shape.optional()? & 1 != 0 {
            let size = shape.bytes.u32()? as usize;
            typed.read(&mut Bytes::new(shape.bytes.take(size)?))?;
        }
        Ok(typed)
    }

    fn read(&mut self, b: &mut Bytes) -> Result<(), Broken> {
        let count = b.u32()? as usize;
        let units = b.utf16(count)?;
        self.text = String::from_utf16_lossy(&units);
        let (mut size, mut color) = (None, None);
        for _ in 0..b.u32()? {
            let mut style = Bytes::new(b.take_short()?);
            let kind = style.u32()?;
            style.skip(12)?; // from, to, how it grows
            match kind {
                COLOR => {
                    let this = style.color()?;
                    self.styled |= *color.get_or_insert(this) != this;
                }
                SIZE => {
                    let this = style.f32()?;
                    self.styled |= *size.get_or_insert(this) != this;
                }
                BOLD | ITALIC | UNDERLINE | BACKGROUND | STRIKETHROUGH => {
                    self.styled |= style.u32()? != 0;
                }
                _ => {}
            }
        }
        self.color = color.unwrap_or(self.color);
        self.size = size
            .filter(|s| (1.0..=500.0).contains(s))
            .unwrap_or(self.size);
        for _ in 0..b.u32()? {
            let mut property = Bytes::new(b.take_short()?);
            let kind = property.u32()?;
            let line = property.u32()? as usize;
            property.skip(4)?;
            if kind == SPACING {
                property.skip(4)?; // unit
                let spacing = property.f32()?;
                if (0.5..=5.0).contains(&spacing) {
                    self.spacings.push((line, spacing));
                }
            }
            if kind == LIST {
                let list = match (property.u32()?, property.u32()?) {
                    (0, _) => continue,
                    (2, done) => List::Task { done: done != 0 },
                    (4..=7, _) => List::Number,
                    _ => List::Dot,
                };
                self.lists.push((line, list));
            }
        }
        b.skip(4 * 4 + 1)?; // margins, alignment
        let sections = usize::from(b.u16()?);
        b.skip(sections * 8)?;
        // Missing in old files.
        if b.u32().is_ok_and(|flags| flags & 1 != 0) {
            b.skip(4)?;
            let count = b.u32()?;
            for i in 0..count {
                let Ok(object) = Between::read(b) else {
                    self.unread = count - i;
                    break;
                };
                self.objects.push(object);
            }
            self.objects.sort_by_key(|o| o.at);
        }
        Ok(())
    }

    /// The text with Markdown lists. Each thing between the words is an [`OBJECT`].
    pub fn markdown(&self) -> String {
        let mut number = 0;
        let lines = self.text.split('\n').enumerate().map(|(i, line)| {
            let list = self.lists.iter().find(|(at, _)| *at == i).map(|(_, l)| l);
            number = if list == Some(&List::Number) {
                number + 1
            } else {
                0
            };
            match list {
                None => line.to_owned(),
                Some(List::Task { done: true }) => format!("- [x] {line}"),
                Some(List::Task { done: false }) => format!("- [ ] {line}"),
                Some(List::Number) => format!("{number}. {line}"),
                Some(List::Dot) => format!("- {line}"),
            }
        });
        lines.collect::<Vec<_>>().join("\n")
    }

    /// Height of this line as a multiple of the text size.
    pub fn spacing(&self, line: usize) -> f64 {
        let own = self.spacings.iter().find(|(at, _)| *at == line);
        own.map_or(DEFAULT_SPACING, |(_, spacing)| *spacing).into()
    }

    /// `text` in the style of this one, in a box (`left`, `top`, `right`) on a page that is
    /// `page_width` wide. All in Samsung's units. `None` if there is no text.
    pub fn in_box(
        &self,
        text: &str,
        [left, top, right]: [f64; 3],
        page_width: u32,
        spacing: f64,
    ) -> Option<Body> {
        let text = text.replace(OBJECT, "");
        let text = text.trim_end();
        if text.trim().is_empty() {
            return None;
        }
        let scale = f64::from(A4_WIDTH) / f64::from(page_width.max(1));
        let unit = f64::from(A4_WIDTH) / TEXT_WIDTH;
        let (x, y) = (
            left * scale + MARGIN.0 * unit,
            top * scale + MARGIN.1 * unit,
        );
        let width = right * scale - MARGIN.0 * unit - x;
        // Numbers out of range become the nearest possible one.
        let size = f64::from(self.size) * unit;
        let mut text_box = TextBox::new(
            [x.round() as i32, y.round() as i32],
            width.max(unit).round() as u32,
            size.round() as u32,
            self.color,
            text.to_owned(),
        );
        text_box.line = Some((size * spacing).round() as u32);
        Some(Body::Text(text_box))
    }
}
