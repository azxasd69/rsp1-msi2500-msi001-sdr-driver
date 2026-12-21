//! Доменные структуры и снимки состояния, которыми оперируют backend и UI.

use crate::diag::DeviceParamsView;

/// Редактируемые параметры приёма L2 (зеркало ключевых полей sdrplay_api 3.15).
#[derive(Clone, Debug, PartialEq)]
pub struct DeviceParamsEdit {
    pub rf_hz: f64,
    pub fs_hz: f64,
    pub bw_type: u32,
    pub if_type: u32,
    pub gr_db: i32,
    pub lna_state: u8,
    pub agc_mode: u8,
    pub lo_mode: u8,
    pub decimation: u16,
    pub dc_enable: bool,
    pub iq_enable: bool,
    pub adsb_mode: u32,
    pub ppm: f64,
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
}

impl Default for DeviceParamsEdit {
    fn default() -> Self {
        Self {
            rf_hz: 200_000_000.0,
            fs_hz: 2_000_000.0,
            bw_type: 200,
            if_type: 0,
            gr_db: 50,
            lna_state: 0,
            agc_mode: 2,
            lo_mode: 1,
            decimation: 1,
            dc_enable: true,
            iq_enable: true,
            adsb_mode: 0,
            ppm: 0.0,
            mode: 1,
            fs_sync_update: 0,
            fs_recal: 0,
            sync_sample_num: 0,
            sync_period: 0,
            reset_gain_update: false,
            reset_rf_update: false,
            reset_fs_update: false,
            gain_sync_update: 0,
            rf_sync_update: 0,
            min_gr: 20,
            dc_cal: 3,
            dc_speedup: 0,
            dc_track_time: 1,
            dc_refresh_rate_time: 2048,
            agc_setpoint_dbfs: -60,
            agc_attack_ms: 0,
            agc_decay_ms: 0,
            agc_decay_delay_ms: 0,
            agc_decay_threshold_db: 0,
            agc_sync_update: 0,
            decimation_wide_band: 0,
        }
    }
}

impl DeviceParamsEdit {
    pub fn from_view(p: &DeviceParamsView) -> Self {
        Self {
            rf_hz: p.rf_hz,
            fs_hz: p.fs_hz,
            bw_type: p.bw_type,
            if_type: p.if_type,
            gr_db: p.gain_gr_db,
            lna_state: p.lna_state,
            agc_mode: p.agc_mode,
            lo_mode: p.lo_mode,
            decimation: if p.decimation == 0 { 1 } else { p.decimation },
            dc_enable: p.dc_enable.unwrap_or(true),
            iq_enable: p.iq_enable.unwrap_or(true),
            adsb_mode: p.adsb_mode.unwrap_or(0),
            ppm: p.ppm.unwrap_or(0.0),
            mode: p.mode,
            fs_sync_update: p.fs_sync_update,
            fs_recal: p.fs_recal,
            sync_sample_num: p.sync_sample_num,
            sync_period: p.sync_period,
            reset_gain_update: p.reset_gain_update,
            reset_rf_update: p.reset_rf_update,
            reset_fs_update: p.reset_fs_update,
            gain_sync_update: p.gain_sync_update,
            rf_sync_update: p.rf_sync_update,
            min_gr: p.min_gr,
            dc_cal: p.dc_cal,
            dc_speedup: p.dc_speedup,
            dc_track_time: p.dc_track_time,
            dc_refresh_rate_time: p.dc_refresh_rate_time,
            agc_setpoint_dbfs: p.agc_setpoint_dbfs,
            agc_attack_ms: p.agc_attack_ms,
            agc_decay_ms: p.agc_decay_ms,
            agc_decay_delay_ms: p.agc_decay_delay_ms,
            agc_decay_threshold_db: p.agc_decay_threshold_db,
            agc_sync_update: p.agc_sync_update,
            decimation_wide_band: p.decimation_wide_band,
        }
    }
}

/// Снимок L2-сессии после Init/Update/GetDeviceParams.
#[derive(Clone, Debug, Default)]
pub struct SessionSnapshot {
    pub params: Option<DeviceParamsView>,
    pub initialized: bool,
    pub stream_blocks: u64,
    pub stream_samples: u64,
    pub events: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct ServiceStatus {
    pub state_code: u32,
    pub state: &'static str,
    pub pid: u32,
    pub controls_accepted: u32,
}

#[derive(Clone, Debug)]
pub struct DeviceInfo {
    pub serial: String,
    pub hw_ver: u8,
    pub model: String,
    pub tuner: String,
    pub rsp_duo_mode: i32,
    pub valid: bool,
    pub has_handle: bool,
}

impl DeviceInfo {
    pub fn same_device(&self, other: &DeviceInfo) -> bool {
        self.serial == other.serial && self.hw_ver == other.hw_ver
    }
}

/// Состояние хоста: загрузка CPU и физическая память (без привязки к ОС).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HostState {
    /// Загрузка всех логических процессоров, % (None до второго замера или при ошибке).
    pub cpu_percent: Option<f32>,
    pub logical_cpus: u32,
    pub memory_total_bytes: u64,
    pub memory_available_bytes: u64,
    pub error: Option<String>,
}

impl HostState {
    pub fn memory_used_bytes(&self) -> u64 {
        self.memory_total_bytes
            .saturating_sub(self.memory_available_bytes)
    }

    pub fn memory_used_percent(&self) -> Option<f32> {
        if self.memory_total_bytes == 0 {
            return None;
        }
        Some((self.memory_used_bytes() as f64 * 100.0 / self.memory_total_bytes as f64) as f32)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ServiceControlAccess {
    pub start: bool,
    pub stop: bool,
    pub resume: bool,
}

#[derive(Clone)]
pub struct ServiceSnapshot {
    pub status: Result<ServiceStatus, String>,
    pub control_access: ServiceControlAccess,
    pub image: Option<String>,
    pub image_size: Option<u64>,
    pub log_path: Option<String>,
    pub debug_override: Option<u32>,
    pub notch_path: String,
    pub notch_preview: Option<String>,
    pub log_lines: Vec<String>,
    pub diag_lines: Vec<String>,
    pub log_error: Option<String>,
    pub host: HostState,
}

impl ServiceSnapshot {
    pub fn initial() -> Self {
        Self {
            status: Err("нет данных".to_string()),
            control_access: ServiceControlAccess::default(),
            image: None,
            image_size: None,
            log_path: None,
            debug_override: None,
            notch_path: String::new(),
            notch_preview: None,
            log_lines: Vec::new(),
            diag_lines: Vec::new(),
            log_error: None,
            host: HostState::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::HostState;

    #[test]
    fn host_memory_percent_handles_used_and_empty() {
        let h = HostState {
            memory_total_bytes: 1000,
            memory_available_bytes: 250,
            ..HostState::default()
        };
        assert_eq!(h.memory_used_bytes(), 750);
        assert_eq!(h.memory_used_percent(), Some(75.0));
        assert_eq!(HostState::default().memory_used_percent(), None);
    }
}
