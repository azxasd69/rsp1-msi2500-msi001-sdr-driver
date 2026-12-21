//! Страницы UI и общий контекст их действий.

pub mod config;
pub mod device;
pub mod hardware;
pub mod logs;
pub mod monitor;
pub mod service;

use std::sync::mpsc::Sender;

use panel_domain::diag::{DiagRequest, LogQuery};
use panel_domain::messages::{ActionCmd, ApiCmd, DiagCmd, MonitorCmd};
use panel_domain::state::PanelState;

use crate::i18n::Language;

pub struct PageContext<'a> {
    pub state: &'a mut PanelState,
    pub lang: Language,
    pub api_tx: &'a Sender<ApiCmd>,
    pub monitor_tx: &'a Sender<MonitorCmd>,
    pub action_tx: &'a Sender<ActionCmd>,
    pub diag_tx: &'a Sender<DiagCmd>,
}

impl PageContext<'_> {
    pub fn refresh_devices(&mut self) {
        if self.state.begin_scan() {
            let _ = self.api_tx.send(ApiCmd::Refresh);
        }
    }

    pub fn select_device(&mut self, serial: String) {
        if let Some(serial) = self.state.begin_select(serial) {
            let _ = self.api_tx.send(ApiCmd::Select(serial));
        }
    }

    pub fn release_device(&mut self) {
        if self.state.begin_release() {
            let _ = self.api_tx.send(ApiCmd::Release);
        }
    }

    pub fn run_action(&mut self, cmd: ActionCmd) {
        if self.state.begin_action() {
            let _ = self.action_tx.send(cmd);
        }
    }

    pub fn refresh_service(&mut self) {
        let _ = self.monitor_tx.send(MonitorCmd::RefreshNow);
    }

    pub fn sync_auto_refresh(&mut self, on: bool) {
        if self.state.set_auto_refresh(on) {
            let _ = self.monitor_tx.send(MonitorCmd::SetAutoRefresh(on));
        }
    }

    /// Отправляет запрос Diag/Control v2 в фоновый воркер.
    pub fn diag_request(&mut self, req: DiagRequest) {
        let _ = self.diag_tx.send(DiagCmd::Request(req));
    }

    pub fn load_config(&mut self) {
        if self.state.config.begin() {
            self.diag_request(DiagRequest::LoadConfig);
        }
    }

    pub fn refresh_monitor(&mut self) {
        if self.state.monitor.begin() {
            let slot = self.state.monitor.selected_slot;
            self.diag_request(DiagRequest::Monitor { slot_id: slot });
        }
    }

    pub fn refresh_logs(&mut self) {
        if self.state.logs.begin() {
            let query = LogQuery {
                after_seq: 0,
                max_records: 64,
                min_level: self.state.logs.min_level,
                component_mask: self.state.logs.component_mask(),
                slot_filter: self.state.logs.slot_filter,
            };
            self.diag_request(DiagRequest::Logs { query });
        }
    }

    /// Разрешить новый запрос журнала не чаще одного раза в `min_interval`.
    pub fn logs_throttle(&mut self, min_interval: std::time::Duration) -> bool {
        if !self.state.logs.can_request(min_interval) {
            return false;
        }
        self.state.logs.mark_requested();
        self.refresh_logs();
        true
    }

    pub fn refresh_audit(&mut self) {
        if self.state.audit.begin() {
            let after = if self.state.audit.entries.is_empty() {
                0
            } else {
                self.state
                    .audit
                    .entries
                    .last()
                    .map(|a| a.seq.saturating_sub(1))
                    .unwrap_or(0)
            };
            self.diag_request(DiagRequest::Audit {
                after_seq: after,
                max_records: 32,
            });
        }
    }

    pub fn api_cmd(&mut self, cmd: ApiCmd) {
        let _ = self.api_tx.send(cmd);
    }
}
