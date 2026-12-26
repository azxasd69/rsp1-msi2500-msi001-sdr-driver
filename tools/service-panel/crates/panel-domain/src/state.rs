//! Явная модель состояния панели и pure-переходы между состояниями.

use std::collections::VecDeque;

use crate::capabilities::ConnectionSnapshot;
use crate::config::{ConfigApplyResult, ConfigDraft, ConfigSnapshot};
use crate::diag::{
    section, AuditEntry, DeviceParamsView, DeviceView, DiagResponse, DiagTag, EventView, FwLogView,
    LogEntry, MonitorData,
};
use crate::domain::{DeviceInfo, DeviceParamsEdit, ServiceSnapshot};
use crate::messages::{ActionEvent, ApiEvent, DiagEvent};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiMessage {
    pub ok: bool,
    pub text: String,
}

impl UiMessage {
    pub fn ok(text: impl Into<String>) -> Self {
        Self {
            ok: true,
            text: text.into(),
        }
    }

    pub fn err(text: impl Into<String>) -> Self {
        Self {
            ok: false,
            text: text.into(),
        }
    }
}

#[derive(Default)]
pub struct ConfigState {
    pub snapshot: Option<ConfigSnapshot>,
    pub draft: Option<ConfigDraft>,
    pub busy: bool,
    pub message: Option<UiMessage>,
    pub dirty: bool,
    last_attempt: Option<std::time::Instant>,
}

impl ConfigState {
    pub fn begin(&mut self) -> bool {
        if self.busy {
            return false;
        }
        self.busy = true;
        self.last_attempt = Some(std::time::Instant::now());
        true
    }

    /// Автозапрос снимка после ошибки повторяется не чаще раза в 2 с.
    pub fn auto_load_due(&self) -> bool {
        !self.busy
            && self.snapshot.is_none()
            && self
                .last_attempt
                .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(2))
    }

    pub fn loaded(&mut self, snap: ConfigSnapshot) {
        self.draft = Some(ConfigDraft::from_snapshot(&snap));
        self.snapshot = Some(snap);
        self.dirty = false;
        self.busy = false;
    }

    pub fn note(&mut self, msg: UiMessage) {
        self.message = Some(msg.clone());
        self.busy = false;
    }
}

/// Точка истории мониторинга для графиков (sparkline).
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryPoint {
    pub ts_ns: u64,
    pub blocks_per_s: f64,
    pub published_per_s: f64,
    pub gap_delta: u64,
    pub gap_samples_delta: u64,
    pub iso_error_delta: u64,
    pub transport_bytes_per_s: Option<f64>,
}

pub const MAX_HISTORY_POINTS: usize = 120;

struct HistoryPrev {
    slot_id: u16,
    generation: u32,
    ts_ns: u64,
    blocks: u64,
    published: u64,
    gap_blocks: u64,
    gap_samples: u64,
    iso_errors: u64,
    transport_bytes: Option<u64>,
}

#[derive(Default)]
pub struct MonitorState {
    pub data: Option<MonitorData>,
    pub busy: bool,
    pub error: Option<String>,
    pub selected_slot: Option<u16>,
    pub history: VecDeque<HistoryPoint>,
    pub tester_report: crate::tester_report::TesterReportHistory,
    prev: Option<HistoryPrev>,
    last_attempt: Option<std::time::Instant>,
}

impl MonitorState {
    pub fn begin(&mut self) -> bool {
        if self.busy {
            return false;
        }
        self.busy = true;
        self.last_attempt = Some(std::time::Instant::now());
        true
    }

    /// Автозапрос снимка после ошибки повторяется не чаще раза в 2 с.
    pub fn auto_refresh_due(&self) -> bool {
        !self.busy
            && self.data.is_none()
            && self
                .last_attempt
                .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(2))
    }

    /// Учитывает очередной снимок устройства: считает скорости и дельты относительно
    /// предыдущего снимка того же слота (для графиков).
    pub fn record(&mut self, snap: &DeviceView) {
        if !snap.streaming {
            self.reset_history();
            return;
        }
        let current = HistoryPrev {
            slot_id: snap.slot_id,
            generation: snap.generation,
            ts_ns: snap.ts_mono_ns,
            blocks: snap.dstats.blocks,
            published: snap.dstats.published,
            gap_blocks: snap.dstats.gap_blocks,
            gap_samples: snap.dstats.gap_samples,
            iso_errors: snap.tstats.iso_errors,
            transport_bytes: (snap.sections_mask & section::TRANSPORT_STATS != 0)
                .then_some(snap.tstats.bytes_queued),
        };
        if let Some(previous) = &self.prev {
            if previous.slot_id != current.slot_id
                || previous.generation != current.generation
                || current.blocks < previous.blocks
                || current.published < previous.published
                || current.gap_samples < previous.gap_samples
            {
                self.history.clear();
            } else if current.ts_ns > previous.ts_ns {
                let dt = (current.ts_ns - previous.ts_ns) as f64 / 1e9;
                if dt >= 0.01 {
                    let transport_bytes_per_s = current
                        .transport_bytes
                        .zip(previous.transport_bytes)
                        .and_then(|(now, last)| now.checked_sub(last))
                        .map(|delta| delta as f64 / dt);
                    self.history.push_back(HistoryPoint {
                        ts_ns: current.ts_ns,
                        blocks_per_s: (current.blocks - previous.blocks) as f64 / dt,
                        published_per_s: (current.published - previous.published) as f64 / dt,
                        gap_delta: current.gap_blocks.saturating_sub(previous.gap_blocks),
                        gap_samples_delta: current.gap_samples - previous.gap_samples,
                        iso_error_delta: current.iso_errors.saturating_sub(previous.iso_errors),
                        transport_bytes_per_s,
                    });
                    while self.history.len() > MAX_HISTORY_POINTS {
                        self.history.pop_front();
                    }
                }
            }
        } else {
            self.history.clear();
        }
        self.prev = Some(current);
    }

    pub fn reset_history(&mut self) {
        self.history.clear();
        self.prev = None;
        self.tester_report.clear();
    }

    pub fn blocks_series(&self) -> Vec<f64> {
        self.history.iter().map(|p| p.blocks_per_s).collect()
    }

    pub fn published_series(&self) -> Vec<f64> {
        self.history.iter().map(|p| p.published_per_s).collect()
    }

    pub fn gap_series(&self) -> Vec<f64> {
        self.history.iter().map(|p| p.gap_delta as f64).collect()
    }

    pub fn iso_error_series(&self) -> Vec<f64> {
        self.history
            .iter()
            .map(|p| p.iso_error_delta as f64)
            .collect()
    }
}

pub struct LogsState {
    pub entries: Vec<LogEntry>,
    pub dropped: u32,
    pub paused: bool,
    pub follow: bool,
    pub search: String,
    pub min_level: u8,
    pub component_service: bool,
    pub component_device: bool,
    pub component_client: bool,
    pub slot_filter: u16,
    pub busy: bool,
    pub error: Option<String>,
    last_request_at: Option<std::time::Instant>,
}

impl Default for LogsState {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            dropped: 0,
            paused: false,
            follow: true,
            search: String::new(),
            min_level: 0,
            component_service: false,
            component_device: false,
            component_client: false,
            slot_filter: 0xFFFF,
            busy: false,
            error: None,
            last_request_at: None,
        }
    }
}

impl LogsState {
    /// Маска компонентов: 0 = все; биты 1 (служба), 2 (устройство), 3 (клиент).
    pub fn component_mask(&self) -> u32 {
        if !self.component_service && !self.component_device && !self.component_client {
            return 0;
        }
        let mut m = 0u32;
        if self.component_service {
            m |= 1 << 1;
        }
        if self.component_device {
            m |= 1 << 2;
        }
        if self.component_client {
            m |= 1 << 3;
        }
        m
    }

    pub fn begin(&mut self) -> bool {
        if self.busy {
            return false;
        }
        self.busy = true;
        true
    }

    /// Разрешено ли слать новый запрос журнала: не занят и прошло ≥ `min_interval`.
    pub fn can_request(&self, min_interval: std::time::Duration) -> bool {
        if self.busy {
            return false;
        }
        self.last_request_at
            .is_none_or(|t| t.elapsed() >= min_interval)
    }

    pub fn mark_requested(&mut self) {
        self.last_request_at = Some(std::time::Instant::now());
    }
}

#[derive(Default)]
pub struct AuditState {
    pub entries: Vec<AuditEntry>,
    pub next_seq: u64,
    pub busy: bool,
    pub error: Option<String>,
}

impl AuditState {
    pub fn begin(&mut self) -> bool {
        if self.busy {
            return false;
        }
        self.busy = true;
        true
    }
}

/// События v2 (подписка EventBus).
#[derive(Default)]
pub struct EventsState {
    pub items: Vec<EventView>,
    pub subscribed: bool,
    pub busy: bool,
    pub error: Option<String>,
}

impl EventsState {
    pub fn begin(&mut self) -> bool {
        if self.busy {
            return false;
        }
        self.busy = true;
        true
    }
}

/// Задание экспорта, сформированное UI и выполняемое приложением (без I/O в UI-потоке).
pub struct ExportJob {
    pub prefix: String,
    pub ext: String,
    pub content: String,
}

/// Состояние аппаратных операций L3 и аренды слота.
pub struct HwState {
    pub slot_id: u16,
    pub generation: u32,
    pub lease_id: Option<u32>,
    pub lease_ttl_ms: u32,
    pub lease_ttl_actual: Option<u32>,
    pub unlock_id: Option<u32>,
    pub unlock_ttl_ms: u32,
    pub unlock_ttl_actual: Option<u32>,
    pub fw_log: Option<FwLogView>,
    pub last_result: Option<UiMessage>,
    pub busy: bool,
    pub wreg_reg: String,
    pub wreg_value: String,
    pub wreg_sync: u8,
    pub rdreg_reg: String,
    pub rdreg_value: Option<u32>,
    pub batch_words: String,
    pub spi_word: String,
    pub spi_sync: u8,
    pub eeprom_addr: String,
    pub eeprom_len: String,
    pub eeprom_hex: String,
    pub eeprom_data: Option<Vec<u8>>,
    pub selftest_mask: String,
    pub confirm_write: bool,
    pub confirm_reboot: bool,
    pub experimental_config: u32,
}

impl Default for HwState {
    fn default() -> Self {
        Self {
            slot_id: 0,
            generation: 0,
            lease_id: None,
            lease_ttl_ms: 0,
            lease_ttl_actual: None,
            unlock_id: None,
            unlock_ttl_ms: 0,
            unlock_ttl_actual: None,
            fw_log: None,
            last_result: None,
            busy: false,
            wreg_reg: "1".into(),
            wreg_value: "0x00000000".into(),
            wreg_sync: 0,
            rdreg_reg: "1".into(),
            rdreg_value: None,
            batch_words: String::new(),
            spi_word: "0x00000000".into(),
            spi_sync: 0,
            eeprom_addr: "0x0000".into(),
            eeprom_len: "16".into(),
            eeprom_hex: String::new(),
            eeprom_data: None,
            selftest_mask: "31".into(),
            confirm_write: false,
            confirm_reboot: false,
            experimental_config: 0,
        }
    }
}

impl HwState {
    pub fn begin(&mut self) -> bool {
        if self.busy {
            return false;
        }
        self.busy = true;
        true
    }

    /// Сбрасывает данные, привязанные к текущему слоту (при смене слота/потере сессии).
    pub fn clear_slot_runtime(&mut self) {
        self.lease_id = None;
        self.lease_ttl_actual = None;
        self.unlock_id = None;
        self.unlock_ttl_actual = None;
        self.fw_log = None;
        self.last_result = None;
        self.rdreg_value = None;
        self.eeprom_data = None;
        self.eeprom_hex.clear();
        self.confirm_write = false;
        self.confirm_reboot = false;
        self.experimental_config = 0;
    }

    pub fn select_slot(&mut self, slot_id: u16, generation: u32) {
        if self.slot_id != slot_id || self.generation != generation {
            self.slot_id = slot_id;
            self.clear_slot_runtime();
        }
        self.generation = generation;
    }
}

/// Состояние L2-сессии через sdrplay_api.dll (Init/Uninit/параметры/колбэки).
#[derive(Clone, Debug, Default)]
pub struct ApiSession {
    pub params: Option<DeviceParamsView>,
    pub draft: DeviceParamsEdit,
    pub initialized: bool,
    pub stream_blocks: u64,
    pub stream_samples: u64,
    pub events: Vec<String>,
    pub busy: bool,
    pub error: Option<String>,
}

pub struct PanelState {
    pub devices: Vec<DeviceInfo>,
    pub devices_error: Option<String>,
    pub selected: Option<DeviceInfo>,
    pub scanning: bool,
    pub selecting: bool,
    pub releasing: bool,
    pub api_version: Option<f32>,
    pub dll_path: String,
    pub message: Option<UiMessage>,
    pub service: ServiceSnapshot,
    pub diag: ConnectionSnapshot,
    pub config: ConfigState,
    pub monitor: MonitorState,
    pub logs: LogsState,
    pub audit: AuditState,
    pub events: EventsState,
    pub hw: HwState,
    pub session: ApiSession,
    pub export_job: Option<ExportJob>,
    pub auto_refresh: bool,
    pub action_busy: bool,
}

impl PanelState {
    pub fn new(dll_path: String) -> Self {
        let session = ApiSession::default();
        Self {
            devices: Vec::new(),
            devices_error: None,
            selected: None,
            scanning: false,
            selecting: false,
            releasing: false,
            api_version: None,
            dll_path,
            message: None,
            service: ServiceSnapshot::initial(),
            diag: ConnectionSnapshot::default(),
            config: ConfigState::default(),
            monitor: MonitorState::default(),
            logs: LogsState::default(),
            audit: AuditState::default(),
            events: EventsState::default(),
            hw: HwState::default(),
            session,
            export_job: None,
            auto_refresh: true,
            action_busy: false,
        }
    }

    pub fn busy(&self) -> bool {
        self.scanning || self.selecting || self.releasing
    }

    pub fn is_selected(&self, device: &DeviceInfo) -> bool {
        self.selected
            .as_ref()
            .is_some_and(|s| s.same_device(device))
    }

    pub fn apply_snapshot(&mut self, snap: ServiceSnapshot) {
        self.service = snap;
    }

    pub fn apply_diag_event(&mut self, ev: DiagEvent) {
        match ev {
            DiagEvent::Snapshot(snap) => {
                let was_enhanced = self.diag.mode.is_enhanced();
                let prev_fw_known = self.diag.capabilities.firmware_known;
                let prev_fw_features = self.diag.capabilities.firmware_features;
                self.diag = snap;
                if was_enhanced
                    && self.diag.mode.is_enhanced()
                    && !self.diag.capabilities.firmware_known
                    && prev_fw_known
                {
                    // ServiceSnapshot не содержит FwDiag features: не сбрасываем
                    // определённые возможности прошивки между опросами, иначе
                    // кнопки на «Оборудовании» мигают доступностью раз в секунду.
                    self.diag.capabilities.firmware_known = true;
                    self.diag.capabilities.firmware_features = prev_fw_features;
                }
                if !self.diag.mode.is_enhanced() {
                    self.config.busy = false;
                    self.monitor.busy = false;
                    self.logs.busy = false;
                    self.audit.busy = false;
                    self.events.busy = false;
                    self.events.subscribed = false;
                    self.hw.busy = false;
                    if was_enhanced
                        || self.diag.mode != crate::capabilities::ServiceMode::Connecting
                    {
                        // Сессионные данные службы v2 устарели: при обрыве/выходе из режима
                        // Enhanced служба снимает lease/unlock, а снимки и журналы относятся
                        // к прошлой сессии.
                        self.config.snapshot = None;
                        self.config.draft = None;
                        self.config.dirty = false;
                        self.config.message = None;
                        self.monitor.data = None;
                        self.monitor.error = None;
                        self.monitor.selected_slot = None;
                        self.monitor.reset_history();
                        self.logs.entries.clear();
                        self.logs.dropped = 0;
                        self.logs.error = None;
                        self.audit.entries.clear();
                        self.audit.next_seq = 0;
                        self.audit.error = None;
                        self.events.items.clear();
                        self.events.error = None;
                        self.hw.clear_slot_runtime();
                    }
                }
            }
            DiagEvent::Response { tag, result } => match *result {
                Ok(resp) => self.apply_diag_ok(resp),
                Err(e) => self.apply_diag_error_tagged(tag, e),
            },
        }
    }

    pub fn apply_diag_response(&mut self, res: Result<DiagResponse, String>) {
        match res {
            Ok(resp) => self.apply_diag_ok(resp),
            Err(e) => self.apply_diag_error(e),
        }
    }

    fn apply_diag_error_tagged(&mut self, tag: DiagTag, e: String) {
        let msg = UiMessage::err(e);
        match tag {
            DiagTag::Config => {
                self.config.busy = false;
                self.config.note(msg);
            }
            DiagTag::Monitor => {
                self.monitor.tester_report.clear();
                self.monitor.busy = false;
                self.monitor.error = Some(msg.text.clone());
                self.message = Some(msg);
            }
            DiagTag::Logs => {
                self.logs.busy = false;
                self.logs.error = Some(msg.text.clone());
                self.message = Some(msg);
            }
            DiagTag::Audit => {
                self.audit.busy = false;
                self.audit.error = Some(msg.text.clone());
                self.message = Some(msg);
            }
            DiagTag::Events => {
                self.events.busy = false;
                self.events.error = Some(msg.text.clone());
                self.message = Some(msg);
            }
            DiagTag::Hw | DiagTag::Action => {
                self.hw.busy = false;
                self.hw.last_result = Some(msg.clone());
                self.message = Some(msg);
            }
        }
    }

    fn apply_diag_ok(&mut self, resp: DiagResponse) {
        match resp {
            DiagResponse::Subscribed => {
                self.events.subscribed = true;
                self.events.busy = false;
                self.events.error = None;
            }
            DiagResponse::Events(list) => {
                self.events.busy = false;
                self.events.error = None;
                for ev in list {
                    if self.events.items.len() >= 200 {
                        self.events.items.remove(0);
                    }
                    self.events.items.push(ev);
                }
            }
            DiagResponse::Config(snap) => {
                if self.config.dirty && self.config.draft.is_some() {
                    // Не затираем несохранённый черновик при ручном обновлении из службы.
                    self.config.snapshot = Some(snap);
                    self.config.busy = false;
                } else {
                    let applied = self
                        .config
                        .message
                        .as_ref()
                        .is_some_and(|m| m.ok && m.text.starts_with("конфигурация записана"));
                    self.config.loaded(snap.clone());
                    // Автоперезагрузка после ApplyConfig не должна затирать сообщение об успехе.
                    if self.config.message.as_ref().is_some_and(|m| m.ok) || applied {
                        self.config.busy = false;
                    } else {
                        self.config.note(UiMessage::ok(format!(
                            "конфигурация загружена: линий {}, epoch {}",
                            snap.notch.line_count(),
                            snap.notch.epoch
                        )));
                    }
                }
            }
            DiagResponse::ConfigResult { dry_run, result } => {
                let text = describe_config_result(dry_run, &result);
                if !dry_run && result.applied {
                    self.config.dirty = false;
                }
                self.config.note(if dry_run || result.applied {
                    UiMessage::ok(text)
                } else {
                    UiMessage::err(text)
                });
            }
            DiagResponse::Monitor(data) => {
                if self.monitor.selected_slot.is_none() {
                    self.monitor.selected_slot = data.snapshot.as_ref().map(|s| s.slot_id);
                }
                // Актуальное generation выбранного слота: после ReleaseDevice/освобождения аренды
                // служба увеличивает generation, и старое значение даёт GenerationMismatch.
                if let Some(sl) = data.slots.iter().find(|s| s.slot_id == self.hw.slot_id) {
                    self.hw.select_slot(sl.slot_id, sl.generation);
                } else if let Some(sl) = data.slots.first() {
                    self.hw.select_slot(sl.slot_id, sl.generation);
                } else {
                    self.hw.clear_slot_runtime();
                    self.hw.generation = 0;
                }
                if let Some(sl) = data.slots.iter().find(|s| s.slot_id == self.hw.slot_id) {
                    if self.hw.lease_id.is_some()
                        && !sl.leased_by_panel(self.hw.generation, self.hw.lease_id)
                    {
                        self.hw.clear_slot_runtime();
                    }
                }
                if let Some(snap) = &data.snapshot {
                    // Возможности прошивки (FwDiag features) берём из живого снимка:
                    // Welcome их не содержит, а без firmware_known FwDiag-операции закрыты.
                    if snap.slot_id == self.hw.slot_id && snap.fw_info.valid {
                        let caps = self
                            .diag
                            .capabilities
                            .clone()
                            .with_firmware(snap.fw_info.features);
                        self.diag.capabilities = caps;
                    }
                    // Если probe временно невалиден (fw_info.valid == false), ранее
                    // определённые возможности прошивки сохраняем, иначе кнопки FwDiag
                    // мигают доступностью между снимками.
                    if snap.slot_id == self.hw.slot_id {
                        self.hw.select_slot(snap.slot_id, snap.generation);
                        if self.hw.lease_id.is_some() && self.hw.lease_id != Some(snap.lease_id) {
                            self.hw.clear_slot_runtime();
                        }
                        if !snap.unlock_active && self.hw.unlock_id.is_some() {
                            self.hw.unlock_id = None;
                            self.hw.unlock_ttl_actual = None;
                        }
                    }
                    self.monitor.record(snap);
                    if data.snapshot_error.is_none() {
                        self.monitor.tester_report.record(snap, &self.diag);
                    } else {
                        self.monitor.tester_report.clear();
                    }
                } else {
                    self.monitor.reset_history();
                }
                self.monitor.error = data.snapshot_error.clone();
                self.monitor.data = Some(data);
                self.monitor.busy = false;
            }
            DiagResponse::Logs(page) => {
                self.logs.entries = page.entries;
                self.logs.dropped = page.dropped;
                self.logs.error = None;
                self.logs.busy = false;
            }
            DiagResponse::Audit { entries, next_seq } => {
                let previous_seq = self.audit.next_seq;
                self.audit
                    .entries
                    .extend(entries.into_iter().filter(|entry| entry.seq > previous_seq));
                const AUDIT_HISTORY_LIMIT: usize = 200;
                if self.audit.entries.len() > AUDIT_HISTORY_LIMIT {
                    self.audit
                        .entries
                        .drain(..self.audit.entries.len() - AUDIT_HISTORY_LIMIT);
                }
                self.audit.next_seq = next_seq.max(previous_seq);
                self.audit.error = None;
                self.audit.busy = false;
            }
            DiagResponse::Action(text) => {
                // Оптимистичная очистка в UI убрана: идентификаторы освобождаем
                // только после успешного ответа службы.
                if text.starts_with("EEPROM записано") {
                    self.hw.confirm_write = false;
                }
                match text.as_str() {
                    "диагностическая аренда освобождена" => {
                        self.hw.clear_slot_runtime();
                    }
                    "unlock-сессия закрыта" => {
                        self.hw.unlock_id = None;
                        self.hw.unlock_ttl_actual = None;
                    }
                    "журнал FwDiag очищен" => self.hw.fw_log = None,
                    "команда перезагрузки в ROM-loader отправлена" => {
                        self.hw.confirm_reboot = false;
                    }
                    _ => {}
                }
                self.finish_action(UiMessage::ok(text));
            }
            DiagResponse::Lease { lease_id, ttl_ms } => {
                self.hw.lease_id = Some(lease_id);
                self.hw.lease_ttl_ms = ttl_ms;
                self.hw.lease_ttl_actual = Some(ttl_ms);
                self.finish_action(UiMessage::ok(format!(
                    "аренда получена: lease {lease_id}, TTL {ttl_ms} мс"
                )));
            }
            DiagResponse::Unlock { unlock_id, ttl_ms } => {
                self.hw.unlock_id = Some(unlock_id);
                self.hw.unlock_ttl_ms = ttl_ms;
                self.hw.unlock_ttl_actual = Some(ttl_ms);
                self.finish_action(UiMessage::ok(format!(
                    "unlock-сессия: {unlock_id}, TTL {ttl_ms} мс"
                )));
            }
            DiagResponse::FwLog(view) => {
                self.hw.fw_log = Some(view);
                self.finish_action(UiMessage::ok("журнал FwDiag получен"));
            }
            DiagResponse::SelfTest { pass, run } => {
                self.finish_action(UiMessage::ok(format!(
                    "self-test: pass=0x{pass:02x}, run=0x{run:02x}"
                )));
            }
            DiagResponse::Wreg { old_value } => {
                self.finish_action(UiMessage::ok(format!(
                    "WREG выполнен, прежнее значение 0x{old_value:08x}"
                )));
            }
            DiagResponse::Rdreg { value } => {
                self.hw.rdreg_value = Some(value);
                self.finish_action(UiMessage::ok(format!("RDREG: 0x{value:08x}")));
            }
            DiagResponse::Batch { applied, error } => {
                let text = format!("BATCH: применено {applied}, ошибка {error}");
                self.finish_action(if error == 0 {
                    UiMessage::ok(text)
                } else {
                    UiMessage::err(text)
                });
            }
            DiagResponse::Eeprom(data) => {
                let hex = hex_string(&data);
                self.hw.eeprom_data = Some(data);
                self.hw.eeprom_hex = hex.clone();
                self.finish_action(UiMessage::ok(format!("EEPROM прочитано: {hex}")));
            }
            DiagResponse::Experimental { config } => {
                self.hw.experimental_config = config;
                self.finish_action(UiMessage::ok(format!(
                    "experimental profile: 0x{config:08x}"
                )));
            }
        }
    }

    fn apply_diag_error(&mut self, e: String) {
        self.monitor.tester_report.clear();
        let msg = UiMessage::err(e);
        self.config.busy = false;
        self.monitor.busy = false;
        self.logs.busy = false;
        self.logs.error = Some(msg.text.clone());
        self.audit.busy = false;
        self.audit.error = Some(msg.text.clone());
        self.events.busy = false;
        self.events.error = Some(msg.text.clone());
        self.hw.busy = false;
        self.finish_action(msg);
    }

    fn finish_action(&mut self, msg: UiMessage) {
        self.hw.busy = false;
        self.hw.last_result = Some(msg.clone());
        self.message = Some(msg);
    }

    pub fn apply_api_event(&mut self, ev: ApiEvent) {
        match ev {
            ApiEvent::Scanned {
                dll,
                version,
                devices,
                error,
            } => {
                self.scanning = false;
                self.dll_path = dll;
                if version.is_some() {
                    self.api_version = version;
                }
                self.devices = devices;
                self.devices_error = error;
            }
            ApiEvent::Selected { device, message } => {
                self.selecting = false;
                self.selected = Some(device);
                self.devices_error = None;
                self.session = ApiSession::default();
                self.message = Some(UiMessage::ok(message));
            }
            ApiEvent::Released { message } => {
                self.releasing = false;
                self.selected = None;
                self.session = ApiSession::default();
                self.message = Some(UiMessage::ok(message));
            }
            ApiEvent::Error(e) => {
                let session_busy = self.session.busy;
                self.scanning = false;
                self.selecting = false;
                self.releasing = false;
                self.session.busy = false;
                if session_busy {
                    self.session.error = Some(e.clone());
                }
                self.message = Some(UiMessage::err(e));
            }
            ApiEvent::Session { result } => {
                self.session.busy = false;
                match result {
                    Ok(snap) => {
                        self.session.initialized = snap.initialized;
                        self.session.stream_blocks = snap.stream_blocks;
                        self.session.stream_samples = snap.stream_samples;
                        self.session.events = snap.events;
                        self.session.error = None;
                        if let Some(p) = snap.params {
                            self.session.draft = DeviceParamsEdit::from_view(&p);
                            self.session.params = Some(p);
                        }
                    }
                    Err(e) => {
                        self.session.error = Some(e.clone());
                        self.message = Some(UiMessage::err(e));
                    }
                }
            }
        }
    }

    pub fn apply_action_event(&mut self, ev: ActionEvent) {
        match ev {
            ActionEvent::Done(res) => {
                self.action_busy = false;
                self.message = Some(match res {
                    Ok(text) => UiMessage::ok(text),
                    Err(text) => UiMessage::err(text),
                });
            }
        }
    }

    pub fn begin_scan(&mut self) -> bool {
        if self.busy() {
            return false;
        }
        self.scanning = true;
        true
    }

    pub fn begin_select(&mut self, serial: String) -> Option<String> {
        if self.busy() || self.selected.is_some() {
            return None;
        }
        self.selecting = true;
        Some(serial)
    }

    pub fn begin_release(&mut self) -> bool {
        if self.busy() || self.selected.is_none() {
            return false;
        }
        self.releasing = true;
        true
    }

    pub fn begin_action(&mut self) -> bool {
        if self.action_busy {
            return false;
        }
        self.action_busy = true;
        true
    }

    pub fn set_auto_refresh(&mut self, on: bool) -> bool {
        let changed = self.auto_refresh != on;
        self.auto_refresh = on;
        changed
    }
}

fn describe_config_result(dry_run: bool, r: &ConfigApplyResult) -> String {
    let prefix = if dry_run {
        "проверка пройдена (dry-run)"
    } else if r.applied {
        "конфигурация записана и применена"
    } else {
        "конфигурация не применена"
    };
    format!(
        "{prefix}: линий {}, полоса {} Гц, notch {}, log_level {}, epoch {}",
        r.lines,
        r.bandwidth_hz,
        if r.notch_enabled {
            "вкл"
        } else {
            "выкл"
        },
        r.log_level,
        r.epoch
    )
}

pub fn hex_string(data: &[u8]) -> String {
    let mut s = String::with_capacity(data.len() * 2);
    for b in data {
        use std::fmt::Write;
        let _ = write!(s, "{b:02x}");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::DeviceInfo;

    fn dev(serial: &str, hw: u8) -> DeviceInfo {
        DeviceInfo {
            serial: serial.to_string(),
            hw_ver: hw,
            model: "RSP1".to_string(),
            tuner: "A".to_string(),
            rsp_duo_mode: 0,
            valid: true,
            has_handle: false,
        }
    }

    #[test]
    fn diag_snapshot_preserves_firmware_capabilities() {
        use crate::capabilities::{CapabilityMatrix, ConnectionSnapshot, ServiceMode};

        let mut st = PanelState::new("dll".into());
        let first = ConnectionSnapshot {
            mode: ServiceMode::Enhanced,
            capabilities: CapabilityMatrix::from_welcome((1u64 << 22) - 1, 3, 1)
                .with_firmware(0x0047),
            ..Default::default()
        };
        st.apply_diag_event(DiagEvent::Snapshot(first));
        assert!(st.diag.capabilities.fwdiag_basic());
        assert_eq!(st.diag.capabilities.firmware_features.raw(), 0x0047);

        let next = ConnectionSnapshot {
            mode: ServiceMode::Enhanced,
            capabilities: CapabilityMatrix::from_welcome((1u64 << 22) - 1, 3, 1),
            ..Default::default()
        };
        st.apply_diag_event(DiagEvent::Snapshot(next));
        assert!(st.diag.capabilities.firmware_known);
        assert_eq!(st.diag.capabilities.firmware_features.raw(), 0x0047);
        assert!(st.diag.capabilities.fwdiag_basic());
    }

    #[test]
    fn scan_select_release_transitions() {
        let mut st = PanelState::new("dll".into());
        assert!(!st.busy());
        assert!(st.begin_scan());
        assert!(st.busy());
        assert!(!st.begin_scan());

        st.apply_api_event(ApiEvent::Scanned {
            dll: "dll".into(),
            version: Some(3.15),
            devices: vec![dev("0000000001", 1)],
            error: None,
        });
        assert!(!st.scanning);
        assert_eq!(st.api_version, Some(3.15));
        assert_eq!(st.devices.len(), 1);

        let serial = st.begin_select("0000000001".into()).unwrap();
        assert_eq!(serial, "0000000001");
        assert!(st.selecting);
        assert!(st.begin_select("0000000001".into()).is_none());

        st.apply_api_event(ApiEvent::Selected {
            device: dev("0000000001", 1),
            message: "открыто".into(),
        });
        assert!(st.selected.is_some());
        assert!(st.is_selected(&dev("0000000001", 1)));
        assert!(!st.is_selected(&dev("0000000002", 1)));
        assert!(!st.busy());

        assert!(
            st.begin_scan(),
            "пересканирование при выбранном устройстве разрешено"
        );
        st.apply_api_event(ApiEvent::Scanned {
            dll: "dll".into(),
            version: Some(3.15),
            devices: vec![dev("0000000001", 1)],
            error: None,
        });
        assert!(st.selected.is_some(), "выбор сохраняется по serial");

        assert!(st.begin_release());
        assert!(st.releasing);
        st.apply_api_event(ApiEvent::Released {
            message: "освобождено".into(),
        });
        assert!(st.selected.is_none());
        assert!(!st.busy());
        assert!(st.message.as_ref().is_some_and(|m| m.ok));
    }

    #[test]
    fn action_error_does_not_pollute_scan_error() {
        let mut st = PanelState::new("dll".into());
        st.devices_error = Some("scan failed".into());
        st.apply_api_event(ApiEvent::Error("SelectDevice: fail".into()));
        assert_eq!(st.devices_error.as_deref(), Some("scan failed"));
        assert!(st.message.as_ref().is_some_and(|m| !m.ok));
        assert!(!st.busy());
    }

    #[test]
    fn action_busy_and_auto_refresh() {
        let mut st = PanelState::new("dll".into());
        assert!(st.begin_action());
        assert!(st.action_busy);
        assert!(!st.begin_action());
        st.apply_action_event(ActionEvent::Done(Ok("готово".into())));
        assert!(!st.action_busy);
        assert!(st.message.as_ref().is_some_and(|m| m.ok));

        assert!(!st.set_auto_refresh(true));
        assert!(st.set_auto_refresh(false));
        assert!(!st.auto_refresh);
    }

    #[test]
    fn diag_config_draft_roundtrip_and_busy() {
        let mut st = PanelState::new("dll".into());
        let snap = ConfigSnapshot {
            log_level: 2,
            firmware_set: "own".into(),
            firmware_dir: "fw".into(),
            own_firmware_dir: "fw/own".into(),
            notch_config_path: r"C:\ProgramData\OpenRSP\notch.conf".into(),
            notch: crate::config::NotchConfig {
                enabled: true,
                bandwidth_hz: 100.0,
                offsets_hz: vec![-150000.0],
                rf_hz: vec![288000000.0],
                epoch: 4,
            },
        };
        st.apply_diag_response(Ok(DiagResponse::Config(snap)));
        assert!(st.config.snapshot.is_some());
        let draft = st.config.draft.as_ref().unwrap();
        assert_eq!(draft.line_counts(), (1, 1));
        assert!(!st.config.busy);
        assert!(st.config.begin());
        assert!(!st.config.begin());
        st.apply_diag_response(Err("boom".into()));
        assert!(!st.config.busy);
        assert!(st.message.as_ref().is_some_and(|m| !m.ok));
        assert_eq!(st.hw.last_result.as_ref().map(|m| m.ok), Some(false));
    }

    #[test]
    fn monitor_history_computes_rates_and_resets_on_slot_change() {
        use crate::diag::{DeviceStatsView, DeviceView, MonitorData, TransportStatsView};
        fn snap(
            slot: u16,
            ts: u64,
            blocks: u64,
            published: u64,
            gaps: u64,
            iso_err: u64,
        ) -> DeviceView {
            DeviceView {
                slot_id: slot,
                streaming: true,
                ts_mono_ns: ts,
                sections_mask: section::TRANSPORT_STATS,
                dstats: DeviceStatsView {
                    blocks,
                    published,
                    gap_blocks: gaps,
                    gap_samples: gaps * 100,
                    ..Default::default()
                },
                tstats: TransportStatsView {
                    iso_errors: iso_err,
                    bytes_queued: blocks * 1024,
                    ..Default::default()
                },
                ..Default::default()
            }
        }
        let mut st = PanelState::new("dll".into());
        st.apply_diag_response(Ok(DiagResponse::Monitor(MonitorData {
            slots: vec![],
            snapshot: Some(snap(0, 1_000_000_000, 100, 90, 0, 0)),
            snapshot_error: None,
        })));
        assert!(st.monitor.history.is_empty(), "одной точки недостаточно");
        st.apply_diag_response(Ok(DiagResponse::Monitor(MonitorData {
            slots: vec![],
            snapshot: Some(snap(0, 2_000_000_000, 300, 280, 2, 1)),
            snapshot_error: None,
        })));
        assert_eq!(st.monitor.history.len(), 1);
        assert!((st.monitor.blocks_series()[0] - 200.0).abs() < 1e-6);
        assert!((st.monitor.published_series()[0] - 190.0).abs() < 1e-6);
        assert_eq!(st.monitor.gap_series(), vec![2.0]);
        assert_eq!(st.monitor.iso_error_series(), vec![1.0]);
        assert_eq!(st.monitor.history[0].gap_samples_delta, 200);
        assert_eq!(st.monitor.history[0].transport_bytes_per_s, Some(204800.0));
        let mut next = snap(0, 3_000_000_000, 500, 480, 2, 1);
        next.generation = 1;
        st.monitor.record(&next);
        assert!(
            st.monitor.history.is_empty(),
            "new generation resets history"
        );
        // Смена слота очищает историю.
        st.apply_diag_response(Ok(DiagResponse::Monitor(MonitorData {
            slots: vec![],
            snapshot: Some(snap(1, 3_000_000_000, 10, 10, 0, 0)),
            snapshot_error: None,
        })));
        assert!(st.monitor.history.is_empty());
        // Без владельца слота (снимка нет) история сбрасывается.
        st.apply_diag_response(Ok(DiagResponse::Monitor(MonitorData {
            slots: vec![],
            snapshot: None,
            snapshot_error: None,
        })));
        assert!(st.monitor.history.is_empty());
        assert!(st.monitor.selected_slot.is_some());
    }

    #[test]
    fn lease_id_cleared_only_after_successful_release() {
        let mut st = PanelState::new("dll".into());
        st.apply_diag_response(Ok(DiagResponse::Lease {
            lease_id: 7,
            ttl_ms: 30000,
        }));
        assert_eq!(st.hw.lease_id, Some(7));

        // Ошибка освобождения не должна терять lease_id.
        st.apply_diag_response(Err("release failed".into()));
        assert_eq!(st.hw.lease_id, Some(7));

        // Успешный ответ Action очищает идентификатор аренды.
        st.apply_diag_response(Ok(DiagResponse::Action(
            "диагностическая аренда освобождена".into(),
        )));
        assert_eq!(st.hw.lease_id, None);
        assert!(st.message.as_ref().is_some_and(|m| m.ok));
    }

    #[test]
    fn batch_error_is_reported_as_error_and_only_clears_hw_busy() {
        let mut st = PanelState::new("dll".into());
        st.config.busy = true;
        st.hw.busy = true;
        st.apply_diag_response(Ok(DiagResponse::Batch {
            applied: 1,
            error: 2,
        }));
        assert!(!st.hw.busy);
        assert!(st.config.busy, "ответ HW не должен сбрасывать config.busy");
        assert!(st.hw.last_result.as_ref().is_some_and(|m| !m.ok));
        assert!(st.message.as_ref().is_some_and(|m| !m.ok));
    }

    #[test]
    fn generation_change_clears_previous_hardware_permissions() {
        let mut hw = HwState {
            generation: 1,
            lease_id: Some(5),
            unlock_id: Some(6),
            confirm_write: true,
            ..Default::default()
        };
        hw.select_slot(0, 2);
        assert!(hw.lease_id.is_none());
        assert!(hw.unlock_id.is_none());
        assert!(!hw.confirm_write);
    }

    #[test]
    fn monitor_slot_switch_clears_stale_runtime() {
        use crate::diag::{MonitorData, SlotView};
        let mut st = PanelState::new("dll".into());
        st.hw.slot_id = 5;
        st.hw.generation = 1;
        st.hw.lease_id = Some(9);
        st.hw.unlock_id = Some(4);
        st.hw.confirm_write = true;
        st.monitor.selected_slot = Some(5);
        st.apply_diag_response(Ok(DiagResponse::Monitor(MonitorData {
            slots: vec![SlotView {
                slot_id: 1,
                generation: 7,
                present: true,
                ..Default::default()
            }],
            snapshot: None,
            snapshot_error: None,
        })));
        assert_eq!(st.hw.slot_id, 1);
        assert_eq!(st.hw.generation, 7);
        assert_eq!(st.hw.lease_id, None);
        assert_eq!(st.hw.unlock_id, None);
        assert!(!st.hw.confirm_write);
    }

    #[test]
    fn monitor_invalid_fw_probe_preserves_known_features() {
        use crate::capabilities::{CapabilityMatrix, ConnectionSnapshot, ServiceMode};
        use crate::diag::{DeviceView, MonitorData};
        let mut st = PanelState::new("dll".into());
        st.diag = ConnectionSnapshot {
            mode: ServiceMode::Enhanced,
            capabilities: CapabilityMatrix::from_welcome((1u64 << 22) - 1, 3, 1)
                .with_firmware(0x0047),
            ..Default::default()
        };
        st.hw.slot_id = 0;
        st.apply_diag_response(Ok(DiagResponse::Monitor(MonitorData {
            slots: vec![],
            snapshot: Some(DeviceView {
                fw_info: crate::diag::FwInfoView {
                    valid: false,
                    ..Default::default()
                },
                ..Default::default()
            }),
            snapshot_error: None,
        })));
        assert!(st.diag.capabilities.firmware_known);
        assert_eq!(st.diag.capabilities.firmware_features.raw(), 0x0047);
    }

    #[test]
    fn api_error_sets_session_error_only_for_session_operation() {
        let mut st = PanelState::new("dll".into());
        st.session.busy = true;
        st.apply_api_event(ApiEvent::Error("Init: fail".into()));
        assert_eq!(st.session.error.as_deref(), Some("Init: fail"));
        st.session.error = None;
        st.session.busy = false;
        st.apply_api_event(ApiEvent::Error("scan fail".into()));
        assert_eq!(st.session.error, None);
    }

    #[test]
    fn logs_throttle_blocks_rapid_requests() {
        let mut st = PanelState::new("dll".into());
        let interval = std::time::Duration::from_millis(50);
        assert!(st.logs.can_request(interval), "первый запрос разрешён");
        st.logs.mark_requested();
        assert!(
            !st.logs.can_request(interval),
            "повторный запрос сразу запрещён"
        );
        std::thread::sleep(interval + std::time::Duration::from_millis(5));
        assert!(
            st.logs.can_request(interval),
            "после интервала запрос снова разрешён"
        );
    }
}
