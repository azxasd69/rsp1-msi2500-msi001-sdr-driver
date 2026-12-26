//! Wire-раскладки OpenRSP Diag Protocol 1.1 (зеркало `include/diag_ipc_v2.h`).
//! Все структуры — POD, little-endian; размеры/смещения проверяются тестами.

pub const IPC_MAGIC: u32 = 0x4F52_5332; // "ORS2"
pub const VERSION_MAJOR: u16 = 1;
pub const VERSION_MINOR: u16 = 1;
pub const HEADER_SIZE: usize = 32;
pub const SERVER_MAX_PAYLOAD: u32 = 64 * 1024;
pub const SLOT_NONE: u16 = 0xFFFF;
pub const PIPE_NAME: &str = r"\\.\pipe\OpenRSP.Control.v1";

pub mod msg_type {
    pub const REQUEST: u16 = 1;
    pub const RESPONSE: u16 = 2;
    pub const EVENT: u16 = 3;
}

pub mod opcode {
    pub const HELLO: u16 = 0x0001;
    pub const GET_SERVICE_SNAPSHOT: u16 = 0x0002;
    pub const GET_SLOTS: u16 = 0x0003;
    pub const GET_DEVICE_SNAPSHOT: u16 = 0x0004;
    pub const GET_LOG_RING: u16 = 0x0005;
    pub const SUBSCRIBE: u16 = 0x0006;
    pub const UNSUBSCRIBE: u16 = 0x0007;
    pub const GET_CONFIG_SNAPSHOT: u16 = 0x0008;
    pub const GET_POLICY_INFO: u16 = 0x0009;
    pub const GET_AUDIT_TAIL: u16 = 0x000A;
    pub const GET_NOTCH_CONFIG: u16 = 0x000B;
    pub const SET_LOG_LEVEL: u16 = 0x0010;
    pub const RELOAD_NOTCH_CONFIG: u16 = 0x0011;
    pub const CLEAR_LOG_RING: u16 = 0x0012;
    pub const APPLY_CONFIG: u16 = 0x0013;
    pub const SET_LOG_FILE_PATH: u16 = 0x0014;
    pub const ACQUIRE_EXCLUSIVE_LEASE: u16 = 0x0020;
    pub const RELEASE_EXCLUSIVE_LEASE: u16 = 0x0021;
    pub const FWDIAG_LOG_GET: u16 = 0x0030;
    pub const FWDIAG_LOG_CLEAR: u16 = 0x0031;
    pub const FWDIAG_SELFTEST: u16 = 0x0032;
    pub const FWDIAG_UNLOCK: u16 = 0x0033;
    pub const FWDIAG_LOCK: u16 = 0x0034;
    pub const GET_EXPERIMENTAL: u16 = 0x0035;
    pub const SET_EXPERIMENTAL: u16 = 0x0036;
    pub const WREG: u16 = 0x0040;
    pub const RDREG: u16 = 0x0041;
    pub const BATCH_WREG: u16 = 0x0042;
    pub const SPI_TUNER: u16 = 0x0043;
    pub const EEPROM_READ: u16 = 0x0050;
    pub const EEPROM_WRITE: u16 = 0x0051;
    pub const REBOOT_TO_LOADER: u16 = 0x0052;
}

pub mod status {
    pub const OK: u16 = 0;
    pub const INVALID_REQUEST: u16 = 1;
    pub const PROTOCOL_ERROR: u16 = 2;
    pub const UNSUPPORTED_OPCODE: u16 = 3;
    pub const UNSUPPORTED_VERSION: u16 = 4;
    pub const NOT_FOUND: u16 = 5;
    pub const BUSY: u16 = 6;
    pub const NOT_OWNER: u16 = 7;
    pub const STREAM_ACTIVE: u16 = 8;
    pub const FEATURE_UNSUPPORTED: u16 = 9;
    pub const POLICY_DENIED: u16 = 10;
    pub const ELEVATION_REQUIRED: u16 = 11;
    pub const UNLOCK_REQUIRED: u16 = 12;
    pub const UNLOCK_EXPIRED: u16 = 13;
    pub const TIMEOUT: u16 = 14;
    pub const IO_ERROR: u16 = 15;
    pub const FIRMWARE_ERROR: u16 = 16;
    pub const LIMIT_EXCEEDED: u16 = 17;
    pub const GENERATION_MISMATCH: u16 = 18;
    pub const CANCELLED: u16 = 19;
    pub const INTERNAL_ERROR: u16 = 20;

    pub fn name(st: u16) -> &'static str {
        match st {
            OK => "ok",
            INVALID_REQUEST => "invalid request",
            PROTOCOL_ERROR => "protocol error",
            UNSUPPORTED_OPCODE => "unsupported opcode",
            UNSUPPORTED_VERSION => "unsupported version",
            NOT_FOUND => "not found",
            BUSY => "busy",
            NOT_OWNER => "not owner",
            STREAM_ACTIVE => "stream active",
            FEATURE_UNSUPPORTED => "feature unsupported",
            POLICY_DENIED => "policy denied",
            ELEVATION_REQUIRED => "elevation required",
            UNLOCK_REQUIRED => "unlock required",
            UNLOCK_EXPIRED => "unlock expired",
            TIMEOUT => "timeout",
            IO_ERROR => "io error",
            FIRMWARE_ERROR => "firmware error",
            LIMIT_EXCEEDED => "limit exceeded",
            GENERATION_MISMATCH => "generation mismatch",
            CANCELLED => "cancelled",
            INTERNAL_ERROR => "internal error",
            _ => "unknown error",
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameHeader {
    pub magic: u32,
    pub proto_major: u16,
    pub proto_minor: u16,
    pub msg_type: u16,
    pub flags: u16,
    pub opcode: u16,
    pub status: u16,
    pub request_id: u64,
    pub payload_len: u32,
    pub reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct HelloRequest {
    pub client_name: [u8; 32],
    pub client_version: [u8; 32],
    pub proto_major: u16,
    pub proto_minor: u16,
    pub desired_features: u64,
    pub flags: u32,
    pub reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct WelcomeResponse {
    pub proto_major: u16,
    pub proto_minor: u16,
    pub service_version: [u8; 32],
    pub api_version_bits: u32,
    pub service_caps: u64,
    pub max_payload: u32,
    pub max_inflight: u16,
    pub client_pid: u32,
    pub auth: u32,
    pub policy_level: u8,
    pub reserved: [u8; 3],
    pub flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ServiceSnapshot {
    pub service_state: u8,
    pub reserved: [u8; 3],
    pub pid: u32,
    pub uptime_ms: u64,
    pub api_version_bits: u32,
    pub build_tag: [u8; 32],
    pub config_epoch: u64,
    pub log_seq_first: u64,
    pub log_seq_last: u64,
    pub slot_count: u16,
    pub reserved2: u16,
    pub flags: u32,
    pub caps: u64,
    pub ts_wall_ms: u64,
    pub ts_mono_ns: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ErrorDetail {
    pub os_code: u32,
    pub detail: u32,
    pub message: [u8; 128],
}

pub const MAX_NOTCH_LINES: usize = 1024;
pub const MAX_EEPROM: usize = 64;
pub const MAX_BATCH: usize = 7;
pub const MAX_LOG_RECORDS: usize = 64;
pub const MAX_AUDIT_RECORDS: usize = 32;
pub const LOG_PATH_MAX: usize = 512;

pub mod log_path_flag {
    pub const DEFAULT: u16 = 0x0001;
}

pub mod config_flag {
    pub const DRY_RUN: u32 = 0x0000_0001;
    pub const RESTORE_DEFAULTS: u32 = 0x0000_0002;
}

pub const LOG_LEVEL_KEEP: u8 = 0xFF;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct NotchConfigHeader {
    pub enabled: u8,
    pub reserved: [u8; 3],
    pub bandwidth_hz: f64,
    pub offsets_count: u32,
    pub rf_count: u32,
    pub epoch: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ApplyConfigRequest {
    pub flags: u32,
    pub log_level: u8,
    pub notch_enabled: u8,
    pub reserved: u16,
    pub notch_bandwidth_hz: f64,
    pub offsets_count: u16,
    pub rf_count: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ApplyConfigResponse {
    pub epoch: u64,
    pub applied: u8,
    pub notch_enabled: u8,
    pub log_level: u8,
    pub reserved: u8,
    pub lines: u32,
    pub bandwidth_hz: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SetLogPathRequest {
    pub flags: u16,
    pub reserved: u16,
    pub path_len: u32,
    pub path: [u8; LOG_PATH_MAX],
}

impl Default for SetLogPathRequest {
    fn default() -> Self {
        Self {
            flags: 0,
            reserved: 0,
            path_len: 0,
            path: [0; LOG_PATH_MAX],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SetLogPathResponse {
    pub applied: u16,
    pub reserved: u16,
    pub path_len: u32,
    pub path: [u8; LOG_PATH_MAX],
}

impl Default for SetLogPathResponse {
    fn default() -> Self {
        Self {
            applied: 0,
            reserved: 0,
            path_len: 0,
            path: [0; LOG_PATH_MAX],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ConfigSnapshot {
    pub log_level: u8,
    pub notch_enabled: u8,
    pub reserved: [u8; 2],
    pub flags: u32,
    pub firmware_set: [u8; 64],
    pub firmware_dir: [u8; 256],
    pub own_firmware_dir: [u8; 256],
    pub notch_config_path: [u8; 256],
    pub notch_bandwidth_hz: f64,
    pub notch_offsets: u32,
    pub notch_rf: u32,
    pub notch_epoch: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SlotInfo {
    pub slot_id: u16,
    pub present: u8,
    pub dev_avail: u8,
    pub hw_ver: u8,
    pub tuner_in_use: u8,
    pub rsp_duo_mode: u8,
    pub selected: u8,
    pub owner_kind: u8,
    pub stream_state: u8,
    pub lease_id: u32,
    pub generation: u32,
    pub owner_pid: u32,
    pub flags: u32,
    pub bus: u8,
    pub port: u8,
    pub reserved2: [u8; 2],
    pub serial: [u8; 64],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct DeviceParamsSummary {
    pub valid: u8,
    pub reserved: [u8; 3],
    pub flags: u32,
    pub rf_hz: f64,
    pub fs_hz: f64,
    pub bw_type: u32,
    pub if_type: u32,
    pub gain_gr_db: i32,
    pub lna_state: u8,
    pub agc_mode: u8,
    pub lo_mode: u8,
    pub ext_flags: u8,
    pub decimation: u16,
    pub adsb_mode: u16,
    pub tuner: u32,
    pub ppm: f32,
}

pub const PARAMS_FLAG_EXTENDED: u32 = 0x1;
pub const PARAMS_EXT_DC_ENABLE: u8 = 0x1;
pub const PARAMS_EXT_IQ_ENABLE: u8 = 0x2;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct DeviceStats {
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
    pub fw_diag_valid: u8,
    pub fw_variant: u8,
    pub fw_features: u16,
    pub fw_bcd_device: u16,
    pub reserved: u16,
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
    pub reserved2: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct TransportStats {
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
    pub reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct DspStageTimes {
    pub ns: [u64; 6],
    pub blocks: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FwDiagInfo {
    pub valid: u8,
    pub variant: u8,
    pub proto: u8,
    pub reserved: u8,
    pub features: u16,
    pub batch_addr: u16,
    pub batch_max: u8,
    pub log_entries: u8,
    pub log_total: u8,
    pub reserved2: u8,
    pub bcd_device: u16,
    pub reserved3: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FwDiagStatus {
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
    pub reserved: [u8; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FwDiagStats {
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
    pub reserved: [u8; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FwDiagLogEntry {
    pub kind: u8,
    pub code: u8,
    pub arg: u16,
    pub ticks: u16,
    pub reserved: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FwDiagLog {
    pub head: u8,
    pub count: u8,
    pub reserved: [u8; 2],
    pub entries: [FwDiagLogEntry; 5],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct NotchStatus {
    pub enabled: u8,
    pub reserved: [u8; 7],
    pub bandwidth_hz: f64,
    pub offsets_count: u32,
    pub rf_count: u32,
    pub epoch: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct OverloadStats {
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

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DeviceSnapshot {
    pub slot_id: u16,
    pub hw_ver: u8,
    pub state: u8,
    pub flags: u16,
    pub reserved: u16,
    pub generation: u32,
    pub sections_mask: u32,
    pub lease_id: u32,
    pub unlock_active: u32,
    pub ts_wall_ms: u64,
    pub ts_mono_ns: u64,
    pub serial: [u8; 64],
    pub streaming: u8,
    pub suspended: u8,
    pub alt: u8,
    pub stream_mode: u8,
    pub reserved2: u64,
    pub params: DeviceParamsSummary,
    pub dstats: DeviceStats,
    pub tstats: TransportStats,
    pub dsp_timing: DspStageTimes,
    pub fw_info: FwDiagInfo,
    pub fw_status: FwDiagStatus,
    pub fw_stats: FwDiagStats,
    pub fw_log: FwDiagLog,
    pub notch: NotchStatus,
    pub overload: OverloadStats,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct LogRecord {
    pub seq: u64,
    pub ts_mono_ns: u64,
    pub ts_wall_ms: u64,
    pub level: u8,
    pub component: u16,
    pub slot_id: u16,
    pub event_code: u32,
    pub flags: u16,
    pub text_len: u16,
    pub text: [u8; 256],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct LogRingRequest {
    pub after_seq: u64,
    pub max_records: u16,
    pub min_level: u8,
    pub reserved: u8,
    pub component_mask: u32,
    pub slot_filter: u16,
    pub reserved2: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct LogRingResponse {
    pub next_seq: u64,
    pub first_seq: u64,
    pub last_seq: u64,
    pub dropped: u32,
    pub count: u16,
    pub reserved: u16,
    pub records: [LogRecord; MAX_LOG_RECORDS],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct PolicyInfo {
    pub policy_level: u8,
    pub reserved: [u8; 3],
    pub unlock_ttl_ms: u32,
    pub lease_ttl_ms: u32,
    pub flags: u32,
    pub capabilities: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AuditRecord {
    pub seq: u64,
    pub ts_wall_ms: u64,
    pub client_pid: u32,
    pub opcode: u16,
    pub status: u16,
    pub slot_id: u16,
    pub level: u8,
    pub reserved: u8,
    pub detail: [u8; 128],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct AuditTailRequest {
    pub after_seq: u64,
    pub max_records: u16,
    pub reserved: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AuditTailResponse {
    pub next_seq: u64,
    pub count: u16,
    pub reserved: u16,
    pub records: [AuditRecord; MAX_AUDIT_RECORDS],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SlotRequest {
    pub slot_id: u16,
    pub reserved: u16,
    pub generation: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ExperimentalSetRequest {
    pub slot_id: u16,
    pub reserved: u16,
    pub generation: u32,
    pub config: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ExperimentalGetResponse {
    pub config: u32,
    pub reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct LeaseRequest {
    pub slot_id: u16,
    pub reserved: u16,
    pub generation: u32,
    pub ttl_ms: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct LeaseResponse {
    pub lease_id: u32,
    pub ttl_ms: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ReleaseLeaseRequest {
    pub lease_id: u32,
    pub reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FwDiagSelfTestRequest {
    pub slot_id: u16,
    pub reserved: u16,
    pub generation: u32,
    pub mask: u8,
    pub reserved2: [u8; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FwDiagSelfTestResponse {
    pub pass: u8,
    pub run: u8,
    pub reserved: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FwDiagUnlockResponse {
    pub unlock_id: u32,
    pub ttl_ms: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct FwDiagLockRequest {
    pub unlock_id: u32,
    pub reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct WregRequest {
    pub slot_id: u16,
    pub reserved: u16,
    pub generation: u32,
    pub reg: u8,
    pub sync_flags: u8,
    pub reserved2: u16,
    pub value: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct WregResponse {
    pub old_value: u32,
    pub reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct RdregRequest {
    pub slot_id: u16,
    pub reserved: u16,
    pub generation: u32,
    pub reg: u8,
    pub reserved2: [u8; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct RdregResponse {
    pub value: u32,
    pub reserved: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct BatchWregRequest {
    pub slot_id: u16,
    pub reserved: u16,
    pub generation: u32,
    pub count: u8,
    pub reserved2: [u8; 3],
    pub words: [u32; MAX_BATCH],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct BatchWregResponse {
    pub applied: u8,
    pub error: u8,
    pub reserved: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SpiTunerRequest {
    pub slot_id: u16,
    pub reserved: u16,
    pub generation: u32,
    pub word: u32,
    pub sync_flags: u8,
    pub reserved2: [u8; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct EepromReadRequest {
    pub slot_id: u16,
    pub reserved: u16,
    pub generation: u32,
    pub addr: u16,
    pub len: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EepromReadResponse {
    pub len: u16,
    pub reserved: u16,
    pub data: [u8; MAX_EEPROM],
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EepromWriteRequest {
    pub slot_id: u16,
    pub reserved: u16,
    pub generation: u32,
    pub addr: u16,
    pub len: u16,
    pub confirm: u8,
    pub reserved2: [u8; 3],
    pub data: [u8; MAX_EEPROM],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct RebootRequest {
    pub slot_id: u16,
    pub reserved: u16,
    pub generation: u32,
    pub confirm: u8,
    pub reserved2: [u8; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SetLogLevelRequest {
    pub level: u8,
    pub reserved: u8,
    pub component: u16,
    pub slot_id: u16,
    pub reserved2: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SetLogLevelResponse {
    pub applied_level: u8,
    pub reserved: u8,
    pub slot_id: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ClearLogRequest {
    pub scope: u8,
    pub reserved: u8,
    pub slot_id: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ReloadNotchResponse {
    pub epoch: u64,
    pub bandwidth_hz: f64,
    pub lines: u32,
    pub enabled: u8,
    pub reserved: [u8; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SubscribeRequest {
    pub topics_mask: u32,
    pub slot_filter: u16,
    pub min_level: u8,
    pub reserved: u8,
    pub max_rate_hz: u16,
    pub reserved2: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EventRecord {
    pub seq: u64,
    pub ts_mono_ns: u64,
    pub topic: u16,
    pub severity: u8,
    pub reserved: u8,
    pub slot_id: u16,
    pub reserved2: u16,
    pub generation: u32,
    pub code: u32,
    pub flags: u32,
    pub payload: [u8; 64],
}

pub mod topic {
    pub const SERVICE_STATE: u16 = 0;
    pub const SLOT_STATE: u16 = 1;
    pub const DEVICE_STATE: u16 = 2;
    pub const ALERT: u16 = 3;
    pub const FIRMWARE_STATE: u16 = 4;
    pub const POLICY: u16 = 5;
    pub const LOG_APPEND: u16 = 6;
    pub const COUNT: u16 = 7;
    pub const ALL_MASK: u32 = (1 << COUNT) - 1;
}

pub const EVENT_FLAG_DROPPED: u32 = 1;

pub fn cstr<const N: usize>(buf: &[u8; N]) -> String {
    cstr_len(buf, N)
}

/// Строка из фиксированного буфера с учётом явной длины из wire-структуры.
/// Обрезает по NUL или по `len`, не читая хвостовой мусор за границей строки.
pub fn cstr_len<const N: usize>(buf: &[u8; N], len: usize) -> String {
    let limit = len.min(N);
    let end = buf[..limit].iter().position(|&b| b == 0).unwrap_or(limit);
    String::from_utf8_lossy(&buf[..end]).into_owned()
}

pub fn to_bytes<T>(value: &T) -> Vec<u8> {
    let n = std::mem::size_of::<T>();
    let mut out = vec![0u8; n];
    unsafe {
        std::ptr::copy_nonoverlapping(value as *const T as *const u8, out.as_mut_ptr(), n);
    }
    out
}

pub fn from_bytes<T: Copy>(bytes: &[u8]) -> Option<T> {
    if bytes.len() != std::mem::size_of::<T>() {
        return None;
    }
    let mut value: T = unsafe { std::mem::zeroed() };
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), &mut value as *mut T as *mut u8, bytes.len());
    }
    Some(value)
}

/// v1.0 ends immediately before overload. Never treat a truncated
/// extension or an unknown layout as a valid snapshot.
pub fn decode_device_snapshot(bytes: &[u8]) -> Option<DeviceSnapshot> {
    const PREFIX: usize = std::mem::offset_of!(DeviceSnapshot, overload);
    if bytes.len() == PREFIX {
        let mut full = [0u8; std::mem::size_of::<DeviceSnapshot>()];
        full[..PREFIX].copy_from_slice(bytes);
        let mut snapshot = from_bytes::<DeviceSnapshot>(&full)?;
        snapshot.sections_mask &= !panel_domain::diag::section::OVERLOAD;
        return Some(snapshot);
    }
    from_bytes(bytes)
}

pub fn encode_frame(
    msg_type: u16,
    opcode: u16,
    request_id: u64,
    payload: &[u8],
) -> Result<Vec<u8>, String> {
    if payload.len() > SERVER_MAX_PAYLOAD as usize {
        return Err(format!("payload {} bytes exceeds limit", payload.len()));
    }
    let hdr = FrameHeader {
        magic: IPC_MAGIC,
        proto_major: VERSION_MAJOR,
        proto_minor: VERSION_MINOR,
        msg_type,
        flags: 0,
        opcode,
        status: 0,
        request_id,
        payload_len: payload.len() as u32,
        reserved: 0,
    };
    let mut out = Vec::with_capacity(HEADER_SIZE + payload.len());
    out.extend_from_slice(&to_bytes(&hdr));
    out.extend_from_slice(payload);
    Ok(out)
}

pub fn decode_frame(bytes: &[u8]) -> Result<(FrameHeader, &[u8]), String> {
    if bytes.len() < HEADER_SIZE {
        return Err(format!("short frame: {} bytes", bytes.len()));
    }
    let hdr: FrameHeader =
        from_bytes(&bytes[..HEADER_SIZE]).ok_or_else(|| "bad header size".to_string())?;
    if hdr.magic != IPC_MAGIC {
        return Err(format!("bad magic 0x{:08x}", hdr.magic));
    }
    if hdr.payload_len as usize > SERVER_MAX_PAYLOAD as usize {
        return Err(format!("payload_len {} exceeds limit", hdr.payload_len));
    }
    if bytes.len() != HEADER_SIZE + hdr.payload_len as usize {
        return Err(format!(
            "frame length mismatch: {} != {}+{}",
            bytes.len(),
            HEADER_SIZE,
            hdr.payload_len
        ));
    }
    Ok((hdr, &bytes[HEADER_SIZE..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_compatibility() {
        use panel_domain::diag::section;
        let mut bytes = vec![0u8; 792];
        bytes[8..12].copy_from_slice(&123u32.to_le_bytes());
        bytes[12..16].copy_from_slice(&(section::NOTCH | section::OVERLOAD).to_le_bytes());
        bytes[712 + 64..712 + 72].copy_from_slice(&987u64.to_le_bytes());
        let legacy = decode_device_snapshot(&bytes[..712]).unwrap();
        assert_eq!(legacy.generation, 123);
        assert_eq!(legacy.sections_mask, section::NOTCH);
        assert_eq!(legacy.overload.blocks, 0);
        let extended = decode_device_snapshot(&bytes).unwrap();
        assert_eq!(extended.sections_mask, section::NOTCH | section::OVERLOAD);
        assert_eq!(extended.overload.blocks, 987);
        for size in [0, 711, 713, 791, 793] {
            assert!(decode_device_snapshot(&vec![0; size]).is_none());
        }
    }

    use std::mem::{offset_of, size_of};

    #[test]
    fn wire_layout_matches_cpp_header() {
        assert_eq!(size_of::<FrameHeader>(), 32);
        assert_eq!(offset_of!(FrameHeader, request_id), 16);
        assert_eq!(offset_of!(FrameHeader, payload_len), 24);

        assert_eq!(size_of::<HelloRequest>(), 88);
        assert_eq!(offset_of!(HelloRequest, proto_major), 64);

        assert_eq!(size_of::<WelcomeResponse>(), 72);
        assert!(size_of::<WelcomeResponse>() <= 96);
        assert_eq!(offset_of!(WelcomeResponse, service_caps), 40);
        assert_eq!(offset_of!(WelcomeResponse, max_payload), 48);
        assert_eq!(offset_of!(WelcomeResponse, client_pid), 56);
        assert_eq!(offset_of!(WelcomeResponse, auth), 60);
        assert_eq!(offset_of!(WelcomeResponse, policy_level), 64);
        assert_eq!(offset_of!(WelcomeResponse, flags), 68);

        assert_eq!(size_of::<ServiceSnapshot>(), 112);
        assert_eq!(offset_of!(ServiceSnapshot, pid), 4);
        assert_eq!(offset_of!(ServiceSnapshot, uptime_ms), 8);
        assert_eq!(offset_of!(ServiceSnapshot, build_tag), 20);
        assert_eq!(offset_of!(ServiceSnapshot, slot_count), 80);
        assert_eq!(offset_of!(ServiceSnapshot, caps), 88);
        assert_eq!(offset_of!(ServiceSnapshot, ts_wall_ms), 96);

        assert_eq!(size_of::<ErrorDetail>(), 136);
        assert_eq!(offset_of!(ErrorDetail, message), 8);

        assert_eq!(size_of::<NotchConfigHeader>(), 32);
        assert_eq!(offset_of!(NotchConfigHeader, epoch), 24);
        assert_eq!(size_of::<ApplyConfigRequest>(), 24);
        assert_eq!(offset_of!(ApplyConfigRequest, notch_bandwidth_hz), 8);
        assert_eq!(offset_of!(ApplyConfigRequest, offsets_count), 16);
        assert_eq!(size_of::<ApplyConfigResponse>(), 24);
        assert_eq!(offset_of!(ApplyConfigResponse, bandwidth_hz), 16);
        assert_eq!(size_of::<ConfigSnapshot>(), 864);
        assert_eq!(offset_of!(ConfigSnapshot, notch_config_path), 584);
        assert_eq!(offset_of!(ConfigSnapshot, notch_bandwidth_hz), 840);
        assert_eq!(offset_of!(ConfigSnapshot, notch_epoch), 856);
        assert_eq!(size_of::<SlotInfo>(), 96);
        assert_eq!(offset_of!(SlotInfo, lease_id), 12);
        assert_eq!(offset_of!(SlotInfo, generation), 16);
        assert_eq!(offset_of!(SlotInfo, owner_pid), 20);
        assert_eq!(offset_of!(SlotInfo, serial), 32);
        assert_eq!(size_of::<DeviceParamsSummary>(), 56);
        assert_eq!(size_of::<DeviceStats>(), 152);
        assert_eq!(size_of::<TransportStats>(), 184);
        assert_eq!(size_of::<DspStageTimes>(), 56);
        assert_eq!(size_of::<FwDiagInfo>(), 16);
        assert_eq!(size_of::<FwDiagStatus>(), 20);
        assert_eq!(size_of::<FwDiagStats>(), 28);
        assert_eq!(size_of::<FwDiagLogEntry>(), 8);
        assert_eq!(size_of::<FwDiagLog>(), 44);
        assert_eq!(size_of::<NotchStatus>(), 32);
        assert_eq!(size_of::<OverloadStats>(), 80);
        assert_eq!(offset_of!(OverloadStats, flags), 4);
        assert_eq!(offset_of!(OverloadStats, rms_dbfs_x10), 8);
        assert_eq!(offset_of!(OverloadStats, transitions), 28);
        assert_eq!(offset_of!(OverloadStats, clip_samples), 32);
        assert_eq!(offset_of!(OverloadStats, last_change_ms), 72);
        assert_eq!(size_of::<DeviceSnapshot>(), 792);
        assert_eq!(offset_of!(DeviceSnapshot, params), 120);
        assert_eq!(offset_of!(DeviceSnapshot, dstats), 176);
        assert_eq!(offset_of!(DeviceSnapshot, tstats), 328);
        assert_eq!(offset_of!(DeviceSnapshot, dsp_timing), 512);
        assert_eq!(offset_of!(DeviceSnapshot, fw_info), 568);
        assert_eq!(offset_of!(DeviceSnapshot, fw_status), 584);
        assert_eq!(offset_of!(DeviceSnapshot, fw_stats), 604);
        assert_eq!(offset_of!(DeviceSnapshot, fw_log), 632);
        assert_eq!(offset_of!(DeviceSnapshot, notch), 680);
        assert_eq!(offset_of!(DeviceSnapshot, overload), 712);
        assert_eq!(size_of::<LogRecord>(), 296);
        assert_eq!(offset_of!(LogRecord, text), 40);
        assert_eq!(size_of::<LogRingRequest>(), 24);
        assert_eq!(size_of::<LogRingResponse>(), 18976);
        assert_eq!(size_of::<PolicyInfo>(), 24);
        assert_eq!(size_of::<AuditRecord>(), 160);
        assert_eq!(size_of::<AuditTailRequest>(), 16);
        assert_eq!(size_of::<AuditTailResponse>(), 5136);
        assert_eq!(size_of::<SlotRequest>(), 8);
        assert_eq!(size_of::<ExperimentalSetRequest>(), 12);
        assert_eq!(size_of::<ExperimentalGetResponse>(), 8);
        assert_eq!(size_of::<LeaseRequest>(), 12);
        assert_eq!(size_of::<LeaseResponse>(), 8);
        assert_eq!(size_of::<ReleaseLeaseRequest>(), 8);
        assert_eq!(size_of::<FwDiagSelfTestRequest>(), 12);
        assert_eq!(size_of::<FwDiagSelfTestResponse>(), 4);
        assert_eq!(size_of::<FwDiagUnlockResponse>(), 8);
        assert_eq!(size_of::<FwDiagLockRequest>(), 8);
        assert_eq!(size_of::<WregRequest>(), 16);
        assert_eq!(size_of::<WregResponse>(), 8);
        assert_eq!(size_of::<RdregRequest>(), 12);
        assert_eq!(size_of::<RdregResponse>(), 8);
        assert_eq!(size_of::<BatchWregRequest>(), 40);
        assert_eq!(size_of::<BatchWregResponse>(), 4);
        assert_eq!(size_of::<SpiTunerRequest>(), 16);
        assert_eq!(size_of::<EepromReadRequest>(), 12);
        assert_eq!(size_of::<EepromReadResponse>(), 68);
        assert_eq!(size_of::<EepromWriteRequest>(), 80);
        assert_eq!(size_of::<RebootRequest>(), 12);
        assert_eq!(size_of::<SetLogLevelRequest>(), 8);
        assert_eq!(size_of::<SetLogLevelResponse>(), 4);
        assert_eq!(size_of::<ClearLogRequest>(), 4);
        assert_eq!(size_of::<ReloadNotchResponse>(), 24);
        assert_eq!(size_of::<SubscribeRequest>(), 12);
        assert_eq!(size_of::<EventRecord>(), 104);
        assert_eq!(offset_of!(EventRecord, payload), 36);
    }

    #[test]
    fn frame_roundtrip_and_validation() {
        let frame = encode_frame(msg_type::REQUEST, opcode::HELLO, 7, b"abc").unwrap();
        let (hdr, payload) = decode_frame(&frame).unwrap();
        assert_eq!(hdr.magic, IPC_MAGIC);
        assert_eq!(hdr.msg_type, msg_type::REQUEST);
        assert_eq!(hdr.opcode, opcode::HELLO);
        assert_eq!(hdr.request_id, 7);
        assert_eq!(payload, b"abc");
        assert!(decode_frame(&frame[..10]).is_err());
        let mut bad = frame.clone();
        bad[0] ^= 0xff;
        assert!(decode_frame(&bad).is_err());
    }
}
