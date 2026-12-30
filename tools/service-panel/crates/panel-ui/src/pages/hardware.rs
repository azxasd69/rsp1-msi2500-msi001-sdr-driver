//! Страница «Оборудование (для опытных)»: аренда, FwDiag, регистры/SPI, EEPROM, аудит.

use eframe::egui::{self, RichText};

use crate::i18n;
use crate::pages::PageContext;
use crate::theme::{MUTED, SUCCESS, TEXT, WARNING};
use crate::widgets::{
    action_row, btn_danger, btn_primary, btn_secondary, btn_warning, card, card_title,
    console_frame, field_w, hint_text, kv_t, page_header, section_header_t, warning_banner,
};
use panel_domain::diag::DiagRequest;
use panel_domain::state::UiMessage;

const EXP_BW14: u32 = 1 << 0;
const EXP_FS_OVER10: u32 = 1 << 1;
const EXP_SWAP_IQ: u32 = 1 << 2;
const EXP_BYPASS_DECIM: u32 = 1 << 3;
const EXP_FORMAT_MASK: u32 = 7 << 4;
const EXP_FORMAT_SHIFT: u32 = 4;
const EXP_IF_LP_MASK: u32 = 7 << 8;
const EXP_IF_LP_SHIFT: u32 = 8;
const EXP_VCO_LP: u32 = 1 << 11;

pub fn show(ui: &mut egui::Ui, ctx: &mut PageContext<'_>) {
    let l = ctx.lang;
    let diag = ctx.state.diag.clone();
    let enhanced = diag.mode.is_enhanced();
    let can_l3 = diag.capabilities.l3_allowed();
    let caps = &diag.capabilities;
    let fwdiag_basic = caps.fwdiag_basic();
    let fwdiag_log = caps.fwdiag_log();
    let fwdiag_selftest = caps.fwdiag_selftest();
    let fwdiag_batch = caps.fwdiag_batch();
    let fwdiag_eeprom_write = caps.fwdiag_eeprom_write();
    let raw_registers = caps.raw_registers();

    egui::ScrollArea::vertical()
        .id_salt("page-hardware")
        .show(ui, |ui| {
            let busy = ctx.state.hw.busy;
            let audit_busy = ctx.state.audit.busy;
            page_header(
                ui,
                l.pick("Оборудование (для опытных)", "Hardware (advanced)"),
                l.pick(
                    "Прямое управление приёмником: аренда слота, прошивка, регистры, EEPROM и перезагрузка. Требуются права администратора",
                    "Direct device control: slot lease, firmware, registers, EEPROM and reboot. Administrator rights required",
                ),
                |ui| {
                    if btn_secondary(
                        ui,
                        l.pick("Обновить журнал действий", "Refresh audit log"),
                        enhanced && !audit_busy,
                        l.pick(
                            "Запросить последние записи журнала действий службы",
                            "Request the latest service audit entries",
                        ),
                    ) {
                        ctx.refresh_audit();
                    }
                    if btn_secondary(
                        ui,
                        l.pick("Экспорт журнала действий", "Export audit log"),
                        !ctx.state.audit.entries.is_empty(),
                        l.pick(
                            "Сохранить журнал действий в JSON",
                            "Save the audit log as JSON",
                        ),
                    ) {
                        ctx.state.export_job = Some(panel_domain::state::ExportJob {
                            prefix: "audit".into(),
                            ext: "json".into(),
                            content: panel_domain::diag::audit_json(&ctx.state.audit.entries),
                        });
                    }
                },
            );

            if !enhanced {
                card(ui, |ui| {
                    ui.label(
                        RichText::new(l.pick(
                            "Канал диагностики недоступен: операции с оборудованием требуют доработанной службы.",
                            "Diagnostics channel unavailable: hardware operations require the extended service.",
                        ))
                        .size(12.0)
                        .color(MUTED),
                    );
                    if let Some(r) = &diag.reason {
                        ui.label(RichText::new(i18n::localize_message(l, r)).size(11.5).color(MUTED))
                            .on_hover_text(l.pick(
                                "Причина недоступности канала диагностики или уровня L3",
                                "Why the diagnostics channel or L3 access is unavailable",
                            ));
                    }
                });
                return;
            }
            if !can_l3 {
                card(ui, |ui| {
                    warning_banner(
                        ui,
                        &l.fmt(
                            || {
                                format!(
                                    "Недостаточно прав: уровень {} (нужен L3). Перезапустите панель от имени администратора.",
                                    diag.capabilities.policy_level
                                )
                            },
                            || {
                                format!(
                                    "Insufficient rights: level {} (L3 required). Restart the panel as administrator.",
                                    diag.capabilities.policy_level
                                )
                            },
                        ),
                    );
                });
                return;
            }

            if let Some(msg) = ctx.state.hw.last_result.clone() {
                crate::widgets::banner(ui, msg.ok, &i18n::localize_message(l, &msg.text));
                ui.add_space(8.0);
            }

            card(ui, |ui| {
                card_title(
                    ui,
                    l.pick("Слот и эксклюзивный доступ", "Slot & exclusive lease"),
                    Some(l.pick(
                        "Для операций с оборудованием нужна аренда слота; она не даёт другим приложениям использовать приёмник",
                        "Hardware operations require a slot lease; other applications cannot use the receiver while leased",
                    )),
                );
                let slots: Vec<_> = ctx
                    .state
                    .monitor
                    .data
                    .as_ref()
                    .map(|d| d.slots.clone())
                    .unwrap_or_default();
                let lease_slot = slots
                    .iter()
                    .find(|s| s.slot_id == ctx.state.hw.slot_id);
                let slot_busy = lease_slot.is_none_or(|s| !s.lease_available());
                let slot_current = lease_slot.is_some_and(|s| s.slot_id == ctx.state.hw.slot_id
                    && s.generation == ctx.state.hw.generation && s.generation != 0);
                let fw = ((ui.available_width() - 32.0) / 3.0).clamp(150.0, 280.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    field_w(
                        ui,
                        fw,
                        l.pick("Слот", "Slot"),
                        l.pick(
                            "Номер приёмника в службе (обычно 0)",
                            "Receiver number in the service (usually 0)",
                        ),
                        |ui| {
                            if slots.is_empty() {
                                ui.add_sized(
                                    [fw, 30.0],
                                    egui::DragValue::new(&mut ctx.state.hw.slot_id).range(0..=15),
                                );
                            } else {
                                egui::ComboBox::from_id_salt("hw_slot")
                                    .width(fw)
                                    .selected_text(format!(
                                        "{} {}",
                                        l.pick("слот", "slot"),
                                        ctx.state.hw.slot_id
                                    ))
                                    .show_ui(ui, |ui| {
                                        let mut selected = ctx.state.hw.slot_id;
                                        for s in &slots {
                                            if ui
                                                .selectable_value(
                                                    &mut selected,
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
                                egui::Label::new(ctx.state.hw.generation.to_string()),
                            );
                        },
                    );
                    field_w(
                        ui,
                        fw,
                        l.pick("Время аренды, мс", "Lease time, ms"),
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
                action_row(ui, |ui| {
                    if btn_primary(
                        ui,
                        l.pick("Взять аренду", "Acquire lease"),
                        caps.lease_allowed() && !busy && !slot_busy && ctx.state.hw.lease_id.is_none() && slot_current,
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
                            !busy,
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
                    )
                    .on_hover_text(l.pick(
                        "Активная диагностическая аренда слота и её оставшийся TTL",
                        "Active diagnostic slot lease and its remaining TTL",
                    ));
                }
                if slots.is_empty() {
                    hint_text(ui, l.pick("Обновите список слотов и выберите подключённый приёмник.", "Refresh slots and select a connected receiver."));
                } else if slot_busy && ctx.state.hw.lease_id.is_none() {
                    ui.add_space(8.0);
                    warning_banner(
                        ui,
                        l.pick(
                            "Слот занят (поток другого приложения или активная аренда) — сначала освободите приёмник.",
                            "The slot is busy (another application's stream or an active lease) — free the receiver first.",
                        ),
                    );
                }
            });
            ui.add_space(12.0);

            let hw = &ctx.state.hw;
            let current = ctx.state.monitor.data.as_ref().and_then(|d| d.slots.iter().find(|s|
                s.slot_id == hw.slot_id && hw.generation != 0 && s.generation == hw.generation));
            let leased = current.is_some_and(|s| s.leased_by_panel(hw.generation, hw.lease_id));
            let can_read = current.is_some_and(|s| s.profile_readable());
            let can_apply = current.is_some_and(|s| s.profile_writable());
            let other_model = current.is_some_and(|s| !matches!(s.hw_ver, 1 | 255));

            card(ui, |ui| {
                let supported = caps.extended_experimental();
                card_title(
                    ui,
                    l.pick(
                        "Экспериментальный профиль (L3)",
                        "Experimental profile (L3)",
                    ),
                    Some(l.pick(
                        "14 МГц, fs>10, форматы, swap I/Q, bypass/LP-режимы. Только RSP1/RSP1A; применяется при остановленном потоке L2, с аудитом",
                        "14 MHz, fs>10, formats, swap I/Q, bypass/LP modes. RSP1/RSP1A only; applies while the L2 stream is stopped, audited",
                    )),
                );
                if !supported {
                    ui.label(
                        RichText::new(l.pick(
                            "Служба не заявила capability extended_experimental.",
                            "The service does not advertise capability extended_experimental.",
                        ))
                        .size(11.5)
                        .color(MUTED),
                    );
                    return;
                }
                if other_model {
                    hint_text(ui, l.pick("Для этой модели доступно только чтение профиля при выборе через API.", "This model only supports reading the profile while selected through the API."));
                } else if !can_read {
                    hint_text(ui, l.pick("Выберите устройство через API без диагностической аренды.", "Select the device through the API without a diagnostic lease."));
                }
                let mut cfg = ctx.state.hw.experimental_config;
                let mut changed = false;
                ui.horizontal_wrapped(|ui| {
                    let mut bw14 = (cfg & EXP_BW14) != 0;
                    if ui
                        .checkbox(&mut bw14, l.pick("Полоса 14 МГц", "14 MHz bandwidth"))
                        .on_hover_text(l.pick(
                            "Полоса 14 МГц: bw=8 МГц + reg13 bit0",
                            "14 MHz bandwidth: bw=8 MHz + reg13 bit0",
                        ))
                        .changed()
                    {
                        if bw14 { cfg |= EXP_BW14; } else { cfg &= !EXP_BW14; }
                        changed = true;
                    }
                    let mut fs_over10 = (cfg & EXP_FS_OVER10) != 0;
                    if ui
                        .checkbox(&mut fs_over10, l.pick("Частота > 10 Мвыб/с", "Rate > 10 MS/s"))
                        .on_hover_text(if caps.service_supported(panel_domain::capabilities::service_cap::EXTENDED_FS_OVER12) {
                            l.pick("Старая служба допускает 15,95 Мвыб/с, но этот режим может нарушить последующие скорости. В новой службе предел снижен.", "An older service allows 15.95 MS/s but that mode may corrupt later rates. The new service has a lower limit.")
                        } else {
                            l.pick("Разрешить частоту дискретизации выше 10 Мвыб/с, до 12,084 Мвыб/с.", "Since v0.2.6, RSP1 Bulk with zero IF supports exactly 12 MS/s without this flag. Enable it for experimental rates above 10 through 12.083904 MS/s.")
                        })
                        .changed()
                    {
                        if fs_over10 { cfg |= EXP_FS_OVER10; } else { cfg &= !EXP_FS_OVER10; }
                        changed = true;
                    }
                    let mut swap_iq = (cfg & EXP_SWAP_IQ) != 0;
                    if ui
                        .checkbox(&mut swap_iq, l.pick("Перестановка I/Q", "Swap I/Q"))
                        .on_hover_text(l.pick("reg7 bit9", "reg7 bit9"))
                        .changed()
                    {
                        if swap_iq { cfg |= EXP_SWAP_IQ; } else { cfg &= !EXP_SWAP_IQ; }
                        changed = true;
                    }
                    let mut bypass = (cfg & EXP_BYPASS_DECIM) != 0;
                    if ui
                        .checkbox(&mut bypass, l.pick("Обход дециматора", "Decimator bypass"))
                        .on_hover_text(l.pick("reg7 bit3", "reg7 bit3"))
                        .changed()
                    {
                        if bypass { cfg |= EXP_BYPASS_DECIM; } else { cfg &= !EXP_BYPASS_DECIM; }
                        changed = true;
                    }
                    let mut vco_lp = (cfg & EXP_VCO_LP) != 0;
                    if ui
                        .checkbox(&mut vco_lp, l.pick("VCO_LPMODE", "VCO_LPMODE"))
                        .on_hover_text(l.pick("reg0 bit23", "reg0 bit23"))
                        .changed()
                    {
                        if vco_lp { cfg |= EXP_VCO_LP; } else { cfg &= !EXP_VCO_LP; }
                        changed = true;
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    let fw = ((ui.available_width() - 16.0) / 2.0).clamp(180.0, 320.0);
                    field_w(
                        ui,
                        fw,
                        l.pick("Формат потока", "Stream format"),
                        l.pick("0 — авто; 1 — 252; 2 — 336; 3 — 384; 4 — 504 I/Q8; 5 — real504", "0 auto; 1 252; 2 336; 3 384; 4 504 I/Q8; 5 real504"),
                        |ui| {
                            let mut fmt = (cfg & EXP_FORMAT_MASK) >> EXP_FORMAT_SHIFT;
                            egui::ComboBox::from_id_salt("hw_exp_fmt")
                                .width(fw)
                                .selected_text(format!("{fmt}"))
                                .show_ui(ui, |ui| {
                                    for v in 0u32..=5 {
                                        if ui.selectable_value(&mut fmt, v, format!("{v}")).changed() {
                                            cfg = (cfg & !EXP_FORMAT_MASK) | (v << EXP_FORMAT_SHIFT);
                                            changed = true;
                                        }
                                    }
                                });
                        },
                    );
                    field_w(
                        ui,
                        fw,
                        l.pick("IF_LPMODE", "IF_LPMODE"),
                        l.pick("0 — normal; 1 — ONLY_Q; 2 — ONLY_I; 4 — LOW_POWER", "0 normal; 1 ONLY_Q; 2 ONLY_I; 4 LOW_POWER"),
                        |ui| {
                            let mut iflp = (cfg & EXP_IF_LP_MASK) >> EXP_IF_LP_SHIFT;
                            egui::ComboBox::from_id_salt("hw_exp_iflp")
                                .width(fw)
                                .selected_text(format!("{iflp}"))
                                .show_ui(ui, |ui| {
                                    for v in [0u32, 1, 2, 4] {
                                        if ui.selectable_value(&mut iflp, v, format!("{v}")).changed() {
                                            cfg = (cfg & !EXP_IF_LP_MASK) | (v << EXP_IF_LP_SHIFT);
                                            changed = true;
                                        }
                                    }
                                });
                        },
                    );
                });
                if changed {
                    ctx.state.hw.experimental_config = cfg;
                }
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!("config = 0x{cfg:08x}"))
                        .size(11.0)
                        .color(MUTED),
                );
                action_row(ui, |ui| {
                    if btn_secondary(
                        ui,
                        l.pick("Прочитать профиль", "Read profile"),
                        !busy && can_read,
                        l.pick(
                            "Запросить текущий experimental-профиль слота",
                            "Read the slot's current experimental profile",
                        ),
                    ) {
                        let req = DiagRequest::ExperimentalGet {
                            slot_id: ctx.state.hw.slot_id,
                            generation: ctx.state.hw.generation,
                        };
                        if ctx.state.hw.begin() {
                            ctx.diag_request(req);
                        }
                    }
                    if btn_warning(
                        ui,
                        l.pick("Применить профиль", "Apply profile"),
                        !busy && can_apply,
                        l.pick(
                            "Записать профиль в CmdMap слота; перед запуском L2-потока остановите его",
                            "Write the profile into the slot CmdMap; stop the L2 stream before applying",
                        ),
                    ) {
                        let req = DiagRequest::ExperimentalSet {
                            slot_id: ctx.state.hw.slot_id,
                            generation: ctx.state.hw.generation,
                            config: cfg,
                        };
                        if ctx.state.hw.begin() {
                            ctx.diag_request(req);
                        }
                    }
                });
            });
            ui.add_space(12.0);

            card(ui, |ui| {
                card_title(
                    ui,
                    l.pick("Диагностика прошивки (FwDiag)", "Firmware diagnostics (FwDiag)"),
                    Some(l.pick(
                        "Журнал прошивки, самотест и разблокировка команд",
                        "Firmware log, self-test and command unlock",
                    )),
                );
                if !leased {
                    hint_text(ui, l.pick(
                        "Для доступа к прошивке, регистрам и EEPROM возьмите аренду свободного слота и дождитесь обновления. Во время приёма доступен мониторинг.",
                        "Acquire a free slot and wait for refresh before using firmware, register or EEPROM commands. Monitoring stays available during reception.",
                    ));
                }
                let fw = ((ui.available_width() - 32.0) / 3.0).clamp(150.0, 280.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    field_w(
                        ui,
                        fw,
                        l.pick("Маска самотеста", "Self-test mask"),
                        l.pick(
                            "Набор проверок для самотеста, число или 0x…; 0x1F — все основные проверки",
                            "Self-test mask, decimal or 0x…; 0x1F — all basic checks",
                        ),
                        |ui| {
                            ui.add_sized(
                                [fw, 30.0],
                                egui::TextEdit::singleline(&mut ctx.state.hw.selftest_mask),
                            );
                        },
                    );
                });
                ui.add_space(8.0);
                action_row(ui, |ui| {
                    if btn_secondary(
                        ui,
                        l.pick("Читать журнал", "Read log"),
                        !busy && leased && fwdiag_log,
                        l.pick(
                            "Прочитать кольцевой журнал прошивки",
                            "Read the firmware ring log",
                        ),
                    ) {
                        let req = DiagRequest::FwLogGet {
                            slot_id: ctx.state.hw.slot_id,
                            generation: ctx.state.hw.generation,
                        };
                        if ctx.state.hw.begin() {
                            ctx.diag_request(req);
                        }
                    }
                    if btn_secondary(
                        ui,
                        l.pick("Очистить журнал", "Clear log"),
                        !busy && leased && fwdiag_log,
                        l.pick("Очистить кольцевой журнал прошивки", "Clear the firmware ring log"),
                    ) {
                        let req = DiagRequest::FwLogClear {
                            slot_id: ctx.state.hw.slot_id,
                            generation: ctx.state.hw.generation,
                        };
                        if ctx.state.hw.begin() {
                            ctx.diag_request(req);
                        }
                    }
                    if btn_secondary(
                        ui,
                        l.pick("Самотест", "Run self-test"),
                        !busy && leased && fwdiag_selftest,
                        l.pick(
                            "Запустить встроенную проверку прошивки с выбранной маской",
                            "Run the built-in firmware self-test with the selected mask",
                        ),
                    ) {
                        match parse_u32(&ctx.state.hw.selftest_mask) {
                            Ok(v @ 0..=0xFF) => {
                                let req = DiagRequest::FwSelfTest {
                                    slot_id: ctx.state.hw.slot_id,
                                    generation: ctx.state.hw.generation,
                                    mask: v as u8,
                                };
                                if ctx.state.hw.begin() {
                                    ctx.diag_request(req);
                                }
                            }
                            Ok(_) => {
                                ctx.state.hw.last_result = Some(UiMessage::err(
                                    l.pick(
                                        "Самотест: маска вне диапазона 0–255",
                                        "Self-test: mask out of range 0–255",
                                    )
                                    .to_string(),
                                ));
                            }
                            Err(e) => ctx.state.hw.last_result = Some(UiMessage::err(e)),
                        }
                    }
                    if btn_secondary(
                        ui,
                        l.pick("Разблокировать", "Unlock"),
                        !busy && leased && fwdiag_basic,
                        l.pick(
                            "Открыть доступ к защищённым операциям прошивки",
                            "Enable access to protected firmware operations",
                        ),
                    ) {
                        let req = DiagRequest::FwUnlock {
                            slot_id: ctx.state.hw.slot_id,
                            generation: ctx.state.hw.generation,
                        };
                        if ctx.state.hw.begin() {
                            ctx.diag_request(req);
                        }
                    }
                    if let Some(id) = ctx.state.hw.unlock_id {
                        if btn_secondary(
                            ui,
                            l.pick("Заблокировать", "Lock"),
                            !busy && leased,
                            l.pick("Закрыть доступ к защищённым операциям", "Close protected access"),
                        ) {
                            let req = DiagRequest::FwLock { unlock_id: id };
                            if ctx.state.hw.begin() {
                                ctx.diag_request(req);
                            }
                        }
                    }
                });
                if let Some(id) = ctx.state.hw.unlock_id {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(l.fmt(
                            || {
                                format!(
                                    "разблокировка {id} (TTL {} мс)",
                                    ctx.state.hw.unlock_ttl_actual.unwrap_or(0)
                                )
                            },
                            || {
                                format!(
                                    "unlock {id} (TTL {} ms)",
                                    ctx.state.hw.unlock_ttl_actual.unwrap_or(0)
                                )
                            },
                        ))
                        .size(11.5)
                        .color(SUCCESS),
                    )
                    .on_hover_text(l.pick(
                        "Открытая сессия разблокировки служебных команд и её оставшийся TTL",
                        "Open unlock session for privileged commands and its remaining TTL",
                    ));
                }
                if let Some(log) = &ctx.state.hw.fw_log {
                    ui.add_space(8.0);
                    kv_t(
                        ui,
                        l.pick("голова / записей", "head / entries"),
                        &format!("{} / {}", log.head, log.count),
                        l.pick(
                            "Указатель головы и количество записей журнала прошивки",
                            "Firmware log head pointer and entry count",
                        ),
                    );
                    hint_text(
                        ui,
                        l.pick(
                            "Журнал прошивки: каждая строка содержит тип, код, аргумент и время записи.",
                            "Firmware log: each line contains type, code, argument and timestamp.",
                        ),
                    );
                    console_frame(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(110.0)
                            .id_salt("fw_log")
                            .show(ui, |ui| {
                                if log.entries.is_empty() {
                                    ui.label(
                                        RichText::new(l.pick("(журнал пуст)", "(log is empty)"))
                                            .size(11.5)
                                            .color(MUTED),
                                    );
                                }
                                for (i, e) in log.entries.iter().enumerate() {
                                    ui.label(
                                        RichText::new(format!(
                                            "[{i}] {}={} {}={} {}={} {}={}",
                                            l.pick("тип", "type"),
                                            e.kind,
                                            l.pick("код", "code"),
                                            e.code,
                                            l.pick("аргумент", "arg"),
                                            e.arg,
                                            l.pick("тики", "ticks"),
                                            e.ticks
                                        ))
                                        .monospace()
                                        .size(11.5)
                                        .color(TEXT),
                                    );
                                }
                            });
                    });
                }
            });
            ui.add_space(12.0);

            card(ui, |ui| {
                card_title(
                    ui,
                    l.pick("Регистры и шина SPI", "Registers & SPI bus"),
                    Some(l.pick(
                        "Запись меняет состояние приёмника — используйте, только если понимаете последствия",
                        "Writes change the receiver state — use only if you understand the consequences",
                    )),
                );
                let fw = ((ui.available_width() - 32.0) / 3.0).clamp(150.0, 280.0);
                let wide = (fw * 2.0 + 16.0).min(ui.available_width());
                section_header_t(
                    ui,
                    l.pick("Запись регистра", "Register write"),
                    l.pick(
                        "Запись 32-битного регистра RSP через диагностический канал",
                        "Write a 32-bit RSP register through the diagnostics channel",
                    ),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    field_w(
                        ui,
                        fw,
                        l.pick("Адрес регистра", "Register address"),
                        l.pick(
                            "Номер регистра микросхемы приёмника (0–255), например 1 или 0x01",
                            "Receiver chip register address (0–255), e.g. 1 or 0x01",
                        ),
                        |ui| {
                            ui.add_sized(
                                [fw, 30.0],
                                egui::TextEdit::singleline(&mut ctx.state.hw.wreg_reg),
                            );
                        },
                    );
                    field_w(
                        ui,
                        fw,
                        l.pick("Значение", "Value"),
                        l.pick(
                            "Значение для записи (число или hex), например 0x00000000",
                            "Value to write (decimal or hex), e.g. 0x00000000",
                        ),
                        |ui| {
                            ui.add_sized(
                                [fw, 30.0],
                                egui::TextEdit::singleline(&mut ctx.state.hw.wreg_value),
                            );
                        },
                    );
                    field_w(
                        ui,
                        fw,
                        l.pick("Биты синхронизации", "Sync flags"),
                        l.pick(
                            "Служебные биты синхронизации обмена с шиной",
                            "Bus synchronisation flags",
                        ),
                        |ui| {
                            ui.add_sized(
                                [fw, 30.0],
                                egui::DragValue::new(&mut ctx.state.hw.wreg_sync).range(0..=7),
                            );
                        },
                    );
                });
                ui.add_space(8.0);
                action_row(ui, |ui| {
                    if btn_warning(
                        ui,
                        l.pick("Записать регистр (WREG)", "Write register (WREG)"),
                        !busy && leased && raw_registers,
                        l.pick(
                            "Записать значение в регистр приёмника. Ошибка записи может нарушить приём",
                            "Write a value to a receiver register. A wrong write may disrupt reception",
                        ),
                    ) {
                        match parse_u32(&ctx.state.hw.wreg_reg) {
                            Err(e) => ctx.state.hw.last_result = Some(UiMessage::err(e)),
                            Ok(reg) if reg > 0xFF => {
                                ctx.state.hw.last_result = Some(UiMessage::err(
                                    l.pick(
                                        "WREG: адрес регистра вне диапазона 0–255",
                                        "WREG: register address out of range 0–255",
                                    )
                                    .to_string(),
                                ));
                            }
                            Ok(reg) => match parse_u32(&ctx.state.hw.wreg_value) {
                                Err(e) => ctx.state.hw.last_result = Some(UiMessage::err(e)),
                                Ok(value) => {
                                    let req = DiagRequest::Wreg {
                                        slot_id: ctx.state.hw.slot_id,
                                        generation: ctx.state.hw.generation,
                                        reg: reg as u8,
                                        value,
                                        sync_flags: ctx.state.hw.wreg_sync,
                                    };
                                    if ctx.state.hw.begin() {
                                        ctx.diag_request(req);
                                    }
                                }
                            },
                        }
                    }
                });

                section_header_t(
                    ui,
                    l.pick("Чтение регистра", "Register read"),
                    l.pick(
                        "Чтение 32-битного регистра RSP через диагностический канал",
                        "Read a 32-bit RSP register through the diagnostics channel",
                    ),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    field_w(
                        ui,
                        fw,
                        l.pick("Адрес для чтения", "Address to read"),
                        l.pick("Номер регистра для чтения (0–255)", "Register number to read (0–255)"),
                        |ui| {
                            ui.add_sized(
                                [fw, 30.0],
                                egui::TextEdit::singleline(&mut ctx.state.hw.rdreg_reg),
                            );
                        },
                    );
                });
                ui.add_space(8.0);
                action_row(ui, |ui| {
                    if btn_secondary(
                        ui,
                        l.pick("Прочитать регистр (RDREG)", "Read register (RDREG)"),
                        !busy && leased && raw_registers,
                        l.pick(
                            "Прочитать значение регистра без изменения состояния",
                            "Read a register value without changing state",
                        ),
                    ) {
                        match parse_u32(&ctx.state.hw.rdreg_reg) {
                            Ok(reg @ 0..=0xFF) => {
                                let req = DiagRequest::Rdreg {
                                    slot_id: ctx.state.hw.slot_id,
                                    generation: ctx.state.hw.generation,
                                    reg: reg as u8,
                                };
                                if ctx.state.hw.begin() {
                                    ctx.diag_request(req);
                                }
                            }
                            Ok(_) => {
                                ctx.state.hw.last_result = Some(UiMessage::err(
                                    l.pick(
                                        "RDREG: адрес регистра вне диапазона 0–255",
                                        "RDREG: register address out of range 0–255",
                                    )
                                    .to_string(),
                                ));
                            }
                            Err(e) => ctx.state.hw.last_result = Some(UiMessage::err(e)),
                        }
                    }
                    if let Some(v) = ctx.state.hw.rdreg_value {
                        ui.label(
                            RichText::new(l.fmt(
                                || format!("Значение: 0x{v:08x}"),
                                || format!("Value: 0x{v:08x}"),
                            ))
                            .monospace()
                            .size(11.5)
                            .color(SUCCESS),
                        )
                        .on_hover_text(l.pick(
                            "Значение регистра, прочитанное из приёмника",
                            "Register value read back from the receiver",
                        ));
                    }
                });

                section_header_t(
                    ui,
                    l.pick("Пакетная запись (BATCH)", "Batch write (BATCH)"),
                    l.pick(
                        "Несколько пар «регистр = значение» за один вызов прошивки",
                        "Multiple register = value pairs in one firmware call",
                    ),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    field_w(
                        ui,
                        wide,
                        l.pick(
                            "Пакет значений (32-битные слова)",
                            "Batch values (32-bit words)",
                        ),
                        l.pick(
                            "Несколько адресов и значений подряд через пробел или запятую: адрес1 значение1 адрес2 значение2…",
                            "Address/value pairs separated by spaces or commas: addr1 value1 addr2 value2…",
                        ),
                        |ui| {
                            ui.add_sized(
                                [wide, 30.0],
                                egui::TextEdit::singleline(&mut ctx.state.hw.batch_words),
                            );
                        },
                    );
                });
                ui.add_space(8.0);
                action_row(ui, |ui| {
                    if btn_warning(
                        ui,
                        l.pick("Записать пакет (BATCH)", "Write batch (BATCH)"),
                        !busy && leased && ctx.state.hw.unlock_id.is_some() && raw_registers && fwdiag_batch,
                        l.pick(
                            "Записать несколько регистров одной операцией",
                            "Write several registers in one operation",
                        ),
                    ) {
                        match parse_words(&ctx.state.hw.batch_words) {
                            Ok(words) => {
                                let req = DiagRequest::BatchWreg {
                                    slot_id: ctx.state.hw.slot_id,
                                    generation: ctx.state.hw.generation,
                                    words,
                                };
                                if ctx.state.hw.begin() {
                                    ctx.diag_request(req);
                                }
                            }
                            Err(e) => ctx.state.hw.last_result = Some(UiMessage::err(e)),
                        }
                    }
                });

                section_header_t(
                    ui,
                    l.pick("Шина SPI тюнера", "Tuner SPI bus"),
                    l.pick(
                        "Прямая передача слова в тюнер MSi001 по SPI через прошивку",
                        "Send a word directly to the MSi001 tuner over SPI through the firmware",
                    ),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    field_w(
                        ui,
                        fw,
                        l.pick("Слово для SPI", "SPI word"),
                        l.pick(
                            "32-битное слово для микросхемы тюнера (число или hex)",
                            "32-bit word for the tuner chip (decimal or hex)",
                        ),
                        |ui| {
                            ui.add_sized(
                                [fw, 30.0],
                                egui::TextEdit::singleline(&mut ctx.state.hw.spi_word),
                            );
                        },
                    );
                    field_w(
                        ui,
                        fw,
                        l.pick("Биты синхронизации", "Sync flags"),
                        l.pick("Служебные биты синхронизации SPI", "SPI synchronisation flags"),
                        |ui| {
                            ui.add_sized(
                                [fw, 30.0],
                                egui::DragValue::new(&mut ctx.state.hw.spi_sync).range(0..=255),
                            );
                        },
                    );
                });
                ui.add_space(8.0);
                action_row(ui, |ui| {
                    if btn_warning(
                        ui,
                        l.pick("Отправить SPI", "Send SPI"),
                        !busy && leased && raw_registers,
                        l.pick(
                            "Отправить слово в тюнер по шине SPI",
                            "Send the word to the tuner over SPI",
                        ),
                    ) {
                        match parse_u32(&ctx.state.hw.spi_word) {
                            Ok(word) => {
                                let req = DiagRequest::SpiTuner {
                                    slot_id: ctx.state.hw.slot_id,
                                    generation: ctx.state.hw.generation,
                                    word,
                                    sync_flags: ctx.state.hw.spi_sync,
                                };
                                if ctx.state.hw.begin() {
                                    ctx.diag_request(req);
                                }
                            }
                            Err(e) => ctx.state.hw.last_result = Some(UiMessage::err(e)),
                        }
                    }
                });
            });
            ui.add_space(12.0);

            card(ui, |ui| {
                card_title(
                    ui,
                    l.pick("Память EEPROM и режим прошивки", "EEPROM memory & firmware mode"),
                    Some(l.pick(
                        "Запись в EEPROM и перезагрузка требуют подтверждения и разблокировки",
                        "EEPROM writes and reboot require confirmation and unlock",
                    )),
                );
                let fw = ((ui.available_width() - 32.0) / 3.0).clamp(150.0, 280.0);
                let wide = (fw * 2.0 + 16.0).min(ui.available_width());
                section_header_t(
                    ui,
                    l.pick("Адрес и чтение", "Address & read"),
                    l.pick(
                        "Чтение блока энергонезависимой памяти EEPROM по адресу",
                        "Read an EEPROM block by address",
                    ),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    field_w(
                        ui,
                        fw,
                        l.pick("Адрес", "Address"),
                        l.pick(
                            "Начальный адрес в EEPROM для чтения и записи (байты)",
                            "Start address in EEPROM for reading and writing (bytes)",
                        ),
                        |ui| {
                            ui.add_sized(
                                [fw, 30.0],
                                egui::TextEdit::singleline(&mut ctx.state.hw.eeprom_addr),
                            );
                        },
                    );
                    field_w(
                        ui,
                        fw,
                        l.pick("Длина", "Length"),
                        l.pick("Сколько байт прочитать", "Number of bytes to read"),
                        |ui| {
                            ui.add_sized(
                                [fw, 30.0],
                                egui::TextEdit::singleline(&mut ctx.state.hw.eeprom_len),
                            );
                        },
                    );
                });
                ui.add_space(8.0);
                action_row(ui, |ui| {
                    if btn_secondary(
                        ui,
                        l.pick("Прочитать EEPROM", "Read EEPROM"),
                        !busy && leased && fwdiag_basic,
                        l.pick(
                            "Прочитать область памяти настроек без изменения",
                            "Read a settings memory area without modifying it",
                        ),
                    ) {
                        match (
                            parse_u32(&ctx.state.hw.eeprom_addr),
                            parse_u32(&ctx.state.hw.eeprom_len),
                        ) {
                            (Ok(addr @ 0..=0xFFFF), Ok(len @ 0..=0xFFFF)) => {
                                let req = DiagRequest::EepromRead {
                                    slot_id: ctx.state.hw.slot_id,
                                    generation: ctx.state.hw.generation,
                                    addr: addr as u16,
                                    len: len as u16,
                                };
                                if ctx.state.hw.begin() {
                                    ctx.diag_request(req);
                                }
                            }
                            (Err(e), _) | (_, Err(e)) => {
                                ctx.state.hw.last_result = Some(UiMessage::err(e));
                            }
                            _ => {
                                ctx.state.hw.last_result = Some(UiMessage::err(
                                    l.pick(
                                        "EEPROM: адрес или длина вне диапазона 0–65535",
                                        "EEPROM: address or length out of range 0–65535",
                                    )
                                    .to_string(),
                                ));
                            }
                        }
                    }
                    if let Some(data) = &ctx.state.hw.eeprom_data {
                        ui.label(
                            RichText::new(l.fmt(
                                || format!("Прочитано байт: {}", data.len()),
                                || format!("Bytes read: {}", data.len()),
                            ))
                            .size(11.5)
                            .color(TEXT),
                        )
                        .on_hover_text(l.pick(
                            "Число байтов, прочитанных из EEPROM",
                            "Number of bytes read from EEPROM",
                        ));
                    }
                });

                section_header_t(
                    ui,
                    l.pick("Запись EEPROM", "EEPROM write"),
                    l.pick(
                        "Запись байтов в EEPROM; требуется подтверждение и поддержка прошивки",
                        "Write bytes to EEPROM; confirmation and firmware support are required",
                    ),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    field_w(
                        ui,
                        wide,
                        l.pick("Данные (hex)", "Data (hex)"),
                        l.pick(
                            "Байты для записи в виде hex-строки, например 00ff10",
                            "Bytes to write as a hex string, e.g. 00ff10",
                        ),
                        |ui| {
                            ui.add_sized(
                                [wide, 30.0],
                                egui::TextEdit::singleline(&mut ctx.state.hw.eeprom_hex)
                                    .code_editor(),
                            );
                        },
                    );
                });
                ui.add_space(8.0);
                action_row(ui, |ui| {
                    ui.checkbox(
                        &mut ctx.state.hw.confirm_write,
                        l.pick("Подтверждаю запись в EEPROM", "I confirm the EEPROM write"),
                    )
                    .on_hover_text(l.pick(
                        "Поставьте галочку, чтобы разрешить запись в энергонезависимую память",
                        "Tick to allow writing to non-volatile memory",
                    ));
                    if btn_warning(
                        ui,
                        l.pick("Записать EEPROM", "Write EEPROM"),
                        !busy && leased && ctx.state.hw.unlock_id.is_some() && ctx.state.hw.confirm_write && fwdiag_eeprom_write,
                        l.pick(
                            "Необратимо изменить память настроек приёмника",
                            "Permanently modify the receiver settings memory",
                        ),
                    ) {
                        match (
                            parse_u32(&ctx.state.hw.eeprom_addr),
                            parse_hex(&ctx.state.hw.eeprom_hex),
                        ) {
                            (Ok(addr @ 0..=0xFFFF), Ok(data)) => {
                                let req = DiagRequest::EepromWrite {
                                    slot_id: ctx.state.hw.slot_id,
                                    generation: ctx.state.hw.generation,
                                    addr: addr as u16,
                                    data,
                                    confirm: ctx.state.hw.confirm_write,
                                };
                                if ctx.state.hw.begin() {
                                    ctx.diag_request(req);
                                }
                            }
                            (Err(e), _) | (_, Err(e)) => {
                                ctx.state.hw.last_result = Some(UiMessage::err(e));
                            }
                            _ => {
                                ctx.state.hw.last_result = Some(UiMessage::err(
                                    l.pick(
                                        "EEPROM: адрес вне диапазона 0–65535",
                                        "EEPROM: address out of range 0–65535",
                                    )
                                    .to_string(),
                                ));
                            }
                        }
                    }
                });

                section_header_t(
                    ui,
                    l.pick("Режим прошивки", "Firmware mode"),
                    l.pick(
                        "Перезагрузка приёмника в служебный ROM-loader для обновления прошивки",
                        "Reboot the receiver into the firmware ROM-loader for firmware updates",
                    ),
                );
                action_row(ui, |ui| {
                    ui.checkbox(
                        &mut ctx.state.hw.confirm_reboot,
                        l.pick(
                            "Подтверждаю перезагрузку в режим прошивки",
                            "I confirm reboot to firmware mode",
                        ),
                    )
                    .on_hover_text(l.pick(
                        "Приёмник перезагрузится в служебный режим; обычный приём остановится",
                        "The receiver reboots into firmware mode; normal reception stops",
                    ));
                    if btn_danger(
                        ui,
                        l.pick("Перезагрузить в ROM-loader", "Reboot to ROM-loader"),
                        !busy && leased && ctx.state.hw.unlock_id.is_some() && ctx.state.hw.confirm_reboot && fwdiag_basic,
                        l.pick(
                            "Перезагрузить приёмник в служебный режим прошивки",
                            "Reboot the receiver into firmware mode",
                        ),
                    ) {
                        let req = DiagRequest::RebootLoader {
                            slot_id: ctx.state.hw.slot_id,
                            generation: ctx.state.hw.generation,
                            confirm: ctx.state.hw.confirm_reboot,
                        };
                        if ctx.state.hw.begin() {
                            ctx.diag_request(req);
                        }
                    }
                });
            });
            ui.add_space(12.0);

            card(ui, |ui| {
                card_title(
                    ui,
                    l.pick("Журнал действий (AuditLog)", "Action audit log (AuditLog)"),
                    Some(l.pick(
                        "Последние действия панели и службы",
                        "Latest panel and service actions",
                    )),
                );
                if let Some(err) = &ctx.state.audit.error {
                    ui.label(RichText::new(err).size(11.5).color(WARNING));
                }
                console_frame(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(240.0)
                        .id_salt("audit_log")
                        .stick_to_bottom(true)
                        .show(ui, |ui| {
                            if ctx.state.audit.entries.is_empty() {
                                ui.label(
                                    RichText::new(l.pick(
                                        "Журнал действий не загружен — нажмите «Обновить журнал действий»",
                                        "Audit log not loaded — click “Refresh audit log”",
                                    ))
                                    .size(11.5)
                                    .color(MUTED),
                                );
                            }
                            for a in &ctx.state.audit.entries {
                                ui.label(
                                    RichText::new(format!(
                                        "#{} pid={} op=0x{:04x} status={} {}={} L{}: {}",
                                        a.seq,
                                        a.client_pid,
                                        a.opcode,
                                        a.status,
                                        l.pick("слот", "slot"),
                                        a.slot_id,
                                        a.level,
                                        a.detail
                                    ))
                                    .monospace()
                                    .size(11.5)
                                    .color(TEXT),
                                );
                            }
                        });
                });
            });
        });
}

fn parse_u32(s: &str) -> Result<u32, String> {
    let t = s.trim();
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        u32::from_str_radix(hex, 16).map_err(|_| format!("«{s}»: hex expected"))
    } else {
        t.parse::<u32>()
            .map_err(|_| format!("«{s}»: number expected"))
    }
}

fn parse_hex(s: &str) -> Result<Vec<u8>, String> {
    let t: String = s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != ',')
        .collect();
    let t = t
        .strip_prefix("0x")
        .or_else(|| t.strip_prefix("0X"))
        .unwrap_or(&t);
    if t.is_empty() || !t.len().is_multiple_of(2) || !t.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("hex: byte sequence expected (e.g. 00ff10)".to_string());
    }
    let mut out = Vec::new();
    let bytes = t.as_bytes();
    for i in (0..bytes.len()).step_by(2) {
        let hi = (bytes[i] as char).to_digit(16).unwrap() as u8;
        let lo = (bytes[i + 1] as char).to_digit(16).unwrap() as u8;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

fn parse_words(s: &str) -> Result<Vec<u32>, String> {
    let mut out = Vec::new();
    for t in s.split(|c: char| c.is_whitespace() || c == ',' || c == ';') {
        if t.is_empty() {
            continue;
        }
        out.push(parse_u32(t)?);
    }
    if out.is_empty() {
        return Err("BATCH: at least one word required".to_string());
    }
    Ok(out)
}
