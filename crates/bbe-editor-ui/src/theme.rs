use egui::{Color32, CornerRadius, Margin, Stroke, Style, Visuals, vec2};

pub struct Palette;

impl Palette {
    pub const BG_DEEP: Color32 = Color32::from_rgb(0x11, 0x13, 0x18);
    pub const BG_PANEL: Color32 = Color32::from_rgb(0x17, 0x1A, 0x22);
    pub const BG_SURFACE: Color32 = Color32::from_rgb(0x1F, 0x24, 0x30);
    pub const BG_HOVER: Color32 = Color32::from_rgb(0x27, 0x2D, 0x3C);
    pub const BG_ACTIVE: Color32 = Color32::from_rgb(0x2E, 0x36, 0x48);
    pub const BORDER: Color32 = Color32::from_rgb(0x2D, 0x33, 0x42);
    pub const BORDER_STRONG: Color32 = Color32::from_rgb(0x3D, 0x45, 0x59);
    pub const ACCENT: Color32 = Color32::from_rgb(0x3B, 0x82, 0xF6);
    pub const ACCENT_SOFT: Color32 = Color32::from_rgb(0x1E, 0x3A, 0x5F);
    pub const AMBER: Color32 = Color32::from_rgb(0xF5, 0x9E, 0x0B);
    pub const SUCCESS: Color32 = Color32::from_rgb(0x22, 0xC5, 0x5E);
    pub const DANGER: Color32 = Color32::from_rgb(0xEF, 0x44, 0x44);
    pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xE6, 0xEA, 0xF2);
    pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x94, 0xA3, 0xB8);
    pub const AXIS_X: Color32 = Color32::from_rgb(0xEF, 0x44, 0x44);
    pub const AXIS_Y: Color32 = Color32::from_rgb(0x22, 0xC5, 0x5E);
    pub const AXIS_Z: Color32 = Color32::from_rgb(0x3B, 0x82, 0xF6);
}

pub fn apply_studio_theme(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = Palette::BG_PANEL;
    visuals.window_fill = Palette::BG_PANEL;
    visuals.extreme_bg_color = Palette::BG_DEEP;
    visuals.faint_bg_color = Palette::BG_SURFACE;
    visuals.code_bg_color = Palette::BG_DEEP;
    visuals.override_text_color = Some(Palette::TEXT_PRIMARY);
    visuals.hyperlink_color = Palette::ACCENT;
    visuals.warn_fg_color = Palette::AMBER;
    visuals.error_fg_color = Palette::DANGER;

    visuals.selection.bg_fill = Palette::ACCENT_SOFT;
    visuals.selection.stroke = Stroke::new(1.0_f32, Palette::ACCENT);

    visuals.window_corner_radius = CornerRadius::same(4);
    visuals.window_stroke = Stroke::new(1.0_f32, Palette::BORDER);
    visuals.menu_corner_radius = CornerRadius::same(4);
    visuals.popup_shadow = egui::Shadow {
        offset: [0, 4],
        blur: 10,
        spread: 0,
        color: Color32::from_black_alpha(110),
    };
    visuals.window_shadow = egui::Shadow {
        offset: [0, 6],
        blur: 14,
        spread: 0,
        color: Color32::from_black_alpha(130),
    };

    visuals.widgets.noninteractive.bg_fill = Palette::BG_PANEL;
    visuals.widgets.noninteractive.weak_bg_fill = Palette::BG_SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Palette::BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, Palette::TEXT_MUTED);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(3);

    visuals.widgets.inactive.bg_fill = Palette::BG_SURFACE;
    visuals.widgets.inactive.weak_bg_fill = Palette::BG_SURFACE;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Palette::BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, Palette::TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(3);

    visuals.widgets.hovered.bg_fill = Palette::BG_HOVER;
    visuals.widgets.hovered.weak_bg_fill = Palette::BG_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Palette::ACCENT);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Palette::TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(3);

    visuals.widgets.active.bg_fill = Palette::BG_ACTIVE;
    visuals.widgets.active.weak_bg_fill = Palette::ACCENT_SOFT;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, Palette::ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Palette::TEXT_PRIMARY);
    visuals.widgets.active.corner_radius = CornerRadius::same(3);

    visuals.widgets.open.bg_fill = Palette::BG_SURFACE;
    visuals.widgets.open.weak_bg_fill = Palette::BG_HOVER;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, Palette::ACCENT);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, Palette::TEXT_PRIMARY);
    visuals.widgets.open.corner_radius = CornerRadius::same(3);

    let mut style: Style = (*ctx.style()).clone();
    style.visuals = visuals;
    style.spacing.item_spacing = vec2(6.0, 4.0);
    style.spacing.button_padding = vec2(7.0, 3.0);
    style.spacing.interact_size = vec2(32.0, 24.0);
    style.spacing.window_margin = Margin::same(6);
    style.spacing.menu_margin = Margin::same(4);
    style.spacing.indent = 14.0;
    style.spacing.slider_width = 110.0;
    style.spacing.combo_width = 110.0;
    style.spacing.scroll.bar_width = 7.0;
    style.spacing.scroll.floating = true;

    ctx.set_style(style);
}
