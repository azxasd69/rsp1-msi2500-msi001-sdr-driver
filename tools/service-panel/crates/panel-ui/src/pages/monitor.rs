//! Страница «Мониторинг и диагностика»: слоты, снимок приёмника и счётчики (v2).

use eframe::egui::{self, Color32, RichText};

use crate::i18n::{self, Language};
use crate::pages::PageContext;
use crate::theme::{
    ACCENT, ACCENT_BG, ACCENT_TEXT, BORDER, DANGER, LOG_TEXT, MUTED, SUCCESS, SUCCESS_BG, SURFACE,
    SURFACE_2, TEXT, WARNING, WARNING_BG,
};
use crate::widgets::{
    action_row, badge, btn_danger, btn_primary, btn_secondary, card, card_header, card_title,
    console_frame, field_w, fmt_count, hint_text, kv_block_t, kv_row_t, kv_t, page_header,
    sparkline, three_columns, two_cards, two_columns, warning_banner,
};
use panel_domain::capabilities::fw_feature;
use panel_domain::diag::{section, DiagRequest};

fn count_or_warn(ui: &mut egui::Ui, label: &str, value: u64, warn: bool, tip: &str) {
    let color = if warn && value > 0 { WARNING } else { TEXT };
    let value = fmt_count(value);
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            let resp = ui.label(RichText::new(label).size(11.5).color(MUTED));
            if !tip.is_empty() {
                resp.on_hover_text(tip);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let vresp = ui.label(RichText::new(&value).monospace().size(11.5).color(color));
                if !tip.is_empty() {
                    vresp.on_hover_text(tip);
                }
            });
        });
        hint_text(ui, tip);
    });
}

fn count_row(ui: &mut egui::Ui, label: &str, value: u64, tip: &str) {
    let v = fmt_count(value);
    kv_row_t(ui, label, &v, tip);
}

fn spark_metric(
    ui: &mut egui::Ui,
    l: Language,
    title: &str,
    tip: &str,
    values: &[f64],
    color: Color32,
    unit: &str,
) {
    let value = values
        .last()
        .map(|v| format!("{v:.1} {unit}"))
        .unwrap_or_else(|| format!("— {unit}"));
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(title).size(11.5).color(MUTED))
            .on_hover_text(tip);
        ui.label(RichText::new(value).monospace().size(11.0).color(TEXT))
            .on_hover_text(tip);
    });
    sparkline(ui, l, values, color, 44.0);
}

#[derive(Default)]
struct UsbSummary {
    known: bool,
    present: bool,
    stream_active: bool,
    owner: Option<u8>,
    serial: Option<String>,
    mode: Option<u8>,
    alt: Option<u8>,
    iso_errors: Option<u64>,
    overflows: Option<u64>,
}

fn fmt_gib(l: Language, bytes: u64) -> String {
    let gib = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    if gib >= 1.0 {
        format!("{gib:.1} {}", l.pick("ГБ", "GB"))
    } else {
        format!(
            "{:.0} {}",
            bytes as f64 / (1024.0 * 1024.0),
            l.pick("МБ", "MB")
        )
    }
}

fn load_color(percent: f32) -> Color32 {
    if percent >= 90.0 {
        DANGER
    } else if percent >= 75.0 {
        WARNING
    } else {
        ACCENT
    }
}

fn usage_bar(ui: &mut egui::Ui, fraction: f32, color: Color32) {
    let fraction = fraction.clamp(0.0, 1.0);
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 8.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(4), SURFACE_2);
    if fraction > 0.0 {
        let fill = egui::Rect::from_min_size(
            rect.min,
            egui::vec2((rect.width() * fraction).max(2.0), rect.height()),
        );
        ui.painter()
            .rect_filled(fill, egui::CornerRadius::same(4), color);
    }
}

fn stat_tile<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(SURFACE)
        .stroke(egui::Stroke::new(1.0, BORDER))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(136.0);
            add(ui)
        })
        .inner
}

/// Компактная плитка параметра приёмника: подпись, значение, уточнение и пояснение.
fn receiver_tile(ui: &mut egui::Ui, label: &str, value: &str, detail: &str, tip: &str) {
    egui::Frame::new()
        .fill(SURFACE)
        .stroke(egui::Stroke::new(1.0, BORDER))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(74.0);
            ui.label(RichText::new(label).size(11.5).color(MUTED))
                .on_hover_text(tip);
            ui.add(
                egui::Label::new(RichText::new(value).size(18.0).strong().color(TEXT))
                    .wrap()
                    .selectable(false),
            )
            .on_hover_text(tip);
            if !detail.is_empty() {
                ui.label(RichText::new(detail).size(11.5).color(ACCENT_TEXT))
                    .on_hover_text(tip);
            }
            ui.add_space(2.0);
        });
}

fn bool_state(l: Language, value: Option<bool>) -> String {
    match value {
        Some(true) => l.pick("вкл", "on").to_string(),
        Some(false) => l.pick("выкл", "off").to_string(),
        None => "—".to_string(),
    }
}

pub fn show(ui: &mut egui::Ui, ctx: &mut PageContext<'_>) {
    let l = ctx.lang;
    let diag = ctx.state.diag.clone();
    let enhanced = diag.mode.is_enhanced();
    let hw_busy = ctx.state.hw.busy;
    let can_l3 = diag.capabilities.l3_allowed();
    let lease_allowed = diag.capabilities.lease_allowed();

    if enhanced && ctx.state.monitor.auto_refresh_due() {
        ctx.refresh_monitor();
    }

    egui::ScrollArea::vertical()
        .id_salt("page-monitor")
        .show(ui, |ui| {
            let monitor_data = ctx.state.monitor.data.clone();
            page_header(
                ui,
                l.pick("Мониторинг", "Monitoring"),
                l.pick(
                    "Текущий приём, загрузка транспорта и стабильность потока",
                    "Live reception, transport load and stream stability",
                ),
                |ui| {
                    if btn_secondary(
                        ui,
                        l.pick("Обновить", "Refresh"),
                        enhanced,
                        l.pick(
                            "Запросить новый снимок состояния приёмника",
                            "Request a fresh receiver snapshot",
                        ),
                    ) {
                        ctx.refresh_monitor();
                    }
                    if let Some(data) = &monitor_data {
                        if btn_secondary(
                            ui,
                            l.pick("Экспорт CSV", "Export CSV"),
                            data.snapshot.is_some(),
                            l.pick(
                                "Сохранить текущий снимок в файл CSV",
                                "Save the current snapshot to a CSV file",
                            ),
                        ) {
                            ctx.state.export_job = Some(panel_domain::state::ExportJob {
                                prefix: "monitor".into(),
                                ext: "csv".into(),
                                content: panel_domain::diag::monitor_csv(data),
                            });
                        }
                        if btn_secondary(
                            ui,
                            l.pick("Экспорт JSON", "Export JSON"),
                            data.snapshot.is_some(),
                            l.pick(
                                "Сохранить текущий снимок в файл JSON",
                                "Save the current snapshot to a JSON file",
                            ),
                        ) {
                            ctx.state.export_job = Some(panel_domain::state::ExportJob {
                                prefix: "monitor".into(),
                                ext: "json".into(),
                                content: panel_domain::diag::monitor_json(data),
                            });
                        }
                    }
                },
            );

            if !enhanced {
                card(ui, |ui| {
                    ui.label(
                        RichText::new(l.pick(
                            "Канал диагностики недоступен (базовый режим): снимки и показатели приёмника не отображаются.",
                            "Diagnostics channel unavailable (basic mode): receiver snapshots and metrics are not shown.",
                        ))
                        .size(12.0)
                        .color(MUTED),
                    );
                    if let Some(r) = &diag.reason {
                        ui.label(RichText::new(r).size(11.5).color(MUTED))
                            .on_hover_text(l.pick(
                                "Причина работы канала диагностики в базовом режиме",
                                "Why the diagnostics channel is in basic mode",
                            ));
                    }
                });
                return;
            }

            if let Some(err) = &ctx.state.monitor.error {
                warning_banner(
                    ui,
                    &l.fmt(
                        || format!("Не удалось получить снимок: {err}"),
                        || format!("Failed to load snapshot: {err}"),
                    ),
                );
                ui.add_space(8.0);
            }

            let host = ctx.state.service.host.clone();
            let usb = {
                let data = monitor_data.as_ref();
                let slots = data.map(|d| d.slots.as_slice());
                let snap = data.and_then(|d| d.snapshot.as_ref());
                let selected = ctx.state.monitor.selected_slot;
                let slot = slots.and_then(|slots| {
                    selected
                        .and_then(|id| slots.iter().find(|s| s.slot_id == id))
                        .or_else(|| slots.first())
                });
                let slot_known = slots.is_some();
                let devices_present = !ctx.state.devices.is_empty() || ctx.state.selected.is_some();
                let slot_present =
                    slots.is_some_and(|slots| slots.iter().any(|s| s.present || s.stream_state));
                let present =
                    slot_present || devices_present || snap.is_some_and(|s| s.streaming);
                let known = slot_known || devices_present;
                let stream_active = snap.is_some_and(|s| s.streaming)
                    || slots.is_some_and(|slots| slots.iter().any(|s| s.stream_state));
                let serial = snap
                    .map(|s| s.serial.clone())
                    .filter(|s| !s.is_empty())
                    .or_else(|| slot.map(|s| s.serial.clone()).filter(|s| !s.is_empty()));
                let has_transport =
                    snap.is_some_and(|s| s.sections_mask & section::TRANSPORT_STATS != 0);
                UsbSummary {
                    known,
                    present,
                    stream_active,
                    owner: slot.map(|s| s.owner_kind),
                    serial,
                    mode: snap.map(|s| s.stream_mode),
                    alt: snap.map(|s| s.alt),
                    iso_errors: has_transport.then(|| snap.map_or(0, |s| s.tstats.iso_errors)),
                    overflows: has_transport.then(|| snap.map_or(0, |s| s.tstats.overflows)),
                }
            };

            // The live dashboard does not require the panel to own the receiver.
            let snapshot = monitor_data.as_ref().and_then(|d| d.snapshot.as_ref());
            let latest = ctx.state.monitor.history.back();
            card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let (status, fg, bg) = if usb.stream_active {
                        (l.pick("Приём активен", "Reception active"), SUCCESS, SUCCESS_BG)
                    } else if usb.present {
                        (l.pick("Приём остановлен", "Reception stopped"), MUTED, SURFACE_2)
                    } else if usb.known {
                        (l.pick("Приёмник не найден", "Receiver not found"), WARNING, WARNING_BG)
                    } else {
                        (l.pick("Ожидание данных", "Waiting for data"), MUTED, SURFACE_2)
                    };
                    badge(ui, status, fg, bg);
                    if let Some(serial) = &usb.serial {
                        ui.label(RichText::new(format!("RSP1  ·  {serial}")).size(14.0).strong().color(TEXT));
                    }
                    if let (Some(mode), Some(alt)) = (usb.mode, usb.alt) {
                        ui.label(RichText::new(format!("{} / alt {alt}", if mode == 1 { "Bulk" } else { "ISO" })).color(ACCENT_TEXT));
                    }
                    if usb.owner == Some(panel_domain::diag::owner_kind::LEGACY) {
                        ui.label(RichText::new(l.pick("управляется приложением", "controlled by application")).size(11.5).color(MUTED));
                    } else if usb.owner == Some(panel_domain::diag::owner_kind::DIAG_LEASE) {
                        ui.label(RichText::new(l.pick("диагностическая аренда", "diagnostic lease")).size(11.5).color(MUTED));
                    }
                });
                ui.add_space(8.0);
                let params = snapshot.filter(|s| s.params.valid).map(|s| &s.params);
                let rf = params.map(|p| i18n::fmt_hz(l, p.rf_hz)).unwrap_or_else(|| "—".into());
                let fs = params.map(|p| format!("{:.3} {}", p.fs_hz / 1e6, l.pick("Мвыб/с", "MS/s"))).unwrap_or_else(|| "—".into());
                let throughput = latest.and_then(|p| p.transport_bytes_per_s)
                    .map(|v| format!("{:.1} {}", v / 1e6, l.pick("МБ/с", "MB/s"))).unwrap_or_else(|| "—".into());
                let published = latest.map(|p| format!("{:.0} {}", p.published_per_s, l.pick("бл/с", "blocks/s"))).unwrap_or_else(|| "—".into());
                three_columns(ui, 185.0,
                    |ui| receiver_tile(ui, l.pick("Центр RF", "RF center"), &rf, &fs,
                        l.pick("Настроенная RF-частота и заданная частота дискретизации; не измеренная скорость.", "Configured RF center and sample rate; not measured throughput.")),
                    |ui| receiver_tile(ui, l.pick("Скорость USB", "USB throughput"), &throughput, &published,
                        l.pick("Прирост байтов USB-очереди и переданных приложению блоков между снимками.", "USB queue byte and consumer block rates between snapshots.")),
                    |ui| {
                        let gaps = snapshot.filter(|s| s.sections_mask & section::DEVICE_STATS != 0)
                            .map(|s| fmt_count(s.dstats.gap_samples)).unwrap_or_else(|| "—".into());
                        let delta = latest.map(|p| l.fmt(
                            || format!("+{} за снимок", fmt_count(p.gap_samples_delta)),
                            || format!("+{} per snapshot", fmt_count(p.gap_samples_delta)),
                        )).unwrap_or_default();
                        receiver_tile(ui, l.pick("Пропущено отсчётов", "Missing samples"), &gaps, &delta,
                            l.pick("Накопленные пропуски отсчётов и прирост за последний интервал.", "Total missing samples and the increase over the latest interval."));
                    },
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if let Some(s) = snapshot {
                        if s.sections_mask & section::DEVICE_STATS != 0 {
                            badge(ui, &format!("{} {}", l.pick("Ошибки чтения", "Read errors"), fmt_count(s.dstats.read_errors)),
                                if s.dstats.read_errors > 0 { WARNING } else { TEXT },
                                if s.dstats.read_errors > 0 { WARNING_BG } else { SURFACE_2 });
                        }
                    }
                    if let Some(v) = usb.overflows {
                        badge(ui, &format!("{} {}", l.pick("Переполнения", "Overflows"), fmt_count(v)),
                            if v > 0 { WARNING } else { TEXT }, if v > 0 { WARNING_BG } else { SURFACE_2 });
                    }
                    if let Some(v) = host.cpu_percent {
                        badge(ui, &format!("CPU {v:.1}%"), load_color(v), SURFACE_2);
                    }
                    if let Some(v) = host.memory_used_percent() {
                        badge(ui, &format!("{} {v:.0}%", l.pick("ОЗУ", "RAM")), load_color(v), SURFACE_2);
                    }
                });
            });
            ui.add_space(12.0);

            card(ui, |ui| {
                let points = ctx.state.monitor.history.len();
                card_header(
                    ui,
                    l.pick("Динамика потока", "Stream dynamics"),
                    Some(l.pick(
                        "Последние 120 снимков · обновление примерно раз в секунду",
                        "Last 120 snapshots · refreshed approximately once per second",
                    )),
                    |ui| {
                        badge(
                            ui,
                            &l.fmt(|| format!("точек {points}"), || format!("points {points}")),
                            TEXT,
                            SURFACE_2,
                        );
                    },
                );
                if ctx.state.monitor.history.is_empty() {
                    ui.label(
                        RichText::new(l.pick(
                            "При активном потоке графики появятся через 2–3 секунды. Подойдёт любое приложение, использующее службу.",
                            "Charts appear 2–3 seconds after reception starts in any application using the service.",
                        ))
                        .size(11.5)
                        .color(MUTED),
                    );
                } else {
                    let blocks = ctx.state.monitor.blocks_series();
                    let published = ctx.state.monitor.published_series();
                    let gaps = ctx.state.monitor.gap_series();
                    let iso_err = ctx.state.monitor.iso_error_series();
                    two_columns(
                        ui,
                        320.0,
                        |ui| {
                            spark_metric(ui, l, l.pick("Блоки в секунду", "Blocks per second"), l.pick("Скорость приёма блоков данных от приёмника", "Rate of data blocks received from the receiver"), &blocks, ACCENT, l.pick("бл/с", "blocks/s"));
                            ui.add_space(8.0);
                            spark_metric(ui, l, l.pick("Опубликовано в секунду", "Published per second"), l.pick("Скорость выдачи блоков приложению-потребителю", "Rate of blocks delivered to the consuming application"), &published, SUCCESS, l.pick("бл/с", "blocks/s"));
                        },
                        |ui| {
                            spark_metric(ui, l, l.pick("Разрывы за снимок", "Gaps per snapshot"), l.pick("Прирост пропусков нумерации блоков между снимками", "Increase in block-numbering gaps between snapshots"), &gaps, WARNING, l.pick("шт/снимок", "per snapshot"));
                            ui.add_space(8.0);
                            spark_metric(ui, l, l.pick("Ошибки ISO за снимок", "ISO errors per snapshot"), l.pick("Прирост ошибок изохронных USB-пакетов между снимками", "Increase in isochronous USB packet errors between snapshots"), &iso_err, DANGER, l.pick("шт/снимок", "per snapshot"));
                        },
                    );
                }
            });
            ui.add_space(12.0);

            card(ui, |ui| {
                card_header(
                    ui,
                    l.pick("Ресурсы и USB", "Host resources & USB"),
                    Some(l.pick(
                        "Загрузка процессора и памяти хоста, состояние USB-тракта RSP1",
                        "Host CPU and memory load, RSP1 USB link state",
                    )),
                    |ui| {
                        if host.error.is_some() {
                            badge(
                                ui,
                                l.pick("частично", "partial"),
                                WARNING,
                                WARNING_BG,
                            );
                        }
                    },
                );
                let cpu_tip = l.pick(
                    "Загрузка всех логических процессоров по разнице счётчиков GetSystemTimes между опросами (~1 с). 100% — заняты все ядра.",
                    "CPU load across all logical processors from GetSystemTimes counter deltas between polls (~1 s). 100% means all cores busy.",
                );
                let mem_tip = l.pick(
                    "Физическая память хоста по GlobalMemoryStatusEx: занято, всего и свободно (без файла подкачки).",
                    "Host physical memory via GlobalMemoryStatusEx: used, total and free (excluding the page file).",
                );
                let usb_tip = l.pick(
                    "Состояние RSP1 на USB: присутствие (по слотам службы и проверке API), активность потока, режим интерфейса и счётчики ошибок транспорта.",
                    "RSP1 USB state: presence (from service slots and API scan), stream activity, interface mode and transport error counters.",
                );
                three_columns(
                    ui,
                    240.0,
                    |ui| {
                        stat_tile(ui, |ui| {
                            ui.label(
                                RichText::new(l.pick("Процессор", "CPU"))
                                    .size(12.0)
                                    .color(MUTED),
                            )
                            .on_hover_text(cpu_tip);
                            let cpu = host.cpu_percent;
                            let cpu_text = cpu
                                .map(|v| format!("{v:.1}%"))
                                .unwrap_or_else(|| "—".to_string());
                            ui.label(
                                RichText::new(cpu_text)
                                    .size(26.0)
                                    .strong()
                                    .color(if cpu.is_some() { TEXT } else { MUTED }),
                            )
                            .on_hover_text(cpu_tip);
                            usage_bar(
                                ui,
                                cpu.unwrap_or(0.0) / 100.0,
                                cpu.map(load_color).unwrap_or(SURFACE_2),
                            );
                            ui.add_space(4.0);
                            if host.logical_cpus > 0 {
                                ui.label(
                                    RichText::new(l.fmt(
                                        || format!(
                                            "{} лог. ядер · интервал ~1 с",
                                            host.logical_cpus
                                        ),
                                        || format!(
                                            "{} logical cores · ~1 s interval",
                                            host.logical_cpus
                                        ),
                                    ))
                                    .size(11.0)
                                    .color(MUTED),
                                );
                            }
                            if cpu.is_none() && host.error.is_none() {
                                ui.label(
                                    RichText::new(l.pick(
                                        "ожидание второго замера (~1 с)",
                                        "waiting for the second sample (~1 s)",
                                    ))
                                    .size(11.0)
                                    .color(MUTED),
                                );
                            }
                            ui.add_space(2.0);
                        });
                    },
                    |ui| {
                        stat_tile(ui, |ui| {
                            ui.label(
                                RichText::new(l.pick("Память", "Memory"))
                                    .size(12.0)
                                    .color(MUTED),
                            )
                            .on_hover_text(mem_tip);
                            let mem_pct = host.memory_used_percent();
                            let mem_text = mem_pct
                                .map(|v| format!("{v:.0}%"))
                                .unwrap_or_else(|| "—".to_string());
                            ui.label(
                                RichText::new(mem_text)
                                    .size(26.0)
                                    .strong()
                                    .color(if mem_pct.is_some() { TEXT } else { MUTED }),
                            )
                            .on_hover_text(mem_tip);
                            usage_bar(
                                ui,
                                mem_pct.unwrap_or(0.0) / 100.0,
                                mem_pct.map(load_color).unwrap_or(SURFACE_2),
                            );
                            ui.add_space(4.0);
                            if host.memory_total_bytes > 0 {
                                kv_block_t(
                                    ui,
                                    l.pick("Занято / всего", "Used / total"),
                                    &format!(
                                        "{} / {}",
                                        fmt_gib(l, host.memory_used_bytes()),
                                        fmt_gib(l, host.memory_total_bytes)
                                    ),
                                    "",
                                );
                                kv_block_t(
                                    ui,
                                    l.pick("Свободно", "Free"),
                                    &fmt_gib(l, host.memory_available_bytes),
                                    "",
                                );
                            } else if host.error.is_none() {
                                ui.label(
                                    RichText::new(l.pick(
                                        "ожидание данных о памяти",
                                        "waiting for memory data",
                                    ))
                                    .size(11.0)
                                    .color(MUTED),
                                );
                            }
                            ui.add_space(2.0);
                        });
                    },
                    |ui| {
                        stat_tile(ui, |ui| {
                            ui.label(
                                RichText::new(l.pick("USB (RSP1)", "USB (RSP1)"))
                                    .size(12.0)
                                    .color(MUTED),
                            )
                            .on_hover_text(usb_tip);
                            let (usb_label, usb_fg, usb_bg) = if usb.stream_active {
                                (
                                    l.pick("поток активен", "stream active"),
                                    SUCCESS,
                                    SUCCESS_BG,
                                )
                            } else if usb.present {
                                (
                                    l.pick("подключён", "connected"),
                                    ACCENT_TEXT,
                                    ACCENT_BG,
                                )
                            } else if usb.known {
                                (l.pick("не найден", "not found"), MUTED, SURFACE_2)
                            } else {
                                (l.pick("нет данных", "no data"), MUTED, SURFACE_2)
                            };
                            ui.horizontal_wrapped(|ui| {
                                badge(ui, usb_label, usb_fg, usb_bg);
                                if let Some(serial) = &usb.serial {
                                    ui.label(
                                        RichText::new(serial)
                                            .monospace()
                                            .size(11.0)
                                            .color(MUTED),
                                    );
                                }
                            });
                            ui.add_space(4.0);
                            if let Some(mode) = usb.mode {
                                let mode_label = match mode {
                                    0 => "ISO",
                                    1 => "Bulk",
                                    _ => "?",
                                };
                                kv_block_t(
                                    ui,
                                    l.pick("Режим / alt", "Mode / alt"),
                                    &format!("{mode_label} · alt {}", usb.alt.unwrap_or(0)),
                                    "",
                                );
                            }
                            if usb.known && usb.present {
                                if let Some(owner) = usb.owner {
                                    kv_block_t(
                                        ui,
                                        l.pick("Владелец", "Owner"),
                                        i18n::owner_label(l, owner),
                                        "",
                                    );
                                }
                            }
                            if let Some(v) = usb.iso_errors {
                                count_or_warn(ui, l.pick("Ошибки ISO", "ISO errors"), v, true, "");
                            }
                            if let Some(v) = usb.overflows {
                                count_or_warn(
                                    ui,
                                    l.pick("Переполнения", "Overflows"),
                                    v,
                                    true,
                                    "",
                                );
                            }
                            ui.add_space(2.0);
                        });
                    },
                );
                if let Some(err) = &host.error {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(l.fmt(
                            || format!("Часть показателей хоста недоступна: {err}"),
                            || format!("Some host metrics are unavailable: {err}"),
                        ))
                        .size(11.0)
                        .color(WARNING),
                    );
                }
            });
            ui.add_space(12.0);

            let Some(data) = monitor_data else {
                return;
            };

            card(ui, |ui| {
                card_header(
                    ui,
                    l.pick("Слоты", "Slots"),
                    Some(l.pick(
                        "Приёмники, зарегистрированные в службе: владелец, аренда и поколение",
                        "Receivers registered in the service: owner, lease and generation",
                    )),
                    |ui| {
                        if !data.slots.is_empty() {
                            let cur = ctx
                                .state
                                .monitor
                                .selected_slot
                                .unwrap_or(data.slots[0].slot_id);
                            egui::ComboBox::from_id_salt("mon_slot")
                                .width(170.0)
                                .selected_text(format!("{} {cur}", l.pick("слот", "slot")))
                                .show_ui(ui, |ui| {
                                    for s in &data.slots {
                                        if ui
                                            .selectable_value(
                                                &mut ctx.state.monitor.selected_slot,
                                                Some(s.slot_id),
                                                format!("{} ({})", s.slot_id, s.serial),
                                            )
                                            .changed()
                                        {
                                            ctx.state.hw.select_slot(s.slot_id, s.generation);
                                            let _ = ctx.diag_tx.send(
                                                panel_domain::messages::DiagCmd::Request(
                                                    DiagRequest::Monitor {
                                                        slot_id: Some(s.slot_id),
                                                    },
                                                ),
                                            );
                                        }
                                    }
                                })
                                .response
                                .on_hover_text(l.pick(
                                    "Выберите приёмник (слот), если в службе их несколько",
                                    "Choose a receiver (slot) when more than one is registered",
                                ));
                        }
                    },
                );
                for s in &data.slots {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!("{} {}", l.pick("слот", "slot"), s.slot_id))
                                .size(12.5)
                                .strong()
                                .color(TEXT),
                        )
                        .on_hover_text(l.pick(
                            "Номер устройства в службе (обычно 0)",
                            "Device number in the service (usually 0)",
                        ));
                        ui.label(
                            RichText::new(s.serial.to_string())
                                .monospace()
                                .size(12.0)
                                .color(MUTED),
                        );
                        badge(ui, i18n::owner_label(l, s.owner_kind), TEXT, SURFACE_2);
                        if s.stream_state {
                            badge(ui, l.pick("поток", "stream"), SUCCESS, SUCCESS_BG);
                        }
                        if s.lease_id != 0 {
                            badge(
                                ui,
                                &l.fmt(
                                    || format!("аренда {}", s.lease_id),
                                    || format!("lease {}", s.lease_id),
                                ),
                                TEXT,
                                SURFACE_2,
                            );
                        }
                    });
                    ui.label(
                        RichText::new(format!(
                            "{} hwVer={} · {} {}",
                            l.pick("плата", "board"),
                            s.hw_ver,
                            l.pick("поколение", "generation"),
                            s.generation
                        ))
                        .size(11.5)
                        .color(MUTED),
                    )
                    .on_hover_text(l.pick(
                        "Поколение увеличивается при смене владельца; устаревшие команды отклоняются",
                        "Generation increments on owner change; stale commands are rejected",
                    ));
                    ui.add_space(4.0);
                }
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);
                let fw = ((ui.available_width() - 32.0) / 3.0).clamp(150.0, 260.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    field_w(
                        ui,
                        fw,
                        l.pick("Слот для аренды", "Lease slot"),
                        l.pick(
                            "Слот, на котором панель может взять эксклюзивную аренду (L3)",
                            "Slot on which the panel may acquire an exclusive lease (L3)",
                        ),
                        |ui| {
                            if data.slots.is_empty() {
                                ui.add_sized(
                                    [fw, 30.0],
                                    egui::DragValue::new(&mut ctx.state.hw.slot_id).range(0..=15),
                                );
                            } else {
                                egui::ComboBox::from_id_salt("mon_lease_slot")
                                    .width(fw)
                                    .selected_text(format!(
                                        "{} {}",
                                        l.pick("слот", "slot"),
                                        ctx.state.hw.slot_id
                                    ))
                                    .show_ui(ui, |ui| {
                                        for s in &data.slots {
                                            if ui
                                                .selectable_value(
                                                    &mut ctx.state.hw.slot_id,
                                                    s.slot_id,
                                                    format!(
                                                        "{} ({}) gen={}",
                                                        s.slot_id, s.serial, s.generation
                                                    ),
                                                )
                                                .changed()
                                            {
                                                ctx.state.hw.select_slot(s.slot_id, s.generation);
                                                ctx.state.monitor.selected_slot = Some(s.slot_id);
                                            }
                                        }
                                    });
                            }
                        },
                    );
                    field_w(
                        ui,
                        fw,
                        l.pick("Поколение", "Generation"),
                        l.pick(
                            "Счётчик изменений слота: защищает от команд с устаревшими данными",
                            "Slot change counter: rejects commands based on stale state",
                        ),
                        |ui| {
                            ui.add_sized(
                                [fw, 30.0],
                                egui::DragValue::new(&mut ctx.state.hw.generation),
                            );
                        },
                    );
                    field_w(
                        ui,
                        fw,
                        l.pick("TTL, мс", "TTL, ms"),
                        l.pick(
                            "Время до автоматического окончания аренды. 0 — по умолчанию (60 с)",
                            "Time until automatic expiry. 0 uses the default (60 s)",
                        ),
                        |ui| {
                            ui.add_sized(
                                [fw, 30.0],
                                egui::DragValue::new(&mut ctx.state.hw.lease_ttl_ms)
                                    .range(0..=300000),
                            );
                        },
                    );
                });
                ui.add_space(8.0);
                let lease_slot = data
                    .slots
                    .iter()
                    .find(|s| s.slot_id == ctx.state.hw.slot_id);
                let slot_busy = lease_slot.is_some_and(|s| !s.lease_available());
                action_row(ui, |ui| {
                    if btn_primary(
                        ui,
                        l.pick("Взять аренду", "Acquire lease"),
                        lease_allowed && !hw_busy && !slot_busy,
                        if slot_busy {
                            l.pick(
                                "Слот занят другим приложением, потоком или арендой — аренда недоступна",
                                "The slot is busy with another application, stream or lease — lease unavailable",
                            )
                        } else {
                            l.pick(
                                "Заблокировать слот для других приложений и получить право управлять оборудованием",
                                "Reserve the slot and gain permission to control the hardware",
                            )
                        },
                    ) {
                        let req = DiagRequest::LeaseAcquire {
                            slot_id: ctx.state.hw.slot_id,
                            generation: ctx.state.hw.generation,
                            ttl_ms: ctx.state.hw.lease_ttl_ms,
                        };
                        if ctx.state.hw.begin() {
                            ctx.diag_request(req);
                        }
                    }
                    if let Some(id) = ctx.state.hw.lease_id {
                        if btn_danger(
                            ui,
                            l.pick("Освободить аренду", "Release lease"),
                            !hw_busy,
                            l.pick("Досрочно освободить слот", "Release the slot early"),
                        ) {
                            let req = DiagRequest::LeaseRelease { lease_id: id };
                            if ctx.state.hw.begin() {
                                ctx.diag_request(req);
                            }
                        }
                    }
                    if btn_secondary(
                        ui,
                        l.pick("Обновить слоты", "Refresh slots"),
                        true,
                        l.pick(
                            "Перечитать список слотов, владельцев и поколений",
                            "Reload slots, owners and generations",
                        ),
                    ) {
                        ctx.refresh_monitor();
                    }
                });
                if let Some(id) = ctx.state.hw.lease_id {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(l.fmt(
                            || {
                                format!(
                                    "аренда {id} (TTL {} мс)",
                                    ctx.state.hw.lease_ttl_actual.unwrap_or(0)
                                )
                            },
                            || {
                                format!(
                                    "lease {id} (TTL {} ms)",
                                    ctx.state.hw.lease_ttl_actual.unwrap_or(0)
                                )
                            },
                        ))
                        .size(11.5)
                        .color(SUCCESS),
                    );
                }
                if slot_busy && ctx.state.hw.lease_id.is_none() {
                    ui.add_space(8.0);
                    warning_banner(
                        ui,
                        l.pick(
                            "Слот занят (поток другого приложения или активная аренда) — сначала освободите приёмник.",
                            "The slot is busy (another application's stream or an active lease) — free the receiver first.",
                        ),
                    );
                } else if !can_l3 {
                    ui.add_space(8.0);
                    warning_banner(
                        ui,
                        l.pick(
                            "Для аренды требуется L3. Перезапустите панель от имени администратора.",
                            "Lease requires L3. Restart the panel as administrator.",
                        ),
                    );
                }
                if data.slots.is_empty() {
                    ui.label(
                        RichText::new(l.pick("устройства не найдены", "no devices found"))
                            .size(12.0)
                            .color(MUTED),
                    );
                }
            });
            ui.add_space(12.0);

            let Some(snap) = data.snapshot.clone() else {
                card(ui, |ui| {
                    ui.label(
                        RichText::new(l.pick(
                            "Нет владельца слота (legacy-выбор или аренда) — снимок приёмника недоступен.",
                            "No slot owner (legacy selection or lease) — receiver snapshot is unavailable.",
                        ))
                        .size(12.0)
                        .color(MUTED),
                    );
                });
                return;
            };

            card(ui, |ui| {
                card_header(
                    ui,
                    l.pick("Приёмник", "Receiver"),
                    Some(l.pick(
                        "Идентификация RSP1, состояние потока и параметры радиотракта из снимка службы",
                        "RSP1 identity, stream state and RF path parameters from the service snapshot",
                    )),
                    |ui| {
                        if snap.suspended {
                            badge(ui, l.pick("приостановлен", "suspended"), WARNING, WARNING_BG);
                        } else if snap.streaming {
                            badge(ui, l.pick("поток активен", "stream active"), SUCCESS, SUCCESS_BG);
                        } else {
                            badge(ui, l.pick("поток остановлен", "stream stopped"), MUTED, SURFACE_2);
                        }
                    },
                );
                let identity_tip = l.pick(
                    "RSP1: серийный номер, слот и поколение для защиты от устаревших команд; state/alt/mode — коды состояния слота и USB-режима; владелец — аренда и разблокировка.",
                    "RSP1: serial number, slot and generation guarding against stale commands; state/alt/mode are slot-state and USB-mode codes; owner shows lease and unlock.",
                );
                let owner_text = l.fmt(
                    || {
                        format!(
                            "аренда {} · разблокировка {}",
                            if snap.lease_id == 0 {
                                "нет".to_string()
                            } else {
                                snap.lease_id.to_string()
                            },
                            if snap.unlock_active { "да" } else { "нет" }
                        )
                    },
                    || {
                        format!(
                            "lease {} · unlock {}",
                            if snap.lease_id == 0 {
                                "none".to_string()
                            } else {
                                snap.lease_id.to_string()
                            },
                            if snap.unlock_active { "yes" } else { "no" }
                        )
                    },
                );
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("RSP1 · {}", snap.serial))
                            .size(16.0)
                            .strong()
                            .color(TEXT),
                    )
                    .on_hover_text(identity_tip);
                    badge(
                        ui,
                        &l.fmt(
                            || format!("слот {} · поколение {}", snap.slot_id, snap.generation),
                            || format!("slot {} · generation {}", snap.slot_id, snap.generation),
                        ),
                        TEXT,
                        SURFACE_2,
                    );
                    badge(ui, &format!("state {}", snap.state), TEXT, SURFACE_2);
                    badge(ui, &format!("alt {}", snap.alt), TEXT, SURFACE_2);
                    badge(ui, &format!("mode {}", snap.stream_mode), TEXT, SURFACE_2);
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(l.pick("Владелец", "Owner")).size(11.0).color(MUTED));
                    ui.label(
                        RichText::new(owner_text)
                            .monospace()
                            .size(11.5)
                            .color(if snap.lease_id != 0 || snap.unlock_active {
                                ACCENT_TEXT
                            } else {
                                TEXT
                            }),
                    );
                });
                hint_text(ui, identity_tip);
                ui.add_space(10.0);
                ui.add(egui::Separator::default().spacing(4.0));
                ui.add_space(10.0);
                let params_tip = l.pick(
                    "Параметры текущей настройки радиотракта из снимка службы (секция PARAMS)",
                    "Current RF path settings from the service snapshot (PARAMS section)",
                );
                ui.label(
                    RichText::new(l.pick("Параметры радиотракта", "RF path parameters"))
                        .size(11.5)
                        .strong()
                        .color(MUTED),
                )
                .on_hover_text(params_tip);
                hint_text(ui, params_tip);
                ui.add_space(8.0);
                if snap.sections_mask & section::PARAMS != 0 {
                    let p = &snap.params;
                    let rf_tip = l.pick(
                        "Аппаратная центральная частота настройки RSP (sdrplay_api rfFreq) и частота дискретизации. В SDR++ при свободной настройке (centerTuning=false) и VFO offset отображаемая там частота VFO смещена относительно центра — значение в панели при этом актуально.",
                        "Hardware RF center of the RSP tuner (sdrplay_api rfFreq) and sample rate. With SDR++ free tuning (centerTuning=false) and a VFO offset, the VFO frequency shown there differs from the center; this panel value is still current.",
                    );
                    let bw_tip = l.pick(
                        "Коды текущей полосы пропускания (bwType), промежуточной частоты (ifType) и режима гетеродина (loMode)",
                        "Codes for the current bandwidth (bwType), intermediate frequency (ifType) and local-oscillator mode (loMode)",
                    );
                    let gain_tip = l.pick(
                        "Ослабление усиления gRdB в дБ, состояние LNA, режим АРУ (0 — выкл.) и коэффициент децимации",
                        "Gain reduction gRdB in dB, LNA state, AGC mode (0 — off) and decimation factor",
                    );
                    let corr_tip = l.pick(
                        "Включены ли коррекция DC и IQ-баланс, режим ADS-B (0 — выкл.) и поправка частоты PPM; «—» означает отсутствие поля в снимке.",
                        "Whether DC correction and IQ balance are on, the ADS-B mode (0 — off) and PPM frequency correction; “—” means the field is absent from the snapshot.",
                    );
                    let adsb_text = match p.adsb_mode {
                        Some(0) => l.pick("с децимацией", "decimation").to_string(),
                        Some(1) => l.pick("ФНЧ без децимации", "LPF, no decimation").to_string(),
                        Some(2) => l.pick("ППФ 2 МГц", "BPF 2 MHz").to_string(),
                        Some(3) => l.pick("ППФ 3 МГц", "BPF 3 MHz").to_string(),
                        Some(v) => v.to_string(),
                        None => "—".to_string(),
                    };
                    let ppm_text = p
                        .ppm
                        .map(|v| format!("{v:+.1} ppm"))
                        .unwrap_or_else(|| "—".to_string());
                    two_columns(
                        ui,
                        280.0,
                        |ui| {
                            receiver_tile(
                                ui,
                                l.pick("Центр RF", "RF center"),
                                &i18n::fmt_hz(l, p.rf_hz),
                                &l.fmt(
                                    || format!("дискретизация {}", i18n::fmt_hz(l, p.fs_hz)),
                                    || format!("sample rate {}", i18n::fmt_hz(l, p.fs_hz)),
                                ),
                                rf_tip,
                            );
                            ui.add_space(10.0);
                            receiver_tile(
                                ui,
                                l.pick("Ослабление / LNA / АРУ", "Gain reduction / LNA / AGC"),
                                &l.fmt(
                                    || format!(
                                        "{} дБ · LNA {} · АРУ {}",
                                        p.gain_gr_db, p.lna_state, p.agc_mode
                                    ),
                                    || format!(
                                        "{} dB · LNA {} · AGC {}",
                                        p.gain_gr_db, p.lna_state, p.agc_mode
                                    ),
                                ),
                                &l.fmt(
                                    || format!("децимация {}", p.decimation),
                                    || format!("decimation {}", p.decimation),
                                ),
                                gain_tip,
                            );
                        },
                        |ui| {
                            receiver_tile(
                                ui,
                                l.pick("Полоса / ПЧ / гетеродин", "Bandwidth / IF / LO"),
                                &format!("BW {} · IF {} · LO {}", p.bw_type, p.if_type, p.lo_mode),
                                l.pick("коды настройки", "configuration codes"),
                                bw_tip,
                            );
                            ui.add_space(10.0);
                            receiver_tile(
                                ui,
                                l.pick("Коррекции и ADS-B", "Corrections & ADS-B"),
                                &l.fmt(
                                    || {
                                        format!(
                                            "DC {} · IQ {}",
                                            bool_state(l, p.dc_enable),
                                            bool_state(l, p.iq_enable)
                                        )
                                    },
                                    || {
                                        format!(
                                            "DC {} · IQ {}",
                                            bool_state(l, p.dc_enable),
                                            bool_state(l, p.iq_enable)
                                        )
                                    },
                                ),
                                &l.fmt(
                                    || format!("ADS-B {} · {}", adsb_text, ppm_text),
                                    || format!("ADS-B {} · {}", adsb_text, ppm_text),
                                ),
                                corr_tip,
                            );
                        },
                    );
                } else {
                    ui.label(
                        RichText::new(l.pick(
                            "Параметры радиотракта отсутствуют в снимке.",
                            "RF path parameters are absent from the snapshot.",
                        ))
                        .size(11.5)
                        .color(MUTED),
                    );
                }
            });
            ui.add_space(12.0);

            let snap_stats = snap.clone();
            two_cards(
                ui,
                330.0,
                |ui| {
                        card_title(
                            ui,
                            l.pick("Счётчики потока", "Stream counters"),
                            Some(l.pick(
                                "Сколько данных принято и где могли быть потери (DeviceStats)",
                                "How much data was received and where losses occurred (DeviceStats)",
                            )),
                        );
                        let d = &snap_stats.dstats;
                        count_row(ui, l.pick("Получено блоков", "Blocks received"), d.blocks, l.pick("Всего блоков данных, принятых от приёмника", "Total data blocks received from the receiver"));
                        count_row(ui, l.pick("Опубликовано блоков", "Blocks published"), d.published, l.pick("Блоков, переданных приложению", "Blocks delivered to the application"));
                        count_or_warn(ui, l.pick("Пропущено блоков", "Blocks dropped"), d.dropped, true, l.pick("Блоки, потерянные из-за перегрузки очереди", "Blocks lost due to queue overflow"));
                        count_or_warn(ui, l.pick("Ошибки чтения", "Read errors"), d.read_errors, true, l.pick("Ошибки чтения данных из приёмника", "Errors while reading data from the receiver"));
                        count_or_warn(ui, l.pick("Отброшено блоков", "Blocks discarded"), d.discarded, true, l.pick("Блоки, отброшенные как некорректные или лишние", "Blocks discarded as invalid or redundant"));
                        count_row(ui, l.pick("Блоки с заголовком", "Header blocks"), d.hdr_blocks, l.pick("Блоки с заголовком служебных данных", "Blocks containing a header"));
                        count_row(ui, l.pick("Сбросы заголовка (DSP)", "Header resets (DSP)"), d.hdr_dsp_resets, l.pick("Сколько раз DSP сбрасывала разбор заголовка", "Times DSP reset header parsing"));
                        count_row(ui, l.pick("Только заголовок", "Header only"), d.header_only, l.pick("Блоки без полезных данных", "Blocks without payload data"));
                        count_or_warn(ui, l.pick("Разрывы потока", "Stream gaps"), d.gap_blocks, true, l.pick("Пропуски в нумерации блоков: признак потери данных", "Gaps in block numbering: indicates data loss"));
                        count_or_warn(ui, l.pick("Разрывы заголовка", "Header gaps"), d.header_gaps, true, l.pick("Пропуски в служебных заголовках", "Gaps in service headers"));
                        count_row(ui, l.pick("Последний разрыв", "Last gap"), d.last_gap, l.pick("Размер последнего пропуска в блоках", "Size of the last gap in blocks"));
                        count_row(ui, l.pick("Отсчётов в разрыве", "Gap samples"), d.gap_samples, l.pick("Сколько отсчётов пропущено в разрывах", "Samples missing in gaps"));
                        count_row(ui, l.pick("Макс. разрыв, отсчётов", "Max gap, samples"), d.max_gap_samples, l.pick("Самый большой зафиксированный разрыв", "Largest recorded gap"));
                        count_row(ui, l.pick("Записи АРУ", "AGC writes"), d.agc_writes, l.pick("Сколько раз АРУ изменяла усиление", "How many times AGC changed the gain"));
                        if snap_stats.sections_mask & section::FWDIAG != 0 {
                            ui.add_space(4.0);
                            kv_row_t(ui, l.pick("Возможности прошивки", "Firmware features"), &format!("0x{:04x}", d.fw_features), l.pick("Биты функций прошивки", "Firmware feature bits"));
                            kv_row_t(ui, l.pick("Вариант прошивки / BCD", "Firmware variant / BCD"), &format!("{} / 0x{:04x}", d.fw_variant, d.fw_bcd_device), l.pick("Тип прошивки и код версии платы", "Firmware variant and board revision code"));
                            count_row(ui, l.pick("Опросы прошивки", "Firmware polls"), d.fw_polls, l.pick("Сколько раз служба опрашивала прошивку", "Times the service polled the firmware"));
                            count_or_warn(ui, l.pick("Ошибки опроса прошивки", "Firmware poll errors"), d.fw_poll_errors, true, l.pick("Ошибки при опросе состояния прошивки", "Errors while polling firmware state"));
                            let last_color = if d.fw_last_error != 0 { WARNING } else { TEXT };
                            let last_val = d.fw_last_error.to_string();
                            let last_tip = l.pick("Код последней ошибки прошивки (0 — нет ошибок)", "Last firmware error code (0 — no errors)");
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(l.pick("Последняя ошибка прошивки", "Last firmware error")).size(11.5).color(MUTED)).on_hover_text(last_tip);
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(RichText::new(last_val).monospace().size(11.5).color(last_color)).on_hover_text(last_tip);
                                });
                            });
                            hint_text(ui, last_tip);
                            count_or_warn(ui, l.pick("Таймауты SPI", "SPI timeouts"), u64::from(d.fw_spi_timeout), true, l.pick("Сбои обмена с прошивкой по SPI", "Firmware SPI communication faults"));
                            count_or_warn(ui, l.pick("Остановки EP0", "EP0 stalls"), u64::from(d.fw_ep0_stall), true, l.pick("Остановки нулевой конечной точки USB", "USB endpoint 0 stalls"));
                            count_or_warn(ui, l.pick("Неизвестные запросы", "Unknown requests"), u64::from(d.fw_unknown_req), true, l.pick("Неизвестные команды, полученные прошивкой", "Unknown commands received by firmware"));
                            count_or_warn(ui, l.pick("Ошибки EEPROM", "EEPROM errors"), u64::from(d.fw_eeprom_err), true, l.pick("Ошибки доступа к памяти EEPROM", "EEPROM access errors"));
                        } else {
                            ui.label(
                                RichText::new(l.pick(
                                    "FwDiag недоступен: прошивка не поддерживает диагностику или нет доступа.",
                                    "FwDiag unavailable: the firmware does not support diagnostics or access is denied.",
                                ))
                                .size(11.5)
                                .color(MUTED),
                            );
                        }
                },
                |ui| {
                        card_title(
                            ui,
                            l.pick("Транспорт и обработка сигнала", "Transport & signal processing"),
                            Some(l.pick(
                                "USB-транспорт, потери и время цифровой обработки (DSP)",
                                "USB transport, losses and DSP timing",
                            )),
                        );
                        let t = &snap_stats.tstats;
                        let usb_tip = l.pick("Счётчики USB-передачи: запросы, байты, переполнения и пересинхронизация", "USB transfer counters: requests, bytes, overflows and resynchronisation");
                        count_row(ui, l.pick("Отправки (submits)", "Submits"), t.submits, usb_tip);
                        count_row(ui, l.pick("Завершения (completions)", "Completions"), t.completions, usb_tip);
                        count_row(ui, l.pick("Выведено (retired)", "Retired"), t.retired, usb_tip);
                        count_row(ui, l.pick("Байт в очереди", "Bytes queued"), t.bytes_queued, usb_tip);
                        count_or_warn(ui, l.pick("Байт потеряно", "Bytes dropped"), t.bytes_dropped, true, usb_tip);
                        count_or_warn(ui, l.pick("Переполнения (overflows)", "Overflows"), t.overflows, true, usb_tip);
                        count_or_warn(ui, l.pick("Выравнивания (realignments)", "Realignments"), t.realignments, true, usb_tip);
                        let iso_tip = l.pick("Счётчики пакетов изохронного USB-потока и ошибок в них", "Isochronous USB packet counters and errors");
                        count_row(ui, l.pick("ISO-пакеты", "ISO packets"), t.iso_packets, iso_tip);
                        count_row(ui, l.pick("ISO пустые", "ISO empty"), t.iso_empty, iso_tip);
                        count_row(ui, l.pick("ISO короткие", "ISO short"), t.iso_short, iso_tip);
                        count_or_warn(ui, l.pick("ISO ошибки", "ISO errors"), t.iso_errors, true, iso_tip);
                        count_or_warn(ui, l.pick("ISO unaligned", "ISO unaligned"), t.iso_unaligned, true, iso_tip);
                        count_row(ui, l.pick("ISO пропущено байт", "ISO bytes skipped"), t.iso_bytes_skipped, iso_tip);
                        kv_row_t(ui, l.pick("Макс. в обработке", "Max in flight"), &t.max_in_flight.to_string(), l.pick("Максимальное число одновременно выполняемых USB-запросов", "Maximum simultaneous USB transfers"));
                        let dsp = &snap_stats.dsp;
                        ui.add_space(4.0);
                        let dsp_tip = l.pick("Среднее время этапов обработки в наносекундах", "Average time of DSP stages in nanoseconds");
                        count_row(ui, l.pick("Блоки DSP", "DSP blocks"), dsp.blocks, l.pick("Сколько блоков прошло цифровую обработку", "Blocks processed by DSP"));
                        kv_row_t(ui, l.pick("DSP нс: распаковка", "DSP ns: unpack"), &fmt_count(dsp.ns[0]), dsp_tip);
                        kv_row_t(ui, l.pick("DSP нс: DC", "DSP ns: DC"), &fmt_count(dsp.ns[1]), dsp_tip);
                        kv_row_t(ui, l.pick("DSP нс: АРУ", "DSP ns: AGC"), &fmt_count(dsp.ns[2]), dsp_tip);
                        kv_row_t(ui, l.pick("DSP нс: down", "DSP ns: down"), &fmt_count(dsp.ns[3]), dsp_tip);
                        kv_row_t(ui, l.pick("DSP нс: dec", "DSP ns: dec"), &fmt_count(dsp.ns[4]), dsp_tip);
                        kv_row_t(ui, l.pick("DSP нс: IQ", "DSP ns: iq"), &fmt_count(dsp.ns[5]), dsp_tip);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("Notch").size(11.5).color(MUTED)).on_hover_text(l.pick("Активный набор узкополосных фильтров и его версия", "Active notch filter set and its version"));
                            badge(
                                ui,
                                if snap_stats.notch.enabled { l.pick("вкл", "on") } else { l.pick("выкл", "off") },
                                if snap_stats.notch.enabled { SUCCESS } else { MUTED },
                                if snap_stats.notch.enabled { SUCCESS_BG } else { SURFACE },
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{} {} (+{}) · {} {} · epoch {}",
                                    l.pick("линий", "lines"),
                                    snap_stats.notch.rf_count,
                                    snap_stats.notch.offsets_count,
                                    l.pick("полоса", "bandwidth"),
                                    snap_stats.notch.bandwidth_hz,
                                    snap_stats.notch.epoch
                                ))
                                .size(11.5)
                                .color(TEXT),
                            )
                            .on_hover_text(l.pick(
                                "Число линий по абсолютным и относительным частотам, ширина полосы и версия настроек",
                                "Number of absolute/offset lines, bandwidth and settings epoch",
                            ));
                        });
                        hint_text(
                            ui,
                            l.pick(
                                "Включён ли notch-банк, число линий (rf + offset), ширина подавления и версия настроек.",
                                "Whether the notch bank is on, line count (rf + offset), suppression width and settings epoch.",
                            ),
                        );
                },
            );
            ui.add_space(12.0);

            card(ui, |ui| {
                card_title(
                    ui,
                    l.pick("Диагностика прошивки (FwDiag)", "Firmware diagnostics (FwDiag)"),
                    Some(l.pick(
                        "Сведения, состояние, счётчики и журнал прошивки",
                        "Firmware info, status, counters and log",
                    )),
                );
                if !snap.fw_info.valid {
                    ui.label(
                        RichText::new(l.pick(
                            "FwDiag недоступен (оригинальная прошивка или нет доступа).",
                            "FwDiag unavailable (original firmware or no access).",
                        ))
                        .size(12.0)
                        .color(MUTED),
                    );
                } else {
                    let fi = &snap.fw_info;
                    let fs = &snap.fw_status;
                    let ft = &snap.fw_stats;
                    let info_tip = l.pick("Вариант, протокол, возможности, размер журнала и версия платы", "Variant, protocol, features, log size and board revision");
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(l.pick("Сведения о прошивке", "Firmware info"))
                                .size(11.5)
                                .color(MUTED),
                        )
                        .on_hover_text(info_tip);
                        crate::widgets::help_marker(ui, info_tip);
                    });
                    hint_text(ui, info_tip);
                    ui.label(
                        RichText::new(format!("variant={} proto={} features=0x{:04x} log={}/{} batch_max={} bcd=0x{:04x}", fi.variant, fi.proto, fi.features, fi.log_entries, fi.log_total, fi.batch_max, fi.bcd_device))
                            .monospace()
                            .size(11.5)
                            .color(TEXT),
                    )
                    .on_hover_text(info_tip);
                    kv_block_t(
                        ui,
                        l.pick("Состояние моста", "Bridge status"),
                        &format!("br_status={} br_straps={} spirx={} usb_flags=0x{:02x} alt={} ep0_state={} ep0_src={} self_test=0x{:02x} last_error={}", fs.br_status, fs.br_straps, fs.br_spirx, fs.usb_flags, fs.cur_alt, fs.ep0_state, fs.ep0_src, fs.self_test, fs.last_error),
                        l.pick(
                            "Сырые поля состояния USB-моста и самотеста из прошивки",
                            "Raw USB bridge status and self-test fields from the firmware",
                        ),
                    );
                    kv_block_t(
                        ui,
                        l.pick("Тени GPIO / АЦП", "GPIO / ADC shadows"),
                        &format!("{:?} / {:?}", fs.gpio_shadow, fs.adcpll_shadow),
                        l.pick(
                            "Теневые значения регистров GPIO и АЦП/ФАПЧ, считанные из прошивки",
                            "Shadow values of GPIO and ADC/PLL registers read from the firmware",
                        ),
                    );
                    kv_block_t(
                        ui,
                        l.pick("Статистика: тики и EP0", "Stats: ticks & EP0"),
                        &format!("ticks={} ep0_setup={} vendor={} std={} reset={}", ft.ticks, ft.ep0_setup, ft.vendor_req, ft.std_req, ft.reset),
                        l.pick(
                            "Счётчики тиков прошивки, EP0 setup и обработанных vendor/standard/reset запросов",
                            "Firmware tick counters, EP0 setup and handled vendor/standard/reset requests",
                        ),
                    );
                    kv_block_t(
                        ui,
                        l.pick("Статистика: сон и ошибки", "Stats: sleep & faults"),
                        &format!("suspend={} resume={} spi_timeout={} ep0_stall={} unknown_req={} eeprom_err={}", ft.suspend, ft.resume, ft.spi_timeout, ft.ep0_stall, ft.unknown_req, ft.eeprom_err),
                        l.pick(
                            "Счётчики suspend/resume и ошибок SPI, EP0, неизвестных запросов и EEPROM",
                            "Suspend/resume counters and SPI, EP0, unknown-request and EEPROM error counters",
                        ),
                    );
                    kv_block_t(
                        ui,
                        l.pick("Статистика: ошибки и флаги", "Stats: errors & flags"),
                        &format!("last_error={} self_test=0x{:02x} flags=0x{:02x} max_isr_us={} txcsr=0x{:02x} underrun={}", ft.last_error, ft.self_test, ft.flags, ft.max_usb_isr, ft.ep1_txcsr, ft.ep1_underrun),
                        l.pick(
                            "Последняя ошибка, самотест, флаги, максимальная длительность ISR и состояние EP1 TX",
                            "Last error, self-test, flags, maximum ISR duration and EP1 TX state",
                        ),
                    );
                    if fi.features & fw_feature::LOG != 0 {
                        kv_t(
                            ui,
                            l.pick("Журнал прошивки", "Firmware log"),
                            &l.fmt(
                                || format!("голова {} · записей {}", snap.fw_log.head, snap.fw_log.entries.len()),
                                || format!("head {} · entries {}", snap.fw_log.head, snap.fw_log.entries.len()),
                            ),
                            l.pick(
                                "Указатель головы и число загруженных записей журнала прошивки",
                                "Head index and number of loaded firmware log entries",
                            ),
                        );
                    }
                }
            });
            ui.add_space(12.0);

            card(ui, |ui| {
                card_title(
                    ui,
                    l.pick("События службы", "Service events"),
                    Some(l.pick(
                        "Изменения состояния службы, приёмника, прошивки и политик",
                        "Service, receiver, firmware and policy state changes",
                    )),
                );
                if let Some(err) = &ctx.state.events.error {
                    ui.label(RichText::new(err).size(11.5).color(WARNING));
                }
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(l.pick("Подписка", "Subscription"))
                            .size(11.5)
                            .color(MUTED),
                    )
                    .on_hover_text(l.pick(
                        "Оформлена ли подписка на поток событий службы (Diag v2)",
                        "Whether the service event stream subscription (Diag v2) is active",
                    ));
                    badge(
                        ui,
                        if ctx.state.events.subscribed {
                            l.pick("активна", "active")
                        } else {
                            l.pick("не оформлена", "not active")
                        },
                        if ctx.state.events.subscribed { SUCCESS } else { MUTED },
                        if ctx.state.events.subscribed { SUCCESS_BG } else { SURFACE },
                    );
                });
                hint_text(
                    ui,
                    l.pick(
                        "Подписка на события Diag v2: изменения состояния службы, приёмника, прошивки и политик доступа.",
                        "Diag v2 event subscription: service, receiver, firmware and access-policy state changes.",
                    ),
                );
                console_frame(ui, |ui| {
                    egui::ScrollArea::both()
                        .max_height(220.0)
                        .id_salt("service_events")
                        .show(ui, |ui| {
                            for ev in ctx.state.events.items.iter().rev().take(30) {
                                let dropped = if ev.dropped_before {
                                    l.pick(" [часть событий потеряна]", " [some events lost]")
                                } else {
                                    ""
                                };
                                ui.label(
                                    RichText::new(format!(
                                        "#{} {} [{}] {} {} gen {} code {} flags 0x{:x}{}",
                                        ev.seq,
                                        panel_domain::diag::topic_name(ev.topic),
                                        panel_domain::diag::severity_name(ev.severity),
                                        l.pick("слот", "slot"),
                                        ev.slot_id,
                                        ev.generation,
                                        ev.code,
                                        ev.flags,
                                        dropped
                                    ))
                                    .monospace()
                                    .size(11.5)
                                    .color(LOG_TEXT),
                                );
                            }
                            if ctx.state.events.items.is_empty() {
                                ui.label(
                                    RichText::new(l.pick("(событий пока нет)", "(no events yet)"))
                                        .size(11.5)
                                        .color(MUTED),
                                );
                            }
                        });
                });
            });
            ui.add_space(8.0);
            hint_text(
                ui,
                l.pick(
                    "Для управления прошивкой, регистрами и EEPROM откройте раздел «Оборудование (для опытных)».",
                    "For firmware, register and EEPROM controls open “Hardware (advanced)”.",
                ),
            );
        });
}
