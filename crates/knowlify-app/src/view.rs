//! Drawing the window. Changes nothing: returns what the user asked for.

use std::borrow::Cow;

use egui::text::{CCursor, CCursorRange};
use egui::{
    Align, Key, KeyboardShortcut, Layout, Modifiers, Rect, RichText, Role, TextEdit, UiBuilder,
    Vec2, WidgetInfo,
};
use knowlify_core::path::{NoteKind, NotePath};
use knowlify_core::settings::Language;

use crate::app::{Action, App, Import, NewNote, OpenNote, OpenPen, Problem, TidyStep};
use crate::claude::Claude;
use crate::insert::Source;
use crate::lang::tr;
use crate::pen_case::Held;
use crate::{
    devices_page, folders, icons, large, lasso, look, monitor, page_menu, page_strip, pen_card,
    pen_view, tidying, tiles, typing,
};

const SEARCH_ID: &str = "search";
const NEW_NOTE_ID: &str = "new note name";

/// Draws the window.
pub fn draw(ui: &mut egui::Ui, app: &App) -> Vec<Action> {
    let mut actions = Vec::new();
    egui_extras::install_image_loaders(ui.ctx()); // Does nothing after the first time.
    shortcuts(ui.ctx(), app, &mut actions);
    look::paint_back(ui);
    let area = look::area(ui.style());
    if app.notice.is_some() || app.scanned.is_some_and(|unread| unread > 0) {
        egui::Panel::bottom("messages")
            .frame(area)
            .show_separator_line(false)
            .show(ui, |ui| messages(ui, app));
    } else {
        // Whatever comes next keeps its id, or menus would close when a message appears.
        ui.skip_ahead_auto_ids(1);
    }
    // An open note has the whole window, as on the tablet.
    let is_home = app.current.is_none() && app.pen.is_none();
    if app.vault.is_some() && is_home {
        let side = if app.is_side_open {
            egui::Panel::left("folders").default_size(250.0)
        } else {
            egui::Panel::left("rail").exact_size(80.0).resizable(false)
        };
        side.frame(look::card(ui.style()).outer_margin(10))
            .show_separator_line(false)
            .show(ui, |ui| sidebar(ui, app, &mut actions));
    }
    egui::CentralPanel::default()
        .frame(area)
        .show(ui, |ui| match (&app.vault, &app.current) {
            (None, _) => welcome(ui, &mut actions),
            (Some(_), Some(path)) => {
                if let Some(note) = app.shown() {
                    editor(ui, app, path, note, &mut actions);
                }
            }
            (Some(_), None) if app.pen.is_some() => {
                if let (Some(path), Some(note)) = (&app.pen, app.shown_pen()) {
                    pen_note(ui, app, path, note, &mut actions);
                }
            }
            (Some(_), None) => match &app.bin {
                Some(bin) => tidying::bin(ui, bin, &mut actions),
                None => home(ui, app, &mut actions),
            },
        });
    if let Some(new) = &app.new_note {
        new_note(ui.ctx(), new, &mut actions);
    }
    if let Some(asked) = &app.asked {
        tidying::dialog(ui.ctx(), app, asked, &mut actions);
    }
    if let Some(path) = &app.confirm_close {
        close_dialog(ui.ctx(), path, &mut actions);
    }
    if let Some(claude) = &app.claude {
        claude_dialog(ui.ctx(), claude, &mut actions);
    }
    if app.show_settings {
        settings_dialog(ui.ctx(), app.language, &mut actions);
    }
    if let (Some(page), Some(state)) = (&app.devices_page, &app.devices) {
        devices_page::show(ui.ctx(), page, state, &mut actions);
    }
    if let Some(import) = &app.import {
        import_dialog(ui.ctx(), import, &mut actions);
    }
    if let Some(report) = &app.samsung_report {
        samsung_dialog(ui.ctx(), report, &mut actions);
    }
    if let Some(unsaved) = app.blocking_leave() {
        leave_dialog(ui.ctx(), app, &unsaved, &mut actions);
    }
    actions
}

/// Keyboard shortcuts. They are taken before the text fields see them, so the text field's own
/// undo (which does not know about switching notes) never runs in the editor.
fn shortcuts(ctx: &egui::Context, app: &App, actions: &mut Vec<Action>) {
    // It takes back typed words itself.
    let typing = app.shown_pen().and_then(|open| open.typing.as_ref());
    let typing = typing.map(typing::Typing::field);
    let ctrl = |key| KeyboardShortcut::new(Modifiers::COMMAND, key);
    let redo = KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
    let in_other_field = ctx.memory(|m| {
        m.focused().is_some_and(|id| {
            id == egui::Id::unique(SEARCH_ID)
                || id == egui::Id::unique(NEW_NOTE_ID)
                || devices_page::is_field(id)
                || tidying::is_field(id)
                || typing == Some(id)
        })
    });
    if ctx.memory(|m| m.top_modal_layer().is_some()) {
        return; // First the question must be answered.
    }
    let marked = app.current.as_ref().and_then(|path| marked(ctx, path));
    let extract = KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::N);
    ctx.input_mut(|i| {
        // Before Ctrl+N, which would take it, too.
        if app.current.is_some() && i.consume_shortcut(&extract) {
            actions.extend(marked.map(Action::Extract));
        }
        if !in_other_field && (app.current.is_some() || app.pen.is_some()) {
            if i.consume_shortcut(&redo) || i.consume_shortcut(&ctrl(Key::Y)) {
                actions.push(Action::Redo);
            }
            if i.consume_shortcut(&ctrl(Key::Z)) {
                actions.push(Action::Undo);
            }
        }
        if i.consume_shortcut(&ctrl(Key::S)) {
            actions.push(Action::Save);
        }
        if i.consume_shortcut(&ctrl(Key::N)) {
            actions.push(Action::NewNote(NoteKind::Pen));
        }
        if app.pen.is_some() && i.consume_key(Modifiers::NONE, Key::F11) {
            actions.push(Action::FullScreen(!app.is_full));
        }
        if i.consume_key(Modifiers::NONE, Key::F5) {
            actions.push(Action::Refresh);
        }
    });
    if ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::ArrowLeft)) {
        actions.push(Action::Home);
    }
    if ctx.input_mut(|i| i.consume_shortcut(&ctrl(Key::F))) {
        // The search is above the tiles.
        actions.push(Action::Home);
        ctx.memory_mut(|m| m.request_focus(egui::Id::unique(SEARCH_ID)));
    }
}

fn welcome(ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.3);
        ui.heading(tr("Welcome to Knowlify"));
        ui.label(tr(
            "Your notes are ordinary Markdown files in a folder of your choice.",
        ));
        ui.add_space(12.0);
        if ui.button(tr("Open folder…")).clicked() {
            actions.push(Action::PickFolder);
        }
    });
}

/// What went wrong.
fn messages(ui: &mut egui::Ui, app: &App) {
    let warn = ui.visuals().warn_fg_color;
    if let Some(n) = app.scanned.filter(|n| *n > 0) {
        ui.colored_label(warn, tr(format!("{n} files or folders could not be read")));
    }
    if let Some(notice) = &app.notice {
        ui.colored_label(warn, tr(notice.as_str()));
    }
}

fn sidebar(ui: &mut egui::Ui, app: &App, actions: &mut Vec<Action>) {
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let (name, what) = if app.is_side_open {
            ("Hide folders", "Only the signs")
        } else {
            ("Show folders", "All folders and names")
        };
        let button = ui.add(icons::MENU.button(name));
        if button.on_hover_text(tr(what)).clicked() {
            actions.push(Action::ToggleSide);
        }
        if app.is_side_open {
            ui.heading("Knowlify");
        }
    });
    ui.add_space(8.0);
    let is_bin = app.bin.is_some();
    let folder = app.folder.as_deref().filter(|_| !is_bin);
    // Without the tree, this row stands for all folders.
    let is_inside = !app.is_side_open && folder.is_some();
    let all = Action::ShowFolder(None);
    let outermost = Action::ShowFolder(Some(String::new()));
    for (icon, name, count, is_chosen, action) in [
        (
            icons::NOTES,
            "All notes",
            Some(app.all),
            !is_bin && folder.is_none(),
            all,
        ),
        (
            icons::BIN,
            "Bin",
            None,
            is_bin,
            Action::Tidy(TidyStep::ShowBin),
        ),
        (
            icons::FOLDER,
            "Folders",
            None,
            folder == Some("") || is_inside,
            outermost,
        ),
    ] {
        let row = folders::Row {
            color: None,
            icon,
            name,
            count,
            is_chosen,
        };
        if row.show(ui).clicked() {
            actions.push(action);
        }
    }
    // Without a state nothing can be remembered, as in the demo.
    let has_devices = app.devices.is_some();
    let root = app.vault.as_ref().map(|root| root.display().to_string());
    let rows = [
        (
            icons::DEVICES,
            "Devices…",
            tr("Keep the notes alike on your tablet and computers"),
            has_devices.then_some(Action::ShowDevices),
        ),
        (
            icons::IMPORT,
            "Import…",
            tr("Bring in notes from Samsung Notes"),
            Some(Action::PickImport),
        ),
        (
            icons::OPEN,
            "Open folder…",
            root.unwrap_or_default(),
            Some(Action::PickFolder),
        ),
        (
            icons::CHAT,
            "Claude Code…",
            tr("Let Claude Code use your notes"),
            Some(Action::ShowClaude),
        ),
        (
            icons::SETTINGS,
            "Settings…",
            String::new(),
            Some(Action::ShowSettings),
        ),
    ];
    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        for (icon, name, hint, action) in rows.into_iter().rev() {
            let Some(action) = action else { continue };
            let row = folders::Row {
                color: None,
                icon,
                name,
                count: None,
                is_chosen: false,
            };
            let mut row = row.show(ui);
            if !hint.is_empty() {
                row = row.on_hover_text(hint);
            }
            if row.clicked() {
                actions.push(action);
            }
        }
        ui.separator();
        if app.is_side_open {
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                folders::tree(ui, app, actions);
            });
        }
    });
}

/// The notes of the chosen folder as tiles, with the search above them.
fn home(ui: &mut egui::Ui, app: &App, actions: &mut Vec<Action>) {
    let whole = ui.max_rect();
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        ui.heading(folders::title(app.folder.as_deref()));
        ui.weak(tr(match app.listed.len() {
            1 => "1 note".to_owned(),
            n => format!("{n} notes"),
        }));
        if app.scanned.is_none() {
            ui.spinner().on_hover_text(tr("Reading the folder…"));
        } else {
            // Or an open menu would close when the folder was read.
            ui.skip_ahead_auto_ids(1);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let plain = ui.add(icons::TEXT.button("New text file"));
            let what = "New text file: plain words in a .md file, for Obsidian and Claude Code";
            if plain.on_hover_text(tr(what)).clicked() {
                actions.push(Action::NewNote(NoteKind::Text));
            }
            tidying::more(ui, app, actions);
            search(ui, app, actions);
        });
    });
    if let Some(folder) = app.folder.as_deref().filter(|f| !f.is_empty()) {
        ui.add_space(6.0);
        folders::way(ui, folder, actions);
    }
    ui.add_space(12.0);
    if !app.listed.is_empty() || folders::has_tiles(app) {
        tiles::show(ui, app, actions);
    } else if app.scanned.is_some() {
        ui.centered_and_justified(|ui| {
            ui.weak(tr(if app.all == 0 {
                "Create your first note with the pencil at the bottom right."
            } else {
                "Nothing found."
            }));
        });
    }
    new_note_button(ui, whole, actions);
}

fn search(ui: &mut egui::Ui, app: &App, actions: &mut Vec<Action>) {
    /// Room for the magnifier.
    const SIGN: i8 = 36;
    let mut search = app.search.clone();
    let field = TextEdit::singleline(&mut search)
        .id(egui::Id::unique(SEARCH_ID))
        .hint_text(tr("Search words or #tags"))
        .frame(
            egui::Frame::new()
                .fill(ui.visuals().window_fill)
                .corner_radius(18)
                .inner_margin(egui::Margin {
                    left: SIGN,
                    right: 14,
                    top: 9,
                    bottom: 9,
                }),
        )
        .desired_width(220.0);
    let field = ui.add(field);
    let place = field.rect;
    let sign = egui::pos2(place.left() + f32::from(SIGN) / 2.0, place.center().y);
    let sign = Rect::from_center_size(sign, Vec2::splat(18.0));
    icons::SEARCH.paint(ui, sign, ui.visuals().weak_text_color());
    if field.changed() {
        actions.push(Action::Search(search));
    }
}

/// The round button over the tiles, at the bottom right of `whole`.
fn new_note_button(ui: &mut egui::Ui, whole: Rect, actions: &mut Vec<Action>) {
    const SIZE: f32 = 56.0;
    let center = whole.right_bottom() - Vec2::splat(SIZE / 2.0 + 14.0);
    let place = Rect::from_center_size(center, Vec2::splat(SIZE));
    let button = ui.interact(place, egui::Id::unique("new"), egui::Sense::click());
    button.widget_info(|| WidgetInfo::labeled(Role::Button, true, tr("New note")));
    let visuals = ui.visuals();
    let (fill, sign) = look::accent(visuals);
    let grown = if button.hovered() || button.has_focus() {
        2.0
    } else {
        0.0
    };
    let shadow = visuals.popup_shadow.as_shape(place, SIZE / 2.0);
    ui.painter().add(shadow);
    ui.painter().circle_filled(center, SIZE / 2.0 + grown, fill);
    icons::EDIT.paint(ui, Rect::from_center_size(center, Vec2::splat(24.0)), sign);
    let what = "New note: draw, write and type (Ctrl+N)";
    if button.on_hover_text(tr(what)).clicked() {
        actions.push(Action::NewNote(NoteKind::Pen));
    }
}

fn back(ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    let button = ui.add(icons::BACK.button("Back"));
    if button
        .on_hover_text(tr("Back to the notes (Alt+Left)"))
        .clicked()
    {
        actions.push(Action::Home);
    }
}

fn pen_note(
    ui: &mut egui::Ui,
    app: &App,
    path: &NotePath,
    open: &OpenPen,
    actions: &mut Vec<Action>,
) {
    let state = state(ui, open.problem.is_some(), open.saving, open.is_dirty());
    let changes = (open.note.can_undo(), open.note.can_redo());
    // Asked now: a click beside a menu closes it before the page is drawn.
    let is_menu_open = egui::Popup::is_any_open(ui.ctx());
    // The ink as it looks on the paper.
    let dark = ui.visuals().dark_mode;
    let page = pen_view::page_in_view(ui, &open.note);
    let dark = page.map_or(dark, |page| pen_view::is_dark(page, dark));
    // A failed save is shown whatever else is hidden.
    let has_header = !app.is_full || open.problem.is_some();
    let more = |ui: &mut egui::Ui, actions: &mut Vec<Action>| {
        let button = ui.add(icons::FULL.button("Full screen"));
        if button.on_hover_text(tr("Full screen (F11)")).clicked() {
            actions.push(Action::FullScreen(true));
        }
        let button = icons::PAGES.button("All pages").selected(app.has_strip);
        let button = ui.add(button.frame_when_inactive(app.has_strip));
        if button.on_hover_text(tr("All pages, small")).clicked() {
            actions.push(Action::ToggleStrip);
        }
        if let Some(page) = page {
            page_menu::show(ui, page, &open.note, actions);
            let button = ui.add(icons::PICTURE.button("Insert"));
            if button
                .on_hover_text(tr("Insert pictures or PDFs"))
                .clicked()
            {
                insert(ui, Source::Ask, actions);
            }
            ui.separator();
        }
    };
    if has_header {
        header(ui, path, state, changes, actions, more);
    }
    look::card(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            if app.is_full {
                let button = ui.add(icons::NOT_FULL.button("Leave full screen"));
                if button
                    .on_hover_text(tr("Leave full screen (F11)"))
                    .clicked()
                {
                    actions.push(Action::FullScreen(false));
                }
                ui.separator();
            }
            pen_card::toolbar(ui, &app.pen_case, page, dark, actions);
            if app.pen_case.held == Held::Text {
                ui.separator();
                typing::tools(ui, open.typing.as_ref(), actions);
            }
            if app.pen_case.held == Held::Lasso {
                ui.separator();
                let chosen = app.choice.as_ref().and_then(|choice| {
                    let pages = open.note.pages();
                    let page = pages.into_iter().find(|p| p.id == choice.page)?;
                    Some((page, choice))
                });
                let copied = app.clip.as_ref().map(|clip| clip.text.as_str());
                lasso::tools(ui, &app.pen_case, chosen, copied, page, dark, actions);
            }
        });
    });
    if let Some(problem) = &open.problem {
        let again = [("Try again", Action::Save)];
        banner(ui, problem, &again, actions);
    }
    ui.add_space(4.0);
    take_files(ui, is_menu_open, actions);
    let hand = pen_view::Hand {
        case: &app.pen_case,
        drawing: app.drawing.as_ref(),
        typing: open.typing.as_ref(),
        choice: app.choice.as_ref(),
        wanted: app.wanted_page.take(),
        is_menu_open,
    };
    let pictures = &mut app.pictures.borrow_mut();
    pictures.begin(ui.ctx(), path);
    let whole = ui.available_rect_before_wrap();
    let strip = (app.has_strip && whole.width() > 2.5 * page_strip::WIDTH)
        .then(|| whole.with_max_x(whole.left() + page_strip::WIDTH));
    let rest = strip.map_or(whole, |strip| whole.with_min_x(strip.right() + 8.0));
    // Before the small pages: its pictures are needed first.
    let mut pages = ui.new_child(UiBuilder::new().id_salt("pages").max_rect(rest));
    pen_view::show(&mut pages, path, &open.note, pictures, &hand, actions);
    if let Some(strip) = strip {
        let mut ui = ui.new_child(UiBuilder::new().id_salt("small pages").max_rect(strip));
        look::card(ui.style()).show(&mut ui, |ui| {
            ui.set_min_size(ui.available_size());
            let shown = page.map(|page| &page.id);
            page_strip::show(ui, &open.note, shown, &app.pen_case, pictures, actions);
        });
    }
    let is_asking = ui.ctx().memory(|m| m.top_modal_layer().is_some());
    let is_busy = is_asking || is_menu_open || open.typing.is_some() || app.choice.is_some();
    if app.is_full && !is_busy && app.drawing.is_none() {
        let leaves = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        if leaves {
            actions.push(Action::FullScreen(false));
        }
    }
}

/// Puts something into the shown pen note, at the middle of the window.
fn insert(ui: &egui::Ui, source: Source, actions: &mut Vec<Action>) {
    let middle = lasso::middle(ui);
    actions.extend(middle.map(|(page, middle)| Action::Insert(source, page, middle)));
}

/// Inserts files dropped on the window and a picture that is pasted.
fn take_files(ui: &egui::Ui, is_menu_open: bool, actions: &mut Vec<Action>) {
    if is_menu_open || ui.ctx().memory(|m| m.top_modal_layer().is_some()) {
        return;
    }
    let dropped = ui.input(|i| i.raw.dropped_files.clone());
    let files: Vec<_> = dropped.into_iter().map(|f| f.path().to_owned()).collect();
    if !files.is_empty() {
        insert(ui, Source::Files(files), actions);
    }
    if ui.ctx().text_edit_focused() {
        return; // Pasting means that field, which takes only text.
    }
    let pasted = ui.input(|i| {
        let mut images = i.events.iter().filter_map(|event| match event {
            egui::Event::PasteImage(image) => Some(image.clone()),
            _ => None,
        });
        images.next()
    });
    if let Some(image) = pasted {
        insert(ui, Source::Image(image), actions);
    }
}

/// How saving stands, and its colour.
fn state(ui: &egui::Ui, failed: bool, saving: bool, dirty: bool) -> RichText {
    let (state, color) = match (failed, saving, dirty) {
        (true, ..) => ("Not saved", ui.visuals().warn_fg_color),
        (_, true, _) => ("Saving…", ui.visuals().weak_text_color()),
        (_, _, true) => ("Unsaved", ui.visuals().text_color()),
        _ => ("Saved", ui.visuals().weak_text_color()),
    };
    RichText::new(tr(state)).color(color)
}

/// The top of an open note. `changes`: whether there is something to undo and redo. `more` draws other
/// buttons at the right.
fn header(
    ui: &mut egui::Ui,
    path: &NotePath,
    state: RichText,
    changes: (bool, bool),
    actions: &mut Vec<Action>,
    more: impl FnOnce(&mut egui::Ui, &mut Vec<Action>),
) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        back(ui, actions);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // On a plate of their own, so that they stand out from the background.
            look::card(ui.style())
                .inner_margin(egui::Margin::symmetric(6, 2))
                .show(ui, |ui| {
                    let strong = ui.visuals().strong_text_color();
                    ui.visuals_mut().widgets.inactive.fg_stroke.color = strong;
                    more(ui, actions);
                    for (icon, name, hint, is_possible, action) in [
                        (icons::REDO, "Redo", "Ctrl+Y", changes.1, Action::Redo),
                        (icons::UNDO, "Undo", "Ctrl+Z", changes.0, Action::Undo),
                    ] {
                        let button = ui.add_enabled(is_possible, icon.button(name));
                        if button
                            .on_hover_text(tr(format!("{name} ({hint})")))
                            .clicked()
                        {
                            actions.push(action);
                        }
                    }
                });
            ui.add_space(4.0);
            ui.label(state);
            // What is left is for the title.
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let title = RichText::new(path.title()).heading().size(21.0).strong();
                ui.add(egui::Label::new(title).truncate());
            });
        });
    });
}

fn editor_id(path: &NotePath) -> egui::Id {
    egui::Id::unique(("editor", path.as_str()))
}

/// Nothing in the note is marked any more, because its text may be another one now.
pub fn unmark(ctx: &egui::Context, path: &NotePath) {
    let id = editor_id(path);
    if let Some(mut state) = TextEdit::load_state(ctx, id) {
        let range = state.cursor.char_range();
        let range = range.map(|range| CCursorRange::one(range.primary));
        state.cursor.set_char_range(range);
        state.store(ctx, id);
    }
}

/// Which characters of the note are marked.
fn marked(ctx: &egui::Context, path: &NotePath) -> Option<std::ops::Range<usize>> {
    let state = TextEdit::load_state(ctx, editor_id(path))?;
    let range = state.cursor.char_range()?.as_sorted_char_range();
    let range = range.start.0..range.end.0;
    (!range.is_empty()).then_some(range)
}

fn editor(
    ui: &mut egui::Ui,
    app: &App,
    path: &NotePath,
    note: &OpenNote,
    actions: &mut Vec<Action>,
) {
    let state = state(ui, note.problem.is_some(), note.saving, note.doc.is_dirty());
    let changes = (note.doc.can_undo(), note.doc.can_redo());
    let marked = marked(ui.ctx(), path);
    header(ui, path, state, changes, actions, |ui, actions| {
        let button = icons::EXTRACT.button("New note from the marked text");
        let button = ui.add_enabled(marked.is_some(), button);
        let hint = "New note from the marked text, with a link to it here (Ctrl+Shift+N)";
        let button = button.on_hover_text(tr(hint));
        let button = button
            .on_disabled_hover_text(tr("Mark some text first: it becomes a new, linked note"));
        if let Some(marked) = marked.filter(|_| button.clicked()) {
            actions.push(Action::Extract(marked));
        }
        ui.separator();
    });
    if let Some(problem) = &note.problem {
        problem_banner(ui, problem, actions);
    }
    ui.add_space(8.0);
    // One id per note: cursor and scroll position belong to the note.
    let id = editor_id(path);
    if note.doc.text().len() > large::MAX_EDITED {
        let (text, state) = (note.doc.text(), note.doc.state());
        large::show(ui, id, text, state, &mut note.rows.borrow_mut(), actions);
        return;
    }
    egui::ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink(false)
        .show(ui, |ui| {
            if let Some(cursor) = app.cursor {
                let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                let range = CCursorRange::one(CCursor::new(cursor));
                state.cursor.set_char_range(Some(range));
                state.store(ui.ctx(), id);
                ui.memory_mut(|m| m.request_focus(id));
            }
            // Only copied if the user really changes something.
            let mut text = Cow::Borrowed(note.doc.text());
            let field = TextEdit::multiline(&mut text)
                .id(id)
                .font(egui::FontId::proportional(16.0))
                .frame(egui::Frame::NONE)
                .hint_text(tr("Write something…"))
                .lock_focus(true)
                .desired_width(f32::INFINITY)
                .min_size(ui.available_size());
            if ui.add(field).changed() {
                actions.push(Action::Edit(text.into_owned()));
            }
        });
}

fn problem_banner(ui: &mut egui::Ui, problem: &Problem, actions: &mut Vec<Action>) {
    let (text, buttons): (&str, &[(&str, Action)]) = match problem {
        Problem::Changed(_) => (
            "Another program changed this note while you were writing.",
            &[
                ("Keep both", Action::SaveAsCopy),
                ("Use the other version", Action::UseDiskVersion),
                ("Use my version", Action::Overwrite),
            ],
        ),
        Problem::Missing => (
            "The file of this note was deleted or moved.",
            &[
                ("Save it again", Action::WriteAgain),
                ("Close note", Action::CloseNote),
            ],
        ),
        Problem::Failed(reason) => (
            reason,
            &[
                ("Try again", Action::Save),
                ("Save as copy", Action::SaveAsCopy),
            ],
        ),
    };
    banner(ui, text, buttons, actions);
}

pub fn banner(
    ui: &mut egui::Ui,
    text: &str,
    buttons: &[(&str, Action)],
    actions: &mut Vec<Action>,
) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(ui.visuals().warn_fg_color, tr(text));
            for (label, action) in buttons {
                if ui.button(tr(*label)).clicked() {
                    actions.push(action.clone());
                }
            }
        });
    });
}

fn new_note(ctx: &egui::Context, new: &NewNote, actions: &mut Vec<Action>) {
    let modal = egui::Modal::new(egui::Id::unique("new note")).show(ctx, |ui| {
        ui.heading(tr(match new.kind {
            NoteKind::Text => "New text file",
            NoteKind::Pen => "New note",
        }));
        ui.label(tr("Name (use / for folders, e.g. Projects/Idea):"));
        let mut name = new.name.clone();
        let field = ui.add(TextEdit::singleline(&mut name).id(egui::Id::unique(NEW_NOTE_ID)));
        if field.changed() {
            actions.push(Action::NewNoteName(name));
        }
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if !field.has_focus() {
            field.request_focus();
        }
        if let Some(error) = &new.error {
            ui.colored_label(ui.visuals().warn_fg_color, tr(error.as_str()));
        }
        ui.horizontal(|ui| {
            if ui.button(tr("Create")).clicked() || enter {
                actions.push(Action::CreateNote);
            }
            if ui.button(tr("Cancel")).clicked() {
                actions.push(Action::CancelNewNote);
            }
        });
    });
    if modal.should_close() {
        actions.push(Action::CancelNewNote);
    }
}

fn close_dialog(ctx: &egui::Context, path: &NotePath, actions: &mut Vec<Action>) {
    let modal = egui::Modal::new(egui::Id::unique("close note")).show(ctx, |ui| {
        ui.heading(tr("This note has unsaved text"));
        ui.label(format!("• {path}"));
        ui.label(tr(
            "Its file is gone. If you close the note now, the text is lost.",
        ));
        ui.horizontal(|ui| {
            if ui.button(tr("Go back")).clicked() {
                actions.push(Action::CloseCancel);
            }
            if ui.button(tr("Close without saving")).clicked() {
                actions.push(Action::CloseAnyway);
            }
        });
    });
    if modal.should_close() {
        actions.push(Action::CloseCancel);
    }
}

fn claude_dialog(ctx: &egui::Context, claude: &Claude, actions: &mut Vec<Action>) {
    let modal = egui::Modal::new(egui::Id::unique("claude")).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.heading(tr("Claude Code"));
        let (text, buttons): (String, &[(&str, Action)]) = match claude {
            Claude::Ask => (
                "Claude Code on this computer can then search, read, write and change your notes. It \
                 cannot delete or rename them.\n\nWhat Claude reads is sent to Anthropic, like \
                 everything you write to Claude."
                    .to_owned(),
                &[
                    ("Connect", Action::ConnectClaude),
                    ("Cancel", Action::CloseClaude),
                ],
            ),
            Claude::Connecting => ("Connecting…".to_owned(), &[("Close", Action::CloseClaude)]),
            Claude::Done(Ok(())) => (
                "Connected. Start Claude Code anew and ask it about your notes.".to_owned(),
                &[("Close", Action::CloseClaude)],
            ),
            Claude::Done(Err(reason)) => (
                format!("That did not work. {reason}"),
                &[
                    ("Try again", Action::ConnectClaude),
                    ("Close", Action::CloseClaude),
                ],
            ),
        };
        ui.label(tr(text));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for (label, action) in buttons {
                if ui.button(tr(*label)).clicked() {
                    actions.push(action.clone());
                }
            }
        });
    });
    if modal.should_close() {
        actions.push(Action::CloseClaude);
    }
}

fn settings_dialog(ctx: &egui::Context, language: Option<Language>, actions: &mut Vec<Action>) {
    let modal = egui::Modal::new(egui::Id::unique("settings")).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.heading(tr("Settings"));
        ui.horizontal(|ui| {
            ui.label(tr("Language"));
            for (name, choice) in [
                ("As the system", None),
                ("English", Some(Language::English)),
                ("Deutsch", Some(Language::German)),
            ] {
                if ui.selectable_label(language == choice, tr(name)).clicked() {
                    actions.push(Action::Speak(choice));
                }
            }
        });
        ui.separator();
        let mut on = monitor::is_on();
        if ui.checkbox(&mut on, tr("Let Timesaver measure Knowlify")).changed() {
            actions.push(Action::Monitor(on));
        }
        ui.weak(tr("Helps to find out why something is slow. It measures only while Timesaver is open on this \
             computer. Your notes are not passed on, only how long the work takes."));
        ui.add_space(4.0);
        if ui.button(tr("Close")).clicked() {
            actions.push(Action::CloseSettings);
        }
    });
    if modal.should_close() {
        actions.push(Action::CloseSettings);
    }
}

fn import_dialog(ctx: &egui::Context, import: &Import, actions: &mut Vec<Action>) {
    let modal = egui::Modal::new(egui::Id::unique("import")).show(ctx, |ui| {
        ui.set_width(440.0);
        ui.heading(tr("Import from Samsung Notes"));
        if import.waiting() > 0 {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr(format!(
                    "{} files to go, please wait…",
                    import.waiting()
                )));
            });
        }
        let complete = import.done.iter().filter(|(_, lost)| lost.is_empty());
        match (import.done.len(), complete.count()) {
            (0, _) => {}
            (all, complete) => {
                ui.label(tr(format!(
                    "{all} imported into the folder “Samsung Notes”, {complete} of them completely."
                )));
            }
        }
        let list = egui::ScrollArea::vertical().max_height(300.0);
        list.show(ui, |ui| {
            for (file, reason) in &import.failed {
                let text = tr(format!("{file}: {reason}"));
                ui.colored_label(ui.visuals().warn_fg_color, text);
            }
            for (path, lost) in import.done.iter().filter(|(_, lost)| !lost.is_empty()) {
                let lost: Vec<String> =
                    lost.iter().map(|(what, n)| tr(what.describe(*n))).collect();
                ui.label(tr(format!("{}: without {}", path.title(), lost.join(", "))));
            }
        });
        if import.waiting() == 0 {
            ui.label(tr(
                "Keep the notes in Samsung Notes until you have checked them here.",
            ));
            ui.add_space(4.0);
            if ui.button(tr("Close")).clicked() {
                actions.push(Action::CloseImport);
            }
        }
    });
    if modal.should_close() {
        actions.push(Action::CloseImport);
    }
}

fn samsung_dialog(ctx: &egui::Context, report: &str, actions: &mut Vec<Action>) {
    let modal = egui::Modal::new(egui::Id::unique("samsung file")).show(ctx, |ui| {
        ui.set_width(440.0);
        ui.heading(tr("Samsung Notes file"));
        ui.label(tr(report));
        ui.add_space(4.0);
        if ui.button(tr("Close")).clicked() {
            actions.push(Action::CloseSamsungFile);
        }
    });
    if modal.should_close() {
        actions.push(Action::CloseSamsungFile);
    }
}

fn leave_dialog(ctx: &egui::Context, app: &App, unsaved: &[&NotePath], actions: &mut Vec<Action>) {
    egui::Modal::new(egui::Id::unique("leave")).show(ctx, |ui| {
        ui.heading(tr("Some notes are not saved"));
        for path in unsaved.iter().take(10) {
            let gone = app
                .notes
                .get(*path)
                .is_some_and(|n| matches!(n.problem, Some(Problem::Missing)));
            ui.label(if gone {
                tr(format!("• {path} (deleted; “Try again” writes it again)"))
            } else {
                format!("• {path}")
            });
        }
        if unsaved.len() > 10 {
            ui.label(tr(format!("… and {} more", unsaved.len() - 10)));
        }
        ui.horizontal(|ui| {
            if ui.button(tr("Go back")).clicked() {
                actions.push(Action::LeaveCancel);
            }
            if ui.button(tr("Try again")).clicked() {
                actions.push(Action::LeaveRetry);
            }
            if ui.button(tr("Close without saving")).clicked() {
                actions.push(Action::LeaveAnyway);
            }
        });
    });
}
