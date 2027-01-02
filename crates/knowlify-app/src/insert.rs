//! Reads pictures and PDFs that are put into a pen note, on a thread of its own.

use std::io::{Cursor, Read as _};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc};

use egui::ColorImage;
use hayro::hayro_syntax::Pdf;
use image::{DynamicImage, ImageDecoder as _, ImageFormat, ImageReader};
use knowlify_core::ink::Media;
use knowlify_core::vault::open_file;

use crate::lang::tr;
use crate::pictures;

/// Largest file, as on the tablet, whose memory has no room for more.
const MAX_BYTES: u64 = 100 * 1024 * 1024;
/// All files inserted together, as much as a note may hold.
const MAX_TOGETHER: usize = 200 * 1024 * 1024;
/// Most pages of an inserted PDF.
const MAX_PDF_PAGES: usize = 2000;
/// Longest side of an inserted picture in pixels, as on the tablet.
const MAX_PIXELS: u32 = 3000;
const JPEG_QUALITY: u8 = 90;
/// A point, the unit of PDF, in 1/100 mm.
const POINT: f32 = 2540.0 / 72.0;
/// The files that can be chosen.
const ENDINGS: [&str; 6] = ["png", "jpg", "jpeg", "gif", "webp", "pdf"];

/// Something ready to be put into a note.
#[derive(Debug)]
pub enum Insert {
    /// A picture and its size in pixels.
    Picture(Media, [u32; 2]),
    /// A PDF and the sizes of its pages in 1/100 mm.
    Pdf(Media, Vec<[u32; 2]>),
}

/// Where something to insert comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// The user chooses files.
    Ask,
    /// These files.
    Files(Vec<PathBuf>),
    /// A copied picture.
    Image(Arc<ColorImage>),
}

/// What was read, and what to tell about the rest.
#[derive(Debug, Default)]
pub struct Found {
    /// What can be inserted.
    pub inserts: Vec<Insert>,
    /// Why something cannot, for the user.
    pub problems: Vec<String>,
}

impl Found {
    /// Takes `insert` if there is still room for it below `max` bytes.
    fn add(&mut self, insert: Insert, max: usize) -> Result<(), String> {
        let size = |insert: &Insert| match insert {
            Insert::Picture(media, _) | Insert::Pdf(media, _) => media.data().len(),
        };
        if self.inserts.iter().map(size).sum::<usize>() + size(&insert) > max {
            return Err("too much at once, a note holds up to 200 MB of files".to_owned());
        }
        self.inserts.push(insert);
        Ok(())
    }
}

/// Reads what `source` tells. The answer comes once.
pub fn start(source: Source, ctx: egui::Context) -> mpsc::Receiver<Found> {
    let (tx, rx) = mpsc::channel();
    let work = move || {
        let _ = tx.send(read_all(source));
        ctx.request_repaint();
    };
    let thread = std::thread::Builder::new().name("insert".to_owned());
    // Without a thread the channel is closed, which is told to the user.
    let _ = thread.stack_size(pictures::STACK).spawn(work);
    rx
}

fn read_all(source: Source) -> Found {
    let files = match source {
        Source::Ask => {
            let dialog = rfd::FileDialog::new().set_title(tr("Insert pictures or PDFs"));
            let dialog = dialog.add_filter(tr("Pictures and PDFs"), &ENDINGS);
            dialog.pick_files().unwrap_or_default()
        }
        Source::Files(files) => files,
        Source::Image(image) => {
            let mut found = Found::default();
            match copied(&image) {
                Ok(insert) => found.inserts.push(insert),
                Err(e) => found.problems.push(format!("The copied picture: {e}")),
            }
            return found;
        }
    };
    let mut found = Found::default();
    for file in files {
        // A broken file must not end the program.
        let read = catch_unwind(AssertUnwindSafe(|| read(&file)));
        let read = read.unwrap_or_else(|_| Err("it is damaged".to_owned()));
        if let Err(e) = read.and_then(|insert| found.add(insert, MAX_TOGETHER)) {
            let name = file.file_name().unwrap_or(file.as_os_str());
            let problem = format!("{}: {e}", name.to_string_lossy());
            found.problems.push(problem);
        }
    }
    found
}

fn read(file: &Path) -> Result<Insert, String> {
    let mut data = Vec::new();
    let open = open_file(file).map_err(|e| e.to_string())?;
    let read = open.take(MAX_BYTES + 1).read_to_end(&mut data);
    read.map_err(|e| e.to_string())?;
    if data.len() as u64 > MAX_BYTES {
        return Err("it is larger than 100 MB".to_owned());
    }
    if data.starts_with(b"%PDF") {
        pdf(data)
    } else {
        picture(data)
    }
}

fn pdf(data: Vec<u8>) -> Result<Insert, String> {
    let media = Media::new(data).map_err(|e| e.to_string())?;
    let pdf = Pdf::new(Arc::new(media.data().clone()))
        .map_err(|_| "it is damaged or protected with a password")?;
    let size = |page: &hayro::hayro_syntax::page::Page| {
        let (width, height) = page.render_dimensions();
        [width, height].map(|points| (points * POINT).round().max(1.0) as u32)
    };
    if pdf.pages().len() > MAX_PDF_PAGES {
        return Err(format!("it has more than {MAX_PDF_PAGES} pages"));
    }
    let sizes: Vec<_> = pdf.pages().iter().map(size).collect();
    if sizes.is_empty() {
        return Err("it has no pages".to_owned());
    }
    Ok(Insert::Pdf(media, sizes))
}

fn picture(data: Vec<u8>) -> Result<Insert, String> {
    let bad = |e: image::ImageError| format!("it is no picture that can be read ({e})");
    let mut reader = ImageReader::new(Cursor::new(&data));
    reader.limits(pictures::limits());
    let reader = reader.with_guessed_format().map_err(|e| e.to_string())?;
    let format = reader.format();
    let mut decoder = reader.into_decoder().map_err(bad)?;
    let limits = pictures::limits();
    if decoder.total_bytes() > limits.max_alloc.unwrap_or(u64::MAX) {
        return Err("it has too many pixels".to_owned());
    }
    let turned = decoder.orientation().map_err(bad)?;
    // It may tell where a photo was taken.
    let has_secrets = decoder.exif_metadata().map_err(bad)?.is_some();
    let mut image = DynamicImage::from_decoder(decoder).map_err(bad)?;
    let size = [image.width(), image.height()];
    let is_upright = turned == image::metadata::Orientation::NoTransforms;
    let is_photo = format == Some(ImageFormat::Jpeg);
    if is_upright && !is_photo && !has_secrets && size[0].max(size[1]) <= MAX_PIXELS {
        let media = Media::new(data).map_err(|e| e.to_string())?;
        return Ok(Insert::Picture(media, size));
    }
    image.apply_orientation(turned);
    written(image, is_photo)
}

/// Not larger than needed, so every device can show it.
fn written(mut image: DynamicImage, as_photo: bool) -> Result<Insert, String> {
    if image.width().max(image.height()) > MAX_PIXELS {
        let filter = image::imageops::FilterType::Triangle;
        image = image.resize(MAX_PIXELS, MAX_PIXELS, filter);
    }
    let size = [image.width(), image.height()];
    let mut data = Cursor::new(Vec::new());
    let done = if as_photo {
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut data, JPEG_QUALITY);
        image.into_rgb8().write_with_encoder(encoder)
    } else {
        image.write_to(&mut data, ImageFormat::Png)
    };
    done.map_err(|e| e.to_string())?;
    let media = Media::new(data.into_inner()).map_err(|e| e.to_string())?;
    Ok(Insert::Picture(media, size))
}

fn copied(image: &ColorImage) -> Result<Insert, String> {
    let pixels = image.pixels.iter().flat_map(|p| p.to_srgba_unmultiplied());
    let [width, height] = image.size.map(|s| s as u32);
    let image = image::RgbaImage::from_raw(width, height, pixels.collect());
    let image = image
        .filter(|i| i.width() > 0 && i.height() > 0)
        .ok_or("it is empty")?;
    written(image.into(), false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encoded(image: impl Into<DynamicImage>, format: ImageFormat) -> Vec<u8> {
        let mut data = Cursor::new(Vec::new());
        image.into().write_to(&mut data, format).unwrap();
        data.into_inner()
    }

    #[test]
    fn files_are_read_and_problems_told() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str, data: &[u8]| {
            let path = dir.path().join(name);
            std::fs::write(&path, data).unwrap();
            path
        };
        let png = encoded(image::RgbImage::new(30, 20), ImageFormat::Png);
        let photo = encoded(image::RgbImage::new(3200, 16), ImageFormat::Jpeg);
        let files = vec![
            file("a.png", &png),
            file("b.jpg", &photo),
            file("c.pdf", &pictures::tests::red_pdf()),
            file("d.png", b"\x89PNG but broken"),
            file("e.pdf", b"%PDF but broken"),
            dir.path().join("missing.png"),
        ];
        let found = read_all(Source::Files(files));
        let [Insert::Picture(small, [30, 20]), Insert::Picture(_, [3000, 15]), Insert::Pdf(_, sizes)] =
            &found.inserts[..]
        else {
            panic!("{found:?}");
        };
        assert_eq!(small.data()[..], png, "kept as it is");
        assert_eq!(sizes, &[[7056, 3528]]);
        let names: Vec<_> = found.problems.iter().map(|p| &p[..5]).collect();
        assert_eq!(names, ["d.png", "e.pdf", "missi"]);
    }

    #[test]
    fn not_too_much_is_taken_at_once() {
        let insert = || Insert::Picture(Media::new(b"GIF89a....".to_vec()).unwrap(), [1, 1]);
        let mut found = Found::default();
        assert!(found.add(insert(), 20).is_ok());
        assert!(found.add(insert(), 20).is_ok());
        assert!(found.add(insert(), 20).is_err());
        assert_eq!(found.inserts.len(), 2);
    }

    #[test]
    fn a_photo_is_turned_upright() {
        // The same picture with "turn by 90 degrees" in its EXIF data.
        let photo = encoded(image::RgbImage::new(40, 20), ImageFormat::Jpeg);
        let exif = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
        let length = (exif.len() as u16 + 2).to_be_bytes();
        let turned = [&photo[..2], &[0xff, 0xe1], &length, exif, &photo[2..]].concat();
        let Insert::Picture(media, size) = picture(turned).unwrap() else {
            panic!("no picture");
        };
        assert_eq!(size, [20, 40]);
        assert!(!media.data().windows(4).any(|w| w == b"Exif"));
    }

    #[test]
    fn secrets_and_huge_pictures_are_kept_out() {
        use image::ImageEncoder as _;
        let mut png = Vec::new();
        let mut encoder = image::codecs::png::PngEncoder::new(&mut png);
        encoder
            .set_exif_metadata(b"II*\0GPS here".to_vec())
            .unwrap();
        let color = image::ExtendedColorType::Rgb8;
        encoder.write_image(&[9; 12], 2, 2, color).unwrap();
        assert!(png.windows(3).any(|w| w == b"GPS"));
        let Insert::Picture(media, [2, 2]) = picture(png).unwrap() else {
            panic!("no picture");
        };
        assert!(!media.data().windows(3).any(|w| w == b"GPS"));

        // A small file that tells it is 30 000 by 30 000 pixels large.
        let mut huge = encoded(image::RgbaImage::new(1, 1), ImageFormat::Png);
        huge[16..24].copy_from_slice(&[0, 0, 0x75, 0x30, 0, 0, 0x75, 0x30]);
        let sum = crc(&huge[12..29]).to_be_bytes();
        huge[29..33].copy_from_slice(&sum);
        assert_eq!(picture(huge).unwrap_err(), "it has too many pixels");
    }

    /// The checksum of a part of a PNG file.
    fn crc(data: &[u8]) -> u32 {
        !data.iter().fold(u32::MAX, |sum, byte| {
            (0..8).fold(sum ^ u32::from(*byte), |sum, _| {
                let bit = sum & 1;
                (sum >> 1) ^ (bit * 0xEDB8_8320)
            })
        })
    }

    #[test]
    fn a_copied_picture_is_kept() {
        let image = ColorImage::filled([5, 4], egui::Color32::RED);
        let found = read_all(Source::Image(Arc::new(image)));
        assert!(matches!(found.inserts[..], [Insert::Picture(_, [5, 4])]));
    }
}
