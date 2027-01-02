//! The signs on the buttons. They are drawn in one colour, that of the text around them.

use egui::{vec2, Button, Color32, Image, Rect, Ui, Vec2};

use crate::lang::tr;

/// A sign.
#[derive(Debug, Clone, Copy)]
pub struct Icon {
    uri: &'static str,
    svg: &'static [u8],
}

macro_rules! icons {
    ($($(#[$doc:meta])* $name:ident = $file:literal;)*) => {
        $($(#[$doc])* pub const $name: Icon = Icon {
            uri: concat!("bytes://", $file, ".svg"),
            svg: include_bytes!(concat!("../assets/icons/", $file, ".svg")),
        };)*
    };
}

icons! {
    /// An arrow to the left.
    BACK = "back";
    /// A waste bin.
    BIN = "bin";
    /// A speech bubble.
    CHAT = "chat";
    /// Two sheets of paper.
    COPY = "copy";
    /// A cross.
    CLOSE = "close";
    /// A screen and a phone.
    DEVICES = "devices";
    /// A small arrow down.
    DOWN = "down";
    /// Two sheets and a plus.
    DUPLICATE = "duplicate";
    /// A pencil.
    EDIT = "edit";
    /// An eraser.
    ERASER = "eraser";
    /// A note that comes out of a text.
    EXTRACT = "extract";
    /// A folder.
    FOLDER = "folder";
    /// A house.
    HOME = "home";
    /// An arrow into a box.
    IMPORT = "import";
    /// A loop of rope.
    LASSO = "lasso";
    /// A marker.
    MARKER = "marker";
    /// Three lines.
    MENU = "menu";
    /// A line.
    MINUS = "minus";
    /// Three dots.
    MORE = "more";
    /// A written note.
    NOTES = "notes";
    /// An open folder.
    OPEN = "open";
    /// A sheet of paper.
    PAGE = "page";
    /// A clipboard.
    PASTE = "paste";
    /// The tip of a pen.
    PEN = "pen";
    /// A framed landscape.
    PICTURE = "picture";
    /// Several sheets.
    PAGES = "pages";
    /// Corners that go apart.
    FULL = "full";
    /// Corners that come together.
    NOT_FULL = "not_full";
    /// A drawing pin.
    PIN = "pin";
    /// A cross of two upright lines.
    PLUS = "plus";
    /// An arrow that turns right.
    REDO = "redo";
    /// A small arrow to the right.
    RIGHT = "right";
    /// A magnifier.
    SEARCH = "search";
    /// Two sliders.
    SETTINGS = "settings";
    /// A star.
    STAR = "star";
    /// The letter T.
    TEXT = "text";
    /// An arrow that turns left.
    UNDO = "undo";
}

impl Icon {
    fn image(self, size: f32) -> Image<'static> {
        Image::from_bytes(self.uri, self.svg).fit_to_exact_size(Vec2::splat(size))
    }

    /// Draws it into `place`.
    pub fn paint(self, ui: &Ui, place: Rect, color: Color32) {
        self.image(place.width()).tint(color).paint_at(ui, place);
    }

    /// The same button with the sign in `color`.
    pub fn colored_button(self, name: &str, color: Color32) -> Button<'static> {
        Button::image(self.image(20.0).tint(color).alt_text(tr(name)))
            .corner_radius(18)
            .min_size(vec2(36.0, 36.0))
    }

    /// A round button that shows only the sign. Its `name` is for screen readers; it is
    /// translated here.
    pub fn button(self, name: &str) -> Button<'static> {
        Button::image(self.image(20.0).alt_text(tr(name)))
            .image_tint_follows_text_color(true)
            .frame_when_inactive(false)
            .corner_radius(18)
            .min_size(vec2(36.0, 36.0))
    }
}
