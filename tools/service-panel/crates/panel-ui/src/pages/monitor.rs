//! Read-only overview and detailed diagnostics of the selected receiver.

use eframe::egui::{self, Align, Color32, RichText};
use panel_domain::capabilities::fw_feature;
use panel_domain::diag::{
    overload_flag, overload_state, section, DeviceView, DiagRequest, MonitorData, SlotView,
};
use panel_domain::domain::HostState;
use panel_domain::state::{ExportJob, MonitorState};

use crate::i18n::{self, Language};
use crate::pages::PageContext;
use crate::theme::{
    ACCENT, ACCENT_TEXT, BORDER, DANGER, DANGER_BG, MUTED, SUCCESS, SUCCESS_BG, SURFACE, SURFACE_2,
    TEXT, WARNING, WARNING_BG,
};
use crate::widgets::{
    action_row, badge, btn_danger, btn_primary, btn_secondary, card, fmt_count, page_header,
    sparkline, three_columns, two_cards, two_columns, warning_banner,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Overview,
    Receiver,
    Transport,
    Firmware,
    Events,
}

impl Section {
    fn title(self, l: Language) -> &'static str {
        match self {
            Self::Overview => l.pick("Обзор", "Overview"),
            Self::Receiver => l.pick("Приёмник и слоты", "Receiver & slots"),
            Self::Transport => l.pick("Поток, USB и DSP", "Stream, USB & DSP"),
            Self::Firmware => l.pick("Прошивка", "Firmware"),
            Self::Events => l.pick("События", "Events"),
        }
    }
}

fn section_title(ui: &mut egui::Ui, l: Language, section: Section, jump: Option<Section>) {
    ui.add_space(8.0);
    let response = ui.label(
        RichText::new(section.title(l))
            .size(18.0)
            .strong()
            .color(TEXT),
    );
    if jump == Some(section) {
        response.scroll_to_me(Some(Align::TOP));
    }
    ui.add_space(6.0);
}

fn heading(ui: &mut egui::Ui, title: &str, description: &str) {
    ui.label(RichText::new(title).size(15.0).strong().color(TEXT));
    if !description.is_empty() {
        ui.label(RichText::new(description).size(11.5).color(MUTED));
    }
    ui.add_space(8.0);
}

// A compact row with bounded label/value columns. Both wrap at high zoom;
// full descriptions remain available by hovering the relevant field.
fn value_row(ui: &mut egui::Ui, label: &str, value: &str, color: Color32, tip: &str) {
    let width = ui.available_width();
    if width < 180.0 {
        ui.label(RichText::new(label).size(12.0).color(MUTED))
            .on_hover_text(tip);
        ui.label(RichText::new(value).monospace().size(12.5).color(color))
            .on_hover_text(tip);
        return;
    }
    let spacing = ui.spacing().item_spacing.x;
    let label_width = (width - spacing) * 0.53;
    let value_width = width - spacing - label_width;
    ui.horizontal(|ui| {
        ui.add_sized(
            [label_width, 20.0],
            egui::Label::new(RichText::new(label).size(12.0).color(MUTED))
                .wrap()
                .halign(Align::LEFT),
        )
        .on_hover_text(tip);
        ui.add_sized(
            [value_width, 20.0],
            egui::Label::new(RichText::new(value).monospace().size(12.5).color(color))
                .wrap()
                .halign(Align::RIGHT),
        )
        .on_hover_text(tip);
    });
}

fn value(ui: &mut egui::Ui, label: &str, text: &str, tip: &str) {
    value_row(ui, label, text, TEXT, tip);
}

fn count(ui: &mut egui::Ui, label: &str, n: u64, warning: bool, tip: &str) {
    value_row(
        ui,
        label,
        &fmt_count(n),
        if warning && n != 0 { WARNING } else { TEXT },
        tip,
    );
}

fn separator(ui: &mut egui::Ui, title: &str) {
    ui.add_space(6.0);
    ui.separator();
    ui.add_space(4.0);
    ui.label(RichText::new(title).size(12.0).strong().color(ACCENT_TEXT));
    ui.add_space(2.0);
}

fn no_data(ui: &mut egui::Ui, l: Language) {
    ui.label(
        RichText::new(l.pick(
            "Нет данных в текущем снимке",
            "Unavailable in this snapshot",
        ))
        .color(MUTED),
    );
}

fn has(snap: &DeviceView, section: u32) -> bool {
    snap.sections_mask & section != 0
}

fn mode_name(mode: u8) -> &'static str {
    if mode == 1 {
        "Bulk"
    } else {
        "ISO"
    }
}

fn yes_no(l: Language, flag: bool) -> &'static str {
    if flag {
        l.pick("да", "yes")
    } else {
        l.pick("нет", "no")
    }
}

fn on_off(l: Language, flag: Option<bool>) -> &'static str {
    match flag {
        Some(true) => l.pick("Вкл.", "On"),
        Some(false) => l.pick("Выкл.", "Off"),
        None => "—",
    }
}

fn fmt_gib(l: Language, bytes: u64) -> String {
    format!(
        "{:.1} {}",
        bytes as f64 / (1024.0 * 1024.0 * 1024.0),
        l.pick("ГиБ", "GiB")
    )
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
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 8.0), egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(4), SURFACE_2);
    if fraction > 0.0 {
        let fill =
            egui::Rect::from_min_size(rect.min, egui::vec2(rect.width() * fraction, rect.height()));
        ui.painter()
            .rect_filled(fill, egui::CornerRadius::same(4), color);
    }
}

fn metric_tile(ui: &mut egui::Ui, label: &str, val: &str, detail: &str, color: Color32, tip: &str) {
    egui::Frame::new()
        .fill(SURFACE)
        .stroke(egui::Stroke::new(1.0, BORDER))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(74.0);
            ui.label(RichText::new(label).size(12.0).color(MUTED))
                .on_hover_text(tip);
            ui.label(RichText::new(val).size(22.0).strong().color(color))
                .on_hover_text(tip);
            if !detail.is_empty() {
                ui.label(RichText::new(detail).size(11.5).color(MUTED))
                    .on_hover_text(tip);
            }
        });
}

fn active_slot(data: Option<&MonitorData>, selected: Option<u16>) -> Option<&SlotView> {
    let data = data?;
    let id = data.snapshot.as_ref().map(|s| s.slot_id).or(selected);
    id.and_then(|id| data.slots.iter().find(|s| s.slot_id == id))
        .or_else(|| data.slots.iter().find(|s| s.present))
}

fn overview(ui: &mut egui::Ui, l: Language, data: Option<&MonitorData>, monitor: &MonitorState) {
    let snap = data.and_then(|d| d.snapshot.as_ref());
    let slot = active_slot(data, monitor.selected_slot);
    let is_active = snap.is_some_and(|s| s.streaming) || slot.is_some_and(|s| s.stream_state);
    let is_present = slot.is_some_and(|s| s.present) || snap.is_some();
    let latest = monitor.history.back().filter(|_| is_active);
    card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if is_active {
                badge(
                    ui,
                    l.pick("Приём активен", "Reception active"),
                    SUCCESS,
                    SUCCESS_BG,
                );
            } else if is_present {
                badge(
                    ui,
                    l.pick("Приём остановлен", "Reception stopped"),
                    MUTED,
                    SURFACE_2,
                );
            } else if data.is_some() {
                badge(
                    ui,
                    l.pick("Приёмник не найден", "Receiver not found"),
                    WARNING,
                    WARNING_BG,
                );
            } else {
                badge(
                    ui,
                    l.pick("Ожидание данных", "Waiting for data"),
                    MUTED,
                    SURFACE_2,
                );
            }
            if let Some(slot) = slot {
                ui.label(
                    RichText::new(format!("{} · {}", slot.model, slot.serial))
                        .size(14.0)
                        .strong(),
                );
                ui.label(RichText::new(i18n::owner_label(l, slot.owner_kind)).color(MUTED));
            }
            if let Some(s) = snap.filter(|s| has(s, section::TRANSPORT_STATS)) {
                ui.label(
                    RichText::new(format!("{} / alt {}", mode_name(s.stream_mode), s.alt))
                        .color(ACCENT_TEXT),
                );
            }
        });
        ui.add_space(8.0);
        let params = snap
            .filter(|s| has(s, section::PARAMS) && s.params.valid)
            .map(|s| &s.params);
        let rf = params
            .map(|p| i18n::fmt_hz(l, p.rf_hz))
            .unwrap_or_else(|| "—".into());
        let fs = params
            .map(|p| {
                format!(
                    "{} {:.3} {}",
                    l.pick("Задано", "Configured"),
                    p.fs_hz / 1e6,
                    l.pick("Мвыб/с", "MS/s")
                )
            })
            .unwrap_or_default();
        let throughput = latest
            .and_then(|p| p.transport_bytes_per_s)
            .map(|v| format!("{:.1} {}", v / 1e6, l.pick("МБ/с", "MB/s")))
            .unwrap_or_else(|| "—".into());
        let published = latest
            .map(|p| {
                format!(
                    "{:.0} {}",
                    p.published_per_s,
                    l.pick("блоков/с", "blocks/s")
                )
            })
            .unwrap_or_default();
        let missing = snap
            .filter(|s| has(s, section::DEVICE_STATS))
            .map(|s| s.dstats.gap_samples);
        let delta = latest
            .map(|p| {
                format!(
                    "+{} {}",
                    fmt_count(p.gap_samples_delta),
                    l.pick("за снимок", "per snapshot")
                )
            })
            .unwrap_or_default();
        three_columns(
            ui,
            185.0,
            |ui| {
                metric_tile(ui, l.pick("Центр RF", "RF center"), &rf, &fs, TEXT,
                l.pick("Аппаратная частота настройки и заданная частота дискретизации, не частота VFO.", "Hardware center frequency and configured sample rate, not VFO frequency."))
            },
            |ui| {
                metric_tile(
                    ui,
                    l.pick("Скорость USB", "USB throughput"),
                    &throughput,
                    &published,
                    ACCENT_TEXT,
                    l.pick(
                        "Прирост байтов USB-очереди и переданных приложению блоков между снимками.",
                        "USB queue byte and consumer block rates between snapshots.",
                    ),
                )
            },
            |ui| {
                metric_tile(
                    ui,
                    l.pick("Пропущено отсчётов", "Missing samples"),
                    &missing.map(fmt_count).unwrap_or_else(|| "—".into()),
                    &delta,
                    if missing.is_some_and(|v| v > 0) {
                        WARNING
                    } else {
                        TEXT
                    },
                    l.pick(
                        "Накопленные пропуски отсчётов за сеанс.",
                        "Cumulative sample gaps in the session.",
                    ),
                )
            },
        );
        if let Some(s) = snap {
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if has(s, section::DEVICE_STATS) {
                    let errors = s.dstats.read_errors;
                    badge(
                        ui,
                        &format!(
                            "{} {}",
                            l.pick("Ошибки чтения", "Read errors"),
                            fmt_count(errors)
                        ),
                        if errors > 0 { WARNING } else { TEXT },
                        if errors > 0 { WARNING_BG } else { SURFACE_2 },
                    );
                }
                if has(s, section::TRANSPORT_STATS) {
                    let n = s.tstats.overflows;
                    badge(
                        ui,
                        &format!("{} {}", l.pick("Переполнения", "Overflows"), fmt_count(n)),
                        if n > 0 { WARNING } else { TEXT },
                        if n > 0 { WARNING_BG } else { SURFACE_2 },
                    );
                }
                if has(s, section::OVERLOAD) && (s.overload.flags & overload_flag::VALID) != 0 {
                    let (c, b) = overload_colors(s.overload.state);
                    badge(ui, overload_state_label(l, s.overload.state), c, b);
                }
            });
        }
    });
}

fn overload_state_label(l: Language, state: u8) -> &'static str {
    match state {
        overload_state::HIGH_INPUT => l.pick("Высокий уровень сигнала", "High input level"),
        overload_state::ADC_CLIP => l.pick("Перегрузка АЦП (клиппинг)", "ADC overload (clipping)"),
        overload_state::FRONT_END => l.pick(
            "Высокий уровень на пределе ПЧ и LNA",
            "High level at IF and LNA limits",
        ),
        _ => l.pick("Перегрузка: норма", "Overload: normal"),
    }
}

fn overload_colors(state: u8) -> (Color32, Color32) {
    match state {
        overload_state::ADC_CLIP | overload_state::FRONT_END => (DANGER, DANGER_BG),
        overload_state::HIGH_INPUT => (WARNING, WARNING_BG),
        _ => (SUCCESS, SUCCESS_BG),
    }
}

fn fmt_dbfs_x10(v: i32) -> String {
    if v <= -1999 {
        "—".into()
    } else {
        format!("{:.1} dBFS", f64::from(v) / 10.0)
    }
}

fn overload_advice(l: Language, o: &panel_domain::diag::OverloadStatsView) -> &'static str {
    match o.state {
        overload_state::ADC_CLIP => l.pick(
            "Клиппинг АЦП. Увеличьте ослабление (gRdB или LNA), если есть запас. Иначе используйте внешний аттенюатор или фильтр.",
            "ADC clipping. Increase gain reduction (gRdB or LNA) if possible. Otherwise use an external attenuator or filter.",
        ),
        overload_state::FRONT_END => l.pick(
            "Сигнал остаётся сильным на пределе ослабления ПЧ и LNA. Проверьте входной тракт и внешний аттенюатор.",
            "Input remains strong at the IF and LNA limits. Check the RF input and external attenuation.",
        ),
        overload_state::HIGH_INPUT if o.agc_mode == 0 => l.pick(
            "Высокий уровень. АРУ выключена. При необходимости увеличьте ослабление вручную.",
            "High input. AGC is off. Increase attenuation manually if needed.",
        ),
        overload_state::HIGH_INPUT if o.flags & overload_flag::GAIN_AT_LIMIT != 0 => l.pick(
            "Ослабление ПЧ на пределе. Проверьте настройку LNA и уровень входного сигнала.",
            "IF attenuation is at its limit. Check the LNA setting and input level.",
        ),
        overload_state::HIGH_INPUT => l.pick(
            "Высокий уровень. АРУ включена. Проверьте изменение gRdB.",
            "High input. AGC is enabled. Check the gRdB trend.",
        ),
        _ => l.pick("Перегрузки нет.", "No overload."),
    }
}

fn overload_diagnostics(ui: &mut egui::Ui, l: Language, snap: &DeviceView) {
    if !has(snap, section::OVERLOAD) {
        return;
    }
    let o = &snap.overload;
    card(ui, |ui| {
        heading(
            ui,
            l.pick("Перегрузка и уровень сигнала", "Overload & signal level"),
            l.pick(
                "Диагностика АЦП и входного тракта по цифровому потоку и положению усиления.",
                "ADC and front-end diagnostics from the digital stream and gain setting.",
            ),
        );
        if (o.flags & overload_flag::VALID) == 0 {
            no_data(ui, l);
            return;
        }
        let (color, bg) = overload_colors(o.state);
        badge(ui, overload_state_label(l, o.state), color, bg);
        ui.add_space(6.0);
        two_columns(
            ui,
            295.0,
            |ui| {
                separator(ui, l.pick("Уровень", "Level"));
                value(
                    ui,
                    l.pick("Текущий RMS", "Current RMS"),
                    &fmt_dbfs_x10(o.rms_dbfs_x10),
                    l.pick(
                        "Мощность входных отсчётов до коррекции DC, дБ относительно полной шкалы.",
                        "Unpacked block power before DC correction, relative to full scale.",
                    ),
                );
                value(
                    ui,
                    l.pick("Пик блока", "Block peak"),
                    &fmt_dbfs_x10(o.peak_dbfs_x10),
                    l.pick(
                        "Максимальный отсчёт блока относительно полной шкалы формата.",
                        "Largest block sample relative to the format full scale.",
                    ),
                );
                value(
                    ui,
                    l.pick("Максимум RMS", "Max RMS"),
                    &fmt_dbfs_x10(o.max_rms_dbfs_x10),
                    l.pick(
                        "Максимум RMS с момента инициализации канала.",
                        "Highest RMS since channel init.",
                    ),
                );
                count(
                    ui,
                    l.pick("Отсчётов клиппинга", "Clipped samples"),
                    o.clip_samples,
                    o.clip_samples > 0,
                    l.pick(
                        "Отсчёты в верхнем коде разрядности формата.",
                        "Samples in the top code of the format's bit depth.",
                    ),
                );
                count(
                    ui,
                    l.pick("Блоков с клиппингом", "Blocks with clipping"),
                    o.clip_blocks,
                    o.clip_blocks > 0,
                    "",
                );
            },
            |ui| {
                separator(ui, l.pick("Усиление и счётчики", "Gain & counters"));
                value(
                    ui,
                    l.pick("Ослабление ПЧ", "IF gain reduction"),
                    &format!(
                        "{} {} / {} {}",
                        o.gain_gr_db,
                        l.pick("дБ, минимум", "dB, minimum"),
                        o.min_gr_db,
                        l.pick("дБ", "dB")
                    ),
                    l.pick(
                        "gRdB: больше — сильнее ослабление; 59 дБ — предел ПЧ.",
                        "gRdB: higher means more attenuation; 59 dB is the IF limit.",
                    ),
                );
                value(
                    ui,
                    l.pick("LNA", "LNA"),
                    &format!("{} / {}", o.lna_state, o.lna_max),
                    l.pick(
                        "Текущее состояние LNA и максимум модели (максимум — максимальное ослабление).",
                        "Current LNA state and model maximum (maximum = most attenuation).",
                    ),
                );
                value(ui, l.pick("АРУ", "AGC"), &agc_label(l, o.agc_mode), "");
                count(
                    ui,
                    l.pick("Блоков перегрузки", "Overload blocks"),
                    o.overload_blocks,
                    o.overload_blocks > 0,
                    l.pick(
                        "Блоки в состояниях ADC_CLIP или FRONT_END.",
                        "Blocks in ADC_CLIP or FRONT_END.",
                    ),
                );
                count(
                    ui,
                    l.pick("Блоков высокого уровня", "High-input blocks"),
                    o.high_input_blocks,
                    false,
                    "",
                );
                count(
                    ui,
                    l.pick("Смен состояния", "State changes"),
                    u64::from(o.transitions),
                    false,
                    "",
                );
            },
        );
        let advice = overload_advice(l, o);
        ui.add_space(4.0);
        ui.label(RichText::new(advice).size(11.5).color(MUTED));
    });
}

fn graph(ui: &mut egui::Ui, l: Language, title: &str, values: &[f64], color: Color32, unit: &str) {
    let latest = values
        .last()
        .map(|v| format!("{v:.1} {unit}"))
        .unwrap_or_else(|| "—".into());
    value(ui, title, &latest, "");
    sparkline(ui, l, values, color, 48.0);
}

fn dynamics(ui: &mut egui::Ui, l: Language, monitor: &MonitorState) {
    card(ui, |ui| {
        heading(
            ui,
            l.pick("Динамика потока", "Stream trends"),
            l.pick(
                "Последние 120 снимков · интервал около 1 с",
                "Last 120 snapshots · approximately 1 s apart",
            ),
        );
        if monitor.history.is_empty() {
            ui.label(RichText::new(l.pick("Графики появятся через несколько секунд после начала приёма в любом приложении.", "Charts appear a few seconds after reception begins in any application.")).color(MUTED));
            return;
        }
        let blocks = monitor.blocks_series();
        let published = monitor.published_series();
        let gaps = monitor.gap_series();
        let iso = monitor.iso_error_series();
        two_columns(
            ui,
            285.0,
            |ui| {
                graph(
                    ui,
                    l,
                    l.pick("Получено", "Received"),
                    &blocks,
                    ACCENT,
                    l.pick("бл/с", "blocks/s"),
                );
                ui.add_space(6.0);
                graph(
                    ui,
                    l,
                    l.pick("Передано приложению", "Delivered"),
                    &published,
                    SUCCESS,
                    l.pick("бл/с", "blocks/s"),
                );
            },
            |ui| {
                graph(
                    ui,
                    l,
                    l.pick("Разрывы за интервал", "Gaps per interval"),
                    &gaps,
                    WARNING,
                    "",
                );
                ui.add_space(6.0);
                graph(
                    ui,
                    l,
                    l.pick("Ошибки ISO за интервал", "ISO errors per interval"),
                    &iso,
                    DANGER,
                    "",
                );
            },
        );
    });
}

fn host_resources(ui: &mut egui::Ui, l: Language, host: &HostState) {
    two_cards(
        ui,
        255.0,
        |ui| {
            heading(ui, l.pick("Процессор хоста", "Host CPU"), "");
            let percent = host.cpu_percent;
            ui.label(
                RichText::new(
                    percent
                        .map(|v| format!("{v:.1}%"))
                        .unwrap_or_else(|| "—".into()),
                )
                .size(26.0)
                .strong()
                .color(percent.map(load_color).unwrap_or(MUTED)),
            )
            .on_hover_text(l.pick(
                "Общая загрузка всех логических процессоров.",
                "Total load across all logical processors.",
            ));
            if let Some(v) = percent {
                usage_bar(ui, v / 100.0, load_color(v));
            }
            count(
                ui,
                l.pick("Логических ядер", "Logical processors"),
                u64::from(host.logical_cpus),
                false,
                "",
            );
        },
        |ui| {
            heading(ui, l.pick("Оперативная память", "Host memory"), "");
            if let Some(used) = host.memory_used_percent() {
                ui.label(
                    RichText::new(format!("{used:.1}%"))
                        .size(26.0)
                        .strong()
                        .color(load_color(used)),
                );
                usage_bar(ui, used / 100.0, load_color(used));
                value(
                    ui,
                    l.pick("Занято / всего", "Used / total"),
                    &format!(
                        "{} / {}",
                        fmt_gib(l, host.memory_used_bytes()),
                        fmt_gib(l, host.memory_total_bytes)
                    ),
                    "",
                );
                value(
                    ui,
                    l.pick("Свободно", "Available"),
                    &fmt_gib(l, host.memory_available_bytes),
                    "",
                );
            } else {
                no_data(ui, l);
            }
        },
    );
    if let Some(err) = &host.error {
        ui.label(RichText::new(i18n::localize_message(l, err)).color(WARNING));
    }
}

fn receiver_slots(ui: &mut egui::Ui, ctx: &mut PageContext<'_>, data: &MonitorData) {
    let l = ctx.lang;
    let lease_allowed = ctx.state.diag.capabilities.lease_allowed();
    let hw_busy = ctx.state.hw.busy;
    card(ui, |ui| {
        heading(
            ui,
            l.pick("Подключённые приёмники", "Receivers"),
            l.pick(
                "Выбор здесь меняет только наблюдаемый слот.",
                "Selecting here changes the monitored slot only.",
            ),
        );
        if data.slots.is_empty() {
            ui.label(
                RichText::new(l.pick(
                    "Служба не обнаружила приёмников.",
                    "The service has not found any receivers.",
                ))
                .color(MUTED),
            );
            return;
        }
        let current = ctx.state.monitor.selected_slot;
        for slot in &data.slots {
            ui.push_id(slot.slot_id, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let is_selected = current == Some(slot.slot_id)
                        || (current.is_none() && data.snapshot.as_ref().is_some_and(|s| s.slot_id == slot.slot_id));
                    if ui.add_enabled(!ctx.state.monitor.busy && slot.present,
                        egui::Button::selectable(is_selected, format!("{} {}", l.pick("Слот", "Slot"), slot.slot_id))).clicked()
                    {
                        ctx.state.monitor.selected_slot = Some(slot.slot_id);
                        ctx.state.monitor.reset_history();
                        if ctx.state.hw.lease_id.is_none() && !hw_busy {
                            ctx.state.hw.select_slot(slot.slot_id, slot.generation);
                        }
                        ctx.refresh_monitor();
                    }
                    ui.label(RichText::new(format!("{} · {}", slot.model, slot.serial)).strong());
                    badge(ui, i18n::owner_label(l, slot.owner_kind), TEXT, SURFACE_2);
                    if slot.stream_state {
                        badge(ui, l.pick("Приём", "Receiving"), SUCCESS, SUCCESS_BG);
                    } else if !slot.present {
                        badge(ui, l.pick("Не подключён", "Disconnected"), WARNING, WARNING_BG);
                    }
                });
                value(ui, l.pick("Поколение / модель платы", "Generation / hardware"),
                    &format!("{} / hwVer {}", slot.generation, slot.hw_ver),
                    l.pick("Поколение меняется при смене состояния слота и защищает от устаревших команд.", "The generation changes with slot state and protects against stale requests."));
                if slot.owner_pid != 0 {
                    value(ui, l.pick("PID владельца", "Owner PID"), &slot.owner_pid.to_string(), "");
                }
                if slot.lease_id != 0 {
                    value(ui, l.pick("Аренда", "Lease"), &slot.lease_id.to_string(), "");
                }
            });
            ui.separator();
        }

        // Monitoring remains fully functional when another application owns the receiver.
        let observed_active = data.snapshot.as_ref().is_some_and(|s| s.streaming)
            || active_slot(Some(data), current).is_some_and(|s| s.stream_state);
        if observed_active {
            ui.label(
                RichText::new(l.pick(
                    "Просмотр активного потока доступен без аренды.",
                    "The active stream can be monitored without a lease.",
                ))
                .color(ACCENT_TEXT),
            );
        }
        egui::CollapsingHeader::new(l.pick("Диагностическая аренда (L3)", "Diagnostic lease (L3)"))
            .id_salt("lease_controls")
            .default_open(ctx.state.hw.lease_id.is_some())
            .show(ui, |ui| {
                let current_lease = ctx.state.hw.lease_id;
                if !lease_allowed && current_lease.is_none() {
                    ui.label(RichText::new(l.pick("Аренда предназначена для прямого доступа к оборудованию и требует запуска панели от имени администратора. Для просмотра она не нужна.", "A lease is for direct hardware access and requires an administrator. It is not required for monitoring.")).color(MUTED).size(12.0));
                    return;
                }
                let selected = ctx.state.hw.slot_id;
                ui.add_enabled_ui(current_lease.is_none() && !hw_busy, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(l.pick("Слот", "Slot"));
                        egui::ComboBox::from_id_salt("lease_slot").width(145.0)
                            .selected_text(format!("{} {selected}", l.pick("слот", "slot")))
                            .show_ui(ui, |ui| {
                                for slot in &data.slots {
                                    if ui.selectable_label(ctx.state.hw.slot_id == slot.slot_id,
                                        format!("{} ({})", slot.slot_id, slot.serial)).clicked() {
                                        ctx.state.hw.select_slot(slot.slot_id, slot.generation);
                                    }
                                }
                            });
                        ui.label(l.pick("TTL, мс", "TTL, ms"));
                        ui.add(egui::DragValue::new(&mut ctx.state.hw.lease_ttl_ms).range(0..=300000))
                            .on_hover_text(l.pick("0 — 60 с по умолчанию. Максимум 300 с.", "0 uses 60 s by default. Maximum 300 s."));
                    });
                    value(ui, l.pick("Поколение", "Generation"), &ctx.state.hw.generation.to_string(),
                        l.pick("Автоматически синхронизируется со службой.", "Automatically synchronized with the service."));
                });
                let lease_slot = data.slots.iter().find(|s| s.slot_id == ctx.state.hw.slot_id);
                let free = lease_slot.is_some_and(SlotView::lease_available);
                action_row(ui, |ui| {
                    if btn_primary(ui, l.pick("Взять аренду", "Acquire lease"),
                        lease_allowed && !hw_busy && free && current_lease.is_none(),
                        l.pick("Аренда доступна только на свободном слоте.", "A lease requires an idle slot."))
                    {
                        let request = DiagRequest::LeaseAcquire {
                            slot_id: ctx.state.hw.slot_id,
                            generation: ctx.state.hw.generation,
                            ttl_ms: ctx.state.hw.lease_ttl_ms,
                        };
                        if ctx.state.hw.begin() { ctx.diag_request(request); }
                    }
                    if let Some(id) = current_lease {
                        if btn_danger(ui, l.pick("Освободить аренду", "Release lease"), !hw_busy,
                            l.pick("Досрочно завершить аренду этого подключения.", "Release this connection's lease.")) && ctx.state.hw.begin() {
                            ctx.diag_request(DiagRequest::LeaseRelease { lease_id: id });
                        }
                    }
                });
                if let Some(id) = current_lease {
                    badge(ui, &format!("{} {id} · TTL {} ms", l.pick("Аренда", "Lease"), ctx.state.hw.lease_ttl_actual.unwrap_or(0)), SUCCESS, SUCCESS_BG);
                } else if !free {
                    ui.label(RichText::new(l.pick("Слот занят или недоступен. Аренда отключена; просмотр остаётся доступным.", "The slot is busy or unavailable. Leasing is disabled; monitoring remains available.")).size(11.5).color(MUTED));
                }
            });
    });
}

fn agc_label(l: Language, mode: u8) -> String {
    match mode {
        0 => l.pick("Выкл.", "Off").into(),
        1 => l.pick("100 Гц", "100 Hz").into(),
        2 => l.pick("50 Гц", "50 Hz").into(),
        3 => l.pick("5 Гц", "5 Hz").into(),
        4 => l.pick("Пользовательская", "Custom").into(),
        v => format!("{} {v}", l.pick("Код", "Code")),
    }
}

fn lo_label(l: Language, mode: u8) -> String {
    match mode {
        0 => "—".into(),
        1 => l.pick("Авто", "Auto").into(),
        2..=4 => i18n::fmt_hz(l, f64::from(120 + (mode - 2) * 24) * 1e6),
        v => format!("{} {v}", l.pick("Код", "Code")),
    }
}

fn receiver_params(ui: &mut egui::Ui, l: Language, snap: &DeviceView) {
    card(ui, |ui| {
        heading(
            ui,
            l.pick("Радиотракт", "RF path"),
            l.pick(
                "Фактические настройки службы для выбранного слота.",
                "Current service settings for the selected slot.",
            ),
        );
        if !has(snap, section::PARAMS) || !snap.params.valid {
            no_data(ui, l);
            return;
        }
        let p = &snap.params;
        let adsb = match p.adsb_mode {
            Some(0) => l.pick("С децимацией", "With decimation").to_string(),
            Some(1) => l.pick("ФНЧ без децимации", "LPF without decimation").into(),
            Some(2) => l.pick("ППФ 2 МГц", "BPF 2 MHz").into(),
            Some(3) => l.pick("ППФ 3 МГц", "BPF 3 MHz").into(),
            Some(code) => code.to_string(),
            None => "—".into(),
        };
        two_columns(
            ui,
            295.0,
            |ui| {
                separator(ui, l.pick("Частоты и полоса", "Frequencies & bandwidth"));
                value(
                    ui,
                    l.pick("Центр RF", "RF center"),
                    &i18n::fmt_hz(l, p.rf_hz),
                    l.pick(
                        "Аппаратный центр; VFO приложения может быть смещён.",
                        "Hardware center; application VFO may be offset.",
                    ),
                );
                value(
                    ui,
                    l.pick("Дискретизация задана", "Configured sample rate"),
                    &format!("{:.3} {}", p.fs_hz / 1e6, l.pick("Мвыб/с", "MS/s")),
                    "",
                );
                value(
                    ui,
                    l.pick("Полоса", "Bandwidth"),
                    &if p.bw_type == 0 {
                        "—".into()
                    } else {
                        i18n::fmt_hz(l, f64::from(p.bw_type) * 1000.0)
                    },
                    "",
                );
                value(
                    ui,
                    l.pick("Промежуточная частота", "Intermediate frequency"),
                    &if p.if_type == 0 {
                        "Zero IF".into()
                    } else if p.if_type == u32::MAX {
                        "—".into()
                    } else {
                        i18n::fmt_hz(l, f64::from(p.if_type) * 1000.0)
                    },
                    "",
                );
                value(
                    ui,
                    l.pick("Гетеродин", "Local oscillator"),
                    &lo_label(l, p.lo_mode),
                    "",
                );
                value(
                    ui,
                    l.pick("Децимация", "Decimation"),
                    &format!("×{}", p.decimation),
                    "",
                );
            },
            |ui| {
                separator(ui, l.pick("Усиление и коррекция", "Gain & correction"));
                value(
                    ui,
                    l.pick("Ослабление усиления", "Gain reduction"),
                    &format!("{} {}", p.gain_gr_db, l.pick("дБ", "dB")),
                    "",
                );
                count(
                    ui,
                    l.pick("Состояние LNA", "LNA state"),
                    u64::from(p.lna_state),
                    false,
                    "",
                );
                value(ui, l.pick("АРУ", "AGC"), &agc_label(l, p.agc_mode), "");
                value(
                    ui,
                    l.pick("Коррекция DC / IQ", "DC / IQ correction"),
                    &format!("{} / {}", on_off(l, p.dc_enable), on_off(l, p.iq_enable)),
                    "",
                );
                value(ui, l.pick("Режим ADS-B", "ADS-B mode"), &adsb, "");
                value(
                    ui,
                    l.pick("Поправка частоты", "Frequency correction"),
                    &p.ppm
                        .map(|v| format!("{v:+.1} ppm"))
                        .unwrap_or_else(|| "—".into()),
                    "",
                );
            },
        );
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            badge(ui, &format!("hwVer {}", snap.hw_ver), TEXT, SURFACE_2);
            badge(
                ui,
                &format!("{} {}", l.pick("Состояние", "State"), snap.state),
                TEXT,
                SURFACE_2,
            );
            if snap.suspended {
                badge(
                    ui,
                    l.pick("Приостановлен", "Suspended"),
                    WARNING,
                    WARNING_BG,
                );
            }
            badge(
                ui,
                &format!(
                    "{} {}",
                    l.pick("Аренда", "Lease"),
                    if snap.lease_id == 0 {
                        "—".into()
                    } else {
                        snap.lease_id.to_string()
                    }
                ),
                TEXT,
                SURFACE_2,
            );
            badge(
                ui,
                &format!(
                    "{} {}",
                    l.pick("Разблокирован", "Unlocked"),
                    yes_no(l, snap.unlock_active)
                ),
                TEXT,
                SURFACE_2,
            );
        });
    });
}

fn stream_counters(ui: &mut egui::Ui, l: Language, snap: &DeviceView) {
    if !has(snap, section::DEVICE_STATS) {
        card(ui, |ui| no_data(ui, l));
        return;
    }
    let d = &snap.dstats;
    two_cards(
        ui,
        280.0,
        |ui| {
            heading(
                ui,
                l.pick("Доставка данных", "Data delivery"),
                l.pick("Накопленные счётчики сеанса", "Cumulative session counters"),
            );
            count(
                ui,
                l.pick("Получено блоков", "Blocks received"),
                d.blocks,
                false,
                "",
            );
            count(
                ui,
                l.pick("Передано приложению", "Blocks delivered"),
                d.published,
                false,
                "",
            );
            count(
                ui,
                l.pick("Потеряно блоков", "Blocks dropped"),
                d.dropped,
                true,
                l.pick("Потери при переполнении очереди.", "Queue-overflow losses."),
            );
            count(
                ui,
                l.pick("Ошибки чтения", "Read errors"),
                d.read_errors,
                true,
                "",
            );
            count(
                ui,
                l.pick("Отброшено блоков", "Blocks discarded"),
                d.discarded,
                true,
                l.pick(
                    "Некорректные или лишние блоки.",
                    "Invalid or redundant blocks.",
                ),
            );
            count(
                ui,
                l.pick("Только заголовок", "Header only"),
                d.header_only,
                false,
                l.pick("Блоки без полезных данных.", "Blocks without payload."),
            );
            count(
                ui,
                "HDR",
                d.hdr_blocks,
                false,
                l.pick(
                    "Блоки HDR; счётчик hdr_blocks.",
                    "HDR blocks; hdr_blocks counter.",
                ),
            );
            count(
                ui,
                l.pick("Сбросы HDR DSP", "HDR DSP resets"),
                d.hdr_dsp_resets,
                true,
                "",
            );
            count(
                ui,
                l.pick("Записи АРУ", "AGC writes"),
                d.agc_writes,
                false,
                "",
            );
        },
        |ui| {
            heading(
                ui,
                l.pick("Непрерывность приёма", "Stream continuity"),
                l.pick(
                    "Разрывы и пропуски нумерации",
                    "Discontinuities and sequence gaps",
                ),
            );
            let missing_color = if d.gap_samples > 0 { WARNING } else { SUCCESS };
            ui.label(
                RichText::new(fmt_count(d.gap_samples))
                    .size(26.0)
                    .strong()
                    .color(missing_color),
            );
            ui.label(
                RichText::new(l.pick("Пропущено отсчётов за сеанс", "Missing samples in session"))
                    .color(MUTED),
            );
            ui.add_space(6.0);
            count(
                ui,
                l.pick("Разрывы потока", "Stream gaps"),
                d.gap_blocks,
                true,
                "",
            );
            count(
                ui,
                l.pick("Разрывы заголовка", "Header gaps"),
                d.header_gaps,
                true,
                "",
            );
            count(
                ui,
                l.pick("Последний разрыв", "Last gap"),
                d.last_gap,
                false,
                l.pick("Исходный счётчик last_gap.", "Raw last_gap counter."),
            );
            count(
                ui,
                l.pick("Максимальный разрыв, отсч.", "Largest gap, samples"),
                d.max_gap_samples,
                true,
                "",
            );
        },
    );
}

fn transport_and_dsp(ui: &mut egui::Ui, l: Language, snap: &DeviceView) {
    two_cards(
        ui,
        295.0,
        |ui| {
            heading(ui, l.pick("USB-транспорт", "USB transport"), "");
            if !has(snap, section::TRANSPORT_STATS) {
                no_data(ui, l);
                return;
            }
            let t = &snap.tstats;
            badge(
                ui,
                &format!("{} · alt {}", mode_name(snap.stream_mode), snap.alt),
                ACCENT_TEXT,
                SURFACE_2,
            );
            ui.add_space(6.0);
            count(
                ui,
                l.pick("Отправлено запросов", "Submitted transfers"),
                t.submits,
                false,
                "",
            );
            count(
                ui,
                l.pick("Завершено запросов", "Completed transfers"),
                t.completions,
                false,
                "",
            );
            count(
                ui,
                l.pick("Выведено из обработки", "Retired transfers"),
                t.retired,
                false,
                "",
            );
            value(
                ui,
                l.pick("Макс. одновременно", "Max in flight"),
                &t.max_in_flight.to_string(),
                "",
            );
            separator(ui, l.pick("Передача и ошибки", "Transfer & faults"));
            count(
                ui,
                l.pick("Накоплено байт в очереди", "Bytes queued total"),
                t.bytes_queued,
                false,
                l.pick(
                    "Накопительный счётчик, не текущий размер очереди.",
                    "Cumulative counter, not current queue occupancy.",
                ),
            );
            count(
                ui,
                l.pick("Потеряно байт", "Bytes dropped"),
                t.bytes_dropped,
                true,
                "",
            );
            count(
                ui,
                l.pick("Переполнения", "Overflows"),
                t.overflows,
                true,
                "",
            );
            count(
                ui,
                l.pick("Перевыравнивания", "Realignments"),
                t.realignments,
                true,
                "",
            );
            egui::CollapsingHeader::new(l.pick("ISO-пакеты и ошибки", "ISO packets & errors"))
            .id_salt("iso_details").default_open(snap.stream_mode != 1)
            .show(ui, |ui| {
                if snap.stream_mode == 1 {
                    ui.label(RichText::new(l.pick("Сейчас используется Bulk; ISO-счётчики относятся к изохронной передаче.", "Bulk is active; ISO counters refer to isochronous transfers.")).size(11.5).color(MUTED));
                }
                count(ui, l.pick("Всего ISO-пакетов", "Total ISO packets"), t.iso_packets, false, "");
                count(ui, l.pick("ISO с данными", "ISO packets with data"), t.iso_packets_with_data, false, "");
                count(ui, l.pick("Пустые пакеты", "Empty packets"), t.iso_empty, false, "");
                count(ui, l.pick("Короткие пакеты", "Short packets"), t.iso_short, false, "");
                count(ui, l.pick("Ошибки пакетов", "Packet errors"), t.iso_errors, true, "");
                count(ui, l.pick("Невыровненные пакеты", "Unaligned packets"), t.iso_unaligned, true, "");
                count(ui, l.pick("Пропущено байт", "Bytes skipped"), t.iso_bytes_skipped, true, "");
            });
            egui::CollapsingHeader::new(l.pick("Коды завершения USB", "USB completion codes"))
                .id_salt("usb_status")
                .show(ui, |ui| {
                    // Raw status indices preserve the wire representation across versions.
                    for (i, n) in t.status_counts.iter().enumerate() {
                        count(ui, &format!("{} {i}", l.pick("Код", "Code")), *n, false, "");
                    }
                });
        },
        |ui| {
            heading(
                ui,
                l.pick("DSP и подавление помех", "DSP & interference suppression"),
                "",
            );
            if has(snap, section::DSP_TIMING) {
                let dsp = &snap.dsp;
                if dsp.blocks == 0 {
                    ui.label(RichText::new(l.pick("Профилирование DSP не собрало замеров. Чтение снимка не запускает профилирование.", "DSP profiling has no samples. Reading a snapshot does not start profiling.")).color(MUTED));
                } else {
                    count(
                        ui,
                        l.pick("Измерено блоков DSP", "Profiled DSP blocks"),
                        dsp.blocks,
                        false,
                        l.pick(
                            "Суммарные измерения по всем потокам службы.",
                            "Aggregate profiling across service streams.",
                        ),
                    );
                    let stages = [
                        l.pick("Распаковка", "Unpack"),
                        l.pick("Удаление DC", "DC removal"),
                        l.pick("Мощность / АРУ", "Power / AGC"),
                        l.pick("Преобразование частоты", "Down-conversion"),
                        l.pick("Децимация", "Decimation"),
                        l.pick("IQ-баланс", "IQ balance"),
                    ];
                    for (label, ns) in stages.into_iter().zip(dsp.ns) {
                        let tip = format!(
                            "{} {}",
                            l.pick("Суммарное время, нс:", "Total time, ns:"),
                            fmt_count(ns)
                        );
                        value(
                            ui,
                            label,
                            &format!(
                                "{:.2} {}",
                                ns as f64 / dsp.blocks as f64 / 1000.0,
                                l.pick("мкс/бл", "µs/block")
                            ),
                            &tip,
                        );
                    }
                }
            } else {
                no_data(ui, l);
            }
            separator(ui, l.pick("Режекторные фильтры (Notch)", "Notch filters"));
            if has(snap, section::NOTCH) {
                let n = &snap.notch;
                badge(
                    ui,
                    on_off(l, Some(n.enabled)),
                    if n.enabled { SUCCESS } else { MUTED },
                    if n.enabled { SUCCESS_BG } else { SURFACE_2 },
                );
                count(
                    ui,
                    l.pick("Абсолютных RF-линий", "Absolute RF lines"),
                    u64::from(n.rf_count),
                    false,
                    "",
                );
                count(
                    ui,
                    l.pick("Относительных линий", "Offset lines"),
                    u64::from(n.offsets_count),
                    false,
                    "",
                );
                value(
                    ui,
                    l.pick("Ширина подавления", "Notch bandwidth"),
                    &format!("{:.0} {}", n.bandwidth_hz, l.pick("Гц", "Hz")),
                    "",
                );
                count(
                    ui,
                    l.pick("Версия конфигурации", "Configuration epoch"),
                    n.epoch,
                    false,
                    "",
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(l.pick(
                        "Редактор фильтров доступен в настройках службы.",
                        "Edit filter settings on the Service settings page.",
                    ))
                    .size(11.5)
                    .color(MUTED),
                );
            } else {
                no_data(ui, l);
            }
        },
    );
}

fn firmware(ui: &mut egui::Ui, l: Language, snap: &DeviceView) {
    if !has(snap, section::FWDIAG) || !snap.fw_info.valid {
        card(ui, |ui| {
            heading(ui, l.pick("FwDiag", "FwDiag"), "");
            ui.label(
                RichText::new(l.pick(
                    "Информация о прошивке недоступна в текущем снимке.",
                    "Firmware information is unavailable in this snapshot.",
                ))
                .color(MUTED),
            );
        });
        return;
    }
    let fi = &snap.fw_info;
    let d = &snap.dstats;
    two_cards(
        ui,
        280.0,
        |ui| {
            heading(
                ui,
                l.pick("Версия и возможности", "Version & capabilities"),
                "",
            );
            value(
                ui,
                l.pick("Вариант / протокол", "Variant / protocol"),
                &format!("{} / {}", fi.variant, fi.proto),
                "",
            );
            value(
                ui,
                l.pick("Версия платы (BCD)", "Board revision (BCD)"),
                &format!("0x{:04X}", fi.bcd_device),
                "",
            );
            value(
                ui,
                l.pick("Маска возможностей", "Feature mask"),
                &format!("0x{:04X}", fi.features),
                "",
            );
            value(
                ui,
                l.pick("Журнал: заполнено / ёмкость", "Log: used / capacity"),
                &format!("{} / {}", fi.log_entries, fi.log_total),
                "",
            );
            count(
                ui,
                l.pick("Макс. пакет команд", "Max batch commands"),
                u64::from(fi.batch_max),
                false,
                "",
            );
            value(
                ui,
                l.pick("Адрес пакета команд", "Batch address"),
                &format!("0x{:04X}", fi.batch_addr),
                "",
            );
        },
        |ui| {
            heading(
                ui,
                l.pick("Диагностика во время приёма", "Reception diagnostics"),
                l.pick(
                    "Счётчики, которые служба собирает без прерывания потока",
                    "Counters collected without interrupting reception",
                ),
            );
            if !has(snap, section::DEVICE_STATS) || !d.fw_diag_valid {
                no_data(ui, l);
                return;
            }
            count(
                ui,
                l.pick("Опросов прошивки", "Firmware polls"),
                d.fw_polls,
                false,
                "",
            );
            count(
                ui,
                l.pick("Ошибок опроса", "Poll errors"),
                d.fw_poll_errors,
                true,
                "",
            );
            count(
                ui,
                l.pick("Последний код ошибки", "Last error code"),
                u64::from(d.fw_last_error),
                true,
                "",
            );
            count(
                ui,
                l.pick("Таймауты SPI", "SPI timeouts"),
                u64::from(d.fw_spi_timeout),
                true,
                "",
            );
            count(
                ui,
                l.pick("Остановки EP0", "EP0 stalls"),
                u64::from(d.fw_ep0_stall),
                true,
                "",
            );
            count(
                ui,
                l.pick("Неизвестные запросы", "Unknown requests"),
                u64::from(d.fw_unknown_req),
                true,
                "",
            );
            count(
                ui,
                l.pick("Ошибки EEPROM", "EEPROM errors"),
                u64::from(d.fw_eeprom_err),
                true,
                "",
            );
            count(
                ui,
                l.pick("Недогрузки EP1", "EP1 underruns"),
                u64::from(d.fw_ep1_underrun),
                true,
                "",
            );
            value(
                ui,
                l.pick("Флаги / EP1 TXCSR", "Flags / EP1 TXCSR"),
                &format!("0x{:02X} / 0x{:02X}", d.fw_flags, d.fw_ep1_txcsr),
                "",
            );
            value(
                ui,
                l.pick("Reset / Suspend / Resume", "Reset / Suspend / Resume"),
                &format!("{} / {} / {}", d.fw_reset, d.fw_suspend, d.fw_resume),
                "",
            );
        },
    );
    ui.add_space(8.0);
    card(ui, |ui| {
        heading(
            ui,
            l.pick("Состояние микропрограммы", "Firmware internals"),
            "",
        );
        if snap.streaming {
            // The service intentionally skips direct FW_STATUS, FW_STATS and FW_LOG
            // reads while streaming; zero-initialized POD fields are not measurements.
            badge(
                ui,
                l.pick(
                    "Доступно при остановленном потоке",
                    "Available when reception is stopped",
                ),
                MUTED,
                SURFACE_2,
            );
            ui.add_space(6.0);
            ui.label(RichText::new(l.pick("Прямое чтение регистров и журнала прошивки во время приёма не выполняется. Доступные живые счётчики приведены выше.", "Direct firmware register and log reads are skipped during reception. Available live counters appear above.")).size(12.0).color(MUTED));
            return;
        }
        if fi.features & fw_feature::INFO != 0 {
            let fs = &snap.fw_status;
            separator(ui, l.pick("USB-мост", "USB bridge"));
            value(
                ui,
                l.pick(
                    "Состояние / конфигурация / straps",
                    "Status / configuration / straps",
                ),
                &format!("{} / {} / {}", fs.br_status, fs.cur_config, fs.br_straps),
                "",
            );
            value(
                ui,
                l.pick("SPI RX / USB flags / alt", "SPI RX / USB flags / alt"),
                &format!("{} / 0x{:02X} / {}", fs.br_spirx, fs.usb_flags, fs.cur_alt),
                "",
            );
            value(
                ui,
                l.pick("Состояние / источник EP0", "EP0 state / source"),
                &format!("{} / {}", fs.ep0_state, fs.ep0_src),
                "",
            );
            value(
                ui,
                l.pick("Самотест / последняя ошибка", "Self-test / last error"),
                &format!("0x{:02X} / {}", fs.self_test, fs.last_error),
                "",
            );
            value(
                ui,
                l.pick("Тени регистров GPIO", "GPIO register shadows"),
                &format!("{:?}", fs.gpio_shadow),
                "",
            );
            value(
                ui,
                l.pick("Тени АЦП / PLL", "ADC / PLL shadows"),
                &format!("{:?}", fs.adcpll_shadow),
                "",
            );
        }
        if fi.features & fw_feature::STATS != 0 {
            let ft = &snap.fw_stats;
            separator(
                ui,
                l.pick("Счётчики и флаги прошивки", "Firmware counters & flags"),
            );
            two_columns(
                ui,
                270.0,
                |ui| {
                    count(ui, l.pick("Тики", "Ticks"), u64::from(ft.ticks), false, "");
                    count(
                        ui,
                        l.pick("Запросы EP0 setup", "EP0 setup requests"),
                        u64::from(ft.ep0_setup),
                        false,
                        "",
                    );
                    count(
                        ui,
                        l.pick("Vendor-запросы", "Vendor requests"),
                        u64::from(ft.vendor_req),
                        false,
                        "",
                    );
                    count(
                        ui,
                        l.pick("Стандартные запросы", "Standard requests"),
                        u64::from(ft.std_req),
                        false,
                        "",
                    );
                    value(
                        ui,
                        l.pick("Reset / Suspend / Resume", "Reset / Suspend / Resume"),
                        &format!("{} / {} / {}", ft.reset, ft.suspend, ft.resume),
                        "",
                    );
                    count(
                        ui,
                        l.pick("Макс. время USB ISR, мкс", "Max USB ISR, µs"),
                        u64::from(ft.max_usb_isr),
                        false,
                        "",
                    );
                },
                |ui| {
                    count(
                        ui,
                        l.pick("Таймауты SPI", "SPI timeouts"),
                        u64::from(ft.spi_timeout),
                        true,
                        "",
                    );
                    count(
                        ui,
                        l.pick("Остановки EP0", "EP0 stalls"),
                        u64::from(ft.ep0_stall),
                        true,
                        "",
                    );
                    count(
                        ui,
                        l.pick("Неизвестные запросы", "Unknown requests"),
                        u64::from(ft.unknown_req),
                        true,
                        "",
                    );
                    count(
                        ui,
                        l.pick("Ошибки EEPROM", "EEPROM errors"),
                        u64::from(ft.eeprom_err),
                        true,
                        "",
                    );
                    count(
                        ui,
                        l.pick("Недогрузки EP1", "EP1 underruns"),
                        u64::from(ft.ep1_underrun),
                        true,
                        "",
                    );
                    value(
                        ui,
                        l.pick("Ошибка / самотест", "Error / self-test"),
                        &format!("{} / 0x{:02X}", ft.last_error, ft.self_test),
                        "",
                    );
                    value(
                        ui,
                        l.pick("Флаги / EP1 TXCSR", "Flags / EP1 TXCSR"),
                        &format!("0x{:02X} / 0x{:02X}", ft.flags, ft.ep1_txcsr),
                        "",
                    );
                },
            );
        }
        if fi.features & fw_feature::LOG != 0 {
            egui::CollapsingHeader::new(l.pick("Журнал прошивки", "Firmware log"))
                .id_salt("fw_log")
                .show(ui, |ui| {
                    value(
                        ui,
                        l.pick("Указатель / записи", "Head / entries"),
                        &format!("{} / {}", snap.fw_log.head, snap.fw_log.entries.len()),
                        "",
                    );
                    for entry in &snap.fw_log.entries {
                        value(
                            ui,
                            &format!("{} {}", l.pick("Тик", "Tick"), entry.ticks),
                            &format!(
                                "kind={} code={} arg=0x{:04X}",
                                entry.kind, entry.code, entry.arg
                            ),
                            "",
                        );
                    }
                });
        }
    });
}

fn event_topic(l: Language, topic: u16) -> &'static str {
    match topic {
        0 => l.pick("Служба", "Service"),
        1 => l.pick("Слот", "Slot"),
        2 => l.pick("Приёмник", "Receiver"),
        3 => l.pick("Оповещение", "Alert"),
        4 => l.pick("Прошивка", "Firmware"),
        5 => l.pick("Доступ", "Policy"),
        6 => l.pick("Журнал", "Log"),
        _ => l.pick("Неизвестно", "Unknown"),
    }
}

fn service_events(ui: &mut egui::Ui, ctx: &PageContext<'_>) {
    let l = ctx.lang;
    let events = &ctx.state.events;
    card(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(l.pick("Последние события службы", "Recent service events"))
                    .size(15.0)
                    .strong(),
            );
            badge(
                ui,
                if events.subscribed {
                    l.pick("Подписка активна", "Subscribed")
                } else {
                    l.pick("Нет подписки", "Not subscribed")
                },
                if events.subscribed { SUCCESS } else { MUTED },
                if events.subscribed {
                    SUCCESS_BG
                } else {
                    SURFACE_2
                },
            );
            ui.label(
                RichText::new(format!(
                    "{} {}",
                    l.pick("Событий", "Events"),
                    events.items.len()
                ))
                .size(11.5)
                .color(MUTED),
            );
        });
        ui.add_space(8.0);
        if let Some(err) = &events.error {
            warning_banner(ui, &i18n::localize_message(l, err));
        }
        if events.items.is_empty() {
            ui.label(RichText::new(l.pick("Новых событий нет. Здесь появятся изменения состояния службы, устройства и предупреждения.", "No events yet. Service state, device changes and warnings appear here.")).color(MUTED));
            return;
        }
        // Recent first; details wrap within the page rather than creating a nested
        // horizontal console and another scroll trap.
        for ev in events.items.iter().rev().take(30) {
            ui.push_id(ev.seq, |ui| {
                let (level, fg, bg) = match ev.severity {
                    0 => (l.pick("Информация", "Info"), ACCENT_TEXT, SURFACE_2),
                    1 => (l.pick("Предупреждение", "Warning"), WARNING, WARNING_BG),
                    2 => (l.pick("Ошибка", "Error"), DANGER, DANGER_BG),
                    _ => (l.pick("Неизвестно", "Unknown"), MUTED, SURFACE_2),
                };
                ui.horizontal_wrapped(|ui| {
                    badge(ui, level, fg, bg);
                    ui.label(RichText::new(event_topic(l, ev.topic)).strong());
                    ui.label(
                        RichText::new(format!("#{}", ev.seq))
                            .size(11.0)
                            .color(MUTED),
                    );
                    if ev.slot_id != u16::MAX {
                        ui.label(
                            RichText::new(format!("{} {}", l.pick("слот", "slot"), ev.slot_id))
                                .color(MUTED),
                        );
                    }
                });
                value(
                    ui,
                    l.pick("Код / поколение / флаги", "Code / generation / flags"),
                    &format!("{} / {} / 0x{:X}", ev.code, ev.generation, ev.flags),
                    "",
                );
                if ev.dropped_before {
                    ui.label(
                        RichText::new(l.pick(
                            "Предшествующие события частично потеряны",
                            "Some previous events were dropped",
                        ))
                        .color(WARNING),
                    );
                }
                ui.separator();
            });
        }
    });
}

pub fn show(ui: &mut egui::Ui, ctx: &mut PageContext<'_>) {
    let l = ctx.lang;
    let enhanced = ctx.state.diag.mode.is_enhanced();

    if enhanced && ctx.state.monitor.auto_refresh_due() {
        ctx.refresh_monitor();
    }

    let data = ctx.state.monitor.data.clone();
    let snapshot = data.as_ref().and_then(|d| d.snapshot.as_ref());

    // Keep navigation and actions available at every vertical position.
    page_header(
        ui,
        l.pick("Мониторинг", "Monitoring"),
        l.pick(
            "Состояние приёма и диагностика RSP1",
            "Reception state and RSP1 diagnostics",
        ),
        |ui| {
            if btn_secondary(
                ui,
                l.pick("Обновить", "Refresh"),
                enhanced && !ctx.state.monitor.busy,
                "",
            ) {
                ctx.refresh_monitor();
            }
            if let Some(data) = &data {
                for (caption, ext) in [
                    (l.pick("Экспорт CSV", "Export CSV"), "csv"),
                    (l.pick("Экспорт JSON", "Export JSON"), "json"),
                ] {
                    if btn_secondary(
                        ui,
                        caption,
                        data.snapshot.is_some(),
                        l.pick("Сохранить текущий снимок.", "Save the current snapshot."),
                    ) {
                        ctx.state.export_job = Some(ExportJob {
                            prefix: "monitor".into(),
                            ext: ext.into(),
                            content: if ext == "csv" {
                                panel_domain::diag::monitor_csv(data)
                            } else {
                                panel_domain::diag::monitor_json(data)
                            },
                        });
                    }
                }
            }
        },
    );

    let tester_report = if enhanced && ctx.state.monitor.error.is_none() {
        ctx.state
            .monitor
            .tester_report
            .report(&ctx.state.diag, ctx.state.monitor.selected_slot)
    } else {
        None
    };
    action_row(ui, |ui| {
        if btn_secondary(
            ui,
            l.pick("Копировать отчёт тестировщика", "Copy tester report"),
            tester_report.is_some(),
            l.pick(
                "Копировать версию службы, параметры и прирост счётчиков за 30 с без серийного номера и PID. Включите автообновление.",
                "Copy service version, settings and 30 s counter deltas without serial numbers or PIDs. Enable auto-refresh.",
            ),
        ) {
            if let Some(report) = tester_report {
                ui.ctx().copy_text(report);
                ctx.state.message = Some(panel_domain::state::UiMessage::ok(l.pick(
                    "Отчёт тестировщика скопирован", "Tester report copied",
                )));
            }
        }
    });

    let sections = [
        Section::Overview,
        Section::Receiver,
        Section::Transport,
        Section::Firmware,
        Section::Events,
    ];
    let mut jump = None;
    if ui.available_width() >= 680.0 {
        action_row(ui, |ui| {
            for section in sections {
                if btn_secondary(
                    ui,
                    section.title(l),
                    true,
                    l.pick("Перейти к разделу", "Jump to section"),
                ) {
                    jump = Some(section);
                }
            }
        });
    } else {
        egui::ComboBox::from_id_salt("monitor_jump")
            .width(200.0)
            .selected_text(l.pick("Перейти к разделу…", "Jump to section…"))
            .show_ui(ui, |ui| {
                for section in sections {
                    if ui.selectable_label(false, section.title(l)).clicked() {
                        jump = Some(section);
                    }
                }
            });
    }
    ui.add_space(4.0);
    ui.separator();

    egui::ScrollArea::vertical().id_salt("page-monitor-full").show(ui, |ui| {
        section_title(ui, l, Section::Overview, jump);
        if !enhanced {
            warning_banner(ui, l.pick("Канал диагностики недоступен. Доступны показатели хоста.", "Diagnostics are unavailable. Host metrics remain available."));
            if let Some(reason) = &ctx.state.diag.reason {
                ui.label(RichText::new(i18n::localize_message(l, reason)).size(11.5).color(MUTED));
            }
        } else if let Some(error) = &ctx.state.monitor.error {
            warning_banner(ui, &i18n::localize_message(l, error));
        }
        if enhanced {
            overview(ui, l, data.as_ref(), &ctx.state.monitor);
            ui.add_space(8.0);
            dynamics(ui, l, &ctx.state.monitor);
            ui.add_space(8.0);
        }
        host_resources(ui, l, &ctx.state.service.host);

        section_title(ui, l, Section::Receiver, jump);
        if let Some(data) = &data {
            receiver_slots(ui, ctx, data);
            ui.add_space(8.0);
        } else {
            card(ui, |ui| no_data(ui, l));
        }
        if let Some(s) = snapshot {
            receiver_params(ui, l, s);
            ui.add_space(8.0);
            overload_diagnostics(ui, l, s);
        } else {
            card(ui, |ui| {
                ui.label(RichText::new(l.pick("Параметры радиотракта появятся при выборе приёмника любым приложением.", "RF parameters appear when a receiver is selected by any application.")).color(MUTED));
            });
        }

        section_title(ui, l, Section::Transport, jump);
        if let Some(s) = snapshot {
            stream_counters(ui, l, s);
            ui.add_space(8.0);
            transport_and_dsp(ui, l, s);
        } else {
            card(ui, |ui| no_data(ui, l));
        }

        section_title(ui, l, Section::Firmware, jump);
        if let Some(s) = snapshot { firmware(ui, l, s); }
        else { card(ui, |ui| no_data(ui, l)); }

        section_title(ui, l, Section::Events, jump);
        service_events(ui, ctx);
        ui.add_space(8.0);
        ui.label(RichText::new(l.pick("Прямое управление регистрами, EEPROM и прошивкой — в разделе «Оборудование (L3)».", "Direct register, EEPROM and firmware controls are on the Hardware (L3) page.")).size(11.5).color(MUTED));
    });
}

#[cfg(test)]
mod overload_tests {
    use super::*;
    use panel_domain::diag::OverloadStatsView;

    #[test]
    fn attenuation_advice_matches_manual_and_automatic_gain() {
        let mut o = OverloadStatsView {
            state: overload_state::HIGH_INPUT,
            ..Default::default()
        };
        assert!(overload_advice(Language::Ru, &o).contains("АРУ выключена"));
        assert!(overload_advice(Language::En, &o).contains("AGC is off"));
        o.agc_mode = 1;
        assert!(overload_advice(Language::En, &o).contains("AGC is enabled"));
        o.flags = overload_flag::GAIN_AT_LIMIT;
        assert!(overload_advice(Language::En, &o).contains("IF attenuation"));
        o.state = overload_state::ADC_CLIP;
        assert!(overload_advice(Language::Ru, &o).contains("Увеличьте ослабление"));
        assert!(overload_advice(Language::En, &o).contains("Increase gain reduction"));
    }
}
