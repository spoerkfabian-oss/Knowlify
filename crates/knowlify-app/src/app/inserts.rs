//! Puts pictures and PDFs into the shown pen note.

use std::collections::HashSet;

use knowlify_core::ink::{Body, Picture};

use super::*;
use crate::insert::{self, Found, Insert, Source};
use crate::pen_case::Held;

/// Part of the page's width that a new picture takes, as on the tablet.
const PART: f32 = 0.6;
/// Several pictures are put this far beside each other, in 1/100 mm.
const STEP: i32 = 700;

/// Something is being read for a note.
pub(super) struct Inserting {
    target: Target,
    pub(super) found: mpsc::Receiver<Found>,
    /// The user knows that it would be missing if the window closes now.
    is_told: bool,
}

/// Where it goes.
#[derive(Clone)]
struct Target {
    note: NotePath,
    page: Id,
    /// The middle of a picture, in 1/100 mm.
    middle: [i32; 2],
}

impl App {
    /// Reads something to put it into the shown note, with its middle there.
    pub(super) fn insert(&mut self, source: Source, page: Id, middle: [i32; 2]) {
        let Some(note) = self.pen.clone() else {
            return;
        };
        let target = Target { note, page, middle };
        let found = insert::start(source, self.ctx.clone());
        self.inserting.push(Inserting {
            target,
            found,
            is_told: false,
        });
    }

    /// What is being read goes to the note's new place.
    pub(super) fn inserts_follow(&mut self, new_path: impl Fn(&NotePath) -> Option<NotePath>) {
        for inserting in &mut self.inserting {
            if let Some(to) = new_path(&inserting.target.note) {
                inserting.target.note = to;
            }
        }
    }

    /// Whether leaving has to wait, because something is still being read and the user was not told yet.
    /// Asked again, it does not wait: reading may hang.
    pub(super) fn holds_inserts(&mut self) -> bool {
        let is_new = self.inserting.iter().any(|inserting| !inserting.is_told);
        for inserting in &mut self.inserting {
            inserting.is_told = true;
        }
        is_new
    }

    /// Puts in what was read since the last frame.
    pub(super) fn take_inserts(&mut self, now: f64) {
        if self.drawing.is_some() {
            return; // It would be lost. The frame that ends it asks again.
        }
        let mut ready = Vec::new();
        self.inserting
            .retain(|inserting| match inserting.found.try_recv() {
                Err(TryRecvError::Empty) => true,
                answer => {
                    let found = answer.unwrap_or_else(|_| Found {
                        problems: vec!["Reading it stopped. Please try again.".to_owned()],
                        ..Found::default()
                    });
                    ready.push((inserting.target.clone(), found));
                    false
                }
            });
        for (target, found) in ready {
            self.put_in(target, found, now);
        }
    }

    fn put_in(&mut self, target: Target, found: Found, now: f64) {
        let Found {
            inserts,
            mut problems,
        } = found;
        let is_shown = self.pen.as_ref() == Some(&target.note);
        match self.pens.get_mut(&target.note) {
            None if inserts.is_empty() => {}
            None => problems.push("the note was closed meanwhile".to_owned()),
            Some(open) => {
                // Neither may point to what is changed now.
                if is_shown {
                    self.drawing = None;
                }
                open.end_typing();
                let done = put_all(&mut open.note, &target, inserts, &mut problems);
                if done.is_changed {
                    open.edited(now);
                }
                if is_shown && done.pictures.is_some() {
                    // Moving and scaling comes next.
                    let mut case = self.pen_case;
                    case.held = Held::Lasso;
                    self.pick_pen(case, now);
                    self.choice = done.pictures;
                }
                if is_shown && done.page.is_some() {
                    self.wanted_page.set(done.page);
                }
            }
        }
        if !problems.is_empty() {
            let problems: Vec<_> = problems.into_iter().map(tr).collect();
            self.notice = Some(format!("Not inserted: {}", problems.join("; ")));
        }
    }
}

/// What was put into a note.
#[derive(Default)]
struct Done {
    is_changed: bool,
    /// The new pictures.
    pictures: Option<Choice>,
    /// The first new page.
    page: Option<Id>,
}

fn put_all(
    note: &mut Notebook,
    target: &Target,
    mut inserts: Vec<Insert>,
    problems: &mut Vec<String>,
) -> Done {
    let mut done = Done::default();
    let mut page = target.page.clone();
    let time = pens::milliseconds();
    let mut count = 0;
    // Pictures first: a PDF may take the place of their empty page.
    inserts.sort_by_key(|insert| matches!(insert, Insert::Pdf(..)));
    for insert in inserts {
        let result = match insert {
            Insert::Picture(media, size) => {
                let result =
                    put_picture(note, &target.page, target.middle, count * STEP, media, size);
                count += 1;
                result.map(|id| {
                    let choice = done.pictures.get_or_insert_with(|| Choice {
                        page: target.page.clone(),
                        ids: Vec::new(),
                    });
                    choice.ids.extend(id);
                })
            }
            Insert::Pdf(media, sizes) => {
                let is_first = !done.is_changed;
                let pages = |note: &Notebook| -> Vec<Id> {
                    note.pages().iter().map(|p| p.id.clone()).collect()
                };
                let before: HashSet<Id> = pages(note).into_iter().collect();
                let result = note.insert_pdf(&page, media, &sizes, is_first, time);
                result.map(|_| {
                    let new = pages(note).into_iter().filter(|id| !before.contains(id));
                    let new: Vec<Id> = new.collect();
                    if done.page.is_none() {
                        done.page = new.first().cloned();
                    }
                    // The next PDF comes behind this one.
                    page = new.last().unwrap_or(&page).clone();
                })
            }
        };
        match result {
            Ok(()) => done.is_changed = true,
            Err(e) => problems.push(e.to_string()),
        }
    }
    done
}

/// Puts a picture on `page`; returns its name.
fn put_picture(
    note: &mut Notebook,
    page: &Id,
    [x, y]: [i32; 2],
    shift: i32,
    media: Media,
    size: [u32; 2],
) -> Result<Option<Id>, InkError> {
    let pages = note.pages();
    let room = pages.iter().find(|p| p.id == *page);
    let (width, height) = room.map_or((A4_WIDTH, None), |p| (p.width, p.height));
    let [pixels_x, pixels_y] = size.map(|s| s.max(1) as f32);
    let scale = width as f32 * PART / pixels_x;
    // All of it fits on the page.
    let scale = height.map_or(scale, |h| scale.min(h as f32 / pixels_y));
    let size = [pixels_x, pixels_y].map(|s| (s * scale).round().max(1.0) as u32);
    let inside = |middle: i32, size: u32, room: Option<u32>| {
        let most = room.map_or(i32::MAX, |room| room.saturating_sub(size) as i32);
        (middle - size as i32 / 2)
            .saturating_add(shift)
            .min(most)
            .max(0)
    };
    let place = [inside(x, size[0], Some(width)), inside(y, size[1], height)];
    let before: HashSet<Id> = ids(note, page).collect();
    let name = note.add_media(media)?;
    let body = Body::Picture(Picture::new(place, size, name));
    note.change(page, Vec::new(), vec![body], pens::milliseconds())?;
    let new = ids(note, page).find(|id| !before.contains(id));
    Ok(new)
}

fn ids<'a>(note: &'a Notebook, page: &'a Id) -> impl Iterator<Item = Id> + 'a {
    let page = note.pages().into_iter().find(|p| p.id == *page);
    page.into_iter()
        .flat_map(|p| p.items())
        .map(|i| i.id.clone())
}
