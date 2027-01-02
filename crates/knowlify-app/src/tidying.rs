//! The menus and questions for tidying up, and the bin.

use egui::{Align, Key, Layout, ScrollArea, TextEdit, Ui};
use jiff::Timestamp;
use knowlify_core::path::NotePath;
use knowlify_core::vault::{Deleted, BIN_TIME};

use crate::app::{Action, App, Asked, Bin, Question, TidyStep};
use crate::lang::tr;
use crate::sorting::Sorting;
use crate::{folders, icons, look, pen_card};

const NAME_ID: &str = "tidy name";
const DAY: i64 = 24 * 60 * 60 * 1000;

/// Whether `id` is the field for a name.
pub fn is_field(id: egui::Id) -> bool {
    id == egui::Id::unique(NAME_ID)
}

fn ask(question: Question) -> Action {
    Action::Tidy(TidyStep::Ask(question))
}

/// What can be done with a note.
pub fn note_menu(ui: &mut Ui, app: &App, note: &NotePath, actions: &mut Vec<Action>) {
    let pin = if app.marks.is_pinned(note.as_str()) {
        "Unpin"
    } else {
        "Pin to the top"
    };
    for (name, action) in [
        (pin, Action::Pin(note.clone())),
        ("Rename…", ask(Question::NoteName(note.clone()))),
        ("Move…", ask(Question::NoteFolder(note.clone()))),
        ("Delete", Action::Tidy(TidyStep::Delete(note.clone()))),
    ] {
        if ui.button(tr(name)).clicked() {
            actions.push(action);
            ui.close();
        }
    }
}

/// What can be done with a folder.
pub fn folder_menu(ui: &mut Ui, app: &App, folder: &str, actions: &mut Vec<Action>) {
    let old = app.marks.color(folder);
    ui.menu_button(tr("Folder colour"), |ui| {
        ui.set_width(pen_card::WIDTH);
        let mut new = pen_card::swatches(ui, old, false).map(Some);
        if old.is_some() && ui.button(tr("Usual colour")).clicked() {
            new = Some(None);
        }
        if let Some(color) = new {
            actions.push(Action::ColorFolder(folder.to_owned(), color));
            ui.close();
        }
    });
    for (name, question) in [
        ("Rename folder…", Question::FolderName(folder.to_owned())),
        ("Delete folder…", Question::DeleteFolder(folder.to_owned())),
    ] {
        if ui.button(tr(name)).clicked() {
            actions.push(ask(question));
            ui.close();
        }
    }
}

/// The button with what can be done where the user is.
pub fn more(ui: &mut Ui, app: &App, actions: &mut Vec<Action>) {
    let button = egui::containers::menu::MenuButton::from_button(icons::MORE.button("More"));
    let (button, _) = button.ui(ui, |ui| {
        if ui.button(tr("New folder…")).clicked() {
            actions.push(ask(Question::NewFolder));
            ui.close();
        }
        ui.menu_button(tr("Sort"), |ui| {
            for (name, sorting) in Sorting::ALL {
                if ui.radio(app.sorting == sorting, tr(name)).clicked() {
                    actions.push(Action::Sort(sorting));
                    ui.close();
                }
            }
        });
        if let Some(folder) = app.folder.as_deref().filter(|f| !f.is_empty()) {
            folder_menu(ui, app, folder, actions);
        }
    });
    button.on_hover_text(tr("New folder, and more"));
}

/// Draws the question.
pub fn dialog(ctx: &egui::Context, app: &App, asked: &Asked, actions: &mut Vec<Action>) {
    let modal = egui::Modal::new(egui::Id::unique("tidy")).show(ctx, |ui| {
        ui.set_width(340.0);
        let answer = || Action::Tidy(TidyStep::Answer(String::new()));
        let button = match &asked.question {
            Question::NoteName(_) => named(ui, "Rename", asked, actions),
            Question::NewFolder => named(ui, "New folder", asked, actions),
            Question::FolderName(_) => named(ui, "Rename folder", asked, actions),
            Question::NoteFolder(note) => {
                ui.heading(tr(format!("Move {}", note.title())));
                places(ui, app, note, actions);
                None
            }
            Question::DeleteFolder(folder) => {
                ui.heading(tr(format!("Delete {}", folders::title(Some(folder)))));
                ui.label(tr(
                    "The notes in it and below it go into the bin for 30 days.",
                ));
                Some(("Delete folder", false))
            }
            Question::EmptyBin => {
                ui.heading(tr("Empty the bin"));
                ui.label(tr(
                    "All notes in the bin are deleted for good. They cannot be brought back.",
                ));
                Some(("Delete for good", false))
            }
        };
        if let Some(error) = &asked.error {
            ui.colored_label(ui.visuals().warn_fg_color, tr(error.as_str()));
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if let Some((name, is_entered)) = button {
                if ui.button(tr(name)).clicked() || is_entered {
                    actions.push(answer());
                }
            }
            if ui.button(tr("Cancel")).clicked() {
                actions.push(Action::Tidy(TidyStep::Cancel));
            }
        });
    });
    if modal.should_close() {
        actions.push(Action::Tidy(TidyStep::Cancel));
    }
}

/// Lets the user type a name. Returns the text of the button, and whether Enter was pressed.
fn named(
    ui: &mut Ui,
    title: &str,
    asked: &Asked,
    actions: &mut Vec<Action>,
) -> Option<(&'static str, bool)> {
    ui.heading(tr(title));
    let mut name = asked.name.clone();
    let field = TextEdit::singleline(&mut name)
        .id(egui::Id::unique(NAME_ID))
        .hint_text(tr("Name"))
        .desired_width(f32::INFINITY);
    let field = ui.add(field);
    if field.changed() {
        actions.push(Action::Tidy(TidyStep::Typed(name)));
    }
    let is_entered = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    if !field.has_focus() {
        field.request_focus();
    }
    Some(("OK", is_entered))
}

/// The folders that `note` can be moved to.
fn places(ui: &mut Ui, app: &App, note: &NotePath, actions: &mut Vec<Action>) {
    let all = app.folders.keys().map(String::as_str);
    let all: Vec<&str> = std::iter::once("")
        .chain(all)
        .filter(|folder| *folder != note.folder())
        .collect();
    if all.is_empty() {
        ui.label(tr(
            "There are no folders yet. \"New folder…\" is in the menu at the top right.",
        ));
        return;
    }
    let height = ui.spacing().interact_size.y;
    ScrollArea::vertical()
        .max_height(320.0)
        .show_rows(ui, height, all.len(), |ui, rows| {
            ui.set_width(ui.available_width());
            for folder in &all[rows] {
                let name = match *folder {
                    "" => tr("Not in a folder"),
                    folder => folder.replace('/', " › "),
                };
                let button = egui::Button::new(name).truncate();
                if ui.add(button.frame_when_inactive(false)).clicked() {
                    let answer = TidyStep::Answer((*folder).to_owned());
                    actions.push(Action::Tidy(answer));
                }
            }
        });
}

/// How many days a note deleted at the time `at` stays in the bin, counted at `now`.
fn days_left(at: i64, now: i64) -> i64 {
    let left = BIN_TIME - now.saturating_sub(at);
    (left.max(0) as u64).div_ceil(DAY as u64).min(30) as i64
}

/// Draws the bin instead of the tiles.
pub fn bin(ui: &mut Ui, bin: &Bin, actions: &mut Vec<Action>) {
    ui.add_space(14.0);
    let notes = bin.notes.as_deref().unwrap_or_default();
    ui.horizontal(|ui| {
        ui.heading(tr("Bin"));
        ui.weak(tr("Deleted notes stay here for 30 days."));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let button = egui::Button::new(tr("Empty the bin…"));
            if ui.add_enabled(!notes.is_empty(), button).clicked() {
                actions.push(ask(Question::EmptyBin));
            }
        });
    });
    ui.add_space(12.0);
    if notes.is_empty() {
        let text = match bin.notes {
            Some(_) => "The bin is empty.",
            None => "One moment…",
        };
        ui.centered_and_justified(|ui| ui.weak(tr(text)));
        return;
    }
    let now = Timestamp::now().as_millisecond();
    ScrollArea::vertical()
        .auto_shrink(false)
        .show_rows(ui, 56.0, notes.len(), |ui, rows| {
            for note in &notes[rows] {
                deleted(ui, note, now, actions);
            }
        });
}

fn deleted(ui: &mut Ui, note: &Deleted, now: i64, actions: &mut Vec<Action>) {
    let size = egui::vec2(ui.available_width(), 56.0);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        look::card(ui.style()).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.add_space(6.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let button = ui.button(tr("Put back"));
                let title = note.was.title();
                button.widget_info(|| {
                    let name = tr(format!("Put back {title}"));
                    egui::WidgetInfo::labeled(egui::Role::Button, true, name)
                });
                if button.clicked() {
                    actions.push(Action::Tidy(TidyStep::Restore(note.clone())));
                }
                ui.weak(tr(match days_left(note.at, now) {
                    1 => "1 day left".to_owned(),
                    n => format!("{n} days left"),
                }));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let mut text = egui::text::LayoutJob::default();
                    let font = egui::TextStyle::Body.resolve(ui.style());
                    let strong = ui.visuals().strong_text_color();
                    let weak = ui.visuals().weak_text_color();
                    let format = |color| egui::TextFormat::simple(font.clone(), color);
                    text.append(title, 0.0, format(strong));
                    text.append(note.was.folder(), 12.0, format(weak));
                    ui.add(egui::Label::new(text).truncate());
                });
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_in_the_bin_are_counted_down() {
        assert_eq!(days_left(0, 0), 30);
        assert_eq!(days_left(0, 1), 30);
        assert_eq!(days_left(0, DAY), 29);
        assert_eq!(days_left(0, 30 * DAY - 1), 1);
        assert_eq!(days_left(0, 99 * DAY), 0);
        assert_eq!(days_left(5 * DAY, 0), 30, "a clock that was wrong");
    }
}
