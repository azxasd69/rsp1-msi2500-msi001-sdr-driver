//! Diag/Control IPC v2: wire, транспорт, клиент и монитор совместимости.

pub mod client;
pub mod transport;
pub mod wire;

pub use client::{DiagClient, DiagResult};

use std::fmt;
use std::time::{Duration, Instant};

use panel_domain::capabilities::{
    service_cap, CapabilityMatrix, ConnectionSnapshot, Ownership, ServiceMode,
};
use panel_domain::config::{ConfigApplyResult, ConfigSnapshot, NotchConfig};
use panel_domain::diag::{
    AuditEntry, DeviceParamsView, DeviceStatsView, DeviceView, DspTimingView, FwInfoView,
    FwLogEntryView, FwLogView, FwStatsView, FwStatusView, LogEntry, LogQuery, LogsPage,
    MonitorData, NotchStatusView, OverloadStatsView, SlotView, TransportStatsView,
};
use panel_domain::diag::{DiagRequest, DiagResponse};
use panel_domain::domain::ServiceSnapshot as ServicePanelSnapshot;

use self::client::{snapshot_build_tag, welcome_api_version, welcome_service_version};
pub use self::wire::ErrorDetail;
use self::wire::{
    BatchWregRequest, EepromReadRequest, EepromWriteRequest, FwDiagSelfTestRequest, LogRingRequest,
    RdregRequest, RebootRequest, SetLogLevelRequest, SlotRequest, SpiTunerRequest, WregRequest,
};

/// Ошибка диагностического канала.
#[derive(Debug, Clone)]
pub enum DiagError {
    /// Pipe/канал недоступен (оригинальная служба, остановленная служба, нет прав).
    Unavailable(String),
    Timeout,
    Protocol(String),
    UnsupportedVersion(String),
    Service {
        status: u16,
        detail: Option<Box<ErrorDetail>>,
    },
    Io(String),
}

impl DiagError {
    pub fn reason(&self) -> String {
        match self {
            Self::Unavailable(s) => s.clone(),
            Self::Timeout => "таймаут Diag/Control v2".into(),
            Self::Protocol(s) => format!("ошибка протокола v2: {s}"),
            Self::UnsupportedVersion(s) => format!("несовместимая версия v2: {s}"),
            Self::Service { status, detail } => {
                let base = wire::status::name(*status);
                match detail {
                    Some(d) if d.message.iter().any(|&b| b != 0) => {
                        let msg = wire::cstr(&d.message);
                        if msg.eq_ignore_ascii_case(base) {
                            base.to_string()
                        } else {
                            format!("{base}: {msg}")
                        }
                    }
                    _ => base.to_string(),
                }
            }
            Self::Io(s) => format!("ошибка ввода-вывода v2: {s}"),
        }
    }
}

impl fmt::Display for DiagError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.reason())
    }
}

impl std::error::Error for DiagError {}

/// Монотонный опрос v2 с fallback/переподключением; используется фоновым воркером.
pub struct SystemDiagMonitor {
    client: Option<DiagClient>,
    state: ConnectionSnapshot,
    next_retry: Instant,
    retry_interval: Duration,
    last_service: ServicePanelSnapshot,
    pipe_name: Option<String>,
}

impl Default for SystemDiagMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemDiagMonitor {
    pub fn new() -> Self {
        Self::with_pipe(None)
    }

    /// Явное имя pipe (для тестов/диагностики); `None` — стандартный `OpenRSP.Control.v1`.
    pub fn with_pipe(pipe_name: Option<String>) -> Self {
        let mut state = ConnectionSnapshot::compatibility("проверка Diag/Control v2…");
        state.mode = ServiceMode::Connecting;
        Self {
            client: None,
            state,
            next_retry: Instant::now(),
            retry_interval: Duration::from_secs(3),
            last_service: ServicePanelSnapshot::initial(),
            pipe_name,
        }
    }

    pub fn poll(&mut self) -> ConnectionSnapshot {
        if let Some(client) = self.client.as_mut() {
            match client.service_snapshot(800) {
                Ok(snap) => {
                    let welcome = client.welcome();
                    self.state = enhanced_state(&welcome, &snap);
                    self.last_service = panel_snapshot_from_service(&snap);
                    return self.state.clone();
                }
                Err(e) => {
                    self.client = None;
                    self.state = ConnectionSnapshot::reconnecting(format!(
                        "связь v2 потеряна: {}",
                        e.reason()
                    ));
                    self.next_retry = Instant::now() + self.retry_interval;
                    return self.state.clone();
                }
            }
        }
        if Instant::now() < self.next_retry {
            return self.state.clone();
        }
        match DiagClient::connect_to(self.pipe_name.as_deref(), 300, 800) {
            Ok(mut client) => match client.service_snapshot(800) {
                Ok(snap) => {
                    let welcome = client.welcome();
                    self.state = enhanced_state(&welcome, &snap);
                    self.last_service = panel_snapshot_from_service(&snap);
                    self.client = Some(client);
                }
                Err(e) => {
                    self.state = ConnectionSnapshot::degraded(format!(
                        "v2 handshake выполнен, но ServiceSnapshot недоступен: {}",
                        e.reason()
                    ));
                    self.next_retry = Instant::now() + self.retry_interval;
                }
            },
            Err(DiagError::Unavailable(reason)) => {
                self.state = ConnectionSnapshot::compatibility(reason);
                self.next_retry = Instant::now() + self.retry_interval;
            }
            Err(e @ (DiagError::UnsupportedVersion(_) | DiagError::Protocol(_))) => {
                self.state = ConnectionSnapshot::degraded(e.reason());
                self.next_retry = Instant::now() + self.retry_interval;
            }
            Err(e) => {
                self.state = ConnectionSnapshot::compatibility(e.reason());
                self.next_retry = Instant::now() + self.retry_interval;
            }
        }
        self.state.clone()
    }

    pub fn last_service_snapshot(&self) -> &ServicePanelSnapshot {
        &self.last_service
    }

    fn check_caps(&self, req: &DiagRequest) -> Result<(), String> {
        let caps = &self.state.capabilities;
        if !caps.enhanced {
            return Err("Diag/Control v2 недоступен (режим Compatibility)".to_string());
        }
        let need_l1 = matches!(
            req,
            DiagRequest::SetLogLevel { .. }
                | DiagRequest::ReloadNotch
                | DiagRequest::ClearLog { .. }
                | DiagRequest::ValidateConfig(_)
                | DiagRequest::ApplyConfig(_)
        );
        if need_l1 && !caps.l1_allowed() {
            return Err(format!(
                "недостаточно прав: policy_level={} (требуется L1+)",
                caps.policy_level
            ));
        }
        if matches!(
            req,
            DiagRequest::ValidateConfig(_) | DiagRequest::ApplyConfig(_)
        ) && !caps.config_apply()
        {
            return Err(
                "служба не поддерживает применение конфигурации (capability config_apply)"
                    .to_string(),
            );
        }
        if matches!(req, DiagRequest::LoadConfig) && !caps.config_snapshot() {
            return Err("служба не отдаёт снимок конфигурации".to_string());
        }
        if matches!(req, DiagRequest::ReloadNotch) && !caps.notch_reload() {
            return Err("служба не поддерживает перечитывание notch.conf".to_string());
        }
        if matches!(req, DiagRequest::Logs { .. }) && !caps.log_ring() {
            return Err("служба не поддерживает кольцо журнала (capability log_ring)".to_string());
        }
        if matches!(req, DiagRequest::Audit { .. })
            && !caps.service_supported(service_cap::AUDIT_TAIL)
        {
            return Err("служба не поддерживает хвост аудита (capability audit_tail)".to_string());
        }
        if matches!(req, DiagRequest::Monitor { .. })
            && !(caps.service_snapshots() && caps.slot_table())
        {
            return Err("служба не отдаёт снимки/таблицу слотов".to_string());
        }
        if matches!(req, DiagRequest::SetLogFilePath(_)) && !caps.log_file_path() {
            return Err(
                "служба не поддерживает настройку файлового лога (capability log_file_path)"
                    .to_string(),
            );
        }
        if matches!(req, DiagRequest::Subscribe { .. }) && !caps.events() {
            return Err("служба не поддерживает подписку на события v2".to_string());
        }
        if matches!(
            req,
            DiagRequest::ExperimentalGet { .. } | DiagRequest::ExperimentalSet { .. }
        ) && !caps.extended_experimental()
        {
            return Err(
                "служба не поддерживает experimental-профиль (capability extended_experimental)"
                    .to_string(),
            );
        }
        let need_l3 = matches!(
            req,
            DiagRequest::LeaseAcquire { .. }
                | DiagRequest::LeaseRelease { .. }
                | DiagRequest::FwLogGet { .. }
                | DiagRequest::FwLogClear { .. }
                | DiagRequest::FwSelfTest { .. }
                | DiagRequest::FwUnlock { .. }
                | DiagRequest::FwLock { .. }
                | DiagRequest::Wreg { .. }
                | DiagRequest::Rdreg { .. }
                | DiagRequest::BatchWreg { .. }
                | DiagRequest::SpiTuner { .. }
                | DiagRequest::EepromRead { .. }
                | DiagRequest::EepromWrite { .. }
                | DiagRequest::RebootLoader { .. }
                | DiagRequest::ExperimentalGet { .. }
                | DiagRequest::ExperimentalSet { .. }
        );
        if need_l3 && !caps.l3_allowed() {
            return Err(format!(
                "недостаточно прав: policy_level={} (требуется L3)",
                caps.policy_level
            ));
        }
        Ok(())
    }

    pub fn execute(&mut self, req: DiagRequest) -> Result<DiagResponse, String> {
        self.check_caps(&req)?;
        let client = self
            .client
            .as_mut()
            .ok_or_else(|| "Diag/Control v2 не подключён".to_string())?;
        match req {
            DiagRequest::Subscribe {
                topics_mask,
                min_level,
            } => {
                client
                    .subscribe(topics_mask, min_level, 2000)
                    .map_err(|e| e.reason())?;
                Ok(DiagResponse::Subscribed)
            }
            DiagRequest::PollEvents => {
                let evs = client.poll_events(60).map_err(|e| e.reason())?;
                let views = evs
                    .iter()
                    .map(|ev| panel_domain::diag::EventView {
                        seq: ev.seq,
                        ts_mono_ns: ev.ts_mono_ns,
                        topic: ev.topic,
                        severity: ev.severity,
                        slot_id: ev.slot_id,
                        generation: ev.generation,
                        code: ev.code,
                        flags: ev.flags,
                        dropped_before: (ev.flags & wire::EVENT_FLAG_DROPPED) != 0,
                    })
                    .collect();
                Ok(DiagResponse::Events(views))
            }
            DiagRequest::LoadConfig => load_config(client),
            DiagRequest::ValidateConfig(edit) => {
                let resp = client.apply_config(&edit, 3000).map_err(|e| e.reason())?;
                Ok(DiagResponse::ConfigResult {
                    dry_run: edit.dry_run,
                    result: ConfigApplyResult {
                        applied: resp.applied != 0,
                        epoch: resp.epoch,
                        notch_enabled: resp.notch_enabled != 0,
                        log_level: resp.log_level,
                        lines: resp.lines,
                        bandwidth_hz: resp.bandwidth_hz,
                    },
                })
            }
            DiagRequest::ApplyConfig(edit) => {
                let resp = client.apply_config(&edit, 5000).map_err(|e| e.reason())?;
                Ok(DiagResponse::ConfigResult {
                    dry_run: edit.dry_run,
                    result: ConfigApplyResult {
                        applied: resp.applied != 0,
                        epoch: resp.epoch,
                        notch_enabled: resp.notch_enabled != 0,
                        log_level: resp.log_level,
                        lines: resp.lines,
                        bandwidth_hz: resp.bandwidth_hz,
                    },
                })
            }
            DiagRequest::Monitor { slot_id } => {
                let slots = client.slots(800).map_err(|e| e.reason())?;
                let views: Vec<SlotView> = slots.iter().map(slot_view).collect();
                let chosen = slot_id.or_else(|| {
                    views
                        .iter()
                        .find(|s| {
                            s.selected && s.owner_kind != panel_domain::diag::owner_kind::NONE
                        })
                        .or_else(|| views.first())
                        .map(|s| s.slot_id)
                });
                let mut snapshot = None;
                let mut snapshot_error = None;
                if let Some(id) = chosen {
                    let gen = views
                        .iter()
                        .find(|s| s.slot_id == id)
                        .map(|s| s.generation)
                        .unwrap_or(0);
                    match client.device_snapshot(id, gen, 1200) {
                        Ok(s) => snapshot = Some(device_view(&s)),
                        // Слот без владельца: снимок недоступен штатно (UI показывает подсказку).
                        Err(DiagError::Service { status, .. })
                            if status == wire::status::NOT_FOUND => {}
                        Err(e) => snapshot_error = Some(e.reason()),
                    }
                }
                Ok(DiagResponse::Monitor(MonitorData {
                    slots: views,
                    snapshot,
                    snapshot_error,
                }))
            }
            DiagRequest::Logs { query } => {
                let q = LogRingRequest {
                    after_seq: query.after_seq,
                    max_records: query.max_records.clamp(1, 64),
                    min_level: query.min_level,
                    reserved: 0,
                    component_mask: query.component_mask,
                    slot_filter: query.slot_filter,
                    reserved2: 0,
                };
                let r = client.log_ring(&q, 1200).map_err(|e| e.reason())?;
                Ok(DiagResponse::Logs(logs_page(&r)))
            }
            DiagRequest::Audit {
                after_seq,
                max_records,
            } => {
                let (recs, next_seq) = client
                    .audit_tail(after_seq, max_records.clamp(1, 32), 1200)
                    .map_err(|e| e.reason())?;
                let entries = recs
                    .iter()
                    .map(|r| AuditEntry {
                        seq: r.seq,
                        ts_wall_ms: r.ts_wall_ms,
                        client_pid: r.client_pid,
                        opcode: r.opcode,
                        status: r.status,
                        slot_id: r.slot_id,
                        level: r.level,
                        detail: wire::cstr(&r.detail),
                    })
                    .collect();
                Ok(DiagResponse::Audit { entries, next_seq })
            }
            DiagRequest::SetLogLevel {
                level,
                component,
                slot_id,
            } => {
                let req = SetLogLevelRequest {
                    level,
                    reserved: 0,
                    component,
                    slot_id,
                    reserved2: 0,
                };
                let r = client.set_log_level(&req, 3000).map_err(|e| e.reason())?;
                Ok(DiagResponse::Action(format!(
                    "уровень логирования применён: {} (слот {})",
                    r.applied_level,
                    if r.slot_id == wire::SLOT_NONE {
                        "все".to_string()
                    } else {
                        r.slot_id.to_string()
                    }
                )))
            }
            DiagRequest::SetLogFilePath(path) => {
                let r = client
                    .set_log_file_path(path.as_deref(), 3000)
                    .map_err(|e| e.reason())?;
                let applied_path = if r.applied != 0 && r.path_len > 0 {
                    wire::cstr(&r.path).to_string()
                } else {
                    "не изменён".to_string()
                };
                Ok(DiagResponse::Action(format!(
                    "файловый лог службы: {applied_path}"
                )))
            }
            DiagRequest::ReloadNotch => {
                let r = client.reload_notch(3000).map_err(|e| e.reason())?;
                Ok(DiagResponse::Action(format!(
                    "notch.conf перечитан: enabled={}, линий {}, epoch {}",
                    r.enabled, r.lines, r.epoch
                )))
            }
            DiagRequest::ClearLog { scope, slot_id } => {
                client
                    .clear_log(scope, slot_id, 3000)
                    .map_err(|e| e.reason())?;
                Ok(DiagResponse::Action("журнал очищен".to_string()))
            }
            DiagRequest::LeaseAcquire {
                slot_id,
                generation,
                ttl_ms,
            } => {
                let r = client
                    .lease_acquire(slot_id, generation, ttl_ms, 5000)
                    .map_err(|e| match e {
                        DiagError::Service { status: wire::status::IO_ERROR, .. } =>
                            "Не удалось открыть или подготовить приёмник по USB. Проверьте драйвер и журнал службы (io error).".to_owned(),
                        DiagError::Service { status: wire::status::NOT_OWNER, .. } =>
                            "Слот уже занят. Обновите список слотов и проверьте владельца (not owner).".to_owned(),
                        _ => e.reason(),
                    })?;
                Ok(DiagResponse::Lease {
                    lease_id: r.lease_id,
                    ttl_ms: r.ttl_ms,
                })
            }
            DiagRequest::LeaseRelease { lease_id } => {
                client
                    .lease_release(lease_id, 5000)
                    .map_err(|e| e.reason())?;
                Ok(DiagResponse::Action(
                    "диагностическая аренда освобождена".to_string(),
                ))
            }
            DiagRequest::FwLogGet {
                slot_id,
                generation,
            } => {
                let req = SlotRequest {
                    slot_id,
                    reserved: 0,
                    generation,
                };
                let log = client.fw_log_get(&req, 3000).map_err(|e| e.reason())?;
                Ok(DiagResponse::FwLog(fw_log_view(&log)))
            }
            DiagRequest::FwLogClear {
                slot_id,
                generation,
            } => {
                let req = SlotRequest {
                    slot_id,
                    reserved: 0,
                    generation,
                };
                client.fw_log_clear(&req, 3000).map_err(|e| e.reason())?;
                Ok(DiagResponse::Action("журнал FwDiag очищен".to_string()))
            }
            DiagRequest::FwSelfTest {
                slot_id,
                generation,
                mask,
            } => {
                let req = FwDiagSelfTestRequest {
                    slot_id,
                    reserved: 0,
                    generation,
                    mask,
                    reserved2: [0; 3],
                };
                let r = client.fw_selftest(&req, 5000).map_err(|e| e.reason())?;
                Ok(DiagResponse::SelfTest {
                    pass: r.pass,
                    run: r.run,
                })
            }
            DiagRequest::FwUnlock {
                slot_id,
                generation,
            } => {
                let req = SlotRequest {
                    slot_id,
                    reserved: 0,
                    generation,
                };
                let r = client.fw_unlock(&req, 5000).map_err(|e| e.reason())?;
                Ok(DiagResponse::Unlock {
                    unlock_id: r.unlock_id,
                    ttl_ms: r.ttl_ms,
                })
            }
            DiagRequest::FwLock { unlock_id } => {
                client.fw_lock(unlock_id, 5000).map_err(|e| e.reason())?;
                Ok(DiagResponse::Action("unlock-сессия закрыта".to_string()))
            }
            DiagRequest::Wreg {
                slot_id,
                generation,
                reg,
                value,
                sync_flags,
            } => {
                let req = WregRequest {
                    slot_id,
                    reserved: 0,
                    generation,
                    reg,
                    sync_flags,
                    reserved2: 0,
                    value,
                };
                let r = client.wreg(&req, 5000).map_err(|e| e.reason())?;
                Ok(DiagResponse::Wreg {
                    old_value: r.old_value,
                })
            }
            DiagRequest::Rdreg {
                slot_id,
                generation,
                reg,
            } => {
                let req = RdregRequest {
                    slot_id,
                    reserved: 0,
                    generation,
                    reg,
                    reserved2: [0; 3],
                };
                let r = client.rdreg(&req, 5000).map_err(|e| e.reason())?;
                Ok(DiagResponse::Rdreg { value: r.value })
            }
            DiagRequest::BatchWreg {
                slot_id,
                generation,
                words,
            } => {
                if words.is_empty() || words.len() > wire::MAX_BATCH {
                    return Err(format!("batch: допустимо 1..{} слов", wire::MAX_BATCH));
                }
                let mut req = BatchWregRequest {
                    slot_id,
                    reserved: 0,
                    generation,
                    count: words.len() as u8,
                    reserved2: [0; 3],
                    words: [0; wire::MAX_BATCH],
                };
                req.words[..words.len()].copy_from_slice(&words);
                let r = client.batch_wreg(&req, 5000).map_err(|e| e.reason())?;
                Ok(DiagResponse::Batch {
                    applied: r.applied,
                    error: r.error,
                })
            }
            DiagRequest::SpiTuner {
                slot_id,
                generation,
                word,
                sync_flags,
            } => {
                let req = SpiTunerRequest {
                    slot_id,
                    reserved: 0,
                    generation,
                    word,
                    sync_flags,
                    reserved2: [0; 3],
                };
                client.spi_tuner(&req, 5000).map_err(|e| e.reason())?;
                Ok(DiagResponse::Action("SPI тюнера: записано".to_string()))
            }
            DiagRequest::EepromRead {
                slot_id,
                generation,
                addr,
                len,
            } => {
                if len == 0 || len as usize > wire::MAX_EEPROM {
                    return Err(format!("EEPROM: длина 1..{} байт", wire::MAX_EEPROM));
                }
                let req = EepromReadRequest {
                    slot_id,
                    reserved: 0,
                    generation,
                    addr,
                    len,
                };
                let data = client.eeprom_read(&req, 5000).map_err(|e| e.reason())?;
                Ok(DiagResponse::Eeprom(data))
            }
            DiagRequest::EepromWrite {
                slot_id,
                generation,
                addr,
                data,
                confirm,
            } => {
                if !confirm {
                    return Err("запись EEPROM требует подтверждения".to_string());
                }
                if data.is_empty() || data.len() > wire::MAX_EEPROM {
                    return Err(format!("EEPROM: длина 1..{} байт", wire::MAX_EEPROM));
                }
                let mut req = EepromWriteRequest {
                    slot_id,
                    reserved: 0,
                    generation,
                    addr,
                    len: data.len() as u16,
                    confirm: 1,
                    reserved2: [0; 3],
                    data: [0; wire::MAX_EEPROM],
                };
                req.data[..data.len()].copy_from_slice(&data);
                client.eeprom_write(&req, 5000).map_err(|e| e.reason())?;
                Ok(DiagResponse::Action(format!(
                    "EEPROM записано {} байт по адресу 0x{addr:04x}",
                    data.len()
                )))
            }
            DiagRequest::RebootLoader {
                slot_id,
                generation,
                confirm,
            } => {
                if !confirm {
                    return Err("перезагрузка в ROM-loader требует подтверждения".to_string());
                }
                let req = RebootRequest {
                    slot_id,
                    reserved: 0,
                    generation,
                    confirm: 1,
                    reserved2: [0; 3],
                };
                client
                    .reboot_to_loader(&req, 5000)
                    .map_err(|e| e.reason())?;
                Ok(DiagResponse::Action(
                    "команда перезагрузки в ROM-loader отправлена".to_string(),
                ))
            }
            DiagRequest::ExperimentalGet {
                slot_id,
                generation,
            } => {
                let config = client
                    .get_experimental(slot_id, generation, 3000)
                    .map_err(|e| e.reason())?;
                Ok(DiagResponse::Experimental { config })
            }
            DiagRequest::ExperimentalSet {
                slot_id,
                generation,
                config,
            } => {
                client
                    .set_experimental(slot_id, generation, config, 3000)
                    .map_err(|e| e.reason())?;
                Ok(DiagResponse::Experimental { config })
            }
        }
    }
}

fn load_config(client: &mut DiagClient) -> Result<DiagResponse, String> {
    let snap = client.config_snapshot(800).map_err(|e| e.reason())?;
    let (hdr, offsets, rf) = client.notch_config(800).map_err(|e| e.reason())?;
    Ok(DiagResponse::Config(ConfigSnapshot {
        log_level: snap.log_level,
        firmware_set: wire::cstr(&snap.firmware_set),
        firmware_dir: wire::cstr(&snap.firmware_dir),
        own_firmware_dir: wire::cstr(&snap.own_firmware_dir),
        notch_config_path: wire::cstr(&snap.notch_config_path),
        notch: NotchConfig {
            enabled: hdr.enabled != 0,
            bandwidth_hz: hdr.bandwidth_hz,
            offsets_hz: offsets,
            rf_hz: rf,
            epoch: hdr.epoch,
        },
    }))
}

fn slot_view(s: &wire::SlotInfo) -> SlotView {
    SlotView {
        slot_id: s.slot_id,
        present: s.present != 0,
        dev_avail: s.dev_avail != 0,
        hw_ver: s.hw_ver,
        model: crate::sdrplay_api::model_name(s.hw_ver).to_string(),
        selected: s.selected != 0,
        owner_kind: s.owner_kind,
        owner_pid: s.owner_pid,
        stream_state: s.stream_state != 0,
        lease_id: s.lease_id,
        generation: s.generation,
        serial: wire::cstr(&s.serial),
    }
}

fn device_view(s: &wire::DeviceSnapshot) -> DeviceView {
    DeviceView {
        slot_id: s.slot_id,
        hw_ver: s.hw_ver,
        state: s.state,
        generation: s.generation,
        sections_mask: s.sections_mask,
        lease_id: s.lease_id,
        unlock_active: s.unlock_active != 0,
        serial: wire::cstr(&s.serial),
        streaming: s.streaming != 0,
        suspended: s.suspended != 0,
        alt: s.alt,
        stream_mode: s.stream_mode,
        ts_wall_ms: s.ts_wall_ms,
        ts_mono_ns: s.ts_mono_ns,
        params: {
            let extended = (s.params.flags & wire::PARAMS_FLAG_EXTENDED) != 0;
            DeviceParamsView {
                valid: s.params.valid != 0,
                rf_hz: s.params.rf_hz,
                fs_hz: s.params.fs_hz,
                bw_type: s.params.bw_type,
                if_type: s.params.if_type,
                gain_gr_db: s.params.gain_gr_db,
                lna_state: s.params.lna_state,
                agc_mode: s.params.agc_mode,
                lo_mode: s.params.lo_mode,
                decimation: s.params.decimation,
                dc_enable: extended
                    .then_some((s.params.ext_flags & wire::PARAMS_EXT_DC_ENABLE) != 0),
                iq_enable: extended
                    .then_some((s.params.ext_flags & wire::PARAMS_EXT_IQ_ENABLE) != 0),
                adsb_mode: extended.then_some(u32::from(s.params.adsb_mode)),
                ppm: extended.then_some(f64::from(s.params.ppm)),
                tuner: s.params.tuner,
                ..DeviceParamsView::default()
            }
        },
        dstats: DeviceStatsView {
            blocks: s.dstats.blocks,
            published: s.dstats.published,
            dropped: s.dstats.dropped,
            read_errors: s.dstats.read_errors,
            discarded: s.dstats.discarded,
            agc_writes: s.dstats.agc_writes,
            header_only: s.dstats.header_only,
            hdr_blocks: s.dstats.hdr_blocks,
            hdr_dsp_resets: s.dstats.hdr_dsp_resets,
            gap_blocks: s.dstats.gap_blocks,
            header_gaps: s.dstats.header_gaps,
            last_gap: s.dstats.last_gap,
            gap_samples: s.dstats.gap_samples,
            max_gap_samples: s.dstats.max_gap_samples,
            fw_diag_valid: s.dstats.fw_diag_valid != 0,
            fw_variant: s.dstats.fw_variant,
            fw_features: s.dstats.fw_features,
            fw_bcd_device: s.dstats.fw_bcd_device,
            fw_polls: s.dstats.fw_polls,
            fw_poll_errors: s.dstats.fw_poll_errors,
            fw_last_error: s.dstats.fw_last_error,
            fw_spi_timeout: s.dstats.fw_spi_timeout,
            fw_ep0_stall: s.dstats.fw_ep0_stall,
            fw_unknown_req: s.dstats.fw_unknown_req,
            fw_eeprom_err: s.dstats.fw_eeprom_err,
            fw_flags: s.dstats.fw_flags,
            fw_ep1_txcsr: s.dstats.fw_ep1_txcsr,
            fw_ep1_underrun: s.dstats.fw_ep1_underrun,
            fw_reset: s.dstats.fw_reset,
            fw_suspend: s.dstats.fw_suspend,
            fw_resume: s.dstats.fw_resume,
        },
        tstats: TransportStatsView {
            submits: s.tstats.submits,
            completions: s.tstats.completions,
            retired: s.tstats.retired,
            iso_packets_with_data: s.tstats.iso_packets_with_data,
            bytes_queued: s.tstats.bytes_queued,
            bytes_dropped: s.tstats.bytes_dropped,
            overflows: s.tstats.overflows,
            realignments: s.tstats.realignments,
            iso_packets: s.tstats.iso_packets,
            iso_empty: s.tstats.iso_empty,
            iso_short: s.tstats.iso_short,
            iso_unaligned: s.tstats.iso_unaligned,
            iso_errors: s.tstats.iso_errors,
            iso_bytes_skipped: s.tstats.iso_bytes_skipped,
            status_counts: s.tstats.status_counts,
            max_in_flight: s.tstats.max_in_flight,
        },
        dsp: DspTimingView {
            ns: s.dsp_timing.ns,
            blocks: s.dsp_timing.blocks,
        },
        fw_info: FwInfoView {
            valid: s.fw_info.valid != 0,
            variant: s.fw_info.variant,
            proto: s.fw_info.proto,
            features: s.fw_info.features,
            batch_addr: s.fw_info.batch_addr,
            batch_max: s.fw_info.batch_max,
            log_entries: s.fw_info.log_entries,
            log_total: s.fw_info.log_total,
            bcd_device: s.fw_info.bcd_device,
        },
        fw_status: FwStatusView {
            br_status: s.fw_status.br_status,
            br_straps: s.fw_status.br_straps,
            br_spirx: s.fw_status.br_spirx,
            gpio_shadow: s.fw_status.gpio_shadow,
            adcpll_shadow: s.fw_status.adcpll_shadow,
            usb_flags: s.fw_status.usb_flags,
            cur_alt: s.fw_status.cur_alt,
            cur_config: s.fw_status.cur_config,
            ep0_state: s.fw_status.ep0_state,
            ep0_src: s.fw_status.ep0_src,
            self_test: s.fw_status.self_test,
            last_error: s.fw_status.last_error,
        },
        fw_stats: FwStatsView {
            ticks: s.fw_stats.ticks,
            ep0_setup: s.fw_stats.ep0_setup,
            vendor_req: s.fw_stats.vendor_req,
            std_req: s.fw_stats.std_req,
            reset: s.fw_stats.reset,
            suspend: s.fw_stats.suspend,
            resume: s.fw_stats.resume,
            spi_timeout: s.fw_stats.spi_timeout,
            ep0_stall: s.fw_stats.ep0_stall,
            unknown_req: s.fw_stats.unknown_req,
            eeprom_err: s.fw_stats.eeprom_err,
            last_error: s.fw_stats.last_error,
            self_test: s.fw_stats.self_test,
            flags: s.fw_stats.flags,
            max_usb_isr: s.fw_stats.max_usb_isr,
            ep1_txcsr: s.fw_stats.ep1_txcsr,
            ep1_underrun: s.fw_stats.ep1_underrun,
        },
        fw_log: fw_log_view(&s.fw_log),
        notch: NotchStatusView {
            enabled: s.notch.enabled != 0,
            bandwidth_hz: s.notch.bandwidth_hz,
            offsets_count: s.notch.offsets_count,
            rf_count: s.notch.rf_count,
            epoch: s.notch.epoch,
        },
        overload: OverloadStatsView {
            state: s.overload.state,
            lna_state: s.overload.lna_state,
            lna_max: s.overload.lna_max,
            agc_mode: s.overload.agc_mode,
            flags: s.overload.flags,
            rms_dbfs_x10: s.overload.rms_dbfs_x10,
            peak_dbfs_x10: s.overload.peak_dbfs_x10,
            gain_gr_db: s.overload.gain_gr_db,
            min_gr_db: s.overload.min_gr_db,
            max_rms_dbfs_x10: s.overload.max_rms_dbfs_x10,
            transitions: s.overload.transitions,
            clip_samples: s.overload.clip_samples,
            clip_blocks: s.overload.clip_blocks,
            overload_blocks: s.overload.overload_blocks,
            high_input_blocks: s.overload.high_input_blocks,
            blocks: s.overload.blocks,
            last_change_ms: s.overload.last_change_ms,
        },
    }
}

fn fw_log_view(log: &wire::FwDiagLog) -> FwLogView {
    let len = log.entries.len();
    let count = (log.count as usize).min(len);
    let mut entries = Vec::with_capacity(count);
    // Кольцо прошивки: head — индекс следующей записи; читаем count последних
    // записей в хронологическом порядке. Индекс считаем без wrapping_sub:
    // при head < count он даёт индекс начала кольца в пределах len.
    let start = if count == 0 || len == 0 {
        0
    } else {
        ((log.head as usize % len) + len - count) % len
    };
    for i in 0..count {
        let e = &log.entries[(start + i) % len];
        entries.push(FwLogEntryView {
            kind: e.kind,
            code: e.code,
            arg: e.arg,
            ticks: e.ticks,
        });
    }
    FwLogView {
        head: log.head,
        count: log.count,
        entries,
    }
}

fn logs_page(r: &wire::LogRingResponse) -> LogsPage {
    let n = (r.count as usize).min(r.records.len());
    let mut entries = Vec::with_capacity(n);
    for rec in &r.records[..n] {
        let text = wire::cstr_len(&rec.text, usize::from(rec.text_len));
        entries.push(LogEntry {
            seq: rec.seq,
            ts_wall_ms: rec.ts_wall_ms,
            level: rec.level,
            component: rec.component,
            slot_id: rec.slot_id,
            event_code: rec.event_code,
            text,
        });
    }
    LogsPage {
        entries,
        next_seq: r.next_seq,
        first_seq: r.first_seq,
        last_seq: r.last_seq,
        dropped: r.dropped,
    }
}

impl crate::ports::DiagMonitor for SystemDiagMonitor {
    fn poll(&mut self) -> ConnectionSnapshot {
        SystemDiagMonitor::poll(self)
    }

    fn execute(&mut self, req: DiagRequest) -> Result<DiagResponse, String> {
        SystemDiagMonitor::execute(self, req)
    }
}

fn enhanced_state(
    welcome: &wire::WelcomeResponse,
    snap: &wire::ServiceSnapshot,
) -> ConnectionSnapshot {
    let capabilities =
        CapabilityMatrix::from_welcome(welcome.service_caps, welcome.policy_level, welcome.auth)
            .with_owner(Ownership::None);
    ConnectionSnapshot {
        mode: ServiceMode::Enhanced,
        reason: None,
        service_version: welcome_service_version(welcome),
        api_version: welcome_api_version(welcome),
        service_pid: Some(snap.pid),
        uptime_ms: Some(snap.uptime_ms),
        build_tag: snapshot_build_tag(snap),
        slot_count: Some(snap.slot_count),
        max_payload: welcome.max_payload,
        max_inflight: welcome.max_inflight,
        capabilities,
    }
}

fn panel_snapshot_from_service(snap: &wire::ServiceSnapshot) -> ServicePanelSnapshot {
    ServicePanelSnapshot {
        status: Ok(panel_domain::domain::ServiceStatus {
            state_code: snap.service_state as u32,
            state: match snap.service_state {
                0 => "запуск…",
                1 => "работает",
                2 => "остановка…",
                _ => "неизвестно",
            },
            pid: snap.pid,
            controls_accepted: 0,
        }),
        control_access: Default::default(),
        image: None,
        image_size: None,
        log_path: None,
        debug_override: None,
        notch_path: String::new(),
        notch_preview: None,
        log_lines: Vec::new(),
        diag_lines: Vec::new(),
        log_error: None,
        host: Default::default(),
    }
}

/// Хелпер для тестов/UI: приведение `LogQuery` по умолчанию.
pub fn default_log_query() -> LogQuery {
    LogQuery {
        after_seq: 0,
        max_records: 64,
        min_level: 0,
        component_mask: 0,
        slot_filter: wire::SLOT_NONE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fw_log_view_wraps_ring_in_chronological_order() {
        let mut log: wire::FwDiagLog = Default::default();
        for (i, e) in log.entries.iter_mut().enumerate() {
            e.code = 10 + i as u8;
        }
        log.head = 1;
        log.count = 3;
        let view = fw_log_view(&log);
        let codes: Vec<u8> = view.entries.iter().map(|e| e.code).collect();
        assert_eq!(
            codes,
            vec![13, 14, 10],
            "кольцо читается от head-count по модулю"
        );
    }

    #[test]
    fn missing_pipe_falls_back_to_compatibility() {
        let mut monitor = SystemDiagMonitor::with_pipe(Some(
            r"\\.\pipe\OpenRSP.MissingPipe.UnitTest".to_string(),
        ));
        let snap = monitor.poll();
        assert_eq!(snap.mode, ServiceMode::Compatibility);
        assert!(snap.reason.is_some());
        assert!(!snap.capabilities.enhanced);
        assert!(!snap.capabilities.l1_allowed());
        assert!(!snap.capabilities.l3_allowed());
        assert!(monitor.execute(DiagRequest::LoadConfig).is_err());
    }
}
