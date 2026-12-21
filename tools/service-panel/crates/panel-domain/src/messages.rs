//! Сообщения между UI-потоком и фоновыми воркерами.

use crate::capabilities::ConnectionSnapshot;
use crate::diag::{DiagRequest, DiagResponse, DiagTag};
use crate::domain::{DeviceInfo, DeviceParamsEdit, SessionSnapshot};

pub enum ApiCmd {
    Refresh,
    Select(String),
    Release,
    GetParams,
    Init(DeviceParamsEdit),
    Update(DeviceParamsEdit),
    Uninit,
    SessionStatus,
    Shutdown,
}

pub enum ApiEvent {
    Scanned {
        dll: String,
        version: Option<f32>,
        devices: Vec<DeviceInfo>,
        error: Option<String>,
    },
    Selected {
        device: DeviceInfo,
        message: String,
    },
    Released {
        message: String,
    },
    Error(String),
    Session {
        result: Result<SessionSnapshot, String>,
    },
}

pub enum MonitorCmd {
    RefreshNow,
    SetAutoRefresh(bool),
    Shutdown,
}

pub enum ActionCmd {
    Start,
    Stop,
    Restart,
    Continue,
    Shutdown,
}

pub enum ActionEvent {
    Done(Result<String, String>),
}

pub enum DiagCmd {
    Refresh,
    Request(DiagRequest),
    Shutdown,
}

pub enum DiagEvent {
    Snapshot(ConnectionSnapshot),
    Response {
        tag: DiagTag,
        result: Box<Result<DiagResponse, String>>,
    },
}
