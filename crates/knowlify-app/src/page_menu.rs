//! The menu with everything that can be done with a page of a pen note.

use egui::containers::menu::{MenuButton, MenuConfig};
use egui::{PopupCloseBehavior, Ui};
use knowlify_core::ink::{Background, Notebook, Page};

use crate::app::{Action, PageStep};
use crate::icons;
use crate::lang::tr;
use crate::pen_card::swatch;

/// Kinds of paper as the file calls them, as on the tablet.
const KINDS: [(&str, &str); 4] = [
    ("Blank", "blank"),
    ("Lines", "ruled"),
    ("Squares", "grid"),
    ("Dots", "dots"),
];

/// Distances between lines in 1/100 mm, as on the tablet.
const SPACINGS: [(&str, u32); 3] = [("Narrow", 500), ("Medium", 840), ("Wide", 1200)];

/// Colours of paper, as on the tablet.
const COLORS: [(&str, [u8; 3]); 9] = [
    ("Cream", [0xFB, 0xF3, 0xDC]),
    ("Yellow paper", [0xFF, 0xF1, 0xA8]),
    ("Pink", [0xFA, 0xDC, 0xE4]),
    ("Green paper", [0xDD, 0xF0, 0xD8]),
    ("Blue paper", [0xD9, 0xE8, 0xFA]),
    ("Gray", [0xE4, 0xE5, 0xE8]),
    ("Blackboard", [0x1F, 0x3D, 0x32]),
    ("Dark blue", [0x1B, 0x2A, 0x4A]),
    ("Black paper", [0, 0, 0]),
];

/// The button and its menu for `page` of `note`.
pub fn show(ui: &mut Ui, page: &Page, note: &Notebook, actions: &mut Vec<Action>) {
    let count = note.pages().len();
    let number = note.pages().iter().position(|p| p.id == page.id);
    let everywhere = egui::Id::unique("paper everywhere");
    // It stays open: papers are for trying out.
    let config = MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    let (button, menu) = MenuButton::from_button(icons::PAGE.button("Page"))
        .config(config)
        .ui(ui, |ui| {
            let mut act = |step| actions.push(Action::Page(page.id.clone(), step));
            ui.weak(tr(format!("Page {} of {count}", number.unwrap_or(0) + 1)));
            for (name, step, is_possible) in [
                ("New page", PageStep::Add, true),
                ("Move page up", PageStep::Up, number > Some(0)),
                ("Move page down", PageStep::Down, number < Some(count - 1)),
            ] {
                let button = egui::Button::new(tr(name));
                if ui.add_enabled(is_possible, button).clicked() {
                    act(step);
                    ui.close();
                }
            }
            ui.add_enabled_ui(count > 1, |ui| {
                let is_deleted = if page.items().next().is_none() {
                    ui.button(tr("Delete page")).clicked()
                } else {
                    let ask = ui.menu_button(tr("Delete page"), |ui| {
                        ui.button(tr("Delete with everything on it")).clicked()
                    });
                    ask.inner == Some(true)
                };
                if is_deleted {
                    act(PageStep::Delete);
                    ui.close();
                }
            });
            ui.separator();
            let mut all: bool = ui.data(|d| d.get_temp(everywhere)).unwrap_or(false);
            // The paper of a PDF page is not seen.
            ui.add_enabled_ui(all || !page.is_printed(), |ui| {
                if let Some(paper) = papers(ui, &page.background) {
                    act(PageStep::Paper {
                        paper,
                        everywhere: all,
                    });
                }
            });
            if ui.checkbox(&mut all, tr("On all pages")).changed() {
                ui.data_mut(|d| d.insert_temp(everywhere, all));
            }
            ui.separator();
            if ui.button(tr("Save note as Samsung Notes file…")).clicked() {
                actions.push(Action::SaveForSamsung);
                ui.close();
            }
        });
    button.on_hover_text(tr("Page and paper"));
    if menu.is_none() {
        // The next time it is about one page again.
        ui.data_mut(|d| d.remove::<bool>(everywhere));
    }
}

/// Lets the user change `old`; returns the paper that was clicked.
fn papers(ui: &mut Ui, old: &Background) -> Option<Background> {
    let mut new = None;
    ui.horizontal(|ui| {
        for (name, kind) in KINDS {
            if ui.selectable_label(old.kind == kind, tr(name)).clicked() {
                let paper = match kind {
                    "blank" => Background::blank(),
                    _ => Background::new(kind, old.spacing.unwrap_or(840)),
                };
                new = Some(paper.with_color(old.color));
            }
        }
    });
    if old.kind != "blank" {
        ui.horizontal(|ui| {
            for (name, spacing) in SPACINGS {
                let is_it = old.spacing == Some(spacing);
                if ui.selectable_label(is_it, tr(name)).clicked() {
                    let mut paper = old.clone();
                    paper.spacing = Some(spacing);
                    new = Some(paper);
                }
            }
        });
    }
    ui.horizontal(|ui| {
        if ui
            .selectable_label(old.color.is_none(), tr("Usual"))
            .clicked()
        {
            new = Some(old.clone().with_color(None));
        }
        for (name, [r, g, b]) in COLORS {
            let own = Some([r, g, b, 255]);
            if swatch(ui, &tr(name), [r, g, b], old.color == own, false).clicked() {
                new = Some(old.clone().with_color(own));
            }
        }
    });
    new
}
