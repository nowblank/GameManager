//! Colours, text sizes and the few shapes the window is made of.

use eframe::egui::{
    self, Button, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin, Response, RichText, Shadow, Stroke, TextStyle, Theme,
    Ui, Visuals, vec2,
};
use std::sync::Arc;

pub struct Colors {
    pub back: Color32,
    pub side: Color32,
    pub card: Color32,
    pub line: Color32,
    pub ink: Color32,
    pub soft: Color32,
    pub pine: Color32,
    pub pine_hover: Color32,
    pub on_pine: Color32,
    pub picked: Color32,
    pub danger: Color32,
    pub danger_hover: Color32,
    pub on_danger: Color32,
    pub note: (Color32, Color32),
    pub good: (Color32, Color32),
    pub bad: (Color32, Color32),
    pub shade: Color32,
}

const fn c(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

static LIGHT: Colors = Colors {
    back: c(0xF3F5F1),
    side: c(0xE9EDE6),
    card: c(0xFFFFFF),
    line: c(0xD0D7CB),
    ink: c(0x1B211C),
    soft: c(0x59635A),
    pine: c(0x2F6B4F),
    pine_hover: c(0x27593F),
    on_pine: c(0xFFFFFF),
    picked: c(0xD3E0D5),
    danger: c(0xA23B2A),
    danger_hover: c(0x862F21),
    on_danger: c(0xFFFFFF),
    note: (c(0xFBF0D7), c(0x624708)),
    good: (c(0xDCEBDF), c(0x1F4A35)),
    bad: (c(0xF8E1DC), c(0x7A281A)),
    shade: Color32::from_rgba_premultiplied(12, 15, 13, 115),
};

static DARK: Colors = Colors {
    back: c(0x151916),
    side: c(0x101411),
    card: c(0x1E2420),
    line: c(0x3A433C),
    ink: c(0xE8ECE6),
    soft: c(0xA0AA9F),
    pine: c(0x78C29B),
    pine_hover: c(0x93D3B1),
    on_pine: c(0x0D1A13),
    picked: c(0x263A2F),
    danger: c(0xE58E7C),
    danger_hover: c(0xF0A797),
    on_danger: c(0x240C07),
    note: (c(0x352B14), c(0xEFD390)),
    good: (c(0x1D3327), c(0xB5E0C6)),
    bad: (c(0x3C1E18), c(0xF3BDB1)),
    shade: Color32::from_rgba_premultiplied(0, 0, 0, 166),
};

/// The squares in the list of games: a fill and the letter on it, for the light and the dark theme.
const TILES: [[(u32, u32); 2]; 7] = [
    [(0x2F6B4F, 0xFFFFFF), (0x78C29B, 0x0D1A13)],
    [(0x2F5F7A, 0xFFFFFF), (0x86BBD6, 0x0B1820)],
    [(0x6A4C80, 0xFFFFFF), (0xBFA2D6, 0x180F20)],
    [(0x8A4B32, 0xFFFFFF), (0xDDA088, 0x210F08)],
    [(0x6B6424, 0xFFFFFF), (0xC9C07A, 0x1A1806)],
    [(0x8A3F5C, 0xFFFFFF), (0xDE9BB4, 0x220C15)],
    [(0x3F4F8A, 0xFFFFFF), (0xA0AEE0, 0x0E1224)],
];

/// The same game always gets the same colour.
pub fn tile(name: &str, dark: bool) -> (Color32, Color32) {
    let sum = name.bytes().fold(7u32, |n, b| n.wrapping_mul(31).wrapping_add(b.into()));
    let (fill, ink) = TILES[sum as usize % TILES.len()][usize::from(dark)];
    (c(fill), c(ink))
}

pub fn colors(ui: &Ui) -> &'static Colors {
    of(ui.visuals().dark_mode)
}

pub fn of(dark: bool) -> &'static Colors {
    if dark { &DARK } else { &LIGHT }
}

fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

/// Sets fonts, sizes and colours once, for both the light and the dark theme.
pub fn set_up(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for (name, bytes) in [("Inter", &include_bytes!("../assets/Inter-Regular.otf")[..]), ("InterBold", &include_bytes!("../assets/Inter-SemiBold.otf")[..])] {
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }
    let usual = fonts.families.entry(FontFamily::Proportional).or_default();
    usual.insert(0, "Inter".into());
    let mut heavy = usual.clone();
    heavy.insert(0, "InterBold".into());
    fonts.families.insert(bold(), heavy);
    ctx.set_fonts(fonts);

    for (theme, c) in [(Theme::Light, &LIGHT), (Theme::Dark, &DARK)] {
        ctx.style_mut_of(theme, |s| {
            let sans = FontFamily::Proportional;
            s.text_styles = [
                (TextStyle::Small, FontId::new(12.5, sans.clone())),
                (TextStyle::Body, FontId::new(14.0, sans.clone())),
                (TextStyle::Button, FontId::new(14.0, sans)),
                (TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace)),
                (TextStyle::Heading, FontId::new(16.0, bold())),
            ]
            .into();
            s.spacing.item_spacing = vec2(8.0, 6.0);
            s.spacing.button_padding = vec2(14.0, 7.0);
            s.spacing.interact_size.y = 30.0;
            s.spacing.icon_width = 18.0;
            s.spacing.icon_width_inner = 11.0;
            s.interaction.selectable_labels = false;
            let mut v = if theme == Theme::Dark { Visuals::dark() } else { Visuals::light() };
            v.override_text_color = Some(c.ink);
            v.weak_text_color = Some(c.soft);
            v.panel_fill = c.back;
            v.window_fill = c.card;
            v.window_stroke = Stroke::new(1.0, c.line);
            v.extreme_bg_color = c.card;
            v.text_edit_bg_color = Some(c.card);
            v.hyperlink_color = c.pine;
            v.selection.bg_fill = c.picked;
            v.selection.stroke = Stroke::new(1.5, c.pine);
            // Buttons that can't be pressed have their own look here, and a dialog dims the rest of the window.
            v.disabled_alpha = 1.0;
            for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open, &mut v.widgets.noninteractive] {
                w.corner_radius = CornerRadius::same(7);
                w.expansion = 0.0;
                w.fg_stroke = Stroke::new(1.5, c.ink);
                w.bg_stroke = Stroke::new(1.0, c.line);
                w.bg_fill = c.card;
                w.weak_bg_fill = c.card;
            }
            v.widgets.inactive.bg_stroke = Stroke::new(1.0, mix(c.line, c.soft));
            v.widgets.hovered.weak_bg_fill = c.picked;
            v.widgets.hovered.bg_fill = c.picked;
            v.widgets.hovered.bg_stroke = Stroke::new(1.0, c.pine);
            v.widgets.active.weak_bg_fill = c.picked;
            v.widgets.active.bg_fill = c.picked;
            v.widgets.active.bg_stroke = Stroke::new(1.5, c.pine);
            v.widgets.noninteractive.weak_bg_fill = Color32::TRANSPARENT;
            s.visuals = v;
        });
    }
}

fn mix(a: Color32, b: Color32) -> Color32 {
    a.lerp_to_gamma(b, 0.35)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    Plain,
    Main,
    Danger,
    DangerLine,
}

/// A button. One that can't be pressed is drawn pale, without a fill.
pub fn button(ui: &mut Ui, text: &str, look: Look, enabled: bool) -> Response {
    button_wide(ui, text, look, enabled, 0.0)
}

pub fn button_wide(ui: &mut Ui, text: &str, look: Look, enabled: bool, width: f32) -> Response {
    let c = colors(ui);
    let (ink, fill, hover, edge) = match look {
        _ if !enabled => (c.soft.gamma_multiply(0.75), Color32::TRANSPARENT, Color32::TRANSPARENT, c.line),
        Look::Plain => (c.ink, c.card, c.picked, mix(c.line, c.soft)),
        Look::Main => (c.on_pine, c.pine, c.pine_hover, c.pine),
        Look::Danger => (c.on_danger, c.danger, c.danger_hover, c.danger),
        Look::DangerLine => (c.danger, c.card, c.bad.0, c.danger),
    };
    let mut words = RichText::new(text).color(ink);
    if matches!(look, Look::Main | Look::Danger) {
        words = words.family(bold());
    }
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        w.inactive.weak_bg_fill = fill;
        w.noninteractive.weak_bg_fill = fill;
        w.noninteractive.bg_stroke = Stroke::new(1.0, edge);
        w.inactive.bg_stroke = Stroke::new(1.0, edge);
        for s in [&mut w.hovered, &mut w.active] {
            s.weak_bg_fill = hover;
            s.bg_stroke = Stroke::new(1.5, if look == Look::Main || look == Look::Danger { c.ink } else { c.pine });
        }
        ui.add_enabled(enabled, Button::new(words).min_size(vec2(width, 32.0)))
    })
    .inner
}

/// A small text that can be pressed.
pub fn link(ui: &mut Ui, text: &str) -> Response {
    link_with(ui, text, 6.0)
}

/// The same, in line with the text above it.
pub fn link_flush(ui: &mut Ui, text: &str) -> Response {
    link_with(ui, text, 0.0)
}

fn link_with(ui: &mut Ui, text: &str, side: f32) -> Response {
    let c = colors(ui);
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = vec2(side, 3.0);
        ui.spacing_mut().interact_size.y = 24.0;
        let w = &mut ui.visuals_mut().widgets;
        w.inactive.weak_bg_fill = Color32::TRANSPARENT;
        w.inactive.bg_stroke = Stroke::NONE;
        w.noninteractive.bg_stroke = Stroke::NONE;
        w.hovered.bg_stroke = Stroke::NONE;
        ui.add(Button::new(RichText::new(text).small().color(c.pine)))
    })
    .inner
}

pub fn title(ui: &mut Ui, text: &str, size: f32) {
    ui.add(egui::Label::new(RichText::new(text).font(FontId::new(size, bold()))).wrap());
}

pub fn head(ui: &mut Ui, text: &str) {
    title(ui, text, 16.0);
}

pub fn strong(ui: &mut Ui, text: &str) {
    title(ui, text, 14.0);
}

pub fn soft(ui: &mut Ui, text: impl Into<String>) {
    let c = colors(ui).soft;
    ui.add(egui::Label::new(RichText::new(text).color(c)).wrap());
}

pub fn small(ui: &mut Ui, text: impl Into<String>) {
    let c = colors(ui).soft;
    ui.add(egui::Label::new(RichText::new(text).small().color(c)).wrap());
}

/// A file or folder. It can be selected, to copy it.
pub fn path(ui: &mut Ui, text: impl Into<String>, pale: bool) {
    let mut t = RichText::new(text).monospace();
    if pale {
        t = t.color(colors(ui).soft);
    }
    ui.add(egui::Label::new(t).wrap_mode(egui::TextWrapMode::Wrap).selectable(true));
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let c = colors(ui);
    Frame::new()
        .fill(c.card)
        .stroke(Stroke::new(1.0, c.line))
        .corner_radius(10)
        .inner_margin(Margin::symmetric(20, 16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// The frame of a dialog.
pub fn dialog(dark: bool) -> Frame {
    let c = of(dark);
    let shadow = Shadow { offset: [0, 6], blur: 24, spread: 0, color: Color32::from_black_alpha(70) };
    Frame::new().fill(c.card).stroke(Stroke::new(1.0, c.line)).corner_radius(12).inner_margin(Margin::symmetric(24, 20)).shadow(shadow)
}

/// A coloured line of text. True when its Close was pressed.
pub fn note(ui: &mut Ui, text: &str, colors: (Color32, Color32), can_close: bool) -> bool {
    note_with(ui, text, colors, |ui| can_close && link(ui, "Close").clicked())
}

/// The same, with something else to press on its right.
pub fn note_with<R>(ui: &mut Ui, text: &str, (fill, ink): (Color32, Color32), right: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(fill)
        .corner_radius(8)
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            beside(ui, |ui| ui.add(egui::Label::new(RichText::new(text).color(ink)).wrap().selectable(true)), right).1
        })
        .inner
}

/// Text on the left, something to press on the right.
pub fn beside<A, B>(ui: &mut Ui, left: impl FnOnce(&mut Ui) -> A, right: impl FnOnce(&mut Ui) -> B) -> (A, B) {
    let out = ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
        let b = right(ui);
        ui.add_space(12.0);
        let a = ui
            .with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(ui.available_width());
                left(ui)
            })
            .inner;
        (a, b)
    });
    out.inner
}

pub fn rule(ui: &mut Ui) {
    let c = colors(ui).line;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 0.0, c);
}
