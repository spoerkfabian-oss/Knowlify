//! What is on the tiles: the beginning of each note, read on a thread of its own, so that opening and
//! saving notes never wait for it.

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::mpsc;

use egui::{ColorImage, TextureHandle};
use hayro::vello_cpu::color::AlphaColor;
use hayro::vello_cpu::kurbo::{BezPath, Stroke as Line};
use hayro::vello_cpu::{Pixmap, RenderContext, Resources};
use knowlify_core::document::decode;
use knowlify_core::ink::{Body, Notebook, Page, Point, Tool};
use knowlify_core::path::{NoteKind, NotePath};
use knowlify_core::vault::Vault;
use trace_client::zone;

use crate::monitor;
use crate::pen_view::{ink_on_paper, is_dark};
use crate::pictures::{self, Picture, Ready};
use crate::worker::Listed;

/// Longest side of a picture on a tile, in pixels.
const MAX_SIDE: u32 = 512;
/// So many characters of a text fill a tile.
const MAX_TEXT: usize = 600;
/// Height of the picture on a tile, in its widths.
pub const HEIGHT: f32 = 1.28;
/// Pixels across a page of ink.
const INK_WIDTH: u16 = 400;
/// Previews kept although they are not on the screen.
const KEPT: usize = 100;
/// Only so many wait for the thread, so that scrolling past many tiles does not delay the last one.
const MAX_WAITING: usize = 2;
/// Nested PDFs need more than the usual 2 MiB.
const STACK: usize = 16 * 1024 * 1024;

/// A picture of the note, or a page of a PDF.
type Key = (String, Option<u32>);

/// The beginning of a note.
pub enum Preview {
    /// Of a text.
    Text(String),
    /// Of a pen note.
    Page(FirstPage),
}

/// The first page of a pen note.
pub struct FirstPage {
    /// The page; its strokes are drawn already.
    pub page: Box<Page>,
    /// Its pictures.
    pub pictures: HashMap<Key, Picture>,
    /// The strokes on the upper part of the page, [`HEIGHT`] times as high as wide, on nothing. Drawn
    /// once, because every tile is drawn again whenever the mouse moves.
    pub ink: TextureHandle,
}

/// A preview fresh from the thread; its pictures are not on the graphics card yet.
enum Fresh {
    Text(String),
    Page(Box<Page>, Vec<(Key, Option<Ready>)>, ColorImage),
}

enum State {
    Waiting,
    Failed,
    Ready(Preview),
}

/// What a preview shows: this state of the file, and whether it is drawn for dark paper.
type Of = (Listed, bool);

type Thread = (mpsc::Sender<Of>, mpsc::Receiver<(Of, Option<Fresh>)>);

struct Known {
    of: Of,
    state: State,
    /// Shown until the new one is ready, so that a tile does not flicker after every change.
    old: Option<Preview>,
    used: u64,
}

/// The previews of one vault.
#[derive(Default)]
pub struct Previews {
    root: PathBuf,
    known: HashMap<NotePath, Known>,
    frame: u64,
    thread: Option<Thread>,
}

impl Previews {
    /// For the vault in the folder `root`.
    pub fn new(root: PathBuf) -> Self {
        Previews {
            root,
            ..Previews::default()
        }
    }

    /// Begins a frame that shows tiles.
    pub fn begin(&mut self, ctx: &egui::Context) {
        self.frame += 1;
        if let Some((_, done)) = &self.thread {
            for (of, fresh) in done.try_iter() {
                // A newer state of the file may have been asked for meanwhile.
                if let Some(known) = self.known.get_mut(&of.0.path).filter(|k| k.of == of) {
                    known.state = fresh.map_or(State::Failed, |f| State::Ready(upload(ctx, f)));
                    known.old = None;
                }
            }
        }
        if self.known.len() > KEPT {
            let mut ages: Vec<u64> = self.known.values().map(|k| k.used).collect();
            ages.sort_unstable();
            // Never one that was on the screen a moment ago.
            let oldest = ages[ages.len() - KEPT].min(self.frame - 1);
            let waiting = |k: &Known| matches!(k.state, State::Waiting);
            self.known.retain(|_, k| waiting(k) || k.used >= oldest);
        }
    }

    /// The preview of `note`, whose tile is on the screen now. `None` = not there yet, or the note
    /// cannot be read; opening it tells the reason.
    pub fn get(&mut self, ctx: &egui::Context, note: &Listed) -> Option<&Preview> {
        let dark = ctx.style_of(ctx.theme()).visuals.dark_mode;
        let is_current = |k: &Known| k.of.0 == *note && k.of.1 == dark;
        let current = self.known.get(&note.path).is_some_and(is_current);
        if !current && self.waiting() < MAX_WAITING {
            let root = &self.root;
            let (jobs, _) = self
                .thread
                .get_or_insert_with(|| start(root.clone(), ctx.clone()));
            let state = match jobs.send((note.clone(), dark)) {
                Ok(()) => State::Waiting,
                Err(_) => State::Failed,
            };
            let old = self.known.remove(&note.path).and_then(|k| match k.state {
                State::Ready(preview) => Some(preview),
                State::Waiting | State::Failed => k.old,
            });
            let known = Known {
                of: (note.clone(), dark),
                state,
                old,
                used: self.frame,
            };
            self.known.insert(note.path.clone(), known);
        }
        let known = self.known.get_mut(&note.path)?;
        known.used = self.frame;
        match &known.state {
            State::Ready(preview) => Some(preview),
            State::Waiting | State::Failed => known.old.as_ref(),
        }
    }

    fn waiting(&self) -> usize {
        let waiting = |k: &&Known| matches!(k.state, State::Waiting);
        self.known.values().filter(waiting).count()
    }

    /// Whether no preview is being made.
    pub fn is_idle(&self) -> bool {
        self.waiting() == 0
    }
}

fn upload(ctx: &egui::Context, fresh: Fresh) -> Preview {
    match fresh {
        Fresh::Text(text) => Preview::Text(text),
        Fresh::Page(page, pictures, ink) => {
            let shown = pictures.into_iter().map(|(key, ready)| {
                let picture = ready.map_or(Picture::Failed, |ready| {
                    let options = egui::TextureOptions::LINEAR;
                    Picture::Shown(ctx.load_texture(&key.0, ready.image, options), ready.size)
                });
                (key, picture)
            });
            Preview::Page(FirstPage {
                page,
                pictures: shown.collect(),
                ink: ctx.load_texture("ink", ink, egui::TextureOptions::LINEAR),
            })
        }
    }
}

fn start(root: PathBuf, ctx: egui::Context) -> Thread {
    let (jobs, waiting) = mpsc::channel::<Of>();
    let (answers, done) = mpsc::channel();
    let work = move || {
        let Ok(vault) = Vault::open(&root) else {
            return; // The window says so already.
        };
        for (note, dark) in waiting {
            monitor::thread("Previews");
            // A broken file must not end the program.
            let fresh = catch_unwind(AssertUnwindSafe(|| read(&vault, &note.path, dark)));
            if answers.send(((note, dark), fresh.unwrap_or(None))).is_err() {
                return;
            }
            ctx.request_repaint();
        }
    };
    let thread = std::thread::Builder::new().name("previews".to_owned());
    // Without a thread the channel is closed, and the previews count as failed.
    let _ = thread.stack_size(STACK).spawn(work);
    (jobs, done)
}

fn read(vault: &Vault, note: &NotePath, dark: bool) -> Option<Fresh> {
    zone!("Preview");
    let (bytes, _) = vault.read(note).ok()?;
    if note.kind() == NoteKind::Text {
        let text = decode(&bytes).ok()?;
        return Some(Fresh::Text(beginning(&text)));
    }
    let note = Notebook::from_bytes(&bytes).ok()?;
    let page = (*note.pages().first()?).clone();
    let mut pictures: Vec<(Key, Option<Ready>)> = Vec::new();
    for item in page.items() {
        if let Body::Picture(picture) = &item.body {
            let key = (picture.media.clone(), picture.page);
            if !pictures.iter().any(|(known, _)| *known == key) {
                let data = note.media(&picture.media);
                let ready = data.and_then(|data| pictures::read(data, picture.page, MAX_SIDE));
                pictures.push((key, ready));
            }
        }
    }
    let ink = draw_ink(&page, is_dark(&page, dark));
    Some(Fresh::Page(Box::new(page), pictures, ink))
}

/// Draws the strokes on the upper part of `page`.
fn draw_ink(page: &Page, dark: bool) -> ColorImage {
    let height = (f32::from(INK_WIDTH) * HEIGHT) as u16;
    let scale = f64::from(INK_WIDTH) / f64::from(page.width.max(1));
    let mut canvas = RenderContext::new(INK_WIDTH, height);
    // The marker lies below the ink.
    for tool in [Tool::Marker, Tool::Pen] {
        for item in page.items() {
            let Body::Stroke(stroke) = &item.body else {
                continue;
            };
            let at = |p: &Point| (f64::from(p.x) * scale, f64::from(p.y) * scale);
            let below = |p: &Point| at(p).1 > f64::from(height);
            if stroke.tool != tool || stroke.points.iter().all(below) {
                continue;
            }
            let mut way = BezPath::new();
            let mut last: Option<(f64, f64)> = None;
            for point in &stroke.points {
                let here = at(point);
                match last {
                    None => way.move_to(here),
                    // Closer points make no difference, but cost time.
                    Some((x, y)) if (here.0 - x).hypot(here.1 - y) < 0.7 => continue,
                    Some(_) => way.line_to(here),
                }
                last = Some(here);
            }
            if let (Some(end), 1) = (last, way.elements().len()) {
                way.line_to((end.0 + 0.1, end.1)); // a dot
            }
            let [r, g, b, a] = ink_on_paper(stroke.color, dark).to_srgba_unmultiplied();
            canvas.set_paint(AlphaColor::from_rgba8(r, g, b, a));
            let width = (f64::from(stroke.width) * scale).max(1.5);
            canvas.set_stroke(Line::new(width));
            canvas.stroke_path(&way);
        }
    }
    canvas.flush();
    let mut pixels = Pixmap::new(INK_WIDTH, height);
    canvas.render(&mut pixels, &mut Resources::new());
    let size = [usize::from(INK_WIDTH), usize::from(height)];
    ColorImage::from_rgba_premultiplied(size, pixels.data_as_u8_slice())
}

/// The first lines of a text. A heading on top is left out: the title is below the tile already.
fn beginning(text: &str) -> String {
    let text = text.trim_start();
    let text = match text.split_once('\n') {
        Some((first, rest)) if first.starts_with("# ") => rest.trim_start(),
        _ => text,
    };
    text.chars().take(MAX_TEXT).collect()
}

#[cfg(test)]
mod tests {
    use knowlify_core::ink::Stroke;

    use super::*;

    #[test]
    fn ink_is_drawn_where_it_was_written() {
        let mut note = Notebook::new().unwrap();
        let page = note.pages()[0].id.clone();
        let point = |x, y| Point {
            x,
            y,
            pressure: 1000,
            time: 0,
        };
        // From left to right in the middle of the first quarter, and one far below the tile.
        let red = [255, 0, 0, 255];
        for y in [5_250, 90_000] {
            let points = vec![point(0, y), point(21_000, y)];
            let stroke = Stroke::new(Tool::Pen, red, 525, points);
            note.add_stroke(&page, stroke, 0).unwrap();
        }
        let ink = draw_ink(note.pages()[0], false);
        assert_eq!(ink.size, [400, 512]);
        assert_eq!(ink[(200, 100)], egui::Color32::RED);
        assert_eq!(ink[(200, 120)], egui::Color32::TRANSPARENT);
        assert_eq!(ink[(200, 511)], egui::Color32::TRANSPARENT);
    }

    #[test]
    fn a_tile_shows_what_comes_after_the_heading() {
        assert_eq!(beginning("\n# Titel\n\nText\nmehr"), "Text\nmehr");
        assert_eq!(beginning("#tag\nText"), "#tag\nText");
        assert_eq!(beginning("# Titel"), "# Titel");
        assert_eq!(beginning(&"ä".repeat(1000)).chars().count(), MAX_TEXT);
    }
}
