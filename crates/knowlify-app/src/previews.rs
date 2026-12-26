//! What is on the tiles: the beginning of each note, read on a thread of its own, so that opening and
//! saving notes never wait for it.

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::mpsc;

use knowlify_core::document::decode;
use knowlify_core::ink::{Body, Notebook, Page};
use knowlify_core::path::{NoteKind, NotePath};
use knowlify_core::vault::Vault;
use trace_client::zone;

use crate::monitor;
use crate::pictures::{self, Picture, Ready};
use crate::worker::Listed;

/// Longest side of a picture on a tile, in pixels.
const MAX_SIDE: u32 = 512;
/// So many characters of a text fill a tile.
const MAX_TEXT: usize = 600;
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
    /// The first page of a pen note, and its pictures.
    Page(Box<Page>, HashMap<Key, Picture>),
}

/// A preview fresh from the thread; its pictures are not on the graphics card yet.
enum Fresh {
    Text(String),
    Page(Box<Page>, Vec<(Key, Option<Ready>)>),
}

enum State {
    Waiting,
    Failed,
    Ready(Preview),
}

type Thread = (
    mpsc::Sender<Listed>,
    mpsc::Receiver<(Listed, Option<Fresh>)>,
);

struct Known {
    /// The state of the file that the preview shows or will show.
    of: Listed,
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
                if let Some(known) = self.known.get_mut(&of.path).filter(|k| k.of == of) {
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
        let current = self.known.get(&note.path).is_some_and(|k| k.of == *note);
        if !current && self.waiting() < MAX_WAITING {
            let root = &self.root;
            let (jobs, _) = self
                .thread
                .get_or_insert_with(|| start(root.clone(), ctx.clone()));
            let state = match jobs.send(note.clone()) {
                Ok(()) => State::Waiting,
                Err(_) => State::Failed,
            };
            let old = self.known.remove(&note.path).and_then(|k| match k.state {
                State::Ready(preview) => Some(preview),
                State::Waiting | State::Failed => k.old,
            });
            let known = Known {
                of: note.clone(),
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
        Fresh::Page(page, pictures) => {
            let shown = pictures.into_iter().map(|(key, ready)| {
                let picture = ready.map_or(Picture::Failed, |ready| {
                    let options = egui::TextureOptions::LINEAR;
                    Picture::Shown(ctx.load_texture(&key.0, ready.image, options), ready.size)
                });
                (key, picture)
            });
            Preview::Page(page, shown.collect())
        }
    }
}

fn start(root: PathBuf, ctx: egui::Context) -> Thread {
    let (jobs, waiting) = mpsc::channel::<Listed>();
    let (answers, done) = mpsc::channel();
    let work = move || {
        let Ok(vault) = Vault::open(&root) else {
            return; // The window says so already.
        };
        for note in waiting {
            monitor::thread("Previews");
            // A broken file must not end the program.
            let fresh = catch_unwind(AssertUnwindSafe(|| read(&vault, &note.path)));
            if answers.send((note, fresh.unwrap_or(None))).is_err() {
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

fn read(vault: &Vault, note: &NotePath) -> Option<Fresh> {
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
    Some(Fresh::Page(Box::new(page), pictures))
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
    use super::*;

    #[test]
    fn a_tile_shows_what_comes_after_the_heading() {
        assert_eq!(beginning("\n# Titel\n\nText\nmehr"), "Text\nmehr");
        assert_eq!(beginning("#tag\nText"), "#tag\nText");
        assert_eq!(beginning("# Titel"), "# Titel");
        assert_eq!(beginning(&"ä".repeat(1000)).chars().count(), MAX_TEXT);
    }
}
