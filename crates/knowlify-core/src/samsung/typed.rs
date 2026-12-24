//! Typed text.

use super::bytes::Bytes;
use super::Broken;
use crate::ink::{Body, TextBox, A4_WIDTH};

/// The screen that text sizes and margins are meant for is always this wide.
const TEXT_WIDTH: f64 = 360.0;
/// Text size if none is given.
const DEFAULT_SIZE: f32 = 17.0;
/// Distance of the text from the border of the page or box.
const MARGIN: (f64, f64) = (16.0, 10.0);

// Kinds of styles for a part of the text.
const COLOR: u32 = 1;
const SIZE: u32 = 3;
const BOLD: u32 = 5;
const ITALIC: u32 = 6;
const UNDERLINE: u32 = 7;
const BACKGROUND: u32 = 17;
const STRIKETHROUGH: u32 = 20;
/// Kind of a paragraph's property: it is part of a list.
const LIST: u32 = 5;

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
    size: f32,
    color: [u8; 4],
    /// By number of the line.
    lists: Vec<(usize, List)>,
    /// Has colours or styles that are not taken over.
    pub styled: bool,
    /// Pictures and other things between the words.
    pub objects: u32,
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
            styled: false,
            objects: 0,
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
        // Pictures between the words leave this sign.
        self.text = String::from_utf16_lossy(&units).replace('\u{fffc}', "");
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
            self.objects = b.u32()?;
        }
        Ok(())
    }

    /// The text with Markdown lists.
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

    /// The text of the whole note on a page that is `width` wide.
    pub fn on_page(&self, width: u32) -> Option<Body> {
        self.in_box([0.0, 0.0, f64::from(width)], width)
    }

    /// The text in a box (`left`, `top`, `right`) on a page that is `page_width` wide. All in
    /// Samsung's units. `None` if there is no text.
    pub fn in_box(&self, [left, top, right]: [f64; 3], page_width: u32) -> Option<Body> {
        if self.text.trim().is_empty() {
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
        Some(Body::Text(TextBox::new(
            [x.round() as i32, y.round() as i32],
            width.max(unit).round() as u32,
            (f64::from(self.size) * unit).round() as u32,
            self.color,
            self.markdown(),
        )))
    }
}
