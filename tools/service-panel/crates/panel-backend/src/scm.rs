//! SCM и настройки службы SDRplayAPIService (только чтение реестра).

use std::ffi::c_void;
use std::io;
use std::path::{Path, PathBuf};

use panel_domain::domain::{ServiceControlAccess, ServiceStatus};
use windows_sys::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS, HANDLE};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegGetValueW, RegSetValueExW, HKEY, HKEY_LOCAL_MACHINE,
    KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_EXPAND_SZ,
    RRF_RT_REG_SZ,
};
use windows_sys::Win32::System::Services::{
    CloseServiceHandle, ControlService, OpenSCManagerW, OpenServiceW, QueryServiceStatusEx,
    StartServiceW, SC_MANAGER_CONNECT, SC_STATUS_PROCESS_INFO, SERVICE_CONTINUE_PENDING,
    SERVICE_CONTROL_CONTINUE, SERVICE_CONTROL_STOP, SERVICE_PAUSED, SERVICE_PAUSE_CONTINUE,
    SERVICE_PAUSE_PENDING, SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_START,
    SERVICE_START_PENDING, SERVICE_STATUS, SERVICE_STATUS_PROCESS, SERVICE_STOP, SERVICE_STOPPED,
    SERVICE_STOP_PENDING,
};

pub const SERVICE_NAME: &str = "SDRplayAPIService";
const ERROR_SERVICE_ALREADY_RUNNING: u32 = 1056;
const ERROR_SERVICE_NOT_ACTIVE: u32 = 1062;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct ScHandle(HANDLE);

impl ScHandle {
    fn new(h: HANDLE) -> Option<Self> {
        if h.is_null() {
            None
        } else {
            Some(Self(h))
        }
    }
}

impl Drop for ScHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CloseServiceHandle(self.0) };
        }
    }
}

fn last_error(op: &str) -> String {
    let e = io::Error::last_os_error();
    let code = e.raw_os_error().unwrap_or(0);
    let hint = if code == 5 {
        " (требуются права администратора)"
    } else {
        ""
    };
    format!("{op}: {e}{hint}")
}

fn last_error_code(code: u32, op: &str) -> String {
    let e = io::Error::from_raw_os_error(code as i32);
    let hint = if code == 5 {
        " (требуются права администратора)"
    } else {
        ""
    };
    format!("{op}: {e}{hint}")
}

pub fn state_name(code: u32) -> &'static str {
    match code {
        SERVICE_STOPPED => "остановлена",
        SERVICE_START_PENDING => "запуск…",
        SERVICE_STOP_PENDING => "остановка…",
        SERVICE_RUNNING => "работает",
        SERVICE_CONTINUE_PENDING => "продолжение…",
        SERVICE_PAUSE_PENDING => "пауза…",
        SERVICE_PAUSED => "пауза",
        _ => "неизвестно",
    }
}

pub fn query_status() -> Result<ServiceStatus, String> {
    unsafe {
        let scm = ScHandle::new(OpenSCManagerW(
            std::ptr::null(),
            std::ptr::null(),
            SC_MANAGER_CONNECT,
        ))
        .ok_or_else(|| last_error("OpenSCManagerW"))?;
        let name = wide(SERVICE_NAME);
        let svc = ScHandle::new(OpenServiceW(scm.0, name.as_ptr(), SERVICE_QUERY_STATUS))
            .ok_or_else(|| last_error("OpenServiceW"))?;
        let mut ssp: SERVICE_STATUS_PROCESS = std::mem::zeroed();
        let mut needed: u32 = 0;
        let ok = QueryServiceStatusEx(
            svc.0,
            SC_STATUS_PROCESS_INFO,
            &mut ssp as *mut SERVICE_STATUS_PROCESS as *mut u8,
            std::mem::size_of::<SERVICE_STATUS_PROCESS>() as u32,
            &mut needed,
        );
        if ok == 0 {
            return Err(last_error("QueryServiceStatusEx"));
        }
        Ok(ServiceStatus {
            state_code: ssp.dwCurrentState,
            state: state_name(ssp.dwCurrentState),
            pid: ssp.dwProcessId,
            controls_accepted: ssp.dwControlsAccepted,
        })
    }
}

pub fn query_control_access() -> ServiceControlAccess {
    unsafe {
        let Some(scm) = ScHandle::new(OpenSCManagerW(
            std::ptr::null(),
            std::ptr::null(),
            SC_MANAGER_CONNECT,
        )) else {
            return ServiceControlAccess::default();
        };
        let name = wide(SERVICE_NAME);
        let allowed = |access| {
            ScHandle::new(OpenServiceW(
                scm.0,
                name.as_ptr(),
                access | SERVICE_QUERY_STATUS,
            ))
            .is_some()
        };
        ServiceControlAccess {
            start: allowed(SERVICE_START),
            stop: allowed(SERVICE_STOP),
            resume: allowed(SERVICE_PAUSE_CONTINUE),
        }
    }
}

pub fn start_service() -> Result<(), String> {
    unsafe {
        let scm = ScHandle::new(OpenSCManagerW(
            std::ptr::null(),
            std::ptr::null(),
            SC_MANAGER_CONNECT,
        ))
        .ok_or_else(|| last_error("OpenSCManagerW"))?;
        let name = wide(SERVICE_NAME);
        let svc = ScHandle::new(OpenServiceW(
            scm.0,
            name.as_ptr(),
            SERVICE_START | SERVICE_QUERY_STATUS,
        ))
        .ok_or_else(|| last_error("OpenServiceW"))?;
        let ok = StartServiceW(svc.0, 0, std::ptr::null());
        if ok == 0 {
            let code = io::Error::last_os_error().raw_os_error().unwrap_or(0) as u32;
            if code == ERROR_SERVICE_ALREADY_RUNNING {
                return Ok(());
            }
            return Err(last_error_code(code, "StartServiceW"));
        }
        Ok(())
    }
}

pub fn stop_service() -> Result<(), String> {
    unsafe {
        let scm = ScHandle::new(OpenSCManagerW(
            std::ptr::null(),
            std::ptr::null(),
            SC_MANAGER_CONNECT,
        ))
        .ok_or_else(|| last_error("OpenSCManagerW"))?;
        let name = wide(SERVICE_NAME);
        let svc = ScHandle::new(OpenServiceW(
            scm.0,
            name.as_ptr(),
            SERVICE_STOP | SERVICE_QUERY_STATUS,
        ))
        .ok_or_else(|| last_error("OpenServiceW"))?;
        let mut status: SERVICE_STATUS = std::mem::zeroed();
        let ok = ControlService(svc.0, SERVICE_CONTROL_STOP, &mut status);
        if ok == 0 {
            let code = io::Error::last_os_error().raw_os_error().unwrap_or(0) as u32;
            if code == ERROR_SERVICE_NOT_ACTIVE {
                return Ok(());
            }
            return Err(last_error_code(code, "ControlService(stop)"));
        }
        Ok(())
    }
}

/// Снять паузу со службы (SERVICE_CONTROL_CONTINUE). Доступно только в состоянии Paused.
pub fn continue_service() -> Result<(), String> {
    unsafe {
        let scm = ScHandle::new(OpenSCManagerW(
            std::ptr::null(),
            std::ptr::null(),
            SC_MANAGER_CONNECT,
        ))
        .ok_or_else(|| last_error("OpenSCManagerW"))?;
        let name = wide(SERVICE_NAME);
        let svc = ScHandle::new(OpenServiceW(
            scm.0,
            name.as_ptr(),
            SERVICE_PAUSE_CONTINUE | SERVICE_QUERY_STATUS,
        ))
        .ok_or_else(|| last_error("OpenServiceW"))?;
        let mut status: SERVICE_STATUS = std::mem::zeroed();
        let ok = ControlService(svc.0, SERVICE_CONTROL_CONTINUE, &mut status);
        if ok == 0 {
            let code = io::Error::last_os_error().raw_os_error().unwrap_or(0) as u32;
            return Err(last_error_code(code, "ControlService(continue)"));
        }
        Ok(())
    }
}

pub fn restart_service() -> Result<String, String> {
    stop_service()?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    loop {
        match query_status() {
            Ok(s) if s.state_code == SERVICE_STOPPED => break,
            Ok(_) => {}
            Err(e) => return Err(format!("опрос службы при перезапуске: {e}")),
        }
        if std::time::Instant::now() >= deadline {
            return Err("служба не остановилась за 15 с".to_string());
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    start_service()?;
    match query_status() {
        Ok(s) if s.state_code == SERVICE_RUNNING => Ok("служба перезапущена".to_string()),
        Ok(s) => Err(format!(
            "служба не перешла в рабочий режим: {}",
            state_name(s.state_code)
        )),
        Err(e) => Err(format!("опрос службы после запуска: {e}")),
    }
}

pub fn read_registry_string(subkey: &str, value: &str) -> Option<String> {
    read_registry_string_view(subkey, value, 0)
}

pub(crate) fn read_registry_string_view(subkey: &str, value: &str, view: u32) -> Option<String> {
    let sk = wide(subkey);
    let v = wide(value);
    let mut buf = vec![0u16; 2048];
    loop {
        let mut size = (buf.len() * 2) as u32;
        let rc = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                sk.as_ptr(),
                v.as_ptr(),
                RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | view,
                std::ptr::null_mut(),
                buf.as_mut_ptr() as *mut c_void,
                &mut size,
            )
        };
        if rc == ERROR_MORE_DATA {
            let needed = (size as usize).div_ceil(2);
            if needed <= buf.len() || needed > 1024 * 1024 {
                return None;
            }
            buf.resize(needed, 0);
            continue;
        }
        if rc != ERROR_SUCCESS {
            return None;
        }
        let mut len = (size as usize / 2).min(buf.len());
        while len > 0 && buf[len - 1] == 0 {
            len -= 1;
        }
        return Some(String::from_utf16_lossy(&buf[..len]));
    }
}

pub fn read_registry_dword(subkey: &str, value: &str) -> Option<u32> {
    let sk = wide(subkey);
    let v = wide(value);
    let mut data: u32 = 0;
    let mut size: u32 = 4;
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            sk.as_ptr(),
            v.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut data as *mut u32 as *mut c_void,
            &mut size,
        )
    };
    if rc != ERROR_SUCCESS {
        return None;
    }
    Some(data)
}

pub fn service_image_path() -> Option<String> {
    read_registry_string(
        &format!("SYSTEM\\CurrentControlSet\\Services\\{SERVICE_NAME}"),
        "ImagePath",
    )
}

/// Путь файлового лога службы. Окружение GUI-процесса не совпадает с окружением
/// службы (session 0), поэтому источник — только реестр службы.
pub fn log_file_path() -> Option<String> {
    read_registry_string("SOFTWARE\\SdrplayServiceApi", "Log_File").filter(|s| !s.trim().is_empty())
}

/// Путь файлового лога службы по умолчанию (совпадает с константой службы
/// `kDefaultServiceLogPath` в `LogSinkWindows.cpp`).
pub const DEFAULT_LOG_FILE_PATH: &str = r"C:\ProgramData\OpenRSP\logs\service.log";

pub fn default_log_file_path() -> PathBuf {
    PathBuf::from(DEFAULT_LOG_FILE_PATH)
}

/// Гарантирует настройку файлового лога службы: если `Log_File` не задан
/// (или пуст), создаёт каталог по умолчанию и записывает значение в HKLM.
/// Требуются права на запись HKLM (администратор); при отсутствии прав
/// возвращается ошибка — служба продублирует настройку при своём старте.
pub fn ensure_log_file_path() -> Result<String, String> {
    if let Some(p) = log_file_path() {
        return Ok(p);
    }
    let path = default_log_file_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("не удалось создать {}: {e}", parent.display()))?;
    }
    write_registry_log_file(&path)?;
    Ok(path.display().to_string())
}

fn write_registry_log_file(path: &Path) -> Result<(), String> {
    let sk = wide("SOFTWARE\\SdrplayServiceApi");
    let vn = wide("Log_File");
    let value = wide(&path.display().to_string());
    let mut hkey: HKEY = std::ptr::null_mut();
    let rc = unsafe {
        RegCreateKeyExW(
            HKEY_LOCAL_MACHINE,
            sk.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut hkey,
            std::ptr::null_mut(),
        )
    };
    if rc != ERROR_SUCCESS {
        return Err(last_error_code(rc, "RegCreateKeyExW"));
    }
    let rc = unsafe {
        RegSetValueExW(
            hkey,
            vn.as_ptr(),
            0,
            REG_SZ,
            value.as_ptr() as *const u8,
            (value.len() * 2) as u32,
        )
    };
    unsafe {
        RegCloseKey(hkey);
    }
    if rc != ERROR_SUCCESS {
        return Err(last_error_code(rc, "RegSetValueExW"));
    }
    Ok(())
}

pub fn debug_override() -> Option<u32> {
    read_registry_dword("SOFTWARE\\SdrplayServiceApi", "Debug_Override")
}

pub fn notch_config_path() -> PathBuf {
    PathBuf::from(r"C:\ProgramData\OpenRSP\notch.conf")
}
