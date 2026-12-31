//! Knowlify's look: calm grays, one blue, round corners, laid out like Samsung Notes. Follows the
//! system's light or dark setting.

use std::sync::Arc;

use egui::{
    vec2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin,
    Shadow, Stroke, Style, TextStyle, Theme,
};

/// Corners of the tiles.
pub const TILE_RADIUS: f32 = 14.0;
/// Corners of the boxes for folders and tools.
const CARD_RADIUS: CornerRadius = CornerRadius::same(22);
/// Corners of buttons and fields.
const RADIUS: CornerRadius = CornerRadius::same(14);

/// Name of the font for titles.
const SEMIBOLD: &str = "semibold";

/// Gives the window its fonts and styles.
pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    for theme in [Theme::Dark, Theme::Light] {
        ctx.style_mut_of(theme, |style| set_style(style, theme));
    }
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    // egui's own fonts stay behind Inter for signs that it lacks.
    let rest = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let inter: [(&str, FontFamily, &'static [u8]); 2] = [
        (
            "inter",
            FontFamily::Proportional,
            include_bytes!("../assets/fonts/Inter-Medium.otf"),
        ),
        (
            SEMIBOLD,
            FontFamily::Name(SEMIBOLD.into()),
            include_bytes!("../assets/fonts/Inter-SemiBold.otf"),
        ),
    ];
    for (name, family, bytes) in inter {
        let data = Arc::new(FontData::from_static(bytes));
        fonts.font_data.insert(name.to_owned(), data);
        let mut list = vec![name.to_owned()];
        list.extend(rest.iter().cloned());
        fonts.families.insert(family, list);
    }
    fonts
}

fn set_style(style: &mut Style, theme: Theme) {
    let dark = theme == Theme::Dark;
    let gray =
        |on_dark: u8, on_light: u8| Color32::from_gray(if dark { on_dark } else { on_light });
    let v = &mut style.visuals;
    v.panel_fill = gray(12, 242);
    v.window_fill = gray(28, 252);
    v.window_stroke = Stroke::new(1.0, gray(62, 200));
    v.window_corner_radius = CARD_RADIUS;
    v.menu_corner_radius = RADIUS;
    v.extreme_bg_color = gray(16, 236);
    v.faint_bg_color = gray(28, 255);
    v.popup_shadow = Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(if dark { 130 } else { 50 }),
    };
    v.window_shadow = v.popup_shadow;
    let (selected, on_selected) = if dark {
        ((0, 92, 128), (213, 241, 255))
    } else {
        ((178, 222, 240), (0, 60, 86))
    };
    let rgb = |(r, g, b)| Color32::from_rgb(r, g, b);
    v.selection.bg_fill = rgb(selected);
    v.selection.stroke = Stroke::new(1.0, rgb(on_selected));
    let w = &mut v.widgets;
    for (state, fill, text) in [
        (&mut w.noninteractive, gray(28, 252), gray(205, 45)),
        (&mut w.inactive, gray(43, 232), gray(222, 40)),
        (&mut w.hovered, gray(58, 218), gray(255, 0)),
        (&mut w.active, gray(70, 205), gray(255, 0)),
        (&mut w.open, gray(52, 222), gray(255, 0)),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::NONE;
        state.fg_stroke = Stroke::new(1.0, text);
        state.corner_radius = RADIUS;
        state.expansion = 0.0;
    }
    // Lines between things, and the border of boxes.
    w.noninteractive.bg_stroke = Stroke::new(1.0, gray(44, 218));
    let s = &mut style.spacing;
    s.item_spacing = vec2(6.0, 5.0);
    s.button_padding = vec2(12.0, 5.0);
    s.interact_size.y = 28.0;
    s.menu_margin = Margin::same(5);
    for (text, size) in [
        (TextStyle::Small, 10.5),
        (TextStyle::Body, 12.5),
        (TextStyle::Button, 12.5),
        (TextStyle::Heading, 22.0),
    ] {
        let family = if text == TextStyle::Heading {
            FontFamily::Name(SEMIBOLD.into())
        } else {
            FontFamily::Proportional
        };
        style.text_styles.insert(text, FontId::new(size, family));
    }
}

/// Fills the window behind everything.
pub fn paint_back(ui: &egui::Ui) {
    let rect = ui.ctx().viewport_rect();
    ui.painter().rect_filled(rect, 0.0, ui.visuals().panel_fill);
}

/// The frame of the window's large area, which lies directly on the background.
pub fn area(style: &Style) -> Frame {
    Frame::new()
        .fill(style.visuals.panel_fill)
        .inner_margin(Margin::symmetric(16, 6))
}

/// The frame of a round box on the background, such as the list of folders.
pub fn card(style: &Style) -> Frame {
    Frame::new()
        .fill(style.visuals.window_fill)
        .corner_radius(CARD_RADIUS)
        .inner_margin(Margin::symmetric(8, 8))
}

/// Colour of the button for a new note, and of the sign on it.
pub fn accent(visuals: &egui::Visuals) -> (Color32, Color32) {
    (visuals.selection.bg_fill, visuals.selection.stroke.color)
}
