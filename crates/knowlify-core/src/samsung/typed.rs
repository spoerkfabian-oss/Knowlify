//! Typed text.

use super::bytes::Bytes;
use super::picture::{Placed, PICTURE};
use super::table::{Table, TABLE};
use super::Broken;
use crate::ink::{Body, TextBox, A4_WIDTH};

/// The screen that text sizes and margins are meant for is always this wide.
pub(super) const TEXT_WIDTH: f64 = 360.0;
/// Text size if none is given.
const DEFAULT_SIZE: f32 = 17.0;
/// Height of a line as a multiple of the text size, if none is given. Found by comparing a note's text
/// with the handwriting around it.
pub(super) const DEFAULT_SPACING: f32 = 1.45;
/// Distance of the text from the border of the page or box.
pub(super) const MARGIN: (f64, f64) = (16.0, 10.0);

// Kinds of styles for a part of the text.
pub(super) const COLOR: u32 = 1;
pub(super) const SIZE: u32 = 3;
const BOLD: u32 = 5;
const ITALIC: u32 = 6;
const UNDERLINE: u32 = 7;
const BACKGROUND: u32 = 17;
const STRIKETHROUGH: u32 = 20;
// Kinds of properties of a paragraph.
const SPACING: u32 = 4;
pub(super) const LIST: u32 = 5;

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
    /// Only for a table that could be read.
    table: Option<Table>,
}

impl Between {
    /// Tables in the cells of a table (`in_cell`) are not read, so that a file cannot nest them without
    /// end.
    fn read(b: &mut Bytes, in_cell: bool) -> Result<Self, Broken> {
        let size = b.u32()? as usize;
        let mut entry = Bytes::new(b.take(size)?);
        let size = entry.u32()? as usize;
        let kind = u8::try_from(entry.u32()?).map_err(|_| Broken::Unexpected("kind"))?;
        let object = Bytes::new(entry.take(size)?);
        let (mut picture, mut table) = (None, None);
        match kind {
            PICTURE => picture = Placed::read(object).ok(),
            TABLE if !in_cell => table = Table::read(object).ok(),
            _ => {}
        }
        Ok(Between {
            at: entry.u32()?,
            kind,
            picture,
            table,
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
    /// Pictures and other things between the words, in the order of the text. Tables become text; those
    /// here could not be read.
    pub objects: Vec<Between>,
    /// For each [`OBJECT`] in the text the number of the table that belongs there.
    tables: Vec<Option<usize>>,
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

    /// The text in the cell of a table.
    pub fn of_cell(object: &[u8]) -> Result<Self, Broken> {
        let mut b = Bytes::new(object);
        b.block(0)?;
        Self::shape(&mut b, true)
    }

    /// The text in a shape; `b` is at the shape's first own block.
    pub fn of_shape(b: &mut Bytes) -> Result<Self, Broken> {
        Self::shape(b, false)
    }

    fn shape(b: &mut Bytes, in_cell: bool) -> Result<Self, Broken> {
        b.block(6)?;
        let mut shape = b.block(7)?;
        let mut typed = Typed::empty();
        if shape.optional()? & 1 != 0 {
            let size = shape.bytes.u32()? as usize;
            typed.read(&mut Bytes::new(shape.bytes.take(size)?), in_cell)?;
        }
        Ok(typed)
    }

    fn empty() -> Self {
        Typed {
            text: String::new(),
            size: DEFAULT_SIZE,
            color: [0, 0, 0, 255],
            lists: Vec::new(),
            spacings: Vec::new(),
            styled: false,
            objects: Vec::new(),
            tables: Vec::new(),
            unread: 0,
        }
    }

    fn read(&mut self, b: &mut Bytes, in_cell: bool) -> Result<(), Broken> {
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
                let Ok(object) = Between::read(b, in_cell) else {
                    self.unread = count - i;
                    break;
                };
                self.objects.push(object);
            }
            self.objects.sort_by_key(|o| o.at);
            self.place_tables(&units);
            for table in self.objects.iter().filter_map(|o| o.table.as_ref()) {
                self.unread = self.unread.saturating_add(table.unread);
                self.styled |= table.styled;
            }
        }
        Ok(())
    }

    /// Finds the sign of each table. One without a sign counts as not read.
    fn place_tables(&mut self, units: &[u16]) {
        let signs = (0..).zip(units).filter(|(_, unit)| **unit == OBJECT as u16);
        let signs: Vec<u32> = signs.map(|(at, _)| at).collect();
        self.tables = vec![None; signs.len()];
        for (i, object) in self.objects.iter_mut().enumerate() {
            if object.table.is_none() {
                continue;
            }
            let sign = signs.binary_search(&object.at).ok();
            match sign.map(|sign| &mut self.tables[sign]) {
                Some(place @ None) => *place = Some(i),
                _ => object.table = None,
            }
        }
    }

    /// The text with Markdown lists and tables. Each other thing between the words is an [`OBJECT`].
    pub fn markdown(&self) -> String {
        self.lines().join("\n")
    }

    /// The things between the words that did not become text.
    pub fn others(&self) -> impl Iterator<Item = &Between> {
        self.objects.iter().filter(|o| o.table.is_none())
    }

    /// Kinds of what is missing in the tables.
    pub fn lost_in_tables(&self) -> impl Iterator<Item = u8> + '_ {
        let tables = self.objects.iter().filter_map(|o| o.table.as_ref());
        tables.flat_map(|t| t.objects.iter().copied())
    }

    /// The lines of [`Self::markdown`]. One with a table is several.
    pub fn lines(&self) -> Vec<String> {
        let mut signs = self.tables.iter();
        self.marked()
            .map(|line| {
                let mut out = String::new();
                for (i, piece) in line.split(OBJECT).enumerate() {
                    if i > 0 {
                        match signs
                            .next()
                            .and_then(|t| self.objects.get((*t)?)?.table.as_ref())
                        {
                            // Without empty lines around it, the next line would be a row.
                            Some(table) => {
                                out.push_str("\n\n");
                                out.push_str(&table.markdown);
                                out.push_str("\n\n");
                            }
                            None => out.push(OBJECT),
                        }
                    }
                    out.push_str(piece);
                }
                out
            })
            .collect()
    }

    fn marked(&self) -> impl Iterator<Item = String> + '_ {
        let mut number = 0;
        self.text.split('\n').enumerate().map(move |(i, line)| {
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
        })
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
