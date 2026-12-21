//! Страница «Служба»: состояние, журнал и конфигурация SDRplayAPIService.

use eframe::egui::{self, RichText};

use crate::i18n;
use crate::pages::PageContext;
use crate::theme::{
    DANGER, DANGER_BG, LOG_TEXT, MUTED, SUCCESS, SUCCESS_BG, SURFACE, TEXT, WARNING, WARNING_BG,
};
use crate::widgets::{
    action_row, badge, btn_danger, btn_primary, btn_secondary, card, card_header, card_title,
    console_frame, dot, fmt_bytes, fmt_uptime, hint_text, kv_block_t, kv_t, metric_t, page_header,
    two_cards, warning_banner,
};
use panel_domain::capabilities::ServiceMode;
use panel_domain::diag::DiagRequest;
use panel_domain::messages::ActionCmd;

pub fn show(ui: &mut egui::Ui, ctx: &mut PageContext<'_>) {
    let l = ctx.lang;
    let mut start = false;
    let mut stop = false;
    let mut restart = false;
    let mut continue_ = false;
    let mut refresh_log = false;
    let mut configure_log_default = false;
    let mut auto_refresh = ctx.state.auto_refresh;
    let diag = ctx.state.diag.clone();

    egui::ScrollArea::vertical()
        .id_salt("page-service")
        .show(ui, |ui| {
            let state = &*ctx.state;
            let svc = &state.service;
            let action_busy = state.action_busy;
            let state_code = svc.status.as_ref().ok().map(|s| s.state_code);
            let running = state_code == Some(4);
            let paused = state_code == Some(7);
            let transitional = matches!(state_code, Some(2 | 3 | 5 | 6));

            page_header(
                ui,
                l.pick("Служба", "Service"),
                l.pick(
                    "Состояние службы SDRplayAPIService и основные действия",
                    "SDRplayAPIService status and basic actions",
                ),
                |ui| {
                    if btn_secondary(
                        ui,
                        l.pick("Обновить", "Refresh"),
                        true,
                        l.pick(
                            "Запросить актуальные сведения о службе и перечитать файловый журнал",
                            "Fetch current service information and re-read the file log",
                        ),
                    ) {
                        refresh_log = true;
                    }
                    ui.checkbox(&mut auto_refresh, l.pick("Автообновление", "Auto-refresh"))
                        .on_hover_text(l.pick(
                            "Обновлять состояние службы и файловый журнал каждую секунду",
                            "Refresh service status and the file log every second",
                        ));
                },
            );

            card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let (state_color, badge_bg, state_text) = match &svc.status {
                        Ok(s) => {
                            let c = match s.state_code {
                                4 => SUCCESS,
                                1 => DANGER,
                                _ => WARNING,
                            };
                            let b = match s.state_code {
                                4 => SUCCESS_BG,
                                1 => DANGER_BG,
                                _ => WARNING_BG,
                            };
                            let t = i18n::service_state_label(l, s.state_code).unwrap_or(s.state);
                            (c, b, t.to_string())
                        }
                        Err(_) => (
                            DANGER,
                            DANGER_BG,
                            l.pick("нет данных", "No data").to_string(),
                        ),
                    };
                    dot(ui, state_color);
                    ui.label(
                        RichText::new("SDRplayAPIService")
                            .size(16.0)
                            .strong()
                            .color(TEXT),
                    )
                    .on_hover_text(l.pick("Имя службы Windows", "Windows service name"));
                    badge(ui, &state_text, state_color, badge_bg);
                    if let Ok(s) = &svc.status {
                        if s.pid != 0 {
                            ui.label(
                                RichText::new(format!("PID {}", s.pid))
                                    .size(12.0)
                                    .color(MUTED),
                            )
                            .on_hover_text(l.pick(
                                "Идентификатор процесса службы в Windows",
                                "Service process identifier in Windows",
                            ));
                        }
                    }
                });
                ui.add_space(6.0);
                action_row(ui, |ui| {
                        if transitional {
                            ui.spinner();
                            ui.label(
                                RichText::new(l.pick("Смена состояния…", "Transition…"))
                                    .size(11.5)
                                    .color(MUTED),
                            );
                        }
                        if paused {
                            if btn_danger(
                                ui,
                                l.pick("Остановить", "Stop service"),
                                !action_busy && svc.control_access.stop,
                                l.pick(
                                    "Остановить службу. Программы, использующие приёмник, потеряют с ним связь",
                                    "Stop the service. Applications using the receiver will lose access",
                                ),
                            ) {
                                stop = true;
                            }
                            if btn_secondary(
                                ui,
                                l.pick("Продолжить", "Resume service"),
                                !action_busy && svc.control_access.resume,
                                l.pick(
                                    "Снять паузу (SERVICE_CONTROL_CONTINUE)",
                                    "Resume the service (SERVICE_CONTROL_CONTINUE)",
                                ),
                            ) {
                                continue_ = true;
                            }
                        } else if running {
                            if btn_danger(
                                ui,
                                l.pick("Остановить", "Stop service"),
                                !action_busy && svc.control_access.stop,
                                l.pick(
                                    "Остановить службу. Программы, использующие приёмник, потеряют с ним связь",
                                    "Stop the service. Applications using the receiver will lose access",
                                ),
                            ) {
                                stop = true;
                            }
                            if btn_primary(
                                ui,
                                l.pick("Перезапустить", "Restart service"),
                                !action_busy && svc.control_access.start && svc.control_access.stop,
                                l.pick(
                                    "Остановить и снова запустить службу. На короткое время приёмник станет недоступен",
                                    "Stop and start the service again. The receiver will be briefly unavailable",
                                ),
                            ) {
                                restart = true;
                            }
                        } else if !transitional
                            && btn_primary(
                                ui,
                                l.pick("Запустить", "Start service"),
                                !action_busy && svc.control_access.start,
                                l.pick(
                                    "Запустить службу SDRplayAPIService. Доступно, когда служба остановлена",
                                    "Start SDRplayAPIService. Available when the service is stopped",
                                ),
                            )
                        {
                            start = true;
                        }
                });
                if !svc.control_access.start && !svc.control_access.stop && !svc.control_access.resume {
                    hint_text(ui, l.pick("Управление службой недоступно для текущей учётной записи.", "Service control is unavailable to the current account."));
                }
                ui.add_space(2.0);
                hint_text(
                    ui,
                    l.pick(
                        "Состояние службы Windows и управление ею: запуск, пауза, остановка и перезапуск.",
                        "Windows service state and control: start, pause, stop and restart.",
                    ),
                );
                ui.add_space(6.0);
                if let Some(p) = &svc.image {
                    kv_t(
                        ui,
                        l.pick("Исполняемый файл", "Program file"),
                        p,
                        l.pick(
                            "Путь к исполняемому файлу службы",
                            "Path to the service executable",
                        ),
                    );
                    if let Some(size) = svc.image_size {
                        kv_t(
                            ui,
                            l.pick("Размер", "Size"),
                            &fmt_bytes(l, size),
                            l.pick(
                                "Размер исполняемого файла службы на диске",
                                "Size of the service executable on disk",
                            ),
                        );
                    }
                }
                if let Err(e) = &svc.status {
                    ui.label(
                        RichText::new(l.fmt(
                            || format!("Ошибка доступа к службе Windows: {e}"),
                            || format!("Windows service error: {e}"),
                        ))
                        .size(12.0)
                        .color(DANGER),
                    )
                    .on_hover_text(l.pick(
                        "Не удалось получить состояние службы через диспетчер служб Windows",
                        "Failed to query the service state through Windows Service Control Manager",
                    ));
                }
                if action_busy {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            RichText::new(l.pick("Выполняется операция…", "Working…"))
                                .size(12.0)
                                .color(MUTED),
                        )
                        .on_hover_text(l.pick(
                            "Команда управления службой выполняется в фоне",
                            "A service control command is running in the background",
                        ));
                    });
                }
            });
            ui.add_space(12.0);

            card(ui, |ui| {
                let (fg, bg) = match diag.mode {
                    ServiceMode::Enhanced => (SUCCESS, SUCCESS_BG),
                    ServiceMode::Compatibility | ServiceMode::Reconnecting => {
                        (WARNING, WARNING_BG)
                    }
                    ServiceMode::Degraded => (DANGER, DANGER_BG),
                    ServiceMode::Connecting => (MUTED, SURFACE),
                };
                card_header(
                    ui,
                    l.pick("Канал диагностики", "Diagnostics channel"),
                    Some(l.pick(
                        "Дополнительный канал связи со службой (Diag/Control v2)",
                        "Extra connection to the service (Diag/Control v2)",
                    )),
                    |ui| {
                        badge(ui, i18n::diag_mode_label(l, diag.mode), fg, bg);
                    },
                );
                ui.label(
                    RichText::new(l.pick(
                        "Позволяет получать снимки и менять настройки без перезапуска службы. В базовом режиме недоступен.",
                        "Allows snapshots and setting changes without restarting the service. Unavailable in basic mode.",
                    ))
                    .size(11.5)
                    .color(MUTED),
                );
                ui.add_space(6.0);
                if diag.mode == ServiceMode::Enhanced {
                    if !diag.service_version.is_empty() {
                        kv_t(
                            ui,
                            l.pick("Версия службы", "Service version"),
                            &diag.service_version,
                            l.pick(
                                "Версия установленной службы OpenRSP, полученная по каналу диагностики",
                                "Installed OpenRSP service version received over the diagnostics channel",
                            ),
                        );
                    }
                    if !diag.build_tag.is_empty() && diag.build_tag != diag.service_version {
                        kv_t(
                            ui,
                            l.pick("Сборка", "Build"),
                            &diag.build_tag,
                            l.pick(
                                "Тег сборки службы (коммит или конфигурация)",
                                "Service build tag (commit or configuration)",
                            ),
                        );
                    }
                    let level_tip = l.fmt(
                        || {
                            format!(
                                "L0 — просмотр, L1/L3 — изменения с правами администратора. Обычный приём через API доступен отдельно. Код авторизации: 0x{:x}",
                                diag.capabilities.auth_bits
                            )
                        },
                        || {
                            format!(
                                "L0 — read-only, L1/L3 — changes with administrator access. Normal reception uses the separate API. Auth code: 0x{:x}",
                                diag.capabilities.auth_bits
                            )
                        },
                    );
                    kv_t(
                        ui,
                        l.pick("Уровень доступа", "Access level"),
                        &if diag.capabilities.l1_allowed() {
                            format!("L{} · {}", diag.capabilities.policy_level, l.pick("администратор", "administrator"))
                        } else {
                            l.pick("L0 · только просмотр", "L0 · read-only").to_string()
                        },
                        &level_tip,
                    );
                    let caps_text = l.fmt(
                        || {
                            format!(
                                "0x{:x} ({} бит)",
                                diag.capabilities.service_caps.raw(),
                                diag.capabilities.service_caps.known_count()
                            )
                        },
                        || {
                            format!(
                                "0x{:x} ({} bits)",
                                diag.capabilities.service_caps.raw(),
                                diag.capabilities.service_caps.known_count()
                            )
                        },
                    );
                    kv_t(
                        ui,
                        l.pick("Возможности службы", "Service capabilities"),
                        &caps_text,
                        l.pick(
                            "Объявленные службой функции; доступность операций также зависит от уровня доступа и прошивки.",
                            "Features advertised by the service; operations also depend on access level and firmware.",
                        ),
                    );
                    if let Some(pid) = diag.service_pid {
                        let mut proc_text = format!(
                            "PID {pid} · {} {}",
                            l.pick("работает", "uptime"),
                            fmt_uptime(l, diag.uptime_ms.unwrap_or(0))
                        );
                        let mut stale_pid = None;
                        if let Some(scm_pid) = svc
                            .status
                            .as_ref()
                            .ok()
                            .map(|s| s.pid)
                            .filter(|&p| p != 0)
                        {
                            if scm_pid != pid {
                                stale_pid = Some(scm_pid);
                                proc_text.push_str(&l.fmt(
                                    || format!(" · изменён: PID {scm_pid}"),
                                    || format!(" · changed: PID {scm_pid}"),
                                ));
                            }
                        }
                        kv_t(
                            ui,
                            l.pick("Процесс службы", "Service process"),
                            &proc_text,
                            l.pick(
                                "PID и время работы процесса службы; при расхождении с диспетчером служб показан новый PID",
                                "Service process PID and uptime; a new SCM PID is shown if the service has restarted",
                            ),
                        );
                        if stale_pid.is_some() {
                            ui.label(
                                RichText::new(l.pick(
                                    "Служба перезапущена — обновите сведения.",
                                    "The service has restarted — refresh the data.",
                                ))
                                .size(11.5)
                                .color(WARNING),
                            )
                            .on_hover_text(l.pick(
                                "PID из канала диагностики отличается от PID в диспетчере служб",
                                "Diagnostics PID differs from the Windows Service Control Manager PID",
                            ));
                        }
                    }
                } else {
                    ui.label(
                        RichText::new(l.pick(
                            "Базовый режим: доступны только стандартный API, диспетчер служб, реестр и файловый журнал. Снимки, настройки и оборудование появятся после подключения доработанной службы.",
                            "Basic mode: only the standard API, Windows service control, registry and file log are available. Snapshots, settings and hardware controls require the extended service.",
                        ))
                        .size(12.0)
                        .color(MUTED),
                    );
                    if let Some(reason) = &diag.reason {
                        ui.add_space(4.0);
                        ui.label(RichText::new(i18n::localize_message(l, reason)).size(11.5).color(MUTED));
                    }
                }
            });
            ui.add_space(12.0);

            two_cards(
                ui,
                330.0,
                |ui| {
                    card_title(
                        ui,
                        l.pick("Клиент API", "API client"),
                        Some(l.pick("sdrplay_api.dll, версия ABI 3.15", "sdrplay_api.dll, ABI 3.15")),
                    );
                    let api_ver = state
                        .api_version
                        .map(|v| format!("{v:.2}"))
                        .unwrap_or_else(|| "—".to_string());
                    metric_t(
                        ui,
                        l.pick("Версия API", "API version"),
                        &api_ver,
                        l.pick(
                            "Версия загруженной библиотеки sdrplay_api.dll",
                            "Version of the loaded sdrplay_api.dll library",
                        ),
                    );
                    ui.add_space(8.0);
                    kv_block_t(
                        ui,
                        l.pick("Библиотека", "Library"),
                        &state.dll_path,
                        l.pick(
                            "Путь к используемой клиентской библиотеке sdrplay_api.dll",
                            "Path to the client sdrplay_api.dll library in use",
                        ),
                    );
                },
                |ui| {
                        card_title(
                            ui,
                            l.pick("Основные настройки", "Basic settings"),
                            Some(l.pick(
                                "Параметры службы и обработки сигнала",
                                "Service and signal-processing parameters",
                            )),
                        );
                        kv_t(
                            ui,
                            l.pick("Переопределение отладки", "Debug override"),
                            &svc.debug_override
                                .map(|v| v.to_string())
                                .unwrap_or_else(|| l.pick("не задан", "not set").to_string()),
                            l.pick(
                                "Служебный флаг отладки из реестра. В обычной работе не задан",
                                "Debug override flag from the registry. Normally not set",
                            ),
                        );
                        kv_t(
                            ui,
                            l.pick("Файл журнала", "Log file"),
                            svc.log_path
                                .as_deref()
                                .filter(|p| !p.is_empty())
                                .unwrap_or(l.pick("не настроен", "not configured")),
                            l.pick(
                                "Путь к файлу журнала, который ведёт служба",
                                "Path to the log file written by the service",
                            ),
                        );
                        if svc.log_path.as_deref().is_none_or(str::is_empty)
                            && btn_secondary(ui, l.pick("Настроить журнал", "Configure log"),
                                diag.capabilities.log_file_path() && !state.hw.busy,
                                l.pick("Назначить стандартный путь журнала (требуются права администратора)", "Set the default service log path (administrator rights required)")) {
                                configure_log_default = true;
                        }
                        let (fg, bg, txt) = if svc.notch_preview.is_some() {
                            (SUCCESS, SUCCESS_BG, l.pick("найден", "found"))
                        } else {
                            (MUTED, SURFACE, l.pick("отсутствует", "not found"))
                        };
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("notch.conf").size(11.5).color(MUTED))
                                .on_hover_text(l.pick(
                                    "Наличие файла настроек notch-фильтров",
                                    "Whether the notch configuration file exists",
                                ));
                            badge(ui, txt, fg, bg);
                        });
                        hint_text(
                            ui,
                            l.pick(
                                "Файл настроек notch-фильтров: найден — служба может применять линии; отсутствует — используются встроенные значения.",
                                "Notch filter configuration file: found — the service can apply lines; missing — built-in defaults are used.",
                            ),
                        );
                        kv_block_t(
                            ui,
                            l.pick("Путь", "Path"),
                            &svc.notch_path,
                            l.pick(
                                "Путь к файлу notch.conf, который читает служба",
                                "Path to the notch.conf file read by the service",
                            ),
                        );
                        if let Some(prev) = &svc.notch_preview {
                            ui.add_space(4.0);
                            ui.collapsing(l.pick("Показать содержимое", "Show contents"), |ui| {
                                console_frame(ui, |ui| {
                                    egui::ScrollArea::both()
                                        .max_height(150.0)
                                        .id_salt("notch")
                                        .show(ui, |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(prev)
                                                        .monospace()
                                                        .size(11.5)
                                                        .color(LOG_TEXT),
                                                )
                                                .extend(),
                                            );
                                        });
                                });
                            })
                            .header_response
                            .on_hover_text(l.pick(
                                "Показать текст файла notch.conf",
                                "Show the contents of notch.conf",
                            ));
                        }
                },
            );
            ui.add_space(12.0);

            card(ui, |ui| {
                card_title(
                    ui,
                    l.pick("Файловый журнал службы", "Service log file"),
                    Some(l.pick(
                        "Последние строки файла журнала службы",
                        "Latest lines of the service log file",
                    )),
                );
                if let Some(p) = &svc.log_path {
                        ui.add(
                            egui::Label::new(RichText::new(p).monospace().size(11.0).color(MUTED))
                                .truncate()
                                .extend(),
                        )
                        .on_hover_text(l.pick(
                            "Путь к отображаемому файлу журнала службы",
                            "Path to the displayed service log file",
                        ));
                    }
                ui.add_space(8.0);
                let log_configured = svc.log_path.as_deref().is_some_and(|p| !p.is_empty());
                if let Some(err) = &svc.log_error {
                    warning_banner(ui, &i18n::localize_message(l, err));
                    ui.add_space(8.0);
                }
                if log_configured || svc.log_error.is_none() {
                    console_frame(ui, |ui| {
                        egui::ScrollArea::both()
                            .max_height(240.0)
                            .id_salt("log")
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                if svc.log_lines.is_empty() {
                                    ui.label(
                                        RichText::new(l.pick("(журнал пуст)", "(log is empty)"))
                                            .monospace()
                                            .size(11.5)
                                            .color(MUTED),
                                    );
                                }
                                for line in &svc.log_lines {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(line)
                                                .monospace()
                                                .size(11.5)
                                                .color(LOG_TEXT),
                                        )
                                        .extend(),
                                    );
                                }
                            });
                    });
                }
                ui.add_space(8.0);
                ui.collapsing(
                    l.pick(
                        "Диагностика (выборка из журнала)",
                        "Diagnostics (log excerpt)",
                    ),
                    |ui| {
                        hint_text(
                            ui,
                            l.pick(
                                "Отфильтрованные строки журнала службы с диагностическими сообщениями.",
                                "Filtered service log lines with diagnostic messages.",
                            ),
                        );
                        console_frame(ui, |ui| {
                            egui::ScrollArea::both()
                                .max_height(160.0)
                                .id_salt("diag")
                                .stick_to_bottom(true)
                                .show(ui, |ui| {
                                    if svc.diag_lines.is_empty() {
                                        ui.label(
                                            RichText::new(l.pick(
                                                "(нет строк диагностики)",
                                                "(no diagnostics lines)",
                                            ))
                                            .monospace()
                                            .size(11.5)
                                            .color(MUTED),
                                        );
                                    }
                                    for line in &svc.diag_lines {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(line)
                                                    .monospace()
                                                    .size(11.5)
                                                    .color(LOG_TEXT),
                                            )
                                            .extend(),
                                        );
                                    }
                                });
                        });
                    },
                )
                .header_response
                .on_hover_text(l.pick(
                    "Показать выборку диагностических строк из журнала службы",
                    "Show diagnostic lines excerpted from the service log",
                ));
            });
        });

    ctx.sync_auto_refresh(auto_refresh);
    if configure_log_default && ctx.state.hw.begin() {
        ctx.diag_request(DiagRequest::SetLogFilePath(None));
    }
    if refresh_log {
        ctx.refresh_service();
    }
    if start {
        ctx.run_action(ActionCmd::Start);
    }
    if continue_ {
        ctx.run_action(ActionCmd::Continue);
    }
    let confirm_id = ui.scope_id().with("confirm_service_interrupt");
    if stop || restart {
        ui.ctx()
            .data_mut(|data| data.insert_temp(confirm_id, restart));
    }
    if let Some(restart_requested) = ui.ctx().data(|data| data.get_temp::<bool>(confirm_id)) {
        let title = if restart_requested {
            l.pick("Перезапустить службу?", "Restart the service?")
        } else {
            l.pick("Остановить службу?", "Stop the service?")
        };
        let access = ctx.state.service.control_access;
        let allowed = !ctx.state.action_busy && access.stop && (!restart_requested || access.start);
        let mut choice = None;
        let modal = egui::Modal::new(confirm_id).show(ui.ctx(), |ui| {
            ui.set_max_width(360.0);
            ui.heading(title);
            ui.label(l.pick(
                "Все текущие сеансы приёма будут прерваны. Убедитесь, что другие приложения готовы к отключению.",
                "All active receiving sessions will be interrupted. Make sure other applications are ready to disconnect.",
            ));
            ui.add_space(8.0);
            action_row(ui, |ui| {
                if btn_secondary(ui, l.pick("Отмена", "Cancel"), true, "") {
                    choice = Some(false);
                }
                if btn_danger(ui, l.pick("Подтвердить", "Confirm"), allowed,
                    l.pick("Прервать текущие сеансы", "Interrupt current sessions"))
                {
                    choice = Some(true);
                }
            });
        });
        if choice.is_some() || modal.should_close() {
            ui.ctx().data_mut(|data| data.remove::<bool>(confirm_id));
        }
        if choice == Some(true) {
            ctx.run_action(if restart_requested {
                ActionCmd::Restart
            } else {
                ActionCmd::Stop
            });
        }
    }
}
