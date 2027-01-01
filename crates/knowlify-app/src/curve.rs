//! Draws bends between the places a pen reported: a quick hand leaves them far apart.

use egui::{Pos2, Vec2};
use knowlify_core::ink::Point;

/// Distance between two places of a bend, in points on the screen.
const STEP: f32 = 3.0;
/// Most places put into one gap.
const MOST: f32 = 32.0;
/// A bend that is flatter than this looks like a line, in points.
const FLAT: f32 = 0.1;
/// Where the way turns back by more than about 120 degrees, a corner is meant (cosine of the angle). Less
/// than that is also seen in the small loops of a quick hand. Corners of clean shapes have places so close
/// that bending them is not seen.
const CORNER: f32 = -0.5;

/// The way through `points` with more places where it bends. All of `points` stay in it.
pub fn bent(points: &[(Pos2, Point)]) -> Vec<(Pos2, Point)> {
    let Some(&first) = points.first() else {
        return Vec::new();
    };
    let ways: Vec<Vec2> = points.windows(2).map(|p| p[1].0 - p[0].0).collect();
    let mut all = Vec::with_capacity(points.len());
    all.push(first);
    for (i, pair) in points.windows(2).enumerate() {
        let (from, to) = (pair[0], pair[1]);
        let way = ways[i];
        let long = way.length();
        // Where the bend leaves `from` and how it arrives at `to`.
        let straight = way / long.max(f32::EPSILON);
        let eased = |heading: Option<Vec2>, neighbour: Vec2| {
            // A tiny hook beside a long line must not bend all of it.
            let part = (2.0 * neighbour.length() / long.max(f32::EPSILON)).min(1.0);
            heading.map_or(straight, |h| straight + (h - straight) * part)
        };
        let before = i.checked_sub(1).map(|b| ways[b]);
        let leaves = before.map_or(straight, |b| eased(heading(b, way), b));
        let after = ways.get(i + 1);
        let arrives = after.map_or(straight, |a| eased(heading(way, *a), *a));
        let height = ((leaves - straight).length() + (arrives - straight).length()) * long / 8.0;
        let steps = if height < FLAT {
            1.0
        } else {
            (long / STEP).ceil().clamp(1.0, MOST)
        };
        for step in 1..steps as u32 {
            let t = step as f32 / steps;
            let (t2, t3) = (t * t, t * t * t);
            // Hermite's curve.
            let place = from.0
                + way * (3.0 * t2 - 2.0 * t3)
                + leaves * long * (t3 - 2.0 * t2 + t)
                + arrives * long * (t3 - t2);
            let mix = |a: i32, b: i32| (a as f32 + (b as f32 - a as f32) * t).round() as i32;
            let point = Point {
                pressure: mix(from.1.pressure, to.1.pressure),
                ..from.1
            };
            all.push((place, point));
        }
        all.push(to);
    }
    all
}

/// The direction in which the way passes a place between `before` and `after`; `None` at a corner. The
/// nearer neighbour counts more.
fn heading(before: Vec2, after: Vec2) -> Option<Vec2> {
    let (near, far) = (before.length(), after.length());
    if near <= f32::EPSILON || far <= f32::EPSILON {
        return None;
    }
    let (a, b) = (before / near, after / far);
    (a.dot(b) > CORNER).then(|| (a * far + b * near) / (near + far))
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    fn places(way: &[(f32, f32)]) -> Vec<(Pos2, Point)> {
        let point = |i: usize| Point {
            pressure: 100 * i as i32,
            ..Point::default()
        };
        let way = way.iter().enumerate();
        way.map(|(i, (x, y))| (pos2(*x, *y), point(i))).collect()
    }

    #[test]
    fn a_circle_of_few_places_is_round() {
        let on_circle = |i: u8| {
            let angle = f32::from(i) * std::f32::consts::TAU / 10.0;
            (100.0 * angle.cos(), 100.0 * angle.sin())
        };
        let way = places(&(0..=12).map(on_circle).collect::<Vec<_>>());
        let bent = bent(&way);
        assert!(way.iter().all(|p| bent.contains(p)), "nothing is moved");
        // Without bends, the middle of a side would be 4.9 off. The ends know only one neighbour.
        let inner = bent.iter().filter(|(p, _)| {
            let side = |a: usize, b: usize| p.distance(way[a].0).max(p.distance(way[b].0));
            side(0, 1) > 62.0 && side(11, 12) > 62.0
        });
        let off = inner.map(|(p, _)| (p.to_vec2().length() - 100.0).abs());
        assert!(off.fold(0.0, f32::max) < 0.7);
        assert!(bent.windows(2).all(|p| p[0].0.distance(p[1].0) < 4.0));
        assert!(bent.windows(2).all(|p| p[0].1.pressure <= p[1].1.pressure));
    }

    #[test]
    fn lines_and_corners_stay() {
        let zigzag = places(&[(0.0, 0.0), (90.0, 0.0), (0.0, 20.0), (90.0, 40.0)]);
        assert_eq!(bent(&zigzag), zigzag);
        let line = places(&[(0.0, 0.0), (50.0, 50.0), (90.0, 90.0)]);
        assert_eq!(bent(&line), line);
        let hook = bent(&places(&[(0.0, 0.0), (200.0, 0.0), (200.0, 1.0)]));
        assert!(hook.iter().all(|(p, _)| p.y.abs() < 1.1), "no bulge");
        for few in [places(&[]), places(&[(1.0, 1.0)])] {
            assert_eq!(bent(&few), few);
        }
    }
}
