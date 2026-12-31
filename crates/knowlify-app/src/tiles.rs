//! The notes as tiles, and the folders beside them.

use egui::{
    pos2, vec2, Align, Align2, Color32, FontId, Id, Rect, Response, Role, Sense, Stroke,
    StrokeKind, TextStyle, Ui, Vec2, WidgetInfo,
};

use jiff::ZonedDateTime;
use knowlify_core::path::NoteKind;

use crate::app::{Action, App};
use crate::icons::{self, Icon};
use crate::previews::{Preview, HEIGHT};
use crate::worker::Listed;
use crate::{look, pen_view};

/// Narrowest tile.
const MIN_WIDTH: f32 = 150.0;
/// Space between two tiles.
const GAP: f32 = 18.0;
/// Room for title and folder below the picture.
const CAPTION: f32 = 44.0;

/// Room below the last tiles, so that the round button does not hide them.
const BELOW: i8 = 80;

/// How many tiles are in a row of this width, and how wide they are.
fn columns(room: f32) -> (usize, f32) {
    let count = ((room + GAP) / (MIN_WIDTH + GAP)).floor().max(1.0);
    (count as usize, ((room + GAP) / count - GAP).max(1.0))
}

/// Draws the tiles of `app.listed`; only the rows that are on the screen.
pub fn show(ui: &mut Ui, app: &App, actions: &mut Vec<Action>) {
    let mut previews = app.previews.borrow_mut();
    previews.begin(ui.ctx());
    // The same tiles in another folder begin at the top again.
    let id = Id::unique(("tiles", &app.folder));
    ui.spacing_mut().item_spacing = Vec2::splat(GAP);
    let (count, width) = columns(ui.available_width() - ui.spacing().scroll.allocated_width());
    let size = vec2(width, width * HEIGHT + CAPTION);
    let rows = app.listed.len().div_ceil(count);
    let now = ZonedDateTime::now();
    egui::ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink(false)
        .content_margin(egui::Margin {
            bottom: BELOW,
            ..Default::default()
        })
        .show_rows(ui, size.y, rows, |ui, rows| {
            for row in rows {
                ui.horizontal(|ui| {
                    for note in app.listed.iter().skip(row * count).take(count) {
                        let preview = previews.get(ui.ctx(), note);
                        if tile(ui, app, note, preview, size, &now).clicked() {
                            actions.push(Action::Open(note.path.clone()));
                        }
                    }
                });
            }
        });
}

fn tile(
    ui: &mut Ui,
    app: &App,
    note: &Listed,
    preview: Option<&Preview>,
    size: Vec2,
    now: &ZonedDateTime,
) -> Response {
    let (place, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        let title = note.path.title();
        let label = match note.path.kind() {
            NoteKind::Text => title.to_owned(),
            NoteKind::Pen => format!("{title}, pen note"),
        };
        WidgetInfo::labeled(Role::Button, true, label)
    });
    if !ui.is_rect_visible(place) {
        return response;
    }
    let picture = Rect::from_min_size(place.min, vec2(size.x, size.x * HEIGHT));
    let visuals = ui.visuals();
    let line = if response.hovered() || response.has_focus() {
        Stroke::new(2.0, visuals.hyperlink_color)
    } else {
        visuals.widgets.noninteractive.bg_stroke
    };
    let (text, weak, warning) = (
        visuals.strong_text_color(),
        visuals.weak_text_color(),
        visuals.warn_fg_color,
    );
    let painter = ui.painter();
    painter.rect_filled(picture, look::TILE_RADIUS, visuals.faint_bg_color);
    match preview {
        Some(Preview::Page(first)) => {
            let page = &first.page;
            let scale = picture.width() / page.width.max(1) as f32;
            pen_view::draw_ground(ui, page, picture, scale, |media, page| {
                let picture = first.pictures.get(&(media.to_owned(), page));
                picture.map_or(crate::pictures::Picture::Failed, Clone::clone)
            });
            let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            painter.image(first.ink.id(), picture, whole, Color32::WHITE);
            pen_view::draw_texts(ui, page, picture, scale, None);
            round_corners(ui, picture);
        }
        Some(Preview::Text(content)) => {
            let inner = picture.shrink(12.0);
            let color = ui.visuals().text_color();
            let font = FontId::proportional(11.0);
            let galley = painter.layout(content.clone(), font, color, inner.width());
            painter
                .with_clip_rect(inner.intersect(ui.clip_rect()))
                .galley(inner.min, galley, color);
        }
        None => {}
    }
    painter.rect_stroke(picture, look::TILE_RADIUS, line, StrokeKind::Inside);
    let text_problem = app.notes.get(&note.path).map(|n| n.problem.is_some());
    let pen_problem = app.pens.get(&note.path).map(|n| n.problem.is_some());
    let problem = text_problem.or(pen_problem) == Some(true);
    let caption = |top: f32, text: &str, style: TextStyle, color: Color32| {
        let mut job = egui::text::LayoutJob::simple_singleline(
            text.to_owned(),
            style.resolve(ui.style()),
            color,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(size.x);
        job.halign = Align::Center;
        let galley = painter.layout_job(job);
        let at = pos2(place.center().x, picture.bottom() + top);
        painter.galley(at, galley, color);
    };
    let (title, color) = if problem {
        (format!("! {}", note.path.title()), warning)
    } else {
        (note.path.title().to_owned(), text)
    };
    caption(7.0, &title, TextStyle::Body, color);
    let modified = note.stamp.and_then(|stamp| stamp.modified);
    let modified = modified.and_then(|time| ZonedDateTime::try_from(time).ok());
    let mut below = modified.map_or(String::new(), |time| short_date(&time, now));
    // In its own folder it is clear where the note is.
    if note.path.folder() != app.folder.as_deref().unwrap_or_default() {
        if !below.is_empty() {
            below.push_str("  ·  ");
        }
        below.push_str(note.path.folder());
    }
    caption(24.0, &below, TextStyle::Small, weak);
    response
}

/// Hides the corners of what was drawn in `place`: only a filled box can have round ones.
fn round_corners(ui: &Ui, place: Rect) {
    /// Enough to cover the corner between the arc and the box.
    const COVER: f32 = 6.0;
    let line = Stroke::new(COVER, ui.visuals().panel_fill);
    let painter = ui.painter_at(place.intersect(ui.clip_rect()));
    let outside = StrokeKind::Outside;
    painter.rect_stroke(place, look::TILE_RADIUS, line, outside);
}

/// Draws the folders to choose from.
pub fn folders(ui: &mut Ui, app: &App, actions: &mut Vec<Action>) {
    egui::ScrollArea::vertical()
        .id_salt("folders")
        .auto_shrink(false)
        .show(ui, |ui| {
            let chosen = app.folder.as_deref();
            ui.spacing_mut().item_spacing.y = 2.0;
            let all = Some(app.all);
            let row = side_row(ui, icons::NOTES, "All notes", all, 0, chosen.is_none());
            if row.clicked() {
                actions.push(Action::ShowFolder(None));
            }
            for (path, count) in &app.folders {
                let (depth, name) = match path.rsplit_once('/') {
                    Some((above, name)) => (above.split('/').count(), name),
                    None => (0, path.as_str()),
                };
                let is_chosen = chosen == Some(path);
                let row = side_row(ui, icons::FOLDER, name, Some(*count), depth, is_chosen);
                if row.clicked() {
                    actions.push(Action::ShowFolder(Some(path.clone())));
                }
            }
        });
}

/// A row at the side of the window: a sign, a name, and how many notes there are.
pub fn side_row(
    ui: &mut Ui,
    icon: Icon,
    name: &str,
    count: Option<usize>,
    depth: usize,
    chosen: bool,
) -> Response {
    /// Deeper folders would not fit any more.
    const MAX_DEPTH: usize = 6;
    let size = vec2(ui.available_width(), 38.0);
    let (place, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, chosen, name));
    let visuals = ui.visuals();
    let (fill, color) = if chosen {
        (
            visuals.widgets.inactive.bg_fill,
            visuals.strong_text_color(),
        )
    } else if response.hovered() || response.has_focus() {
        (visuals.widgets.inactive.bg_fill, visuals.text_color())
    } else {
        (Color32::TRANSPARENT, visuals.text_color())
    };
    let weak = visuals.weak_text_color();
    let sign = if chosen {
        visuals.hyperlink_color
    } else {
        color
    };
    let painter = ui.painter();
    painter.rect_filled(place, 16.0, fill);
    let font = TextStyle::Body.resolve(ui.style());
    let right = pos2(place.right() - 14.0, place.center().y);
    let count = count.map_or(String::new(), |n| n.to_string());
    let count = painter.text(right, Align2::RIGHT_CENTER, count, font.clone(), weak);
    let left = place.left() + 12.0 + depth.min(MAX_DEPTH) as f32 * 14.0;
    let at = pos2(left + 9.0, place.center().y);
    icon.paint(ui, Rect::from_center_size(at, Vec2::splat(18.0)), sign);
    let left = left + 30.0;
    let mut job = egui::text::LayoutJob::simple_singleline(name.to_owned(), font, color);
    let room = (count.left() - 8.0 - left).max(0.0);
    job.wrap = egui::text::TextWrapping::truncate_at_width(room);
    let galley = painter.layout_job(job);
    let top = place.center().y - galley.size().y / 2.0;
    painter.galley(pos2(left, top), galley, color);
    response
}

/// `time` in few words: today only the hour, this year without the year.
fn short_date(time: &ZonedDateTime, now: &ZonedDateTime) -> String {
    let format = if time.date() == now.date() {
        "%H:%M"
    } else if time.year() == now.year() {
        "%-d %b"
    } else {
        "%-d %b %Y"
    };
    time.strftime(format).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_as_short_as_possible() {
        let time = |text: &str| -> ZonedDateTime { format!("{text}[UTC]").parse().unwrap() };
        let now = time("2026-12-31T19:00");
        for (then, expected) in [
            ("2026-12-31T08:05", "08:05"),
            ("2026-03-02T08:05", "2 Mar"),
            ("2025-12-31T19:00", "31 Dec 2025"),
        ] {
            assert_eq!(short_date(&time(then), &now), expected);
        }
    }

    #[test]
    fn tiles_fill_the_row() {
        for room in [10.0, 150.0, 400.0, 1234.5] {
            let (count, width) = columns(room);
            assert!(count >= 1);
            let used = count as f32 * (width + GAP) - GAP;
            assert!((used - room).abs() < 0.1, "{room}: {used}");
        }
    }
}
