//! Writing Samsung Notes files, so that a note can go back there.
//!
//! What must be in them, down to the checksums, comes from the MIT-licensed project `TypeToInk`, whose
//! files Samsung Notes opens. Constants without a name are what that project writes, too.

use std::collections::BTreeMap;
use std::io::{Cursor, Write as _};

use sha2::{Digest as _, Sha256};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::out::{checksum, Out};
use super::typed::{DEFAULT_SPACING, MARGIN, TEXT_WIDTH};
use super::{lose, Losses, Lost};
use crate::ink::{Background, Body, Nib, Notebook, Page, Picture, Stroke, TextBox, Tool, A4_WIDTH};

/// Width of every page in Samsung's units.
const WIDTH: u32 = 1440;
/// Height of A4 in 1/100 mm.
const A4_HEIGHT: u32 = 29_700;
/// Empty paper below the last thing on an endless page, in 1/100 mm.
const FOOT: f64 = 1_000.0;
/// Distance between two pages.
const PAGE_GAP: u32 = 32;
const VERSION: u32 = 4000;
const MEDIA_VERSION: u32 = 5500;
const PAGE_END: &[u8] = b"Page for SAMSUNG S-Pen SDK";
const NOTE_END: &[u8] = b"Document for S-Pen SDK";

/// Most points of a stroke; longer ones become several.
const MAX_POINTS: usize = 60_000;
/// Samsung Notes draws curves through the points. Where they are farther apart than `FAR`, points
/// every `NEAR` keep the way straight.
const FAR: f64 = 30.0;
const NEAR: f64 = 4.0;
/// About the most points added to a stroke.
const MOST_ADDED: f64 = 200_000.0;

/// The pens by their number in the file. The first one also needs its settings.
const PENS: [&str; 5] = ["InkPen2", "FountainPen", "ObliquePen", "Pencil", "Marker"];
const PEN_FOLDER: &str = "com.samsung.android.sdk.pen.pen.preload.";
const INK_SETTINGS: &str = "9;";
const INK_SETTINGS_ID: u32 = PENS.len() as u32;

const STROKE: u8 = 1;
const TEXT: u8 = 2;
const PICTURE: u8 = super::picture::PICTURE;

/// Why a note could not be written as a Samsung Notes file.
#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    /// The system gave no random numbers.
    #[error("The system could not create a new name: {0}")]
    Random(#[from] getrandom::Error),
    /// The archive could not be made.
    #[error("The Samsung Notes file could not be made: {0}")]
    Zip(#[from] zip::result::ZipError),
    /// The archive could not be filled.
    #[error("The Samsung Notes file could not be made: {0}")]
    Io(#[from] std::io::Error),
}

/// A note as a Samsung Notes file.
#[derive(Debug)]
pub struct Exported {
    /// The file's content.
    pub bytes: Vec<u8>,
    /// What is missing in it.
    pub lost: Losses,
}

/// Writes `note` as a Samsung Notes file (`.sdocx`) with this title. `now` is in milliseconds since
/// 1970.
pub fn export(note: &Notebook, title: &str, now: i64) -> Result<Exported, ExportError> {
    let mut writer = Writer {
        note,
        time: now.saturating_mul(1000),
        ids: Ids::new(now)?,
        media: BTreeMap::new(),
        lost: Losses::new(),
    };
    let mut pages = Vec::new();
    let mut last = (Background::blank(), A4_HEIGHT);
    for page in note.pages() {
        let height = page.height.unwrap_or_else(|| height_of(page));
        let scale = f64::from(WIDTH) / f64::from(page.width.max(1));
        last = (page.background.clone(), height);
        pages.push(writer.page(page.items().map(|i| &i.body), &last, scale));
    }
    // Samsung Notes keeps an empty page at the end and does not show it.
    let scale = f64::from(WIDTH) / f64::from(A4_WIDTH);
    let lost = writer.lost.clone(); // the paper of this page does not count
    pages.push(writer.page(std::iter::empty(), &(last.0, A4_HEIGHT), scale));
    writer.lost = lost;

    let gaps = PAGE_GAP * (pages.len() as u32 - 1);
    let height = pages
        .iter()
        .fold(gaps, |sum, p| sum.saturating_add(p.height));
    let head = writer.head(title, height, pages[0].height);
    let end = writer.end(height);
    let mut order = Out::default()
        .raw(&head.0[head.0.len() - 32..])
        .u16(pages.len() as u16);
    for page in &pages {
        order = order.text16(&page.id).raw(&page.checksum);
    }

    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let packed = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let plain = packed.compression_method(CompressionMethod::Stored);
    zip.start_file("pageIdInfo.dat", packed)?;
    zip.write_all(&order.0)?;
    for page in &pages {
        zip.start_file(format!("{}.page", page.id), packed)?;
        zip.write_all(&page.data.0)?;
    }
    zip.start_file("media/mediaInfo.dat", packed)?;
    zip.write_all(&writer.media_list().0)?;
    for (name, id) in &writer.media {
        if let Some(data) = note.media(name) {
            zip.start_file(format!("media/{}", file_name(name, *id)), plain)?;
            zip.write_all(data)?;
        }
    }
    zip.start_file("note.note", packed)?;
    zip.write_all(&head.0)?;
    zip.start_file("end_tag.bin", packed)?;
    zip.write_all(&end.0)?;
    let mut bytes = zip.finish()?.into_inner();
    bytes.extend(end.0);
    Ok(Exported {
        bytes,
        lost: writer.lost,
    })
}

/// How high an endless page must be for everything on it.
fn height_of(page: &Page) -> u32 {
    let bottoms = page.items().filter_map(|item| match &item.body {
        Body::Stroke(s) => s.points.iter().map(|p| f64::from(p.y)).reduce(f64::max),
        Body::Text(text) => Some(f64::from(text.y) + text_height(text)),
        Body::Picture(p) => {
            // However it is turned.
            let middle = f64::from(p.y) + f64::from(p.height) / 2.0;
            Some(middle + f64::from(p.width).hypot(f64::from(p.height)) / 2.0)
        }
        Body::Erased(_) | Body::Unknown(_) => None,
    });
    let bottom = bottoms.fold(0.0, f64::max) + FOOT;
    A4_HEIGHT.max(bottom.ceil() as u32)
}

/// About how high a typed text is, in 1/100 mm.
fn text_height(text: &TextBox) -> f64 {
    let size = f64::from(text.size.max(1));
    let row = text
        .line
        .map_or(size * f64::from(DEFAULT_SPACING), f64::from);
    let letters = (f64::from(text.width) / (size * super::flow::LETTER)).max(1.0);
    let rows = text.text.split('\n').map(|line| {
        let rows = line.chars().count() as f64 / letters;
        rows.ceil().max(1.0)
    });
    rows.sum::<f64>() * row
}

/// The name of a picture or PDF inside `media/`.
fn file_name(media: &str, id: u32) -> String {
    let name = media.rsplit('/').next().unwrap_or(media);
    format!("{id}@{name}")
}

/// Makes ids like Samsung's: from the time, a counter, and a random part.
struct Ids {
    time: u64,
    random: [u8; 8],
}

impl Ids {
    fn new(now: i64) -> Result<Self, getrandom::Error> {
        let mut random = [0; 8];
        getrandom::fill(&mut random)?;
        random[0] = 0x80 | random[0] & 0x3f;
        random[2] |= 1; // not the number of a real network card
        /// 1970 in the calendar of these ids, which begins in 1582 and counts 100 ns.
        const YEAR_1970: u64 = 0x01B2_1DD2_1381_4000;
        let time = (now.max(0) as u64).wrapping_mul(10_000);
        Ok(Ids {
            time: time.wrapping_add(YEAR_1970),
            random,
        })
    }

    fn next(&mut self) -> String {
        self.time = self.time.wrapping_add(1);
        let t = self.time;
        let rest: String = self.random.iter().map(|b| format!("{b:02x}")).collect();
        format!(
            "{:08x}-{:04x}-1{:03x}-{}-{}",
            t & 0xffff_ffff,
            t >> 32 & 0xffff,
            t >> 48 & 0xfff,
            &rest[..4],
            &rest[4..]
        )
    }
}

/// A finished page.
struct Done {
    id: String,
    height: u32,
    checksum: [u8; 32],
    data: Out,
}

struct Writer<'a> {
    note: &'a Notebook,
    /// Now, in microseconds.
    time: i64,
    ids: Ids,
    /// The numbers of the pictures and PDFs in use.
    media: BTreeMap<String, u32>,
    lost: Losses,
}

/// Something on a page.
struct Object {
    kind: u8,
    id: String,
    data: Out,
    /// The area it covers.
    area: [f64; 4],
}

impl Writer<'_> {
    /// The checksum of something with an id.
    fn identity(&self, id: &str) -> [u8; 32] {
        checksum(format!("{id}{}", self.time).as_bytes())
    }

    /// `paper` has the height, too, in 1/100 mm. `scale` turns 1/100 mm into Samsung's units.
    fn page<'b>(
        &mut self,
        items: impl Iterator<Item = &'b Body>,
        (background, height): &(Background, u32),
        scale: f64,
    ) -> Done {
        // A4 is 2036 there, not 2037. The little extra takes back the rounding of an import.
        let height = (f64::from(*height) * scale + 0.05).floor().max(1.0) as u32;
        let size = [WIDTH, height];
        let mut objects = Out::default();
        let mut sums = Vec::new();
        let mut count = 0;
        let mut area: Option<[f64; 4]> = None;
        let mut pdf_pages = Vec::new();
        for item in items {
            for object in self.objects(item, scale, size, &mut pdf_pages) {
                let (sum, rect) = (self.identity(&object.id), object.area);
                objects = objects.u8(object.kind).u16(0);
                objects = objects.u32(object.data.0.len() as u32 + 32);
                objects = objects.raw(&object.data.0).raw(&sum);
                sums.extend(sum);
                count += 1;
                area = Some(area.map_or(rect, |a| {
                    [
                        a[0].min(rect[0]),
                        a[1].min(rect[1]),
                        a[2].max(rect[2]),
                        a[3].max(rect[3]),
                    ]
                }));
            }
        }

        let (id, layer) = (self.ids.next(), self.ids.next());
        let mut fields = 1 << 4 | 1 << 5 | 1 << 6;
        let mut optional = Out::default();
        if let Some(area) = area {
            fields |= 1;
            optional = optional.rect(area);
        }
        let color = background.color.unwrap_or([255; 4]);
        optional = optional.u32(2).color(color).u32(WIDTH);
        if !pdf_pages.is_empty() {
            fields |= 1 << 8;
            optional = optional.u16(pdf_pages.len() as u16);
            for (file, number, place) in pdf_pages {
                optional = optional.u32(file).u32(number);
                for edge in place {
                    // Whole numbers with a sign.
                    optional = optional.u32(edge.round() as i32 as u32);
                }
            }
        }
        if !["blank", "ruled", "grid", "dots"].contains(&background.kind.as_str()) {
            lose(&mut self.lost, Lost::Paper, 1);
        }
        if let Some(template) = template(background) {
            fields |= 1 << 9;
            optional = optional.u32(template);
        }
        let fixed = Out::default().u32(0).u32(WIDTH).u32(height).zeros(8);
        let fixed = fixed.text16(&id).i64(self.time).u32(VERSION).u32(VERSION);
        let start = 8 + 5 + 5 + fixed.0.len() as u32;
        let layers = start + optional.0.len() as u32;
        let data = Out::default().u32(layers).u32(start).bits(4, 0);
        let data = data.bits(4, fields).raw(&fixed.0).raw(&optional.0);

        let named = Out::default().text16(&layer).i64(self.time);
        let data = data.u16(1).u16(0);
        let data = data.u32(16 + named.0.len() as u32).u32(layers + 4 + 16);
        let data = data.bits(1, 2).bits(1, 1 << 3 | 1 << 4).u32(0);
        let data = data.raw(&named.0).u32(count).raw(&objects.0);
        sums.extend(self.identity(&layer));
        let layer = checksum(&sums);
        let checksum = checksum(&[layer, self.identity(&id)].concat());
        Done {
            data: data.raw(&layer).raw(&checksum).raw(PAGE_END),
            id,
            height,
            checksum,
        }
    }

    /// What `item` becomes. The page of a PDF is part of the paper.
    fn objects(
        &mut self,
        item: &Body,
        scale: f64,
        size: [u32; 2],
        pdf_pages: &mut Vec<(u32, u32, [f64; 4])>,
    ) -> Vec<Object> {
        let mut found = Vec::new();
        match item {
            Body::Stroke(stroke) => {
                let points = Spot::all(stroke, scale);
                // The parts share a point, so there is no gap.
                let mut from = 0;
                while from + 1 < points.len() {
                    let to = points.len().min(from + MAX_POINTS);
                    found.push(self.stroke(stroke, &points[from..to], scale, size));
                    from = to - 1;
                }
            }
            Body::Text(text) => found.push(self.text_box(text, scale, size)),
            Body::Picture(picture) => {
                let Some(file) = self.file(&picture.media) else {
                    lose(&mut self.lost, Lost::Pictures, 1);
                    return Vec::new();
                };
                let (x, y) = (f64::from(picture.x), f64::from(picture.y));
                let right = x + f64::from(picture.width);
                let bottom = y + f64::from(picture.height);
                let place = [x, y, right, bottom].map(|n| n * scale);
                match picture.page {
                    Some(number) => pdf_pages.push((file, number, place)),
                    None => found.push(self.picture(picture, file, place, size)),
                }
            }
            Body::Unknown(_) => lose(&mut self.lost, Lost::Other, 1),
            Body::Erased(_) => {}
        }
        found
    }

    /// The number of a picture or PDF; `None` if the note does not have it.
    fn file(&mut self, media: &str) -> Option<u32> {
        self.note.media(media)?;
        let next = self.media.len() as u32;
        Some(*self.media.entry(media.to_owned()).or_insert(next))
    }

    /// The block that every object begins with. `on_page` has what only things on a page have.
    fn base(&self, id: &str, area: [f64; 4], on_page: Option<[u32; 2]>, wrap: Option<u8>) -> Out {
        let fixed = Out::default().u32(VERSION).u16(id.len() as u16);
        let fixed = fixed.raw(id.as_bytes()).i64(self.time).rect(area);
        let fixed = fixed.u32(0).u8(0);
        let (mut fields, mut optional) = (0, Out::default());
        if let Some([width, height]) = on_page {
            fields |= 1 << 13 | 1 << 14;
            optional = optional.i64(self.time).u32(width).u32(height);
        }
        if let Some(wrap) = wrap {
            fields |= 1 << 15;
            optional = optional.u8(wrap);
        }
        Out::default().block(0, (2, 0x01BF), (4, fields), &fixed, &optional)
    }

    fn stroke(&mut self, stroke: &Stroke, points: &[Spot], scale: f64, size: [u32; 2]) -> Object {
        let pen = match (stroke.tool, stroke.nib) {
            (Tool::Marker, _) => 4,
            (Tool::Pen, Nib::Ball) => 0,
            (Tool::Pen, Nib::Fountain) => 1,
            (Tool::Pen, Nib::Calligraphy) => 2,
            (Tool::Pen, Nib::Pencil) => 3,
        };
        let count = points.len();
        let mut fixed = Out::default().u16(count as u16);
        let first = points[0];
        // From here on everything is the difference to the point before, as it will be read.
        let (mut x, mut y) = (first.x, first.y);
        fixed = fixed.f64(x).f64(y);
        for p in &points[1..] {
            let step = (difference(p.x - x, 5), difference(p.y - y, 5));
            (x, y) = (x + step.0 .1, y + step.1 .1);
            fixed = fixed.u16(step.0 .0).u16(step.1 .0);
        }
        // This pen of Samsung's gets thinner with less pressure, ours does not.
        let pressure = |p: &Spot| if pen == 0 { 1.0 } else { p.pressure };
        let mut now = pressure(&first);
        fixed = fixed.f32(now as f32);
        for p in &points[1..] {
            let step = difference(pressure(p) - now, 12);
            now += step.1;
            fixed = fixed.u16(step.0);
        }
        fixed = fixed.u32(0);
        for pair in points.windows(2) {
            let step = pair[1].time.round() - pair[0].time.round();
            fixed = fixed.u16(step.clamp(0.0, f64::from(u16::MAX)) as u16);
        }
        for tilt in [0.8, 0.0] {
            fixed = fixed.f32(tilt).zeros(2 * (count - 1));
        }
        fixed = fixed.u16(2); // written with a pen

        let width = (f64::from(stroke.width) * scale) as f32;
        let mut fields = 1 << 2 | 1 << 3 | 1 << 7 | 1 << 8 | 1 << 10 | 1 << 13;
        let mut optional = Out::default();
        if pen == 0 {
            fields |= 1 << 1;
            optional = optional.u32(INK_SETTINGS_ID);
        }
        let optional = optional.color(stroke.color).f32(width).u32(pen);
        let optional = optional.f32(width).u32(1).f32(0.33);

        let id = self.ids.next();
        let area = [
            points.iter().map(|p| p.x).fold(f64::MAX, f64::min),
            points.iter().map(|p| p.y).fold(f64::MAX, f64::min),
            points.iter().map(|p| p.x).fold(f64::MIN, f64::max),
            points.iter().map(|p| p.y).fold(f64::MIN, f64::max),
        ];
        let base = self.base(&id, area, Some(size), None);
        Object {
            kind: STROKE,
            data: base.block(1, (2, 0x0435), (4, fields), &fixed, &optional),
            id,
            area,
        }
    }

    fn text_box(&mut self, text: &TextBox, scale: f64, size: [u32; 2]) -> Object {
        // The box has a margin around the text.
        let unit = f64::from(WIDTH) / TEXT_WIDTH;
        let (side, top) = (MARGIN.0 * unit, MARGIN.1 * unit);
        let (x, y) = (f64::from(text.x) * scale, f64::from(text.y) * scale);
        let area = [
            x - side,
            y - top,
            x + f64::from(text.width) * scale + side,
            y + text_height(text) * scale + top,
        ];
        let id = self.ids.next();
        let letters = (f64::from(text.size) * scale / unit) as f32;
        let common = typed(&text.text, Some((letters, text.color)), [16.0, 10.0]);
        let base = self.base(&id, area, Some(size), Some(0));
        Object {
            kind: TEXT,
            data: with_text(base, area, &common, false),
            id,
            area,
        }
    }

    fn picture(&mut self, picture: &Picture, file: u32, area: [f64; 4], size: [u32; 2]) -> Object {
        let [left, top, right, bottom] = area;
        let (x, y) = ((left + right) / 2.0, (top + bottom) / 2.0);
        let mut outline = Out::default().u32(5);
        for (step, x, y) in [
            (1, left, top),
            (2, right, top),
            (2, right, bottom),
            (2, left, bottom),
        ] {
            outline = outline.u8(step).f64(x).f64(y);
        }
        let outline = outline.u8(6);
        let fixed = Out::default().u32(4).rect(area);
        let fixed = fixed.f32(picture.angle as f32 / 100.0);
        let fixed = fixed.after_size(&outline).u8(0);
        let filling = Out::default().u8(0).u32(file).zeros(16 + 8);
        let filling = filling.f32(100.0).f32(100.0).zeros(4 + 1 + 16).u32(WIDTH);
        let filled = Out::default().u32(filling.0.len() as u32).u8(2);
        let filled = filled.raw(&filling.0);
        let (fields, crop) = match picture.crop {
            Some(crop) => (1 << 1, crop.into_iter().fold(Out::default(), Out::u32)),
            None => (0, Out::default()),
        };

        let id = self.ids.next();
        let base = self.base(&id, area, Some(size), Some(2));
        let data = shape(base, &[[x, top], [right, y], [x, bottom], [left, y]]);
        let data = data.block(7, (1, 0), (4, 1 << 5), &fixed, &filled);
        Object {
            kind: PICTURE,
            data: data.block(3, (1, 0), (4, fields), &Out::default(), &crop),
            id,
            area,
        }
    }

    /// `note.note`
    fn head(&mut self, title: &str, height: u32, first_page: u32) -> Out {
        let nowhere = [0.0; 4];
        let id = self.ids.next();
        let base = self.base(&id, nowhere, None, None);
        let title = with_text(base, nowhere, &typed(title, None, [15.0, 0.0]), false);
        let id = self.ids.next();
        let base = self.base(&id, nowhere, None, None);
        let body = with_text(base, nowhere, &typed("", None, [16.0, 10.0]), true);
        let fixed = Out::default().u32(VERSION).text16("").u32(1);
        let fixed = fixed.i64(self.time).i64(self.time);
        let fixed = fixed.u32(WIDTH).u32(height).u32(0).u32(PAGE_GAP);
        let fixed = fixed.u32(VERSION).after_size(&title).after_size(&body);
        let fixed = fixed.u32(WIDTH).u32(first_page);

        let mut names = Out::default().u16(PENS.len() as u16 + 1);
        for (id, pen) in (0..).zip(PENS) {
            names = names.u32(id).text16(&format!("{PEN_FOLDER}{pen}"));
        }
        let names = names.u32(INK_SETTINGS_ID).text16(INK_SETTINGS);
        // The pen to go on with: black.
        let pen = Out::default().text16(&format!("{PEN_FOLDER}{}", PENS[0]));
        let pen = pen.f32(3.0).color([0, 0, 0, 255]).u32(1).text16("");
        let pen = pen.u32(0).u32(9).u32(1).f32(0.0).u32(1).zeros(3 * 4);
        let pen = pen.u32(0x0020_0100).zeros(8).f32(1.0);
        let optional = Out::default().u32(0).u32(u32::MAX).i64(0);
        let optional = optional.after_size(&names).u32(0);
        let optional = optional.u32(pen.0.len() as u32 + 4).raw(&pen.0);
        let optional = optional.u32(2).u32(2);
        let fields = 1 << 7 | 1 << 9 | 1 << 10 | 1 << 11 | 1 << 15 | 1 << 18 | 1 << 19;

        let start = 4 + 5 + 5 + fixed.0.len() as u32;
        let head = Out::default().u32(start).bits(4, 8).bits(4, fields);
        let head = head.raw(&fixed.0).raw(&optional.0);
        let sum = checksum(&head.0);
        head.raw(&sum)
    }

    /// `end_tag.bin`
    fn end(&self, height: u32) -> Out {
        let end = Out::default().u32(VERSION).text16("");
        let end = end.i64(self.time).u32(0).text16("");
        let end = end.u32(WIDTH).f32(height as f32).text16("");
        let end = end.u32(u32::MAX).u32(u32::MAX).text16("");
        let end = end.u32(VERSION).i64(self.time).u32(0).u32(0).text16("");
        let end = end.zeros(8).i64(self.time).i64(self.time).i64(0);
        let end = end.text16("").u32(2).u32(2).i64(-1).zeros(12);
        let end = end.raw(NOTE_END);
        Out::default().u16(end.0.len() as u16).raw(&end.0)
    }

    /// `mediaInfo.dat`
    fn media_list(&self) -> Out {
        let mut files: Vec<_> = self.media.iter().collect();
        files.sort_by_key(|(_, id)| **id);
        let mut list = Out::default().u32(MEDIA_VERSION).u16(files.len() as u16);
        for (name, id) in files {
            let data = self.note.media(name).map_or(&[][..], |data| data);
            let sum: String = Sha256::digest(data)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            let entry = Out::default().u32(*id).text16(&file_name(name, *id));
            // Used once, and it is in the file.
            let entry = entry.raw(sum.as_bytes()).u16(1).i64(self.time).u8(1);
            list = list.after_size(&entry);
        }
        list.raw(b"EOFX")
    }
}

/// `value` with a sign bit and `bits` bits after the point, and what is read from that.
fn difference(value: f64, bits: u32) -> (u16, f64) {
    let one = f64::from(1_u32 << bits);
    let size = (value.abs() * one).round().min(f64::from(0x7fff));
    let sign = if value < 0.0 { 0x8000 } else { 0 };
    (sign | size as u16, (size / one).copysign(value))
}

/// The number of the template most like this paper; `None` = blank.
fn template(paper: &Background) -> Option<u32> {
    let kind = match paper.kind.as_str() {
        "ruled" => 0,
        "grid" => 1,
        "dots" => 2,
        _ => return None,
    };
    let width = match paper.spacing.unwrap_or(840) {
        0..720 => 1,
        720..960 => 2,
        _ => 3,
    };
    Some(kind * 3 + width)
}

/// Adds the block for shapes, here without an outline. `ends` are the places other things snap to.
fn shape(base: Out, ends: &[[f64; 2]]) -> Out {
    let mut fixed = Out::default().u32(ends.len() as u32);
    for [x, y] in ends {
        fixed = fixed.f64(*x).f64(*y);
    }
    let fixed = fixed.u32(4).zeros(5);
    let optional = Out::default().u32(19).u16(1).u32(2).u32(0xff).zeros(9);
    let optional = optional.u32(12).zeros(12);
    base.block(6, (1, 0), (1, 0x0c), &fixed, &optional)
}

/// Adds the blocks for a box with this text. `is_body` = it is the text of the whole note.
fn with_text(base: Out, area: [f64; 4], text: &Out, is_body: bool) -> Out {
    let fixed = Out::default().u32(4).rect(area).f32(0.0).u32(0).u8(0);
    let mut fields = 1;
    let mut optional = Out::default().after_size(text);
    if is_body {
        fields |= 1 << 13;
        optional = optional.u8(2);
    }
    let nothing = Out::default();
    shape(base, &[])
        .block(7, (1, 4), (4, fields), &fixed, &optional)
        .block(2, (1, 0), (2, 0), &nothing, &nothing)
}

/// Text with the size and colour of its letters and its margins (at the sides, above and below).
/// Check boxes become Samsung's.
fn typed(text: &str, style: Option<(f32, [u8; 4])>, [side, top]: [f32; 2]) -> Out {
    let mut tasks = Vec::new();
    let mut lines = Vec::new();
    for (number, line) in (0..).zip(text.split('\n')) {
        let task = [("- [ ] ", 0), ("- [x] ", 1), ("- [X] ", 1)];
        let task = task
            .iter()
            .find_map(|(mark, done)| Some((line.strip_prefix(mark)?, *done)));
        lines.push(task.map_or(line, |(rest, _)| rest));
        tasks.extend(task.map(|(_, done)| (number, done)));
    }
    let text = lines.join("\n");
    let units = text.encode_utf16().count() as u32;
    let mut out = Out::default().u32(units).utf16(&text);
    match style {
        Some((size, color)) if units > 0 => {
            out = out.u32(2);
            for (kind, value) in [
                (super::typed::COLOR, Out::default().color(color)),
                (super::typed::SIZE, Out::default().f32(size)),
            ] {
                let style = Out::default().u32(kind).u32(0).u32(units).u32(1);
                let style = style.raw(&value.0).u32(0);
                out = out.u16(style.0.len() as u16).raw(&style.0);
            }
        }
        _ => out = out.u32(0),
    }
    out = out.u32(tasks.len() as u32);
    for (line, done) in tasks {
        let list = Out::default().u32(super::typed::LIST);
        let list = list.u32(line).u32(line + 1).u32(2).u32(done);
        out = out.u16(list.0.len() as u16).raw(&list.0);
    }
    // No sections, nothing between the words.
    let out = out.f32(side).f32(top).f32(side).f32(top);
    out.u8(0).u16(0).zeros(8)
}

/// A point in Samsung's units.
#[derive(Debug, Clone, Copy)]
struct Spot {
    x: f64,
    y: f64,
    /// From 0 to 1.
    pressure: f64,
    /// In milliseconds.
    time: f64,
}

impl Spot {
    /// The points of `stroke`: none or at least two.
    fn all(stroke: &Stroke, scale: f64) -> Vec<Spot> {
        let spots = stroke.points.iter().map(|p| Spot {
            x: f64::from(p.x) * scale,
            y: f64::from(p.y) * scale,
            pressure: (f64::from(p.pressure) / 1000.0).clamp(0.0, 1.0),
            time: p.time.into(),
        });
        let mut spots: Vec<Spot> = spots.collect();
        if let [dot] = spots[..] {
            spots.push(Spot {
                x: dot.x + 0.3,
                y: dot.y + 0.3,
                ..dot
            });
        }
        let gap = |p: &[Spot]| (p[1].x - p[0].x).hypot(p[1].y - p[0].y);
        if spots.windows(2).all(|p| gap(p) <= FAR) {
            return spots;
        }
        // Ways that no pen can go must not fill the memory.
        let long: f64 = spots.windows(2).map(gap).sum();
        let near = NEAR.max(long / MOST_ADDED);
        let mut close = vec![spots[0]];
        for pair in spots.windows(2) {
            let steps = (gap(pair) / near).ceil().max(1.0) as u32;
            let (a, b) = (pair[0], pair[1]);
            for step in 1..=steps {
                let part = f64::from(step) / f64::from(steps);
                let mix = |a: f64, b: f64| a + (b - a) * part;
                close.push(Spot {
                    x: mix(a.x, b.x),
                    y: mix(a.y, b.y),
                    pressure: mix(a.pressure, b.pressure),
                    time: mix(a.time, b.time),
                });
            }
        }
        close
    }
}
