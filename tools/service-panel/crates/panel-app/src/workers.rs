//! Фоновые воркеры: API устройств, монитор службы и управление службой.
//! Воркеры оркестрируют backend-трейты и не содержат UI-логики.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use eframe::egui;

use panel_backend::{DeviceBackend, DiagMonitor, ServiceControl, ServiceMonitor};
use panel_domain::diag::DiagRequest;
use panel_domain::domain::{ServiceSnapshot, SessionSnapshot};
use panel_domain::messages::{
    ActionCmd, ActionEvent, ApiCmd, ApiEvent, DiagCmd, DiagEvent, MonitorCmd,
};

pub fn spawn_api_worker<F>(
    ctx: egui::Context,
    make_backend: F,
) -> (Sender<ApiCmd>, Receiver<ApiEvent>, JoinHandle<()>)
where
    F: FnOnce() -> Box<dyn DeviceBackend> + Send + 'static,
{
    let (cmd_tx, cmd_rx) = mpsc::channel::<ApiCmd>();
    let (ev_tx, ev_rx) = mpsc::channel::<ApiEvent>();
    let handle = thread::spawn(move || {
        let mut backend = make_backend();
        while let Ok(cmd) = cmd_rx.recv() {
            match cmd {
                ApiCmd::Shutdown => break,
                ApiCmd::Refresh => {
                    let result = backend.scan();
                    let dll = backend.dll_path();
                    match result {
                        Ok((ver, devices)) => {
                            let _ = ev_tx.send(ApiEvent::Scanned {
                                dll,
                                version: Some(ver),
                                devices,
                                error: None,
                            });
                        }
                        Err(e) => {
                            let _ = ev_tx.send(ApiEvent::Scanned {
                                dll,
                                version: None,
                                devices: Vec::new(),
                                error: Some(e),
                            });
                        }
                    }
                    ctx.request_repaint();
                }
                ApiCmd::Select(serial) => {
                    match backend.select(&serial) {
                        Ok(info) => {
                            let message = format!("устройство {} открыто в службе", info.serial);
                            let _ = ev_tx.send(ApiEvent::Selected {
                                device: info,
                                message,
                            });
                            // Сразу подтягиваем фактические параметры через GetDeviceParams,
                            // чтобы черновик панели не расходился со стартовыми значениями службы.
                            if let Ok(snap) = backend.session_snapshot() {
                                let _ = ev_tx.send(ApiEvent::Session { result: Ok(snap) });
                            }
                        }
                        Err(e) => {
                            let _ = ev_tx.send(ApiEvent::Error(e));
                        }
                    }
                    ctx.request_repaint();
                }
                ApiCmd::Release => {
                    let ev = match backend.release() {
                        Ok(serial) => ApiEvent::Released {
                            message: format!("устройство {serial} освобождено"),
                        },
                        Err(e) => ApiEvent::Error(e),
                    };
                    let _ = ev_tx.send(ev);
                    ctx.request_repaint();
                }
                ApiCmd::GetParams => {
                    let result = backend
                        .get_params()
                        .map(|p| {
                            let mut snap =
                                backend
                                    .session_snapshot()
                                    .unwrap_or_else(|_| SessionSnapshot {
                                        params: Some(p.clone()),
                                        ..SessionSnapshot::default()
                                    });
                            snap.params = Some(p);
                            snap
                        })
                        .map_err(|e| format!("GetDeviceParams: {e}"));
                    let _ = ev_tx.send(ApiEvent::Session { result });
                    ctx.request_repaint();
                }
                ApiCmd::Init(edit) => {
                    let result = backend.init_stream(&edit).map_err(|e| format!("Init: {e}"));
                    let _ = ev_tx.send(ApiEvent::Session { result });
                    ctx.request_repaint();
                }
                ApiCmd::Update(edit) => {
                    let result = backend
                        .update_params(&edit)
                        .map(|p| {
                            let mut snap = backend
                                .session_snapshot()
                                .unwrap_or_else(|_| SessionSnapshot::default());
                            snap.params = Some(p);
                            snap
                        })
                        .map_err(|e| format!("Update: {e}"));
                    let _ = ev_tx.send(ApiEvent::Session { result });
                    ctx.request_repaint();
                }
                ApiCmd::Uninit => {
                    let result = backend.uninit_stream().map_err(|e| format!("Uninit: {e}"));
                    let _ = ev_tx.send(ApiEvent::Session { result });
                    ctx.request_repaint();
                }
                ApiCmd::SessionStatus => {
                    let result = backend
                        .session_snapshot()
                        .map(|mut s| {
                            s.params = None; // не перезаписывать редактируемый черновик
                            s
                        })
                        .map_err(|e| format!("SessionStatus: {e}"));
                    let _ = ev_tx.send(ApiEvent::Session { result });
                    ctx.request_repaint();
                }
            }
        }
        backend.release_all();
    });
    (cmd_tx, ev_rx, handle)
}

pub fn spawn_monitor_worker<F>(
    ctx: egui::Context,
    make_monitor: F,
) -> (
    Sender<MonitorCmd>,
    Receiver<ServiceSnapshot>,
    JoinHandle<()>,
)
where
    F: FnOnce() -> Box<dyn ServiceMonitor> + Send + 'static,
{
    let (cmd_tx, cmd_rx) = mpsc::channel::<MonitorCmd>();
    let (ev_tx, ev_rx) = mpsc::channel::<ServiceSnapshot>();
    let handle = thread::spawn(move || {
        let mut monitor = make_monitor();
        let mut auto = panel_backend::settings::load().auto_refresh;
        let mut next = Instant::now();
        if !auto {
            let snap = monitor.poll();
            let _ = ev_tx.send(snap);
            ctx.request_repaint();
        }
        loop {
            let timeout = if auto {
                next.saturating_duration_since(Instant::now())
            } else {
                Duration::from_secs(3600)
            };
            let poll = match cmd_rx.recv_timeout(timeout) {
                Ok(MonitorCmd::Shutdown) => break,
                Ok(MonitorCmd::RefreshNow) => true,
                Ok(MonitorCmd::SetAutoRefresh(on)) => {
                    auto = on;
                    let _ = panel_backend::settings::set_auto_refresh(on);
                    if on {
                        next = Instant::now();
                        true
                    } else {
                        false
                    }
                }
                Err(RecvTimeoutError::Timeout) => auto,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            if poll {
                let snap = monitor.poll();
                let _ = ev_tx.send(snap);
                ctx.request_repaint();
                next = Instant::now() + Duration::from_secs(1);
            }
        }
    });
    (cmd_tx, ev_rx, handle)
}

pub fn spawn_diag_worker<F>(
    ctx: egui::Context,
    make_diag: F,
) -> (Sender<DiagCmd>, Receiver<DiagEvent>, JoinHandle<()>)
where
    F: FnOnce() -> Box<dyn DiagMonitor> + Send + 'static,
{
    let (cmd_tx, cmd_rx) = mpsc::channel::<DiagCmd>();
    let (ev_tx, ev_rx) = mpsc::channel::<DiagEvent>();
    let handle = thread::spawn(move || {
        let mut diag = make_diag();
        let mut next = Instant::now();
        loop {
            let timeout = next.saturating_duration_since(Instant::now());
            let poll = match cmd_rx.recv_timeout(timeout) {
                Ok(DiagCmd::Shutdown) => break,
                Ok(DiagCmd::Refresh) => true,
                Ok(DiagCmd::Request(req)) => {
                    let tag = req.tag();
                    let is_apply = matches!(&req, DiagRequest::ApplyConfig(_));
                    let is_reload = matches!(&req, DiagRequest::ReloadNotch);
                    let res = diag.execute(req);
                    let ok = res.is_ok();
                    let _ = ev_tx.send(DiagEvent::Response {
                        tag,
                        result: Box::new(res),
                    });
                    if (is_apply || is_reload) && ok {
                        let reload = diag.execute(DiagRequest::LoadConfig);
                        let _ = ev_tx.send(DiagEvent::Response {
                            tag: DiagRequest::LoadConfig.tag(),
                            result: Box::new(reload),
                        });
                    }
                    ctx.request_repaint();
                    false
                }
                Err(RecvTimeoutError::Timeout) => true,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            if poll {
                let snap = diag.poll();
                let _ = ev_tx.send(DiagEvent::Snapshot(snap));
                ctx.request_repaint();
                next = Instant::now() + Duration::from_secs(1);
            }
        }
    });
    (cmd_tx, ev_rx, handle)
}

fn run_catching(f: impl FnOnce() -> Result<String, String>) -> Result<String, String> {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(r) => r,
        Err(_) => Err("внутренняя ошибка выполнения операции".to_string()),
    }
}

pub fn spawn_action_worker<F>(
    ctx: egui::Context,
    make_control: F,
) -> (Sender<ActionCmd>, Receiver<ActionEvent>, JoinHandle<()>)
where
    F: FnOnce() -> Box<dyn ServiceControl> + Send + 'static,
{
    let (cmd_tx, cmd_rx) = mpsc::channel::<ActionCmd>();
    let (ev_tx, ev_rx) = mpsc::channel::<ActionEvent>();
    let handle = thread::spawn(move || {
        let control = make_control();
        while let Ok(cmd) = cmd_rx.recv() {
            let result = match cmd {
                ActionCmd::Shutdown => break,
                ActionCmd::Start => {
                    run_catching(|| control.start().map(|_| "служба запущена".to_string()))
                }
                ActionCmd::Stop => {
                    run_catching(|| control.stop().map(|_| "служба остановлена".to_string()))
                }
                ActionCmd::Restart => run_catching(|| control.restart()),
                ActionCmd::Continue => run_catching(|| {
                    control
                        .continue_service()
                        .map(|_| "служба продолжена".to_string())
                }),
            };
            let _ = ev_tx.send(ActionEvent::Done(result));
            ctx.request_repaint();
        }
    });
    (cmd_tx, ev_rx, handle)
}
