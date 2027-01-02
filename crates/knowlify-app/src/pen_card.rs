//! The tools above a pen note. A click on the tool in the hand opens its card: kind, width and colour.

use egui::{
    pos2, vec2, Color32, CornerRadius, Popup, PopupCloseBehavior, Pos2, Rect, Response, Role,
    Sense, SetOpenCommand, Slider, Stroke, Ui, Vec2, WidgetInfo,
};
use knowlify_core::ink::{Nib, Page};

use crate::app::{Action, PageStep};
use crate::icons;
use crate::lang::tr;
use crate::pen_case::{Held, PenCase, Size, WIDTHS};
use crate::pen_view::ink_on_paper;

/// Width of a card.
pub const WIDTH: f32 = 292.0;

const STEEL: Color32 = Color32::from_rgb(154, 154, 160);
const GRIP: Color32 = Color32::from_rgb(110, 110, 116);
const WOOD: Color32 = Color32::from_rgb(227, 190, 147);

/// The colours everyone has, as on the tablet: strong, mixed, light and dark ones.
const COLORS: [[(&str, [u8; 3]); 8]; 4] = [
    [
        ("Black", [0, 0, 0]),
        ("Red", [0xD3, 0x2F, 0x2F]),
        ("Orange", [0xFF, 0x98, 0]),
        ("Yellow", [0xFF, 0xC1, 0x07]),
        ("Green", [0x2E, 0x7D, 0x32]),
        ("Turquoise", [0x26, 0xC6, 0xDA]),
        ("Blue", [0x1E, 0x5B, 0xD0]),
        ("Purple", [0x8E, 0x24, 0xAA]),
    ],
    [
        ("Gray", [0x61, 0x61, 0x61]),
        ("Pink", [0xE9, 0x1E, 0x63]),
        ("Rust", [0xBF, 0x36, 0x0C]),
        ("Lime", [0xCD, 0xDC, 0x39]),
        ("Sea green", [0, 0x89, 0x7B]),
        ("Petrol", [0, 0x97, 0xA7]),
        ("Bright blue", [0x3D, 0x5A, 0xFE]),
        ("Brown", [0xA1, 0x88, 0x7F]),
    ],
    [
        ("Light gray", [0x9E, 0x9E, 0x9E]),
        ("Light pink", [0xF4, 0x8F, 0xB1]),
        ("Light orange", [0xFF, 0xAB, 0x91]),
        ("Light yellow", [0xFF, 0xF5, 0x9D]),
        ("Light green", [0xA5, 0xD6, 0xA7]),
        ("Light turquoise", [0x80, 0xDE, 0xEA]),
        ("Light blue", [0x90, 0xCA, 0xF9]),
        ("Light purple", [0xCE, 0x93, 0xD8]),
    ],
    [
        ("Slate", [0x37, 0x47, 0x4F]),
        ("Dark red", [0x7F, 0, 0]),
        ("Dark orange", [0x8D, 0x4E, 0]),
        ("Olive", [0x82, 0x77, 0x17]),
        ("Dark green", [0x1B, 0x5E, 0x20]),
        ("Dark turquoise", [0, 0x4D, 0x40]),
        ("Dark blue", [0x0D, 0x2C, 0x6C]),
        ("Dark purple", [0x4A, 0x14, 0x8C]),
    ],
];

const NIBS: [(&str, Nib, Draw); 4] = [
    ("Fountain pen", Nib::Fountain, fountain_pen),
    ("Ballpoint", Nib::Ball, ballpoint),
    ("Calligraphy", Nib::Calligraphy, broad_pen),
    ("Pencil", Nib::Pencil, pencil),
];

/// Draws the tools to choose from. `page` is the one in view.
pub fn toolbar(
    ui: &mut Ui,
    case: &PenCase,
    page: Option<&Page>,
    dark: bool,
    actions: &mut Vec<Action>,
) {
    let mut new = *case;
    let mut is_picked = false;
    for (name, icon, held) in [
        ("Pen", icons::PEN, Held::Pen),
        ("Marker", icons::MARKER, Held::Marker),
        ("Eraser", icons::ERASER, Held::Eraser),
        ("Text", icons::TEXT, Held::Text),
        ("Lasso", icons::LASSO, Held::Lasso),
    ] {
        let is_held = case.held == held;
        let button = icon.button(name).selected(is_held);
        let mut button = ui.add(button.frame_when_inactive(is_held));
        if button.clicked() {
            new.held = held;
            is_picked = true;
        }
        if is_held && held != Held::Lasso {
            button = button.on_hover_text(tr(format!("{name}: click again for more")));
            card(&button, button.clicked()).show(|ui| {
                ui.set_width(WIDTH);
                head(ui, &tr(name));
                match held {
                    Held::Pen | Held::Marker => pen_card(ui, &mut new, dark),
                    Held::Eraser => eraser_card(ui, &mut new, page, actions),
                    Held::Text => text_card(ui, &mut new, dark),
                    Held::Lasso => {}
                }
            });
        } else {
            button.on_hover_text(tr(name));
        }
    }
    if !matches!(new.held, Held::Eraser | Held::Lasso) {
        ui.separator();
        is_picked |= quick_colors(ui, &mut new, dark);
    }
    // Also without a change: it gives the keys back to the text being typed.
    if is_picked || new != *case {
        actions.push(Action::PickPen(new));
    }
}

/// A box below `button`. It stays open while things in it are tried out.
pub fn card(button: &Response, toggle: bool) -> Popup<'static> {
    Popup::from_response(button)
        .open_memory(toggle.then_some(SetOpenCommand::Toggle))
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .gap(8.0)
        .frame(
            egui::Frame::popup(&button.ctx.global_style())
                .corner_radius(22)
                .inner_margin(14),
        )
}

/// The name of a card, and a button that closes it.
pub fn head(ui: &mut Ui, name: &str) {
    ui.horizontal(|ui| {
        ui.strong(name);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(icons::CLOSE.button("Close")).clicked() {
                ui.close();
            }
        });
    });
}

fn pen_card(ui: &mut Ui, case: &mut PenCase, dark: bool) {
    let is_marker = case.held == Held::Marker;
    let [r, g, b] = case.color().unwrap_or_default();
    let color = ink_on_paper([r, g, b, 255], dark);
    ui.horizontal(|ui| {
        let count = if is_marker { 1 } else { NIBS.len() };
        let width = WIDTH / count as f32;
        ui.spacing_mut().item_spacing.x = 0.0;
        if is_marker {
            standing(ui, &tr("Marker pen"), width, true, color, marker);
            return;
        }
        for (name, nib, draw) in NIBS {
            if standing(ui, &tr(name), width, case.nib == nib, color, draw).clicked() {
                case.nib = nib;
            }
        }
    });
    favorites(ui, case, dark);
    ui.separator();
    width_row(ui, case);
    ui.checkbox(&mut case.is_straight, tr("Straight lines"))
        .on_hover_text(tr("Every line goes straight from its beginning to its end"));
    ui.separator();
    if let Some(color) = palette(ui, Some([r, g, b]), dark) {
        case.set_color(color);
    }
}

/// A star that keeps the pen in the hand or lets it go, and the pens that are kept.
fn favorites(ui: &mut Ui, case: &mut PenCase, dark: bool) {
    let Some(in_hand) = case.in_hand() else {
        return;
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let is_kept = case.is_favorite(&in_hand);
        let (name, color) = if is_kept {
            ("Remove from favourites", ui.visuals().hyperlink_color)
        } else {
            ("Keep as favourite", ui.visuals().weak_text_color())
        };
        let star = icons::STAR.colored_button(name, color);
        let star = ui.add_enabled(is_kept || case.can_keep(), star.frame_when_inactive(false));
        let star = star.on_disabled_hover_text(tr("There is no room for more favourites"));
        if star.on_hover_text(tr(name)).clicked() {
            case.toggle(in_hand);
        }
        let kept: Vec<_> = case.favorites().collect();
        for (index, pen) in kept.into_iter().enumerate() {
            let (kind, icon) = if pen.is_marker {
                ("Marker", icons::MARKER)
            } else {
                let nib = NIBS.iter().find(|(_, nib, _)| *nib == pen.nib);
                (nib.map_or("Pen", |(name, ..)| name), icons::PEN)
            };
            let [r, g, b] = pen.color();
            let name = format!("Favourite {}: {kind}, width {}", index + 1, pen.width());
            let button = icon.colored_button(&name, ink_on_paper([r, g, b, 255], dark));
            let is_held = pen == in_hand;
            let button = button.selected(is_held).frame_when_inactive(is_held);
            if ui.add(button).on_hover_text(tr(name)).clicked() {
                case.take(pen);
            }
        }
    });
}

fn eraser_card(ui: &mut Ui, case: &mut PenCase, page: Option<&Page>, actions: &mut Vec<Action>) {
    ui.radio_value(&mut case.is_exact, false, tr("Whole strokes"))
        .on_hover_text(tr("Erases every stroke it touches"));
    ui.radio_value(&mut case.is_exact, true, tr("Exact"))
        .on_hover_text(tr("Erases only what it touches"));
    width_row(ui, case);
    ui.checkbox(&mut case.only_marker, tr("Only the marker"));
    ui.separator();
    ui.vertical_centered(|ui| {
        let button = ui.add_enabled(page.is_some(), egui::Button::new(tr("Erase the page")));
        let what = "Erases all strokes on the page in view. Undo brings them back.";
        if button.on_hover_text(tr(what)).clicked() {
            actions.extend(page.map(|page| Action::Page(page.id.clone(), PageStep::EraseInk)));
            ui.close();
        }
    });
}

fn text_card(ui: &mut Ui, case: &mut PenCase, dark: bool) {
    ui.horizontal(|ui| {
        for (name, size) in [
            ("Small", Size::Thin),
            ("Medium", Size::Medium),
            ("Large", Size::Thick),
        ] {
            ui.selectable_value(&mut case.text.size, size, tr(name));
        }
    });
    ui.separator();
    if let Some(color) = palette(ui, Some(case.text.color), dark) {
        case.text.color = color;
    }
}

/// Width of the tool in the hand.
fn width_row(ui: &mut Ui, case: &mut PenCase) {
    let Some(width) = case.width() else { return };
    ui.horizontal(|ui| {
        let thinner = ui.add_enabled(*width > *WIDTHS.start(), icons::MINUS.button("Thinner"));
        if thinner.clicked() {
            *width -= 1;
        }
        // Room for the number and the other button.
        ui.spacing_mut().slider_width = ui.available_width() - 76.0;
        let slider = ui.add(Slider::new(width, WIDTHS).show_value(false));
        slider.widget_info(|| WidgetInfo::slider(true, f64::from(*width), tr("Width")));
        let number = vec2(26.0, ui.spacing().interact_size.y);
        ui.add_sized(number, egui::Label::new(width.to_string()));
        let thicker = ui.add_enabled(*width < *WIDTHS.end(), icons::PLUS.button("Thicker"));
        if thicker.clicked() {
            *width += 1;
        }
    });
}

/// The colours everyone has; returns the one that was clicked.
pub fn swatches(ui: &mut Ui, chosen: Option<[u8; 3]>, dark: bool) -> Option<[u8; 3]> {
    let mut new = None;
    for row in COLORS {
        ui.horizontal(|ui| {
            let gaps = (row.len() - 1) as f32;
            let free = WIDTH - row.len() as f32 * ui.spacing().interact_size.y;
            ui.spacing_mut().item_spacing.x = (free / gaps).max(0.0);
            for (name, color) in row {
                if swatch(ui, &tr(name), color, chosen == Some(color), dark).clicked() {
                    new = Some(color);
                }
            }
        });
    }
    new
}

/// All colours, and any other; returns the one that was clicked.
pub fn palette(ui: &mut Ui, chosen: Option<[u8; 3]>, dark: bool) -> Option<[u8; 3]> {
    let mut new = swatches(ui, chosen, dark);
    let Some([r, g, b]) = chosen else {
        return new; // Trying out colours would change the chosen things many times.
    };
    ui.collapsing(tr("Another colour"), |ui| {
        let mut own = Color32::from_rgb(r, g, b);
        let only_opaque = egui::color_picker::Alpha::Opaque;
        if egui::color_picker::color_picker_color32(ui, &mut own, only_opaque) {
            new = Some([own.r(), own.g(), own.b()]);
        }
    });
    new
}

/// The colours next to the tools. A click on the one in the hand puts another in its place. Returns whether
/// one was clicked.
fn quick_colors(ui: &mut Ui, case: &mut PenCase, dark: bool) -> bool {
    let mut is_clicked = false;
    for index in 0..case.quick.len() {
        let color = case.quick[index];
        let is_chosen = case.color() == Some(color);
        let name = tr(format!("Quick colour {}", index + 1));
        let button = swatch(ui, &name, color, is_chosen, dark);
        is_clicked |= button.clicked();
        if button.clicked() && !is_chosen {
            case.set_color(color);
        }
        card(&button, button.clicked() && is_chosen).show(|ui| {
            ui.set_width(WIDTH);
            head(ui, &name);
            if let Some(color) = palette(ui, Some(color), dark) {
                case.quick[index] = color;
                case.set_color(color);
            }
        });
    }
    is_clicked
}

/// A round button in the colour as it looks on the paper; a ring marks the chosen one.
pub fn swatch(ui: &mut Ui, name: &str, color: [u8; 3], chosen: bool, dark: bool) -> Response {
    let [r, g, b] = color;
    let size = Vec2::splat(ui.spacing().interact_size.y);
    let (place, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, chosen, name));
    let painter = ui.painter();
    let edge = Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color);
    let color = ink_on_paper([r, g, b, 255], dark);
    painter.circle(place.center(), 9.0, color, edge);
    if chosen || response.hovered() || response.has_focus() {
        let line = Stroke::new(2.0, ui.visuals().hyperlink_color);
        painter.circle_stroke(place.center(), 12.0, line);
    }
    response.on_hover_text(name)
}

/// Draws a pen in the given colour.
type Draw = fn(&Brush, Color32);

/// Where a standing pen is drawn.
struct Brush<'a> {
    painter: &'a egui::Painter,
    place: Rect,
}

impl Brush<'_> {
    /// `x` in parts of the width, `y` in widths from the top.
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.place.min + vec2(x, y) * self.place.width()
    }

    /// A shape without dents.
    fn shape(&self, color: Color32, points: &[(f32, f32)]) {
        let points = points.iter().map(|(x, y)| self.at(*x, *y)).collect();
        let shape = egui::Shape::convex_polygon(points, color, Stroke::NONE);
        self.painter.add(shape);
    }

    /// From `top` down to the lower edge.
    fn body(&self, color: Color32, top: f32, side: f32) {
        let end = pos2(self.at(1.0 - side, 0.0).x, self.place.bottom());
        let round = CornerRadius {
            nw: 4,
            ne: 4,
            ..CornerRadius::ZERO
        };
        let body = Rect::from_min_max(self.at(side, top), end);
        self.painter.rect_filled(body, round, color);
    }

    /// A ring around the body.
    fn ring(&self, color: Color32) {
        let ring = Rect::from_min_max(self.at(0.1, 1.5), self.at(0.9, 1.85));
        self.painter.rect_filled(ring, 0.0, color);
    }
}

/// A standing pen to choose; the chosen one is pulled out further.
fn standing(
    ui: &mut Ui,
    name: &str,
    room: f32,
    chosen: bool,
    color: Color32,
    draw: Draw,
) -> Response {
    const PEN: f32 = 22.0;
    let (place, response) = ui.allocate_exact_size(vec2(room, 76.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, chosen, name));
    let high = if chosen {
        72.0
    } else if response.hovered() || response.has_focus() {
        60.0
    } else {
        52.0
    };
    let corner = pos2(place.center().x - PEN / 2.0, place.bottom() - high);
    let painter = &ui.painter_at(place);
    let place = Rect::from_min_size(corner, vec2(PEN, high));
    draw(&Brush { painter, place }, color);
    response.on_hover_text(name)
}

fn fountain_pen(b: &Brush, color: Color32) {
    let tip = [
        (0.5, 0.0),
        (0.82, 0.9),
        (0.66, 1.4),
        (0.34, 1.4),
        (0.18, 0.9),
    ];
    b.shape(STEEL, &tip);
    let slit = [b.at(0.5, 0.0), b.at(0.5, 0.9)];
    b.painter.line_segment(slit, Stroke::new(1.0, GRIP));
    b.body(color, 1.4, 0.1);
}

fn broad_pen(b: &Brush, color: Color32) {
    let tip = [
        (0.34, 0.0),
        (0.66, 0.0),
        (0.84, 0.8),
        (0.68, 1.3),
        (0.32, 1.3),
        (0.16, 0.8),
    ];
    b.shape(STEEL, &tip);
    b.body(GRIP, 1.3, 0.1);
    b.ring(color);
}

fn ballpoint(b: &Brush, color: Color32) {
    b.shape(color, &[(0.42, 0.0), (0.58, 0.0), (0.6, 0.3), (0.4, 0.3)]);
    b.shape(STEEL, &[(0.38, 0.25), (0.62, 0.25), (0.9, 1.4), (0.1, 1.4)]);
    b.body(GRIP, 1.35, 0.1);
    b.ring(color);
}

fn pencil(b: &Brush, color: Color32) {
    b.shape(WOOD, &[(0.5, 0.0), (0.9, 1.4), (0.1, 1.4)]);
    b.shape(color, &[(0.5, 0.0), (0.62, 0.42), (0.38, 0.42)]);
    b.body(GRIP, 1.35, 0.1);
    b.ring(color);
}

fn marker(b: &Brush, color: Color32) {
    b.shape(color, &[(0.3, 0.15), (0.7, 0.0), (0.7, 0.5), (0.3, 0.5)]);
    b.shape(
        GRIP,
        &[(0.25, 0.45), (0.75, 0.45), (0.95, 1.4), (0.05, 1.4)],
    );
    b.body(color, 1.4, 0.05);
}
