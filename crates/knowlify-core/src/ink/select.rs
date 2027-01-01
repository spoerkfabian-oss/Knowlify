//! Choosing things on a page and changing them together. Every change is one undo step.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use super::edit::{is_in_loop, points_in_loop, Place, Transform};
use super::file::{InkError, Media};
use super::model::{Body, Extra, Id, Item, Page};
use super::notebook::{Changed, Notebook};

/// Things copied from a page, with the pictures they need. Independent of the note they came from.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    bodies: Vec<Body>,
    media: BTreeMap<String, Arc<[u8]>>,
}

/// Whether the loop along `way` takes `item`. The page of a PDF is paper, so it is never taken.
fn is_taken(item: &Item, way: &[Place]) -> bool {
    match &item.body {
        Body::Stroke(stroke) => is_in_loop(stroke, way),
        // Its height depends on the font; the first letters tell enough.
        Body::Text(text) => {
            let half = text.size as f32 / 2.0;
            let start = [text.x as f32 + half, text.y as f32 + half];
            points_in_loop(way, [start]) == 1
        }
        Body::Picture(p) if p.page.is_none() => {
            let middle = [
                p.x as f32 + p.width as f32 / 2.0,
                p.y as f32 + p.height as f32 / 2.0,
            ];
            points_in_loop(way, [middle]) == 1
        }
        Body::Picture(_) | Body::Erased(_) | Body::Unknown(_) => false,
    }
}

impl Page {
    /// The page as it looks while the items `ids` are moved by `by`.
    pub fn with_moved(&self, ids: &[Id], by: &Transform) -> Page {
        let ids: HashSet<&Id> = ids.iter().collect();
        let mut page = self.clone();
        for item in page.items.iter_mut().filter(|i| ids.contains(&i.id)) {
            item.body = by.apply(&item.body);
        }
        page
    }
}

impl Notebook {
    fn chosen<'a>(&'a self, page: &Id, ids: &[Id]) -> impl Iterator<Item = &'a Item> {
        let ids: HashSet<Id> = ids.iter().cloned().collect();
        let page = self.pages().into_iter().find(|p| p.id == *page);
        let items = page.into_iter().flat_map(|p| p.items());
        items.filter(move |i| ids.contains(&i.id))
    }

    /// What on `page` a loop drawn along `way` takes: strokes with half of their points in it, pictures
    /// with their middle, and texts with their beginning.
    pub fn items_in(&self, page: &Id, way: &[Place]) -> Vec<Id> {
        let page = self.pages().into_iter().find(|p| p.id == *page);
        let items = page.into_iter().flat_map(|p| p.items());
        let hits = items.filter(|i| is_taken(i, way));
        hits.map(|i| i.id.clone()).collect()
    }

    fn edit(
        &mut self,
        page: &Id,
        ids: &[Id],
        new: impl Fn(&Body) -> Vec<Body>,
    ) -> Result<Option<Changed>, InkError> {
        let items = self.chosen(page, ids);
        let changed = items.filter_map(|i| {
            let bodies = new(&i.body);
            // What stays as it is must not count as newer than a change on another device.
            (bodies != std::slice::from_ref(&i.body)).then(|| (i.id.clone(), bodies))
        });
        let replace = changed.collect();
        self.change(page, replace, Vec::new(), 0)
    }

    /// Moves, turns and scales items.
    pub fn transform(
        &mut self,
        page: &Id,
        ids: &[Id],
        by: &Transform,
    ) -> Result<Option<Changed>, InkError> {
        self.edit(page, ids, |body| vec![by.apply(body)])
    }

    /// Gives strokes and texts another colour. How see-through they are stays.
    pub fn recolor(
        &mut self,
        page: &Id,
        ids: &[Id],
        [r, g, b]: [u8; 3],
    ) -> Result<Option<Changed>, InkError> {
        self.edit(page, ids, |body| {
            let mut new = body.clone();
            match &mut new {
                Body::Stroke(stroke) => {
                    let stroke = Arc::make_mut(stroke);
                    stroke.color = [r, g, b, stroke.color[3]];
                }
                Body::Text(text) => text.color = [r, g, b, text.color[3]],
                Body::Picture(_) | Body::Erased(_) | Body::Unknown(_) => {}
            }
            vec![new]
        })
    }

    /// Erases items.
    pub fn erase(&mut self, page: &Id, ids: &[Id]) -> Result<Option<Changed>, InkError> {
        self.edit(page, ids, |_| Vec::new())
    }

    /// Copies items.
    pub fn copy(&self, page: &Id, ids: &[Id]) -> Clip {
        let bodies: Vec<Body> = self.chosen(page, ids).map(|i| i.body.clone()).collect();
        let names = bodies.iter().filter_map(|body| match body {
            Body::Picture(picture) => Some(picture.media.clone()),
            _ => None,
        });
        let media = names.filter_map(|n| Some((n.clone(), self.media(&n)?.clone())));
        let media = media.collect();
        Clip { bodies, media }
    }

    /// Puts copied things on top of `page`, moved by `by`. `now` is in milliseconds since 1970.
    pub fn paste(
        &mut self,
        page: &Id,
        clip: &Clip,
        by: &Transform,
        now: i64,
    ) -> Result<Option<Changed>, InkError> {
        for (name, data) in &clip.media {
            let (name, data) = (name.clone(), data.clone());
            self.add_media(Media { name, data })?;
        }
        let bodies = clip.bodies.iter().map(|b| by.apply(b)).collect();
        self.change(page, Vec::new(), bodies, now)
    }
}

/// The empty content of something erased.
pub(super) fn erased() -> Body {
    Body::Erased(Extra::new())
}

#[cfg(test)]
mod tests {
    use super::super::{Picture, Point, Stroke, TextBox, Tool};
    use super::*;

    /// A note with a stroke, a text, a picture and a PDF page, all near 1000/1000.
    fn note() -> (Notebook, Id, Vec<Id>) {
        let mut n = Notebook::new().unwrap();
        let page = n.pages()[0].id.clone();
        let points = [1000, 1100].map(|x| Point {
            x,
            y: 1000,
            pressure: 500,
            time: x,
        });
        let stroke = Stroke::new(Tool::Marker, [1, 2, 3, 112], 60, points.to_vec());
        let name = n.add_media(Media::new(b"GIF8".to_vec()).unwrap()).unwrap();
        let picture = Picture::new([900, 900], [200, 200], name.clone());
        let mut pdf = Picture::new([0, 0], [2000, 2000], name);
        pdf.page = Some(0);
        let text = TextBox::new([1000, 1000], 5000, 100, [9, 9, 9, 255], "Hallo".into());
        let bodies = vec![
            Body::Picture(pdf),
            Body::Stroke(Arc::new(stroke)),
            Body::Text(text),
            Body::Picture(picture),
        ];
        n.change(&page, vec![], bodies, 1).unwrap();
        let ids = n.pages()[0].items().map(|i| i.id.clone()).collect();
        (n, page, ids)
    }

    const AROUND: [Place; 4] = [
        [800.0, 800.0],
        [1200.0, 800.0],
        [1200.0, 1200.0],
        [800.0, 1200.0],
    ];

    fn bodies(n: &Notebook) -> Vec<Body> {
        n.pages()[0].items().map(|i| i.body.clone()).collect()
    }

    #[test]
    fn a_loop_takes_everything_but_pdf_pages() {
        let (mut n, page, ids) = note();
        assert_eq!(n.items_in(&page, &AROUND), ids[1..]);
        assert!(n.items_in(&page, &AROUND[..2]).is_empty());
        n.erase(&page, &ids[1..3]).unwrap();
        assert_eq!(n.items_in(&page, &AROUND), ids[3..]);
        n.undo();
        assert_eq!(n.items_in(&page, &AROUND), ids[1..]);
    }

    #[test]
    fn everything_is_changed_together() {
        let (mut n, page, ids) = note();
        let before = bodies(&n);
        assert_eq!(n.recolor(&page, &ids[3..], [7, 8, 9]).unwrap(), None);
        n.recolor(&page, &ids, [7, 8, 9]).unwrap();
        let revisions: Vec<_> = n.pages()[0].items().map(|i| i.rev).collect();
        assert_eq!(revisions, [1, 2, 2, 1], "pictures have no colour");
        let by = Transform([2.0, 0.0, 10.0, 0.0, 2.0, 20.0]);
        let preview = n.pages()[0].with_moved(&ids[1..], &by);
        n.transform(&page, &ids[1..], &by).unwrap();
        let shown: Vec<Body> = preview.items().map(|i| i.body.clone()).collect();
        assert_eq!(
            shown,
            bodies(&n),
            "what is shown while moving is what comes out"
        );
        let now = bodies(&n);
        let (Body::Stroke(s), Body::Text(t), Body::Picture(p)) = (&now[1], &now[2], &now[3]) else {
            panic!("{now:?}");
        };
        assert_eq!(
            (s.color, s.width, s.points[0].x),
            ([7, 8, 9, 112], 120, 2010)
        );
        assert_eq!((t.color, t.size, t.width), ([7, 8, 9, 255], 200, 10_000));
        assert_eq!((t.x, t.y), (2010, 2020));
        assert_eq!((p.x, p.y, p.width, p.height), (1810, 1820, 400, 400));
        assert_eq!(now[0], before[0]);
        n.undo();
        n.undo();
        assert_eq!(bodies(&n), before);
    }

    #[test]
    fn a_picture_is_turned_around_its_middle() {
        let (mut n, page, ids) = note();
        // A quarter turn around the page's corner.
        let by = Transform([0.0, -1.0, 0.0, 1.0, 0.0, 0.0]);
        n.transform(&page, &ids[3..], &by).unwrap();
        let Body::Picture(p) = &bodies(&n)[3] else {
            panic!("no picture");
        };
        assert_eq!((p.x, p.y, p.width, p.angle), (-1100, 900, 200, 9000));
    }

    #[test]
    fn copies_bring_their_pictures_into_another_note() {
        let (n, page, ids) = note();
        let clip = n.copy(&page, &ids[2..]);
        let mut other = Notebook::new().unwrap();
        let there = other.pages()[0].id.clone();
        let by = Transform([1.0, 0.0, 5.0, 0.0, 1.0, 0.0]);
        other.paste(&there, &clip, &by, 3).unwrap();
        let Body::Picture(p) = &bodies(&other)[1] else {
            panic!("no picture");
        };
        assert_eq!(p.x, 905);
        assert!(other.media(&p.media).is_some());
        assert_eq!(
            other.paste(&there, &n.copy(&page, &[]), &by, 3).unwrap(),
            None
        );
    }
}
