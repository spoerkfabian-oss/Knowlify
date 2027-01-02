//! All pages of a pen note small at its side, to go to one of them.

use egui::{pos2, vec2, Align2, Id, Role, Sense, Stroke, StrokeKind, TextStyle, Ui, Vec2};
use knowlify_core::ink::{self, Notebook};

use crate::app::Action;
use crate::lang::tr;
use crate::pen_case::PenCase;
use crate::pen_view::{self, Hand};
use crate::pictures::Pictures;

/// How wide it is, as on the tablet.
pub const WIDTH: f32 = 250.0;
/// Pages beside each other.
const COLUMNS: usize = 2;
const GAP: f32 = 12.0;
/// Height of a page's picture, in its widths. Longer pages are cut off.
const LONG: f32 = 1.414;
/// Room for the number.
const NUMBER: f32 = 18.0;

/// Draws it. `shown` is the page the user is at.
pub fn show(
    ui: &mut Ui,
    note: &Notebook,
    shown: Option<&ink::Id>,
    case: &PenCase,
    pictures: &mut Pictures,
    actions: &mut Vec<Action>,
) {
    let pages = note.pages();
    ui.strong(tr(match pages.len() {
        1 => "1 page".to_owned(),
        n => format!("{n} pages"),
    }));
    ui.add_space(4.0);
    // Nothing of what is being done is shown small, only what is on the page.
    let hand = Hand {
        case,
        drawing: None,
        typing: None,
        choice: None,
        wanted: None,
        is_menu_open: false,
    };
    ui.spacing_mut().item_spacing = Vec2::splat(GAP);
    let room = ui.available_width() - ui.spacing().scroll.allocated_width();
    let width = ((room - GAP) / COLUMNS as f32).floor().max(1.0);
    let size = vec2(width, width * LONG + NUMBER);
    egui::ScrollArea::vertical().auto_shrink(false).show_rows(
        ui,
        size.y,
        pages.len().div_ceil(COLUMNS),
        |ui, rows| {
            for row in rows {
                ui.horizontal(|ui| {
                    let first = row * COLUMNS;
                    let columns = pages.iter().enumerate().skip(first).take(COLUMNS);
                    for (index, page) in columns {
                        let (place, _) = ui.allocate_exact_size(size, Sense::hover());
                        let id = Id::unique(("small page", &page.id));
                        let button = ui.interact(place, id, Sense::click());
                        let is_shown = shown == Some(&page.id);
                        button.widget_info(|| {
                            let name = tr(format!("Go to page {}", index + 1));
                            egui::WidgetInfo::selected(Role::Button, true, is_shown, name)
                        });
                        if button.clicked() {
                            actions.push(Action::GoToPage(page.id.clone()));
                        }
                        if !ui.is_rect_visible(place) {
                            continue;
                        }
                        let paper = place.with_max_y(place.max.y - NUMBER);
                        let seen = ui.clip_rect();
                        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(paper));
                        ui.painter()
                            .rect_filled(paper, 0.0, ui.visuals().panel_fill);
                        ui.shrink_clip_rect(paper);
                        pen_view::draw_small(&ui, page, paper.min, width, &hand, |media, part| {
                            pictures.get(ui.ctx(), note, media, part)
                        });
                        let visuals = ui.visuals();
                        let (thick, color) = if is_shown || button.hovered() || button.has_focus() {
                            (2.0, visuals.hyperlink_color)
                        } else {
                            (1.0, visuals.widgets.noninteractive.bg_stroke.color)
                        };
                        ui.painter().rect_stroke(
                            paper,
                            0.0,
                            Stroke::new(thick, color),
                            StrokeKind::Inside,
                        );
                        let text = visuals.text_color();
                        let font = TextStyle::Small.resolve(ui.style());
                        let at = pos2(place.center().x, place.max.y);
                        ui.set_clip_rect(place.intersect(seen));
                        ui.painter()
                            .text(at, Align2::CENTER_BOTTOM, index + 1, font, text);
                    }
                });
            }
        },
    );
}
