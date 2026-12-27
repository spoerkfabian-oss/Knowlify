//! What the Android app uses of `knowlify-core`. Kotlin code is generated from the items marked
//! with `uniffi`.
//!
//! Everything that touches files must be called from a background thread. The rest is quick and
//! never waits for a running save.

mod devices;

use std::collections::HashMap;
use std::fmt::Display;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::UNIX_EPOCH;

use knowlify_core::ink::{
    Background, Body, Changed, Clip, Id, InkError, Item, Media, NewPage, Notebook, Page, Picture,
    Point, Rubber, Stroke, TextBox, Tool, Transform,
};
use knowlify_core::path::{FolderPath, NoteKind, NotePath};
use knowlify_core::vault::{Deleted, SaveError, ScanItem, Vault};

pub use devices::{Contact, DeviceInfo, Devices, DevicesState, DevicesWatcher, Pairing};

uniffi::setup_scaffolding!();

/// Highest number tried for `Sketch (copy 7).knowlify`.
const MAX_COPIES: u32 = 99;

/// How often a save starts again because the file changed meanwhile.
const MAX_TRIES: u32 = 10;

/// Something went wrong; the message says what the user can do.
#[derive(Debug, thiserror::Error, uniffi::Error)]
#[uniffi(flat_error)]
pub enum Problem {
    /// The reason.
    #[error("{0}")]
    Failed(String),
}

fn failed(reason: impl Display) -> Problem {
    Problem::Failed(reason.to_string())
}

/// A pen note in the list.
#[derive(Debug, PartialEq, uniffi::Record)]
pub struct NoteInfo {
    /// Its place in the notes folder.
    pub path: String,
    /// Its name.
    pub title: String,
    /// The folder it is in, empty for the notes folder itself.
    pub folder: String,
    /// Last change in milliseconds since 1970; 0 = unknown.
    pub modified: i64,
}

/// The pen notes, and how many files or folders could not be read.
#[derive(Debug, PartialEq, uniffi::Record)]
pub struct NoteList {
    /// Newest first.
    pub notes: Vec<NoteInfo>,
    /// All folders, also those without pen notes; parts separated by `/`.
    pub folders: Vec<String>,
    /// Files and folders that could not be read.
    pub unreadable: u32,
}

/// A note in the bin.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DeletedNote {
    /// Where it was.
    pub path: String,
    /// Its name.
    pub title: String,
    /// The folder it was in.
    pub folder: String,
    /// When it was deleted, in milliseconds since 1970.
    pub at: i64,
}

/// A page. All lengths and places are in 1/100 mm from its top left corner.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PageInfo {
    /// Its name.
    pub id: String,
    /// Width, never 0.
    pub width: u32,
    /// Height; none = the page grows with what is written.
    pub height: Option<u32>,
    /// `blank`, `ruled`, `grid`, `dots`, or something newer.
    pub paper: String,
    /// Distance between lines or dots, 0 = none.
    pub spacing: u32,
    /// Typed text on the page.
    pub texts: Vec<PageText>,
    /// Pictures and PDF pages, from bottom to top.
    pub pictures: Vec<PagePicture>,
}

/// Typed text on a page.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PageText {
    /// Its name; empty = it is new.
    pub id: String,
    /// Left border.
    pub x: i32,
    /// Top border.
    pub y: i32,
    /// Lines are broken to fit this width.
    pub width: u32,
    /// Size of the letters.
    pub size: u32,
    /// Height of a line; none = as the font wants it.
    pub line: Option<u32>,
    /// `0xAARRGGBB`
    pub color: i32,
    /// The text.
    pub text: String,
}

/// A picture or the page of a PDF.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PagePicture {
    /// Its name; empty = it is new.
    pub id: String,
    /// Left border, before turning.
    pub x: i32,
    /// Top border, before turning.
    pub y: i32,
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
    /// Turned clockwise around its middle, in 1/100 degrees.
    pub angle: i32,
    /// Its file, see [`PenNote::media`].
    pub media: String,
    /// Which page of a PDF, from 0; none = a picture.
    pub pdf_page: Option<u32>,
    /// The visible part in pixels: left, top, right, bottom; none = all.
    pub crop: Option<Vec<u32>>,
}

/// A stroke as the app draws it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PenStroke {
    /// Its name.
    pub id: String,
    /// The page it is on.
    pub page: String,
    /// Strokes are drawn in this order, then by id.
    pub at: i64,
    /// Marker or pen.
    pub marker: bool,
    /// `0xAARRGGBB`
    pub color: i32,
    /// Width in 1/100 mm.
    pub width: u32,
    /// For each point four numbers (32 bit, little endian): x and y in 1/100 mm, pressure from 0
    /// to 1000, milliseconds since the start.
    pub points: Vec<u8>,
}

/// Moves, turns and scales: `x' = a·x + b·y + c`, `y' = d·x + e·y + f`, in 1/100 mm.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct Movement {
    /// `a`
    pub a: f32,
    /// `b`
    pub b: f32,
    /// `c`
    pub c: f32,
    /// `d`
    pub d: f32,
    /// `e`
    pub e: f32,
    /// `f`
    pub f: f32,
}

impl From<Movement> for Transform {
    fn from(m: Movement) -> Self {
        Transform([m.a, m.b, m.c, m.d, m.e, m.f])
    }
}

/// Width and height in 1/100 mm.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct PageSize {
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
}

/// Things copied from a page. Can be put into any note.
#[derive(uniffi::Object)]
pub struct Copied {
    clip: Clip,
}

/// Strokes that take the place of another one.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Replacement {
    /// The stroke that goes.
    pub id: String,
    /// What comes in its place; empty = it is erased.
    pub strokes: Vec<PenStroke>,
}

/// A part of the eraser's way on a page, in 1/100 mm.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct EraserStep {
    /// Where it begins.
    pub from_x: f32,
    /// Where it begins.
    pub from_y: f32,
    /// Where it ends.
    pub to_x: f32,
    /// Where it ends.
    pub to_y: f32,
    /// Half the eraser's width.
    pub radius: f32,
}

/// What a step changed on the page.
#[derive(Debug, Default, PartialEq, uniffi::Record)]
pub struct PageChange {
    /// Strokes that are there now. Those known before have changed.
    pub added: Vec<PenStroke>,
    /// Strokes that are gone.
    pub removed: Vec<String>,
    /// Everything that was touched and is there now, also texts and pictures.
    pub items: Vec<String>,
    /// Pages, texts or pictures changed: everything must be asked for again.
    pub is_big: bool,
}

fn pack(points: &[Point]) -> Vec<u8> {
    points
        .iter()
        .flat_map(|p| [p.x, p.y, p.pressure, p.time])
        .flat_map(i32::to_le_bytes)
        .collect()
}

fn unpack(bytes: &[u8]) -> Vec<Point> {
    let number = |b: &[u8]| i32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    bytes
        .chunks_exact(16)
        .map(|b| Point {
            x: number(&b[0..4]),
            y: number(&b[4..8]),
            pressure: number(&b[8..12]),
            time: number(&b[12..16]),
        })
        .collect()
}

fn argb([r, g, b, a]: [u8; 4]) -> i32 {
    i32::from_be_bytes([a, r, g, b])
}

/// A stroke without anything this version does not know.
fn plain_stroke(stroke: &PenStroke) -> Stroke {
    let [a, r, g, b] = stroke.color.to_be_bytes();
    let tool = if stroke.marker {
        Tool::Marker
    } else {
        Tool::Pen
    };
    let points = unpack(&stroke.points);
    Stroke::new(tool, [r, g, b, a], stroke.width, points)
}

/// What the eraser leaves of `stroke`; none = it does not touch it. Changes nothing in the note.
#[uniffi::export]
pub fn cut_stroke(stroke: PenStroke, step: EraserStep) -> Option<Vec<PenStroke>> {
    let rubber = Rubber {
        from: [step.from_x, step.from_y],
        to: [step.to_x, step.to_y],
        radius: step.radius,
    };
    let pieces = rubber.cut(&plain_stroke(&stroke))?;
    let piece = |s: Stroke| PenStroke {
        points: pack(&s.points),
        ..stroke.clone()
    };
    Some(pieces.into_iter().map(piece).collect())
}

fn page_info(page: &Page) -> PageInfo {
    let mut info = PageInfo {
        id: page.id.as_str().to_owned(),
        width: page.width.max(1),
        height: page.height,
        paper: page.background.kind.clone(),
        spacing: page.background.spacing.unwrap_or(0),
        texts: Vec::new(),
        pictures: Vec::new(),
    };
    for item in page.items() {
        match &item.body {
            Body::Text(text) => info.texts.push(PageText {
                id: item.id.as_str().to_owned(),
                x: text.x,
                y: text.y,
                width: text.width,
                size: text.size,
                line: text.line,
                color: argb(text.color),
                text: text.text.clone(),
            }),
            Body::Picture(picture) => info.pictures.push(PagePicture {
                id: item.id.as_str().to_owned(),
                x: picture.x,
                y: picture.y,
                width: picture.width,
                height: picture.height,
                angle: picture.angle,
                media: picture.media.clone(),
                pdf_page: picture.page,
                crop: picture.crop.map(Vec::from),
            }),
            Body::Stroke(_) | Body::Erased(_) | Body::Unknown(_) => {}
        }
    }
    info
}

fn pen_stroke(page: &Page, item: &Item) -> Option<PenStroke> {
    let Body::Stroke(stroke) = &item.body else {
        return None;
    };
    Some(PenStroke {
        id: item.id.as_str().to_owned(),
        page: page.id.as_str().to_owned(),
        at: item.at,
        marker: stroke.tool == Tool::Marker,
        color: argb(stroke.color),
        width: stroke.width,
        points: pack(&stroke.points),
    })
}

/// The folder with the notes.
#[derive(uniffi::Object)]
pub struct NotesFolder {
    vault: Vault,
}

#[uniffi::export]
impl NotesFolder {
    /// Opens the folder; makes it if it is not there.
    #[uniffi::constructor]
    pub fn open(path: String) -> Result<Arc<Self>, Problem> {
        std::fs::create_dir_all(&path)
            .map_err(|e| failed(format!("The folder {path} cannot be made: {e}")))?;
        let vault = Vault::open(Path::new(&path)).map_err(failed)?;
        Ok(Arc::new(NotesFolder { vault }))
    }

    /// Looks for all pen notes.
    pub fn pen_notes(&self) -> NoteList {
        let mut list = NoteList {
            notes: Vec::new(),
            folders: self.vault.folders(),
            unreadable: 0,
        };
        for item in self.vault.scan() {
            match item {
                ScanItem::Note(path, stamp) if path.kind() == NoteKind::Pen => {
                    let modified = stamp
                        .modified
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .and_then(|d| i64::try_from(d.as_millis()).ok());
                    list.notes.push(NoteInfo {
                        path: path.as_str().to_owned(),
                        title: path.title().to_owned(),
                        folder: path.folder().to_owned(),
                        modified: modified.unwrap_or_default(),
                    });
                }
                ScanItem::Note(..) => {}
                ScanItem::FolderFailed(_) | ScanItem::BadName(_) => list.unreadable += 1,
            }
        }
        list.notes
            .sort_by(|a, b| (b.modified, &a.path).cmp(&(a.modified, &b.path)));
        list
    }

    /// Makes an empty pen note called `name` in `folder` (empty = the notes folder itself), or
    /// `name (copy)` and so on if that exists.
    pub fn create_pen_note(&self, folder: String, name: String) -> Result<Arc<PenNote>, Problem> {
        let path = NotePath::new_in(&folder, &name, NoteKind::Pen).map_err(failed)?;
        let note = Notebook::new().map_err(failed)?;
        let bytes: Arc<[u8]> = note.to_bytes().map_err(failed)?.into();
        let path = create_free(&self.vault, &path, &bytes).map_err(failed)?;
        Ok(PenNote::new(self.vault.clone(), path, note, bytes))
    }

    /// Opens a pen note of the list.
    pub fn open_pen_note(&self, path: String) -> Result<Arc<PenNote>, Problem> {
        let path = NotePath::existing(&path).map_err(failed)?;
        let (bytes, _) = self.vault.read(&path).map_err(failed)?;
        let note = Notebook::from_bytes(&bytes).map_err(failed)?;
        Ok(PenNote::new(self.vault.clone(), path, note, bytes))
    }
}

/// Tidying up. Nothing is ever replaced; times are in milliseconds since 1970.
#[uniffi::export]
impl NotesFolder {
    /// Gives a pen note another name in the same folder. Returns its new path.
    pub fn rename_note(&self, path: String, title: String) -> Result<String, Problem> {
        let from = NotePath::existing(&path).map_err(failed)?;
        let to = NotePath::new_in(from.folder(), &title, from.kind()).map_err(failed)?;
        self.put_note(&from, &to)
    }

    /// Puts a note into another folder; empty = the notes folder itself. Returns its new path.
    pub fn move_note(&self, path: String, folder: String) -> Result<String, Problem> {
        let from = NotePath::existing(&path).map_err(failed)?;
        let name = path.rsplit('/').next().unwrap_or(&path);
        let to = if folder.is_empty() {
            NotePath::existing(name)
        } else {
            NotePath::existing(&format!("{folder}/{name}"))
        };
        self.put_note(&from, &to.map_err(failed)?)
    }

    /// Moves a note into the bin.
    pub fn delete_note(&self, path: String, now: i64) -> Result<(), Problem> {
        let note = NotePath::existing(&path).map_err(failed)?;
        self.vault.delete_note(&note, now).map_err(failed)?;
        Ok(())
    }

    /// Deletes for good what has been in the bin for 30 days and some more. To be called once a day.
    pub fn clean_bin(&self, now: i64) {
        // What cannot be deleted now stays for the next time.
        let _ = self.vault.clean_bin(now);
    }

    /// All notes in the bin, also text notes, last deleted first.
    pub fn deleted_notes(&self) -> Result<Vec<DeletedNote>, Problem> {
        let all = self.vault.deleted_notes().map_err(failed)?;
        let info = |Deleted { was, at }| DeletedNote {
            path: was.as_str().to_owned(),
            title: was.title().to_owned(),
            folder: was.folder().to_owned(),
            at,
        };
        Ok(all.into_iter().map(info).collect())
    }

    /// Puts a deleted note back. Returns its path, which differs if its old name is taken.
    pub fn restore_note(&self, note: DeletedNote) -> Result<String, Problem> {
        let was = NotePath::existing(&note.path).map_err(failed)?;
        let back = self.vault.restore_note(&Deleted { was, at: note.at });
        Ok(back.map_err(failed)?.as_str().to_owned())
    }

    /// Deletes everything in the bin for good.
    pub fn empty_bin(&self) -> Result<(), Problem> {
        self.vault.empty_bin().map_err(failed)
    }

    /// Makes a folder in `outer` (empty = the notes folder itself).
    pub fn create_folder(&self, outer: String, name: String) -> Result<(), Problem> {
        let folder = FolderPath::new_in(&outer, &name).map_err(failed)?;
        self.vault.create_folder(&folder).map_err(failed)
    }

    /// Gives a folder another name in the same place. Returns its new path.
    pub fn rename_folder(&self, folder: String, name: String) -> Result<String, Problem> {
        let from = FolderPath::existing(&folder).map_err(failed)?;
        let outer = folder.rsplit_once('/').map_or("", |(outer, _)| outer);
        let to = FolderPath::new_in(outer, &name).map_err(failed)?;
        self.vault.rename_folder(&from, &to).map_err(failed)?;
        Ok(to.as_str().to_owned())
    }

    /// Moves the folder's pen notes into the bin and removes it. Other files stay, and the folder
    /// with them; returns whether it is gone.
    pub fn delete_folder(&self, folder: String, now: i64) -> Result<bool, Problem> {
        let folder = FolderPath::existing(&folder).map_err(failed)?;
        let gone = self.vault.delete_folder(&folder, NoteKind::Pen, now);
        gone.map_err(failed)
    }
}

impl NotesFolder {
    fn put_note(&self, from: &NotePath, to: &NotePath) -> Result<String, Problem> {
        self.vault.rename_note(from, to).map_err(failed)?;
        Ok(to.as_str().to_owned())
    }
}

/// Writes a new file under `path`, or a copy's name if that is taken.
fn create_free(vault: &Vault, path: &NotePath, bytes: &[u8]) -> Result<NotePath, SaveError> {
    let names = std::iter::once(path.clone()).chain((1..=MAX_COPIES).map(|n| path.copy(n)));
    for name in names {
        match vault.create(&name, bytes) {
            Err(SaveError::Exists) => {}
            result => return result.map(|_| name),
        }
    }
    Err(SaveError::Exists)
}

/// An open pen note.
#[derive(uniffi::Object)]
pub struct PenNote {
    vault: Vault,
    open: Mutex<Open>,
    /// Held while saving, so two saves never overtake each other.
    saving: Mutex<()>,
}

struct Open {
    path: NotePath,
    note: Notebook,
    /// What the file should contain.
    base: Arc<[u8]>,
    /// Counts the changes.
    edits: u64,
    /// The value of `edits` that is in the file.
    saved: u64,
    /// Strokes came from the file, and the app was not told yet.
    merged: bool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic elsewhere must not cost the user the note: its data is changed in whole steps.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl PenNote {
    fn new(vault: Vault, path: NotePath, note: Notebook, base: Arc<[u8]>) -> Arc<Self> {
        Arc::new(PenNote {
            vault,
            open: Mutex::new(Open {
                path,
                note,
                base,
                edits: 0,
                saved: 0,
                merged: false,
            }),
            saving: Mutex::new(()),
        })
    }

    fn step(&self, step: fn(&mut Notebook) -> Option<Changed>) -> PageChange {
        let mut open = lock(&self.open);
        let changed = step(&mut open.note);
        open.changed(changed)
    }
}

fn id_of(id: String) -> Result<Id, Problem> {
    Id::try_from(id).map_err(failed)
}

fn ids_of(ids: Vec<String>) -> Result<Vec<Id>, Problem> {
    ids.into_iter().map(id_of).collect()
}

type Edited = Result<Option<Changed>, InkError>;

impl PenNote {
    fn edit_pages(
        &self,
        edit: impl FnOnce(&mut Notebook) -> Edited,
    ) -> Result<PageChange, Problem> {
        let mut open = lock(&self.open);
        let changed = edit(&mut open.note).map_err(failed)?;
        Ok(open.changed(changed))
    }

    fn edit(
        &self,
        page: String,
        items: Vec<String>,
        edit: impl FnOnce(&mut Notebook, &Id, &[Id]) -> Edited,
    ) -> Result<PageChange, Problem> {
        let (page, items) = (id_of(page)?, ids_of(items)?);
        self.edit_pages(|note| edit(note, &page, &items))
    }

    /// Replaces the item `id` by what `new` makes of it, or adds that if there is no such item.
    fn put(
        &self,
        page: String,
        id: String,
        now: i64,
        new: impl FnOnce(Option<&Body>) -> Option<Body>,
    ) -> Result<PageChange, Problem> {
        let page = id_of(page)?;
        self.edit_pages(|note| {
            let old = note.item(&page, &id);
            let body: Vec<Body> = new(old.map(|i| &i.body)).into_iter().collect();
            match old.map(|i| i.id.clone()) {
                Some(id) => note.change(&page, vec![(id, body)], Vec::new(), now),
                None => note.change(&page, Vec::new(), body, now),
            }
        })
    }

    fn add_media(&self, data: Vec<u8>) -> Result<String, Problem> {
        // Before the lock: the user may be writing.
        let media = Media::new(data).map_err(failed)?;
        lock(&self.open).note.add_media(media).map_err(failed)
    }
}

impl Open {
    /// Counts a change and tells what it did.
    fn changed(&mut self, changed: Option<Changed>) -> PageChange {
        let Some(changed) = changed else {
            return PageChange::default();
        };
        self.edits += 1;
        let mut change = PageChange::default();
        let Changed::Items {
            page,
            items: ids,
            only_strokes,
        } = changed
        else {
            change.is_big = true;
            return change;
        };
        change.is_big = !only_strokes;
        let pages = self.note.pages();
        if let Some(page) = pages.iter().find(|p| p.id == page) {
            let items: HashMap<&Id, &Item> = page.items().map(|i| (&i.id, i)).collect();
            for id in ids {
                match items.get(&id) {
                    Some(item) => {
                        change.added.extend(pen_stroke(page, item));
                        change.items.push(id.as_str().to_owned());
                    }
                    None => change.removed.push(id.as_str().to_owned()),
                }
            }
        }
        change
    }
}

#[uniffi::export]
impl PenNote {
    /// The note's name.
    pub fn title(&self) -> String {
        lock(&self.open).path.title().to_owned()
    }

    /// The pages from top to bottom, without their strokes.
    pub fn pages(&self) -> Vec<PageInfo> {
        let open = lock(&self.open);
        open.note.pages().into_iter().map(page_info).collect()
    }

    /// All strokes, page by page and from bottom to top.
    pub fn strokes(&self) -> Vec<PenStroke> {
        let open = lock(&self.open);
        let pages = open.note.pages();
        let of_page = |p: &&Page| p.items().filter_map(|i| pen_stroke(p, i)).collect();
        pages
            .iter()
            .flat_map(|p| -> Vec<_> { of_page(p) })
            .collect()
    }

    /// The content of a picture or PDF file of this note.
    pub fn media(&self, name: String) -> Option<Vec<u8>> {
        let file = lock(&self.open).note.media(&name).cloned();
        file.map(|bytes| bytes.to_vec())
    }

    /// Adds a finished stroke on top of its page. Its `id` and `at` are ignored; the result has the real
    /// ones and no points. `now` is in milliseconds since 1970.
    pub fn add(&self, stroke: PenStroke, now: i64) -> Result<PenStroke, Problem> {
        let new = plain_stroke(&stroke);
        let page = Id::try_from(stroke.page.clone()).map_err(failed)?;
        let mut open = lock(&self.open);
        let id = open.note.add_stroke(&page, new, now).map_err(failed)?;
        open.edits += 1;
        let pages = open.note.pages();
        let item = pages.iter().find_map(|p| p.item(&id));
        Ok(PenStroke {
            id: id.as_str().to_owned(),
            at: item.map_or(now, |i| i.at),
            points: Vec::new(),
            ..stroke
        })
    }

    /// Replaces or erases strokes of one page in one undo step. A stroke's `id` names the one it was made
    /// from.
    pub fn replace(&self, page: String, replace: Vec<Replacement>) -> Result<PageChange, Problem> {
        let page = Id::try_from(page).map_err(failed)?;
        let mut open = lock(&self.open);
        let pages = open.note.pages();
        let old = pages.iter().filter(|p| p.id == page);
        let old: HashMap<&Id, &Item> = old.flat_map(|p| p.items()).map(|i| (&i.id, i)).collect();
        let build = |new: PenStroke| {
            let id = Id::try_from(new.id.clone()).ok();
            let item = id.and_then(|id| old.get(&id));
            let mut stroke = plain_stroke(&new);
            // Keeps what a newer version wrote with the stroke.
            if let Some(Body::Stroke(from)) = item.map(|i| &i.body) {
                let mut kept = Stroke::clone(from);
                kept.color = stroke.color;
                kept.width = stroke.width;
                kept.points = stroke.points;
                stroke = kept;
            }
            Body::Stroke(Arc::new(stroke))
        };
        let mut new = Vec::new();
        for Replacement { id, strokes } in replace {
            let id = Id::try_from(id).map_err(failed)?;
            new.push((id, strokes.into_iter().map(build).collect()));
        }
        let changed = open.note.change(&page, new, Vec::new(), 0);
        let changed = changed.map_err(failed)?;
        Ok(open.changed(changed))
    }

    /// What on a page a loop takes. `way` has x and y of each of its points in turn.
    pub fn items_in(&self, page: String, way: Vec<f32>) -> Vec<String> {
        let Ok(page) = Id::try_from(page) else {
            return Vec::new();
        };
        let way: Vec<_> = way.chunks_exact(2).map(|p| [p[0], p[1]]).collect();
        let found = lock(&self.open).note.items_in(&page, &way);
        found.iter().map(|id| id.as_str().to_owned()).collect()
    }

    /// Moves, turns and scales items.
    pub fn transform(
        &self,
        page: String,
        items: Vec<String>,
        by: Movement,
    ) -> Result<PageChange, Problem> {
        self.edit(page, items, |note, page, ids| {
            note.transform(page, ids, &by.into())
        })
    }

    /// Gives strokes and texts another colour (`0xAARRGGBB`); how see-through they are stays.
    pub fn recolor(
        &self,
        page: String,
        items: Vec<String>,
        color: i32,
    ) -> Result<PageChange, Problem> {
        let [_, r, g, b] = color.to_be_bytes();
        self.edit(page, items, |note, page, ids| {
            note.recolor(page, ids, [r, g, b])
        })
    }

    /// Erases items.
    pub fn erase(&self, page: String, items: Vec<String>) -> Result<PageChange, Problem> {
        self.edit(page, items, |note, page, ids| note.erase(page, ids))
    }

    /// Copies items.
    pub fn copy(&self, page: String, items: Vec<String>) -> Result<Arc<Copied>, Problem> {
        let (page, items) = (id_of(page)?, ids_of(items)?);
        let clip = lock(&self.open).note.copy(&page, &items);
        Ok(Arc::new(Copied { clip }))
    }

    /// Puts copied things on top of a page.
    pub fn paste(
        &self,
        page: String,
        copied: &Copied,
        by: Movement,
        now: i64,
    ) -> Result<PageChange, Problem> {
        self.edit(page, Vec::new(), |note, page, _| {
            note.paste(page, &copied.clip, &by.into(), now)
        })
    }

    /// Writes typed text on a page, or changes the one with the same `id`. Without letters it is erased.
    pub fn put_text(&self, page: String, text: PageText, now: i64) -> Result<PageChange, Problem> {
        let [a, r, g, b] = text.color.to_be_bytes();
        let place = [text.x, text.y];
        let empty = text.text.trim().is_empty();
        let mut new = TextBox::new(place, text.width, text.size, [r, g, b, a], text.text);
        new.line = text.line;
        self.put(page, text.id, now, move |old| {
            let mut kept = new;
            // Keeps what a newer version wrote with the text.
            if let Some(Body::Text(old)) = old {
                let new = std::mem::replace(&mut kept, old.clone());
                (kept.x, kept.y, kept.width) = (new.x, new.y, new.width);
                (kept.size, kept.line, kept.color) = (new.size, new.line, new.color);
                kept.text = new.text;
            }
            (!empty).then_some(Body::Text(kept))
        })
    }

    /// Puts a picture on a page. `data` is a JPEG, PNG, GIF or WebP file.
    pub fn add_picture(
        &self,
        page: String,
        x: i32,
        y: i32,
        size: PageSize,
        data: Vec<u8>,
        now: i64,
    ) -> Result<PageChange, Problem> {
        let name = self.add_media(data)?;
        let picture = Picture::new([x, y], [size.width, size.height], name);
        self.put(page, String::new(), now, |_| Some(Body::Picture(picture)))
    }

    /// Puts an empty page of the same size and paper behind the page `after`.
    pub fn insert_page(&self, after: String, now: i64) -> Result<PageChange, Problem> {
        let after = id_of(after)?;
        self.edit_pages(|note| {
            let pages = note.pages();
            let Some(like) = pages.iter().find(|p| p.id == after) else {
                return Ok(None);
            };
            let page = NewPage {
                width: like.width,
                height: like.height,
                background: like.background.clone(),
                items: Vec::new(),
            };
            note.insert_pages(Some(&after), vec![page], false, now)
                .map(Some)
        })
    }

    /// Puts all pages of a PDF behind the page `after`, or in the place of an empty note. `sizes` has the size of each page.
    pub fn insert_pdf(
        &self,
        after: String,
        data: Vec<u8>,
        sizes: Vec<PageSize>,
        now: i64,
    ) -> Result<PageChange, Problem> {
        let after = id_of(after)?;
        let name = self.add_media(data)?;
        let page = |(number, size): (u32, PageSize)| {
            let mut picture = Picture::new([0, 0], [size.width, size.height], name.clone());
            picture.page = Some(number);
            NewPage {
                width: size.width,
                height: Some(size.height),
                background: Background::blank(),
                items: vec![Body::Picture(picture)],
            }
        };
        let pages = (0..).zip(sizes).map(page).collect();
        self.edit_pages(|note| note.insert_pages(Some(&after), pages, true, now).map(Some))
    }

    /// Moves a page one place up or down.
    pub fn move_page(&self, page: String, down: bool) -> Result<PageChange, Problem> {
        let page = id_of(page)?;
        self.edit_pages(|note| {
            let ids: Vec<Id> = note.pages().iter().map(|p| p.id.clone()).collect();
            let place = ids.iter().position(|id| *id == page);
            let after = match (place, down) {
                (Some(i), true) if i + 1 < ids.len() => Some(&ids[i + 1]),
                (Some(1), false) => None,
                (Some(i), false) if i > 1 => Some(&ids[i - 2]),
                _ => return Ok(None),
            };
            Ok(note.move_page(&page, after))
        })
    }

    /// Throws a page away; the last one stays.
    pub fn delete_page(&self, page: String) -> Result<PageChange, Problem> {
        let page = id_of(page)?;
        self.edit_pages(|note| Ok(note.delete_page(&page)))
    }

    /// Gives pages another paper: `blank`, `ruled`, `grid` or `dots`, `spacing` in 1/100 mm.
    pub fn set_paper(
        &self,
        pages: Vec<String>,
        paper: String,
        spacing: u32,
    ) -> Result<PageChange, Problem> {
        let pages = ids_of(pages)?;
        let paper = if paper == "blank" {
            Background::blank()
        } else {
            Background::new(&paper, spacing)
        };
        self.edit_pages(|note| Ok(note.set_paper(&pages, &paper)))
    }

    /// Takes back the last change.
    pub fn undo(&self) -> PageChange {
        self.step(Notebook::undo)
    }

    /// Does the last undone change again.
    pub fn redo(&self) -> PageChange {
        self.step(Notebook::redo)
    }

    /// Whether there is something to undo.
    pub fn can_undo(&self) -> bool {
        lock(&self.open).note.can_undo()
    }

    /// Whether there is something to redo.
    pub fn can_redo(&self) -> bool {
        lock(&self.open).note.can_redo()
    }

    /// Whether something is not in the file yet.
    pub fn is_unsaved(&self) -> bool {
        let open = lock(&self.open);
        open.edits != open.saved
    }

    /// Takes in what another device changed in the file. Returns whether [`Self::strokes`] must be asked
    /// again. If the file is gone or something else, the next [`Self::save`] deals with that.
    pub fn take_in(&self) -> Result<bool, Problem> {
        let _one_at_a_time = lock(&self.saving);
        let (path, base) = {
            let open = lock(&self.open);
            (open.path.clone(), open.base.clone())
        };
        let Ok((theirs, _)) = self.vault.read(&path) else {
            return Ok(false);
        };
        if theirs == base {
            return Ok(false);
        }
        let Ok(theirs_note) = Notebook::from_bytes(&theirs) else {
            return Ok(false);
        };
        let (note, edits) = {
            let mut open = lock(&self.open);
            if !theirs_note.is_same_note(&open.note) {
                return Ok(false);
            }
            open.note.merge(theirs_note);
            open.base = theirs.clone();
            (open.note.clone(), open.edits)
        };
        // Usually the file has everything. If not, the rest must be written.
        if note.to_bytes().map_err(failed)? != *theirs {
            let mut open = lock(&self.open);
            open.edits = open.edits.max(edits + 1);
        }
        Ok(true)
    }

    /// Writes all changes to the file. Nothing in the file is ever lost: if another device or
    /// program changed the note, both versions are brought together; if the file is now something
    /// else, this note goes into a new file; if the file is gone, it is made again.
    /// Returns whether [`Self::strokes`] must be asked again, because strokes were added or
    /// erased elsewhere.
    pub fn save(&self) -> Result<bool, Problem> {
        let _one_at_a_time = lock(&self.saving);
        for _ in 0..MAX_TRIES {
            let (path, note, base, edits) = {
                let mut open = lock(&self.open);
                if open.edits == open.saved {
                    return Ok(std::mem::take(&mut open.merged));
                }
                (
                    open.path.clone(),
                    open.note.clone(),
                    open.base.clone(),
                    open.edits,
                )
            };
            let bytes: Arc<[u8]> = note.to_bytes().map_err(failed)?.into();
            let path = match self.vault.save(&path, &bytes, &base) {
                Ok(_) => path,
                Err(SaveError::Missing) => {
                    create_free(&self.vault, &path, &bytes).map_err(failed)?
                }
                Err(SaveError::ChangedOnDisk(theirs)) => match Notebook::from_bytes(&theirs) {
                    Ok(theirs_note) if theirs_note.is_same_note(&note) => {
                        let mut open = lock(&self.open);
                        open.note.merge(theirs_note);
                        open.base = theirs;
                        open.edits += 1;
                        // Remembered, because writing it may still fail.
                        open.merged = true;
                        continue;
                    }
                    _ => create_free(&self.vault, &path.copy(1), &bytes).map_err(failed)?,
                },
                Err(e) => return Err(failed(e)),
            };
            let mut open = lock(&self.open);
            open.path = path;
            open.base = bytes;
            open.saved = edits;
            return Ok(std::mem::take(&mut open.merged));
        }
        Err(failed(
            "Another program keeps changing this note. Please try again.",
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn folder() -> (tempfile::TempDir, Arc<NotesFolder>) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Documents/Knowlify");
        let notes = NotesFolder::open(path.to_str().unwrap().to_owned()).unwrap();
        (dir, notes)
    }

    impl PenNote {
        fn to_file(&self) -> Vec<u8> {
            lock(&self.open).note.to_bytes().unwrap()
        }

        /// Writes on the last page.
        fn write(&self, x: i32, at: i64) -> PenStroke {
            let page = self.pages().pop().unwrap().id;
            self.add(PenStroke { page, ..stroke(x) }, at).unwrap()
        }
    }

    fn stroke(x: i32) -> PenStroke {
        PenStroke {
            id: String::new(),
            page: String::new(),
            at: 0,
            marker: x % 2 == 1,
            color: 0x70FF_C107,
            width: 63,
            points: [x, 2, 500, 0, x + 1, -3, 1000, 8]
                .into_iter()
                .flat_map(i32::to_le_bytes)
                .collect(),
        }
    }

    fn titles(notes: &NotesFolder) -> Vec<String> {
        let mut titles: Vec<String> = notes
            .pen_notes()
            .notes
            .into_iter()
            .map(|n| n.title)
            .collect();
        titles.sort();
        titles
    }

    /// The first numbers of the strokes tell them apart.
    fn firsts(note: &PenNote) -> Vec<i32> {
        note.strokes()
            .iter()
            .map(|s| unpack(&s.points)[0].x)
            .collect()
    }

    #[test]
    fn writing_is_there_after_opening_again() {
        let (_dir, notes) = folder();
        let note = notes
            .create_pen_note(String::new(), "Skizze".into())
            .unwrap();
        let first = note.write(1, 10);
        note.write(2, 20);
        let gone = Replacement {
            id: first.id.clone(),
            strokes: vec![],
        };
        let change = note.replace(first.page.clone(), vec![gone]);
        assert_eq!(change.unwrap().removed, std::slice::from_ref(&first.id));
        assert!(note.is_unsaved());
        assert!(!note.save().unwrap());
        assert!(!note.is_unsaved());

        let again = notes.open_pen_note("Skizze.knowlify".into()).unwrap();
        let mut expected = stroke(2);
        let read = again.strokes();
        expected.id.clone_from(&read[0].id);
        expected.page.clone_from(&first.page);
        expected.at = 20;
        assert_eq!(read, [expected]);
        assert_eq!(titles(&notes), ["Skizze"]);

        let change = note.undo();
        assert_eq!((change.added.len(), change.removed.len()), (1, 0));
        assert_eq!((&change.added[0].id, change.added[0].at), (&first.id, 10));
        assert_eq!(note.redo().removed, [first.id]);
    }

    #[test]
    fn strokes_are_cut_moved_and_copied() {
        let (_dir, notes) = folder();
        let note = notes.create_pen_note(String::new(), "A".into()).unwrap();
        let points = [0, 0, 500, 0, 1000, 0, 500, 80];
        let long = PenStroke {
            page: note.pages()[0].id.clone(),
            points: points.into_iter().flat_map(i32::to_le_bytes).collect(),
            ..stroke(0)
        };
        let id = note.add(long, 1).unwrap().id;
        let page = note.pages()[0].id.clone();
        let whole = note.strokes().remove(0);
        let step = |y| EraserStep {
            from_x: 500.0,
            from_y: y,
            to_x: 500.0,
            to_y: y,
            radius: 100.0,
        };
        assert_eq!(cut_stroke(whole.clone(), step(500.0)), None);
        let strokes = cut_stroke(whole.clone(), step(0.0)).unwrap();
        assert_eq!(strokes.len(), 2);
        let replace = vec![Replacement {
            id: id.clone(),
            strokes,
        }];
        let change = note.replace(page.clone(), replace).unwrap();
        assert_eq!((change.added.len(), &change.removed[..]), (2, &[id][..]));
        assert!(!change.is_big);

        let way = vec![-9.0, -9.0, 450.0, -9.0, 450.0, 9.0, -9.0, 9.0];
        let left = note.items_in(page.clone(), way);
        assert_eq!(left.len(), 1);
        let by = Movement {
            a: 1.0,
            b: 0.0,
            c: 3.0,
            d: 0.0,
            e: 1.0,
            f: 0.0,
        };
        let moved = note.transform(page.clone(), left.clone(), by).unwrap();
        assert_eq!(
            (&moved.items, unpack(&moved.added[0].points)[0].x),
            (&left, 3)
        );
        let copied = note.copy(page.clone(), left.clone()).unwrap();
        let change = note.paste(page.clone(), &copied, by, 9).unwrap();
        assert_eq!((change.items.len(), firsts(&note).pop()), (1, Some(6)));
        note.erase(page, change.items).unwrap();
        assert_eq!(firsts(&note).len(), 2);
        while note.can_undo() {
            note.undo();
        }
        assert!(note.strokes().is_empty());
    }

    #[test]
    fn pages_texts_and_pictures_are_changed() {
        let (_dir, notes) = folder();
        let note = notes.create_pen_note(String::new(), "A".into()).unwrap();
        let first = note.pages().remove(0);
        let size = PageSize {
            width: 100,
            height: 200,
        };
        let mut line = stroke(5);
        line.page.clone_from(&first.id);
        note.add(line, 1).unwrap();
        let pdf = note.insert_pdf(first.id.clone(), b"%PDF-1".to_vec(), vec![size; 2], 1);
        assert!(pdf.unwrap().is_big);
        note.insert_page(first.id.clone(), 2).unwrap();
        let pages = note.pages();
        let numbers: Vec<_> = pages
            .iter()
            .map(|p| p.pictures.first().and_then(|p| p.pdf_page))
            .collect();
        assert_eq!(numbers, [None, None, Some(0), Some(1)]);
        let order = || -> Vec<usize> {
            let now = note.pages();
            let place = |p: &PageInfo| pages.iter().position(|q| q.id == p.id).unwrap();
            now.iter().map(place).collect()
        };
        let third = pages[2].id.clone();
        note.move_page(third.clone(), true).unwrap();
        assert_eq!(order(), [0, 1, 3, 2]);
        assert!(!note.move_page(third.clone(), true).unwrap().is_big);
        for expected in [[0, 1, 2, 3], [0, 2, 1, 3], [2, 0, 1, 3], [2, 0, 1, 3]] {
            note.move_page(third.clone(), false).unwrap();
            assert_eq!(order(), expected);
        }
        note.delete_page(third).unwrap();
        assert_eq!(order(), [0, 1, 3]);
        note.set_paper(vec![first.id.clone()], "dots".into(), 500)
            .unwrap();
        assert_eq!(note.pages()[0].paper, "dots");

        let mut text = PageText {
            id: String::new(),
            x: 1,
            y: 2,
            width: 300,
            size: 40,
            line: Some(84),
            color: 0xFF01_0203_u32 as i32,
            text: "Milch".into(),
        };
        let change = note.put_text(first.id.clone(), text.clone(), 5).unwrap();
        text.id.clone_from(&change.items[0]);
        text.text = "Brot".into();
        note.put_text(first.id.clone(), text.clone(), 6).unwrap();
        assert_eq!(note.pages()[0].texts, std::slice::from_ref(&text));
        // Another device deleted the page while the text was being changed.
        note.insert_page(first.id.clone(), 6).unwrap();
        note.delete_page(first.id.clone()).unwrap();
        text.text = "Salz".into();
        note.put_text(first.id.clone(), text.clone(), 6).unwrap();
        assert_eq!(note.pages()[0].texts, std::slice::from_ref(&text));
        text.text = " ".into();
        note.put_text(first.id.clone(), text, 7).unwrap();
        assert!(note.pages()[0].texts.is_empty());
        let gif = b"GIF89".to_vec();
        note.add_picture(first.id.clone(), 5, 6, size, gif, 8)
            .unwrap();
        assert_eq!(note.pages()[0].pictures[0].height, 200);
        let no_picture = note.add_picture(first.id, 5, 6, size, b"text".to_vec(), 8);
        assert!(no_picture.is_err());
    }

    #[test]
    fn a_new_note_gets_a_free_name() {
        let (_dir, notes) = folder();
        for title in ["A", "A (copy)", "A (copy 2)"] {
            let note = notes.create_pen_note(String::new(), "A".into()).unwrap();
            assert_eq!(note.title(), title);
        }
        assert!(notes
            .create_pen_note(String::new(), "a/../b".into())
            .is_err());
    }

    #[test]
    fn notes_and_folders_are_tidied_up() {
        let (_dir, notes) = folder();
        notes.create_pen_note(String::new(), "A".into()).unwrap();
        notes.create_folder(String::new(), "Schule".into()).unwrap();
        let path = notes.rename_note("A.knowlify".into(), " Mathe ".into());
        let path = notes.move_note(path.unwrap(), "Schule".into()).unwrap();
        assert_eq!(path, "Schule/Mathe.knowlify");
        for bad in ["", "a/b", "../x", "a?"] {
            assert!(notes.rename_note(path.clone(), bad.into()).is_err());
        }
        let folder = notes.rename_folder("Schule".into(), "Uni".into());
        assert_eq!(folder.unwrap(), "Uni");
        assert_eq!(notes.pen_notes().folders, ["Uni"]);

        assert!(notes.delete_folder("Uni".into(), 1000).unwrap());
        assert!(notes.pen_notes().folders.is_empty());
        let bin = notes.deleted_notes().unwrap();
        assert_eq!((bin.len(), &*bin[0].title, bin[0].at), (1, "Mathe", 1000));
        let back = notes.restore_note(bin[0].clone()).unwrap();
        assert_eq!(back, "Uni/Mathe.knowlify");
        notes.delete_note(back, 2000).unwrap();
        notes.empty_bin().unwrap();
        assert!(notes.deleted_notes().unwrap().is_empty());
    }

    #[test]
    fn two_devices_writing_in_one_file_keep_all_strokes() {
        let (_dir, notes) = folder();
        let here = notes.create_pen_note(String::new(), "A".into()).unwrap();
        let there = notes.open_pen_note("A.knowlify".into()).unwrap();
        here.write(1, 1);
        there.write(2, 2);
        assert!(!there.save().unwrap());
        assert!(here.save().unwrap(), "the other stroke must be shown");
        assert_eq!(firsts(&here), [1, 2]);
        let read = notes.open_pen_note("A.knowlify".into()).unwrap();
        assert_eq!(firsts(&read), [1, 2]);
        assert_eq!(titles(&notes), ["A"]);
    }

    #[test]
    fn an_open_note_takes_in_what_another_device_wrote() {
        let (dir, notes) = folder();
        let here = notes.create_pen_note(String::new(), "A".into()).unwrap();
        let there = notes.open_pen_note("A.knowlify".into()).unwrap();
        assert!(!here.take_in().unwrap());
        there.write(1, 1);
        there.save().unwrap();
        assert!(here.take_in().unwrap());
        assert!(!here.is_unsaved(), "the file has everything");
        here.write(2, 2);
        there.write(3, 3);
        there.save().unwrap();
        assert!(here.take_in().unwrap());
        assert_eq!(firsts(&here), [1, 2, 3]);
        assert!(here.is_unsaved());
        assert!(!here.save().unwrap());
        assert!(!here.is_unsaved());
        // An old state of the file, for example from a backup: what is missing there is written again.
        let file = dir.path().join("Documents/Knowlify/A.knowlify");
        let all = fs::read(&file).unwrap();
        fs::write(&file, there.to_file()).unwrap();
        assert!(here.take_in().unwrap());
        assert!(here.is_unsaved());
        here.save().unwrap();
        assert_eq!(fs::read(&file).unwrap(), all);
        // What is no longer this note is left to saving.
        fs::write(&file, "something else").unwrap();
        assert!(!here.take_in().unwrap());
        fs::remove_file(&file).unwrap();
        assert!(!here.take_in().unwrap());
    }

    #[test]
    fn a_file_that_became_something_else_is_left_alone() {
        let (dir, notes) = folder();
        let note = notes.create_pen_note(String::new(), "A".into()).unwrap();
        let file = dir.path().join("Documents/Knowlify/A.knowlify");
        fs::write(&file, "something else").unwrap();
        note.write(1, 1);
        note.save().unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"something else");
        assert_eq!(note.title(), "A (copy)");
        note.write(2, 2);
        note.save().unwrap();
        let read = notes.open_pen_note("A (copy).knowlify".into()).unwrap();
        assert_eq!(firsts(&read), [1, 2]);
    }

    #[test]
    fn a_deleted_file_is_made_again_when_something_is_written() {
        let (dir, notes) = folder();
        let note = notes.create_pen_note(String::new(), "A".into()).unwrap();
        fs::remove_file(dir.path().join("Documents/Knowlify/A.knowlify")).unwrap();
        note.save().unwrap();
        assert!(titles(&notes).is_empty(), "nothing was written");
        note.write(1, 1);
        note.save().unwrap();
        assert_eq!(titles(&notes), ["A"]);
        dir.close().unwrap();
        note.write(2, 2);
        assert!(note.save().is_err());
        assert!(note.is_unsaved());
        assert_eq!(firsts(&note), [1, 2]);
    }

    #[test]
    fn an_imported_note_shows_pages_texts_and_pictures() {
        use knowlify_core::ink::{media_name, Background, NewPage, Picture, TextBox};
        use std::collections::BTreeMap;

        let (dir, notes) = folder();
        let file: Arc<[u8]> = b"%PDF-"[..].into();
        let name = media_name(&file).unwrap();
        let mut pdf = Picture::new([0, 0], [21_000, 29_700], name.clone());
        pdf.page = Some(2);
        let text = TextBox::new([1, 2], 3, 4, [1, 2, 3, 255], "Hallo".into());
        let page = |items| NewPage {
            width: 21_000,
            height: Some(29_700),
            background: Background::blank(),
            items,
        };
        let made = Notebook::from_pages(
            vec![page(vec![Body::Text(text)]), page(vec![Body::Picture(pdf)])],
            BTreeMap::from([(name.clone(), file)]),
            1,
        );
        let path = dir.path().join("Documents/Knowlify/A.knowlify");
        fs::write(path, made.unwrap().to_bytes().unwrap()).unwrap();

        let note = notes.open_pen_note("A.knowlify".into()).unwrap();
        let pages = note.pages();
        assert_eq!(pages[0].texts[0].text, "Hallo");
        assert_eq!(pages[0].texts[0].color, 0xFF01_0203_u32 as i32);
        assert_eq!(pages[1].pictures[0].pdf_page, Some(2));
        assert_eq!(note.media(name).as_deref(), Some(&b"%PDF-"[..]));
        let on_second = note.write(1, 5);
        assert_eq!(on_second.page, pages[1].id);
        assert_eq!(note.undo().removed, [on_second.id]);
        assert_eq!(note.pages(), pages);
    }
}
