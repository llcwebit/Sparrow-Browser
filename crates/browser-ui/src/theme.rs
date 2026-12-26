use eframe::egui::{self, Color32, Rounding, Stroke, Visuals};

pub struct ChromeColors;

impl ChromeColors {
    pub const TAB_STRIP_BG: Color32 = Color32::from_rgb(223, 236, 243);
    pub const TAB_STRIP_INCOGNITO: Color32 = Color32::from_rgb(32, 33, 36);
    pub const TAB_ACTIVE_BG: Color32 = Color32::WHITE;
    pub const TAB_HOVER_BG: Color32 = Color32::from_rgba_premultiplied(255, 255, 255, 140);
    pub const TAB_DIVIDER: Color32 = Color32::from_rgb(189, 204, 214);

    pub const TOOLBAR_BG: Color32 = Color32::WHITE;
    pub const TOOLBAR_BORDER: Color32 = Color32::from_rgb(225, 227, 230);

    pub const OMNIBOX_BG: Color32 = Color32::from_rgb(237, 242, 250);
    pub const OMNIBOX_HOVER_BG: Color32 = Color32::from_rgb(229, 235, 245);
    pub const OMNIBOX_FOCUS_BORDER: Color32 = Color32::from_rgb(11, 87, 208);

    pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(31, 31, 31);
    pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(95, 99, 104);
    pub const ACCENT_BLUE: Color32 = Color32::from_rgb(11, 87, 208);
    pub const ACCENT_BLUE_LIGHT: Color32 = Color32::from_rgb(211, 227, 253);
    pub const ICON_HOVER_BG: Color32 = Color32::from_rgb(232, 234, 237);
    pub const CLOSE_HOVER_BG: Color32 = Color32::from_rgb(232, 17, 35);
    pub const SURFACE_CARD: Color32 = Color32::from_rgb(248, 250, 253);
    pub const PAGE_BG: Color32 = Color32::WHITE;
}

pub fn apply_chrome_visuals(ctx: &egui::Context) {
    let mut visuals = Visuals::light();
    visuals.window_fill = Color32::WHITE;
    visuals.panel_fill = Color32::WHITE;
    visuals.window_rounding = Rounding::same(12.0);
    visuals.window_stroke = Stroke::new(1.0, ChromeColors::TOOLBAR_BORDER);
    visuals.widgets.noninteractive.bg_fill = Color32::WHITE;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, ChromeColors::TEXT_PRIMARY);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(241, 243, 244);
    visuals.widgets.inactive.rounding = Rounding::same(8.0);
    visuals.widgets.hovered.bg_fill = ChromeColors::ICON_HOVER_BG;
    visuals.widgets.hovered.rounding = Rounding::same(8.0);
    visuals.widgets.active.bg_fill = ChromeColors::ACCENT_BLUE_LIGHT;
    visuals.widgets.active.rounding = Rounding::same(8.0);
    visuals.selection.bg_fill = ChromeColors::ACCENT_BLUE_LIGHT;
    visuals.selection.stroke = Stroke::new(1.0, ChromeColors::ACCENT_BLUE);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(6.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    ctx.set_style(style);
}
