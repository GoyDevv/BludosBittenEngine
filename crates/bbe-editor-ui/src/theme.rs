use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Margin, Stroke, Style, Visuals,
    style::HandleShape, vec2,
};
use std::sync::Arc;

const PLUS_JAKARTA_SANS_FONT_BYTES: &[u8] = include_bytes!("../assets/fonts/plus_jakarta_sans.ttf");

pub struct DockMetrics;

impl DockMetrics {
    pub const GAP: f32 = 6.0;
    pub const COLLAPSED_RAIL_W: f32 = 34.0;
    pub const SPLITTER_HIT_THICKNESS: f32 = 14.0;
    pub const EXPLORER_DEFAULT_W: f32 = 196.0;
    pub const EXPLORER_MIN_W: f32 = 140.0;
    pub const EXPLORER_MAX_W: f32 = 360.0;
    pub const EXPLORER_COLLAPSE_THRESHOLD: f32 = 84.0;
    pub const PROPERTIES_DEFAULT_W: f32 = 248.0;
    pub const PROPERTIES_MIN_W: f32 = 196.0;
    pub const PROPERTIES_MAX_W: f32 = 420.0;
    pub const PROPERTIES_COLLAPSE_THRESHOLD: f32 = 110.0;
    pub const BOTTOM_DEFAULT_H: f32 = 168.0;
    pub const BOTTOM_MIN_H: f32 = 104.0;
    pub const BOTTOM_MAX_FRAC: f32 = 0.65;
    pub const BOTTOM_COLLAPSE_THRESHOLD: f32 = 64.0;
    pub const VIEWPORT_MIN_W: f32 = 160.0;
    pub const VIEWPORT_MIN_H: f32 = 110.0;
}

pub struct Palette;

impl Palette {
    pub const BG_DEEP: Color32 = Color32::from_rgb(0x09, 0x0A, 0x0D);
    pub const BG_BAR: Color32 = Color32::from_rgb(0x0E, 0x0F, 0x13);
    pub const BG_INPUT: Color32 = Color32::from_rgb(0x0B, 0x0C, 0x0F);
    pub const BG_PANEL: Color32 = Color32::from_rgb(0x10, 0x11, 0x15);
    pub const BG_SURFACE: Color32 = Color32::from_rgb(0x16, 0x18, 0x1F);
    pub const BG_ELEVATED: Color32 = Color32::from_rgb(0x1E, 0x20, 0x28);
    pub const BG_HOVER: Color32 = Color32::from_rgb(0x26, 0x29, 0x33);
    pub const BG_ACTIVE: Color32 = Color32::from_rgb(0x2B, 0x2E, 0x38);
    pub const ROW_SEP: Color32 = Color32::from_rgb(0x19, 0x1B, 0x22);
    pub const BORDER: Color32 = Color32::from_rgb(0x22, 0x24, 0x2C);
    pub const BORDER_BRIGHT: Color32 = Color32::from_rgb(0x32, 0x36, 0x42);
    pub const BORDER_STRONG: Color32 = Color32::from_rgb(0x32, 0x36, 0x42);
    pub const ACCENT: Color32 = Color32::from_rgb(0xEC, 0xEE, 0xF2);
    pub const ACCENT_SOFT: Color32 = Color32::from_rgb(0x2B, 0x2E, 0x38);
    pub const SUCCESS: Color32 = Color32::from_rgb(0x4F, 0xC8, 0x7A);
    pub const WARNING: Color32 = Color32::from_rgb(0xE6, 0xA2, 0x3C);
    pub const AMBER: Color32 = Color32::from_rgb(0xE6, 0xA2, 0x3C);
    pub const DANGER: Color32 = Color32::from_rgb(0xEB, 0x57, 0x57);
    pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xEC, 0xEE, 0xF2);
    pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0xC4, 0xC8, 0xD2);
    pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x88, 0x8D, 0x99);
    pub const AXIS_X: Color32 = Color32::from_rgb(0xEB, 0x57, 0x57);
    pub const AXIS_Y: Color32 = Color32::from_rgb(0x4F, 0xC8, 0x7A);
    pub const AXIS_Z: Color32 = Color32::from_rgb(0x6E, 0x9C, 0xF2);
}

pub fn apply_studio_theme(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "plus_jakarta_sans".to_owned(),
        Arc::new(FontData::from_static(PLUS_JAKARTA_SANS_FONT_BYTES)),
    );
    fonts.font_data.insert(
        "lucide".to_owned(),
        Arc::new(FontData::from_static(crate::icons::LUCIDE_FONT_BYTES)),
    );
    if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
        prop.insert(0, "plus_jakarta_sans".to_owned());
        prop.insert(1, "lucide".to_owned());
    }
    if let Some(mono) = fonts.families.get_mut(&FontFamily::Monospace) {
        let insert_idx = usize::from(!mono.is_empty());
        mono.insert(insert_idx, "lucide".to_owned());
    }
    ctx.set_fonts(fonts);

    let mut visuals = Visuals::dark();
    visuals.panel_fill = Palette::BG_PANEL;
    visuals.window_fill = Palette::BG_PANEL;
    visuals.extreme_bg_color = Palette::BG_INPUT;
    visuals.faint_bg_color = Palette::BG_SURFACE;
    visuals.code_bg_color = Palette::BG_DEEP;
    visuals.override_text_color = Some(Palette::TEXT_PRIMARY);
    visuals.hyperlink_color = Palette::ACCENT;
    visuals.warn_fg_color = Palette::WARNING;
    visuals.error_fg_color = Palette::DANGER;

    visuals.selection.bg_fill = Palette::BG_ACTIVE;
    visuals.selection.stroke = Stroke::new(1.0_f32, Palette::BORDER_BRIGHT);

    visuals.slider_trailing_fill = true;
    visuals.handle_shape = HandleShape::Circle;

    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.window_stroke = Stroke::new(1.0_f32, Palette::BORDER_BRIGHT);
    visuals.menu_corner_radius = CornerRadius::same(6);
    visuals.popup_shadow = egui::Shadow {
        offset: [0, 6],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(160),
    };
    visuals.window_shadow = egui::Shadow {
        offset: [0, 10],
        blur: 22,
        spread: 0,
        color: Color32::from_black_alpha(180),
    };

    visuals.widgets.noninteractive.bg_fill = Palette::BG_PANEL;
    visuals.widgets.noninteractive.weak_bg_fill = Palette::BG_SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Palette::BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, Palette::TEXT_SECONDARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(5);

    visuals.widgets.inactive.bg_fill = Palette::BG_SURFACE;
    visuals.widgets.inactive.weak_bg_fill = Palette::BG_SURFACE;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Palette::BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, Palette::TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(5);

    visuals.widgets.hovered.bg_fill = Palette::BG_HOVER;
    visuals.widgets.hovered.weak_bg_fill = Palette::BG_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Palette::BORDER_BRIGHT);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Palette::TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(5);

    visuals.widgets.active.bg_fill = Palette::BG_ACTIVE;
    visuals.widgets.active.weak_bg_fill = Palette::BG_ACTIVE;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, Palette::ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Palette::TEXT_PRIMARY);
    visuals.widgets.active.corner_radius = CornerRadius::same(5);

    visuals.widgets.open.bg_fill = Palette::BG_ELEVATED;
    visuals.widgets.open.weak_bg_fill = Palette::BG_HOVER;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, Palette::BORDER_BRIGHT);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, Palette::TEXT_PRIMARY);
    visuals.widgets.open.corner_radius = CornerRadius::same(5);

    let mut style: Style = (*ctx.style()).clone();
    style.visuals = visuals;
    style.spacing.item_spacing = vec2(6.0, 4.0);
    style.spacing.button_padding = vec2(7.0, 3.0);
    style.spacing.interact_size = vec2(28.0, 20.0);
    style.spacing.window_margin = Margin::same(8);
    style.spacing.menu_margin = Margin::same(5);
    style.spacing.indent = 12.0;
    style.spacing.slider_width = 96.0;
    style.spacing.combo_width = 96.0;
    style.spacing.scroll.bar_width = 5.0;
    style.spacing.scroll.floating = true;

    ctx.set_style(style);
}

pub fn apply_input_visuals(ui: &mut egui::Ui) {
    let w = &mut ui.style_mut().visuals.widgets;
    w.inactive.bg_fill = Palette::BG_INPUT;
    w.inactive.weak_bg_fill = Palette::BG_INPUT;
    w.inactive.bg_stroke = Stroke::new(1.0_f32, Palette::BORDER);
    w.inactive.corner_radius = CornerRadius::same(4);
    w.hovered.bg_fill = Palette::BG_SURFACE;
    w.hovered.weak_bg_fill = Palette::BG_SURFACE;
    w.hovered.bg_stroke = Stroke::new(1.0_f32, Palette::BORDER_BRIGHT);
    w.hovered.corner_radius = CornerRadius::same(4);
    w.active.bg_fill = Palette::BG_SURFACE;
    w.active.weak_bg_fill = Palette::BG_SURFACE;
    w.active.bg_stroke = Stroke::new(1.0_f32, Palette::ACCENT);
    w.active.corner_radius = CornerRadius::same(4);
    w.open.bg_fill = Palette::BG_SURFACE;
    w.open.weak_bg_fill = Palette::BG_SURFACE;
    w.open.bg_stroke = Stroke::new(1.0_f32, Palette::BORDER_BRIGHT);
    w.open.corner_radius = CornerRadius::same(4);
}
