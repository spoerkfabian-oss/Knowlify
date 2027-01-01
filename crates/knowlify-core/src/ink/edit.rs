//! Geometry for changing what was written: cutting strokes, finding those in a loop, moving them.

use std::sync::Arc;

use super::model::{Body, Point, Stroke};

/// A place on the page in 1/100 mm.
pub type Place = [f32; 2];

/// Shorter rests of a cut stroke are only crumbs, in 1/100 mm.
const CRUMB: f32 = 15.0;
/// How often the edge of the eraser is narrowed down; exact to far below 1/100 mm.
const NARROW: u32 = 12;
/// Most checks between two points, for absurdly long lines.
const MAX_CHECKS: f32 = 10_000.0;

fn place(p: &Point) -> Place {
    [p.x as f32, p.y as f32]
}

fn distance(a: Place, b: Place) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The eraser's way from one place to the next. It takes ink whose edge is closer than `radius` to it.
#[derive(Debug, Clone, Copy)]
pub struct Rubber {
    /// Where the way begins.
    pub from: Place,
    /// Where it ends.
    pub to: Place,
    /// Half the eraser's width.
    pub radius: f32,
}

impl Rubber {
    fn touches(&self, p: Place) -> bool {
        let [dx, dy] = [self.to[0] - self.from[0], self.to[1] - self.from[1]];
        let long = dx * dx + dy * dy;
        let part = if long > 0.0 {
            (((p[0] - self.from[0]) * dx + (p[1] - self.from[1]) * dy) / long).clamp(0.0, 1.0)
        } else {
            0.0
        };
        distance(p, [self.from[0] + part * dx, self.from[1] + part * dy]) <= self.radius
    }

    /// Whether the line from `a` to `b` could be touched at all.
    fn is_near(&self, a: Place, b: Place) -> bool {
        (0..2).all(|i| {
            a[i].min(b[i]) - self.radius <= self.from[i].max(self.to[i])
                && a[i].max(b[i]) + self.radius >= self.from[i].min(self.to[i])
        })
    }

    /// What is left of `stroke`, in pieces; `None` if it is not touched.
    pub fn cut(&self, stroke: &Stroke) -> Option<Vec<Stroke>> {
        // The ends of the pieces are drawn half a width longer, so the gap is as wide as the eraser.
        let radius = self.radius + stroke.width as f32 / 2.0;
        Rubber { radius, ..*self }.cut_middle(stroke)
    }

    /// The same for the line in the middle of the stroke.
    fn cut_middle(&self, stroke: &Stroke) -> Option<Vec<Stroke>> {
        let first = stroke.points.first()?;
        let mut touched = self.touches(place(first));
        if stroke.points.len() == 1 {
            return touched.then(Vec::new);
        }
        let mut pieces = Vec::new();
        let mut piece = if touched { Vec::new() } else { vec![*first] };
        for pair in stroke.points.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            if self.is_near(place(a), place(b)) {
                self.cut_line(a, b, &mut piece, &mut pieces, &mut touched);
            }
            if !self.touches(place(b)) {
                piece.push(*b);
            }
        }
        if !touched {
            return None;
        }
        pieces.push(piece);
        let strokes = pieces.into_iter().filter(|p| length(p) >= CRUMB);
        Some(strokes.map(|points| stroke.with_points(points)).collect())
    }

    /// Cuts the line from `a` to `b`, whose end is not in `piece` yet.
    fn cut_line(
        &self,
        a: &Point,
        b: &Point,
        piece: &mut Vec<Point>,
        pieces: &mut Vec<Vec<Point>>,
        touched: &mut bool,
    ) {
        let steps = distance(place(a), place(b)) / (self.radius / 2.0).max(1.0);
        let steps = steps.ceil().clamp(1.0, MAX_CHECKS) as u32;
        let hit = |part: f32| self.touches(place(&between(a, b, part)));
        let (mut last, mut was_hit) = (0.0, hit(0.0));
        for step in 1..=steps {
            let part = step as f32 / steps as f32;
            let is_hit = hit(part);
            if is_hit != was_hit {
                *touched = true;
                let (mut kept, mut gone) = if is_hit { (last, part) } else { (part, last) };
                for _ in 0..NARROW {
                    let middle = (kept + gone) / 2.0;
                    if hit(middle) {
                        gone = middle;
                    } else {
                        kept = middle;
                    }
                }
                piece.push(between(a, b, kept));
                if is_hit {
                    pieces.push(std::mem::take(piece));
                }
            }
            (last, was_hit) = (part, is_hit);
        }
    }
}

/// The point at `part` (0 to 1) of the line from `a` to `b`.
fn between(a: &Point, b: &Point, part: f32) -> Point {
    let mix = |a: i32, b: i32| {
        let mixed = f64::from(a) + (f64::from(b) - f64::from(a)) * f64::from(part);
        mixed.round() as i32
    };
    Point {
        x: mix(a.x, b.x),
        y: mix(a.y, b.y),
        pressure: mix(a.pressure, b.pressure),
        time: mix(a.time, b.time),
    }
}

fn length(points: &[Point]) -> f32 {
    let lines = points.windows(2);
    lines.map(|p| distance(place(&p[0]), place(&p[1]))).sum()
}

/// How many of the `points` lie in the closed loop along `way`.
pub(super) fn points_in_loop(way: &[Place], points: impl IntoIterator<Item = Place>) -> usize {
    // Most things are far away: this saves going along the whole loop for each of their points.
    let reach = |i: usize| {
        let all = way.iter().map(move |p| p[i]);
        let least = all.clone().fold(f32::MAX, f32::min);
        (least, all.fold(f32::MIN, f32::max))
    };
    let (across, down) = (reach(0), reach(1));
    let inside = |[x, y]: &Place| {
        if *x < across.0 || *x > across.1 || *y < down.0 || *y > down.1 {
            return false;
        }
        let ends = way.iter().skip(1).chain(way.first());
        let crossed = way.iter().zip(ends).filter(|([ax, ay], [bx, by])| {
            (*ay > *y) != (*by > *y) && *x < (bx - ax) * (y - ay) / (by - ay) + ax
        });
        crossed.count() % 2 == 1
    };
    points.into_iter().filter(inside).count()
}

/// Whether at least half of the stroke's points lie in the closed loop along `way`.
pub(super) fn is_in_loop(stroke: &Stroke, way: &[Place]) -> bool {
    let count = points_in_loop(way, stroke.points.iter().map(place));
    count > 0 && count * 2 >= stroke.points.len()
}

/// Moves, turns and scales: `x' = a·x + b·y + c`, `y' = d·x + e·y + f`, in 1/100 mm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform(pub [f32; 6]);

impl Transform {
    fn point(&self, x: f64, y: f64) -> (f64, f64) {
        let [a, b, c, d, e, f] = self.0.map(f64::from);
        (a * x + b * y + c, d * x + e * y + f)
    }

    /// Where it takes the place `at`.
    pub fn place(&self, [x, y]: Place) -> Place {
        let (x, y) = self.point(x.into(), y.into());
        [x as f32, y as f32]
    }

    /// How much bigger things get.
    fn scale(&self) -> f64 {
        let [a, b, _, d, e, _] = self.0.map(f64::from);
        (a * e - b * d).abs().sqrt()
    }

    fn length(&self, length: u32) -> u32 {
        ((f64::from(length) * self.scale()).round() as u32).max(1)
    }

    /// `stroke` in its new place; its width changes with its size.
    pub(super) fn stroke(&self, stroke: &Stroke) -> Stroke {
        let moved = |p: &Point| {
            let (x, y) = self.point(f64::from(p.x), f64::from(p.y));
            Point {
                x: x.round() as i32,
                y: y.round() as i32,
                ..*p
            }
        };
        let mut new = stroke.clone();
        new.points = stroke.points.iter().map(moved).collect();
        new.width = self.length(stroke.width);
        new
    }

    /// `body` in its new place. Text cannot be turned: it only goes along.
    pub(super) fn apply(&self, body: &Body) -> Body {
        match body {
            Body::Stroke(stroke) => Body::Stroke(Arc::new(self.stroke(stroke))),
            Body::Text(text) => {
                let mut new = text.clone();
                let (x, y) = self.point(f64::from(text.x), f64::from(text.y));
                (new.x, new.y) = (x.round() as i32, y.round() as i32);
                new.width = self.length(text.width);
                new.size = self.length(text.size);
                new.line = text.line.map(|line| self.length(line));
                Body::Text(new)
            }
            Body::Picture(picture) => {
                let half = |start: i32, size: u32| f64::from(start) + f64::from(size) / 2.0;
                let middle = (
                    half(picture.x, picture.width),
                    half(picture.y, picture.height),
                );
                let (x, y) = self.point(middle.0, middle.1);
                let mut new = picture.clone();
                new.width = self.length(picture.width);
                new.height = self.length(picture.height);
                new.x = (x - f64::from(new.width) / 2.0).round() as i32;
                new.y = (y - f64::from(new.height) / 2.0).round() as i32;
                let turned = f64::from(self.0[3])
                    .atan2(f64::from(self.0[0]))
                    .to_degrees();
                let turned = (turned * 100.0).round() as i32;
                new.angle = picture.angle.saturating_add(turned).rem_euclid(36_000);
                Body::Picture(new)
            }
            Body::Erased(_) | Body::Unknown(_) => body.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Tool;
    use super::*;

    fn line(points: &[[i32; 2]]) -> Stroke {
        let point = |(i, [x, y]): (usize, &[i32; 2])| Point {
            x: *x,
            y: *y,
            pressure: 500,
            time: i as i32 * 100,
        };
        let points = points.iter().enumerate().map(point).collect();
        Stroke::new(Tool::Pen, [0, 0, 0, 255], 60, points)
    }

    fn rubber(from: Place, to: Place) -> Rubber {
        // With half the width of `line` 100 from the middle of the stroke.
        let radius = 70.0;
        Rubber { from, to, radius }
    }

    #[test]
    fn a_wide_marker_is_cut_at_its_edge() {
        let mut stroke = line(&[[0, 0], [2000, 0]]);
        stroke.width = 600;
        let edge = |y| rubber([1000.0, y], [1000.0, y]).cut(&stroke);
        assert_eq!(edge(371.0), None);
        assert_eq!(ends(&edge(300.0).unwrap()).len(), 2);
        assert_eq!(ends(&edge(0.0).unwrap()), [(0, 629), (1371, 2000)]);
    }

    fn ends(pieces: &[Stroke]) -> Vec<(i32, i32)> {
        let end = |s: &Stroke| (s.points[0].x, s.points[s.points.len() - 1].x);
        pieces.iter().map(end).collect()
    }

    #[test]
    fn the_eraser_takes_out_only_what_it_touches() {
        let stroke = line(&[[0, 0], [1000, 0]]);
        let pieces = rubber([500.0, -300.0], [500.0, 300.0]).cut(&stroke);
        let pieces = pieces.unwrap();
        assert_eq!(ends(&pieces), [(0, 399), (601, 1000)]);
        let second = &pieces[1].points;
        assert_eq!((second[0].time, second[1].time), (0, 40), "time from 0");
        assert_eq!((pieces[1].width, second[0].pressure), (60, 500));
        assert!(rubber([500.0, 101.0], [900.0, 101.0])
            .cut(&stroke)
            .is_none());
    }

    #[test]
    fn beginnings_ends_dots_and_crumbs_go() {
        let stroke = line(&[[0, 0], [300, 0], [600, 0], [1000, 0]]);
        let from_start = rubber([0.0, 0.0], [390.0, 0.0]).cut(&stroke).unwrap();
        assert_eq!(ends(&from_start), [(491, 1000)]);
        let to_end = rubber([1000.0, 0.0], [1000.0, 0.0]).cut(&stroke).unwrap();
        assert_eq!(ends(&to_end), [(0, 899)]);
        let rest = rubber([110.0, 0.0], [890.0, 0.0]).cut(&stroke).unwrap();
        assert!(rest.is_empty(), "10 units are only crumbs: {rest:?}");
        let dot = line(&[[5, 5]]);
        assert_eq!(rubber([0.0, 0.0], [0.0, 0.0]).cut(&dot), Some(vec![]));
        assert_eq!(rubber([500.0, 0.0], [500.0, 0.0]).cut(&dot), None);
    }

    #[test]
    fn a_loop_takes_strokes_that_are_mostly_inside() {
        let way = [[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]];
        assert!(is_in_loop(&line(&[[10, 10], [90, 90], [150, 90]]), &way));
        assert!(!is_in_loop(&line(&[[90, 90], [150, 90], [200, 90]]), &way));
        assert!(!is_in_loop(&line(&[[10, 10]]), &way[..2]));
        assert!(!is_in_loop(&line(&[[10, 10]]), &[]));
    }

    #[test]
    fn strokes_are_moved_turned_and_scaled() {
        let stroke = line(&[[10, 20], [30, 40]]);
        let twice = Transform([2.0, 0.0, 5.0, 0.0, 2.0, -5.0]).stroke(&stroke);
        assert_eq!((twice.points[1].x, twice.points[1].y), (65, 75));
        assert_eq!((twice.width, twice.points[1].time), (120, 100));
        let quarter = Transform([0.0, -1.0, 0.0, 1.0, 0.0, 0.0]).stroke(&stroke);
        assert_eq!((quarter.points[0].x, quarter.points[0].y), (-20, 10));
        assert_eq!(quarter.width, 60);
    }
}
