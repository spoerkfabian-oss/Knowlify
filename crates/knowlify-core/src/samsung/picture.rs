//! Pictures on a page or between the words.

use super::bytes::Bytes;
use super::Broken;
use crate::ink::{Body, Picture, A4_WIDTH};

/// The kind of object that is a picture.
pub(super) const PICTURE: u8 = 3;
/// Kind of filling: a picture.
const FILLED_WITH_PICTURE: u8 = 2;

/// A picture or PDF page and where it is, in Samsung's units.
#[derive(Debug, Clone)]
pub(super) struct Placed {
    /// Number of the file.
    pub file: u32,
    pub pdf_page: Option<u32>,
    /// The page it is on, if it is not part of one.
    pub page: Option<u32>,
    /// Left, top, right, bottom, before turning.
    pub place: [f64; 4],
    /// In degrees.
    angle: f32,
    crop: Option<[u32; 4]>,
    /// Top and bottom, if text may not stand beside it.
    pub wall: Option<[f64; 2]>,
}

impl Placed {
    /// A page of a PDF.
    pub fn pdf(file: u32, pdf_page: u32, place: [f64; 4]) -> Self {
        Placed {
            file,
            pdf_page: Some(pdf_page),
            page: None,
            place,
            angle: 0.0,
            crop: None,
            wall: None,
        }
    }

    /// Reads an object of the kind [`PICTURE`].
    pub fn read(mut object: Bytes) -> Result<Self, Broken> {
        let Base { page, wall } = Base::read(&mut object)?;
        object.block(6)?;
        let mut shape = object.block(7)?;
        shape.bytes.skip(4)?; // kind of shape
        let place = shape.bytes.rect()?;
        let angle = shape.bytes.f32()?;
        let file = filling(&mut shape.optional_bytes()?)?;
        let mut own = object.block(3)?;
        let crop = if own.optional()? & 1 << 1 != 0 {
            let edges = [(); 4].map(|()| own.bytes.u32());
            let [left, top, right, bottom] = edges;
            let crop = [left?, top?, right?, bottom?];
            (crop[0] < crop[2] && crop[1] < crop[3]).then_some(crop)
        } else {
            None
        };
        Ok(Placed {
            file,
            pdf_page: None,
            page,
            place,
            angle,
            crop,
            wall,
        })
    }

    /// The item for a page that is `page_width` wide; `media` is the file's name in the note.
    pub fn into_body(self, media: String, page_width: u32) -> Option<Body> {
        if media.ends_with(".pdf") != self.pdf_page.is_some() {
            return None;
        }
        let scale = f64::from(A4_WIDTH) / f64::from(page_width.max(1));
        let [left, top, right, bottom] = self.place.map(|p| p * scale);
        // Not a number gives false, too.
        if !(right - left >= 1.0 && bottom - top >= 1.0) {
            return None;
        }
        let size = [(right - left).round() as u32, (bottom - top).round() as u32];
        let place = [left.round() as i32, top.round() as i32];
        let mut picture = Picture::new(place, size, media);
        picture.page = self.pdf_page;
        picture.angle = (self.angle * 100.0).round() as i32;
        picture.crop = self.crop;
        Some(Body::Picture(picture))
    }
}

/// What is needed of the block that every object begins with.
struct Base {
    page: Option<u32>,
    wall: Option<[f64; 2]>,
}

impl Base {
    fn read(object: &mut Bytes) -> Result<Self, Broken> {
        let mut block = object.block(0)?;
        block.bytes.skip(4)?; // version
        let id = block.bytes.u16()?.into();
        block.bytes.skip(id)?;
        block.bytes.skip(8)?; // last change
        let [_, top, _, bottom] = block.bytes.rect()?;
        let mut base = Base {
            page: None,
            wall: None,
        };
        let fields = block.optional()?;
        let b = &mut block.bytes;
        for bit in (0..=20).filter(|bit| fields & (1 << bit) != 0) {
            match bit {
                0 | 6 | 17 => b.skip(4)?,
                2 | 4 | 19 => {
                    b.text16()?;
                }
                7 | 8 | 13 | 14 => b.skip(8)?,
                // 0 = over or under the text, 1 and 2 = the text makes room
                15 => {
                    let pushes = matches!(b.u8()?, 1 | 2) && (top + bottom).is_finite();
                    base.wall = pushes.then_some([top, bottom]);
                }
                16 => b.skip(20)?,
                18 => b.skip(16)?,
                20 => base.page = Some(b.u32()?),
                // Rare, and their size is not known.
                _ => return Ok(base),
            }
        }
        Ok(base)
    }
}

/// The number of the picture that a shape is filled with; `b` is at the optional fields.
fn filling((fields, b): &mut (u32, Bytes)) -> Result<u32, Broken> {
    let has = |bit: u32| *fields & (1 << bit) != 0;
    if has(0) {
        let text = b.u32()? as usize;
        b.skip(text)?;
    }
    if has(1) {
        b.skip(1)?;
    }
    for bit in 2..=4 {
        if has(bit) {
            b.skip(4)?;
        }
    }
    if !has(5) {
        return Err(Broken::Unexpected("empty picture"));
    }
    b.skip(4)?; // size
    if b.u8()? != FILLED_WITH_PICTURE {
        return Err(Broken::Unexpected("filling"));
    }
    b.skip(1)?;
    match b.u32()? {
        u32::MAX => Err(Broken::Unexpected("empty picture")),
        file => Ok(file),
    }
}
