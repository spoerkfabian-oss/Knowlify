//! Pen notes: pages with handwriting, kept in one `.knowlify` file each.
//!
//! The file is a ZIP archive: `note.json`, one `pages/<id>.json` per page, and later pictures and
//! PDFs under `media/`. Everything this version does not know is kept and written back.

mod edit;
mod file;
mod model;
mod notebook;
mod select;
mod shape;

pub use edit::{Place, Rubber, Transform};
pub use file::MAX_FILE_MEGABYTES;
pub use file::{media_name, typed_text, InkError, Media};
pub use model::{
    Background, Body, Id, Item, Nib, Page, Picture, Point, Stroke, TextBox, Tool, A4_WIDTH,
};
pub use notebook::{Changed, NewPage, Notebook};
pub use select::Clip;
pub use shape::clean_shape;

#[cfg(test)]
mod tests;
