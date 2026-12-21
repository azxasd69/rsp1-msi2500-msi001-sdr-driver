//! Транспорт named pipe для Diag/Control v2 (Windows, message mode).
//! Синхронный ввод-вывод используется только внутри `DiagIpcActor`/фонового потока.

use std::time::{Duration, Instant};

use super::DiagError;
use crate::diag_ipc::wire::{HEADER_SIZE, SERVER_MAX_PAYLOAD};

#[cfg(windows)]
mod imp {
    use super::*;
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ACCESS_DENIED, ERROR_BROKEN_PIPE, ERROR_FILE_NOT_FOUND,
        ERROR_MORE_DATA, ERROR_PIPE_BUSY, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, ReadFile, WriteFile, FILE_ATTRIBUTE_NORMAL, FILE_READ_ATTRIBUTES,
        FILE_READ_DATA, FILE_WRITE_ATTRIBUTES, FILE_WRITE_DATA, OPEN_EXISTING,
        SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT, SYNCHRONIZE,
    };
    use windows_sys::Win32::System::Pipes::{
        GetNamedPipeServerProcessId, PeekNamedPipe, SetNamedPipeHandleState, WaitNamedPipeW,
        PIPE_READMODE_MESSAGE,
    };

    pub struct PipeTransport {
        handle: HANDLE,
    }

    impl PipeTransport {
        pub fn connect(timeout_ms: u64) -> Result<Self, DiagError> {
            Self::connect_named(super::super::wire::PIPE_NAME, timeout_ms)
        }

        pub fn connect_named(pipe_name: &str, timeout_ms: u64) -> Result<Self, DiagError> {
            let wide: Vec<u16> = pipe_name.encode_utf16().chain(std::iter::once(0)).collect();
            let deadline = Instant::now() + Duration::from_millis(timeout_ms);
            loop {
                let h = unsafe {
                    CreateFileW(
                        wide.as_ptr(),
                        FILE_READ_DATA
                            | FILE_WRITE_DATA
                            | FILE_READ_ATTRIBUTES
                            | FILE_WRITE_ATTRIBUTES
                            | SYNCHRONIZE,
                        0,
                        std::ptr::null(),
                        OPEN_EXISTING,
                        FILE_ATTRIBUTE_NORMAL | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                        std::ptr::null_mut(),
                    )
                };
                if h != INVALID_HANDLE_VALUE && !h.is_null() {
                    if pipe_name == super::super::wire::PIPE_NAME {
                        let mut server_pid = 0;
                        let ok = unsafe { GetNamedPipeServerProcessId(h, &mut server_pid) };
                        let service_pid = crate::scm::query_status().ok().map(|status| status.pid);
                        if ok == 0 || server_pid == 0 || service_pid != Some(server_pid) {
                            unsafe { CloseHandle(h) };
                            return Err(DiagError::Unavailable(
                                "Диагностический канал не принадлежит установленной службе".into(),
                            ));
                        }
                    }
                    let mode = PIPE_READMODE_MESSAGE;
                    let ok = unsafe {
                        SetNamedPipeHandleState(h, &mode, std::ptr::null(), std::ptr::null())
                    };
                    if ok == 0 {
                        let e = last_error();
                        unsafe { CloseHandle(h) };
                        return Err(DiagError::Io(format!(
                            "SetNamedPipeHandleState: {}",
                            win_error(e)
                        )));
                    }
                    return Ok(Self { handle: h });
                }
                let e = last_error();
                match e {
                    ERROR_FILE_NOT_FOUND => {
                        return Err(DiagError::Unavailable(
                            "named pipe OpenRSP.Control.v1 не найден (служба без v2?)".into(),
                        ));
                    }
                    ERROR_ACCESS_DENIED => {
                        return Err(DiagError::Unavailable(
                            "доступ к named pipe OpenRSP.Control.v1 запрещён".into(),
                        ));
                    }
                    ERROR_PIPE_BUSY if Instant::now() < deadline => {
                        let left = deadline.saturating_duration_since(Instant::now());
                        let ms = left.as_millis().min(u32::MAX as u128) as u32;
                        unsafe { WaitNamedPipeW(wide.as_ptr(), ms) };
                        continue;
                    }
                    ERROR_PIPE_BUSY => {
                        return Err(DiagError::Timeout);
                    }
                    _ => {
                        return Err(DiagError::Io(format!("CreateFileW pipe: {}", win_error(e))));
                    }
                }
            }
        }

        pub fn send(&self, data: &[u8]) -> Result<(), DiagError> {
            let mut written = 0u32;
            let ok = unsafe {
                WriteFile(
                    self.handle,
                    data.as_ptr(),
                    data.len() as u32,
                    &mut written,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 {
                return Err(DiagError::Io(format!(
                    "WriteFile pipe: {}",
                    win_error(last_error())
                )));
            }
            if written as usize != data.len() {
                return Err(DiagError::Io(format!(
                    "WriteFile pipe: записано {written} из {}",
                    data.len()
                )));
            }
            Ok(())
        }

        pub fn recv(&self, timeout_ms: u64, max_payload: u32) -> Result<Vec<u8>, DiagError> {
            let deadline = Instant::now() + Duration::from_millis(timeout_ms);
            let cap = HEADER_SIZE + max_payload.min(SERVER_MAX_PAYLOAD) as usize;
            loop {
                let mut avail = 0u32;
                let ok = unsafe {
                    PeekNamedPipe(
                        self.handle,
                        std::ptr::null_mut(),
                        0,
                        std::ptr::null_mut(),
                        &mut avail,
                        std::ptr::null_mut(),
                    )
                };
                if ok == 0 {
                    let e = last_error();
                    if e == ERROR_BROKEN_PIPE {
                        return Err(DiagError::Io("pipe закрыт службой".into()));
                    }
                    return Err(DiagError::Io(format!("PeekNamedPipe: {}", win_error(e))));
                }
                if avail > 0 {
                    // Размер буфера ограничен согласованным max_payload, а не
                    // объёмом очереди pipe (иначе возможна гигантская аллокация).
                    let mut buf = vec![0u8; cap];
                    let mut got = 0u32;
                    let ok = unsafe {
                        ReadFile(
                            self.handle,
                            buf.as_mut_ptr(),
                            buf.len().min(u32::MAX as usize) as u32,
                            &mut got,
                            std::ptr::null_mut(),
                        )
                    };
                    if ok == 0 {
                        let e = last_error();
                        if e == ERROR_MORE_DATA {
                            return Err(DiagError::Protocol(format!(
                                "ответ превышает лимит {} байт",
                                cap
                            )));
                        }
                        return Err(DiagError::Io(format!("ReadFile pipe: {}", win_error(e))));
                    }
                    if got as usize > buf.len() {
                        return Err(DiagError::Protocol("ReadFile вернул больше буфера".into()));
                    }
                    buf.truncate(got as usize);
                    return Ok(buf);
                }
                if Instant::now() >= deadline {
                    return Err(DiagError::Timeout);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }

    impl Drop for PipeTransport {
        fn drop(&mut self) {
            if !self.handle.is_null() && self.handle != INVALID_HANDLE_VALUE {
                unsafe { CloseHandle(self.handle) };
            }
            self.handle = INVALID_HANDLE_VALUE;
        }
    }

    fn last_error() -> u32 {
        unsafe { GetLastError() }
    }

    fn win_error(code: u32) -> String {
        let e = std::io::Error::from_raw_os_error(code as i32);
        format!("{e} ({code})")
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub struct PipeTransport;

    impl PipeTransport {
        pub fn connect(_timeout_ms: u64) -> Result<Self, DiagError> {
            Err(DiagError::Unavailable(
                "Diag/Control v2 поддерживается только в Windows".into(),
            ))
        }

        pub fn connect_named(_pipe_name: &str, _timeout_ms: u64) -> Result<Self, DiagError> {
            Self::connect(_timeout_ms)
        }

        pub fn send(&self, _data: &[u8]) -> Result<(), DiagError> {
            Err(DiagError::Unavailable("windows only".into()))
        }

        pub fn recv(&self, _timeout_ms: u64, _max_payload: u32) -> Result<Vec<u8>, DiagError> {
            Err(DiagError::Unavailable("windows only".into()))
        }
    }
}

pub use imp::PipeTransport;
