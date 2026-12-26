//! Backend-слой: порты и адаптеры к Windows/API/IPC.

pub mod diag_ipc;
pub mod export;
pub mod host;
mod install_security;
pub mod logs;
pub mod ports;
pub mod scm;
pub mod sdrplay_api;
pub mod settings;
pub mod system;

pub use ports::{DeviceBackend, DiagMonitor, ServiceControl, ServiceMonitor};
