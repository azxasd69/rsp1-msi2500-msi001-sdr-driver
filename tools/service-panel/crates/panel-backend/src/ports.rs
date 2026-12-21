//! Порты backend-слоя: контракты, не зависящие от конкретной ОС/FFI реализации.

use panel_domain::capabilities::ConnectionSnapshot;
use panel_domain::diag::{DiagRequest, DiagResponse};
use panel_domain::domain::{DeviceInfo, DeviceParamsEdit, ServiceSnapshot, SessionSnapshot};

/// Операции с устройствами через sdrplay_api.dll (или fake в тестах).
pub trait DeviceBackend {
    fn dll_path(&self) -> String;
    fn scan(&mut self) -> Result<(f32, Vec<DeviceInfo>), String>;
    fn select(&mut self, serial: &str) -> Result<DeviceInfo, String>;
    fn release(&mut self) -> Result<String, String>;
    fn release_all(&mut self);

    /// L2: текущие параметры приёма выбранного устройства.
    fn get_params(&mut self) -> Result<panel_domain::diag::DeviceParamsView, String> {
        Err("L2: получение параметров не поддерживается".to_string())
    }
    /// L2: записать параметры в устройство и применить через Update (diff reason-биты).
    fn update_params(
        &mut self,
        _edit: &DeviceParamsEdit,
    ) -> Result<panel_domain::diag::DeviceParamsView, String> {
        Err("L2: обновление параметров не поддерживается".to_string())
    }
    /// L2: Init с колбэками (запуск потока).
    fn init_stream(&mut self, _edit: &DeviceParamsEdit) -> Result<SessionSnapshot, String> {
        Err("L2: Init не поддерживается".to_string())
    }
    /// L2: Uninit (остановка потока).
    fn uninit_stream(&mut self) -> Result<SessionSnapshot, String> {
        Err("L2: Uninit не поддерживается".to_string())
    }
    /// L2: снимок сессии (параметры, счётчики колбэков, события).
    fn session_snapshot(&mut self) -> Result<SessionSnapshot, String> {
        Err("L2: сессия недоступна".to_string())
    }
}

/// Источник диагностического снимка службы (SCM, реестр, лог, конфиг).
pub trait ServiceMonitor {
    fn poll(&mut self) -> ServiceSnapshot;
}

/// Управление службой (SCM).
pub trait ServiceControl {
    fn start(&self) -> Result<(), String>;
    fn stop(&self) -> Result<(), String>;
    fn restart(&self) -> Result<String, String>;
    /// Снять паузу со службы (SERVICE_CONTROL_CONTINUE).
    fn continue_service(&self) -> Result<(), String> {
        Err("SCM: continue не поддерживается".to_string())
    }
}

/// Источник состояния диагностического канала v2 (Enhanced/Compatibility/reconnect)
/// и исполнитель запросов v2 (L0/L1/L3, конфигурация).
pub trait DiagMonitor {
    fn poll(&mut self) -> ConnectionSnapshot;
    fn execute(&mut self, req: DiagRequest) -> Result<DiagResponse, String>;
}
