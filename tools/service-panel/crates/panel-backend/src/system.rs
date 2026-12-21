//! Продакшн-реализации трейтов backend поверх SCM/реестра/файлов.

use std::path::Path;

use crate::host::HostSampler;
use crate::logs::{self, LogTailer};
use crate::{scm, ServiceControl, ServiceMonitor};
use panel_domain::domain::ServiceSnapshot;

pub struct SystemServiceControl;

impl ServiceControl for SystemServiceControl {
    fn start(&self) -> Result<(), String> {
        scm::start_service()
    }

    fn stop(&self) -> Result<(), String> {
        scm::stop_service()
    }

    fn restart(&self) -> Result<String, String> {
        scm::restart_service()
    }

    fn continue_service(&self) -> Result<(), String> {
        scm::continue_service()
    }
}

pub struct SystemMonitor {
    tailer: LogTailer,
    host: HostSampler,
}

impl SystemMonitor {
    pub fn new() -> Self {
        Self {
            tailer: LogTailer::new(400),
            host: HostSampler::new(),
        }
    }
}

impl Default for SystemMonitor {
    fn default() -> Self {
        Self::new()
    }
}

impl ServiceMonitor for SystemMonitor {
    fn poll(&mut self) -> ServiceSnapshot {
        let status = scm::query_status();
        let image = scm::service_image_path();
        let image_size = image
            .as_deref()
            .map(|p| p.trim_matches('"'))
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|m| m.len());
        let debug_override = scm::debug_override();
        let log_path = scm::log_file_path();

        let npath = scm::notch_config_path();
        let notch_path = npath.display().to_string();
        let notch_preview = logs::read_head_lines(&npath, 30);

        let (log_lines, log_error) = match log_path.as_deref().filter(|p| !p.is_empty()) {
            Some(p) => match self.tailer.refresh(Path::new(p)) {
                Ok(()) => (self.tailer.lines().to_vec(), None),
                Err(e) => {
                    self.tailer.clear();
                    (Vec::new(), Some(e))
                }
            },
            None => {
                self.tailer.clear();
                (
                    Vec::new(),
                    Some(
                        "Файловый лог службы не настроен. Задайте \
                         HKLM\\SOFTWARE\\SdrplayServiceApi\\Log_File \
                         (или SDRPLAY_LOG_FILE в окружении службы) и перезапустите службу."
                            .to_string(),
                    ),
                )
            }
        };
        let diag_lines = logs::interesting_diag_lines(&log_lines, 80);
        let host = self.host.sample();
        ServiceSnapshot {
            status,
            image,
            image_size,
            log_path,
            debug_override,
            notch_path,
            notch_preview,
            log_lines,
            diag_lines,
            log_error,
            host,
        }
    }
}
