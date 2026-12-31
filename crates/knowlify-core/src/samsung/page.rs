//! One page: strokes and typed boxes.

use std::collections::HashMap;

use super::bytes::{Block, Bytes};
use super::picture::{Placed, PICTURE};
use super::typed::Typed;
use super::{lose, Broken, Losses, Lost};
use crate::ink::{Background, Body, NewPage, Nib, Point, Stroke, Tool, A4_WIDTH};

/// Full pressure in a stroke of ours.
const FULL_PRESSURE: f64 = 1000.0;

/// What is on a page.
pub(super) struct Read {
    /// In Samsung's units.
    pub width: u32,
    pub height: u32,
    background: Background,
    pub items: Vec<Body>,
    /// Top and bottom of the pictures that push text away.
    pub walls: Vec<[f64; 2]>,
    /// The boxes in `items` once more, for a note without handwriting.
    pub typed: Vec<Typed>,
}

impl Read {
    pub fn into_new(self) -> NewPage {
        let height = f64::from(self.height) * f64::from(A4_WIDTH) / f64::from(self.width);
        NewPage {
            width: A4_WIDTH,
            height: Some(height.round() as u32),
            background: self.background,
            items: self.items,
        }
    }
}

/// Reads a `.page` file. `strings` are the names from `note.note`. `load` puts the picture or PDF of
/// this number into the new note and returns its name there.
pub(super) fn read(
    data: &[u8],
    strings: &HashMap<u32, String>,
    lost: &mut Losses,
    load: &mut dyn FnMut(u32) -> Option<String>,
) -> Result<Read, Broken> {
    let mut b = Bytes::new(data);
    let layers = b.u32()? as usize;
    let extra = b.u32()? as usize;
    b.flags()?;
    let fields = b.flags()?;
    b.skip(4)?; // orientation
    let (width, height) = (b.u32()?, b.u32()?);
    if !(1..=100_000).contains(&width) || height == 0 {
        return Err(Broken::Unexpected("page size"));
    }
    b.skip(8)?; // offset
    b.text16()?; // id
    b.skip(8)?; // last change
    let version = b.u32()?;
    b.seek(extra)?;
    let (background, pdf_pages) = paper(&mut b, fields, version, lost)?;
    let mut page = Read {
        width,
        height,
        background,
        items: Vec::new(),
        walls: Vec::new(),
        typed: Vec::new(),
    };
    for pdf_page in pdf_pages {
        page.place(pdf_page, Lost::PdfPages, lost, load);
    }
    b.seek(layers)?;
    let count = b.u16()?;
    b.skip(2)?; // the layer in use
    for _ in 0..count {
        let mut layer = b.sized()?;
        layer.skip(4)?;
        let hidden = layer.flags()? & 1 != 0;
        for _ in 0..b.u32()? {
            let kind = b.u8()?;
            if b.u16()? > 0 {
                return Err(Broken::Unexpected("group of items"));
            }
            let size = b.u32()? as usize;
            let object = Bytes::new(b.take(size)?);
            // An item that is not understood is reported, and the rest still imported.
            if hidden || page.add(kind, object, strings, lost, load).is_err() {
                lose(lost, Lost::Other, 1);
            }
        }
        b.skip(32)?; // checksum
    }
    Ok(page)
}

/// The colours of ordinary paper.
const PLAIN: [[u8; 3]; 2] = [[252; 3], [255; 3]];

/// Reads the optional fields up to the template, which say what the paper looks like. Returns the PDF
/// pages on it, too.
pub(super) fn paper(
    b: &mut Bytes,
    fields: u32,
    version: u32,
    lost: &mut Losses,
) -> Result<(Background, Vec<Placed>), Broken> {
    let has = |bit: u32| fields & (1 << bit) != 0;
    let mut special = false;
    if has(0) {
        b.skip(4 * 8)?; // the area written on
    }
    if has(1) {
        for _ in 0..b.u16()? {
            b.text16()?; // tags
        }
    }
    if has(2) {
        special = !b.text16()?.is_empty(); // template
    }
    if has(3) {
        let picture = b.u32()?;
        lose(lost, Lost::Pictures, (picture != u32::MAX).into());
    }
    if has(4) {
        b.skip(4)?; // place of the picture
    }
    if has(5) {
        let [red, green, blue, opacity] = b.color()?;
        special |= opacity > 0 && !PLAIN.contains(&[red, green, blue]);
    }
    for bit in 6..=7 {
        if has(bit) {
            b.skip(4)?; // width, rotation
        }
    }
    let mut pdf_pages = Vec::new();
    if has(8) {
        for _ in 0..b.u16()? {
            let (file, number) = (b.u32()?, b.u32()?);
            let place = if version < 2034 {
                b.rect()?
            } else {
                // Whole numbers with a sign.
                [b.u32()?, b.u32()?, b.u32()?, b.u32()?].map(|n| f64::from(n as i32))
            };
            pdf_pages.push(Placed::pdf(file, number, place));
        }
    }
    let template = if has(9) { b.u32()? } else { 0 };
    let background = match template {
        1..=9 => {
            let kind = ["ruled", "grid", "dots"][(template as usize - 1) / 3];
            Background::new(kind, [600, 840, 1080][(template as usize - 1) % 3])
        }
        _ => {
            special |= template != 0 && pdf_pages.is_empty();
            Background::blank()
        }
    };
    lose(lost, Lost::Paper, special.into());
    Ok((background, pdf_pages))
}

impl Read {
    /// Puts a picture or PDF page on the page, or counts it as `what` if that is not possible.
    pub fn place(
        &mut self,
        placed: Placed,
        what: Lost,
        lost: &mut Losses,
        load: &mut dyn FnMut(u32) -> Option<String>,
    ) {
        let body = load(placed.file).and_then(|media| placed.into_body(media, self.width));
        match body {
            Some(body) => self.items.push(body),
            None => lose(lost, what, 1),
        }
    }

    fn add(
        &mut self,
        kind: u8,
        mut object: Bytes,
        strings: &HashMap<u32, String>,
        lost: &mut Losses,
        load: &mut dyn FnMut(u32) -> Option<String>,
    ) -> Result<(), Broken> {
        match kind {
            1 => {
                object.block(0)?;
                match stroke(object.block(1)?, self.width, strings)? {
                    Some(stroke) => self.items.push(Body::Stroke(stroke.into())),
                    None => lose(lost, Lost::Tape, 1),
                }
            }
            2 => {
                let mut base = object.block(0)?.bytes;
                base.skip(4)?; // version
                let id = base.u16()?.into();
                base.skip(id)?;
                base.skip(8)?; // last change
                let [left, top, right, _] = base.rect()?;
                let typed = Typed::of_shape(&mut object)?;
                let others = typed.others().map(|o| o.kind);
                for kind in others.chain(typed.lost_in_tables()) {
                    lose(lost, missing(kind), 1);
                }
                lose(lost, Lost::Other, typed.unread);
                let text = typed.markdown();
                self.items.extend(typed.in_box(
                    &text,
                    [left, top, right],
                    self.width,
                    typed.spacing(0),
                ));
                self.typed.push(typed);
            }
            PICTURE => match Placed::read(object) {
                Ok(placed) => {
                    self.walls.extend(placed.wall);
                    self.place(placed, Lost::Pictures, lost, load);
                }
                Err(_) => lose(lost, Lost::Pictures, 1),
            },
            _ => lose(lost, missing(kind), 1),
        }
        Ok(())
    }
}

/// How an object of this kind is reported if it cannot be taken over.
pub(super) fn missing(kind: u8) -> Lost {
    match kind {
        PICTURE | 14 => Lost::Pictures,
        7 | 8 => Lost::Shapes,
        10 => Lost::Recordings,
        _ => Lost::Other,
    }
}

/// A difference with a sign bit, whose lowest `bits` bits come after the point.
fn difference(raw: u16, bits: u32) -> f64 {
    let size = f64::from(raw & 0x7fff) / f64::from(1_u32 << bits);
    if raw & 0x8000 == 0 {
        size
    } else {
        -size
    }
}

/// Reads a stroke; `None` for tape.
fn stroke(
    mut block: Block,
    page_width: u32,
    strings: &HashMap<u32, String>,
) -> Result<Option<Stroke>, Broken> {
    let (packed, tilt) = (block.properties & 1 != 0, block.properties & 4 != 0);
    let b = &mut block.bytes;
    let count = usize::from(b.u16()?);
    // Position, pressure and milliseconds of every point.
    let mut points = vec![(0.0, 0.0, 0.0, 0_i64); count];
    if packed && count > 0 {
        // The first point in full, then the difference to the one before.
        (points[0].0, points[0].1) = (b.f64()?, b.f64()?);
        for i in 1..count {
            points[i].0 = points[i - 1].0 + difference(b.u16()?, 5);
            points[i].1 = points[i - 1].1 + difference(b.u16()?, 5);
        }
        points[0].2 = f64::from(b.f32()?);
        for i in 1..count {
            points[i].2 = points[i - 1].2 + difference(b.u16()?, 12);
        }
        points[0].3 = b.u32()?.into();
        for i in 1..count {
            points[i].3 = points[i - 1].3 + i64::from(b.u16()?);
        }
        if tilt {
            b.skip(2 * (4 + 2 * (count - 1)))?;
        }
    } else {
        for p in &mut points {
            (p.0, p.1) = (b.f64()?, b.f64()?);
        }
        for p in &mut points {
            p.2 = f64::from(b.f32()?);
        }
        for p in &mut points {
            p.3 = b.u32()?.into();
        }
    }
    if points.iter().any(|p| !(p.0 + p.1 + p.2).is_finite()) {
        return Err(Broken::Unexpected("place of a point"));
    }

    let fields = block.optional()?;
    let b = &mut block.bytes;
    let has = |bit: u32| fields & (1 << bit) != 0;
    if has(1) {
        b.skip(4)?; // settings of the pen
    }
    let color = if has(2) { b.color()? } else { [0, 0, 0, 255] };
    let size = if has(3) { b.f32()? } else { 5.0 };
    if has(4) {
        b.skip(4)?;
    }
    if fields & (1 << 5 | 1 << 6) != 0 {
        return Err(Broken::Unexpected("part of a stroke"));
    }
    let pen = if has(7) {
        strings.get(&b.u32()?).map_or("", String::as_str)
    } else {
        ""
    };
    let pen = pen.rsplit('.').next().unwrap_or_default();
    if pen.contains("Tape") {
        return Ok(None);
    }
    let tool = if pen.contains("Marker") || pen.contains("Highlight") {
        Tool::Marker
    } else {
        Tool::Pen
    };

    // Numbers out of range become the nearest possible one.
    let scale = f64::from(A4_WIDTH) / f64::from(page_width);
    let start = points.first().map_or(0, |p| p.3);
    let points: Vec<_> = points
        .iter()
        .map(|(x, y, pressure, time)| Point {
            x: (x * scale).round() as i32,
            y: (y * scale).round() as i32,
            pressure: (pressure.clamp(0.0, 1.0) * FULL_PRESSURE).round() as i32,
            time: (time - start) as i32,
        })
        .collect();
    let width = (f64::from(size) * scale).round().max(1.0) as u32;
    // Our ball pen is exported as this one, always with full pressure. No hand writes like that.
    let is_even = points.iter().all(|p| p.pressure == FULL_PRESSURE as i32);
    let nib = if pen == "InkPen2" && is_even {
        Nib::Ball
    } else {
        nib_of(pen)
    };
    let stroke = Stroke::new(tool, color, width, points);
    Ok(Some(stroke.with_nib(nib)))
}

/// The nib most like Samsung's `pen`.
fn nib_of(pen: &str) -> Nib {
    let is = |names: &[&str]| names.iter().any(|name| pen.contains(name));
    if is(&["Pencil"]) {
        Nib::Pencil
    } else if is(&["Oblique", "Calligraphy"]) {
        Nib::Calligraphy
    } else if is(&["Ball"]) {
        Nib::Ball
    } else {
        Nib::Fountain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samsungs_pens_get_a_like_nib() {
        for (pen, nib) in [
            ("Pencil3", Nib::Pencil),
            ("ObliquePen", Nib::Calligraphy),
            ("BallPen", Nib::Ball),
            ("FountainPen", Nib::Fountain),
            ("", Nib::Fountain),
        ] {
            assert_eq!(nib_of(pen), nib, "{pen}");
        }
    }
}
