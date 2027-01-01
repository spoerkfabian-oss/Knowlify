//! Very large texts: the text field would need about 250 times their size in memory, so they are only
//! shown, and only the rows in view are drawn.

use eframe::egui;

use crate::app::Action;

/// Texts with more bytes than this are shown, but not edited.
pub const MAX_EDITED: usize = 5 * 1024 * 1024;

/// A longer line goes on in the next row, at the latest after this many bytes.
const ROW: usize = 110;

/// Why a paste did nothing.
pub const TOO_MUCH: &str =
    "The copied text is too large to paste (more than 5 MB). Save it as a .md file in your \
     notes folder instead; then you can read it here.";

/// Keeps very large copied texts away from the text fields, which would lay them out before anyone could look
/// at them. Returns whether there was one.
pub fn refuse_paste(ctx: &egui::Context) -> bool {
    let is_too_large =
        |event: &egui::Event| matches!(event, egui::Event::Paste(text) if text.len() > MAX_EDITED);
    ctx.input_mut(|input| {
        let before = input.events.len();
        input.events.retain(|event| !is_too_large(event));
        input.events.len() < before
    })
}

/// Where the rows of a text begin, for one state of the text.
#[derive(Debug, Default)]
pub struct Rows {
    of: Option<u64>,
    starts: Vec<usize>,
}

impl Rows {
    /// Finds the rows again if `text` is no longer the one of `state`.
    fn update(&mut self, text: &str, state: u64) {
        if self.of != Some(state) {
            self.of = Some(state);
            self.starts = starts(text);
        }
    }

    fn row<'a>(&self, text: &'a str, n: usize) -> &'a str {
        let end = self.starts.get(n + 1).copied().unwrap_or(text.len());
        text[self.starts[n]..end].trim_end_matches('\n')
    }
}

fn starts(text: &str) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let end = at + line.len();
        let last = end - usize::from(line.ends_with('\n'));
        while last - at > ROW {
            starts.push(at);
            let mut cut = at + ROW;
            while !text.is_char_boundary(cut) {
                cut -= 1;
            }
            // Between two words if there are any.
            let space = text[at..cut].rfind(' ').map(|space| at + space + 1);
            at = space.unwrap_or(cut);
        }
        if at < end {
            starts.push(at);
        }
        at = end;
    }
    starts
}

/// Shows `text`, whose `state` is another number after every change, with a hint why it cannot be edited.
pub fn show(
    ui: &mut egui::Ui,
    id: egui::Id,
    text: &str,
    state: u64,
    rows: &mut Rows,
    actions: &mut Vec<Action>,
) {
    rows.update(text, state);
    let megabytes = text.len() / (1024 * 1024);
    let hint = format!(
        "This note is very large ({megabytes} MB). You can read it here, but not change it. To edit it, split it \
         into smaller notes with another program."
    );
    crate::view::banner(ui, &hint, &[], actions);
    ui.add_space(8.0);
    let font = egui::FontId::proportional(16.0);
    let height = ui.fonts_mut(|fonts| fonts.row_height(&font));
    egui::ScrollArea::both()
        .id_salt(id.with("large"))
        .auto_shrink(false)
        .show_rows(ui, height, rows.starts.len(), |ui, shown| {
            for n in shown {
                let row = egui::RichText::new(rows.row(text, n)).font(font.clone());
                ui.add(egui::Label::new(row).extend());
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_hold_the_whole_text() {
        let long = "Wörter und ".repeat(50);
        let solid = "ä".repeat(300);
        let text = format!("one\n\n{long}\n{solid}\nlast");
        let mut rows = Rows::default();
        rows.update(&text, 1);
        let all: Vec<&str> = (0..rows.starts.len()).map(|n| rows.row(&text, n)).collect();
        assert_eq!(all[..2], ["one", ""]);
        assert_eq!(all.last(), Some(&"last"));
        assert!(all.iter().all(|row| row.len() <= ROW));
        assert!(all[2].ends_with(' '), "cut between words");
        assert_eq!(all.concat(), text.replace('\n', ""));

        let full = format!("{}\nb", "a".repeat(ROW));
        assert_eq!(starts(&full), [0, ROW + 1], "no empty row between them");

        rows.update("other", 1);
        assert!(rows.starts.len() > 1, "looked at once for each state");
        rows.update("other", 2);
        assert_eq!(rows.starts, [0]);
        rows.update("", 3);
        assert!(rows.starts.is_empty());
    }
}
