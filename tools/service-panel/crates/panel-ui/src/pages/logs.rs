//! Страница «Журнал»: кольцо LogRing (v2) с фильтрами, поиском и паузой.

use eframe::egui::{self, RichText};

use crate::i18n;
use crate::pages::PageContext;
use crate::theme::{DANGER, DANGER_BG, LOG_TEXT, MUTED, SURFACE, WARNING, WARNING_BG};
use crate::widgets::{
    badge, btn_secondary, card, console_frame, field_w, fmt_count, hint_text, page_header,
};

fn log_filter(state: &panel_domain::state::LogsState) -> panel_domain::diag::LogFilter {
    panel_domain::diag::LogFilter::new(
        state.min_level,
        state.component_mask(),
        state.slot_filter,
        &state.search,
    )
}

pub fn show(ui: &mut egui::Ui, ctx: &mut PageContext<'_>) {
    let l = ctx.lang;
    let diag = ctx.state.diag.clone();
    let enhanced = diag.mode.is_enhanced();
    let busy = ctx.state.logs.busy;
    let follow = ctx.state.logs.follow && !ctx.state.logs.paused;

    if enhanced && follow && !busy {
        // Троттлинг ~700 мс: не опрашивать журнал на каждом кадре.
        ctx.logs_throttle(std::time::Duration::from_millis(700));
    }

    page_header(
        ui,
        l.pick("Журнал", "Log"),
        l.pick(
            "Сообщения службы из кольцевого буфера: фильтры, поиск и пауза",
            "Service messages from the ring buffer: filters, search and pause",
        ),
        |ui| {
            if btn_secondary(
                ui,
                l.pick("Обновить", "Refresh"),
                enhanced,
                l.pick("Запросить новые записи журнала", "Request new log entries"),
            ) {
                ctx.refresh_logs();
            }
            if btn_secondary(
                ui,
                l.pick("Экспорт CSV", "Export CSV"),
                enhanced && !ctx.state.logs.entries.is_empty(),
                l.pick(
                    "Сохранить показанные записи (с учётом фильтров) в файл CSV",
                    "Save the displayed entries (respecting filters) to a CSV file",
                ),
            ) {
                // Экспортируем те же записи, что видны при отрисовке: общий
                // доменный фильтр исключает расхождение логики списка и CSV.
                let filter = log_filter(&ctx.state.logs);
                let visible: Vec<_> = ctx
                    .state
                    .logs
                    .entries
                    .iter()
                    .filter(|e| filter.matches(e))
                    .cloned()
                    .collect();
                let level_label = |level: u8| i18n::level_label(l, level).to_string();
                let component_label =
                    |component: u16| i18n::component_label(l, component).to_string();
                ctx.state.export_job = Some(panel_domain::state::ExportJob {
                    prefix: "logring".into(),
                    ext: "csv".into(),
                    content: panel_domain::diag::logs_csv(&visible, level_label, component_label),
                });
            }
            let mut new_paused = ctx.state.logs.paused;
            ui.selectable_value(&mut new_paused, false, l.pick("Следовать", "Live"))
                .on_hover_text(l.pick(
                    "Показывать новые сообщения автоматически",
                    "Show new messages automatically",
                ));
            ui.selectable_value(&mut new_paused, true, l.pick("Пауза", "Pause"))
                .on_hover_text(l.pick(
                    "Остановить автоматическое обновление списка",
                    "Stop updating the list automatically",
                ));
            if new_paused != ctx.state.logs.paused {
                ctx.state.logs.paused = new_paused;
                if !new_paused {
                    ctx.state.logs.follow = true;
                }
            }
        },
    );

    if !enhanced {
        card(ui, |ui| {
            ui.label(
                RichText::new(l.pick(
                    "Канал диагностики недоступен (базовый режим): используйте файловый журнал на странице «Служба».",
                    "Diagnostics channel unavailable (basic mode): use the file log on the Service page.",
                ))
                .size(12.0)
                .color(MUTED),
            );
        });
        return;
    }

    card(ui, |ui| {
        hint_text(
            ui,
            l.pick(
                "Фильтры применяются к кольцевому буферу службы и к отображаемому списку: уровень, текст, слот и компоненты.",
                "Filters apply to the service ring buffer and to the visible list: level, text, slot and components.",
            ),
        );
        ui.add_space(6.0);
        let fw = ((ui.available_width() - 16.0) / 4.0).clamp(120.0, 260.0);
        let wide = (fw * 2.0 + 16.0).min(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            field_w(
                ui,
                fw,
                l.pick("Код уровня ≥", "Level code ≥"),
                l.pick(
                    "Фильтр по числовому коду: 1 — подробный, 2 — предупреждение, 3 — ошибка, 4 — сообщение",
                    "Filter by numeric code: 1 debug, 2 warning, 3 error, 4 info",
                ),
                |ui| {
                    egui::ComboBox::from_id_salt("log_min_level")
                        .width(fw)
                        .selected_text(if ctx.state.logs.min_level == 0 {
                            l.pick("все", "all").to_string()
                        } else {
                            i18n::level_label(l, ctx.state.logs.min_level).to_string()
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut ctx.state.logs.min_level,
                                0,
                                l.pick("все", "all"),
                            );
                            ui.selectable_value(
                                &mut ctx.state.logs.min_level,
                                1,
                                l.pick("1 · подробный", "1 · debug"),
                            );
                            ui.selectable_value(
                                &mut ctx.state.logs.min_level,
                                2,
                                l.pick("2 · предупреждение", "2 · warning"),
                            );
                            ui.selectable_value(
                                &mut ctx.state.logs.min_level,
                                3,
                                l.pick("3 · ошибка", "3 · error"),
                            );
                            ui.selectable_value(
                                &mut ctx.state.logs.min_level,
                                4,
                                l.pick("4 · сообщение", "4 · info"),
                            );
                        });
                },
            );
            field_w(
                ui,
                wide,
                l.pick("Поиск", "Search"),
                l.pick(
                    "Фильтр по части текста сообщения",
                    "Filter by part of the message text",
                ),
                |ui| {
                    ui.add_sized(
                        [wide, 30.0],
                        egui::TextEdit::singleline(&mut ctx.state.logs.search)
                            .hint_text(l.pick("поиск по тексту…", "search text…")),
                    )
                    .on_hover_text(l.pick(
                        "Фильтр по части текста сообщения",
                        "Filter by part of the message text",
                    ));
                },
            );
            field_w(
                ui,
                fw,
                l.pick("Слот", "Slot"),
                l.pick(
                    "Показывать сообщения одного слота или всех",
                    "Show messages for one slot or all",
                ),
                |ui| {
                    ui.horizontal(|ui| {
                        let mut all_slots = ctx.state.logs.slot_filter == 0xFFFF;
                        if ui
                            .checkbox(&mut all_slots, l.pick("все", "all"))
                            .on_hover_text(l.pick(
                                "Показывать сообщения всех слотов (снять — выбрать номер слота)",
                                "Show messages for all slots (clear to choose a slot number)",
                            ))
                            .changed()
                        {
                            ctx.state.logs.slot_filter = if all_slots { 0xFFFF } else { 0 };
                        }
                        if !all_slots {
                            ui.add_sized(
                                [70.0, 30.0],
                                egui::DragValue::new(&mut ctx.state.logs.slot_filter).range(0..=15),
                            )
                            .on_hover_text(l.pick(
                                "Номер слота приёмника (обычно 0)",
                                "Receiver slot number (usually 0)",
                            ));
                        }
                    });
                },
            );
        });
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(l.pick("Компоненты:", "Components:"))
                    .size(11.5)
                    .color(MUTED),
            )
            .on_hover_text(l.pick(
                "Если ни один компонент не выбран, показываются сообщения всех источников",
                "If no component is selected, messages from all sources are shown",
            ));
            ui.checkbox(
                &mut ctx.state.logs.component_service,
                l.pick("служба", "service"),
            )
            .on_hover_text(l.pick(
                "Сообщения самой службы SDRplayAPIService",
                "Messages from SDRplayAPIService itself",
            ));
            ui.checkbox(
                &mut ctx.state.logs.component_device,
                l.pick("приёмник", "receiver"),
            )
            .on_hover_text(l.pick(
                "Сообщения, связанные с приёмником",
                "Messages related to the receiver",
            ));
            ui.checkbox(
                &mut ctx.state.logs.component_client,
                l.pick("приложение", "client"),
            )
            .on_hover_text(l.pick(
                "Сообщения обращающегося приложения",
                "Messages from the client application",
            ));
        });
        ui.add_space(8.0);
        if let Some(err) = &ctx.state.logs.error {
            ui.label(
                RichText::new(i18n::localize_message(l, err))
                    .size(11.5)
                    .color(DANGER),
            )
            .on_hover_text(l.pick(
                "Ошибка последнего запроса журнала",
                "Error from the last log request",
            ));
        }
        ui.label(
            RichText::new(l.fmt(
                || {
                    format!(
                        "Записей: {} · переполнение кольца: {}",
                        fmt_count(ctx.state.logs.entries.len() as u64),
                        fmt_count(u64::from(ctx.state.logs.dropped))
                    )
                },
                || {
                    format!(
                        "Entries: {} · ring overflow: {}",
                        fmt_count(ctx.state.logs.entries.len() as u64),
                        fmt_count(u64::from(ctx.state.logs.dropped))
                    )
                },
            ))
            .size(11.5)
            .color(MUTED),
        )
        .on_hover_text(l.pick(
            "Сколько записей загружено и сколько служба не смогла сохранить из-за переполнения",
            "Loaded entries and messages lost due to ring overflow",
        ));
        hint_text(
            ui,
            l.pick(
                "Счётчик показывает загруженные записи и потери из-за переполнения кольцевого буфера службы.",
                "The counter shows loaded entries and messages lost due to service ring-buffer overflow.",
            ),
        );
        ui.add_space(6.0);
        let filter = log_filter(&ctx.state.logs);
        console_frame(ui, |ui| {
            egui::ScrollArea::both()
                .max_height(420.0)
                .id_salt("logring")
                .stick_to_bottom(follow)
                .show(ui, |ui| {
                    let mut shown = 0usize;
                    for e in &ctx.state.logs.entries {
                        if !filter.matches(e) {
                            continue;
                        }
                        shown += 1;
                        let (level_fg, level_bg) = match e.level {
                            3 => (DANGER, DANGER_BG),
                            2 => (WARNING, WARNING_BG),
                            _ => (LOG_TEXT, SURFACE),
                        };
                        let slot = if e.slot_id == 0xFFFF {
                            String::new()
                        } else {
                            format!(" · {} {}", l.pick("слот", "slot"), e.slot_id)
                        };
                        let line_tip = l.pick(
                            "Запись журнала: порядковый номер, уровень, компонент, слот и текст сообщения",
                            "Log entry: sequence number, level, component, slot and message text",
                        );
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format!("#{}", e.seq))
                                    .monospace()
                                    .size(11.0)
                                    .color(MUTED),
                            )
                            .on_hover_text(line_tip);
                            badge(ui, i18n::level_label(l, e.level), level_fg, level_bg);
                            ui.label(
                                RichText::new(format!(
                                    "{}{}: {}",
                                    i18n::component_label(l, e.component),
                                    slot,
                                    e.text
                                ))
                                .monospace()
                                .size(11.5)
                                .color(LOG_TEXT),
                            )
                            .on_hover_text(line_tip);
                        });
                    }
                    if shown == 0 {
                        ui.label(
                            RichText::new(l.pick("(нет записей)", "(no entries)"))
                                .monospace()
                                .size(11.5)
                                .color(MUTED),
                        );
                    }
                });
        });
    });
}
