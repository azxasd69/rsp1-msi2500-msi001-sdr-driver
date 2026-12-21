//! Оболочка приложения: боковая навигация, баннеры и маршрутизация страниц.

use std::sync::mpsc::{Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Color32, CornerRadius, Frame, Layout, Margin, RichText, Stroke};

use panel_backend::diag_ipc::SystemDiagMonitor;
use panel_backend::sdrplay_api::{self, SdrplayBackend};
use panel_backend::system::{SystemMonitor, SystemServiceControl};
use panel_domain::capabilities::ServiceMode;
use panel_domain::domain::ServiceSnapshot;
use panel_domain::messages::{
    ActionCmd, ActionEvent, ApiCmd, ApiEvent, DiagCmd, DiagEvent, MonitorCmd,
};
use panel_domain::state::PanelState;
use panel_ui::i18n::{self, Language};
use panel_ui::pages::{self, PageContext};
use panel_ui::theme::{
    self, BG, BORDER, CARD, DANGER, DANGER_BG, MUTED, SIDEBAR, SUCCESS, SUCCESS_BG, TEXT, WARNING,
};
use panel_ui::widgets::{
    brand_mark, compact_segmented, compact_stepper, dot, nav_item, nav_item_styled, NavStyle,
};

use crate::workers;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Service,
    Device,
    Monitor,
    Logs,
    Config,
    Hardware,
}

pub struct PanelApp {
    tab: Tab,
    zoom_percent: u16,
    window_w: f32,
    window_h: f32,
    language: Language,
    state: PanelState,
    last_monitor_at: Option<Instant>,
    last_session_at: Option<Instant>,
    last_events_at: Option<Instant>,
    api_tx: Sender<ApiCmd>,
    api_rx: Receiver<ApiEvent>,
    api_handle: Option<JoinHandle<()>>,
    monitor_tx: Sender<MonitorCmd>,
    monitor_rx: Receiver<ServiceSnapshot>,
    monitor_handle: Option<JoinHandle<()>>,
    action_tx: Sender<ActionCmd>,
    action_rx: Receiver<ActionEvent>,
    action_handle: Option<JoinHandle<()>>,
    diag_tx: Sender<DiagCmd>,
    diag_rx: Receiver<DiagEvent>,
    diag_handle: Option<JoinHandle<()>>,
}

impl PanelApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::configure_style(&cc.egui_ctx);
        let saved = panel_backend::settings::load();
        let language = Language::parse(&saved.language);
        cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Title(
            language.window_title().to_string(),
        ));
        cc.egui_ctx
            .set_zoom_factor(saved.zoom_percent as f32 / 100.0);
        let (api_tx, api_rx, api_handle) =
            workers::spawn_api_worker(cc.egui_ctx.clone(), || Box::new(SdrplayBackend::new()));
        let (monitor_tx, monitor_rx, monitor_handle) =
            workers::spawn_monitor_worker(cc.egui_ctx.clone(), || Box::new(SystemMonitor::new()));
        let (action_tx, action_rx, action_handle) =
            workers::spawn_action_worker(cc.egui_ctx.clone(), || Box::new(SystemServiceControl));
        let (diag_tx, diag_rx, diag_handle) =
            workers::spawn_diag_worker(cc.egui_ctx.clone(), || Box::new(SystemDiagMonitor::new()));

        let mut state = PanelState::new(sdrplay_api::locate_dll().display().to_string());
        state.auto_refresh = saved.auto_refresh;
        if state.begin_scan() {
            let _ = api_tx.send(ApiCmd::Refresh);
        }

        Self {
            tab: Tab::Service,
            zoom_percent: saved.zoom_percent,
            window_w: 0.0,
            window_h: 0.0,
            language,
            state,
            last_monitor_at: None,
            last_session_at: None,
            last_events_at: None,
            api_tx,
            api_rx,
            api_handle: Some(api_handle),
            monitor_tx,
            monitor_rx,
            monitor_handle: Some(monitor_handle),
            action_tx,
            action_rx,
            action_handle: Some(action_handle),
            diag_tx,
            diag_rx,
            diag_handle: Some(diag_handle),
        }
    }

    fn apply_zoom(&mut self, ctx: &egui::Context) {
        ctx.set_zoom_factor(self.zoom_percent as f32 / 100.0);
        let zoom = self.zoom_percent;
        let _ = panel_backend::settings::update(|s| s.zoom_percent = zoom);
    }

    fn save_settings(&self) {
        let auto_refresh = self.state.auto_refresh;
        let zoom = self.zoom_percent;
        let language = self.language.code().to_string();
        let (w, h) = (self.window_w, self.window_h);
        let _ = panel_backend::settings::update(|s| {
            s.auto_refresh = auto_refresh;
            s.zoom_percent = zoom;
            s.language = language;
            if w >= 920.0 && h >= 600.0 {
                s.window_w = w;
                s.window_h = h;
            }
        });
    }

    fn set_language(&mut self, ctx: &egui::Context, lang: Language) {
        if self.language == lang {
            return;
        }
        self.language = lang;
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(
            lang.window_title().to_string(),
        ));
        let code = lang.code().to_string();
        let _ = panel_backend::settings::update(|s| s.language = code);
    }

    fn poll_events(&mut self) {
        let mut released = false;
        while let Ok(ev) = self.api_rx.try_recv() {
            if matches!(ev, ApiEvent::Released { .. }) {
                released = true;
            }
            self.state.apply_api_event(ev);
        }
        if released && self.state.selected.is_none() && self.state.begin_scan() {
            let _ = self.api_tx.send(ApiCmd::Refresh);
        }
        while let Ok(ev) = self.action_rx.try_recv() {
            self.state.apply_action_event(ev);
        }
        while let Ok(snap) = self.monitor_rx.try_recv() {
            self.state.apply_snapshot(snap);
        }
        while let Ok(ev) = self.diag_rx.try_recv() {
            self.state.apply_diag_event(ev);
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let prev_tab = self.tab;
        let l = self.language;
        let compact = ui.available_height() < 610.0;
        let subtitle = |ru, en| if compact { "" } else { l.pick(ru, en) };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            brand_mark(ui);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(RichText::new("RSP Control").size(16.5).strong().color(TEXT));
                ui.label(
                    RichText::new(l.pick("панель службы и приёмника", "service & receiver panel"))
                        .size(10.5)
                        .color(MUTED),
                );
            });
        });
        ui.add_space(if compact { 4.0 } else { 16.0 });
        ui.add(egui::Separator::default().spacing(4.0));
        ui.add_space(if compact { 2.0 } else { 10.0 });

        // Ручная раскладка сайдбара: навигация в фиксированной области сверху (со скроллом),
        // нижний док — в отдельной области снизу; перекрытие невозможно при любой высоте окна.
        let area = ui.available_rect_before_wrap();
        let footer_h = (if compact { 112.0_f32 } else { 196.0_f32 }).min(area.height());
        let footer_rect = egui::Rect::from_min_max(
            egui::pos2(area.left(), area.bottom() - footer_h),
            area.right_bottom(),
        );
        let nav_rect = egui::Rect::from_min_max(
            area.left_top(),
            egui::pos2(
                area.right(),
                (area.bottom() - footer_h - 8.0).max(area.top()),
            ),
        );
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(nav_rect)
                .layout(Layout::top_down(Align::LEFT)),
            |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("nav_scroll")
                    .max_height(nav_rect.height())
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        if nav_item(
                            ui,
                            l.pick("Служба", "Service"),
                            subtitle("состояние и журнал службы", "service status and log"),
                            self.tab == Tab::Service,
                        ) {
                            self.tab = Tab::Service;
                        }
                        if nav_item(
                            ui,
                            l.pick("Приёмник", "Receiver"),
                            subtitle(
                                "выбор RSP1 и запуск приёма",
                                "select RSP1 and start reception",
                            ),
                            self.tab == Tab::Device,
                        ) {
                            self.tab = Tab::Device;
                        }
                        if nav_item(
                            ui,
                            l.pick("Мониторинг", "Monitoring"),
                            subtitle(
                                "показатели потока и диагностика",
                                "stream metrics and diagnostics",
                            ),
                            self.tab == Tab::Monitor,
                        ) {
                            self.tab = Tab::Monitor;
                        }
                        if nav_item(
                            ui,
                            l.pick("Журнал", "Log"),
                            subtitle("сообщения службы и поиск", "service messages and search"),
                            self.tab == Tab::Logs,
                        ) {
                            self.tab = Tab::Logs;
                        }
                        if nav_item(
                            ui,
                            l.pick("Настройки службы", "Service settings"),
                            subtitle(
                                "notch.conf и уровень логирования",
                                "notch.conf and log level",
                            ),
                            self.tab == Tab::Config,
                        ) {
                            self.tab = Tab::Config;
                        }
                        if !compact {
                            ui.add_space(6.0);
                            ui.add(egui::Separator::default().spacing(6.0));
                            ui.add_space(4.0);
                        }
                        if nav_item_styled(
                            ui,
                            l.pick("Оборудование (L3)", "Hardware (L3)"),
                            subtitle(
                                "прямой доступ к приёмнику (L3)",
                                "direct device access (L3)",
                            ),
                            self.tab == Tab::Hardware,
                            NavStyle { accent: true },
                        ) {
                            self.tab = Tab::Hardware;
                        }
                        ui.add_space(2.0);
                    });
            },
        );
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(footer_rect)
                .layout(Layout::top_down(Align::LEFT)),
            |ui| {
                // Док скроллится, чтобы при малой высоте окна (и масштабе 110–150%)
                // содержимое не выходило за нижний край сайдбара.
                egui::ScrollArea::vertical()
                    .id_salt("footer_scroll")
                    .max_height(footer_rect.height())
                    .auto_shrink([false, false])
                    // Не резервировать ширину под невидимый скроллбар: док должен
                    // совпадать по ширине с навигацией; прокрутка колесом сохраняется.
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.set_width(footer_rect.width());
                        ui.spacing_mut().item_spacing.y = 0.0;
                        Frame::new()
                            .fill(CARD)
                            .stroke(Stroke::new(1.0, BORDER))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::same(if compact { 8 } else { 12 }))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.spacing_mut().item_spacing.y = 0.0;
                                // Строки статуса — компактные (без резерва высоты 34 px
                                // интерактивного контрола); кнопки степпера задают свой размер.
                                ui.spacing_mut().interact_size.y = 16.0;

                                let service_color = match &self.state.service.status {
                                    Ok(s) => match s.state_code {
                                        4 => SUCCESS,
                                        1 => DANGER,
                                        _ => WARNING,
                                    },
                                    Err(_) => DANGER,
                                };
                                if compact {
                                    let state = match &self.state.service.status {
                                        Ok(s) => i18n::service_state_label(l, s.state_code).unwrap_or(s.state),
                                        Err(_) => l.pick("ошибка SCM", "SCM error"),
                                    };
                                    dock_value_row(ui, l.pick("Служба", "Service"), state, service_color,
                                        l.pick("Состояние SDRplayAPIService", "SDRplayAPIService status"));
                                    ui.add_space(4.0);
                                } else {
                                ui.horizontal(|ui| {
                                    dot(ui, service_color);
                                    ui.label(
                                        RichText::new("SDRplayAPIService")
                                            .size(11.5)
                                            .strong()
                                            .color(TEXT),
                                    )
                                    .on_hover_text(l.pick(
                                        "Служба Windows sdrplay_apiService управляет приёмником",
                                        "Windows service sdrplay_apiService controls the receiver",
                                    ));
                                });
                                ui.add_space(4.0);

                                let state_text = match &self.state.service.status {
                                    Ok(s) => i18n::service_state_label(l, s.state_code)
                                        .unwrap_or(s.state),
                                    Err(_) => l.pick("ошибка SCM", "SCM error"),
                                };
                                dock_value_row(
                                    ui,
                                    l.pick("Состояние", "Status"),
                                    state_text,
                                    service_color,
                                    l.pick(
                                        "Текущее состояние службы SDRplayAPIService",
                                        "Current state of the SDRplayAPIService",
                                    ),
                                );

                                if let Some(v) = self.state.api_version {
                                    let slots = self
                                        .state
                                        .monitor
                                        .data
                                        .as_ref()
                                        .map(|d| d.slots.as_slice())
                                        .unwrap_or(&[]);
                                    let present = slots.iter().filter(|s| s.present).count();
                                    let occupied = slots
                                        .iter()
                                        .filter(|s| s.present && !s.lease_available())
                                        .count();
                                    let total = self.state.devices.len().max(present);
                                    let meta = l.fmt(
                                        || {
                                            if self.state.devices.is_empty() && occupied > 0 {
                                                format!(
                                                    "API {v:.2} · устройств: {total} (занято {occupied})"
                                                )
                                            } else {
                                                format!(
                                                    "API {v:.2} · устройств: {}",
                                                    self.state.devices.len()
                                                )
                                            }
                                        },
                                        || {
                                            if self.state.devices.is_empty() && occupied > 0 {
                                                format!(
                                                    "API {v:.2} · receivers: {total} (busy {occupied})"
                                                )
                                            } else {
                                                format!(
                                                    "API {v:.2} · receivers: {}",
                                                    self.state.devices.len()
                                                )
                                            }
                                        },
                                    );
                                    ui.add_space(2.0);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(meta).size(10.5).color(MUTED),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(l.pick(
                                        "Число приёмников в системе и сколько из них занято другими приложениями",
                                        "Receivers present in the system and how many are busy in other applications",
                                    ));
                                }

                                let (diag_color, diag_label) = match self.state.diag.mode {
                                    ServiceMode::Enhanced => {
                                        (SUCCESS, i18n::diag_mode_label(l, self.state.diag.mode))
                                    }
                                    ServiceMode::Compatibility | ServiceMode::Reconnecting => (
                                        WARNING,
                                        i18n::diag_mode_label(l, self.state.diag.mode),
                                    ),
                                    ServiceMode::Degraded => {
                                        (DANGER, i18n::diag_mode_label(l, self.state.diag.mode))
                                    }
                                    ServiceMode::Connecting => {
                                        (MUTED, i18n::diag_mode_label(l, self.state.diag.mode))
                                    }
                                };
                                ui.add_space(2.0);
                                dock_value_row(
                                    ui,
                                    l.pick("Диагностика", "Diagnostics"),
                                    diag_label,
                                    diag_color,
                                    l.pick(
                                        "Канал диагностики службы (Diag/Control v2): расширенный, базовый или переподключение",
                                        "Service diagnostics channel (Diag/Control v2): enhanced, basic or reconnecting",
                                    ),
                                );

                                ui.add_space(10.0);
                                ui.add(egui::Separator::default().spacing(4.0));
                                ui.add_space(10.0);

                                }
                                let zoom = self.zoom_percent;
                                let zoom_tip = l.pick(
                                    "Масштаб интерфейса (80–150%). Сохраняется в настройках панели",
                                    "Interface zoom (80–150%). Saved in panel settings",
                                );
                                let dec_tip = l.pick("Уменьшить масштаб (мин. 80%)", "Zoom out (min 80%)");
                                let inc_tip = l.pick("Увеличить масштаб (макс. 150%)", "Zoom in (max 150%)");
                                let zoom_value = format!("{zoom}%");
                                let mut zoom_dec = false;
                                let mut zoom_inc = false;
                                dock_control_row(ui, l.pick("Масштаб", "Zoom"), zoom_tip, |ui| {
                                    let (dec, inc) = compact_stepper(
                                        ui,
                                        "sidebar_zoom",
                                        &zoom_value,
                                        zoom > 80,
                                        zoom < 150,
                                        dec_tip,
                                        inc_tip,
                                    );
                                    zoom_dec = dec;
                                    zoom_inc = inc;
                                });
                                if zoom_dec {
                                    self.zoom_percent = self.zoom_percent.saturating_sub(10).max(80);
                                    let ctx = ui.ctx().clone();
                                    self.apply_zoom(&ctx);
                                }
                                if zoom_inc {
                                    self.zoom_percent = (self.zoom_percent + 10).min(150);
                                    let ctx = ui.ctx().clone();
                                    self.apply_zoom(&ctx);
                                }

                                ui.add_space(if compact { 4.0 } else { 8.0 });
                                let lang = self.language;
                                let lang_tip = l.pick(
                                    "Язык интерфейса. Применяется сразу и сохраняется",
                                    "Interface language. Applied immediately and saved",
                                );
                                let ru_tip = l.pick("Русский язык", "Russian language");
                                let en_tip = l.pick("Английский язык", "English language");
                                let mut clicked_lang = None;
                                dock_control_row(ui, l.pick("Язык", "Language"), lang_tip, |ui| {
                                    let options = [
                                        ("RU", lang == Language::Ru, ru_tip),
                                        ("EN", lang == Language::En, en_tip),
                                    ];
                                    if let Some(i) =
                                        compact_segmented(ui, "sidebar_lang", 100.0, &options)
                                    {
                                        clicked_lang = Some(if i == 0 {
                                            Language::Ru
                                        } else {
                                            Language::En
                                        });
                                    }
                                });
                                if let Some(new_lang) = clicked_lang {
                                    let ctx = ui.ctx().clone();
                                    self.set_language(&ctx, new_lang);
                                }
                            });
                    });
            },
        );

        if self.tab != prev_tab && self.state.message.as_ref().is_some_and(|m| m.ok) {
            self.state.message = None;
        }
    }
}

impl Drop for PanelApp {
    fn drop(&mut self) {
        self.save_settings();
        let _ = self.api_tx.send(ApiCmd::Shutdown);
        let _ = self.monitor_tx.send(MonitorCmd::Shutdown);
        let _ = self.action_tx.send(ActionCmd::Shutdown);
        let _ = self.diag_tx.send(DiagCmd::Shutdown);
        if let Some(h) = self.api_handle.take() {
            let _ = h.join();
        }
        if let Some(h) = self.monitor_handle.take() {
            let _ = h.join();
        }
        if let Some(h) = self.action_handle.take() {
            let _ = h.join();
        }
        if let Some(h) = self.diag_handle.take() {
            let _ = h.join();
        }
    }
}

fn dock_value_row(ui: &mut egui::Ui, label: &str, value: &str, value_color: Color32, tip: &str) {
    ui.horizontal(|ui| {
        let label_resp =
            ui.add(egui::Label::new(RichText::new(label).size(10.5).color(MUTED)).truncate());
        if !tip.is_empty() {
            label_resp.on_hover_text(tip);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let value_resp = ui.add(
                egui::Label::new(RichText::new(value).size(10.5).strong().color(value_color))
                    .truncate(),
            );
            if !tip.is_empty() {
                value_resp.on_hover_text(tip);
            }
        });
    });
}

fn dock_control_row(ui: &mut egui::Ui, label: &str, tip: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        let label_resp =
            ui.add(egui::Label::new(RichText::new(label).size(11.0).color(MUTED)).truncate());
        if !tip.is_empty() {
            label_resp.on_hover_text(tip);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| add(ui));
    });
}

impl eframe::App for PanelApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_events();
        let screen = ui.ctx().content_rect();
        // content_rect уже разделён на zoom_factor; сохраняем размер окна в немасштабированных точках,
        // чтобы при перезапуске с масштабом ≠ 100% окно не уменьшалось.
        let zoom = ui.ctx().zoom_factor();
        self.window_w = screen.width() * zoom;
        self.window_h = screen.height() * zoom;

        egui::Panel::left("nav")
            .exact_size(228.0)
            .frame(
                Frame::new()
                    .fill(SIDEBAR)
                    .stroke(Stroke::new(1.0, BORDER))
                    .inner_margin(Margin::symmetric(14, 18)),
            )
            .show(ui, |ui| self.sidebar(ui));

        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(BG)
                    .inner_margin(Margin::symmetric(24, 18)),
            )
            .show(ui, |ui| {
                let mut dismiss = false;
                if let Some(msg) = self.state.message.clone() {
                    let (fg, bg) = if msg.ok {
                        (SUCCESS, SUCCESS_BG)
                    } else {
                        (DANGER, DANGER_BG)
                    };
                    let msg_text = i18n::localize_message(self.language, &msg.text);
                    Frame::new()
                        .fill(bg)
                        .stroke(Stroke::new(1.0, fg))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                dot(ui, fg);
                                ui.label(RichText::new(&msg_text).size(12.5).color(TEXT));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(RichText::new(
                                                self.language.pick("Скрыть", "Dismiss"),
                                            )
                                            .size(11.0))
                                            .fill(Color32::TRANSPARENT)
                                            .stroke(Stroke::new(0.0, Color32::TRANSPARENT)),
                                        )
                                        .on_hover_text(self.language.pick(
                                            "Скрыть сообщение; оно также исчезает при переходе в другой раздел",
                                            "Dismiss the message; it also clears when switching sections",
                                        ))
                                        .clicked()
                                    {
                                        dismiss = true;
                                    }
                                });
                            });
                        });
                    ui.add_space(12.0);
                }
                if dismiss {
                    self.state.message = None;
                }

                let mut page_ctx = PageContext {
                    state: &mut self.state,
                    lang: self.language,
                    api_tx: &self.api_tx,
                    monitor_tx: &self.monitor_tx,
                    action_tx: &self.action_tx,
                    diag_tx: &self.diag_tx,
                };
                match self.tab {
                    Tab::Service => pages::service::show(ui, &mut page_ctx),
                    Tab::Device => pages::device::show(ui, &mut page_ctx),
                    Tab::Monitor => pages::monitor::show(ui, &mut page_ctx),
                    Tab::Logs => pages::logs::show(ui, &mut page_ctx),
                    Tab::Config => pages::config::show(ui, &mut page_ctx),
                    Tab::Hardware => pages::hardware::show(ui, &mut page_ctx),
                }
            });

        // Подписка на события v2 и их опрос (автоматически при Enhanced).
        // Троттлинг ~500 мс: не опрашивать pipe на каждом кадре.
        let events_due = self
            .last_events_at
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(500));
        if self.state.diag.mode.is_enhanced()
            && self.state.diag.capabilities.events()
            && !self.state.events.busy
            && events_due
        {
            self.state.events.busy = true;
            let req = if self.state.events.subscribed {
                panel_domain::diag::DiagRequest::PollEvents
            } else {
                panel_domain::diag::DiagRequest::Subscribe {
                    topics_mask: 0x7F,
                    min_level: 0,
                }
            };
            let _ = self.diag_tx.send(DiagCmd::Request(req));
            self.last_events_at = Some(Instant::now());
        }
        // Выполнение задания экспорта (запись файла вне UI-потока не выполняется:
        // это делает приложение после отрисовки кадра).
        if let Some(job) = self.state.export_job.take() {
            self.state.message = Some(
                match panel_backend::export::write_export(&job.prefix, &job.ext, &job.content) {
                    Ok(path) => panel_domain::state::UiMessage::ok(self.language.fmt(
                        || format!("экспорт сохранён: {path}"),
                        || format!("export saved: {path}"),
                    )),
                    Err(e) => panel_domain::state::UiMessage::err(e),
                },
            );
        }

        // Автообновление счётчиков L2-сессии во время потока (Init выполнен).
        // Троттлинг ~500 мс: `SessionStatus` вызывает GetDeviceParams в фоновом воркере.
        let session_due = self
            .last_session_at
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(500));
        if self.state.session.initialized && !self.state.session.busy && session_due {
            self.state.session.busy = true;
            let _ = self.api_tx.send(ApiCmd::SessionStatus);
            self.last_session_at = Some(Instant::now());
        }
        let enhanced_auto = self.state.diag.mode.is_enhanced()
            && (self.state.monitor.busy
                || self.state.logs.busy
                || self.state.config.busy
                || self.state.audit.busy
                || self.state.events.subscribed
                || self.state.hw.busy
                || self.state.session.busy)
            || (matches!(self.tab, Tab::Device | Tab::Monitor | Tab::Hardware)
                && self.state.diag.mode.is_enhanced());
        if enhanced_auto {
            ui.ctx().request_repaint_after(Duration::from_millis(300));
        }
        if enhanced_auto
            && matches!(self.tab, Tab::Device | Tab::Monitor | Tab::Hardware)
            && !self.state.monitor.busy
        {
            // Автообновление снимка мониторинга и списка слотов (в т.ч. generation для L3).
            // Троттлинг ~1 с: исключает «дёрганье» вкладки от повторных запросов на каждый кадр.
            let due = self
                .last_monitor_at
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(1));
            if due {
                let _ =
                    self.diag_tx
                        .send(DiagCmd::Request(panel_domain::diag::DiagRequest::Monitor {
                            slot_id: self.state.monitor.selected_slot,
                        }));
                self.state.monitor.busy = true;
                self.last_monitor_at = Some(Instant::now());
            }
        }
        if self.state.busy() || self.state.action_busy {
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        }
    }
}
