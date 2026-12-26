//! Доменные модели Diag/Control v2 для UI: запросы/ответы, мониторинг, журнал, аудит, L3.

use crate::config::{ConfigApplyResult, ConfigEdit, ConfigSnapshot};

pub mod log_level {
    pub const DISABLE: u8 = 0;
    pub const VERBOSE: u8 = 1;
    pub const WARNING: u8 = 2;
    pub const ERROR: u8 = 3;
    pub const MESSAGE: u8 = 4;
}

pub mod owner_kind {
    pub const NONE: u8 = 0;
    pub const LEGACY: u8 = 1;
    pub const DIAG_LEASE: u8 = 2;
}

pub mod section {
    pub const PARAMS: u32 = 0x01;
    pub const DEVICE_STATS: u32 = 0x02;
    pub const TRANSPORT_STATS: u32 = 0x04;
    pub const DSP_TIMING: u32 = 0x08;
    pub const FWDIAG: u32 = 0x10;
    pub const NOTCH: u32 = 0x20;
    pub const OVERLOAD: u32 = 0x40;
}

/// `diag_overload_stats_t.state`
pub mod overload_state {
    pub const NORMAL: u8 = 0;
    pub const HIGH_INPUT: u8 = 1;
    pub const ADC_CLIP: u8 = 2;
    pub const FRONT_END: u8 = 3;
}

/// `diag_overload_stats_t.flags`
pub mod overload_flag {
    pub const AGC_ENABLED: u32 = 1 << 0;
    pub const GAIN_AT_LIMIT: u32 = 1 << 1;
    pub const LNA_AT_MAX: u32 = 1 << 2;
    pub const CLIPPING: u32 = 1 << 3;
    pub const VALID: u32 = 1 << 4;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LogQuery {
    pub after_seq: u64,
    pub max_records: u16,
    pub min_level: u8,
    pub component_mask: u32,
    pub slot_filter: u16,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LogEntry {
    pub seq: u64,
    pub ts_wall_ms: u64,
    pub level: u8,
    pub component: u16,
    pub slot_id: u16,
    pub event_code: u32,
    pub text: String,
}

/// Фильтр записей кольцевого журнала: один источник истины для отображения и CSV.
#[derive(Clone, Debug)]
pub struct LogFilter {
    pub min_level: u8,
    pub component_mask: u32,
    pub slot_filter: u16,
    pub needle_lower: String,
}

impl Default for LogFilter {
    fn default() -> Self {
        Self {
            min_level: 0,
            component_mask: 0,
            slot_filter: 0xFFFF,
            needle_lower: String::new(),
        }
    }
}

impl LogFilter {
    pub fn new(min_level: u8, component_mask: u32, slot_filter: u16, search: &str) -> Self {
        Self {
            min_level,
            component_mask,
            slot_filter,
            needle_lower: search.to_lowercase(),
        }
    }

    fn component_allowed(&self, component: u16) -> bool {
        self.component_mask == 0
            || 1u32
                .checked_shl(u32::from(component))
                .is_some_and(|bit| (self.component_mask & bit) != 0)
    }

    pub fn matches(&self, e: &LogEntry) -> bool {
        if self.min_level != 0 && e.level < self.min_level {
            return false;
        }
        if !self.component_allowed(e.component) {
            return false;
        }
        if self.slot_filter != 0xFFFF && e.slot_id != self.slot_filter {
            return false;
        }
        self.needle_lower.is_empty() || e.text.to_lowercase().contains(&self.needle_lower)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LogsPage {
    pub entries: Vec<LogEntry>,
    pub next_seq: u64,
    pub first_seq: u64,
    pub last_seq: u64,
    pub dropped: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AuditEntry {
    pub seq: u64,
    pub ts_wall_ms: u64,
    pub client_pid: u32,
    pub opcode: u16,
    pub status: u16,
    pub slot_id: u16,
    pub level: u8,
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SlotView {
    pub slot_id: u16,
    pub present: bool,
    pub dev_avail: bool,
    pub hw_ver: u8,
    pub model: String,
    pub selected: bool,
    pub owner_kind: u8,
    pub owner_pid: u32,
    pub stream_state: bool,
    pub lease_id: u32,
    pub generation: u32,
    pub serial: String,
}

impl SlotView {
    pub fn leased_by_panel(&self, generation: u32, lease: Option<u32>) -> bool {
        self.present
            && self.generation == generation
            && generation != 0
            && self.owner_kind == owner_kind::DIAG_LEASE
            && self.lease_id != 0
            && lease == Some(self.lease_id)
            && !self.stream_state
    }

    pub fn profile_readable(&self) -> bool {
        self.present && self.selected && self.owner_kind == owner_kind::LEGACY
    }

    pub fn profile_writable(&self) -> bool {
        self.profile_readable() && !self.stream_state && matches!(self.hw_ver, 1 | 255)
    }

    /// Можно ли взять эксклюзивную аренду этого слота: устройство присутствует и
    /// никем не занято (нет legacy-выбора/потока и активной аренды).
    pub fn lease_available(&self) -> bool {
        self.present
            && self.dev_avail
            && self.owner_kind == owner_kind::NONE
            && !self.stream_state
            && self.lease_id == 0
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeviceParamsView {
    pub valid: bool,
    pub rf_hz: f64,
    pub fs_hz: f64,
    pub bw_type: u32,
    pub if_type: u32,
    pub gain_gr_db: i32,
    pub lna_state: u8,
    pub agc_mode: u8,
    pub lo_mode: u8,
    pub decimation: u16,
    /// `None` — значение не передано (снимок по wire IPC не содержит DC/IQ/ppm/ADS-B).
    pub dc_enable: Option<bool>,
    pub iq_enable: Option<bool>,
    pub adsb_mode: Option<u32>,
    pub ppm: Option<f64>,
    pub tuner: u32,
    pub mode: u8,
    pub fs_sync_update: u8,
    pub fs_recal: u8,
    pub sync_sample_num: u32,
    pub sync_period: u32,
    pub reset_gain_update: bool,
    pub reset_rf_update: bool,
    pub reset_fs_update: bool,
    pub gain_sync_update: u8,
    pub rf_sync_update: u8,
    pub min_gr: i32,
    pub dc_cal: u8,
    pub dc_speedup: u8,
    pub dc_track_time: i32,
    pub dc_refresh_rate_time: i32,
    pub agc_setpoint_dbfs: i32,
    pub agc_attack_ms: u16,
    pub agc_decay_ms: u16,
    pub agc_decay_delay_ms: u16,
    pub agc_decay_threshold_db: u16,
    pub agc_sync_update: u8,
    pub decimation_wide_band: u8,
    pub samples_per_pkt: u32,
    pub gain_curr: f32,
    pub gain_max: f32,
    pub gain_min: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeviceStatsView {
    pub blocks: u64,
    pub published: u64,
    pub dropped: u64,
    pub read_errors: u64,
    pub discarded: u64,
    pub agc_writes: u64,
    pub header_only: u64,
    pub hdr_blocks: u64,
    pub hdr_dsp_resets: u64,
    pub gap_blocks: u64,
    pub header_gaps: u64,
    pub last_gap: u64,
    pub gap_samples: u64,
    pub max_gap_samples: u64,
    pub fw_diag_valid: bool,
    pub fw_variant: u8,
    pub fw_features: u16,
    pub fw_bcd_device: u16,
    pub fw_polls: u64,
    pub fw_poll_errors: u64,
    pub fw_last_error: u8,
    pub fw_spi_timeout: u8,
    pub fw_ep0_stall: u8,
    pub fw_unknown_req: u8,
    pub fw_eeprom_err: u8,
    pub fw_flags: u8,
    pub fw_ep1_txcsr: u8,
    pub fw_ep1_underrun: u8,
    pub fw_reset: u8,
    pub fw_suspend: u8,
    pub fw_resume: u8,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TransportStatsView {
    pub submits: u64,
    pub completions: u64,
    pub retired: u64,
    pub iso_packets_with_data: u64,
    pub bytes_queued: u64,
    pub bytes_dropped: u64,
    pub overflows: u64,
    pub realignments: u64,
    pub iso_packets: u64,
    pub iso_empty: u64,
    pub iso_short: u64,
    pub iso_unaligned: u64,
    pub iso_errors: u64,
    pub iso_bytes_skipped: u64,
    pub status_counts: [u64; 8],
    pub max_in_flight: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DspTimingView {
    pub ns: [u64; 6],
    pub blocks: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FwInfoView {
    pub valid: bool,
    pub variant: u8,
    pub proto: u8,
    pub features: u16,
    pub batch_addr: u16,
    pub batch_max: u8,
    pub log_entries: u8,
    pub log_total: u8,
    pub bcd_device: u16,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FwStatusView {
    pub br_status: u8,
    pub br_straps: u8,
    pub br_spirx: u8,
    pub gpio_shadow: [u8; 4],
    pub adcpll_shadow: [u8; 4],
    pub usb_flags: u8,
    pub cur_alt: u8,
    pub cur_config: u8,
    pub ep0_state: u8,
    pub ep0_src: u8,
    pub self_test: u8,
    pub last_error: u8,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FwStatsView {
    pub ticks: u32,
    pub ep0_setup: u16,
    pub vendor_req: u16,
    pub std_req: u16,
    pub reset: u8,
    pub suspend: u8,
    pub resume: u8,
    pub spi_timeout: u8,
    pub ep0_stall: u8,
    pub unknown_req: u8,
    pub eeprom_err: u8,
    pub last_error: u8,
    pub self_test: u8,
    pub flags: u8,
    pub max_usb_isr: u16,
    pub ep1_txcsr: u8,
    pub ep1_underrun: u8,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FwLogEntryView {
    pub kind: u8,
    pub code: u8,
    pub arg: u16,
    pub ticks: u16,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FwLogView {
    pub head: u8,
    pub count: u8,
    pub entries: Vec<FwLogEntryView>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NotchStatusView {
    pub enabled: bool,
    pub bandwidth_hz: f64,
    pub offsets_count: u32,
    pub rf_count: u32,
    pub epoch: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct OverloadStatsView {
    pub state: u8,
    pub lna_state: u8,
    pub lna_max: u8,
    pub agc_mode: u8,
    pub flags: u32,
    pub rms_dbfs_x10: i32,
    pub peak_dbfs_x10: i32,
    pub gain_gr_db: i32,
    pub min_gr_db: i32,
    pub max_rms_dbfs_x10: i32,
    pub transitions: u32,
    pub clip_samples: u64,
    pub clip_blocks: u64,
    pub overload_blocks: u64,
    pub high_input_blocks: u64,
    pub blocks: u64,
    pub last_change_ms: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeviceView {
    pub slot_id: u16,
    pub hw_ver: u8,
    pub state: u8,
    pub generation: u32,
    pub sections_mask: u32,
    pub lease_id: u32,
    pub unlock_active: bool,
    pub serial: String,
    pub streaming: bool,
    pub suspended: bool,
    pub alt: u8,
    pub stream_mode: u8,
    pub ts_wall_ms: u64,
    pub ts_mono_ns: u64,
    pub params: DeviceParamsView,
    pub dstats: DeviceStatsView,
    pub tstats: TransportStatsView,
    pub dsp: DspTimingView,
    pub fw_info: FwInfoView,
    pub fw_status: FwStatusView,
    pub fw_stats: FwStatsView,
    pub fw_log: FwLogView,
    pub notch: NotchStatusView,
    pub overload: OverloadStatsView,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MonitorData {
    pub slots: Vec<SlotView>,
    pub snapshot: Option<DeviceView>,
    pub snapshot_error: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EventView {
    pub seq: u64,
    pub ts_mono_ns: u64,
    pub topic: u16,
    pub severity: u8,
    pub slot_id: u16,
    pub generation: u32,
    pub code: u32,
    pub flags: u32,
    pub dropped_before: bool,
}

pub fn topic_name(topic: u16) -> &'static str {
    match topic {
        0 => "service",
        1 => "slot",
        2 => "device",
        3 => "alert",
        4 => "firmware",
        5 => "policy",
        6 => "log",
        _ => "?",
    }
}

pub fn severity_name(sev: u8) -> &'static str {
    match sev {
        0 => "info",
        1 => "warning",
        2 => "error",
        _ => "?",
    }
}

/// Группа запроса для адресной обработки ошибок/ответов в состоянии UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagTag {
    Config,
    Monitor,
    Logs,
    Audit,
    Events,
    Hw,
    Action,
}

impl DiagRequest {
    pub fn tag(&self) -> DiagTag {
        match self {
            DiagRequest::Subscribe { .. } | DiagRequest::PollEvents => DiagTag::Events,
            DiagRequest::LoadConfig
            | DiagRequest::ValidateConfig(_)
            | DiagRequest::ApplyConfig(_)
            | DiagRequest::ReloadNotch => DiagTag::Config,
            DiagRequest::Monitor { .. } => DiagTag::Monitor,
            DiagRequest::Logs { .. } => DiagTag::Logs,
            DiagRequest::Audit { .. } => DiagTag::Audit,
            DiagRequest::SetLogLevel { .. }
            | DiagRequest::SetLogFilePath(_)
            | DiagRequest::ClearLog { .. } => DiagTag::Action,
            _ => DiagTag::Hw,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum DiagRequest {
    Subscribe {
        topics_mask: u32,
        min_level: u8,
    },
    PollEvents,
    LoadConfig,
    ValidateConfig(ConfigEdit),
    ApplyConfig(ConfigEdit),
    Monitor {
        slot_id: Option<u16>,
    },
    Logs {
        query: LogQuery,
    },
    Audit {
        after_seq: u64,
        max_records: u16,
    },
    SetLogLevel {
        level: u8,
        component: u16,
        slot_id: u16,
    },
    /// Автонастройка файлового лога службы (путь по умолчанию или явный).
    SetLogFilePath(Option<String>),
    ReloadNotch,
    ClearLog {
        scope: u8,
        slot_id: u16,
    },
    LeaseAcquire {
        slot_id: u16,
        generation: u32,
        ttl_ms: u32,
    },
    LeaseRelease {
        lease_id: u32,
    },
    FwLogGet {
        slot_id: u16,
        generation: u32,
    },
    FwLogClear {
        slot_id: u16,
        generation: u32,
    },
    FwSelfTest {
        slot_id: u16,
        generation: u32,
        mask: u8,
    },
    FwUnlock {
        slot_id: u16,
        generation: u32,
    },
    FwLock {
        unlock_id: u32,
    },
    Wreg {
        slot_id: u16,
        generation: u32,
        reg: u8,
        value: u32,
        sync_flags: u8,
    },
    Rdreg {
        slot_id: u16,
        generation: u32,
        reg: u8,
    },
    BatchWreg {
        slot_id: u16,
        generation: u32,
        words: Vec<u32>,
    },
    SpiTuner {
        slot_id: u16,
        generation: u32,
        word: u32,
        sync_flags: u8,
    },
    EepromRead {
        slot_id: u16,
        generation: u32,
        addr: u16,
        len: u16,
    },
    EepromWrite {
        slot_id: u16,
        generation: u32,
        addr: u16,
        data: Vec<u8>,
        confirm: bool,
    },
    RebootLoader {
        slot_id: u16,
        generation: u32,
        confirm: bool,
    },
    ExperimentalGet {
        slot_id: u16,
        generation: u32,
    },
    ExperimentalSet {
        slot_id: u16,
        generation: u32,
        config: u32,
    },
}

// Ответы v2 короткоживущие и передаются по одному; размер варианта Monitor не критичен.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq)]
pub enum DiagResponse {
    Subscribed,
    Events(Vec<EventView>),
    Config(ConfigSnapshot),
    ConfigResult {
        dry_run: bool,
        result: ConfigApplyResult,
    },
    Monitor(MonitorData),
    Logs(LogsPage),
    Audit {
        entries: Vec<AuditEntry>,
        next_seq: u64,
    },
    Action(String),
    Lease {
        lease_id: u32,
        ttl_ms: u32,
    },
    Unlock {
        unlock_id: u32,
        ttl_ms: u32,
    },
    FwLog(FwLogView),
    SelfTest {
        pass: u8,
        run: u8,
    },
    Wreg {
        old_value: u32,
    },
    Rdreg {
        value: u32,
    },
    Batch {
        applied: u8,
        error: u8,
    },
    Eeprom(Vec<u8>),
    Experimental {
        config: u32,
    },
}

pub fn level_name(level: u8) -> &'static str {
    match level {
        log_level::DISABLE => "выкл",
        log_level::VERBOSE => "подробный",
        log_level::WARNING => "предупреждение",
        log_level::ERROR => "ошибка",
        log_level::MESSAGE => "сообщение",
        _ => "?",
    }
}

pub fn component_name(component: u16) -> &'static str {
    match component {
        1 => "служба",
        2 => "устройство",
        3 => "клиент",
        _ => "неизвестно",
    }
}

pub fn owner_name(kind: u8) -> &'static str {
    match kind {
        owner_kind::LEGACY => "legacy",
        owner_kind::DIAG_LEASE => "diag-lease",
        _ => "свободен",
    }
}

pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

pub fn csv_escape(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Сериализация снимка мониторинга в JSON (для экспорта из UI).
pub fn monitor_json(data: &MonitorData) -> String {
    let mut s = String::from("{\n  \"slots\": [");
    for (i, sl) in data.slots.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s += &format!(
            "\n    {{\"slot_id\": {}, \"serial\": \"{}\", \"present\": {}, \"owner_kind\": {}, \"owner_pid\": {}, \"stream\": {}, \"lease_id\": {}, \"generation\": {}}}",
            sl.slot_id,
            json_escape(&sl.serial),
            sl.present,
            sl.owner_kind,
            sl.owner_pid,
            sl.stream_state,
            sl.lease_id,
            sl.generation
        );
    }
    s += "\n  ],\n  \"snapshot\": ";
    match &data.snapshot {
        None => s += "null",
        Some(d) => {
            s += &format!(
                "{{\n    \"slot_id\": {}, \"serial\": \"{}\", \"generation\": {}, \"streaming\": {}, \"suspended\": {}, \"alt\": {}, \"stream_mode\": {},\n    \"params\": {{\"valid\": {}, \"rf_hz\": {}, \"fs_hz\": {}, \"bw_type\": {}, \"if_type\": {}, \"gain_gr_db\": {}, \"lna_state\": {}, \"agc_mode\": {}, \"lo_mode\": {}, \"decimation\": {}}},\n    \"dstats\": {{\"blocks\": {}, \"published\": {}, \"dropped\": {}, \"read_errors\": {}, \"discarded\": {}, \"agc_writes\": {}, \"header_only\": {}, \"hdr_blocks\": {}, \"hdr_dsp_resets\": {}, \"gap_blocks\": {}, \"header_gaps\": {}, \"last_gap\": {}, \"gap_samples\": {}, \"max_gap_samples\": {}, \"fw_diag_valid\": {}, \"fw_variant\": {}, \"fw_features\": {}, \"fw_polls\": {}, \"fw_poll_errors\": {}, \"fw_last_error\": {}, \"fw_spi_timeout\": {}, \"fw_ep0_stall\": {}, \"fw_unknown_req\": {}, \"fw_eeprom_err\": {}, \"fw_ep1_txcsr\": {}, \"fw_ep1_underrun\": {}}},\n    \"tstats\": {{\"submits\": {}, \"completions\": {}, \"retired\": {}, \"bytes_queued\": {}, \"bytes_dropped\": {}, \"overflows\": {}, \"realignments\": {}, \"iso_packets\": {}, \"iso_empty\": {}, \"iso_short\": {}, \"iso_unaligned\": {}, \"iso_errors\": {}, \"iso_bytes_skipped\": {}, \"max_in_flight\": {}}},\n    \"dsp\": {{\"ns\": [{}, {}, {}, {}, {}, {}], \"blocks\": {}}},\n    \"fw_info\": {{\"valid\": {}, \"variant\": {}, \"proto\": {}, \"features\": {}, \"batch_max\": {}, \"bcd_device\": {}}},\n    \"fw_status\": {{\"br_status\": {}, \"last_error\": {}, \"self_test\": {}, \"cur_alt\": {}}},\n    \"fw_stats\": {{\"ticks\": {}, \"vendor_req\": {}, \"spi_timeout\": {}, \"ep0_stall\": {}, \"eeprom_err\": {}, \"last_error\": {}, \"self_test\": {}, \"max_usb_isr\": {}, \"ep1_txcsr\": {}, \"ep1_underrun\": {}}},\n    \"notch\": {{\"enabled\": {}, \"bandwidth_hz\": {}, \"offsets_count\": {}, \"rf_count\": {}, \"epoch\": {}}}\n  }}",
                d.slot_id, json_escape(&d.serial), d.generation, d.streaming, d.suspended, d.alt, d.stream_mode,
                d.params.valid, d.params.rf_hz, d.params.fs_hz, d.params.bw_type, d.params.if_type, d.params.gain_gr_db, d.params.lna_state, d.params.agc_mode, d.params.lo_mode, d.params.decimation,
                d.dstats.blocks, d.dstats.published, d.dstats.dropped, d.dstats.read_errors, d.dstats.discarded, d.dstats.agc_writes, d.dstats.header_only, d.dstats.hdr_blocks, d.dstats.hdr_dsp_resets, d.dstats.gap_blocks, d.dstats.header_gaps, d.dstats.last_gap, d.dstats.gap_samples, d.dstats.max_gap_samples, d.dstats.fw_diag_valid, d.dstats.fw_variant, d.dstats.fw_features, d.dstats.fw_polls, d.dstats.fw_poll_errors, d.dstats.fw_last_error, d.dstats.fw_spi_timeout, d.dstats.fw_ep0_stall, d.dstats.fw_unknown_req, d.dstats.fw_eeprom_err, d.dstats.fw_ep1_txcsr, d.dstats.fw_ep1_underrun,
                d.tstats.submits, d.tstats.completions, d.tstats.retired, d.tstats.bytes_queued, d.tstats.bytes_dropped, d.tstats.overflows, d.tstats.realignments, d.tstats.iso_packets, d.tstats.iso_empty, d.tstats.iso_short, d.tstats.iso_unaligned, d.tstats.iso_errors, d.tstats.iso_bytes_skipped, d.tstats.max_in_flight,
                d.dsp.ns[0], d.dsp.ns[1], d.dsp.ns[2], d.dsp.ns[3], d.dsp.ns[4], d.dsp.ns[5], d.dsp.blocks,
                d.fw_info.valid, d.fw_info.variant, d.fw_info.proto, d.fw_info.features, d.fw_info.batch_max, d.fw_info.bcd_device,
                d.fw_status.br_status, d.fw_status.last_error, d.fw_status.self_test, d.fw_status.cur_alt,
                d.fw_stats.ticks, d.fw_stats.vendor_req, d.fw_stats.spi_timeout, d.fw_stats.ep0_stall, d.fw_stats.eeprom_err, d.fw_stats.last_error, d.fw_stats.self_test, d.fw_stats.max_usb_isr, d.fw_stats.ep1_txcsr, d.fw_stats.ep1_underrun,
                d.notch.enabled, d.notch.bandwidth_hz, d.notch.offsets_count, d.notch.rf_count, d.notch.epoch
            );
        }
    }
    s += "\n}\n";
    s
}

pub fn monitor_csv(data: &MonitorData) -> String {
    let mut s = String::from("key,value\n");
    if let Some(d) = &data.snapshot {
        s += &format!(
            "slot_id,{}\nserial,{}\nstreaming,{}\nsuspended,{}\nalt,{}\nstream_mode,{}\n",
            d.slot_id,
            csv_escape(&d.serial),
            d.streaming,
            d.suspended,
            d.alt,
            d.stream_mode
        );
        s += &format!("rf_hz,{}\nfs_hz,{}\nbw_type,{}\nif_type,{}\ngain_gr_db,{}\nlna_state,{}\nagc_mode,{}\nlo_mode,{}\ndecimation,{}\n", d.params.rf_hz, d.params.fs_hz, d.params.bw_type, d.params.if_type, d.params.gain_gr_db, d.params.lna_state, d.params.agc_mode, d.params.lo_mode, d.params.decimation);
        s += &format!("blocks,{}\npublished,{}\ndropped,{}\nread_errors,{}\ndiscarded,{}\nheader_only,{}\nhdr_blocks,{}\nhdr_dsp_resets,{}\ngap_blocks,{}\nheader_gaps,{}\nlast_gap,{}\ngap_samples,{}\nmax_gap_samples,{}\n", d.dstats.blocks, d.dstats.published, d.dstats.dropped, d.dstats.read_errors, d.dstats.discarded, d.dstats.header_only, d.dstats.hdr_blocks, d.dstats.hdr_dsp_resets, d.dstats.gap_blocks, d.dstats.header_gaps, d.dstats.last_gap, d.dstats.gap_samples, d.dstats.max_gap_samples);
        s += &format!("fw_diag_valid,{}\nfw_variant,{}\nfw_features,{}\nfw_polls,{}\nfw_poll_errors,{}\nfw_last_error,{}\nfw_spi_timeout,{}\nfw_ep0_stall,{}\nfw_eeprom_err,{}\n", d.dstats.fw_diag_valid, d.dstats.fw_variant, d.dstats.fw_features, d.dstats.fw_polls, d.dstats.fw_poll_errors, d.dstats.fw_last_error, d.dstats.fw_spi_timeout, d.dstats.fw_ep0_stall, d.dstats.fw_eeprom_err);
        s += &format!("submits,{}\ncompletions,{}\nretired,{}\nbytes_queued,{}\nbytes_dropped,{}\noverflows,{}\nrealignments,{}\niso_packets,{}\niso_empty,{}\niso_short,{}\niso_unaligned,{}\niso_errors,{}\niso_bytes_skipped,{}\nmax_in_flight,{}\n", d.tstats.submits, d.tstats.completions, d.tstats.retired, d.tstats.bytes_queued, d.tstats.bytes_dropped, d.tstats.overflows, d.tstats.realignments, d.tstats.iso_packets, d.tstats.iso_empty, d.tstats.iso_short, d.tstats.iso_unaligned, d.tstats.iso_errors, d.tstats.iso_bytes_skipped, d.tstats.max_in_flight);
        s += &format!("dsp_blocks,{}\ndsp_ns_unpack,{}\ndsp_ns_dc,{}\ndsp_ns_agc,{}\ndsp_ns_down,{}\ndsp_ns_dec,{}\ndsp_ns_iq,{}\n", d.dsp.blocks, d.dsp.ns[0], d.dsp.ns[1], d.dsp.ns[2], d.dsp.ns[3], d.dsp.ns[4], d.dsp.ns[5]);
        s += &format!("notch_enabled,{}\nnotch_bandwidth_hz,{}\nnotch_offsets,{}\nnotch_rf,{}\nnotch_epoch,{}\n", d.notch.enabled, d.notch.bandwidth_hz, d.notch.offsets_count, d.notch.rf_count, d.notch.epoch);
    }
    s
}

/// Сериализация журнала в CSV. Имена уровня и компонента передаются из UI,
/// чтобы файл содержал локализованные (или языконейтральные) значения.
pub fn logs_csv(
    entries: &[LogEntry],
    level_label: impl Fn(u8) -> String,
    component_label: impl Fn(u16) -> String,
) -> String {
    let mut s = String::from("seq,ts_wall_ms,level,component,slot_id,event_code,text\n");
    for e in entries {
        s += &format!(
            "{},{},{},{},{},{},{}\n",
            e.seq,
            e.ts_wall_ms,
            level_label(e.level),
            csv_escape(&component_label(e.component)),
            e.slot_id,
            e.event_code,
            csv_escape(&e.text)
        );
    }
    s
}

pub fn audit_json(entries: &[AuditEntry]) -> String {
    let mut s = String::from("[\n");
    for (i, a) in entries.iter().enumerate() {
        if i > 0 {
            s.push_str(",\n");
        }
        s += &format!("  {{\"seq\": {}, \"ts_wall_ms\": {}, \"client_pid\": {}, \"opcode\": {}, \"status\": {}, \"slot_id\": {}, \"level\": {}, \"detail\": \"{}\"}}", a.seq, a.ts_wall_ms, a.client_pid, a.opcode, a.status, a.slot_id, a.level, json_escape(&a.detail));
    }
    s += "\n]\n";
    s
}

pub fn fmt_hz(hz: f64) -> String {
    fn trim(v: f64, decimals: usize) -> String {
        let s = format!("{v:.decimals$}");
        let s = s.trim_end_matches('0').trim_end_matches('.');
        s.to_string()
    }
    if hz >= 1e9 {
        format!("{} ГГц", trim(hz / 1e9, 6))
    } else if hz >= 1e6 {
        format!("{} МГц", trim(hz / 1e6, 6))
    } else if hz >= 1e3 {
        format!("{} кГц", trim(hz / 1e3, 3))
    } else {
        format!("{} Гц", trim(hz, 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(component: u16, level: u8, slot: u16, text: &str) -> LogEntry {
        LogEntry {
            seq: 1,
            ts_wall_ms: 0,
            level,
            component,
            slot_id: slot,
            event_code: 0,
            text: text.to_string(),
        }
    }

    #[test]
    fn log_filter_uses_component_bits_not_shifted() {
        let service = entry(1, 2, 0, "Firmware diag");
        let client = entry(3, 2, 0, "Client error");
        let f = LogFilter::new(0, 1 << 3, 0xFFFF, "");
        assert!(!f.matches(&service));
        assert!(f.matches(&client), "компонент 3 должен матчиться битом 3");
        let f = LogFilter::new(0, 1 << 2, 0xFFFF, "");
        assert!(!f.matches(&client), "клиент не должен попадать под бит 2");
    }

    #[test]
    fn log_filter_checks_level_slot_search_and_large_component() {
        let e = entry(3, 2, 1, "Warning: Timeout");
        assert!(LogFilter::new(1, 0, 0xFFFF, "timeout").matches(&e));
        assert!(!LogFilter::new(3, 0, 0xFFFF, "").matches(&e));
        assert!(!LogFilter::new(0, 0, 2, "").matches(&e));
        assert!(!LogFilter::new(0, 0, 0xFFFF, "other").matches(&e));
        let unknown = entry(99, 2, 0, "x");
        assert!(!LogFilter::new(0, 1, 0xFFFF, "").matches(&unknown));
    }
}

#[cfg(test)]
mod access_tests {
    use super::*;

    #[test]
    fn hardware_requires_current_exclusive_lease() {
        let mut slot = SlotView {
            present: true,
            generation: 4,
            ..Default::default()
        };
        assert!(!slot.leased_by_panel(4, None));
        slot.owner_kind = owner_kind::DIAG_LEASE;
        slot.lease_id = 12;
        assert!(slot.leased_by_panel(4, Some(12)));
        assert!(!slot.leased_by_panel(4, Some(11)));
        assert!(!slot.leased_by_panel(3, Some(12)));
        assert!(!slot.profile_readable());
        slot.stream_state = true;
        assert!(!slot.leased_by_panel(4, Some(12)));
    }

    #[test]
    fn profile_changes_follow_service_model_and_stream_checks() {
        let mut slot = SlotView {
            present: true,
            hw_ver: 6,
            ..Default::default()
        };
        assert!(!slot.profile_readable());
        slot.selected = true;
        slot.owner_kind = owner_kind::LEGACY;
        assert!(slot.profile_readable());
        assert!(!slot.profile_writable());
        for model in [1, 255] {
            slot.hw_ver = model;
            slot.stream_state = true;
            assert!(slot.profile_readable());
            assert!(!slot.profile_writable());
            slot.stream_state = false;
            assert!(slot.profile_writable());
        }
    }
}
