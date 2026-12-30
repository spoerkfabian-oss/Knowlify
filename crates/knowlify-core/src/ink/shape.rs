//! Makes a clean line, circle, ellipse, triangle or rectangle out of one drawn by hand.

use std::f64::consts::{FRAC_PI_2, TAU};

use super::model::Point;

/// Smaller things are letters, in 1/100 mm.
const MIN_SIZE: f64 = 1_000.0;
/// How far a line may stray from the straight way, as a part of its length.
const LINE_STRAY: f64 = 0.05;
/// Largest gap between beginning and end of a closed shape, as a part of its way.
const MAX_GAP: f64 = 0.15;
/// Mean and largest distance from a clean closed shape, as parts of its size.
const MEAN_STRAY: f64 = 0.035;
const MAX_STRAY: f64 = 0.1;
/// Nearly level lines become level, in radians.
const LEVEL: f64 = 0.1;
/// An ellipse at least this round is a circle.
const ROUND: f64 = 0.85;
/// Points looked at on the way.
const SAMPLES: usize = 128;
/// Distance and time between two points of the clean shape: a calm hand. Drawing programs even out
/// strokes by their time, so at a corner the pen waits.
const STEP: f64 = 100.0;
const STEP_TIME: i32 = 10;
const CORNER_STEPS: usize = 5;

/// A place or a way, x and y.
type Spot = [f64; 2];

fn minus(a: Spot, b: Spot) -> Spot {
    [a[0] - b[0], a[1] - b[1]]
}

fn length(a: Spot) -> f64 {
    a[0].hypot(a[1])
}

fn mix(a: Spot, b: Spot, part: f64) -> Spot {
    [a[0] + (b[0] - a[0]) * part, a[1] + (b[1] - a[1]) * part]
}

fn turned([x, y]: Spot, angle: f64) -> Spot {
    let (sin, cos) = angle.sin_cos();
    [x * cos - y * sin, x * sin + y * cos]
}

/// Distance of `p` from the line between `a` and `b`.
fn distance(p: Spot, a: Spot, b: Spot) -> f64 {
    let (way, to) = (minus(b, a), minus(p, a));
    let long = way[0] * way[0] + way[1] * way[1];
    let part = if long > 0.0 {
        ((to[0] * way[0] + to[1] * way[1]) / long).clamp(0.0, 1.0)
    } else {
        0.0
    };
    length(minus(p, mix(a, b, part)))
}

fn way_length(way: &[Spot]) -> f64 {
    way.windows(2).map(|p| length(minus(p[1], p[0]))).sum()
}

/// `count` places along `way`, equally far apart; the last place is left out.
fn sample(way: &[Spot], count: usize) -> Vec<Spot> {
    let step = way_length(way) / count as f64;
    let mut found = Vec::with_capacity(count);
    let mut done = 0.0;
    for pair in way.windows(2) {
        let long = length(minus(pair[1], pair[0]));
        while found.len() < count && found.len() as f64 * step < done + long {
            let part = (found.len() as f64 * step - done) / long;
            found.push(mix(pair[0], pair[1], part));
        }
        done += long;
    }
    found
}

/// The clean shape that `points` seem to mean, along which the pen goes calmly; `None` if they are just
/// writing.
pub fn clean_shape(points: &[Point]) -> Option<Vec<Point>> {
    let way: Vec<Spot> = points
        .iter()
        .map(|p| [f64::from(p.x), f64::from(p.y)])
        .collect();
    let (first, last) = (*way.first()?, *way.last()?);
    let mut pressures: Vec<i32> = points.iter().map(|p| p.pressure).collect();
    pressures.sort_unstable();
    let pressure = pressures[pressures.len() / 2];
    if let Some(end) = straight(&way, first, last) {
        return Some(trace(&end, pressure));
    }
    let long = way_length(&way);
    if length(minus(last, first)) > long * MAX_GAP {
        return None;
    }
    let mut closed = way;
    closed.push(first);
    let ring = sample(&closed, SAMPLES);
    let bounds = |axis: usize| {
        let all = ring.iter().map(|p| p[axis]);
        all.clone().fold(f64::MIN, f64::max) - all.fold(f64::MAX, f64::min)
    };
    let size = bounds(0).hypot(bounds(1));
    if size < MIN_SIZE {
        return None;
    }
    let shapes = [corners(&ring, size), ellipse(&ring)];
    let best = shapes.into_iter().flatten().filter_map(|shape| {
        let strays = ring.iter().map(|p| {
            let sides = shape.windows(2).map(|s| distance(*p, s[0], s[1]));
            sides.fold(f64::MAX, f64::min) / size
        });
        let mean = strays.clone().sum::<f64>() / ring.len() as f64;
        (mean <= MEAN_STRAY && strays.fold(0.0, f64::max) <= MAX_STRAY).then_some((mean, shape))
    });
    let (_, shape) = best.min_by(|a, b| a.0.total_cmp(&b.0))?;
    Some(trace(&shape, pressure))
}

/// Both ends of a straight line.
fn straight(way: &[Spot], first: Spot, last: Spot) -> Option<Vec<Spot>> {
    let long = length(minus(last, first));
    let stray = way.iter().map(|p| distance(*p, first, last));
    if long < MIN_SIZE || stray.fold(0.0, f64::max) > long * LINE_STRAY {
        return None;
    }
    let [x, y] = minus(last, first);
    let middle = mix(first, last, 0.5);
    let ends = if y.abs() < x.abs() * LEVEL {
        [[first[0], middle[1]], [last[0], middle[1]]]
    } else if x.abs() < y.abs() * LEVEL {
        [[middle[0], first[1]], [middle[0], last[1]]]
    } else {
        [first, last]
    };
    Some(ends.into())
}

/// Whether the ways `a` and `b` meet at nearly a right angle.
fn is_right(a: Spot, b: Spot) -> bool {
    (a[0] * b[0] + a[1] * b[1]).abs() < 0.35 * length(a) * length(b)
}

/// The triangle, rectangle or other shape with four corners, closed.
fn corners(ring: &[Spot], size: f64) -> Option<Vec<Spot>> {
    let count = ring.len() as f64;
    let sum = ring
        .iter()
        .fold([0.0, 0.0], |s, p| [s[0] + p[0], s[1] + p[1]]);
    let middle = [sum[0] / count, sum[1] / count];
    let farthest = |from: Spot| {
        let far = |p: &Spot| length(minus(*p, from));
        let all = ring.iter().enumerate();
        all.max_by(|a, b| far(a.1).total_cmp(&far(b.1)))
            .map(|(i, _)| i)
    };
    // The place farthest from the middle is a corner, and so is the one farthest from that.
    let start = farthest(middle)?;
    let mut ring = ring.to_vec();
    let other = (farthest(ring[start])? + ring.len() - start) % ring.len();
    ring.rotate_left(start);
    ring.push(ring[0]);
    let mut found = vec![ring[0]];
    simplify(&ring[..=other], size * 0.08, &mut found);
    simplify(&ring[other..], size * 0.08, &mut found);
    found.pop(); // the first again
    let is_corner = |i: usize| {
        let before = found[(i + found.len() - 1) % found.len()];
        let after = found[(i + 1) % found.len()];
        distance(found[i], before, after) > size * 0.08
    };
    let mut found: Vec<Spot> = (0..found.len())
        .filter(|i| is_corner(*i))
        .map(|i| found[i])
        .collect();
    let side = |i: usize| minus(found[(i + 1) % found.len()], found[i % found.len()]);
    match found.len() {
        3 => {}
        4 if (0..4).all(|i| is_right(side(i), side(i + 1))) => {
            // All sides turned into the same quarter; longer ones count more.
            let (mut x, mut y) = (0.0, 0.0);
            for i in 0..4 {
                let side = side(i);
                let angle = side[1].atan2(side[0]) * 4.0;
                x += angle.cos() * length(side);
                y += angle.sin() * length(side);
            }
            let angle = y.atan2(x) / 4.0;
            let angle = if angle.abs() < LEVEL { 0.0 } else { angle };
            let sum = found
                .iter()
                .fold([0.0, 0.0], |s, p| [s[0] + p[0], s[1] + p[1]]);
            let middle = [sum[0] / 4.0, sum[1] / 4.0];
            let flat = found.iter().map(|p| turned(minus(*p, middle), -angle));
            let half = flat.fold([0.0, 0.0], |s, p| {
                [s[0] + p[0].abs() / 4.0, s[1] + p[1].abs() / 4.0]
            });
            let signs = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
            let corner = |s: Spot| {
                let [x, y] = turned([s[0] * half[0], s[1] * half[1]], angle);
                [middle[0] + x, middle[1] + y]
            };
            found = signs.map(corner).into();
        }
        4 => {}
        _ => return None,
    }
    found.push(found[0]);
    Some(found)
}

/// Adds the corners of `way` after its first place to `found`, without what strays less than `most`.
fn simplify(way: &[Spot], most: f64, found: &mut Vec<Spot>) {
    let (Some(&first), Some(&last)) = (way.first(), way.last()) else {
        return;
    };
    let strays = way.iter().map(|p| distance(*p, first, last)).enumerate();
    match strays.max_by(|a, b| a.1.total_cmp(&b.1)) {
        Some((i, stray)) if stray > most => {
            simplify(&way[..=i], most, found);
            simplify(&way[i..], most, found);
        }
        _ => found.push(last),
    }
}

/// The ellipse or circle, closed.
fn ellipse(ring: &[Spot]) -> Option<Vec<Spot>> {
    let count = ring.len() as f64;
    let sum = ring
        .iter()
        .fold([0.0, 0.0], |s, p| [s[0] + p[0], s[1] + p[1]]);
    let mean = [sum[0] / count, sum[1] / count];
    let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
    for p in ring {
        let [x, y] = minus(*p, mean);
        (xx, xy, yy) = (xx + x * x, xy + x * y, yy + y * y);
    }
    let long_way = (2.0 * xy).atan2(xx - yy) / 2.0;
    // Middle and half size, seen turned by `angle`.
    let fit = |angle: f64| {
        let flat = ring.iter().map(|p| turned(*p, -angle));
        let side = |axis: usize| {
            let all = flat.clone().map(|p| p[axis]);
            let (low, high) = (
                all.clone().fold(f64::MAX, f64::min),
                all.fold(f64::MIN, f64::max),
            );
            ((low + high) / 2.0, (high - low) / 2.0)
        };
        let ((x, a), (y, b)) = (side(0), side(1));
        (turned([x, y], angle), a, b)
    };
    let off_level = (long_way / FRAC_PI_2).round() * FRAC_PI_2 - long_way;
    let mut angle = if off_level.abs() < 2.0 * LEVEL {
        0.0
    } else {
        long_way
    };
    let (mut middle, mut a, mut b) = fit(angle);
    if a.min(b) > a.max(b) * ROUND {
        angle = 0.0;
        (middle, a, b) = fit(angle);
        a = (a + b) / 2.0;
        b = a;
    }
    if a.min(b) < a.max(b) * 0.1 {
        return None; // a line there and back
    }
    let parts = ((TAU * a.max(b) / STEP) as usize).clamp(48, 2_000);
    let place = |i: usize| {
        let (sin, cos) = (i as f64 / parts as f64 * TAU).sin_cos();
        let [x, y] = turned([a * cos, b * sin], angle);
        [middle[0] + x, middle[1] + y]
    };
    Some((0..=parts).map(place).collect())
}

/// The way of a calm pen along `corners`.
fn trace(corners: &[Spot], pressure: i32) -> Vec<Point> {
    let mut points: Vec<Point> = Vec::new();
    let mut put = |spot: Spot| {
        points.push(Point {
            x: spot[0].round() as i32,
            y: spot[1].round() as i32,
            pressure,
            time: points.len() as i32 * STEP_TIME,
        });
    };
    let has_corners = corners.len() < 10;
    for pair in corners.windows(2) {
        let steps = (length(minus(pair[1], pair[0])) / STEP)
            .ceil()
            .clamp(1.0, 2_000.0) as usize;
        for i in 0..steps {
            put(mix(pair[0], pair[1], i as f64 / steps as f64));
        }
        if has_corners {
            (0..CORNER_STEPS).for_each(|_| put(pair[1]));
        }
    }
    if let Some(last) = corners.last().filter(|_| !has_corners) {
        put(*last);
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Along these corners with a hand that trembles by `tremble`.
    fn drawn(corners: &[Spot], tremble: f64) -> Vec<Point> {
        let count = 90;
        let mut way = sample(corners, count);
        way.push(corners[corners.len() - 1]);
        let point = |(i, p): (usize, &Spot)| {
            let i = i as f64;
            Point {
                x: (p[0] + (i * 0.7).sin() * tremble).round() as i32,
                y: (p[1] + (i * 0.9).cos() * tremble).round() as i32,
                pressure: 600,
                time: i as i32 * 9,
            }
        };
        way.iter().enumerate().map(point).collect()
    }

    fn round(middle: Spot, a: f64, b: f64, angle: f64) -> Vec<Spot> {
        let place = |i: i32| {
            // Not quite closed.
            let (sin, cos) = (f64::from(i) / 60.0 * TAU * 0.96).sin_cos();
            let [x, y] = turned([a * cos, b * sin], angle);
            [middle[0] + x, middle[1] + y]
        };
        (0..=60).map(place).collect()
    }

    /// Its corners: where the pen waits.
    fn corners_of(shape: &[Point]) -> Vec<(i32, i32)> {
        let mut found: Vec<(i32, i32)> = Vec::new();
        for pair in shape.windows(2) {
            let place = (pair[1].x, pair[1].y);
            if (pair[0].x, pair[0].y) == place && found.last() != Some(&place) {
                found.push(place);
            }
        }
        found
    }

    #[test]
    fn lines_become_straight_and_level() {
        let line = clean_shape(&drawn(&[[0.0, 0.0], [5_000.0, 200.0]], 40.0)).unwrap();
        assert!(line.iter().all(|p| p.y == line[0].y && p.pressure == 600));
        assert!(line.windows(2).all(|p| p[0].time < p[1].time));
        let slanted = clean_shape(&drawn(&[[0.0, 0.0], [5_000.0, 4_000.0]], 40.0)).unwrap();
        assert!(slanted.iter().all(|p| (p.x * 4 - p.y * 5).abs() < 400));
    }

    #[test]
    fn rectangles_and_triangles_get_clean_corners() {
        let near = |(x, y): (i32, i32), a: i32, b: i32| (x - a).abs() < 150 && (y - b).abs() < 150;
        let square = [
            [0.0, 0.0],
            [4_000.0, 100.0],
            [4_050.0, 3_000.0],
            [30.0, 2_950.0],
            [0.0, 200.0],
        ];
        let clean = clean_shape(&drawn(&square, 40.0)).unwrap();
        let found = corners_of(&clean);
        assert_eq!(found.len(), 4, "{found:?}");
        for (x, y) in [(0, 0), (4_000, 50), (4_050, 3_000), (0, 2_970)] {
            assert!(found.iter().any(|c| near(*c, x, y)), "{x} {y}: {found:?}");
        }
        assert_eq!(found[0].1, found[3].1, "level");
        let triangle = [
            [2_000.0, 0.0],
            [4_000.0, 3_000.0],
            [0.0, 3_000.0],
            [1_900.0, 100.0],
        ];
        let clean = clean_shape(&drawn(&triangle, 40.0)).unwrap();
        assert_eq!(corners_of(&clean).len(), 3);
    }

    #[test]
    fn a_turned_rectangle_stays_turned() {
        let corners = [
            [0.0, 0.0],
            [5_000.0, 0.0],
            [5_000.0, 2_000.0],
            [0.0, 2_000.0],
            [0.0, 0.0],
        ];
        let turned = corners.map(|c| turned(c, 0.6));
        let found = corners_of(&clean_shape(&drawn(&turned, 30.0)).unwrap());
        assert_eq!(found.len(), 4);
        for [x, y] in turned {
            let near = |c: &&(i32, i32)| length([f64::from(c.0) - x, f64::from(c.1) - y]) < 200.0;
            assert!(found.iter().find(near).is_some(), "{x} {y}: {found:?}");
        }
    }

    #[test]
    fn circles_and_ellipses_become_round() {
        let circle = clean_shape(&drawn(
            &round([5_000.0, 5_000.0], 2_000.0, 1_850.0, 0.0),
            40.0,
        ));
        for p in circle.unwrap() {
            let radius = length([f64::from(p.x) - 5_000.0, f64::from(p.y) - 5_000.0]);
            assert!((1_800.0..2_100.0).contains(&radius), "{radius}");
        }
        let clean = clean_shape(&drawn(
            &round([5_000.0, 5_000.0], 3_000.0, 1_200.0, 0.7),
            40.0,
        ));
        for p in clean.unwrap() {
            let [x, y] = turned([f64::from(p.x) - 5_000.0, f64::from(p.y) - 5_000.0], -0.7);
            assert!(((x / 3_000.0).hypot(y / 1_200.0) - 1.0).abs() < 0.15);
        }
    }

    #[test]
    fn writing_stays_writing() {
        assert_eq!(clean_shape(&[]), None);
        // Too small, an open bow, waves, and an eight.
        let small = drawn(&round([500.0, 500.0], 200.0, 200.0, 0.0), 0.0);
        assert_eq!(clean_shape(&small), None);
        let bow = &round([5_000.0, 5_000.0], 2_000.0, 2_000.0, 0.0)[..30];
        assert_eq!(clean_shape(&drawn(bow, 0.0)), None);
        let wave = |i: i32| [f64::from(i) * 100.0, (f64::from(i) * 0.4).sin() * 800.0];
        let waves: Vec<_> = (0..60).map(wave).collect();
        assert_eq!(clean_shape(&drawn(&waves, 0.0)), None);
        let eight = |i: i32| {
            let turn = f64::from(i) / 60.0 * TAU;
            [turn.sin() * 1_500.0, (2.0 * turn).sin() * 1_500.0]
        };
        let eight: Vec<_> = (0..=60).map(eight).collect();
        assert_eq!(clean_shape(&drawn(&eight, 0.0)), None);
        assert_eq!(clean_shape(&[Point::default(); 5]), None);
    }
}
