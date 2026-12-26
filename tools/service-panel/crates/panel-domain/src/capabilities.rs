//! Матрица возможностей и режимы совместимости GUI.
//!
//! Режим работы определяется не строкой версии, а фактическими capability-битами:
//! `service_caps`/`policy_level` из Welcome v2 и `fw_features` из FwDiag Info.
//! Отсутствие v2 (оригинальная служба) — штатный режим `Compatibility`.

/// Бит `diag_auth_bit`.
pub mod auth_bit {
    pub const AUTHENTICATED: u32 = 1;
    pub const ELEVATED: u32 = 2;
    pub const INTERACTIVE: u32 = 4;
}

/// Биты `service_caps` (см. `include/diag_ipc_v2.h`).
pub mod service_cap {
    pub const SERVICE_V2: u32 = 0;
    pub const SERVICE_SNAPSHOTS: u32 = 1;
    pub const SLOT_TABLE: u32 = 2;
    pub const DEVICE_STATS: u32 = 3;
    pub const TRANSPORT_STATS: u32 = 4;
    pub const DSP_STAGE_TIMING: u32 = 5;
    pub const FWDIAG_BASIC: u32 = 6;
    pub const FWDIAG_LOG: u32 = 7;
    pub const FWDIAG_SELFTEST: u32 = 8;
    pub const FWDIAG_BATCH: u32 = 9;
    pub const FWDIAG_EEPROM_WRITE: u32 = 10;
    pub const RAW_REGISTERS: u32 = 11;
    pub const NOTCH_STATUS: u32 = 12;
    pub const NOTCH_RELOAD: u32 = 13;
    pub const LOG_RING: u32 = 14;
    pub const EVENTS: u32 = 15;
    pub const CONFIG_SNAPSHOT: u32 = 16;
    pub const PRIVILEGED_POLICY: u32 = 17;
    pub const EXCLUSIVE_LEASE: u32 = 18;
    pub const AUDIT_TAIL: u32 = 19;
    pub const EXTENDED_EXPERIMENTAL: u32 = 20;
    pub const CONFIG_APPLY: u32 = 21;
    pub const LOG_FILE_PATH: u32 = 22;
    pub const EXTENDED_FS_OVER12: u32 = 23;
    pub const OVERLOAD_DIAG: u32 = 24;
}

/// Биты `fw_features` из FwDiag Info.
pub mod fw_feature {
    pub const TIMEOUTS: u16 = 1 << 0;
    pub const INFO: u16 = 1 << 1;
    pub const STATS: u16 = 1 << 2;
    pub const LOG: u16 = 1 << 3;
    pub const SELFTEST: u16 = 1 << 4;
    pub const BATCH: u16 = 1 << 5;
    pub const EEPROM_WRITE: u16 = 1 << 6;
    pub const DEV: u16 = 1 << 7;
    pub const PROFILE: u16 = 1 << 8;
}

/// Режим связи GUI со службой.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ServiceMode {
    /// Первичная проверка v2 ещё не завершена.
    #[default]
    Connecting,
    /// Оригинальная служба или служба без v2: SCM + реестр + файловый лог + L2 API.
    Compatibility,
    /// v2 handshake успешен; доступность функций — по capability-матрице.
    Enhanced,
    /// v2 был доступен, связь потеряна; выполняется переподключение.
    Reconnecting,
    /// v2 ответил, но несовместим (например, другой proto_major) или handshake отклонён.
    Degraded,
}

impl ServiceMode {
    pub fn is_enhanced(self) -> bool {
        matches!(self, Self::Enhanced)
    }
}

/// Владелец слота устройства.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Ownership {
    #[default]
    None,
    Legacy,
    DiagLease,
}

impl Ownership {
    pub fn from_wire(owner_kind: u8) -> Self {
        match owner_kind {
            1 => Self::Legacy,
            2 => Self::DiagLease,
            _ => Self::None,
        }
    }
}

/// Capability-биты, полученные от службы в Welcome.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ServiceCaps(pub u64);

impl ServiceCaps {
    const HIGHEST_KNOWN: u32 = service_cap::OVERLOAD_DIAG;

    pub fn has(self, bit: u32) -> bool {
        bit <= Self::HIGHEST_KNOWN && (self.0 & (1u64 << bit)) != 0
    }

    pub fn raw(self) -> u64 {
        self.0
    }

    /// Количество известных (поддерживаемых этим GUI) capability-битов.
    pub fn known_count(self) -> u32 {
        (0..=Self::HIGHEST_KNOWN).filter(|&b| self.has(b)).count() as u32
    }
}

/// Feature-биты прошивки из FwDiag Info.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FirmwareFeatures(pub u16);

impl FirmwareFeatures {
    const KNOWN_MASK: u16 = (1 << 9) - 1;

    pub fn has(self, feature: u16) -> bool {
        feature != 0 && (feature & !Self::KNOWN_MASK) == 0 && (self.0 & feature) == feature
    }

    pub fn raw(self) -> u16 {
        self.0
    }
}

/// Привилегии клиента и доступность возможностей для текущего состояния.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapabilityMatrix {
    pub enhanced: bool,
    pub service_caps: ServiceCaps,
    pub firmware_features: FirmwareFeatures,
    /// `false`: FwDiag probe недоступен (оригинальная прошивка / probe не прошёл).
    pub firmware_known: bool,
    pub policy_level: u8,
    pub auth_bits: u32,
    pub owner: Ownership,
}

impl Default for CapabilityMatrix {
    fn default() -> Self {
        Self {
            enhanced: false,
            service_caps: ServiceCaps(0),
            firmware_features: FirmwareFeatures(0),
            firmware_known: false,
            policy_level: 0,
            auth_bits: 0,
            owner: Ownership::None,
        }
    }
}

impl CapabilityMatrix {
    pub fn compatibility() -> Self {
        Self::default()
    }

    pub fn from_welcome(service_caps: u64, policy_level: u8, auth_bits: u32) -> Self {
        let caps = ServiceCaps(service_caps);
        Self {
            enhanced: caps.has(service_cap::SERVICE_V2),
            service_caps: caps,
            firmware_features: FirmwareFeatures(0),
            firmware_known: false,
            policy_level,
            auth_bits,
            owner: Ownership::None,
        }
    }

    pub fn with_firmware(mut self, features: u16) -> Self {
        self.firmware_features = FirmwareFeatures(features);
        self.firmware_known = true;
        self
    }

    pub fn with_owner(mut self, owner: Ownership) -> Self {
        self.owner = owner;
        self
    }

    pub fn is_elevated(&self) -> bool {
        (self.auth_bits & auth_bit::ELEVATED) != 0
    }

    pub fn service_supported(&self, bit: u32) -> bool {
        self.enhanced && self.service_caps.has(bit)
    }

    pub fn firmware_supported(&self, feature: u16) -> bool {
        self.enhanced && self.firmware_known && self.firmware_features.has(feature)
    }

    pub fn l1_allowed(&self) -> bool {
        self.enhanced && self.policy_level >= 1 && self.is_elevated()
    }

    /// Право на L3-операции (служба дополнительно требует lease/unlock).
    /// Изменения требуют повышенного токена, включая при подключении к старой службе.
    pub fn l3_allowed(&self) -> bool {
        self.enhanced && self.policy_level >= 3 && self.is_elevated()
    }

    /// Можно ли запрашивать lease диагностики.
    pub fn lease_allowed(&self) -> bool {
        self.l3_allowed() && self.service_supported(service_cap::EXCLUSIVE_LEASE)
    }

    pub fn device_snapshot_available(&self) -> bool {
        self.enhanced && self.owner != Ownership::None
    }

    pub fn service_snapshots(&self) -> bool {
        self.service_supported(service_cap::SERVICE_SNAPSHOTS)
    }

    pub fn slot_table(&self) -> bool {
        self.service_supported(service_cap::SLOT_TABLE)
    }

    pub fn log_ring(&self) -> bool {
        self.service_supported(service_cap::LOG_RING)
    }

    pub fn events(&self) -> bool {
        self.service_supported(service_cap::EVENTS)
    }

    pub fn notch_reload(&self) -> bool {
        self.service_supported(service_cap::NOTCH_RELOAD)
    }

    pub fn config_snapshot(&self) -> bool {
        self.enhanced && self.service_supported(service_cap::CONFIG_SNAPSHOT)
    }

    /// Полное редактирование конфигурации: L1 и capability `config_apply`.
    pub fn config_apply(&self) -> bool {
        self.l1_allowed() && self.service_supported(service_cap::CONFIG_APPLY)
    }

    /// Автонастройка файлового лога службы: L1 и capability `log_file_path`.
    pub fn log_file_path(&self) -> bool {
        self.l1_allowed() && self.service_supported(service_cap::LOG_FILE_PATH)
    }

    /// L3 experimental profile (RSP1/RSP1A, stream stopped).
    pub fn extended_experimental(&self) -> bool {
        self.l3_allowed() && self.service_supported(service_cap::EXTENDED_EXPERIMENTAL)
    }

    pub fn fwdiag_basic(&self) -> bool {
        self.service_supported(service_cap::FWDIAG_BASIC) && self.firmware_known
    }

    pub fn fwdiag_log(&self) -> bool {
        self.fwdiag_basic()
            && self.service_supported(service_cap::FWDIAG_LOG)
            && self.firmware_supported(fw_feature::LOG)
    }

    pub fn fwdiag_selftest(&self) -> bool {
        self.fwdiag_basic()
            && self.service_supported(service_cap::FWDIAG_SELFTEST)
            && self.firmware_supported(fw_feature::SELFTEST)
    }

    pub fn fwdiag_batch(&self) -> bool {
        self.service_supported(service_cap::FWDIAG_BATCH)
            && self.firmware_supported(fw_feature::BATCH)
    }

    pub fn fwdiag_eeprom_write(&self) -> bool {
        self.service_supported(service_cap::FWDIAG_EEPROM_WRITE)
            && self.firmware_supported(fw_feature::EEPROM_WRITE)
    }

    pub fn raw_registers(&self) -> bool {
        self.service_supported(service_cap::RAW_REGISTERS)
    }

    /// Диагностика перегрузки (Diag IPC v2, секция OVERLOAD и capability bit 24).
    pub fn overload_diag(&self) -> bool {
        self.service_supported(service_cap::OVERLOAD_DIAG)
    }
}

/// Снимок состояния диагностического канала для UI/домена.
#[derive(Clone, Debug)]
pub struct ConnectionSnapshot {
    pub mode: ServiceMode,
    pub reason: Option<String>,
    pub service_version: String,
    pub api_version: f32,
    pub service_pid: Option<u32>,
    pub uptime_ms: Option<u64>,
    pub build_tag: String,
    pub slot_count: Option<u16>,
    pub max_payload: u32,
    pub max_inflight: u16,
    pub capabilities: CapabilityMatrix,
}

impl Default for ConnectionSnapshot {
    fn default() -> Self {
        Self::compatibility("ожидание подключения")
    }
}

impl ConnectionSnapshot {
    pub fn compatibility(reason: impl Into<String>) -> Self {
        Self {
            mode: ServiceMode::Compatibility,
            reason: Some(reason.into()),
            service_version: String::new(),
            api_version: 0.0,
            service_pid: None,
            uptime_ms: None,
            build_tag: String::new(),
            slot_count: None,
            max_payload: 0,
            max_inflight: 0,
            capabilities: CapabilityMatrix::compatibility(),
        }
    }

    pub fn degraded(reason: impl Into<String>) -> Self {
        let mut s = Self::compatibility(reason);
        s.mode = ServiceMode::Degraded;
        s
    }

    pub fn reconnecting(reason: impl Into<String>) -> Self {
        let mut s = Self::compatibility(reason);
        s.mode = ServiceMode::Reconnecting;
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full_caps() -> u64 {
        (1u64 << 25) - 1
    }

    #[test]
    fn config_apply_requires_l1_and_capability() {
        let user = CapabilityMatrix::from_welcome(full_caps(), 0, auth_bit::AUTHENTICATED);
        assert!(user.config_snapshot());
        assert!(!user.config_apply());
        let admin = CapabilityMatrix::from_welcome(
            full_caps(),
            3,
            auth_bit::AUTHENTICATED | auth_bit::ELEVATED,
        );
        assert!(admin.config_apply());
        let no_cap = CapabilityMatrix::from_welcome(1u64 << 0, 1, auth_bit::AUTHENTICATED);
        assert!(no_cap.enhanced);
        assert!(!no_cap.config_apply());
        assert!(!no_cap.config_snapshot());
        let denied = CapabilityMatrix::from_welcome(full_caps(), 0, 0);
        assert!(!denied.config_apply());
    }

    #[test]
    fn compatibility_mode_never_enables_v2_features() {
        let m = CapabilityMatrix::compatibility();
        assert!(!m.enhanced);
        assert!(!m.l1_allowed());
        assert!(!m.l3_allowed());
        assert!(!m.service_snapshots());
        assert!(!m.device_snapshot_available());
        assert!(!m.fwdiag_basic());
        assert_eq!(m.service_caps.known_count(), 0);
    }

    #[test]
    fn welcome_caps_and_policy_gate_l1_l3() {
        let user = CapabilityMatrix::from_welcome(full_caps(), 1, auth_bit::AUTHENTICATED);
        assert!(user.enhanced);
        assert!(!user.is_elevated());
        assert!(!user.l1_allowed());
        assert!(!user.l3_allowed());
        assert!(!user.lease_allowed());

        // An older service may advertise L3 for an ordinary user; the panel still requires elevation.
        let local = CapabilityMatrix::from_welcome(full_caps(), 3, auth_bit::AUTHENTICATED);
        assert!(!local.l3_allowed());
        assert!(!local.lease_allowed());

        let admin = CapabilityMatrix::from_welcome(
            full_caps(),
            3,
            auth_bit::AUTHENTICATED | auth_bit::ELEVATED,
        );
        assert!(admin.l3_allowed());
        assert!(admin.lease_allowed());
        assert!(!admin.fwdiag_basic(), "firmware ещё не определена");
    }

    #[test]
    fn diag1_eew1_and_diag2_firmware_features() {
        let base = CapabilityMatrix::from_welcome(full_caps(), 3, auth_bit::ELEVATED);
        let eew1 = base.clone().with_firmware(0x0047);
        assert!(eew1.fwdiag_basic());
        assert!(eew1.fwdiag_eeprom_write());
        assert!(!eew1.fwdiag_log());
        assert!(!eew1.fwdiag_selftest());
        assert!(!eew1.fwdiag_batch());

        let diag2 = base.with_firmware(0x007F);
        assert!(diag2.fwdiag_log());
        assert!(diag2.fwdiag_selftest());
        assert!(diag2.fwdiag_batch());
        assert!(diag2.fwdiag_eeprom_write());
    }

    #[test]
    fn original_firmware_without_probe_is_unknown_not_broken() {
        let m = CapabilityMatrix::from_welcome(full_caps(), 1, auth_bit::AUTHENTICATED);
        assert!(m.enhanced, "v2-служба остаётся Enhanced");
        assert!(!m.firmware_known);
        assert!(!m.fwdiag_basic());
        assert!(m.raw_registers());
    }

    #[test]
    fn overload_diag_requires_capability_bit_24() {
        let v2 = 1u64 << service_cap::SERVICE_V2;
        let with = CapabilityMatrix::from_welcome(v2 | (1u64 << service_cap::OVERLOAD_DIAG), 1, 0);
        assert!(with.overload_diag());
        let without = CapabilityMatrix::from_welcome(v2 | ((1u64 << 24) - 1), 1, 0);
        assert!(!without.overload_diag());
    }

    #[test]
    fn unknown_service_and_firmware_bits_are_ignored() {
        let m = CapabilityMatrix::from_welcome(1u64 << 63 | full_caps(), 1, 1)
            .with_firmware(0x8000 | 0x0007);
        assert!(m.service_snapshots());
        assert!(m.fwdiag_basic());
        assert!(!m.fwdiag_log());
        assert!(!m.service_supported(63));
        assert!(!m.firmware_supported(0x8000));
    }

    #[test]
    fn ownership_gates_device_snapshot() {
        let m = CapabilityMatrix::from_welcome(full_caps(), 3, auth_bit::ELEVATED);
        assert!(!m
            .clone()
            .with_owner(Ownership::None)
            .device_snapshot_available());
        assert!(m
            .clone()
            .with_owner(Ownership::Legacy)
            .device_snapshot_available());
        assert!(m
            .with_owner(Ownership::DiagLease)
            .device_snapshot_available());
    }
}
