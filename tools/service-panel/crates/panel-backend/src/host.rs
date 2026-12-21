//! Сбор показателей хоста (CPU, физическая память) средствами Windows.
//!
//! Загрузка CPU считается по разнице накопительных счётчиков `GetSystemTimes`
//! между двумя опросами, поэтому первый снимок возвращает `None`, а после
//! интервала опроса (обычно ~1 с) появляется актуальный процент.

use panel_domain::domain::HostState;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CpuTimes {
    pub idle: u64,
    pub kernel: u64,
    pub user: u64,
}

/// Доля занятого времени CPU между двумя замерами, %.
/// `kernel` в Windows уже включает `idle`.
pub fn cpu_percent(prev: CpuTimes, cur: CpuTimes) -> Option<f32> {
    if cur.idle < prev.idle || cur.kernel < prev.kernel || cur.user < prev.user {
        return None;
    }
    let idle = cur.idle - prev.idle;
    let total = (cur.kernel - prev.kernel) + (cur.user - prev.user);
    if total == 0 {
        return None;
    }
    let busy = total.saturating_sub(idle);
    Some(((busy as f64 * 100.0 / total as f64).clamp(0.0, 100.0)) as f32)
}

#[derive(Default)]
pub struct HostSampler {
    prev_cpu: Option<CpuTimes>,
}

impl HostSampler {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn sample(&mut self) -> HostState {
        #[cfg(windows)]
        {
            self.sample_windows()
        }
        #[cfg(not(windows))]
        {
            HostState {
                error: Some("Показатели хоста доступны только в Windows".to_string()),
                ..HostState::default()
            }
        }
    }

    #[cfg(windows)]
    fn sample_windows(&mut self) -> HostState {
        use std::mem::zeroed;

        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::SystemInformation::{
            GetSystemInfo, GlobalMemoryStatusEx, MEMORYSTATUSEX, SYSTEM_INFO,
        };
        use windows_sys::Win32::System::Threading::GetSystemTimes;

        let mut error = None;

        let times = unsafe {
            let (mut idle, mut kernel, mut user): (FILETIME, FILETIME, FILETIME) =
                (zeroed(), zeroed(), zeroed());
            if GetSystemTimes(&mut idle, &mut kernel, &mut user) != 0 {
                Some(CpuTimes {
                    idle: filetime_to_u64(idle),
                    kernel: filetime_to_u64(kernel),
                    user: filetime_to_u64(user),
                })
            } else {
                error = Some(format!(
                    "GetSystemTimes: {}",
                    std::io::Error::last_os_error()
                ));
                None
            }
        };

        let cpu_percent = match (self.prev_cpu, times) {
            (Some(prev), Some(cur)) => cpu_percent(prev, cur),
            _ => None,
        };
        if times.is_some() {
            self.prev_cpu = times;
        }

        let (memory_total_bytes, memory_available_bytes) = unsafe {
            let mut mem: MEMORYSTATUSEX = zeroed();
            mem.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
            if GlobalMemoryStatusEx(&mut mem) != 0 {
                (mem.ullTotalPhys, mem.ullAvailPhys)
            } else {
                error.get_or_insert_with(|| {
                    format!("GlobalMemoryStatusEx: {}", std::io::Error::last_os_error())
                });
                (0, 0)
            }
        };

        let logical_cpus = unsafe {
            let mut info: SYSTEM_INFO = zeroed();
            GetSystemInfo(&mut info);
            info.dwNumberOfProcessors
        };

        HostState {
            cpu_percent,
            logical_cpus,
            memory_total_bytes,
            memory_available_bytes,
            error,
        }
    }
}

#[cfg(windows)]
fn filetime_to_u64(ft: windows_sys::Win32::Foundation::FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn times(idle: u64, kernel: u64, user: u64) -> CpuTimes {
        CpuTimes { idle, kernel, user }
    }

    #[test]
    fn cpu_percent_uses_busy_delta() {
        // kernel включает idle: total = 60 + 40 = 100, idle = 50 -> busy 50%.
        let p = cpu_percent(times(100, 200, 100), times(150, 260, 140));
        assert_eq!(p, Some(50.0));
    }

    #[test]
    fn cpu_percent_is_none_for_zero_delta_and_counter_reset() {
        let p = times(100, 200, 100);
        assert_eq!(cpu_percent(p, p), None);
        assert_eq!(cpu_percent(p, times(99, 210, 110)), None);
    }

    #[test]
    fn cpu_percent_is_clamped() {
        // idle не может превышать total, но clamp защищает от аномалий.
        assert_eq!(cpu_percent(times(0, 0, 0), times(100, 50, 50)), Some(0.0));
        assert_eq!(cpu_percent(times(0, 0, 0), times(0, 100, 0)), Some(100.0));
    }
}
