//! Страница «Приёмник»: перечисление, выбор, освобождение и поток L2.

use eframe::egui::{self, CornerRadius, Frame, Margin, RichText, Stroke};

use crate::i18n;
use crate::pages::PageContext;
use crate::theme::{
    ACCENT, ACCENT_BG, ACCENT_TEXT, BORDER, CARD, DANGER, DANGER_BG, MUTED, SUCCESS, SUCCESS_BG,
    SURFACE, SURFACE_2, TEXT, WARNING, WARNING_BG,
};
use crate::widgets::{
    badge, btn_danger, btn_primary, btn_secondary, card, card_header, field, fmt_count, hint_text,
    page_header,
};
use panel_domain::diag::{owner_kind, SlotView};
use panel_domain::messages::ApiCmd;

fn slot_occupancy(l: i18n::Language, s: &SlotView) -> &'static str {
    if s.stream_state && s.owner_kind == owner_kind::LEGACY {
        l.pick("поток в другом приложении", "stream in another application")
    } else if s.stream_state {
        l.pick("поток активен", "stream active")
    } else if s.owner_kind == owner_kind::LEGACY {
        l.pick("открыт другим приложением", "opened by another application")
    } else if s.owner_kind == owner_kind::DIAG_LEASE || s.lease_id != 0 {
        l.pick("аренда диагностики", "diagnostic lease")
    } else {
        l.pick("недоступен", "unavailable")
    }
}

pub fn show(ui: &mut egui::Ui, ctx: &mut PageContext<'_>) {
    let l = ctx.lang;
    let mut do_refresh = false;
    let mut select: Option<String> = None;
    let mut release = false;
    let mut api_cmd: Option<ApiCmd> = None;

    egui::ScrollArea::vertical()
        .id_salt("page-device")
        .show(ui, |ui| {
            let busy = ctx.state.busy();
            let occupied_slots: Vec<SlotView> = ctx
                .state
                .monitor
                .data
                .as_ref()
                .map(|d| {
                    d.slots
                        .iter()
                        .filter(|s| s.present && !s.lease_available())
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            page_header(
                ui,
                l.pick("Приёмник", "Receiver"),
                l.pick(
                    "RSP1: выбор приёмника, запуск и остановка приёма данных",
                    "RSP1: select the receiver and start or stop the data stream",
                ),
                |ui| {
                    if btn_secondary(
                        ui,
                        l.pick("Обновить", "Refresh"),
                        !busy,
                        l.pick(
                            "Найти подключённые приёмники через sdrplay_api",
                            "Scan for connected receivers via sdrplay_api",
                        ),
                    ) {
                        do_refresh = true;
                    }
                    if busy {
                        let label = if ctx.state.scanning {
                            l.pick("Поиск приёмников…", "Scanning…")
                        } else if ctx.state.selecting {
                            l.pick("Подключение…", "Connecting…")
                        } else {
                            l.pick("Отключение…", "Releasing…")
                        };
                        ui.spinner();
                        ui.label(RichText::new(label).size(12.0).color(MUTED))
                            .on_hover_text(l.pick(
                                "Выполняется операция с приёмником через sdrplay_api и службу",
                                "A receiver operation is running through sdrplay_api and the service",
                            ));
                    }
                },
            );

            if let Some(e) = &ctx.state.devices_error {
                crate::widgets::banner(ui, false, &i18n::localize_message(l, e));
                ui.add_space(12.0);
            }

            if let Some(info) = &ctx.state.selected {
                Frame::new()
                    .fill(CARD)
                    .stroke(Stroke::new(1.0, ACCENT))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(16))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            crate::widgets::dot(ui, ACCENT);
                            ui.label(
                                RichText::new(l.pick("Выбранный приёмник", "Selected receiver"))
                                    .size(15.0)
                                    .strong()
                                    .color(TEXT),
                            );
                            badge(
                                ui,
                                l.pick("открыт службой", "open in service"),
                                ACCENT_TEXT,
                                ACCENT_BG,
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if btn_danger(
                                        ui,
                                        l.pick("Освободить", "Release"),
                                        !busy,
                                        l.pick(
                                            "Закрыть приёмник для приложения; другие программы снова смогут его использовать",
                                            "Close the receiver for this app; other applications can use it again",
                                        ),
                                    ) {
                                        release = true;
                                    }
                                },
                            );
                        });
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(format!("{}  ·  {}", info.model, info.serial))
                                .size(19.0)
                                .strong()
                                .color(TEXT),
                        )
                        .on_hover_text(l.pick(
                            "Модель и серийный номер выбранного приёмника",
                            "Model and serial number of the selected receiver",
                        ));
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            badge(
                                ui,
                                &l.fmt(
                                    || format!("плата hwVer {}", info.hw_ver),
                                    || format!("board hwVer {}", info.hw_ver),
                                ),
                                TEXT,
                                SURFACE_2,
                            );
                            ui.label(
                                RichText::new(l.pick(
                                    "Аппаратная версия платы приёмника",
                                    "Receiver board hardware version",
                                ))
                                .size(10.5)
                                .color(MUTED),
                            );
                            badge(
                                ui,
                                &l.fmt(
                                    || format!("тюнер {}", info.tuner),
                                    || format!("tuner {}", info.tuner),
                                ),
                                TEXT,
                                SURFACE_2,
                            );
                            badge(
                                ui,
                                &l.fmt(
                                    || format!("режим RSPduo {}", info.rsp_duo_mode),
                                    || format!("RSPduo mode {}", info.rsp_duo_mode),
                                ),
                                TEXT,
                                SURFACE_2,
                            );
                        });
                        hint_text(
                            ui,
                            l.pick(
                                "hwVer — аппаратная версия платы, тюнер — активный тюнер (A), режим RSPduo — режим работы RSPduo (0 для одиночного RSP1).",
                                "hwVer is the board hardware version, tuner is the active tuner (A), RSPduo mode is the RSPduo operating mode (0 for a single RSP1).",
                            ),
                        );
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(l.pick(
                                "Приёмник открыт службой. Пока он выбран, другие программы не смогут с ним работать.",
                                "The receiver is open in the service. While selected, other applications cannot use it.",
                            ))
                            .size(12.0)
                            .color(MUTED),
                        );
                    });
                ui.add_space(12.0);

                let mut draft = ctx.state.session.draft.clone();
                let gr_min = if draft.min_gr == 0 { 0 } else { 20 };
                let mut edited = false;
                let busy_l2 = ctx.state.session.busy;
                let initialized = ctx.state.session.initialized;
                let hw_ver = ctx
                    .state
                    .selected
                    .as_ref()
                    .map(|d| d.hw_ver)
                    .unwrap_or(0);
                // RSP1 (hwVer=1) принимает до 1 ГГц; более новые модели — до 2 ГГц.
                let rf_max_mhz = if hw_ver == 1 { 1000.0 } else { 2000.0 };
                let lna_max = if hw_ver == 1 { 3u8 } else { 9u8 };
                card(ui, |ui| {
                    card_header(
                        ui,
                        l.pick("Приём и поток данных (L2)", "Reception & data stream (L2)"),
                        Some(l.pick(
                            "Параметры приёма (sdrplay_api 3.15): чтение, запуск потока, применение изменений, остановка",
                            "Reception settings (sdrplay_api 3.15): read, start stream, apply changes, stop",
                        )),
                        |ui| {
                            let (txt, fg, bg) = if initialized {
                                (
                                    l.pick("Поток запущен", "Stream running"),
                                    SUCCESS,
                                    SUCCESS_BG,
                                )
                            } else {
                                (
                                    l.pick("Поток не запущен", "Stream not started"),
                                    WARNING,
                                    WARNING_BG,
                                )
                            };
                            badge(ui, txt, fg, bg);
                        },
                    );
                    if let Some(err) = &ctx.state.session.error {
                        ui.label(
                            RichText::new(i18n::localize_message(l, err))
                                .size(12.0)
                                .color(DANGER),
                        )
                        .on_hover_text(l.pick(
                            "Ошибка последней операции с потоком или параметрами",
                            "Error from the last stream or parameter operation",
                        ));
                    }
                    ui.add_space(4.0);
                    let grid_cols = if ui.available_width() >= 860.0 {
                        4
                    } else {
                        2
                    };
                    egui::Grid::new("l2_params")
                        .num_columns(grid_cols)
                        .spacing([18.0, 10.0])
                        .show(ui, |ui| {
                            field(
                                ui,
                                l.pick("Частота настройки (RF), МГц", "Tuning frequency (RF), MHz"),
                                l.pick(
                                    "Центральная частота, на которой принимается эфир, в мегагерцах",
                                    "Centre frequency of reception in MHz",
                                ),
                                |ui| {
                                    let mut rf_mhz = draft.rf_hz / 1e6;
                                    if ui
                                        .add(
                                            egui::DragValue::new(&mut rf_mhz)
                                                .speed(0.1)
                                                .range(0.01..=rf_max_mhz),
                                        )
                                        .changed()
                                    {
                                        draft.rf_hz = rf_mhz * 1e6;
                                        edited = true;
                                    }
                                },
                            );
                            field(
                                ui,
                                l.pick(
                                    "Частота дискретизации (fs), МГц",
                                    "Sample rate (fs), MHz",
                                ),
                                l.pick(
                                    "Сколько отсчётов сигнала берётся в секунду, в мегагерцах",
                                    "How many samples per second are taken, in MHz",
                                ),
                                |ui| {
                                    let mut fs_mhz = draft.fs_hz / 1e6;
                                    if ui
                                        .add(
                                            egui::DragValue::new(&mut fs_mhz)
                                                .speed(0.1)
                                                .range(2.0..=10.0),
                                        )
                                        .changed()
                                    {
                                        draft.fs_hz = fs_mhz * 1e6;
                                        edited = true;
                                    }
                                },
                            );
                            field(
                                ui,
                                l.pick("Полоса (bw), кГц", "Bandwidth (bw), kHz"),
                                l.pick(
                                    "Ширина полосы приёма в килогерцах",
                                    "Reception bandwidth in kHz",
                                ),
                                |ui| {
                                    let mut bw = draft.bw_type;
                                    egui::ComboBox::from_id_salt("l2_bw")
                                        .selected_text(format!("{bw}"))
                                        .show_ui(ui, |ui| {
                                            for v in
                                                [200u32, 300, 600, 1536, 5000, 6000, 7000, 8000]
                                            {
                                                if ui
                                                    .selectable_value(&mut bw, v, format!("{v}"))
                                                    .changed()
                                                {
                                                    edited = true;
                                                }
                                            }
                                        });
                                    draft.bw_type = bw;
                                },
                            );
                            field(
                                ui,
                                l.pick(
                                    "Промежуточная частота (IF), кГц",
                                    "Intermediate frequency (IF), kHz",
                                ),
                                l.pick(
                                    "Смещение сигнала после переноса вниз, в килогерцах",
                                    "Offset after down-conversion, in kHz",
                                ),
                                |ui| {
                                    let mut iff = draft.if_type as i32;
                                    egui::ComboBox::from_id_salt("l2_if")
                                        .selected_text(format!("{iff}"))
                                        .show_ui(ui, |ui| {
                                            for v in [0i32, 450, 1620, 2048] {
                                                if ui
                                                    .selectable_value(&mut iff, v, format!("{v}"))
                                                    .changed()
                                                {
                                                    edited = true;
                                                }
                                            }
                                        });
                                    draft.if_type = iff.max(0) as u32;
                                },
                            );
                            ui.end_row();
                            field(
                                ui,
                                l.pick("Ослабление усиления (GR), дБ", "Gain reduction (GR), dB"),
                                l.pick(
                                    "Насколько ослаблено усиление входного тракта",
                                    "How much the input gain is reduced",
                                ),
                                |ui| {
                                    if ui
                                        .add(egui::DragValue::new(&mut draft.gr_db).range(gr_min..=59))
                                        .changed()
                                    {
                                        edited = true;
                                    }
                                },
                            );
                            field(
                                ui,
                                l.pick("Усилитель LNA", "LNA state"),
                                l.pick(
                                    "Ступень малошумящего входного усилителя: определяет чувствительность",
                                    "Low-noise amplifier step: controls sensitivity",
                                ),
                                |ui| {
                                    if ui
                                        .add(egui::DragValue::new(&mut draft.lna_state).range(0..=lna_max))
                                        .changed()
                                    {
                                        edited = true;
                                    }
                                },
                            );
                            field(
                                ui,
                                l.pick("АРУ (AGC)", "AGC mode"),
                                l.pick(
                                    "Автоматическая регулировка усиления: подбирает усиление под сигнал",
                                    "Automatic gain control: adjusts gain to the signal",
                                ),
                                |ui| {
                                    if ui
                                        .add(egui::DragValue::new(&mut draft.agc_mode).range(0..=4))
                                        .changed()
                                    {
                                        edited = true;
                                    }
                                },
                            );
                            field(
                                ui,
                                l.pick("Гетеродин (LO)", "LO mode"),
                                l.pick(
                                    "Режим внутреннего гетеродина, переносящего сигнал вниз (1 — авто)",
                                    "Local oscillator mode used for down-conversion (1 — auto)",
                                ),
                                |ui| {
                                    let mut lo = draft.lo_mode.max(1);
                                    egui::ComboBox::from_id_salt("l2_lo")
                                        .selected_text(format!("{lo}"))
                                        .show_ui(ui, |ui| {
                                            for (v, label) in [
                                                (1u8, l.pick("1 — авто", "1 — auto")),
                                                (2, l.pick("2 — 120 МГц", "2 — 120 MHz")),
                                                (3, l.pick("3 — 144 МГц", "3 — 144 MHz")),
                                                (4, l.pick("4 — 168 МГц", "4 — 168 MHz")),
                                            ] {
                                                if ui
                                                    .selectable_value(&mut lo, v, label)
                                                    .changed()
                                                {
                                                    edited = true;
                                                }
                                            }
                                        });
                                    draft.lo_mode = lo;
                                },
                            );
                            ui.end_row();
                            field(
                                ui,
                                l.pick("Прореживание (децимация)", "Decimation"),
                                l.pick(
                                    "Во сколько раз уменьшается число отсчётов после цифровой обработки (только степени двойки)",
                                    "Factor by which the sample count is reduced by DSP (powers of two only)",
                                ),
                                |ui| {
                                    let mut dec = draft.decimation;
                                    egui::ComboBox::from_id_salt("l2_decimation")
                                        .selected_text(format!("{dec}"))
                                        .show_ui(ui, |ui| {
                                            for v in [1u16, 2, 4, 8, 16, 32] {
                                                if ui
                                                    .selectable_value(&mut dec, v, format!("{v}"))
                                                    .changed()
                                                {
                                                    edited = true;
                                                }
                                            }
                                        });
                                    draft.decimation = dec;
                                },
                            );
                            field(
                                ui,
                                l.pick("Коррекция частоты (ppm)", "Frequency correction (ppm)"),
                                l.pick(
                                    "Поправка на неточность кварца приёмника, миллионные доли",
                                    "Correction for receiver crystal inaccuracy, parts per million",
                                ),
                                |ui| {
                                    if ui
                                        .add(
                                            egui::DragValue::new(&mut draft.ppm)
                                                .range(-1000.0..=1000.0),
                                        )
                                        .changed()
                                    {
                                        edited = true;
                                    }
                                },
                            );
                            ui.vertical(|ui| {
                                let corr_tip = l.pick(
                                    "Цифровые компенсации неидеальности приёмника",
                                    "Digital compensations for receiver imperfections",
                                );
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(l.pick("Коррекции", "Corrections"))
                                            .size(11.5)
                                            .color(MUTED),
                                    )
                                    .on_hover_text(corr_tip);
                                    crate::widgets::help_marker(ui, corr_tip);
                                });
                                ui.horizontal_wrapped(|ui| {
                                    if ui
                                        .checkbox(
                                            &mut draft.dc_enable,
                                            l.pick("Смещение нуля (DC)", "DC offset (DC)"),
                                        )
                                        .on_hover_text(l.pick(
                                            "Убирает постоянную составляющую (смещение нуля) из сигнала",
                                            "Removes the zero-frequency offset from the signal",
                                        ))
                                        .changed()
                                    {
                                        edited = true;
                                    }
                                    if ui
                                        .checkbox(
                                            &mut draft.iq_enable,
                                            l.pick("Квадратурный баланс (IQ)", "Quadrature balance (IQ)"),
                                        )
                                        .on_hover_text(l.pick(
                                            "Компенсирует разницу амплитуд/фаз I и Q каналов",
                                            "Compensates amplitude/phase imbalance between I and Q",
                                        ))
                                        .changed()
                                    {
                                        edited = true;
                                    }
                                });
                                hint_text(
                                    ui,
                                    l.pick(
                                        "DC убирает постоянную составляющую; IQ компенсирует разницу амплитуд и фаз I/Q — включайте после прогрева приёмника.",
                                        "DC removes the zero-frequency offset; IQ compensates I/Q amplitude and phase imbalance — enable after warm-up.",
                                    ),
                                );
                            });
                            // Режим ADS-B: заполняет 4-ю ячейку сетки; параметр есть в модели,
                            // но не выводился в UI (раньше молча сбрасывался в 0 при каждом Init).
                            field(
                                ui,
                                l.pick("Режим ADS-B", "ADS-B mode"),
                                l.pick(
                                    "Режим тракта ADS-B: 0 — с децимацией, 1 — low-pass без децимации, 2 — band-pass 2 МГц, 3 — band-pass 3 МГц",
                                    "ADS-B sample-path mode: 0 — with decimation, 1 — low-pass without decimation, 2 — band-pass 2 MHz, 3 — band-pass 3 MHz",
                                ),
                                |ui| {
                                    let mut adsb = draft.adsb_mode;
                                    egui::ComboBox::from_id_salt("l2_adsb")
                                        .selected_text(format!("{adsb}"))
                                        .show_ui(ui, |ui| {
                                            for (v, label) in [
                                                (0u32, l.pick("0 — с децимацией", "0 — with decimation")),
                                                (1, l.pick("1 — low-pass без децимации", "1 — low-pass, no decimation")),
                                                (2, l.pick("2 — band-pass 2 МГц", "2 — band-pass 2 MHz")),
                                                (3, l.pick("3 — band-pass 3 МГц", "3 — band-pass 3 MHz")),
                                            ] {
                                                if ui
                                                    .selectable_value(&mut adsb, v, label)
                                                    .changed()
                                                {
                                                    edited = true;
                                                }
                                            }
                                        });
                                    draft.adsb_mode = adsb;
                                },
                            );
                            ui.end_row();
                        });
                    ui.add_space(6.0);
                    egui::CollapsingHeader::new(l.pick("Дополнительно (L2)", "Advanced (L2)"))
                        .default_open(false)
                        .show(ui, |ui| {
                            egui::Grid::new("l2_advanced")
                                .num_columns(grid_cols)
                                .spacing([18.0, 10.0])
                                .show(ui, |ui| {
                                    field(
                                        ui,
                                        l.pick("Режим USB (mode)", "USB mode (mode)"),
                                        l.pick(
                                            "ISOCH (0) или BULK (1); mode применяется только при Init",
                                            "ISOCH (0) or BULK (1); mode applies at Init only",
                                        ),
                                        |ui| {
                                            let mut v = draft.mode;
                                            ui.add_enabled_ui(!initialized, |ui| {
                                                egui::ComboBox::from_id_salt("l2_mode")
                                                    .selected_text(if v == 0 { "0 — ISOCH" } else { "1 — BULK" })
                                                    .show_ui(ui, |ui| {
                                                        for (value, text) in [
                                                            (0u8, "0 — ISOCH"),
                                                            (1u8, "1 — BULK"),
                                                        ] {
                                                            if ui
                                                                .selectable_value(&mut v, value, text)
                                                                .changed()
                                                            {
                                                                edited = true;
                                                            }
                                                        }
                                                    });
                                            });
                                            draft.mode = v;
                                        },
                                    );
                                    field(
                                        ui,
                                        l.pick("Минимальное gRdB", "Minimum gRdB"),
                                        l.pick(
                                            "minGr: 20 — обычный, 0 — расширенный (Tuner_GrLimits)",
                                            "minGr: 20 normal, 0 extended (Tuner_GrLimits)",
                                        ),
                                        |ui| {
                                            let mut v = draft.min_gr;
                                            egui::ComboBox::from_id_salt("l2_min_gr")
                                                .selected_text(if v == 0 { "0 — extended" } else { "20 — normal" })
                                                .show_ui(ui, |ui| {
                                                    for (value, text) in [
                                                        (20i32, "20 — normal"),
                                                        (0i32, "0 — extended"),
                                                    ] {
                                                        if ui
                                                            .selectable_value(&mut v, value, text)
                                                            .changed()
                                                        {
                                                            edited = true;
                                                        }
                                                    }
                                                });
                                            draft.min_gr = v;
                                        },
                                    );
                                    field(
                                        ui,
                                        l.pick("Wideband децимации", "Decimation wideband"),
                                        l.pick(
                                            "decimation.wideBandSignal (0/1/2)",
                                            "decimation.wideBandSignal (0/1/2)",
                                        ),
                                        |ui| {
                                            let mut v = draft.decimation_wide_band;
                                            egui::ComboBox::from_id_salt("l2_dec_wide")
                                                .selected_text(format!("{v}"))
                                                .show_ui(ui, |ui| {
                                                    for value in [0u8, 1, 2] {
                                                        if ui
                                                            .selectable_value(&mut v, value, format!("{value}"))
                                                            .changed()
                                                        {
                                                            edited = true;
                                                        }
                                                    }
                                                });
                                            draft.decimation_wide_band = v;
                                        },
                                    );
                                    field(
                                        ui,
                                        l.pick("RF syncUpdate", "RF syncUpdate"),
                                        l.pick(
                                            "Синхронное применение обновления RF (rfFreq.syncUpdate)",
                                            "Synchronous RF update (rfFreq.syncUpdate)",
                                        ),
                                        |ui| {
                                            let mut v = draft.rf_sync_update != 0;
                                            if ui.checkbox(&mut v, l.pick("вкл", "on")).changed() {
                                                draft.rf_sync_update = u8::from(v);
                                                edited = true;
                                            }
                                        },
                                    );
                                    ui.end_row();

                                    field(
                                        ui,
                                        l.pick("Gain syncUpdate", "Gain syncUpdate"),
                                        l.pick(
                                            "Синхронное применение обновления gain (gain.syncUpdate)",
                                            "Synchronous gain update (gain.syncUpdate)",
                                        ),
                                        |ui| {
                                            let mut v = draft.gain_sync_update != 0;
                                            if ui.checkbox(&mut v, l.pick("вкл", "on")).changed() {
                                                draft.gain_sync_update = u8::from(v);
                                                edited = true;
                                            }
                                        },
                                    );
                                    field(
                                        ui,
                                        l.pick("fs syncUpdate", "fs syncUpdate"),
                                        l.pick(
                                            "Синхронное применение частоты дискретизации",
                                            "Synchronous sample-rate update",
                                        ),
                                        |ui| {
                                            let mut v = draft.fs_sync_update != 0;
                                            if ui.checkbox(&mut v, l.pick("вкл", "on")).changed() {
                                                draft.fs_sync_update = u8::from(v);
                                                edited = true;
                                            }
                                        },
                                    );
                                    field(
                                        ui,
                                        l.pick("fs reCal", "fs reCal"),
                                        l.pick(
                                            "Принудительная рекалибровка PLL ADC при обновлении fs",
                                            "Force ADC PLL recalibration on fs update",
                                        ),
                                        |ui| {
                                            let mut v = draft.fs_recal != 0;
                                            if ui.checkbox(&mut v, l.pick("вкл", "on")).changed() {
                                                draft.fs_recal = u8::from(v);
                                                edited = true;
                                            }
                                        },
                                    );
                                    field(
                                        ui,
                                        l.pick("AGC syncUpdate", "AGC syncUpdate"),
                                        l.pick(
                                            "Для RSP1/RSP1A не поддерживается (должно быть 0)",
                                            "Not supported on RSP1/RSP1A (must be 0)",
                                        ),
                                        |ui| {
                                            ui.label(format!("{} (не поддерживается)", draft.agc_sync_update));
                                        },
                                    );
                                    ui.end_row();

                                    field(
                                        ui,
                                        l.pick("Sync sampleNum", "Sync sampleNum"),
                                        l.pick(
                                            "Отсчёт для синхронного обновления (Dev_SyncUpdate)",
                                            "Sample number for synchronous update (Dev_SyncUpdate)",
                                        ),
                                        |ui| {
                                            if ui
                                                .add(egui::DragValue::new(&mut draft.sync_sample_num))
                                                .changed()
                                            {
                                                edited = true;
                                            }
                                        },
                                    );
                                    field(
                                        ui,
                                        l.pick("Sync period", "Sync period"),
                                        l.pick("Период синхронного обновления", "Sync update period"),
                                        |ui| {
                                            if ui
                                                .add(egui::DragValue::new(&mut draft.sync_period))
                                                .changed()
                                            {
                                                edited = true;
                                            }
                                        },
                                    );
                                    field(
                                        ui,
                                        l.pick("Reset gain flag", "Reset gain flag"),
                                        l.pick(
                                            "Сброс pending-флага gain (Dev_ResetFlags)",
                                            "Reset gain pending flag (Dev_ResetFlags)",
                                        ),
                                        |ui| {
                                            let mut v = draft.reset_gain_update;
                                            if ui.checkbox(&mut v, l.pick("сбросить", "reset")).changed() {
                                                draft.reset_gain_update = v;
                                                edited = true;
                                            }
                                        },
                                    );
                                    field(
                                        ui,
                                        l.pick("Reset RF flag", "Reset RF flag"),
                                        l.pick(
                                            "Сброс pending-флага RF (Dev_ResetFlags)",
                                            "Reset RF pending flag (Dev_ResetFlags)",
                                        ),
                                        |ui| {
                                            let mut v = draft.reset_rf_update;
                                            if ui.checkbox(&mut v, l.pick("сбросить", "reset")).changed() {
                                                draft.reset_rf_update = v;
                                                edited = true;
                                            }
                                        },
                                    );
                                    ui.end_row();

                                    field(
                                        ui,
                                        l.pick("Reset fs flag", "Reset fs flag"),
                                        l.pick(
                                            "Сброс pending-флага fs (Dev_ResetFlags)",
                                            "Reset fs pending flag (Dev_ResetFlags)",
                                        ),
                                        |ui| {
                                            let mut v = draft.reset_fs_update;
                                            if ui.checkbox(&mut v, l.pick("сбросить", "reset")).changed() {
                                                draft.reset_fs_update = v;
                                                edited = true;
                                            }
                                        },
                                    );
                                    field(
                                        ui,
                                        l.pick("dcCal", "dcCal"),
                                        l.pick("Режим калибровки DC тюнера (0…5)", "Tuner DC calibration mode (0..5)"),
                                        |ui| {
                                            if ui
                                                .add(egui::DragValue::new(&mut draft.dc_cal).range(0..=5))
                                                .changed()
                                            {
                                                edited = true;
                                            }
                                        },
                                    );
                                    field(
                                        ui,
                                        l.pick("DC speedUp", "DC speedUp"),
                                        l.pick("Ускорение DC-калибровки (0/1)", "DC calibration speed-up (0/1)"),
                                        |ui| {
                                            if ui
                                                .add(egui::DragValue::new(&mut draft.dc_speedup).range(0..=1))
                                                .changed()
                                            {
                                                edited = true;
                                            }
                                        },
                                    );
                                    field(
                                        ui,
                                        l.pick("DC trackTime", "DC trackTime"),
                                        l.pick("Время трекинга DC (0…63)", "DC tracking time (0..63)"),
                                        |ui| {
                                            if ui
                                                .add(egui::DragValue::new(&mut draft.dc_track_time).range(0..=63))
                                                .changed()
                                            {
                                                edited = true;
                                            }
                                        },
                                    );
                                    ui.end_row();

                                    field(
                                        ui,
                                        l.pick("DC refreshRate", "DC refreshRate"),
                                        l.pick("Частота обновления DC (0…4095)", "DC refresh rate (0..4095)"),
                                        |ui| {
                                            if ui
                                                .add(
                                                    egui::DragValue::new(&mut draft.dc_refresh_rate_time)
                                                        .range(0..=4095),
                                                )
                                                .changed()
                                            {
                                                edited = true;
                                            }
                                        },
                                    );
                                    field(
                                        ui,
                                        l.pick("AGC setPoint", "AGC setPoint"),
                                        l.pick("Уставка АРУ в dBFS (-72…0)", "AGC setpoint in dBFS (-72..0)"),
                                        |ui| {
                                            if ui
                                                .add(
                                                    egui::DragValue::new(&mut draft.agc_setpoint_dbfs)
                                                        .range(-72..=0),
                                                )
                                                .changed()
                                            {
                                                edited = true;
                                            }
                                        },
                                    );
                                    field(
                                        ui,
                                        l.pick("AGC attack, мс", "AGC attack, ms"),
                                        l.pick("Время атаки AGC_CTRL_EN", "AGC_CTRL_EN attack time"),
                                        |ui| {
                                            if ui
                                                .add(egui::DragValue::new(&mut draft.agc_attack_ms))
                                                .changed()
                                            {
                                                edited = true;
                                            }
                                        },
                                    );
                                    field(
                                        ui,
                                        l.pick("AGC decay, мс", "AGC decay, ms"),
                                        l.pick("Время спада AGC_CTRL_EN", "AGC_CTRL_EN decay time"),
                                        |ui| {
                                            if ui.add(egui::DragValue::new(&mut draft.agc_decay_ms)).changed() {
                                                edited = true;
                                            }
                                        },
                                    );
                                    ui.end_row();

                                    field(
                                        ui,
                                        l.pick("AGC decay delay, мс", "AGC decay delay, ms"),
                                        l.pick("Задержка спада AGC_CTRL_EN", "AGC_CTRL_EN decay delay"),
                                        |ui| {
                                            if ui
                                                .add(egui::DragValue::new(&mut draft.agc_decay_delay_ms))
                                                .changed()
                                            {
                                                edited = true;
                                            }
                                        },
                                    );
                                    field(
                                        ui,
                                        l.pick("AGC decay threshold, дБ", "AGC decay threshold, dB"),
                                        l.pick(
                                            "Порог спада AGC_CTRL_EN",
                                            "AGC_CTRL_EN decay threshold",
                                        ),
                                        |ui| {
                                            if ui
                                                .add(egui::DragValue::new(&mut draft.agc_decay_threshold_db))
                                                .changed()
                                            {
                                                edited = true;
                                            }
                                        },
                                    );
                                    if let Some(p) = &ctx.state.session.params {
                                        field(
                                            ui,
                                            l.pick("samplesPerPkt (output)", "samplesPerPkt (output)"),
                                            l.pick(
                                                "Выходное поле API: число отсчётов в пакете",
                                                "API output field: samples per packet",
                                            ),
                                            |ui| {
                                                ui.label(format!("{}", p.samples_per_pkt));
                                            },
                                        );
                                        field(
                                            ui,
                                            l.pick("gainVals (output)", "gainVals (output)"),
                                            l.pick(
                                                "Выходные значения усиления curr / max / min",
                                                "Output gain values curr / max / min",
                                            ),
                                            |ui| {
                                                ui.label(format!(
                                                    "{:.1} / {:.1} / {:.1} dB",
                                                    p.gain_curr, p.gain_max, p.gain_min
                                                ));
                                            },
                                        );
                                    }
                                    ui.end_row();
                                });
                        });
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if btn_secondary(
                            ui,
                            l.pick("Прочитать параметры", "Read parameters"),
                            !busy_l2,
                            l.pick(
                                "Запросить текущие параметры приёма у службы (GetDeviceParams); поля формы заполнятся значениями приёмника",
                                "Request current reception settings from the service (GetDeviceParams); form fields will be filled",
                            ),
                        ) {
                            api_cmd = Some(ApiCmd::GetParams);
                        }
                        if btn_primary(
                            ui,
                            if initialized {
                                l.pick("Применить изменения", "Apply changes")
                            } else {
                                l.pick("Запустить поток", "Start stream")
                            },
                            !busy_l2,
                            if initialized {
                                l.pick(
                                    "Отправить изменённые параметры в работающий поток (Update)",
                                    "Send changed settings to the running stream (Update)",
                                )
                            } else {
                                l.pick(
                                    "Запустить приём и поток данных (Init). Приёмник начнёт передавать отсчёты",
                                    "Start reception and the data stream (Init). The receiver starts delivering samples",
                                )
                            },
                        ) {
                            api_cmd = Some(if initialized {
                                ApiCmd::Update(draft.clone())
                            } else {
                                ApiCmd::Init(draft.clone())
                            });
                        }
                        if btn_danger(
                            ui,
                            l.pick("Остановить поток", "Stop stream"),
                            !busy_l2 && initialized,
                            l.pick(
                                "Остановить приём и поток данных (Uninit)",
                                "Stop reception and the data stream (Uninit)",
                            ),
                        ) {
                            api_cmd = Some(ApiCmd::Uninit);
                        }
                        if busy_l2 {
                            ui.spinner();
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(l.fmt(
                                || {
                                    format!(
                                        "Данные потока: блоков {}, отсчётов {}",
                                        fmt_count(ctx.state.session.stream_blocks),
                                        fmt_count(ctx.state.session.stream_samples)
                                    )
                                },
                                || {
                                    format!(
                                        "Stream data: blocks {}, samples {}",
                                        fmt_count(ctx.state.session.stream_blocks),
                                        fmt_count(ctx.state.session.stream_samples)
                                    )
                                },
                            ))
                            .size(11.5)
                            .color(MUTED),
                        )
                        .on_hover_text(l.pick(
                            "Счётчики полученных блоков и отсчётов с момента запуска потока",
                            "Counters of received blocks and samples since the stream started",
                        ));
                        if !ctx.state.session.events.is_empty() {
                            // API может многократно присылать одно и то же событие;
                            // показываем последние уникальные, чтобы строка не раздувала страницу.
                            let mut recent: Vec<&str> = Vec::new();
                            for e in ctx.state.session.events.iter().rev() {
                                if !recent.contains(&e.as_str()) {
                                    recent.push(e);
                                    if recent.len() == 3 {
                                        break;
                                    }
                                }
                            }
                            recent.reverse();
                            ui.label(
                                RichText::new(format!(
                                    "{} ({}): {}",
                                    l.pick("События", "Events"),
                                    ctx.state.session.events.len(),
                                    recent.join("; ")
                                ))
                                .size(11.5)
                                .color(MUTED),
                            )
                            .on_hover_text(l.pick(
                                "Уведомления от API приёмника (например, изменение усиления)",
                                "Notifications from the receiver API (e.g., gain changes)",
                            ));
                        }
                    });
                });
                ui.add_space(12.0);
                if edited {
                    ctx.state.session.draft = draft;
                }
            } else {
                ui.label(
                    RichText::new(l.pick(
                        "Приёмник не выбран. Нажмите «Выбрать», чтобы открыть приёмник в службе.",
                        "No receiver selected. Click “Select” to open a receiver in the service.",
                    ))
                    .size(12.5)
                    .color(MUTED),
                );
                ui.add_space(12.0);
            }

            let unselected: Vec<_> = ctx
                .state
                .devices
                .iter()
                .filter(|d| !ctx.state.is_selected(d))
                .collect();
            if ctx.state.selected.is_none() && ctx.state.devices.is_empty() && !busy {
                let busy_known = !occupied_slots.is_empty();
                card(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(18.0);
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(44.0, 44.0), egui::Sense::hover());
                        ui.painter().circle_filled(rect.center(), 20.0, SURFACE);
                        ui.painter().circle_stroke(
                            rect.center(),
                            7.0,
                            Stroke::new(2.0, if busy_known { WARNING } else { MUTED }),
                        );
                        ui.add_space(8.0);
                        if busy_known {
                            ui.label(
                                RichText::new(l.pick(
                                    "Приёмник найден, но занят другим приложением",
                                    "Receiver found, but busy in another application",
                                ))
                                .size(15.0)
                                .strong()
                                .color(TEXT),
                            );
                            ui.label(
                                RichText::new(l.pick(
                                    "Устройство есть в системе, но сейчас используется другим приложением — поэтому sdrplay_api не показывает его в списке выбора.",
                                    "The device is present in the system but is currently in use by another application, so sdrplay_api does not list it for selection.",
                                ))
                                .size(12.0)
                                .color(MUTED),
                            );
                            ui.add_space(6.0);
                            for s in &occupied_slots {
                                let mut details = format!("{} · hwVer {}", s.serial, s.hw_ver);
                                if s.owner_pid != 0 {
                                    details.push_str(&format!(" · PID {}", s.owner_pid));
                                }
                                details.push_str(" · ");
                                details.push_str(slot_occupancy(l, s));
                                ui.label(
                                    RichText::new(details)
                                        .monospace()
                                        .size(12.0)
                                        .color(TEXT),
                                );
                            }
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(l.pick(
                                    "Остановите приём в другой программе (например, SDR++) и нажмите «Обновить» — приёмник снова появится в списке.",
                                    "Stop reception in the other application (for example, SDR++) and click “Refresh” — the receiver will appear in the list again.",
                                ))
                                .size(12.0)
                                .color(MUTED),
                            );
                        } else {
                            ui.label(
                                RichText::new(l.pick("Приёмники не найдены", "No receivers found"))
                                    .size(15.0)
                                    .strong()
                                    .color(TEXT),
                            );
                            ui.label(
                                RichText::new(l.pick(
                                    "Проверьте, что RSP1 подключён по USB, а служба SDRplayAPIService запущена.",
                                    "Check that the RSP1 is connected via USB and the SDRplayAPIService is running.",
                                ))
                                .size(12.0)
                                .color(MUTED),
                            );
                        }
                        ui.add_space(18.0);
                    });
                });
            } else if !unselected.is_empty() {
                for d in unselected {
                    Frame::new()
                        .fill(CARD)
                        .stroke(Stroke::new(1.0, BORDER))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(14))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(&d.model)
                                                .size(16.0)
                                                .strong()
                                                .color(TEXT),
                                        );
                                        ui.label(
                                            RichText::new(&d.serial)
                                                .monospace()
                                                .size(12.5)
                                                .color(MUTED),
                                        );
                                        if d.valid {
                                            badge(
                                                ui,
                                                l.pick("доступен", "available"),
                                                SUCCESS,
                                                SUCCESS_BG,
                                            );
                                        } else {
                                            badge(
                                                ui,
                                                l.pick("недоступен", "unavailable"),
                                                DANGER,
                                                DANGER_BG,
                                            );
                                        }
                                    });
                                    ui.add_space(2.0);
                                    ui.label(
                                        RichText::new(format!(
                                            "hwVer {} · tuner {} · rspDuoMode {}",
                                            d.hw_ver, d.tuner, d.rsp_duo_mode
                                        ))
                                        .size(12.0)
                                        .color(MUTED),
                                    );
                                    if d.has_handle {
                                        ui.label(
                                            RichText::new(l.pick(
                                                "Открыт службой (handle)",
                                                "Open in service (handle)",
                                            ))
                                            .size(11.5)
                                            .color(MUTED),
                                        );
                                    }
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let can_select = !busy && ctx.state.selected.is_none();
                                        if btn_secondary(
                                            ui,
                                            l.pick("Выбрать", "Select"),
                                            can_select,
                                            l.pick(
                                                "Открыть приёмник для приложения (SelectDevice)",
                                                "Open the receiver for this app (SelectDevice)",
                                            ),
                                        ) {
                                            select = Some(d.serial.clone());
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(8.0);
                }
            }

            ui.add_space(4.0);
            card(ui, |ui| {
                crate::widgets::card_title(
                    ui,
                    l.pick("Как это работает", "How it works"),
                    Some(l.pick(
                        "Краткая схема выбора приёмника, запуска потока и управления параметрами",
                        "Brief guide to selecting a receiver, starting the stream and editing parameters",
                    )),
                );
                let lines = [
                    l.pick(
                        "Перечисление и выбор идут через sdrplay_api.dll; служба остаётся владельцем USB-устройства.",
                        "Enumeration and selection use sdrplay_api.dll; the service remains the owner of the USB device.",
                    ),
                    l.pick(
                        "«Выбрать» открывает приёмник в службе, «Освободить» — закрывает его для других задач.",
                        "“Select” opens the receiver in the service; “Release” frees it for other tasks.",
                    ),
                    l.pick(
                        "«Запустить поток» начинает приём, «Применить изменения» меняет параметры на ходу, «Остановить поток» завершает приём.",
                        "“Start stream” begins reception, “Apply changes” updates settings on the fly, “Stop stream” ends reception.",
                    ),
                    l.pick(
                        "Счётчики и события видны в карточке приёма, подробные показатели — в «Мониторинге».",
                        "Counters and events are shown in the stream card; detailed metrics are in Monitoring.",
                    ),
                ];
                for line in lines {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("•").size(12.0).color(ACCENT));
                        ui.label(RichText::new(line).size(12.0).color(MUTED));
                    });
                }
            });
        });

    if do_refresh {
        ctx.refresh_devices();
    }
    if let Some(serial) = select {
        ctx.select_device(serial);
    }
    if release {
        ctx.release_device();
    }
    if let Some(cmd) = api_cmd {
        ctx.state.session.busy = true;
        ctx.api_cmd(cmd);
    }
}
