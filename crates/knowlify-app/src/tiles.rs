//! The notes as tiles.

use egui::{
    pos2, vec2, Align, Color32, FontId, Id, Rect, Response, Role, Sense, Stroke, StrokeKind,
    TextStyle, Ui, Vec2, WidgetInfo,
};

use jiff::ZonedDateTime;
use knowlify_core::path::NoteKind;

use crate::app::{Action, App};
use crate::lang::{self, tr};
use crate::previews::{Preview, HEIGHT};
use crate::worker::Listed;
use crate::{folders, icons, look, pen_view, tidying};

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

/// Draws the folders and then the tiles of `app.listed`; only the rows that are on the screen.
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
        .show(ui, |ui| {
            folders::tiles(ui, app, actions);
            let (top, left) = (ui.cursor().top(), ui.cursor().left());
            let step = size.y + GAP;
            let whole = vec2(ui.available_width(), (rows as f32 * step - GAP).max(0.0));
            let seen = ui.clip_rect().y_range();
            let first = ((seen.min - top) / step).floor().max(0.0) as usize;
            let end = ((seen.max - top) / step).ceil().max(0.0) as usize;
            for row in first..end.min(rows) {
                let corner = pos2(left, top + row as f32 * step);
                let place = Rect::from_min_size(corner, vec2(whole.x, size.y));
                let place = egui::UiBuilder::new().max_rect(place);
                let mut ui = ui.new_child(place.layout(egui::Layout::left_to_right(Align::Min)));
                for note in app.listed.iter().skip(row * count).take(count) {
                    let preview = previews.get(ui.ctx(), note);
                    let tile = tile(&mut ui, app, note, preview, size, &now);
                    if tile.clicked() {
                        actions.push(Action::Open(note.path.clone()));
                    }
                    tile.context_menu(|ui| tidying::note_menu(ui, app, &note.path, actions));
                    more(&mut ui, app, note, &tile, actions);
                }
            }
            ui.allocate_space(whole);
        });
}

/// The dots at the top right of a tile.
fn more(ui: &mut Ui, app: &App, note: &Listed, tile: &Response, actions: &mut Vec<Action>) {
    if !ui.is_rect_visible(tile.rect) {
        return;
    }
    let corner = tile.rect.right_top();
    let place = Rect::from_center_size(corner + vec2(-20.0, 20.0), Vec2::splat(28.0));
    let button = ui.interact(place, tile.id.with("more"), Sense::click());
    let title = note.path.title();
    button.widget_info(|| WidgetInfo::labeled(Role::Button, true, tr(format!("More: {title}"))));
    let visuals = ui.visuals();
    let (fill, sign) = if button.hovered() || button.has_focus() {
        let hovered = &visuals.widgets.hovered;
        (hovered.bg_fill, hovered.fg_stroke.color)
    } else {
        // The dots can be seen on every picture.
        (
            visuals.window_fill.gamma_multiply(0.75),
            visuals.text_color(),
        )
    };
    ui.painter().circle_filled(place.center(), 14.0, fill);
    icons::MORE.paint(ui, place.shrink(5.0), sign);
    egui::Popup::menu(&button).show(|ui| tidying::note_menu(ui, app, &note.path, actions));
}

fn tile(
    ui: &mut Ui,
    app: &App,
    note: &Listed,
    preview: Option<&Preview>,
    size: Vec2,
    now: &ZonedDateTime,
) -> Response {
    let (place, _) = ui.allocate_exact_size(size, Sense::hover());
    // Named after the note, so an open menu never goes over to another one that takes this place.
    let response = ui.interact(place, Id::unique(("note", &note.path)), Sense::click());
    response.widget_info(|| {
        let title = note.path.title();
        let label = match note.path.kind() {
            NoteKind::Text => title.to_owned(),
            NoteKind::Pen => tr(format!("{title}, pen note")),
        };
        let is_pinned = app.marks.is_pinned(note.path.as_str());
        let label = if is_pinned {
            tr(format!("{label}, pinned"))
        } else {
            label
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
    if app.marks.is_pinned(note.path.as_str()) {
        let center = picture.left_bottom() + vec2(20.0, -20.0);
        painter.circle_filled(center, 14.0, ui.visuals().window_fill.gamma_multiply(0.75));
        let place = Rect::from_center_size(center, Vec2::splat(18.0));
        icons::PIN.paint(ui, place, ui.visuals().hyperlink_color);
    }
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

/// `time` in few words: today only the hour, this year without the year.
fn short_date(time: &ZonedDateTime, now: &ZonedDateTime) -> String {
    let format = if time.date() == now.date() {
        "%H:%M"
    } else if time.year() == now.year() {
        "%-d %b"
    } else {
        "%-d %b %Y"
    };
    if lang::is_german() && time.date() != now.date() {
        return german_date(time, now);
    }
    time.strftime(format).to_string()
}

fn german_date(time: &ZonedDateTime, now: &ZonedDateTime) -> String {
    const MONTHS: [&str; 12] = [
        "Jan.", "Feb.", "März", "Apr.", "Mai", "Juni", "Juli", "Aug.", "Sept.", "Okt.", "Nov.",
        "Dez.",
    ];
    let month = MONTHS[usize::from(time.month().unsigned_abs() - 1)];
    let day = format!("{}. {month}", time.day());
    if time.year() == now.year() {
        day
    } else {
        format!("{day} {}", time.year())
    }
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
