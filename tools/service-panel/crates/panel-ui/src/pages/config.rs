//! Страница «Настройки службы»: notch.conf и уровень логирования (L1).

use eframe::egui::{self, RichText};

use crate::i18n::{self, Language};
use crate::pages::PageContext;
use crate::theme::{LOG_TEXT, MUTED, SUCCESS, SURFACE, TEXT, WARNING, WARNING_BG};
use crate::widgets::{
    badge, btn_danger, btn_primary, btn_secondary, card, card_header, card_title, console_frame,
    field_w, hint_text, kv_block_t, kv_t, page_header, two_columns, warning_banner,
};
use panel_domain::config::ConfigDraft;
use panel_domain::diag::DiagRequest;
use panel_domain::state::UiMessage;

pub fn show(ui: &mut egui::Ui, ctx: &mut PageContext<'_>) {
    let l = ctx.lang;
    let diag = ctx.state.diag.clone();
    let enhanced = diag.mode.is_enhanced();
    let can_load = diag.capabilities.config_snapshot();
    let can_apply = diag.capabilities.config_apply();

    if enhanced && can_load && ctx.state.config.auto_load_due() {
        ctx.load_config();
    }

    egui::ScrollArea::vertical()
        .id_salt("page-config")
        .show(ui, |ui| {
            page_header(
                ui,
                l.pick("Настройки службы", "Service settings"),
                l.pick(
                    "Файл notch.conf и уровень логирования: проверка и запись в службу (уровень доступа L1)",
                    "notch.conf and logging level: validate and write to the service (access level L1)",
                ),
                |ui| {
                    if btn_secondary(
                        ui,
                        l.pick("Обновить из службы", "Reload from service"),
                        can_load && !ctx.state.config.busy,
                        l.pick(
                            "Перечитать текущие параметры из службы",
                            "Reload current parameters from the service",
                        ),
                    ) {
                        ctx.load_config();
                    }
                },
            );

            if !enhanced {
                card(ui, |ui| {
                    card_title(
                        ui,
                        l.pick("Канал диагностики недоступен", "Diagnostics channel unavailable"),
                        Some(l.pick("Базовый режим", "Basic mode")),
                    );
                    ui.label(
                        RichText::new(l.pick(
                            "Для изменения настроек нужна служба OpenRSP с каналом v2 и уровень доступа L1. В базовом режиме доступны только служба, реестр, файловый журнал и API.",
                            "Changing settings requires the OpenRSP service with the v2 channel and access level L1. In basic mode only the service, registry, file log and API are available.",
                        ))
                        .size(12.0)
                        .color(MUTED),
                    );
                    if let Some(reason) = &diag.reason {
                        ui.label(RichText::new(i18n::localize_message(l, reason)).size(11.5).color(MUTED));
                    }
                });
                return;
            }
            if !can_apply {
                card(ui, |ui| {
                    warning_banner(
                        ui,
                        if !diag.capabilities.l1_allowed() {
                            l.pick(
                                "Режим просмотра. Для записи перезапустите панель от имени администратора.",
                                "Read-only mode. Restart the panel as administrator to apply changes.",
                            )
                        } else {
                            l.pick(
                                "Служба не поддерживает запись настроек.",
                                "This service does not support applying settings.",
                            )
                        },
                    );
                });
                ui.add_space(10.0);
            }

            if let Some(msg) = ctx.state.config.message.clone() {
                banner(ui, l, &msg);
                ui.add_space(8.0);
            }

            card(ui, |ui| {
                card_title(
                    ui,
                    l.pick("Параметры службы", "Service information"),
                    Some(l.pick(
                        "Только чтение — эти значения сообщает служба",
                        "Read-only — reported by the service",
                    )),
                );
                if let Some(snap) = &ctx.state.config.snapshot {
                    kv_t(
                        ui,
                        l.pick("Набор прошивки", "Firmware set"),
                        &snap.firmware_set,
                        l.pick(
                            "Имя активного набора прошивок, который использует служба",
                            "Name of the active firmware set used by the service",
                        ),
                    );
                    kv_path(
                        ui,
                        l,
                        l.pick("Каталог прошивки", "Firmware directory"),
                        &snap.firmware_dir,
                        l.pick(
                            "Основной каталог, откуда служба загружает прошивки",
                            "Main directory from which the service loads firmware",
                        ),
                    );
                    kv_path(
                        ui,
                        l,
                        l.pick("Свой каталог прошивки", "Custom firmware directory"),
                        &snap.own_firmware_dir,
                        l.pick(
                            "Каталог с пользовательскими прошивками (переопределяет основной)",
                            "Directory with custom firmware (overrides the main directory)",
                        ),
                    );
                    kv_path(
                        ui,
                        l,
                        l.pick("Файл настроек notch", "Notch configuration file"),
                        &snap.notch_config_path,
                        l.pick(
                            "Путь к файлу notch.conf, из которого читаются фильтры",
                            "Path to the notch.conf file used for filter settings",
                        ),
                    );
                    kv_t(
                        ui,
                        l.pick("Уровень логирования", "Log level"),
                        &i18n::log_level_label(l, snap.log_level),
                        l.pick(
                            "Текущий уровень подробности файлового журнала службы",
                            "Current verbosity level of the service file log",
                        ),
                    );
                    let notch_tip = l.pick(
                        "Включён ли notch-банк, число линий (offset/rf), ширина полосы и версия настроек",
                        "Whether the notch bank is enabled, line counts (offset/rf), bandwidth and settings epoch",
                    );
                    kv_t(
                        ui,
                        l.pick("Текущий набор фильтров", "Current notch set"),
                        &format!(
                            "{} · {} {} (offset {}, rf {}) · {} {} · epoch {}",
                            if snap.notch.enabled {
                                l.pick("вкл", "on")
                            } else {
                                l.pick("выкл", "off")
                            },
                            l.pick("линий", "lines"),
                            snap.notch.line_count(),
                            snap.notch.offsets_hz.len(),
                            snap.notch.rf_hz.len(),
                            l.pick("полоса", "bandwidth"),
                            snap.notch.bandwidth_hz,
                            snap.notch.epoch
                        ),
                        notch_tip,
                    );
                    ui.add_space(4.0);
                    hint_text(
                        ui,
                        l.pick(
                            "Значения в этой плитке только для чтения; изменения делаются в редакторе ниже.",
                            "Values in this tile are read-only; edit them in the editor below.",
                        ),
                    );
                } else {
                    ui.label(
                        RichText::new(l.pick(
                            "Снимок настроек ещё не загружен",
                            "Configuration snapshot not loaded yet",
                        ))
                        .size(12.0)
                        .color(MUTED),
                    );
                }
            });
            ui.add_space(12.0);

            let Some(draft) = ctx.state.config.draft.clone() else {
                return;
            };
            let mut edited = draft.clone();
            let busy = ctx.state.config.busy;
            let dirty = ctx.state.config.dirty;
            let mut validate = false;
            let mut apply = false;
            let mut restore = false;
            let mut reload = false;
            let mut revert = false;
            let mut changed = false;

            card(ui, |ui| {
                card_header(
                    ui,
                    l.pick("Редактор настроек", "Settings editor"),
                    Some(l.pick(
                        "Служба проверит изменения перед записью в файл",
                        "The service validates changes before writing the file",
                    )),
                    |ui| {
                        if dirty {
                            badge(
                                ui,
                                l.pick("есть несохранённые изменения", "unsaved changes"),
                                WARNING,
                                WARNING_BG,
                            );
                        }
                    },
                );
                let fw = ((ui.available_width() - 32.0) / 3.0).clamp(150.0, 280.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    field_w(
                        ui,
                        fw,
                        l.pick("Уровень логирования службы", "Service log level"),
                        l.pick(
                            "0 — вывод отключён; 1 — подробный; 2 — предупреждения; 3 — ошибки; 4 — сообщения",
                            "0 — off; 1 — debug; 2 — warnings; 3 — errors; 4 — messages",
                        ),
                        |ui| {
                            egui::ComboBox::from_id_salt("log_level")
                                .width(fw)
                                .selected_text(i18n::log_level_label(l, edited.log_level))
                                .show_ui(ui, |ui| {
                                    for level in 0..=4u8 {
                                        let text = i18n::log_level_label(l, level);
                                        if ui
                                            .selectable_value(&mut edited.log_level, level, text)
                                            .changed()
                                        {
                                            changed = true;
                                        }
                                    }
                                });
                        },
                    );
                    field_w(
                        ui,
                        fw,
                        l.pick("Полоса, Гц", "Bandwidth, Hz"),
                        l.pick(
                            "Ширина каждой подавляемой полосы в герцах (обычно 100 Гц)",
                            "Width of each suppressed band in hertz (usually 100 Hz)",
                        ),
                        |ui| {
                            if ui
                                .add_sized(
                                    [fw, 30.0],
                                    egui::TextEdit::singleline(&mut edited.bandwidth_hz),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                        },
                    );
                    field_w(
                        ui,
                        fw,
                        l.pick("Notch-фильтр", "Notch filter"),
                        l.pick(
                            "Включить или отключить все узкополосные фильтры сразу",
                            "Enable or disable all notch filters at once",
                        ),
                        |ui| {
                            if ui
                                .checkbox(
                                    &mut edited.enabled,
                                    l.pick("Notch-банк включён", "Notch bank enabled"),
                                )
                                .on_hover_text(l.pick(
                                    "Включить или отключить все узкополосные фильтры сразу",
                                    "Enable or disable all notch filters at once",
                                ))
                                .changed()
                            {
                                changed = true;
                            }
                        },
                    );
                });
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if btn_secondary(
                        ui,
                        l.pick("Проверить без записи", "Check without saving"),
                        can_apply && !busy,
                        l.pick(
                            "Отправить настройки в службу для проверки, ничего не записывая (dry-run)",
                            "Send settings to the service for validation without writing anything (dry run)",
                        ),
                    ) {
                        validate = true;
                    }
                    if btn_secondary(
                        ui,
                        l.pick("Перечитать файл", "Reload file"),
                        diag.capabilities.notch_reload() && !busy,
                        l.pick(
                            "Попросить службу перечитать notch.conf с диска",
                            "Ask the service to reload notch.conf from disk",
                        ),
                    ) {
                        reload = true;
                    }
                    if btn_secondary(
                        ui,
                        l.pick("Вернуть черновик", "Revert changes"),
                        dirty && !busy,
                        l.pick(
                            "Вернуть поля к последнему загруженному снимку. Доступно только при наличии изменений",
                            "Reset fields to the last loaded snapshot. Enabled only when there are changes",
                        ),
                    ) {
                        revert = true;
                    }
                    if busy {
                        ui.spinner();
                        ui.label(
                            RichText::new(l.pick("выполняется…", "working…"))
                                .size(11.5)
                                .color(MUTED),
                        );
                    }
                });
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    let confirm_id = ui.scope_id().with("config_restore_confirm");
                    let mut confirm = ui
                        .memory(|m| m.data.get_temp::<bool>(confirm_id).unwrap_or(false));
                    if confirm {
                        if btn_danger(
                            ui,
                            l.pick("Подтвердить сброс", "Confirm reset"),
                            can_apply && !busy,
                            l.pick(
                                "Файл notch.conf будет перезаписан встроенными настройками",
                                "notch.conf will be overwritten with built-in defaults",
                            ),
                        ) {
                            restore = true;
                            confirm = false;
                        }
                        if btn_secondary(
                            ui,
                            l.pick("Отмена", "Cancel"),
                            true,
                            l.pick("Отменить сброс", "Cancel the reset"),
                        ) {
                            confirm = false;
                        }
                    } else if btn_danger(
                        ui,
                        l.pick("Сбросить к встроенным", "Reset to defaults"),
                        can_apply && !busy,
                        l.pick(
                            "Заменить файл встроенными настройками. Потребуется подтверждение",
                            "Replace the file with built-in defaults. Confirmation required",
                        ),
                    ) {
                        confirm = true;
                    }
                    ui.memory_mut(|m| m.data.insert_temp(confirm_id, confirm));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if btn_primary(
                            ui,
                            l.pick("Записать и применить", "Save and apply"),
                            can_apply && !busy,
                            l.pick(
                                "Сохранить файл и применить настройки в работающей службе (уровень доступа L1)",
                                "Write the file and apply settings in the running service (access level L1)",
                            ),
                        ) {
                            apply = true;
                        }
                    });
                });
                if changed {
                    ui.label(
                        RichText::new(l.pick(
                            "Черновик изменён — нажмите «Проверить без записи» или «Записать и применить».",
                            "Draft changed — click “Check without saving” or “Save and apply”.",
                        ))
                        .size(11.0)
                        .color(MUTED),
                    );
                }
                ui.add_space(8.0);
                ui.label(
                    RichText::new(l.pick(
                        "offset_hz — смещения относительно центральной частоты (Гц), rf_hz — абсолютные частоты (Гц). Одно значение в строке; допускаются запятые, пробелы и комментарии «#».",
                        "offset_hz — offsets from the centre frequency (Hz), rf_hz — absolute frequencies (Hz). One value per line; commas, spaces and “#” comments are allowed.",
                    ))
                    .size(11.0)
                    .color(MUTED),
                );
                ui.add_space(4.0);
                let mut offsets_changed = false;
                let mut rf_changed = false;
                two_columns(
                    ui,
                    330.0,
                    |ui| {
                        let tip = l.pick(
                            "Частоты помех относительно центральной частоты приёма. Например, 0 — центр, 50000 — на 50 кГц выше",
                            "Interference offsets from the centre frequency. For example, 0 is centre, 50000 is 50 kHz above",
                        );
                        ui.label(
                            RichText::new(l.pick("Смещения (offset_hz), Гц", "Offsets (offset_hz), Hz"))
                                .size(12.0)
                                .color(MUTED),
                        )
                        .on_hover_text(tip);
                        hint_text(ui, tip);
                        if ui
                            .add(
                                egui::TextEdit::multiline(&mut edited.offsets_text)
                                    .desired_rows(10)
                                    .desired_width(f32::INFINITY)
                                    .hint_text(l.pick("одно значение в строке…", "one value per line…"))
                                    .code_editor(),
                            )
                            .on_hover_text(tip)
                            .changed()
                        {
                            offsets_changed = true;
                        }
                    },
                    |ui| {
                        let tip = l.pick(
                            "Абсолютные частоты помех от нуля, Гц. Удобно для фиксированных частот, например 433920000",
                            "Absolute interference frequencies from zero, Hz. Useful for fixed frequencies such as 433920000",
                        );
                        ui.label(
                            RichText::new(l.pick("Частоты (rf_hz), Гц", "Frequencies (rf_hz), Hz"))
                                .size(12.0)
                                .color(MUTED),
                        )
                        .on_hover_text(tip);
                        hint_text(ui, tip);
                        if ui
                            .add(
                                egui::TextEdit::multiline(&mut edited.rf_text)
                                    .desired_rows(10)
                                    .desired_width(f32::INFINITY)
                                    .hint_text(l.pick("одно значение в строке…", "one value per line…"))
                                    .code_editor(),
                            )
                            .on_hover_text(tip)
                            .changed()
                        {
                            rf_changed = true;
                        }
                    },
                );
                changed |= offsets_changed || rf_changed;
                let (oc, rc) = edited.line_counts();
                ui.label(
                    RichText::new(l.fmt(
                        || {
                            format!(
                                "Строк: offset_hz {oc}, rf_hz {rc}; всего {} (максимум 1024)",
                                oc + rc
                            )
                        },
                        || {
                            format!(
                                "Lines: offset_hz {oc}, rf_hz {rc}; total {} (max 1024)",
                                oc + rc
                            )
                        },
                    ))
                    .size(11.5)
                    .color(MUTED),
                )
                .on_hover_text(l.pick(
                    "Служба принимает не более 1024 линий notch-фильтров",
                    "The service accepts at most 1024 notch lines",
                ));
            });
            ui.add_space(12.0);

            card(ui, |ui| {
                card_title(
                    ui,
                    l.pick("Предпросмотр notch.conf", "notch.conf preview"),
                    Some(l.pick(
                        "Так будет выглядеть файл после сохранения · только чтение",
                        "This is how the file will look after saving · read-only",
                    )),
                );
                let preview = match edited.to_edit(true) {
                    Ok(edit) => preview_text(&edit),
                    Err(e) => format!("# {}: {e}", l.pick("ошибка проверки", "validation error")),
                };
                console_frame(ui, |ui| {
                    egui::ScrollArea::both()
                        .max_height(220.0)
                        .id_salt("notch_preview")
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(preview.as_str())
                                    .monospace()
                                    .size(11.5)
                                    .color(LOG_TEXT),
                            )
                            .on_hover_text(l.pick(
                                "Предпросмотр содержимого notch.conf, который будет записан",
                                "Preview of the notch.conf contents that will be written",
                            ));
                        });
                });
                if let Err(e) = edited.to_edit(true) {
                    ui.label(
                        RichText::new(l.fmt(
                            || format!("Проверка: {e}"),
                            || format!("Validation: {e}"),
                        ))
                        .size(12.0)
                        .color(WARNING),
                    );
                } else {
                    ui.label(
                        RichText::new(l.pick("Проверка: ошибок нет", "Validation: no errors"))
                            .size(12.0)
                            .color(SUCCESS),
                    );
                }
            });

            if changed {
                ctx.state.config.draft = Some(edited.clone());
                ctx.state.config.dirty = true;
            }
            if revert {
                if let Some(snap) = &ctx.state.config.snapshot {
                    ctx.state.config.draft = Some(ConfigDraft::from_snapshot(snap));
                    ctx.state.config.dirty = false;
                }
            }
            if validate {
                if let Ok(edit) = edited.to_edit(true) {
                    if ctx.state.config.begin() {
                        ctx.diag_request(DiagRequest::ValidateConfig(edit));
                    }
                } else if let Some(d) = ctx.state.config.draft.clone() {
                    if let Err(e) = d.to_edit(true) {
                        ctx.state.config.note(UiMessage::err(e));
                    }
                }
            }
            if apply {
                match edited.to_edit(false) {
                    Ok(edit) => {
                        if ctx.state.config.begin() {
                            ctx.diag_request(DiagRequest::ApplyConfig(edit));
                        }
                    }
                    Err(e) => ctx.state.config.note(UiMessage::err(e)),
                }
            }
            if restore && ctx.state.config.begin() {
                let keep_level = Some(edited.log_level);
                ctx.diag_request(DiagRequest::ApplyConfig(ConfigDraft::restore_defaults(
                    keep_level, false,
                )));
            }
            if reload && ctx.state.config.begin() {
                ctx.diag_request(DiagRequest::ReloadNotch);
            }
        });
}

fn kv_path(ui: &mut egui::Ui, l: Language, label: &str, value: &str, tip: &str) {
    kv_block_t(
        ui,
        label,
        if value.is_empty() {
            l.pick("не задано", "not set")
        } else {
            value
        },
        tip,
    );
}

fn preview_text(edit: &panel_domain::config::ConfigEdit) -> String {
    let mut s = String::from("# OpenRSP notch bank configuration\n");
    s += &format!("enabled = {}\n", if edit.enabled { 1 } else { 0 });
    s += &format!("bandwidth_hz = {}\n", edit.bandwidth_hz);
    for v in &edit.offsets_hz {
        s += &format!("offset_hz = {v}\n");
    }
    for v in &edit.rf_hz {
        s += &format!("rf_hz = {v}\n");
    }
    s
}

fn banner(ui: &mut egui::Ui, l: Language, msg: &UiMessage) {
    let color = if msg.ok { SUCCESS } else { WARNING };
    egui::Frame::new()
        .fill(SURFACE)
        .stroke(egui::Stroke::new(1.0, color))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                badge(
                    ui,
                    if msg.ok {
                        l.pick("OK", "OK")
                    } else {
                        l.pick("Ошибка", "Error")
                    },
                    color,
                    SURFACE,
                );
                ui.label(
                    RichText::new(i18n::localize_message(l, &msg.text))
                        .size(12.0)
                        .color(TEXT),
                )
                .on_hover_text(l.pick(
                    "Результат последнего действия с настройками",
                    "Result of the last settings action",
                ));
            });
        });
}
