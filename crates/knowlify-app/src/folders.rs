//! Folders: the tree at the side, the tiles among the notes, and the way to the chosen one.

use std::collections::{BTreeMap, BTreeSet};

use egui::{
    pos2, vec2, Align2, Button, Color32, CornerRadius, Id, Rect, Response, Role, Sense, TextStyle,
    Ui, Vec2, WidgetInfo,
};

use crate::app::{Action, App};
use crate::icons::{self, Icon};
use crate::lang::tr;
use crate::{look, tidying};

/// Sides of a folder's tile.
const TILE: f32 = 112.0;
/// Space between two of them.
const GAP: f32 = 14.0;
/// A folder's back, and its front, on which white letters can be read.
const BACK: Color32 = Color32::from_rgb(142, 142, 147);
const FRONT: Color32 = Color32::from_rgb(78, 78, 81);

/// The folder around `folder`; empty = it is one of the outermost.
pub fn outer(folder: &str) -> &str {
    folder.rsplit_once('/').map_or("", |(above, _)| above)
}

/// The last part of its path.
fn name_of(folder: &str) -> &str {
    folder.rsplit('/').next().unwrap_or(folder)
}

/// `folder` and every folder around it, the outermost first.
fn way_to(folder: &str) -> Vec<&str> {
    let ends = folder.match_indices('/').map(|(at, _)| at);
    let ends = ends.chain((!folder.is_empty()).then_some(folder.len()));
    ends.map(|end| &folder[..end]).collect()
}

/// Opens every folder around `folder`, so that it can be seen in the tree.
pub fn reveal(open: &mut BTreeSet<String>, folder: &str) {
    for around in way_to(outer(folder)) {
        if !open.contains(around) {
            open.insert(around.to_owned());
        }
    }
}

/// The folders right inside of `folder` (empty = the outermost ones), with their numbers of notes.
fn inside<'a>(
    folders: &'a BTreeMap<String, usize>,
    folder: &'a str,
) -> impl Iterator<Item = (&'a str, usize)> {
    // Everything below a folder stands together, right after `folder/`.
    let start = if folder.is_empty() {
        String::new()
    } else {
        format!("{folder}/")
    };
    let all = folders.range(start.clone()..);
    let all = all.map(|(path, count)| (path.as_str(), *count));
    all.take_while(move |(path, _)| path.starts_with(&start))
        .filter(move |(path, _)| outer(path) == folder)
}

/// What the notes on the tiles have in common.
pub fn title(folder: Option<&str>) -> String {
    match folder {
        None => tr("All notes"),
        Some("") => tr("Folders"),
        Some(folder) => name_of(folder).to_owned(),
    }
}

/// A row at the side of the window.
pub struct Row<'a> {
    /// Its sign.
    pub icon: Icon,
    /// What it is called.
    pub name: &'a str,
    /// How many notes there are.
    pub count: Option<usize>,
    /// The colour of its sign; `None` = the usual one.
    pub color: Option<Color32>,
    /// It is the shown one.
    pub is_chosen: bool,
}

impl Row<'_> {
    /// Draws it with its name in the user's language; only the sign if there is no room for more.
    pub fn show(&self, ui: &mut Ui) -> Response {
        let name = &tr(self.name);
        Row { name, ..*self }.draw(ui, 0.0, Id::unique(("row", self.name)))
    }

    fn draw(&self, ui: &mut Ui, indent: f32, id: Id) -> Response {
        /// Less room than this is only enough for the sign.
        const NARROW: f32 = 80.0;
        let size = vec2(ui.available_width(), 38.0);
        let (place, _) = ui.allocate_exact_size(size, Sense::hover());
        let response = ui.interact(place, id, Sense::click());
        let (name, is_chosen) = (self.name, self.is_chosen);
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, is_chosen, name));
        let visuals = ui.visuals();
        let (fill, color) = if is_chosen {
            let fill = visuals.widgets.inactive.bg_fill;
            (fill, visuals.strong_text_color())
        } else if response.hovered() || response.has_focus() {
            (visuals.widgets.inactive.bg_fill, visuals.text_color())
        } else {
            (Color32::TRANSPARENT, visuals.text_color())
        };
        let weak = visuals.weak_text_color();
        let usual = if is_chosen {
            visuals.hyperlink_color
        } else {
            color
        };
        let sign = self.color.unwrap_or(usual);
        let painter = ui.painter();
        painter.rect_filled(place, 16.0, fill);
        let is_narrow = place.width() < NARROW;
        let left = place.left() + 12.0 + indent;
        let at = if is_narrow {
            place.center()
        } else {
            pos2(left + 9.0, place.center().y)
        };
        let sign_place = Rect::from_center_size(at, Vec2::splat(18.0));
        self.icon.paint(ui, sign_place, sign);
        if is_narrow {
            return response.on_hover_text(name);
        }
        let font = TextStyle::Body.resolve(ui.style());
        let right = pos2(place.right() - 14.0, place.center().y);
        let count = self.count.map_or(String::new(), |n| n.to_string());
        let count = painter.text(right, Align2::RIGHT_CENTER, count, font.clone(), weak);
        let left = left + 30.0;
        let mut job = egui::text::LayoutJob::simple_singleline(name.to_owned(), font, color);
        let room = (count.left() - 8.0 - left).max(0.0);
        job.wrap = egui::text::TextWrapping::truncate_at_width(room);
        let galley = painter.layout_job(job);
        let top = place.center().y - galley.size().y / 2.0;
        painter.galley(pos2(left, top), galley, color);
        response
    }
}

/// Draws the tree of all folders.
pub fn tree(ui: &mut Ui, app: &App, actions: &mut Vec<Action>) {
    egui::ScrollArea::vertical()
        .id_salt("folders")
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            branch(ui, app, "", 0, actions);
        });
}

/// The folders right inside of `around`, and what is inside of the open ones.
fn branch(ui: &mut Ui, app: &App, around: &str, depth: usize, actions: &mut Vec<Action>) {
    /// Deeper folders would not fit any more.
    const MAX_DEPTH: usize = 6;
    /// Room for the arrow.
    const ARROW: f32 = 16.0;
    for (path, count) in inside(&app.folders, around) {
        let row = Row {
            icon: icons::FOLDER,
            name: name_of(path),
            count: Some(count),
            color: color_of(app, path),
            is_chosen: app.bin.is_none() && app.folder.as_deref() == Some(path),
        };
        let indent = depth.min(MAX_DEPTH) as f32 * 14.0;
        let response = row.draw(ui, indent + ARROW, Id::unique(("folder row", path)));
        let is_open = app.open_folders.contains(path);
        if inside(&app.folders, path).next().is_some() {
            let place = response.rect;
            let at = pos2(place.left() + indent + 14.0, place.center().y);
            let arrow = Rect::from_center_size(at, vec2(24.0, place.height()));
            let arrow = ui.interact(arrow, response.id.with("arrow"), Sense::click());
            let (icon, verb) = if is_open {
                (icons::DOWN, "Close")
            } else {
                (icons::RIGHT, "Open")
            };
            let what = tr(format!("{verb} {path}"));
            arrow.widget_info(|| WidgetInfo::labeled(Role::Button, true, &what));
            let color = if arrow.hovered() || arrow.has_focus() {
                ui.visuals().strong_text_color()
            } else {
                ui.visuals().weak_text_color()
            };
            icon.paint(ui, Rect::from_center_size(at, Vec2::splat(12.0)), color);
            if arrow.clicked() {
                actions.push(Action::ToggleFolder(path.to_owned()));
            }
        }
        if response.clicked() {
            actions.push(Action::ShowFolder(Some(path.to_owned())));
        }
        response.context_menu(|ui| tidying::folder_menu(ui, app, path, actions));
        if is_open {
            branch(ui, app, path, depth + 1, actions);
        }
    }
}

/// Where the chosen folder is: each folder around it can be clicked.
pub fn way(ui: &mut Ui, folder: &str, actions: &mut Vec<Action>) {
    let frame = egui::Frame::new()
        .fill(ui.visuals().window_fill)
        .corner_radius(18)
        .inner_margin(egui::Margin::symmetric(6, 0));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let home = ui.add(icons::HOME.button("To the outermost folders"));
            if home.clicked() {
                actions.push(Action::ShowFolder(Some(String::new())));
            }
            for path in way_to(folder) {
                let (place, _) = ui.allocate_exact_size(vec2(12.0, 36.0), Sense::hover());
                let place = Rect::from_center_size(place.center(), Vec2::splat(12.0));
                icons::RIGHT.paint(ui, place, ui.visuals().weak_text_color());
                let text = egui::RichText::new(name_of(path));
                let text = if path == folder { text.strong() } else { text };
                let button = ui.add(Button::new(text).frame_when_inactive(false));
                button.widget_info(|| {
                    WidgetInfo::labeled(Role::Button, true, tr(format!("Go to {path}")))
                });
                if button.clicked() {
                    actions.push(Action::ShowFolder(Some(path.to_owned())));
                }
            }
        });
    });
}

/// Draws what is right inside of the chosen folder; nothing during a search, which looks there too.
pub fn tiles(ui: &mut Ui, app: &App, actions: &mut Vec<Action>) {
    if !has_tiles(app) {
        return;
    }
    let folder = app.folder.as_deref().unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(GAP);
        for (path, count) in inside(&app.folders, folder) {
            let tile = tile(ui, path, count, color_of(app, path));
            if tile.clicked() {
                actions.push(Action::ShowFolder(Some(path.to_owned())));
            }
            tile.context_menu(|ui| tidying::folder_menu(ui, app, path, actions));
        }
    });
}

/// Whether there are folders to show among the notes.
pub fn has_tiles(app: &App) -> bool {
    let folder = app.folder.as_deref();
    !app.is_searching() && folder.is_some_and(|f| inside(&app.folders, f).next().is_some())
}

/// The colour the user gave the folder.
fn color_of(app: &App, folder: &str) -> Option<Color32> {
    let color = app.marks.color(folder)?;
    Some(Color32::from_rgb(color[0], color[1], color[2]))
}

fn tile(ui: &mut Ui, path: &str, count: usize, color: Option<Color32>) -> Response {
    const RADIUS: u8 = look::TILE_RADIUS as u8;
    let (place, _) = ui.allocate_exact_size(Vec2::splat(TILE), Sense::hover());
    // Named after the folder, so an open menu never goes over to another one that takes this place.
    let response = ui.interact(place, Id::unique(("folder", path)), Sense::click());
    let name = name_of(path);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, tr(format!("{name}, folder"))));
    if !ui.is_rect_visible(place) {
        return response;
    }
    let painter = ui.painter();
    let part = |x: f32, y: f32, width: f32, height: f32| {
        Rect::from_min_size(place.min + vec2(x, y), vec2(width, height))
    };
    let front_color = color.unwrap_or(FRONT);
    let back_color = color.map_or(BACK, |color| color.lerp_to_gamma(Color32::WHITE, 0.4));
    painter.rect_filled(place, RADIUS, back_color);
    if count > 0 {
        // A sheet looks out of it.
        painter.rect_filled(part(27.0, 11.0, 60.0, 40.0), 3.0, Color32::WHITE);
    }
    let tab = CornerRadius {
        ne: 11,
        ..CornerRadius::ZERO
    };
    painter.rect_filled(part(0.0, 24.0, 52.0, 14.0), tab, front_color);
    let front = CornerRadius {
        sw: RADIUS,
        se: RADIUS,
        ..CornerRadius::ZERO
    };
    painter.rect_filled(part(0.0, 36.0, TILE, TILE - 36.0), front, front_color);
    let small = TextStyle::Small.resolve(ui.style());
    // Readable on light colours too.
    let letters = if front_color.intensity() > 0.6 {
        Color32::BLACK
    } else {
        Color32::WHITE
    };
    let at = place.min + vec2(12.0, 46.0);
    painter.text(at, Align2::LEFT_CENTER, count, small, letters);
    let font = TextStyle::Body.resolve(ui.style());
    let mut job = egui::text::LayoutJob::simple(name.to_owned(), font, letters, TILE - 24.0);
    job.wrap.max_rows = 2;
    job.wrap.break_anywhere = false;
    let galley = painter.layout_job(job);
    let at = place.left_bottom() + vec2(12.0, -10.0 - galley.size().y);
    painter.galley(at, galley, letters);
    if response.hovered() || response.has_focus() {
        let line = egui::Stroke::new(2.0, ui.visuals().hyperlink_color);
        painter.rect_stroke(place, RADIUS, line, egui::StrokeKind::Inside);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_know_what_is_around_and_inside() {
        assert!(way_to("").is_empty());
        assert_eq!(way_to("Spiele"), ["Spiele"]);
        assert_eq!(
            way_to("Ä/Böse Tiere/c"),
            ["Ä", "Ä/Böse Tiere", "Ä/Böse Tiere/c"]
        );
        let paths = ["A", "A/B", "A/B/C", "AB", "Z"];
        let folders = paths.map(|path| (path.to_owned(), 1)).into();
        let names = |folder| -> Vec<&str> { inside(&folders, folder).map(|(p, _)| p).collect() };
        assert_eq!(names(""), ["A", "AB", "Z"]);
        assert_eq!(names("A"), ["A/B"]);
        assert!(names("Z").is_empty());
        let mut open = BTreeSet::new();
        reveal(&mut open, "A/B/C");
        assert_eq!(open, ["A".to_owned(), "A/B".to_owned()].into());
    }

    #[test]
    fn every_place_has_a_title() {
        assert_eq!(title(None), "All notes");
        assert_eq!(title(Some("")), "Folders");
        assert_eq!(title(Some("A/B")), "B");
    }
}
