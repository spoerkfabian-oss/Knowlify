//! Pictures and PDF pages of the shown pen note, made ready on a thread of their own.

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{mpsc, Arc};

use egui::{ColorImage, TextureHandle, TextureOptions};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use knowlify_core::ink::Notebook;
use knowlify_core::path::NotePath;
use trace_client::zone;

use crate::monitor;

/// Longest side on the screen, in pixels.
const MAX_SIDE: u32 = 2048;
/// Largest picture that is opened, in pixels per side.
const MAX_SOURCE_SIDE: u32 = 30_000;
/// Most memory for opening a picture.
const MAX_MEMORY: u64 = 1024 * 1024 * 1024;
/// Pictures kept although they are not on the screen.
const KEPT: usize = 12;
/// Only so many wait for the thread, so that scrolling past many pages does not delay the last one.
const MAX_WAITING: usize = 2;
/// Nested PDFs need more than the usual 2 MiB.
pub const STACK: usize = 16 * 1024 * 1024;

/// File in the note, and the page if it is a PDF.
type Key = (String, Option<u32>);

struct Job {
    key: Key,
    data: Arc<[u8]>,
}

/// A picture for the screen.
pub struct Ready {
    /// The pixels, made smaller if it was large.
    pub image: ColorImage,
    /// Size of the original in pixels.
    pub size: [u32; 2],
}

/// Where jobs go and answers come from. `None` = the picture is broken.
type Thread = (mpsc::Sender<Job>, mpsc::Receiver<(Key, Option<Ready>)>);

/// What is known about a picture.
#[derive(Clone)]
pub enum Picture {
    /// It will be there soon.
    Waiting,
    /// It cannot be shown.
    Failed,
    /// Ready to draw, with the original's size in pixels.
    Shown(TextureHandle, [u32; 2]),
}

/// The pictures of one note.
#[derive(Default)]
pub struct Pictures {
    note: Option<NotePath>,
    known: HashMap<Key, (Picture, u64)>,
    frame: u64,
    thread: Option<Thread>,
}

impl Pictures {
    /// Begins a frame that shows the note at `path`.
    pub fn begin(&mut self, ctx: &egui::Context, path: &NotePath) {
        if self.note.as_ref() != Some(path) {
            // Dropping the thread's channel lets it end; late answers go nowhere.
            *self = Pictures {
                note: Some(path.clone()),
                ..Pictures::default()
            };
        }
        self.frame += 1;
        let Some((_, done)) = &self.thread else {
            return;
        };
        for (key, ready) in done.try_iter() {
            let picture = ready.map_or(Picture::Failed, |ready| {
                let texture = ctx.load_texture(&key.0, ready.image, TextureOptions::LINEAR);
                Picture::Shown(texture, ready.size)
            });
            self.known.insert(key, (picture, self.frame));
        }
        let shown = |(picture, _): &(Picture, u64)| matches!(picture, Picture::Shown(..));
        let mut ages: Vec<u64> = self
            .known
            .values()
            .filter(|p| shown(p))
            .map(|p| p.1)
            .collect();
        if ages.len() > KEPT {
            ages.sort_unstable();
            // Never one that was on the screen a moment ago.
            let oldest = ages[ages.len() - KEPT].min(self.frame - 1);
            self.known.retain(|_, p| !shown(p) || p.1 >= oldest);
        }
    }

    /// The picture `media` of `note` (or this page of it), which is on the screen now.
    pub fn get(
        &mut self,
        ctx: &egui::Context,
        note: &Notebook,
        media: &str,
        page: Option<u32>,
    ) -> Picture {
        let key = (media.to_owned(), page);
        if let Some((picture, used)) = self.known.get_mut(&key) {
            *used = self.frame;
            return picture.clone();
        }
        let Some(data) = note.media(media) else {
            return Picture::Failed;
        };
        if self.waiting() < MAX_WAITING {
            let (jobs, _) = self.thread.get_or_insert_with(|| start(ctx.clone()));
            let job = Job {
                key: key.clone(),
                data: data.clone(),
            };
            let state = match jobs.send(job) {
                Ok(()) => Picture::Waiting,
                Err(_) => Picture::Failed,
            };
            self.known.insert(key, (state, self.frame));
        }
        Picture::Waiting
    }

    /// How many pictures are being made ready.
    pub fn waiting(&self) -> usize {
        let waiting = |p: &&(Picture, u64)| matches!(p.0, Picture::Waiting);
        self.known.values().filter(waiting).count()
    }
}

fn start(ctx: egui::Context) -> Thread {
    let (jobs, waiting) = mpsc::channel::<Job>();
    let (answers, done) = mpsc::channel();
    let work = move || {
        // Pages of the same PDF usually come one after the other.
        let mut open: Option<(Arc<[u8]>, Pdf)> = None;
        for job in waiting {
            monitor::thread("Pictures");
            // A broken file must not end the program.
            let ready = catch_unwind(AssertUnwindSafe(|| match job.key.1 {
                None => picture(&job.data, MAX_SIDE),
                Some(page) => {
                    if !open
                        .as_ref()
                        .is_some_and(|(data, _)| Arc::ptr_eq(data, &job.data))
                    {
                        open = Some((job.data.clone(), Pdf::new(Arc::new(job.data.clone())).ok()?));
                    }
                    open.as_ref()
                        .and_then(|(_, pdf)| pdf_page(pdf, page, MAX_SIDE))
                }
            }));
            if answers.send((job.key, ready.unwrap_or(None))).is_err() {
                return;
            }
            ctx.request_repaint();
        }
    };
    let thread = std::thread::Builder::new().name("pictures".to_owned());
    // Without a thread the channel is closed, and the pictures count as failed.
    let _ = thread.stack_size(STACK).spawn(work);
    (jobs, done)
}

/// The picture `data` or, if a page is given, that page of the PDF `data`; no side is longer than
/// `side`. Slow. A broken PDF may panic.
pub fn read(data: &Arc<[u8]>, page: Option<u32>, side: u32) -> Option<Ready> {
    match page {
        None => picture(data, side),
        Some(page) => pdf_page(&Pdf::new(Arc::new(data.clone())).ok()?, page, side),
    }
}

/// What a picture may need while it is opened.
pub fn limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_SIDE);
    limits.max_image_height = Some(MAX_SOURCE_SIDE);
    limits.max_alloc = Some(MAX_MEMORY);
    limits
}

fn picture(data: &[u8], side: u32) -> Option<Ready> {
    zone!("Picture");
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data));
    reader.limits(limits());
    let mut image = reader.with_guessed_format().ok()?.decode().ok()?;
    let size = [image.width(), image.height()];
    if size[0].max(size[1]) > side {
        image = image.thumbnail(side, side);
    }
    let image = image.into_rgba8();
    let shown = [image.width() as usize, image.height() as usize];
    Some(Ready {
        image: ColorImage::from_rgba_unmultiplied(shown, image.as_raw()),
        size,
    })
}

fn pdf_page(pdf: &Pdf, page: u32, side: u32) -> Option<Ready> {
    zone!("PDF page");
    let page = pdf.pages().get(page as usize)?;
    let (width, height) = page.render_dimensions();
    let scale = side as f32 / width.max(height);
    // Not a number gives false, too.
    if !(width > 0.0 && height > 0.0 && scale.is_finite()) {
        return None;
    }
    let settings = PixmapSettings {
        x_scale: scale,
        y_scale: scale,
        bg_color: WHITE,
    };
    let pixels = hayro::render(
        page,
        &RenderCache::new(),
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &settings,
    );
    let size = [u32::from(pixels.width()), u32::from(pixels.height())];
    if size.contains(&0) {
        return None;
    }
    let shown = size.map(|s| s as usize);
    Some(Ready {
        image: ColorImage::from_rgba_premultiplied(shown, pixels.data_as_u8_slice()),
        size,
    })
}

#[cfg(test)]
pub(crate) mod tests;
