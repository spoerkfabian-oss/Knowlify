//! Shows a pen note. Writing on it is not possible here yet.

use std::sync::Arc;

use egui::{pos2, vec2, Color32, Galley, Pos2, Rect, Shape, Stroke as Line, Ui, Vec2};
use knowlify_core::ink::{Body, Notebook, Page, Point, Stroke, TextBox, Tool, A4_WIDTH};
use knowlify_core::path::NotePath;

/// Widest page on the screen.
const MAX_WIDTH: f32 = 900.0;
/// Gap between two pages.
const GAP: f32 = 12.0;
/// Space below the last line of an endless page, in 1/100 mm.
const ENDLESS_REST: i32 = 5_000;
/// Space below typed text that is longer than its page, in 1/100 mm.
const TEXT_REST: i32 = 500;
/// Longest page on the screen, in its widths.
const MAX_HEIGHT: f32 = 500.0;
/// The brightest ink on dark paper: a soft white that does not glare. The same as on the tablet.
const MAX_LIGHT: f32 = 0.93;

/// Draws the pages of `note` below each other. `path` keeps the places of the notes apart.
pub fn show(ui: &mut Ui, path: &NotePath, note: &Notebook) {
    egui::ScrollArea::vertical()
        .id_salt(path.as_str())
        .auto_shrink(false)
        .show_viewport(ui, |ui, visible| {
            let room = ui.available_width();
            let width = room.min(MAX_WIDTH);
            let corner = ui.max_rect().min + vec2((room - width) / 2.0, 0.0);
            let mut top = 0.0;
            for page in note.pages() {
                let scale = width / page.width.max(1) as f32;
                let size = vec2(width, page_height(ui, page, scale));
                if top < visible.max.y && top + size.y > visible.min.y {
                    let place = Rect::from_min_size(corner + vec2(0.0, top), size);
                    draw_page(ui, page, place, scale);
                }
                top += size.y + GAP;
            }
            ui.allocate_space(vec2(room, (top - GAP).max(0.0)));
        });
}

/// On the screen. A page grows with typed text that does not fit on it.
fn page_height(ui: &Ui, page: &Page, scale: f32) -> f32 {
    let longest = page.width as f32 * scale * MAX_HEIGHT;
    let texts = page.items().filter_map(|item| match &item.body {
        Body::Text(text) => {
            let height = text_layout(ui.painter(), text, scale, false).size().y;
            Some(text.y.saturating_add(TEXT_REST) as f32 * scale + height)
        }
        _ => None,
    });
    let text = texts.fold(0.0, f32::max);
    if let Some(height) = page.height {
        return (height as f32 * scale).max(text).min(longest);
    }
    let bottom = page.items().map(|item| match &item.body {
        Body::Stroke(stroke) => stroke.points.iter().map(|p| p.y).max().unwrap_or(0),
        _ => 0,
    });
    let bottom = bottom.max().unwrap_or(0).saturating_add(ENDLESS_REST);
    (bottom.max(A4_WIDTH as i32) as f32 * scale)
        .max(text)
        .min(longest)
}

fn draw_page(ui: &Ui, page: &Page, place: Rect, scale: f32) {
    let dark = ui.visuals().dark_mode;
    let painter = ui.painter_at(place.intersect(ui.clip_rect()));
    painter.rect_filled(
        place,
        0.0,
        if dark {
            Color32::from_gray(35)
        } else {
            Color32::WHITE
        },
    );
    draw_paper(&painter, page, place, scale, dark);
    let visible = painter.clip_rect();
    // The marker lies below the ink.
    for tool in [Tool::Marker, Tool::Pen] {
        for item in page.items() {
            match &item.body {
                Body::Stroke(stroke) if stroke.tool == tool => {
                    draw_stroke(&painter, stroke, place.min, scale, visible, dark);
                }
                _ => {}
            }
        }
    }
    for item in page.items() {
        if let Body::Text(text) = &item.body {
            draw_text(&painter, text, place.min, scale, dark);
        }
    }
}

fn draw_paper(painter: &egui::Painter, page: &Page, place: Rect, scale: f32, dark: bool) {
    let step = page.background.spacing.unwrap_or(0) as f32 * scale;
    if step < 3.0 {
        return; // nothing to draw, or only a gray area
    }
    let line = Line::new(1.0, Color32::from_gray(if dark { 58 } else { 218 }));
    let visible = painter.clip_rect();
    let steps = |from: f32, seen: egui::Rangef| {
        let first = ((seen.min - from) / step).ceil().max(1.0) as u32;
        let last = ((seen.max - from) / step).floor().max(0.0) as u32;
        (first..=last).map(move |i| from + i as f32 * step)
    };
    let kind = page.background.kind.as_str();
    if matches!(kind, "ruled" | "grid") {
        for y in steps(place.top(), visible.y_range()) {
            painter.hline(place.x_range(), y, line);
        }
    }
    if kind == "grid" {
        for x in steps(place.left(), visible.x_range()) {
            painter.vline(x, place.y_range(), line);
        }
    }
    if kind == "dots" {
        for y in steps(place.top(), visible.y_range()) {
            for x in steps(place.left(), visible.x_range()) {
                painter.circle_filled(pos2(x, y), 1.0, line.color);
            }
        }
    }
}

/// How wide a pen writes, as a part of its full width.
fn pressure_width(point: &Point) -> f32 {
    (point.pressure as f32 / 1000.0).clamp(0.4, 1.0)
}

fn draw_stroke(
    painter: &egui::Painter,
    stroke: &Stroke,
    corner: Pos2,
    scale: f32,
    visible: Rect,
    dark: bool,
) {
    let full = (stroke.width as f32 * scale).max(0.7);
    let at = |p: &Point| corner + vec2(p.x as f32, p.y as f32) * scale;
    // Points that fall on the same spot of the screen only cost time.
    let mut points: Vec<(Pos2, f32)> = Vec::new();
    for (i, point) in stroke.points.iter().enumerate() {
        let place = at(point);
        let last = i + 1 == stroke.points.len();
        if last
            || points
                .last()
                .is_none_or(|(p, _)| p.distance_sq(place) > 0.5)
        {
            points.push((place, full * pressure_width(point)));
        }
    }
    let Some(&(first, first_width)) = points.first() else {
        return;
    };
    let bounds = Rect::from_points(&points.iter().map(|p| p.0).collect::<Vec<_>>()).expand(full);
    if !bounds.intersects(visible) {
        return;
    }
    let color = ink_on_paper(stroke.color, dark);
    if points.len() == 1 {
        painter.circle_filled(first, first_width / 2.0, color);
        return;
    }
    if stroke.tool == Tool::Marker || stroke.color[3] < 255 {
        // In one piece: where parts of see-through ink overlap, it would be darker.
        let way = points.iter().map(|p| p.0).collect();
        painter.add(Shape::line(way, Line::new(full, color)));
        return;
    }
    // Piece by piece with round joints: one line would get spikes where the pen turns sharply.
    for pair in points.windows(2) {
        let width = (pair[0].1 + pair[1].1) / 2.0;
        painter.line_segment([pair[0].0, pair[1].0], Line::new(width, color));
    }
    for (place, width) in points.iter().filter(|(_, width)| *width > 1.5) {
        painter.circle_filled(*place, width / 2.0, color);
    }
}

fn text_layout(painter: &egui::Painter, text: &TextBox, scale: f32, dark: bool) -> Arc<Galley> {
    let size = (text.size as f32 * scale).clamp(1.0, 500.0);
    painter.layout(
        text.text.clone(),
        egui::FontId::proportional(size),
        ink_on_paper(text.color, dark),
        text.width as f32 * scale,
    )
}

fn draw_text(painter: &egui::Painter, text: &TextBox, corner: Pos2, scale: f32, dark: bool) {
    let galley = text_layout(painter, text, scale, dark);
    let place: Vec2 = vec2(text.x as f32, text.y as f32) * scale;
    painter.galley(corner + place, galley, Color32::PLACEHOLDER);
}

/// How ink is shown: on dark paper, dark ink becomes light and keeps its hue, as on the tablet. The
/// note keeps the colour it was written with.
fn ink_on_paper([r, g, b, a]: [u8; 4], dark: bool) -> Color32 {
    let parts = [r, g, b].map(|p| f32::from(p) / 255.0);
    let high = parts.iter().copied().fold(0.0, f32::max);
    let low = parts.iter().copied().fold(1.0, f32::min);
    let light = (high + low) / 2.0;
    if !dark || light >= 0.5 {
        return Color32::from_rgba_unmultiplied(r, g, b, a);
    }
    let wanted = (1.0 - light).min(MAX_LIGHT);
    // Same hue and saturation at the new lightness: stretch each part's distance from the middle.
    let stretch = if light == 0.0 {
        0.0
    } else {
        (1.0 - wanted) / light
    };
    let [r, g, b] = parts.map(|p| {
        let part = (wanted + (p - light) * stretch).clamp(0.0, 1.0);
        (part * 255.0).round() as u8
    });
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_grows_with_its_text() {
        use knowlify_core::ink::{Background, NewPage};
        let long = "line\n".repeat(100);
        let text = TextBox::new([0, 0], A4_WIDTH, 1000, [0, 0, 0, 255], long);
        let page = NewPage {
            width: A4_WIDTH,
            height: Some(29_700),
            background: Background::blank(),
            items: vec![Body::Text(text)],
        };
        let note = Notebook::from_pages(vec![page], 0).unwrap();
        egui::__run_test_ui(|ui| {
            assert!(page_height(ui, note.pages()[0], 0.04) > 100.0 * 40.0);
        });
    }

    #[test]
    fn dark_ink_is_light_on_dark_paper_only() {
        let black = [0, 0, 0, 255];
        assert_eq!(ink_on_paper(black, false), Color32::BLACK);
        assert_eq!(ink_on_paper(black, true), Color32::from_gray(237));
        let yellow = [255, 203, 48, 255];
        assert_eq!(ink_on_paper(yellow, true), Color32::from_rgb(255, 203, 48));
    }
}
