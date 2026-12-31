//! Spreads the text of the whole note over its pages, as Samsung Notes does.
//!
//! The place of a line is not in the file. It follows from the heights of the lines before it, and
//! people place text beside their handwriting with empty lines, so these must count.

use super::page::{self, missing};
use super::picture::Placed;
use super::typed::{Typed, MARGIN, OBJECT, TEXT_WIDTH};
use super::{lose, Losses, Lost};

/// Average width of a letter, as a part of the text size. Only to guess where long lines break.
pub(super) const LETTER: f64 = 0.5;

/// A run of lines without a gap.
struct Run {
    page: usize,
    top: f64,
    spacing: f64,
    text: String,
}

struct Flow<'a> {
    pages: &'a [page::Read],
    page: usize,
    y: f64,
    runs: Vec<Run>,
    /// The next line can go on in the last run.
    joined: bool,
}

/// Puts `body` on the pages, below everything else. A picture between the words has its own place;
/// the text after it goes on below it.
pub(super) fn put_body(
    pages: &mut [page::Read],
    body: &Typed,
    lost: &mut Losses,
    load: &mut dyn FnMut(u32) -> Option<String>,
) {
    lose(lost, Lost::Other, body.unread);
    for kind in body.lost_in_tables() {
        lose(lost, missing(kind), 1);
    }
    let mut pictures: Vec<(usize, Placed)> = Vec::new();
    let mut objects = body.others();
    let mut flow = Flow {
        pages,
        page: 0,
        y: 0.0,
        runs: Vec::new(),
        joined: false,
    };
    flow.y = MARGIN.1 * flow.unit();
    let lines = body.lines();
    // A line with a table is several.
    let lines = lines.iter().enumerate();
    for (i, line) in lines.flat_map(|(i, l)| l.split('\n').map(move |l| (i, l))) {
        for (piece, text) in line.split(OBJECT).enumerate() {
            // An entry can be missing; the text goes on all the same.
            if let Some(object) = (piece > 0).then(|| objects.next()).flatten() {
                match &object.picture {
                    Some(picture) => {
                        let page = picture.page.unwrap_or(0) as usize;
                        if page < flow.pages.len() {
                            flow.go_to(page, picture.place[3]);
                            pictures.push((page, picture.clone()));
                        } else {
                            lose(lost, Lost::Pictures, 1);
                        }
                    }
                    None => lose(lost, missing(object.kind), 1),
                }
            }
            // Around a picture there is no line of its own.
            let whole = !line.contains(OBJECT);
            if whole || !text.trim().is_empty() {
                flow.line(text, f64::from(body.size), body.spacing(i));
            }
        }
    }
    // Such as an entry without its sign in the text.
    for object in objects {
        lose(lost, missing(object.kind), 1);
    }
    let runs = flow.runs;
    for (page, picture) in pictures {
        pages[page].place(picture, Lost::Pictures, lost, load);
    }
    for run in runs.into_iter().rev() {
        let Some(page) = pages.get_mut(run.page) else {
            return; // a note without pages
        };
        let width = f64::from(page.width);
        let place = [0.0, run.top, width];
        if let Some(item) = body.in_box(&run.text, place, page.width, run.spacing) {
            page.items.insert(0, item);
        }
    }
}

impl Flow<'_> {
    /// One unit of text sizes and margins on the current page.
    fn unit(&self) -> f64 {
        let width = self.pages.get(self.page).map_or(0, |p| p.width);
        f64::from(width) / TEXT_WIDTH
    }

    fn go_to(&mut self, page: usize, y: f64) {
        (self.page, self.y) = (page, if y.is_finite() { y } else { 0.0 });
        self.joined = false;
    }

    fn line(&mut self, text: &str, size: f64, spacing: f64) {
        let unit = self.unit();
        let room = (TEXT_WIDTH - 2.0 * MARGIN.0) / (size * LETTER);
        let rows = (text.chars().count() as f64 / room).ceil().max(1.0);
        let row = size * spacing * unit;
        self.make_room(row);
        let blank = text.trim().is_empty();
        if !blank {
            match self
                .runs
                .last_mut()
                .filter(|r| self.joined && r.spacing == spacing)
            {
                Some(run) => {
                    run.text.push('\n');
                    run.text.push_str(text);
                }
                None => self.runs.push(Run {
                    page: self.page,
                    // The box adds the margin itself.
                    top: self.y - MARGIN.1 * unit,
                    spacing,
                    text: text.to_owned(),
                }),
            }
        }
        self.joined = !blank;
        self.y += rows * row;
    }

    /// Goes on below pictures that push text away, and on the next page at the end of one.
    fn make_room(&mut self, row: f64) {
        while let Some(page) = self.pages.get(self.page) {
            let (top, bottom) = (self.y, self.y + row);
            let in_the_way = page.walls.iter().filter(|w| w[0] < bottom && w[1] > top);
            let below = in_the_way.map(|w| w[1]).fold(top, f64::max);
            if below > top {
                self.go_to(self.page, below);
            } else if bottom > f64::from(page.height) && self.page + 1 < self.pages.len() {
                self.go_to(self.page + 1, 0.0);
            } else {
                return;
            }
        }
    }
}
