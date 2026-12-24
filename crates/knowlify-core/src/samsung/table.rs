//! Tables between the words, as Markdown.

use super::bytes::Bytes;
use super::typed::{Typed, OBJECT};
use super::Broken;

/// Number that stands for a table in the file.
pub(super) const TABLE: u8 = 22;
/// Most columns; Samsung Notes allows far fewer.
const MAX_COLUMNS: usize = 100;

/// Number of the column and text.
type Cell = (usize, String);

/// A table.
#[derive(Debug)]
pub(super) struct Table {
    /// As Markdown, without a line break at the end.
    pub markdown: String,
    /// Kinds of the things in its cells, which are not taken over.
    pub objects: Vec<u8>,
    /// How many more could not be read.
    pub unread: u32,
    /// Has colours or styles in its text.
    pub styled: bool,
}

impl Table {
    /// Reads the table in this object.
    pub fn read(mut object: Bytes) -> Result<Self, Broken> {
        object.block(0)?;
        object.block(6)?;
        object.block(7)?;
        let (fields, mut b) = object.block(u16::from(TABLE))?.optional_bytes()?;
        for bit in 0..2 {
            if fields & (1 << bit) != 0 {
                b.skip(4)?; // smallest width and height
            }
        }
        if fields & (1 << 2) != 0 {
            for _ in 0..b.u32()? {
                b.skip(4)?; // widths of the columns
            }
        }
        let mut table = Table {
            markdown: String::new(),
            objects: Vec::new(),
            unread: 0,
            styled: false,
        };
        let mut rows = Vec::new();
        if fields & (1 << 3) != 0 {
            for _ in 0..b.u32()? {
                rows.push(table.row(&mut b)?);
            }
        }
        if rows.is_empty() {
            return Err(Broken::Unexpected("table without rows"));
        }
        // Markdown needs a head and takes the first row for it.
        let last = rows.iter().flatten().map(|(column, _)| *column).max();
        let columns = last.unwrap_or(0) + 1;
        for (i, row) in rows.iter().enumerate() {
            if i > 0 {
                table.markdown.push('\n');
            }
            table.line(row, columns);
            if i == 0 {
                table.markdown.push_str("\n|");
                table.markdown.push_str(&" --- |".repeat(columns));
            }
        }
        Ok(table)
    }

    fn line(&mut self, cells: &[Cell], columns: usize) {
        self.markdown.push('|');
        for i in 0..columns {
            let cell = cells.iter().find(|(column, _)| *column == i);
            self.markdown.push(' ');
            self.markdown.push_str(cell.map_or("", |(_, text)| text));
            self.markdown.push_str(" |");
        }
    }

    /// Only the cells there are: a small file could name very many empty ones.
    fn row(&mut self, b: &mut Bytes) -> Result<Vec<Cell>, Broken> {
        let mut row = b.part()?.bytes;
        row.skip(4 + 4)?; // height, number of the row
        let mut cells: Vec<Cell> = Vec::new();
        for _ in 0..row.u32()? {
            let mut cell = row.part()?.bytes;
            let column = cell.u32()? as usize;
            if column >= MAX_COLUMNS || cells.iter().any(|(other, _)| *other == column) {
                return Err(Broken::Unexpected("column"));
            }
            cell.skip(4 + 4 + 4 + 4 * 8 + 1)?; // rows and columns it covers, colour, place, editable
            let size = cell.u32()? as usize;
            let text = Typed::of_cell(cell.take(size)?)?;
            self.objects.extend(text.objects.iter().map(|o| o.kind));
            self.unread = self.unread.saturating_add(text.unread);
            self.styled |= text.styled;
            cells.push((column, one_cell(&text.markdown())));
        }
        Ok(cells)
    }
}

/// A cell of a Markdown table must stay on one line, and `|` would end it.
fn one_cell(text: &str) -> String {
    let text = text.replace(OBJECT, "").replace('|', "\\|");
    let lines: Vec<&str> = text.trim().lines().collect();
    lines.join("<br>")
}
