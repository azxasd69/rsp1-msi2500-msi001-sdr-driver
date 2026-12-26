//! Динамическая загрузка клиентской API 3.15 (sdrplay_api.dll) без линковки.
//! Раскладка DeviceT соответствует installed/include/sdrplay_api.h (Windows x86/x64, 96 байт).

use std::collections::VecDeque;
use std::ffi::{c_char, c_void, CStr, CString, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use windows_sys::Win32::Foundation::{CloseHandle, FreeLibrary, HMODULE};
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::UI::Shell::{
    FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX64, SHGetKnownFolderPath,
};

use crate::DeviceBackend;
use panel_domain::diag::DeviceParamsView;
use panel_domain::domain::{DeviceInfo, DeviceParamsEdit, SessionSnapshot};

pub const MAX_DEVICES: usize = 16;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DeviceT {
    pub ser_no: [c_char; 64],
    pub hw_ver: u8,
    pub tuner: i32,
    pub rsp_duo_mode: i32,
    pub valid: u8,
    pub rsp_duo_sample_freq: f64,
    pub dev: *mut c_void,
}

const _: () = {
    assert!(std::mem::size_of::<DeviceT>() == 96);
    assert!(std::mem::offset_of!(DeviceT, hw_ver) == 64);
    assert!(std::mem::offset_of!(DeviceT, tuner) == 68);
    assert!(std::mem::offset_of!(DeviceT, rsp_duo_mode) == 72);
    assert!(std::mem::offset_of!(DeviceT, valid) == 76);
    assert!(std::mem::offset_of!(DeviceT, rsp_duo_sample_freq) == 80);
    assert!(std::mem::offset_of!(DeviceT, dev) == 88);
};

impl DeviceT {
    pub fn serial(&self) -> String {
        let bytes: Vec<u8> = self
            .ser_no
            .iter()
            .take_while(|&&c| c != 0)
            .map(|&c| c as u8)
            .collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    pub fn model(&self) -> &'static str {
        model_name(self.hw_ver)
    }

    pub fn tuner_name(&self) -> &'static str {
        match self.tuner {
            1 => "A",
            2 => "B",
            3 => "A+B",
            0 => "—",
            _ => "?",
        }
    }
}

pub fn model_name(hw_ver: u8) -> &'static str {
    match hw_ver {
        1 => "RSP1",
        2 => "RSP2",
        3 => "RSPduo",
        4 => "RSPdx",
        6 => "RSP1B",
        7 => "RSPdx R2",
        255 => "RSP1A",
        _ => "неизвестно",
    }
}

type FnOpen = unsafe extern "C" fn() -> i32;
type FnClose = unsafe extern "C" fn() -> i32;
type FnApiVersion = unsafe extern "C" fn(*mut f32) -> i32;
type FnGetDevices = unsafe extern "C" fn(*mut DeviceT, *mut u32, u32) -> i32;
type FnSelectDevice = unsafe extern "C" fn(*mut DeviceT) -> i32;
type FnReleaseDevice = unsafe extern "C" fn(*mut DeviceT) -> i32;
type FnGetErrorString = unsafe extern "C" fn(i32) -> *const c_char;
type FnDebugEnable = unsafe extern "C" fn(*mut c_void, i32) -> i32;
type FnGetDeviceParams = unsafe extern "C" fn(*mut c_void, *mut *mut DeviceParamsT) -> i32;
type FnInit = unsafe extern "C" fn(*mut c_void, *mut CallbackFnsT, *mut c_void) -> i32;
type FnUninit = unsafe extern "C" fn(*mut c_void) -> i32;
type FnUpdate = unsafe extern "C" fn(*mut c_void, i32, i32, i32) -> i32;

/// sdrplay_api_DeviceParamsT: три указателя на структуры параметров.
#[repr(C)]
pub struct DeviceParamsT {
    pub dev_params: *mut c_void,
    pub rx_channel_a: *mut c_void,
    pub rx_channel_b: *mut c_void,
}

const _: () =
    assert!(std::mem::size_of::<DeviceParamsT>() == 3 * std::mem::size_of::<*mut c_void>());

type StreamCb = unsafe extern "C" fn(*mut i16, *mut i16, *mut c_void, u32, u32, *mut c_void);
type EventCb = unsafe extern "C" fn(i32, i32, *mut c_void, *mut c_void);

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CallbackFnsT {
    pub stream_a: Option<StreamCb>,
    pub stream_b: Option<StreamCb>,
    pub event: Option<EventCb>,
}

const _: () =
    assert!(std::mem::size_of::<CallbackFnsT>() == 3 * std::mem::size_of::<*mut c_void>());

/// Смещения полей sdrplay_api 3.15 (проверены пробой C++ по installed/include).
const OFF_DEV_PPM: usize = 0;
const OFF_DEV_FS: usize = 8;
const OFF_DEV_FS_SYNC: usize = OFF_DEV_FS + 8;
const OFF_DEV_FS_RECAL: usize = OFF_DEV_FS + 9;
const OFF_DEV_SYNC: usize = 24;
const OFF_DEV_RESET_FLAGS: usize = 32;
const OFF_DEV_MODE: usize = 36;
const OFF_DEV_SAMPLES_PER_PKT: usize = 40;
const OFF_RX_TUNER: usize = 0;
const OFF_RX_CTRL: usize = 72;
const OFF_RX_A_BIAS_T: usize = 104;
const OFF_TUNER_BW: usize = 0;
const OFF_TUNER_IF: usize = 4;
const OFF_TUNER_LO: usize = 8;
const OFF_TUNER_GR: usize = 12;
const OFF_TUNER_LNA: usize = 16;
const OFF_TUNER_LNA_SYNC: usize = 17;
const OFF_TUNER_MIN_GR: usize = 20;
const OFF_TUNER_GAIN_VALS: usize = 24;
const OFF_TUNER_RF: usize = 40;
const OFF_TUNER_RF_SYNC: usize = 48;
const OFF_TUNER_DC: usize = 56;
const OFF_CTRL_DC: usize = 0;
const OFF_CTRL_DECIM: usize = 2;
const OFF_CTRL_AGC: usize = 8;
const OFF_CTRL_ADSB: usize = 28;

pub const REASON_FS: i32 = 0x0000_0001;
pub const REASON_PPM: i32 = 0x0000_0002;
pub const REASON_SYNC: i32 = 0x0000_0004;
pub const REASON_RESET_FLAGS: i32 = 0x0000_0008;
pub const REASON_GR: i32 = 0x0000_8000;
pub const REASON_GR_LIMITS: i32 = 0x0001_0000;
pub const REASON_FRF: i32 = 0x0002_0000;
pub const REASON_BW: i32 = 0x0004_0000;
pub const REASON_IF: i32 = 0x0008_0000;
pub const REASON_DC_TUNER: i32 = 0x0010_0000;
pub const REASON_LO: i32 = 0x0020_0000;
pub const REASON_DC_IQ: i32 = 0x0040_0000;
pub const REASON_DECIM: i32 = 0x0080_0000;
pub const REASON_AGC: i32 = 0x0100_0000;
pub const REASON_ADSB: i32 = 0x0200_0000;

/// Разделяемое с колбэками состояние потока L2.
#[derive(Default)]
pub struct CallbackState {
    pub blocks: AtomicU64,
    pub samples: AtomicU64,
    pub events: Mutex<VecDeque<String>>,
}

impl CallbackState {
    fn push_event(&self, text: String) {
        if let Ok(mut v) = self.events.try_lock() {
            while v.len() >= 32 {
                v.pop_front();
            }
            v.push_back(text);
        }
    }

    pub fn reset(&self) {
        self.blocks.store(0, Ordering::Relaxed);
        self.samples.store(0, Ordering::Relaxed);
        if let Ok(mut v) = self.events.try_lock() {
            v.clear();
        }
    }

    pub fn take_snapshot(&self) -> (u64, u64, Vec<String>) {
        let blocks = self.blocks.load(Ordering::Relaxed);
        let samples = self.samples.load(Ordering::Relaxed);
        let events = self
            .events
            .lock()
            .map(|v| v.iter().cloned().collect())
            .unwrap_or_default();
        (blocks, samples, events)
    }
}

/// Паника не должна разворачиваться через границу C ABI (`extern "C"`):
/// ловим её внутри трамплина и игнорируем событие.
unsafe extern "C" fn cb_stream_a(
    _xi: *mut i16,
    _xq: *mut i16,
    _params: *mut c_void,
    num_samples: u32,
    _reset: u32,
    ctx: *mut c_void,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if ctx.is_null() {
            return;
        }
        // SAFETY: ctx указывает на Arc<CallbackState>, который жив, пока API
        // инициализирован (см. инвариант SdrplayBackend::cb).
        let state = unsafe { &*(ctx as *const CallbackState) };
        state.blocks.fetch_add(1, Ordering::Relaxed);
        state
            .samples
            .fetch_add(num_samples as u64, Ordering::Relaxed);
    }));
}

unsafe extern "C" fn cb_stream_b(
    _xi: *mut i16,
    _xq: *mut i16,
    _params: *mut c_void,
    num_samples: u32,
    _reset: u32,
    ctx: *mut c_void,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if ctx.is_null() {
            return;
        }
        // SAFETY: см. cb_stream_a; для RSPduo поток B идёт через тот же контекст.
        let state = unsafe { &*(ctx as *const CallbackState) };
        state.blocks.fetch_add(1, Ordering::Relaxed);
        state
            .samples
            .fetch_add(num_samples as u64, Ordering::Relaxed);
    }));
}

unsafe extern "C" fn cb_event(event_id: i32, tuner: i32, params: *mut c_void, ctx: *mut c_void) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if ctx.is_null() {
            return;
        }
        // SAFETY: ctx указывает на живой Arc<CallbackState> (см. cb_stream_a).
        let state = unsafe { &*(ctx as *const CallbackState) };
        let name = match event_id {
            0 => "GainChange".to_string(),
            1 => {
                let kind = if params.is_null() {
                    0
                } else {
                    // SAFETY: API передаёт указатель на int для PowerOverloadChange.
                    unsafe { *(params as *const i32) }
                };
                format!("PowerOverloadChange({kind})")
            }
            2 => "DeviceRemoved".to_string(),
            3 => "RspDuoModeChange".to_string(),
            4 => "DeviceFailure".to_string(),
            other => format!("Event({other})"),
        };
        state.push_event(format!("{name} tuner={tuner}"));
    }));
}

pub struct Api {
    module: HMODULE,
    open: FnOpen,
    close: FnClose,
    api_version: FnApiVersion,
    get_devices: FnGetDevices,
    select_device: FnSelectDevice,
    release_device: FnReleaseDevice,
    get_error_string: FnGetErrorString,
    debug_enable: FnDebugEnable,
    get_device_params: FnGetDeviceParams,
    init: FnInit,
    uninit: FnUninit,
    update: FnUpdate,
    opened: bool,
}

/// Reason-биты Update: только реально изменившиеся параметры.
fn diff_reasons(c: &DeviceParamsView, edit: &DeviceParamsEdit) -> i32 {
    let mut reasons = 0i32;
    if (c.rf_hz - edit.rf_hz).abs() > 1e-6 || c.rf_sync_update != edit.rf_sync_update {
        reasons |= REASON_FRF;
    }
    if (c.fs_hz - edit.fs_hz).abs() > 1e-6
        || c.fs_sync_update != edit.fs_sync_update
        || c.fs_recal != edit.fs_recal
    {
        reasons |= REASON_FS;
    }
    if c.bw_type != edit.bw_type {
        reasons |= REASON_BW;
    }
    if c.if_type != edit.if_type {
        reasons |= REASON_IF;
    }
    if c.gain_gr_db != edit.gr_db
        || c.lna_state != edit.lna_state
        || c.gain_sync_update != edit.gain_sync_update
    {
        reasons |= REASON_GR;
    }
    if c.min_gr != edit.min_gr {
        reasons |= REASON_GR_LIMITS;
    }
    if c.agc_mode != edit.agc_mode
        || c.agc_setpoint_dbfs != edit.agc_setpoint_dbfs
        || c.agc_attack_ms != edit.agc_attack_ms
        || c.agc_decay_ms != edit.agc_decay_ms
        || c.agc_decay_delay_ms != edit.agc_decay_delay_ms
        || c.agc_decay_threshold_db != edit.agc_decay_threshold_db
        || c.agc_sync_update != edit.agc_sync_update
    {
        reasons |= REASON_AGC;
    }
    if c.lo_mode != edit.lo_mode {
        reasons |= REASON_LO;
    }
    if c.decimation != edit.decimation || c.decimation_wide_band != edit.decimation_wide_band {
        reasons |= REASON_DECIM;
    }
    if (c.ppm.unwrap_or(edit.ppm) - edit.ppm).abs() > 1e-9 {
        reasons |= REASON_PPM;
    }
    if c.adsb_mode != Some(edit.adsb_mode) {
        reasons |= REASON_ADSB;
    }
    if c.dc_enable != Some(edit.dc_enable) || c.iq_enable != Some(edit.iq_enable) {
        reasons |= REASON_DC_IQ;
    }
    if c.dc_cal != edit.dc_cal
        || c.dc_speedup != edit.dc_speedup
        || c.dc_track_time != edit.dc_track_time
        || c.dc_refresh_rate_time != edit.dc_refresh_rate_time
    {
        reasons |= REASON_DC_TUNER;
    }
    if c.sync_sample_num != edit.sync_sample_num || c.sync_period != edit.sync_period {
        reasons |= REASON_SYNC;
    }
    if c.reset_gain_update != edit.reset_gain_update
        || c.reset_rf_update != edit.reset_rf_update
        || c.reset_fs_update != edit.reset_fs_update
    {
        reasons |= REASON_RESET_FLAGS;
    }
    reasons
}

unsafe fn read_params_view(dev: *mut c_void, rx_a: *mut c_void) -> DeviceParamsView {
    let b = rx_a as *const u8;
    let d = dev as *const u8;
    let read_i32 = |off: usize| *(b.add(off) as *const i32);
    let read_u16 = |off: usize| *(b.add(off) as *const u16);
    let read_u8 = |off: usize| *b.add(off);
    let read_f32 = |off: usize| *(b.add(off) as *const f32);
    let decimation_on = read_u8(OFF_RX_CTRL + OFF_CTRL_DECIM) != 0;
    let decimation = if decimation_on {
        read_u8(OFF_RX_CTRL + OFF_CTRL_DECIM + 1) as u16
    } else {
        1
    };
    DeviceParamsView {
        valid: true,
        rf_hz: *(b.add(OFF_RX_TUNER + OFF_TUNER_RF) as *const f64),
        fs_hz: *(d.add(OFF_DEV_FS) as *const f64),
        bw_type: read_i32(OFF_RX_TUNER + OFF_TUNER_BW) as u32,
        if_type: read_i32(OFF_RX_TUNER + OFF_TUNER_IF) as u32,
        gain_gr_db: read_i32(OFF_RX_TUNER + OFF_TUNER_GR),
        lna_state: read_u8(OFF_RX_TUNER + OFF_TUNER_LNA),
        agc_mode: read_i32(OFF_RX_CTRL + OFF_CTRL_AGC) as u8,
        lo_mode: read_i32(OFF_RX_TUNER + OFF_TUNER_LO) as u8,
        decimation,
        dc_enable: Some(read_u8(OFF_RX_CTRL + OFF_CTRL_DC) != 0),
        iq_enable: Some(read_u8(OFF_RX_CTRL + OFF_CTRL_DC + 1) != 0),
        adsb_mode: Some(read_i32(OFF_RX_CTRL + OFF_CTRL_ADSB) as u32),
        ppm: Some(*(d.add(OFF_DEV_PPM) as *const f64)),
        tuner: 1,
        mode: *(d.add(OFF_DEV_MODE) as *const i32) as u8,
        fs_sync_update: *d.add(OFF_DEV_FS_SYNC),
        fs_recal: *d.add(OFF_DEV_FS_RECAL),
        sync_sample_num: *(d.add(OFF_DEV_SYNC) as *const u32),
        sync_period: *(d.add(OFF_DEV_SYNC + 4) as *const u32),
        reset_gain_update: *d.add(OFF_DEV_RESET_FLAGS) != 0,
        reset_rf_update: *d.add(OFF_DEV_RESET_FLAGS + 1) != 0,
        reset_fs_update: *d.add(OFF_DEV_RESET_FLAGS + 2) != 0,
        gain_sync_update: read_u8(OFF_RX_TUNER + OFF_TUNER_LNA_SYNC),
        rf_sync_update: read_u8(OFF_RX_TUNER + OFF_TUNER_RF_SYNC),
        min_gr: read_i32(OFF_RX_TUNER + OFF_TUNER_MIN_GR),
        dc_cal: read_u8(OFF_RX_TUNER + OFF_TUNER_DC),
        dc_speedup: read_u8(OFF_RX_TUNER + OFF_TUNER_DC + 1),
        dc_track_time: read_i32(OFF_RX_TUNER + OFF_TUNER_DC + 4),
        dc_refresh_rate_time: read_i32(OFF_RX_TUNER + OFF_TUNER_DC + 8),
        agc_setpoint_dbfs: read_i32(OFF_RX_CTRL + OFF_CTRL_AGC + 4),
        agc_attack_ms: read_u16(OFF_RX_CTRL + OFF_CTRL_AGC + 8),
        agc_decay_ms: read_u16(OFF_RX_CTRL + OFF_CTRL_AGC + 10),
        agc_decay_delay_ms: read_u16(OFF_RX_CTRL + OFF_CTRL_AGC + 12),
        agc_decay_threshold_db: read_u16(OFF_RX_CTRL + OFF_CTRL_AGC + 14),
        agc_sync_update: read_i32(OFF_RX_CTRL + OFF_CTRL_AGC + 16) as u8,
        decimation_wide_band: read_u8(OFF_RX_CTRL + OFF_CTRL_DECIM + 2),
        samples_per_pkt: *(d.add(OFF_DEV_SAMPLES_PER_PKT) as *const u32),
        gain_curr: read_f32(OFF_RX_TUNER + OFF_TUNER_GAIN_VALS),
        gain_max: read_f32(OFF_RX_TUNER + OFF_TUNER_GAIN_VALS + 4),
        gain_min: read_f32(OFF_RX_TUNER + OFF_TUNER_GAIN_VALS + 8),
    }
}

impl Api {
    pub fn load_installed(selected: &mut PathBuf) -> Result<Self, String> {
        let elevated = process_elevated();
        let candidates = dll_candidates(elevated);
        selected.clear();
        let mut errors = Vec::new();
        for path in &candidates {
            if !path.is_file() {
                continue;
            }
            match Self::load(path) {
                Ok(api) => {
                    selected.clone_from(path);
                    return Ok(api);
                }
                Err(error) => {
                    if errors.is_empty() {
                        selected.clone_from(path);
                    }
                    errors.push(error);
                }
            }
        }
        Err(if errors.is_empty() {
            missing_dll(&candidates, elevated)
        } else {
            errors.join("\n")
        })
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        if !path.is_absolute() || path.as_os_str().encode_wide().any(|w| w == 0) {
            return Err("Не найден установленный SDRplay API (абсолютный путь обязателен)".into());
        }
        let wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let module = unsafe {
            LoadLibraryExW(
                wide.as_ptr(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if module.is_null() {
            let error = std::io::Error::last_os_error();
            let hint = match error.raw_os_error() {
                Some(126) if path.is_file() => {
                    " The file exists. Check its dependent DLLs in the API directory and System32."
                }
                Some(126) => " Check the file path and Install_Dir.",
                Some(193) => " Check that the DLL matches the panel architecture.",
                _ => "",
            };
            return Err(format!(
                "не удалось загрузить {} ({API_ARCH}): {error}.{hint}",
                path.display()
            ));
        }
        // Инвариант: T — указатель на функцию C ABI (размер равен размеру FARPROC).
        unsafe fn sym<T>(module: HMODULE, name: &str) -> Result<T, String> {
            if std::mem::size_of::<T>()
                != std::mem::size_of::<windows_sys::Win32::Foundation::FARPROC>()
            {
                return Err(format!("некорректный тип экспорта {name}"));
            }
            let c = CString::new(name).map_err(|_| format!("некорректное имя {name}"))?;
            let p = GetProcAddress(module, c.as_ptr() as *const u8);
            match p {
                Some(f) => Ok(std::mem::transmute_copy(&f)),
                None => Err(format!("экспорт {name} не найден")),
            }
        }
        let loaded = (|| -> Result<Self, String> {
            unsafe {
                Ok(Self {
                    module,
                    open: sym(module, "sdrplay_api_Open")?,
                    close: sym(module, "sdrplay_api_Close")?,
                    api_version: sym(module, "sdrplay_api_ApiVersion")?,
                    get_devices: sym(module, "sdrplay_api_GetDevices")?,
                    select_device: sym(module, "sdrplay_api_SelectDevice")?,
                    release_device: sym(module, "sdrplay_api_ReleaseDevice")?,
                    get_error_string: sym(module, "sdrplay_api_GetErrorString")?,
                    debug_enable: sym(module, "sdrplay_api_DebugEnable")?,
                    get_device_params: sym(module, "sdrplay_api_GetDeviceParams")?,
                    init: sym(module, "sdrplay_api_Init")?,
                    uninit: sym(module, "sdrplay_api_Uninit")?,
                    update: sym(module, "sdrplay_api_Update")?,
                    opened: false,
                })
            }
        })();
        match loaded {
            Ok(a) => Ok(a),
            Err(e) => {
                unsafe { FreeLibrary(module) };
                Err(e)
            }
        }
    }

    fn error_text(&self, code: i32) -> String {
        let p = unsafe { (self.get_error_string)(code) };
        if p.is_null() {
            format!("код {code}")
        } else {
            let s = unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
            format!("{s} ({code})")
        }
    }

    pub fn open(&mut self) -> Result<(), String> {
        if self.opened {
            return Ok(());
        }
        let r = unsafe { (self.open)() };
        if r != 0 {
            return Err(self.error_text(r));
        }
        self.opened = true;
        Ok(())
    }

    pub fn api_version(&self) -> Result<f32, String> {
        let mut v: f32 = 0.0;
        let r = unsafe { (self.api_version)(&mut v) };
        if r != 0 {
            return Err(self.error_text(r));
        }
        Ok(v)
    }

    pub fn get_devices(&self) -> Result<Vec<DeviceT>, String> {
        let mut arr: [DeviceT; MAX_DEVICES] =
            unsafe { std::mem::zeroed::<[DeviceT; MAX_DEVICES]>() };
        let mut num: u32 = 0;
        let r = unsafe { (self.get_devices)(arr.as_mut_ptr(), &mut num, MAX_DEVICES as u32) };
        if r != 0 {
            return Err(self.error_text(r));
        }
        let n = (num as usize).min(MAX_DEVICES);
        Ok(arr[..n].to_vec())
    }

    pub fn select_device(&self, device: &mut DeviceT) -> Result<(), String> {
        let r = unsafe { (self.select_device)(device) };
        if r != 0 {
            return Err(self.error_text(r));
        }
        Ok(())
    }

    pub fn release_device(&self, device: &mut DeviceT) -> Result<(), String> {
        let r = unsafe { (self.release_device)(device) };
        if r != 0 {
            return Err(self.error_text(r));
        }
        Ok(())
    }

    /// Включает отладочный вывод клиентской API.
    ///
    /// # Safety
    /// `dev` должен быть null либо валидным указателем `sdrplay_api_DeviceT`,
    /// полученным от этого экземпляра API.
    #[allow(dead_code)]
    pub unsafe fn debug_enable(&self, dev: *mut c_void, level: i32) -> Result<(), String> {
        let r = unsafe { (self.debug_enable)(dev, level) };
        if r != 0 {
            return Err(self.error_text(r));
        }
        Ok(())
    }

    fn device_params(&self, handle: *mut c_void) -> Result<*mut DeviceParamsT, String> {
        let mut p: *mut DeviceParamsT = std::ptr::null_mut();
        let r = unsafe { (self.get_device_params)(handle, &mut p) };
        if r != 0 {
            return Err(self.error_text(r));
        }
        if p.is_null() {
            return Err("GetDeviceParams: пустой указатель".to_string());
        }
        Ok(p)
    }

    fn read_params(
        &self,
        handle: *mut c_void,
    ) -> Result<(DeviceParamsView, *mut DeviceParamsT), String> {
        let dp = self.device_params(handle)?;
        let (dev, rx_a) = unsafe { ((*dp).dev_params, (*dp).rx_channel_a) };
        if dev.is_null() || rx_a.is_null() {
            return Err("GetDeviceParams: нет devParams/rxChannelA".to_string());
        }
        let view = unsafe { read_params_view(dev, rx_a) };
        Ok((view, dp))
    }

    fn write_params(
        &self,
        dp: *mut DeviceParamsT,
        edit: &DeviceParamsEdit,
        current: Option<&DeviceParamsView>,
    ) -> Result<i32, String> {
        let (dev, rx_a) = unsafe { ((*dp).dev_params, (*dp).rx_channel_a) };
        if dev.is_null() || rx_a.is_null() {
            return Err("DeviceParams: нет devParams/rxChannelA".to_string());
        }
        let reasons = current.map_or(0, |c| diff_reasons(c, edit));
        unsafe {
            let b = rx_a as *mut u8;
            let d = dev as *mut u8;
            let w_i32 = |off: usize, v: i32| *(b.add(off) as *mut i32) = v;
            let w_u16 = |off: usize, v: u16| *(b.add(off) as *mut u16) = v;
            let w_u8 = |off: usize, v: u8| *b.add(off) = v;
            let w_f64 = |off: usize, v: f64| *(b.add(off) as *mut f64) = v;
            let dw_i32 = |off: usize, v: i32| *(d.add(off) as *mut i32) = v;
            let dw_u32 = |off: usize, v: u32| *(d.add(off) as *mut u32) = v;
            let dw_u8 = |off: usize, v: u8| *d.add(off) = v;
            let dw_f64 = |off: usize, v: f64| *(d.add(off) as *mut f64) = v;
            // DevParams: частота дискретизации, PPM, sync/reset flags, режим.
            dw_f64(OFF_DEV_FS, edit.fs_hz);
            dw_f64(OFF_DEV_PPM, edit.ppm);
            dw_u8(OFF_DEV_FS_SYNC, edit.fs_sync_update);
            dw_u8(OFF_DEV_FS_RECAL, edit.fs_recal);
            dw_u32(OFF_DEV_SYNC, edit.sync_sample_num);
            dw_u32(OFF_DEV_SYNC + 4, edit.sync_period);
            dw_u8(OFF_DEV_RESET_FLAGS, u8::from(edit.reset_gain_update));
            dw_u8(OFF_DEV_RESET_FLAGS + 1, u8::from(edit.reset_rf_update));
            dw_u8(OFF_DEV_RESET_FLAGS + 2, u8::from(edit.reset_fs_update));
            dw_i32(OFF_DEV_MODE, edit.mode as i32);
            // Тюнер: полоса/ПЧ/LO/усиление/частота/DC-трекинг.
            w_i32(OFF_RX_TUNER + OFF_TUNER_BW, edit.bw_type as i32);
            w_i32(OFF_RX_TUNER + OFF_TUNER_IF, edit.if_type as i32);
            w_i32(OFF_RX_TUNER + OFF_TUNER_LO, edit.lo_mode as i32);
            w_i32(OFF_RX_TUNER + OFF_TUNER_GR, edit.gr_db);
            w_u8(OFF_RX_TUNER + OFF_TUNER_LNA, edit.lna_state);
            w_u8(OFF_RX_TUNER + OFF_TUNER_LNA_SYNC, edit.gain_sync_update);
            w_i32(OFF_RX_TUNER + OFF_TUNER_MIN_GR, edit.min_gr);
            w_f64(OFF_RX_TUNER + OFF_TUNER_RF, edit.rf_hz);
            w_u8(OFF_RX_TUNER + OFF_TUNER_RF_SYNC, edit.rf_sync_update);
            w_u8(OFF_RX_TUNER + OFF_TUNER_DC, edit.dc_cal);
            w_u8(OFF_RX_TUNER + OFF_TUNER_DC + 1, edit.dc_speedup);
            w_i32(OFF_RX_TUNER + OFF_TUNER_DC + 4, edit.dc_track_time);
            w_i32(OFF_RX_TUNER + OFF_TUNER_DC + 8, edit.dc_refresh_rate_time);
            // Управление: DC/IQ, децимация, AGC, ADS-B.
            w_u8(OFF_RX_CTRL + OFF_CTRL_DC, u8::from(edit.dc_enable));
            w_u8(OFF_RX_CTRL + OFF_CTRL_DC + 1, u8::from(edit.iq_enable));
            let decim_on = edit.decimation > 1;
            w_u8(OFF_RX_CTRL + OFF_CTRL_DECIM, u8::from(decim_on));
            w_u8(
                OFF_RX_CTRL + OFF_CTRL_DECIM + 1,
                edit.decimation.clamp(1, 32) as u8,
            );
            w_u8(OFF_RX_CTRL + OFF_CTRL_DECIM + 2, edit.decimation_wide_band);
            w_i32(OFF_RX_CTRL + OFF_CTRL_AGC, edit.agc_mode as i32);
            w_i32(OFF_RX_CTRL + OFF_CTRL_AGC + 4, edit.agc_setpoint_dbfs);
            w_u16(OFF_RX_CTRL + OFF_CTRL_AGC + 8, edit.agc_attack_ms);
            w_u16(OFF_RX_CTRL + OFF_CTRL_AGC + 10, edit.agc_decay_ms);
            w_u16(OFF_RX_CTRL + OFF_CTRL_AGC + 12, edit.agc_decay_delay_ms);
            w_u16(OFF_RX_CTRL + OFF_CTRL_AGC + 14, edit.agc_decay_threshold_db);
            w_i32(OFF_RX_CTRL + OFF_CTRL_AGC + 16, edit.agc_sync_update as i32);
            w_i32(OFF_RX_CTRL + OFF_CTRL_ADSB, edit.adsb_mode as i32);
        }
        Ok(reasons)
    }

    fn read_params_raw(&self, dev: *mut c_void, rx_a: *mut c_void) -> DeviceParamsView {
        unsafe { read_params_view(dev, rx_a) }
    }

    fn get_params(&self, handle: *mut c_void) -> Result<DeviceParamsView, String> {
        self.read_params(handle).map(|(v, _)| v)
    }

    /// Записывает параметры в структуру API и (если initialized) вызывает Update с reason-битами.
    fn apply_params(
        &self,
        handle: *mut c_void,
        edit: &DeviceParamsEdit,
        initialized: bool,
    ) -> Result<DeviceParamsView, String> {
        let dp = self.device_params(handle)?;
        let before = if initialized {
            let (dev, rx_a) = unsafe { ((*dp).dev_params, (*dp).rx_channel_a) };
            if dev.is_null() || rx_a.is_null() {
                None
            } else {
                Some(self.read_params_raw(dev, rx_a))
            }
        } else {
            None
        };
        if let Some(prev) = &before {
            if prev.mode != edit.mode {
                return Err("Update: mode (ISOCH/BULK) применяется только при Init".to_string());
            }
        }
        let reasons = self.write_params(dp, edit, before.as_ref())?;
        if initialized && reasons != 0 {
            let r = unsafe { (self.update)(handle, 1, reasons, 0) };
            if r != 0 {
                // Откатываем структуру API к прежним значениям, чтобы неудачный Update
                // не «залипал» в памяти и повторная попытка снова выставила reason-биты.
                if let Some(prev) = before {
                    let old = DeviceParamsEdit::from_view(&prev);
                    let _ = self.write_params(dp, &old, None);
                }
                return Err(format!("Update(0x{reasons:08x}): {}", self.error_text(r)));
            }
        }
        self.get_params(handle)
    }

    fn init_stream(&self, handle: *mut c_void, cb_ctx: *mut c_void) -> Result<(), String> {
        let mut fns = CallbackFnsT {
            stream_a: Some(cb_stream_a),
            stream_b: Some(cb_stream_b),
            event: Some(cb_event),
        };
        let r = unsafe { (self.init)(handle, &mut fns, cb_ctx) };
        if r != 0 {
            return Err(format!("Init: {}", self.error_text(r)));
        }
        Ok(())
    }

    fn uninit_stream(&self, handle: *mut c_void) -> Result<(), String> {
        let r = unsafe { (self.uninit)(handle) };
        if r != 0 {
            return Err(format!("Uninit: {}", self.error_text(r)));
        }
        Ok(())
    }
}

#[allow(dead_code)]
fn _layout_probe_offsets(dev: *mut c_void, rx: *mut c_void) {
    let _ = (
        OFF_DEV_MODE,
        OFF_DEV_SAMPLES_PER_PKT,
        OFF_RX_A_BIAS_T,
        dev,
        rx,
    );
}

impl Drop for Api {
    fn drop(&mut self) {
        if self.opened {
            if unsafe { (self.close)() } != 0 {
                // A failed Close may leave native API threads running. Retain
                // the module until this process exits instead of unloading code.
                return;
            }
            self.opened = false;
        }
        if !self.module.is_null() {
            unsafe { FreeLibrary(self.module) };
            self.module = std::ptr::null_mut();
        }
    }
}

fn api_dll_path(root: &str, arch: &str) -> Option<PathBuf> {
    use std::path::{Component, Prefix};
    let path = std::path::Path::new(root.trim());
    let mut parts = path.components();
    if !matches!(parts.next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
        || parts.next() != Some(Component::RootDir)
        || parts.any(|part| !matches!(part, Component::Normal(_)))
        || root.contains('\0')
        || root.trim()[2..].contains(':')
    {
        return None;
    }
    Some(path.join(arch).join("sdrplay_api.dll"))
}

const API_ARCH: &str = if cfg!(target_pointer_width = "64") {
    "x64"
} else {
    "x86"
};
const API_NAME: &str = "sdrplay_api.dll";

fn service_directory(image: &str) -> Option<PathBuf> {
    let line = image.trim();
    let exe = if let Some(quoted) = line.strip_prefix('"') {
        quoted.split_once('"')?.0
    } else {
        line
    };
    let path = Path::new(exe);
    if !path.is_absolute()
        || !path
            .file_name()?
            .eq_ignore_ascii_case("sdrplay_apiService.exe")
    {
        return None;
    }
    Some(path.parent()?.to_owned())
}

// The vendor installs versioned API roots next to the service, while this
// project's installer uses <service>\API. The install root already includes
// the vendor's version: never strip it or append another API component.
fn installed_candidates(
    arch: &str,
    elevated: bool,
    image: Option<&str>,
    roots: impl IntoIterator<Item = String>,
) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let service = image.and_then(service_directory);
    for root in roots {
        let Some(path) = api_dll_path(root.trim().trim_matches('"'), arch) else {
            continue;
        };
        // An elevated process must never accept an arbitrary writable HKLM target.
        let service_owned = service.as_ref().is_some_and(|dir| {
            let root = path.parent().and_then(Path::parent);
            root == Some(dir.as_path()) || root == Some(dir.join("API").as_path())
        });
        if elevated && !service_owned && !crate::install_security::protected_install(&path) {
            continue;
        }
        paths.push(path);
    }
    if let Some(dir) = service {
        paths.push(dir.join("API").join(arch).join(API_NAME));
        let direct = dir.join(arch).join(API_NAME);
        if !elevated || crate::install_security::protected_install(&direct) {
            paths.push(direct);
        }
    }
    paths
}

fn dll_candidates(elevated: bool) -> Vec<PathBuf> {
    use windows_sys::Win32::System::Registry::{RRF_SUBKEY_WOW6432KEY, RRF_SUBKEY_WOW6464KEY};
    if !elevated {
        if let Some(path) = std::env::var_os("SDRPLAY_API_DLL").map(PathBuf::from) {
            if path.is_absolute() {
                return vec![path];
            }
        }
    }
    let views = if cfg!(target_pointer_width = "64") {
        [RRF_SUBKEY_WOW6464KEY, RRF_SUBKEY_WOW6432KEY]
    } else {
        [RRF_SUBKEY_WOW6432KEY, RRF_SUBKEY_WOW6464KEY]
    };
    let roots = views.into_iter().filter_map(|view| {
        crate::scm::read_registry_string_view(r"SOFTWARE\SDRplay\Service\API", "Install_Dir", view)
    });
    let image = crate::scm::service_image_path();
    let mut candidates = installed_candidates(API_ARCH, elevated, image.as_deref(), roots);
    // A native x64 installation also carries the x86 DLL for WOW64 clients.
    for id in [&FOLDERID_ProgramFilesX64, &FOLDERID_ProgramFiles] {
        if let Some(dir) = known_folder(id) {
            candidates.push(
                dir.join("SDRplay")
                    .join("API")
                    .join(API_ARCH)
                    .join("sdrplay_api.dll"),
            );
        }
    }
    if !elevated {
        let build_arch = if cfg!(target_pointer_width = "64") {
            "win64"
        } else {
            "win32"
        };
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                candidates.push(dir.join("sdrplay_api.dll"));
                candidates.push(dir.join("api").join(build_arch).join("sdrplay_api.dll"));
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    candidates.retain(|p| seen.insert(p.clone()));
    candidates
}

fn first_installed(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates.iter().find(|p| p.is_file()).cloned()
}

pub fn locate_dll() -> PathBuf {
    first_installed(&dll_candidates(process_elevated())).unwrap_or_default()
}

fn missing_dll(candidates: &[PathBuf], elevated: bool) -> String {
    let tried = candidates
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join("; ");
    let hint = if elevated {
        " Run without elevation to check a custom Install_Dir if its permissions cannot be verified."
    } else {
        ""
    };
    format!("SDRplay API ({API_ARCH}): sdrplay_api.dll not found. Check HKLM Install_Dir in both registry views. Searched: {tried}.{hint}")
}

fn process_elevated() -> bool {
    unsafe {
        // This is a query-only token opened for our own process.
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return true;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut bytes = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            (&mut elevation as *mut TOKEN_ELEVATION).cast(),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut bytes,
        );
        CloseHandle(token);
        ok == 0 || elevation.TokenIsElevated != 0
    }
}

fn known_folder(id: &windows_sys::core::GUID) -> Option<PathBuf> {
    unsafe {
        let mut folder = std::ptr::null_mut();
        if SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut folder) < 0 || folder.is_null() {
            return None;
        }
        let mut len = 0;
        while *folder.add(len) != 0 {
            len += 1;
        }
        let path = PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(folder, len)));
        CoTaskMemFree(folder.cast());
        Some(path)
    }
}

fn info_from_device(d: &DeviceT) -> DeviceInfo {
    DeviceInfo {
        serial: d.serial(),
        hw_ver: d.hw_ver,
        model: d.model().to_string(),
        tuner: d.tuner_name().to_string(),
        rsp_duo_mode: d.rsp_duo_mode,
        valid: d.valid != 0,
        has_handle: !d.dev.is_null(),
    }
}

/// Продакшн-адаптер DeviceBackend: владеет загруженной API и выбранным устройством.
/// Создаётся и используется только в потоке API-воркера.
pub struct SdrplayBackend {
    dll_path: PathBuf,
    api: Option<Api>,
    raw_devices: Vec<DeviceT>,
    selected: Option<(String, DeviceT)>,
    cb: Arc<CallbackState>,
    initialized: bool,
}

impl SdrplayBackend {
    pub fn new() -> Self {
        Self {
            dll_path: locate_dll(),
            api: None,
            raw_devices: Vec::new(),
            selected: None,
            cb: Arc::new(CallbackState::default()),
            initialized: false,
        }
    }

    fn handle(&self) -> Result<*mut c_void, String> {
        let (_, dev) = self
            .selected
            .as_ref()
            .ok_or_else(|| "устройство не выбрано".to_string())?;
        if dev.dev.is_null() {
            return Err("SelectDevice не вернул HANDLE устройства".to_string());
        }
        Ok(dev.dev)
    }

    fn snapshot_with(&self, params: Option<DeviceParamsView>) -> SessionSnapshot {
        let (blocks, samples, events) = self.cb.take_snapshot();
        SessionSnapshot {
            params,
            initialized: self.initialized,
            stream_blocks: blocks,
            stream_samples: samples,
            events,
        }
    }

    fn stop_stream(&mut self) -> Result<(), String> {
        if self.initialized {
            if let (Some(api), Some((_, dev))) = (self.api.as_ref(), self.selected.as_ref()) {
                api.uninit_stream(dev.dev)?;
            }
            self.initialized = false;
        }
        Ok(())
    }
}

impl Drop for SdrplayBackend {
    fn drop(&mut self) {
        self.release_all();
        if self.initialized {
            // Uninit failed: the API can still invoke callbacks with this context.
            // Retain both the library and callback allocation until process exit.
            let _retained_context = Arc::into_raw(Arc::clone(&self.cb));
            if let Some(api) = self.api.take() {
                std::mem::forget(api);
            }
        }
    }
}

impl Default for SdrplayBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl DeviceBackend for SdrplayBackend {
    fn dll_path(&self) -> String {
        self.dll_path.display().to_string()
    }

    fn scan(&mut self) -> Result<(f32, Vec<DeviceInfo>), String> {
        let result = (|| -> Result<(f32, Vec<DeviceT>), String> {
            if self.api.is_none() {
                // A user may install or repair the API while the panel stays open.
                let mut a = Api::load_installed(&mut self.dll_path)?;
                a.open()?;
                self.api = Some(a);
            }
            let a = self
                .api
                .as_ref()
                .ok_or_else(|| "API не загружен".to_string())?;
            let ver = a.api_version()?;
            let devs = a.get_devices()?;
            Ok((ver, devs))
        })();
        match result {
            Ok((ver, devs)) => {
                self.raw_devices = devs;
                let infos = self.raw_devices.iter().map(info_from_device).collect();
                Ok((ver, infos))
            }
            Err(e) => {
                if self.selected.is_none() {
                    self.api = None;
                    self.raw_devices.clear();
                }
                Err(e)
            }
        }
    }

    fn select(&mut self, serial: &str) -> Result<DeviceInfo, String> {
        if self.selected.is_some() || self.initialized {
            return Err("Сначала освободите выбранное устройство".to_string());
        }
        let a = self
            .api
            .as_ref()
            .ok_or_else(|| "API не загружен".to_string())?;
        let index = self
            .raw_devices
            .iter()
            .position(|d| d.serial() == serial)
            .ok_or_else(|| format!("Устройство не найдено: {serial}"))?;
        let mut dev = self.raw_devices[index];
        a.select_device(&mut dev)
            .map_err(|e| format!("SelectDevice: {e}"))?;
        let info = info_from_device(&dev);
        let serial = dev.serial();
        self.cb = Arc::new(CallbackState::default());
        self.initialized = false;
        self.selected = Some((serial, dev));
        Ok(info)
    }

    fn release(&mut self) -> Result<String, String> {
        if self.selected.is_none() {
            return Err("Нет выбранного устройства".to_string());
        }
        if let Err(e) = self.stop_stream() {
            return Err(format!("Uninit: {e}"));
        }
        let (serial, mut dev) = self.selected.take().unwrap();
        match self.api.as_ref().map(|a| a.release_device(&mut dev)) {
            Some(Ok(())) => Ok(serial),
            Some(Err(e)) => {
                self.selected = Some((serial, dev));
                Err(format!("ReleaseDevice: {e}"))
            }
            None => {
                self.selected = Some((serial, dev));
                Err("API не загружен".to_string())
            }
        }
    }

    fn release_all(&mut self) {
        if self.selected.is_none() {
            return;
        }
        // Не освобождаем cb/selected, пока Uninit не подтверждён: API ещё может
        // вызвать колбэк с указателем на CallbackState. При ошибке оставляем
        // ресурсы до повторной попытки/завершения процесса, но без UAF.
        if self.stop_stream().is_err() {
            return;
        }
        if let Some((serial, mut dev)) = self.selected.take() {
            if self
                .api
                .as_ref()
                .is_none_or(|api| api.release_device(&mut dev).is_err())
            {
                // Preserve ownership for another release attempt.
                self.selected = Some((serial, dev));
            }
        }
    }

    fn get_params(&mut self) -> Result<DeviceParamsView, String> {
        let handle = self.handle()?;
        let api = self
            .api
            .as_ref()
            .ok_or_else(|| "API не загружен".to_string())?;
        api.get_params(handle)
    }

    fn update_params(&mut self, edit: &DeviceParamsEdit) -> Result<DeviceParamsView, String> {
        let handle = self.handle()?;
        let initialized = self.initialized;
        let api = self
            .api
            .as_ref()
            .ok_or_else(|| "API не загружен".to_string())?;
        api.apply_params(handle, edit, initialized)
    }

    fn init_stream(&mut self, edit: &DeviceParamsEdit) -> Result<SessionSnapshot, String> {
        if self.initialized {
            return Err("поток уже запущен (Init выполнен)".to_string());
        }
        let handle = self.handle()?;
        let api = self
            .api
            .as_ref()
            .ok_or_else(|| "API не загружен".to_string())?;
        // Параметры записываются в структуру до Init; Update не требуется.
        api.apply_params(handle, edit, false)?;
        self.cb.reset();
        let ctx = Arc::as_ptr(&self.cb) as *mut c_void;
        api.init_stream(handle, ctx)?;
        self.initialized = true;
        let params = api.get_params(handle).ok();
        Ok(self.snapshot_with(params))
    }

    fn uninit_stream(&mut self) -> Result<SessionSnapshot, String> {
        if !self.initialized {
            return Ok(self.snapshot_with(None));
        }
        if let Err(e) = self.stop_stream() {
            return Err(format!("Uninit: {e}"));
        }
        let params = match (self.api.as_ref(), self.selected.as_ref()) {
            (Some(api), Some((_, dev))) => api.get_params(dev.dev).ok(),
            _ => None,
        };
        Ok(self.snapshot_with(params))
    }

    fn session_snapshot(&mut self) -> Result<SessionSnapshot, String> {
        if self.selected.is_none() {
            return Err("устройство не выбрано".to_string());
        }
        let params = self.get_params().ok();
        Ok(self.snapshot_with(params))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_edit() -> DeviceParamsEdit {
        DeviceParamsEdit {
            rf_hz: 100_000_000.0,
            fs_hz: 2_000_000.0,
            bw_type: 1536,
            if_type: 0,
            gr_db: 20,
            lna_state: 0,
            agc_mode: 0,
            lo_mode: 1,
            decimation: 1,
            dc_enable: true,
            iq_enable: true,
            adsb_mode: 0,
            ppm: 0.0,
            ..Default::default()
        }
    }

    fn sample_view(e: &DeviceParamsEdit) -> DeviceParamsView {
        DeviceParamsView {
            valid: true,
            rf_hz: e.rf_hz,
            fs_hz: e.fs_hz,
            bw_type: e.bw_type,
            if_type: e.if_type,
            gain_gr_db: e.gr_db,
            lna_state: e.lna_state,
            agc_mode: e.agc_mode,
            lo_mode: e.lo_mode,
            decimation: e.decimation,
            dc_enable: Some(e.dc_enable),
            iq_enable: Some(e.iq_enable),
            adsb_mode: Some(e.adsb_mode),
            ppm: Some(e.ppm),
            tuner: 1,
            mode: e.mode,
            fs_sync_update: e.fs_sync_update,
            fs_recal: e.fs_recal,
            sync_sample_num: e.sync_sample_num,
            sync_period: e.sync_period,
            reset_gain_update: e.reset_gain_update,
            reset_rf_update: e.reset_rf_update,
            reset_fs_update: e.reset_fs_update,
            gain_sync_update: e.gain_sync_update,
            rf_sync_update: e.rf_sync_update,
            min_gr: e.min_gr,
            dc_cal: e.dc_cal,
            dc_speedup: e.dc_speedup,
            dc_track_time: e.dc_track_time,
            dc_refresh_rate_time: e.dc_refresh_rate_time,
            agc_setpoint_dbfs: e.agc_setpoint_dbfs,
            agc_attack_ms: e.agc_attack_ms,
            agc_decay_ms: e.agc_decay_ms,
            agc_decay_delay_ms: e.agc_decay_delay_ms,
            agc_decay_threshold_db: e.agc_decay_threshold_db,
            agc_sync_update: e.agc_sync_update,
            decimation_wide_band: e.decimation_wide_band,
            samples_per_pkt: 0,
            gain_curr: 0.0,
            gain_max: 0.0,
            gain_min: 0.0,
        }
    }

    #[test]
    fn diff_reasons_only_for_changed_fields() {
        let cur_edit = sample_edit();
        let cur = sample_view(&cur_edit);
        assert_eq!(diff_reasons(&cur, &cur_edit), 0);

        let mut changed = cur_edit.clone();
        changed.dc_enable = false;
        assert_eq!(diff_reasons(&cur, &changed), REASON_DC_IQ);

        changed = cur_edit.clone();
        changed.rf_hz += 1000.0;
        assert_eq!(diff_reasons(&cur, &changed), REASON_FRF);

        changed = cur_edit.clone();
        changed.iq_enable = false;
        changed.bw_type = 1000;
        assert_eq!(diff_reasons(&cur, &changed), REASON_BW | REASON_DC_IQ);

        changed = cur_edit.clone();
        changed.min_gr = 0;
        assert_eq!(diff_reasons(&cur, &changed), REASON_GR_LIMITS);

        changed = cur_edit.clone();
        changed.dc_cal = 4;
        changed.decimation_wide_band = 1;
        assert_eq!(diff_reasons(&cur, &changed), REASON_DC_TUNER | REASON_DECIM);

        changed = cur_edit.clone();
        changed.sync_sample_num = 12345;
        assert_eq!(diff_reasons(&cur, &changed), REASON_SYNC);
    }
}

#[cfg(test)]
mod install_tests {
    use super::*;

    #[test]
    fn versioned_api_dir_uses_process_architecture() {
        for arch in ["x86", "x64"] {
            let path = api_dll_path(r"F:\Radio Tools\SDRplay\APIs\v3.15\", arch).unwrap();
            assert_eq!(
                path,
                PathBuf::from(r"F:\Radio Tools\SDRplay\APIs\v3.15")
                    .join(arch)
                    .join("sdrplay_api.dll")
            );
        }
    }

    #[test]
    fn registry_requires_absolute_local_directory() {
        for root in [
            "",
            "API",
            r"F:API",
            r"\API",
            r"\\server\API",
            r"F:\..\API",
            r"F:\API:stream",
            "F:\\API\0",
        ] {
            assert!(api_dll_path(root, "x64").is_none());
        }
    }
    #[test]
    fn install_dir_beats_inferred_service_location_on_both_architectures() {
        let image = r#""F:\Radio Tools\SDRplay\APIs\sdrplay_apiService.exe" --service"#;
        let root = r"F:\Radio Tools\SDRplay\APIs\v3.15";
        for arch in ["x86", "x64"] {
            let paths = installed_candidates(arch, false, Some(image), [root.to_owned()]);
            assert_eq!(paths[0], Path::new(root).join(arch).join(API_NAME));
            assert_eq!(
                paths[1],
                Path::new(r"F:\Radio Tools\SDRplay\APIs\API")
                    .join(arch)
                    .join(API_NAME)
            );
        }
    }

    #[test]
    fn stale_first_view_and_missing_service_do_not_mask_the_other_view() {
        let base = std::env::temp_dir().join(format!("SDRplay API {}", std::process::id()));
        std::fs::create_dir(&base).unwrap();
        let version = base.join("APIs").join("v3.15");
        let roots = [&base.join("missing"), &version].map(|p| p.to_string_lossy().into_owned());
        let paths = installed_candidates(API_ARCH, false, None, roots);
        let expected = version.join(API_ARCH).join(API_NAME);
        assert!(first_installed(&paths).is_none());
        std::fs::create_dir_all(expected.parent().unwrap()).unwrap();
        std::fs::write(&expected, b"not a PE file").unwrap();
        let failures =
            installed_candidates(API_ARCH, false, None, [base.to_string_lossy().into_owned()]);
        assert_eq!(failures.len(), 1);
        assert!(first_installed(&failures).is_none());
        assert!(missing_dll(&failures, false).contains(failures[0].to_string_lossy().as_ref()));
        assert_eq!(first_installed(&paths), Some(expected.clone()));
        let err = Api::load(&expected).err().unwrap();
        assert!(err.contains("193") && err.contains(API_ARCH), "{err}");
        std::fs::remove_file(&expected).unwrap();
        std::fs::remove_dir(expected.parent().unwrap()).unwrap();
        std::fs::remove_dir(&version).unwrap();
        std::fs::remove_dir(version.parent().unwrap()).unwrap();
        std::fs::remove_dir(base).unwrap();
    }

    #[test]
    fn elevated_uses_the_registered_service_layout_and_ignores_unrelated_paths() {
        let service = r"C:\Radio Tools\sdrplay_apiService.exe";
        let paths =
            installed_candidates("x64", true, Some(service), [r"F:\Missing\Radio".to_owned()]);
        assert_eq!(
            paths.first().unwrap(),
            &PathBuf::from(r"C:\Radio Tools\API\x64\sdrplay_api.dll")
        );
        assert!(!paths.iter().any(|p| p.starts_with(r"F:\Missing")));
        assert!(service_directory(r#"C:\fake\sdrplay_apiService.exe.bak"#).is_none());
    }
}
