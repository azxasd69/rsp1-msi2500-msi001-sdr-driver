//! Цветовая палитра и глобальная настройка стиля egui.

use eframe::egui::{self, Color32, CornerRadius, FontId, Stroke};

// Палитра «лабораторный прибор»: графитовые поверхности и фосфорно-бирюзовый
// акцент, а не универсальный синий SaaS-дашборда. Жёлтый/красный — только статусы.
pub const BG: Color32 = Color32::from_rgb(12, 16, 20);
pub const SIDEBAR: Color32 = Color32::from_rgb(16, 21, 27);
pub const CARD: Color32 = Color32::from_rgb(20, 27, 34);
pub const SURFACE: Color32 = Color32::from_rgb(25, 34, 43);
pub const SURFACE_2: Color32 = Color32::from_rgb(32, 44, 54);
pub const CONSOLE_BG: Color32 = Color32::from_rgb(7, 11, 14);
pub const BORDER: Color32 = Color32::from_rgb(37, 50, 61);
/// Контур интерактивных элементов: контраст ≥ 3:1 к CARD/BG (WCAG 1.4.11).
pub const BORDER_STRONG: Color32 = Color32::from_rgb(92, 112, 126);

pub const TEXT: Color32 = Color32::from_rgb(233, 240, 244);
pub const MUTED: Color32 = Color32::from_rgb(143, 160, 172);
pub const LOG_TEXT: Color32 = Color32::from_rgb(190, 205, 214);

pub const ACCENT: Color32 = Color32::from_rgb(62, 205, 187);
/// Тёмный текст на фосфорно-бирюзовой заливке (контраст ≥ 7:1).
pub const ON_ACCENT: Color32 = Color32::from_rgb(6, 20, 18);
/// Текст и иконки на фоне ACCENT_BG: контраст ≥ 4,5:1.
pub const ACCENT_TEXT: Color32 = Color32::from_rgb(163, 238, 229);
pub const ACCENT_BG: Color32 = Color32::from_rgb(15, 53, 50);
pub const SUCCESS: Color32 = Color32::from_rgb(92, 215, 154);
pub const SUCCESS_BG: Color32 = Color32::from_rgb(14, 48, 36);
pub const WARNING: Color32 = Color32::from_rgb(232, 180, 86);
pub const WARNING_BG: Color32 = Color32::from_rgb(56, 40, 14);
pub const DANGER: Color32 = Color32::from_rgb(240, 108, 104);
pub const DANGER_BG: Color32 = Color32::from_rgb(60, 22, 24);

pub fn configure_style(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Dark);
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = SURFACE;
    v.extreme_bg_color = CONSOLE_BG;
    v.selection.bg_fill = ACCENT_BG;
    v.selection.stroke = Stroke::new(2.0, ACCENT);

    v.widgets.noninteractive.bg_fill = CARD;
    v.widgets.noninteractive.weak_bg_fill = CARD;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    v.widgets.inactive.bg_fill = SURFACE;
    v.widgets.inactive.weak_bg_fill = SURFACE;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_STRONG);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.inactive.corner_radius = CornerRadius::same(8);

    v.widgets.hovered.bg_fill = SURFACE_2;
    v.widgets.hovered.weak_bg_fill = SURFACE_2;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.hovered.corner_radius = CornerRadius::same(8);

    v.widgets.active.bg_fill = ACCENT_BG;
    v.widgets.active.weak_bg_fill = ACCENT_BG;
    v.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    v.widgets.active.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.active.corner_radius = CornerRadius::same(8);

    v.widgets.open.bg_fill = SURFACE_2;
    v.widgets.open.weak_bg_fill = SURFACE_2;
    v.widgets.open.bg_stroke = Stroke::new(1.0, ACCENT);
    v.widgets.open.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.open.corner_radius = CornerRadius::same(8);

    style.visuals = v;
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 8.0);
    style.spacing.interact_size = egui::vec2(44.0, 34.0);
    style
        .text_styles
        .insert(egui::TextStyle::Heading, FontId::proportional(24.0));
    style
        .text_styles
        .insert(egui::TextStyle::Body, FontId::proportional(14.0));
    style
        .text_styles
        .insert(egui::TextStyle::Button, FontId::proportional(14.0));
    style
        .text_styles
        .insert(egui::TextStyle::Monospace, FontId::monospace(12.0));
    style
        .text_styles
        .insert(egui::TextStyle::Small, FontId::proportional(12.0));
    let light = style.clone();
    ctx.set_style_of(egui::Theme::Dark, std::sync::Arc::new(style));
    ctx.set_style_of(egui::Theme::Light, std::sync::Arc::new(light));
}
