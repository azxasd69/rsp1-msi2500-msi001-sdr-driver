//! Переиспользуемые виджеты панели.

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, RichText, Stroke,
};

use crate::theme::{
    ACCENT, ACCENT_BG, ACCENT_TEXT, BORDER, CARD, CONSOLE_BG, DANGER, DANGER_BG, LOG_TEXT, MUTED,
    SUCCESS, SUCCESS_BG, SURFACE, SURFACE_2, TEXT, WARNING, WARNING_BG,
};

fn card_frame() -> Frame {
    Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
}

pub fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    card_frame()
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Отложенная отрисовка фона карточки: позволяет после отрисовки обеих колонок
/// растянуть более короткую карточку до высоты высокой, выровняв нижние края.
pub struct CardPaint {
    painter: egui::Painter,
    shape_idx: egui::layers::ShapeIdx,
    frame: Frame,
    content_rect: egui::Rect,
    outer_rect: egui::Rect,
}

impl CardPaint {
    pub fn outer_height(&self) -> f32 {
        self.outer_rect.height()
    }

    pub fn stretch_to(&mut self, target_outer_height: f32) {
        let extra = target_outer_height - self.outer_rect.height();
        if extra <= 0.5 {
            return;
        }
        let content_rect = egui::Rect::from_min_max(
            self.content_rect.min,
            egui::pos2(self.content_rect.max.x, self.content_rect.max.y + extra),
        );
        self.painter
            .set(self.shape_idx, self.frame.paint(content_rect));
        self.outer_rect.max.y += extra;
    }
}

fn card_tracked<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> (R, CardPaint) {
    let frame = card_frame();
    let shape_idx = ui.painter().add(egui::Shape::Noop);
    let outer_bounds = ui.available_rect_before_wrap();
    let mut content_max = outer_bounds - frame.total_margin();
    content_max.max.x = content_max.max.x.max(content_max.min.x);
    content_max.max.y = content_max.max.y.max(content_max.min.y);
    let mut content_ui = ui.new_child(egui::UiBuilder::new().max_rect(content_max));
    content_ui.set_width(content_ui.available_width());
    let ret = add(&mut content_ui);
    let content_rect = content_ui.min_rect();
    if ui.is_rect_visible(frame.widget_rect(content_rect)) {
        ui.painter().set(shape_idx, frame.paint(content_rect));
    }
    let response = ui.allocate_rect(frame.outer_rect(content_rect), egui::Sense::hover());
    (
        ret,
        CardPaint {
            painter: ui.painter().clone(),
            shape_idx,
            frame,
            content_rect,
            outer_rect: response.rect,
        },
    )
}

/// Две колонки с карточками одинаковой высоты (нижние края выровнены).
/// На узком экране карточки складываются одна под другой.
pub fn two_cards(
    ui: &mut egui::Ui,
    min_col_width: f32,
    left: impl FnOnce(&mut egui::Ui),
    right: impl FnOnce(&mut egui::Ui),
) {
    if ui.available_width() >= min_col_width * 2.0 + 12.0 {
        let mut left_card = None;
        let mut right_card = None;
        ui.columns(2, |cols| {
            let (_, lp) = card_tracked(&mut cols[0], left);
            left_card = Some(lp);
            let (_, rp) = card_tracked(&mut cols[1], right);
            right_card = Some(rp);
        });
        if let (Some(mut l), Some(mut r)) = (left_card, right_card) {
            let height = l.outer_height().max(r.outer_height());
            l.stretch_to(height);
            r.stretch_to(height);
        }
    } else {
        card(ui, left);
        ui.add_space(12.0);
        card(ui, right);
    }
}

pub fn card_title(ui: &mut egui::Ui, title: &str, subtitle: Option<&str>) {
    ui.label(RichText::new(title).size(15.0).strong().color(TEXT));
    if let Some(s) = subtitle {
        ui.label(RichText::new(s).size(11.5).color(MUTED));
    }
    ui.add_space(8.0);
}

/// Заголовок карточки с действием/бейджем справа; подзаголовок всегда под заголовком.
pub fn card_header(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: Option<&str>,
    right: impl FnOnce(&mut egui::Ui),
) {
    if ui.available_width() >= 500.0 {
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).size(15.0).strong().color(TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| right(ui));
        });
    } else {
        ui.label(RichText::new(title).size(15.0).strong().color(TEXT));
        action_row(ui, right);
    }
    if let Some(s) = subtitle {
        ui.label(RichText::new(s).size(11.5).color(MUTED));
    }
    ui.add_space(8.0);
}

/// Шапка страницы: заголовок с действиями справа, подзаголовок отдельной строкой
/// (исключает наложение длинного подзаголовка на правые контролы).
pub fn page_header(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    actions: impl FnOnce(&mut egui::Ui),
) {
    if ui.available_width() >= 760.0 {
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).size(24.0).strong().color(TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| actions(ui));
        });
        ui.label(RichText::new(subtitle).size(12.5).color(MUTED));
    } else {
        ui.label(RichText::new(title).size(24.0).strong().color(TEXT));
        ui.label(RichText::new(subtitle).size(12.5).color(MUTED));
        ui.add_space(6.0);
        action_row(ui, actions);
    }
    ui.add_space(14.0);
}

pub fn badge(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32) {
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.5).strong().color(fg));
        });
}

pub fn banner(ui: &mut egui::Ui, ok: bool, text: &str) {
    let (fg, bg) = if ok {
        (SUCCESS, SUCCESS_BG)
    } else {
        (DANGER, DANGER_BG)
    };
    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0, fg))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                dot(ui, fg);
                ui.label(RichText::new(text).size(12.5).color(TEXT));
            });
        });
}

pub fn warning_banner(ui: &mut egui::Ui, text: &str) {
    Frame::new()
        .fill(WARNING_BG)
        .stroke(Stroke::new(1.0, WARNING))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(text).size(12.0).color(WARNING));
        });
}

pub fn dot(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.5, color);
}

/// Маленький значок «?» с поясняющей подсказкой для новичков.
/// Рисуется как отдельная кликабельная область 18×18 px, чтобы подсказка
/// надёжно срабатывала при наведении (символ «?» сам по себе слишком узкий).
pub fn help_marker(ui: &mut egui::Ui, tip: &str) {
    if tip.is_empty() {
        return;
    }
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
    let resp = resp.on_hover_cursor(egui::CursorIcon::Help);
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let center = rect.center();
        if resp.hovered() {
            painter.circle_filled(center, 8.0, SURFACE);
        }
        painter.text(
            center,
            Align2::CENTER_CENTER,
            "?",
            FontId::proportional(12.0),
            if resp.hovered() { TEXT } else { MUTED },
        );
    }
    resp.on_hover_text(tip);
}

/// Короткое пояснение, видимое прямо в плитке под элементом.
pub fn hint_text(ui: &mut egui::Ui, text: &str) {
    if text.is_empty() {
        return;
    }
    ui.add(
        egui::Label::new(RichText::new(text).size(10.5).color(MUTED))
            .wrap()
            .selectable(false),
    );
}

/// Подпись и контрол как одно целое (не разрываются при переносе).
/// Подпись усекается с многоточием, чтобы контрол не «убегал» вправо на узкой колонке.
pub fn labeled(ui: &mut egui::Ui, label: &str, tip: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            let resp =
                ui.add(egui::Label::new(RichText::new(label).size(12.0).color(MUTED)).wrap());
            if !tip.is_empty() {
                resp.on_hover_text(tip);
            }
            add(ui);
        });
        hint_text(ui, tip);
    });
}

/// Поле формы: подпись сверху, контрол снизу, пояснение — в самой плитке.
pub fn field(ui: &mut egui::Ui, label: &str, tip: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.vertical(|ui| {
        let resp = ui.add(egui::Label::new(RichText::new(label).size(12.0).color(MUTED)).wrap());
        if !tip.is_empty() {
            resp.on_hover_text(tip);
        }
        add(ui);
        hint_text(ui, tip);
    });
}

/// Поле формы фиксированной ширины: выравнивает элементы в строках и колонках.
/// Подсказка показывается под контролом прямо в плитке.
pub fn field_w(
    ui: &mut egui::Ui,
    width: f32,
    label: &str,
    tip: &str,
    add: impl FnOnce(&mut egui::Ui),
) {
    ui.vertical(|ui| {
        ui.set_width(width);
        let resp = ui.add(egui::Label::new(RichText::new(label).size(12.0).color(MUTED)).wrap());
        if !tip.is_empty() {
            resp.on_hover_text(tip);
        }
        add(ui);
        hint_text(ui, tip);
    });
}

/// Подзаголовок секции внутри карточки с тонким разделителем.
pub fn section_header(ui: &mut egui::Ui, text: &str) {
    section_header_t(ui, text, "");
}

/// Подзаголовок секции с видимым пояснением под ним.
pub fn section_header_t(ui: &mut egui::Ui, text: &str, tip: &str) {
    ui.add_space(6.0);
    ui.add(egui::Separator::default().spacing(8.0));
    ui.add_space(4.0);
    let resp = ui.label(RichText::new(text).size(11.0).strong().color(MUTED));
    if !tip.is_empty() {
        resp.on_hover_text(tip);
    }
    hint_text(ui, tip);
    ui.add_space(2.0);
}

/// Строка действий под формой: кнопки одинаковой высоты с ровными промежутками.
pub fn action_row(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
        add(ui);
    });
}

/// Две колонки на широком экране, одна под другой — на узком.
pub fn two_columns(
    ui: &mut egui::Ui,
    min_col_width: f32,
    left: impl FnOnce(&mut egui::Ui),
    right: impl FnOnce(&mut egui::Ui),
) {
    if ui.available_width() >= min_col_width * 2.0 + 12.0 {
        ui.columns(2, |cols| {
            left(&mut cols[0]);
            right(&mut cols[1]);
        });
    } else {
        left(ui);
        ui.add_space(12.0);
        right(ui);
    }
}

/// Три колонки на широком экране, одна под другой — на узком.
pub fn three_columns<A, B, C>(ui: &mut egui::Ui, min_col_width: f32, first: A, second: B, third: C)
where
    A: FnOnce(&mut egui::Ui),
    B: FnOnce(&mut egui::Ui),
    C: FnOnce(&mut egui::Ui),
{
    if ui.available_width() >= min_col_width * 3.0 + 24.0 {
        ui.columns(3, |cols| {
            first(&mut cols[0]);
            second(&mut cols[1]);
            third(&mut cols[2]);
        });
    } else {
        first(ui);
        ui.add_space(12.0);
        second(ui);
        ui.add_space(12.0);
        third(ui);
    }
}

fn respond_click(resp: egui::Response, enabled: bool, tip: &str) -> bool {
    let clicked = resp.clicked();
    if !tip.is_empty() {
        if enabled {
            resp.on_hover_text(tip);
        } else {
            resp.on_disabled_hover_text(tip);
        }
    }
    clicked
}

pub fn btn_primary(ui: &mut egui::Ui, text: &str, enabled: bool, tip: &str) -> bool {
    let resp = ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(text).strong().color(crate::theme::ON_ACCENT))
            .fill(ACCENT)
            .stroke(Stroke::new(0.0, Color32::TRANSPARENT))
            .corner_radius(CornerRadius::same(8)),
    );
    respond_click(resp, enabled, tip)
}

pub fn btn_secondary(ui: &mut egui::Ui, text: &str, enabled: bool, tip: &str) -> bool {
    let resp = ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(text).color(TEXT))
            .fill(SURFACE)
            .stroke(Stroke::new(1.0, crate::theme::BORDER_STRONG))
            .corner_radius(CornerRadius::same(8)),
    );
    respond_click(resp, enabled, tip)
}

pub fn btn_danger(ui: &mut egui::Ui, text: &str, enabled: bool, tip: &str) -> bool {
    let resp = ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(text).color(DANGER))
            .fill(SURFACE)
            .stroke(Stroke::new(1.0, DANGER))
            .corner_radius(CornerRadius::same(8)),
    );
    respond_click(resp, enabled, tip)
}

/// Операции записи/изменения параметров железа: визуально отличаются от чтения.
pub fn btn_warning(ui: &mut egui::Ui, text: &str, enabled: bool, tip: &str) -> bool {
    let resp = ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(text).strong().color(WARNING))
            .fill(SURFACE)
            .stroke(Stroke::new(1.0, WARNING))
            .corner_radius(CornerRadius::same(8)),
    );
    respond_click(resp, enabled, tip)
}

pub fn kv(ui: &mut egui::Ui, label: &str, value: &str) {
    kv_t(ui, label, value, "");
}

/// Строка «метка — значение» с видимым пояснением под строкой.
pub fn kv_t(ui: &mut egui::Ui, label: &str, value: &str, tip: &str) {
    if ui.available_width() < 420.0 {
        kv_block_t(ui, label, value, tip);
        return;
    }
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            let resp = ui.label(RichText::new(label).size(11.5).color(MUTED));
            if !tip.is_empty() {
                resp.on_hover_text(tip);
            }
            ui.add(
                egui::Label::new(RichText::new(value).monospace().size(11.5).color(TEXT)).wrap(),
            );
        });
        hint_text(ui, tip);
    });
}

pub fn kv_block(ui: &mut egui::Ui, label: &str, value: &str) {
    kv_block_t(ui, label, value, "");
}

/// Блок «метка / значение» с видимым пояснением под значением.
pub fn kv_block_t(ui: &mut egui::Ui, label: &str, value: &str, tip: &str) {
    let resp = ui.label(RichText::new(label).size(11.5).color(MUTED));
    if !tip.is_empty() {
        resp.on_hover_text(tip);
    }
    ui.add(egui::Label::new(RichText::new(value).monospace().size(11.5).color(TEXT)).wrap());
    hint_text(ui, tip);
}

/// Строка «метрика — значение» с выравниванием значения по правому краю.
pub fn kv_row(ui: &mut egui::Ui, label: &str, value: &str) {
    kv_row_colored(ui, label, value, TEXT);
}

pub fn kv_row_t(ui: &mut egui::Ui, label: &str, value: &str, tip: &str) {
    kv_row_colored_t(ui, label, value, TEXT, tip);
}

pub fn kv_row_colored(ui: &mut egui::Ui, label: &str, value: &str, color: Color32) {
    kv_row_colored_t(ui, label, value, color, "");
}

pub fn kv_row_colored_t(ui: &mut egui::Ui, label: &str, value: &str, color: Color32, tip: &str) {
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            let resp = ui.label(RichText::new(label).size(11.5).color(MUTED));
            if !tip.is_empty() {
                resp.on_hover_text(tip);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let vresp = ui.label(RichText::new(value).monospace().size(11.5).color(color));
                if !tip.is_empty() {
                    vresp.on_hover_text(tip);
                }
            });
        });
        hint_text(ui, tip);
    });
}

pub fn metric(ui: &mut egui::Ui, label: &str, value: &str) {
    metric_t(ui, label, value, "");
}

pub fn metric_t(ui: &mut egui::Ui, label: &str, value: &str, tip: &str) {
    let resp = ui.label(RichText::new(label).size(12.0).color(MUTED));
    if !tip.is_empty() {
        resp.on_hover_text(tip);
    }
    ui.label(RichText::new(value).size(19.0).strong().color(TEXT));
    hint_text(ui, tip);
}

#[derive(Default)]
pub struct NavStyle {
    pub accent: bool,
}

/// Знак панели в сайдбаре: компактная «спектрограмма» в акцентной плитке.
pub fn brand_mark(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(9), ACCENT_BG);
    painter.rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(1.0, ACCENT),
        egui::StrokeKind::Inside,
    );
    let heights = [7.0, 13.0, 10.0, 16.0, 8.0];
    let base_y = rect.bottom() - 8.0;
    for (i, h) in heights.iter().enumerate() {
        let x = rect.left() + 7.0 + i as f32 * 4.0;
        let bar = egui::Rect::from_min_max(egui::pos2(x, base_y - h), egui::pos2(x + 2.0, base_y));
        painter.rect_filled(bar, CornerRadius::same(1), ACCENT);
    }
}

fn compact_button(
    ui: &mut egui::Ui,
    id: egui::Id,
    rect: egui::Rect,
    label: &str,
    enabled: bool,
    selected: bool,
    tip: &str,
) -> bool {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    let response = if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    };
    let focused = response.has_focus();
    let clicked = enabled && response.clicked();
    let activated = clicked
        || (enabled
            && focused
            && ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space)));
    if clicked {
        response.request_focus();
    }
    let response = if tip.is_empty() {
        response
    } else {
        response.on_hover_text(tip)
    };
    if ui.is_rect_visible(rect) {
        let bg = if !enabled {
            Color32::TRANSPARENT
        } else if selected {
            ACCENT_BG
        } else if response.hovered() {
            SURFACE_2
        } else {
            Color32::TRANSPARENT
        };
        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, CornerRadius::same(6), bg);
        }
        if focused {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(6),
                Stroke::new(1.0, ACCENT),
                egui::StrokeKind::Inside,
            );
        }
        let color = if !enabled {
            MUTED
        } else if selected {
            ACCENT_TEXT
        } else {
            TEXT
        };
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(12.0),
            color,
        );
    }
    activated
}

/// Компактный степпер «− значение +» для нижнего дока сайдбара.
/// Возвращает `(уменьшить, увеличить)`.
pub fn compact_stepper(
    ui: &mut egui::Ui,
    id_salt: &str,
    value: &str,
    dec_enabled: bool,
    inc_enabled: bool,
    dec_tip: &str,
    inc_tip: &str,
) -> (bool, bool) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(100.0, 30.0), egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(7), SURFACE);
        painter.rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(1.0, BORDER),
            egui::StrokeKind::Inside,
        );
    }
    let inner = rect.shrink(1.0);
    let btn_w = 29.0;
    let dec_rect = egui::Rect::from_min_size(inner.min, egui::vec2(btn_w, inner.height()));
    let inc_rect = egui::Rect::from_min_size(
        egui::pos2(inner.right() - btn_w, inner.top()),
        egui::vec2(btn_w, inner.height()),
    );
    let val_rect = egui::Rect::from_min_max(
        egui::pos2(dec_rect.right(), inner.top()),
        egui::pos2(inc_rect.left(), inner.bottom()),
    );
    let dec = compact_button(
        ui,
        ui.scope_id().with((id_salt, "dec")),
        dec_rect,
        "−",
        dec_enabled,
        false,
        dec_tip,
    );
    let inc = compact_button(
        ui,
        ui.scope_id().with((id_salt, "inc")),
        inc_rect,
        "+",
        inc_enabled,
        false,
        inc_tip,
    );
    if ui.is_rect_visible(rect) {
        ui.painter().text(
            val_rect.center(),
            Align2::CENTER_CENTER,
            value,
            FontId::monospace(12.0),
            TEXT,
        );
    }
    (dec, inc)
}

/// Компактный сегментный переключатель для сайдбара.
/// `options`: (подпись, выбрано, подсказка). Возвращает индекс нажатого пункта.
pub fn compact_segmented(
    ui: &mut egui::Ui,
    id_salt: &str,
    width: f32,
    options: &[(&str, bool, &str)],
) -> Option<usize> {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 30.0), egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(7), SURFACE);
        painter.rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(1.0, BORDER),
            egui::StrokeKind::Inside,
        );
    }
    if options.is_empty() {
        return None;
    }
    let inner = rect.shrink(1.0);
    let seg_w = inner.width() / options.len() as f32;
    let mut clicked = None;
    for (i, (label, selected, tip)) in options.iter().enumerate() {
        let seg = egui::Rect::from_min_size(
            egui::pos2(inner.left() + i as f32 * seg_w, inner.top()),
            egui::vec2(seg_w, inner.height()),
        );
        if compact_button(
            ui,
            ui.scope_id().with((id_salt, i)),
            seg,
            label,
            true,
            *selected,
            tip,
        ) {
            clicked = Some(i);
        }
    }
    clicked
}

pub fn nav_item(ui: &mut egui::Ui, title: &str, subtitle: &str, selected: bool) -> bool {
    nav_item_styled(ui, title, subtitle, selected, NavStyle::default())
}

/// Пункт боковой навигации. `style.accent` выделяет заголовок акцентным цветом,
/// чтобы привлечь внимание к специализированным разделам (например, «Оборудование»).
pub fn nav_item_styled(
    ui: &mut egui::Ui,
    title: &str,
    subtitle: &str,
    selected: bool,
    style: NavStyle,
) -> bool {
    let compact = subtitle.is_empty();
    let height = if compact { 28.0 } else { 54.0 };
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), height),
        egui::Sense::click(),
    );
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let focused = response.has_focus();
    let clicked = response.clicked();
    if clicked {
        response.request_focus();
    }
    if ui.is_rect_visible(rect) {
        let bg = if selected {
            ACCENT_BG
        } else if response.hovered() {
            SURFACE
        } else {
            Color32::TRANSPARENT
        };
        if bg != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
        }
        if selected || focused {
            let bar = egui::Rect::from_min_max(
                rect.left_top() + egui::vec2(0.0, 9.0),
                rect.left_bottom() + egui::vec2(3.0, -9.0),
            );
            ui.painter().rect_filled(bar, CornerRadius::same(2), ACCENT);
        }
        if focused {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(8),
                Stroke::new(1.0, ACCENT),
                egui::StrokeKind::Inside,
            );
        }
        let title_color = if selected {
            ACCENT_TEXT
        } else if style.accent {
            WARNING
        } else {
            TEXT
        };
        let row_painter = ui.painter().with_clip_rect(rect);
        row_painter.text(
            if compact {
                rect.left_center() + egui::vec2(14.0, 0.0)
            } else {
                rect.left_top() + egui::vec2(14.0, 9.0)
            },
            if compact {
                Align2::LEFT_CENTER
            } else {
                Align2::LEFT_TOP
            },
            title,
            FontId::proportional(14.5),
            title_color,
        );
        if !compact {
            row_painter.text(
                rect.left_top() + egui::vec2(14.0, 30.0),
                Align2::LEFT_TOP,
                subtitle,
                FontId::proportional(11.0),
                if selected { LOG_TEXT } else { MUTED },
            );
        }
    }
    clicked
        || (focused
            && ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space)))
}

pub fn console_frame<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    Frame::new()
        .fill(CONSOLE_BG)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Мини-график (sparkline): значения слева направо, база 0 (все величины неотрицательные).
/// Подпись значения рисуется вызывающей стороной отдельно, чтобы не перекрывать линию.
pub fn sparkline(
    ui: &mut egui::Ui,
    lang: crate::i18n::Language,
    values: &[f64],
    color: Color32,
    height: f32,
) {
    let width = ui.available_width().max(120.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(6), CONSOLE_BG);
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, BORDER),
        egui::StrokeKind::Inside,
    );
    if values.len() < 2 {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            lang.pick("накопление данных…", "collecting data…"),
            FontId::proportional(11.0),
            MUTED,
        );
        return;
    }
    let max = values.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    if max <= 0.0 {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            lang.pick("нет событий за окно", "no events in window"),
            FontId::proportional(11.0),
            MUTED,
        );
        return;
    }
    let pad = 4.0;
    let inner = rect.shrink(pad);
    let n = values.len();
    let mut points = Vec::with_capacity(n);
    for (i, v) in values.iter().enumerate() {
        let x = inner.left() + inner.width() * (i as f32) / ((n - 1) as f32);
        let y = inner.bottom() - inner.height() * (((*v).clamp(0.0, max) / max) as f32);
        points.push(egui::pos2(x, y));
    }
    painter.add(egui::Shape::line(points, Stroke::new(1.5, color)));
}

/// Группировка разрядов числа пробелами: 1234567 → «1 234 567».
pub fn fmt_count(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

pub fn fmt_bytes(lang: crate::i18n::Language, n: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    let v = n as f64;
    if v >= MB {
        format!("{:.2} {}", v / MB, lang.pick("МБ", "MB"))
    } else if v >= KB {
        format!("{:.1} {}", v / KB, lang.pick("КБ", "KB"))
    } else {
        format!("{n} {}", lang.pick("Б", "B"))
    }
}

pub fn fmt_uptime(lang: crate::i18n::Language, ms: u64) -> String {
    let secs = ms / 1000;
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    match lang {
        crate::i18n::Language::Ru => {
            if h > 0 {
                format!("{h} ч {m} мин {s} с")
            } else if m > 0 {
                format!("{m} мин {s} с")
            } else {
                format!("{s} с")
            }
        }
        crate::i18n::Language::En => {
            if h > 0 {
                format!("{h} h {m} min {s} s")
            } else if m > 0 {
                format!("{m} min {s} s")
            } else {
                format!("{s} s")
            }
        }
    }
}

/// Склонение числительных: 1 событие / 2 события / 5 событий.
pub fn plural_ru(n: usize, one: &str, few: &str, many: &str) -> String {
    let n100 = n % 100;
    let n10 = n % 10;
    let word = if (11..=14).contains(&n100) {
        many
    } else if n10 == 1 {
        one
    } else if (2..=4).contains(&n10) {
        few
    } else {
        many
    };
    format!("{n} {word}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_marker_shows_tooltip_on_hover() {
        let ctx = egui::Context::default();
        crate::theme::configure_style(&ctx);
        let mut shown = false;
        for i in 0..12 {
            let mut raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(300.0, 200.0),
                )),
                time: Some(i as f64 * 0.2),
                ..Default::default()
            };
            if i == 0 {
                raw.events
                    .push(egui::Event::PointerMoved(egui::pos2(49.0, 49.0)));
            }
            let mut out = ctx.run_ui(raw, |ui| {
                let rect =
                    egui::Rect::from_min_size(egui::pos2(40.0, 40.0), egui::vec2(120.0, 30.0));
                ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                    help_marker(ui, "UNIQUE_HELP_TOOLTIP");
                });
            });
            let has_tip = out.shapes.iter().any(|cs| match &cs.shape {
                egui::epaint::Shape::Text(t) => t.galley.text().contains("UNIQUE_HELP_TOOLTIP"),
                _ => false,
            });
            out.textures_delta.clear();
            if has_tip {
                shown = true;
                break;
            }
        }
        assert!(
            shown,
            "help_marker должен показывать подсказку при наведении"
        );
    }
}
