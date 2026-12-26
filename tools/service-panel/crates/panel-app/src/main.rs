#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod app;
mod workers;

use std::process::ExitCode;

fn main() -> ExitCode {
    if std::env::args().any(|a| a == "--selftest") {
        #[cfg(windows)]
        attach_parent_console();
        return selftest();
    }
    let saved = panel_backend::settings::load();
    let size = if saved.window_w >= 920.0
        && saved.window_h >= 600.0
        && saved.window_w <= 2400.0
        && saved.window_h <= 1400.0
    {
        [saved.window_w, saved.window_h]
    } else {
        [1180.0, 820.0]
    };
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size(size)
            .with_min_inner_size([920.0, 600.0])
            .with_icon(window_icon()),
        ..Default::default()
    };
    let title = panel_ui::i18n::Language::parse(&saved.language).window_title();
    match eframe::run_native(
        title,
        options,
        Box::new(|cc| Ok(Box::new(app::PanelApp::new(cc)))),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Ошибка GUI: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn attach_parent_console() {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Console::{
        AttachConsole, GetStdHandle, ATTACH_PARENT_PROCESS, STD_OUTPUT_HANDLE,
    };
    unsafe {
        let output = GetStdHandle(STD_OUTPUT_HANDLE);
        if output.is_null() || output == INVALID_HANDLE_VALUE {
            // Attach only to an existing parent console; a GUI launch never creates one.
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

fn window_icon() -> std::sync::Arc<eframe::egui::viewport::IconData> {
    const W: u32 = 256;
    const H: u32 = 256;
    const BYTES: &[u8] = include_bytes!("../assets/icon.rgba");
    let rgba = if BYTES.len() == (W * H * 4) as usize {
        BYTES.to_vec()
    } else {
        Vec::new()
    };
    std::sync::Arc::new(eframe::egui::viewport::IconData {
        rgba,
        width: W,
        height: H,
    })
}

fn selftest() -> ExitCode {
    use panel_backend::diag_ipc::SystemDiagMonitor;
    use panel_backend::scm;
    use panel_backend::sdrplay_api::Api;
    use panel_backend::DiagMonitor;
    use panel_domain::capabilities::ServiceMode;

    println!("== RSP service panel self-test ==");
    let mut diag_monitor = SystemDiagMonitor::new();
    let diag = DiagMonitor::poll(&mut diag_monitor);
    let mode = match diag.mode {
        ServiceMode::Enhanced => "Enhanced",
        ServiceMode::Compatibility => "Compatibility",
        ServiceMode::Reconnecting => "Reconnecting",
        ServiceMode::Degraded => "Degraded",
        ServiceMode::Connecting => "Connecting",
    };
    println!(
        "diag v2: mode={mode} service={:?} caps=0x{:x} policy=L{} reason={:?}",
        diag.service_version,
        diag.capabilities.service_caps.raw(),
        diag.capabilities.policy_level,
        diag.reason
    );
    let mut ok = true;
    match scm::query_status() {
        Ok(s) => println!(
            "service: {} (state={}, pid={}, controls=0x{:x})",
            s.state, s.state_code, s.pid, s.controls_accepted
        ),
        Err(e) => {
            println!("service: ERROR {e}");
            ok = false;
        }
    }
    if let Some(p) = scm::service_image_path() {
        println!("service image: {p}");
    }
    println!(
        "log file: {}",
        scm::log_file_path().unwrap_or_else(|| "(не настроен)".into())
    );
    println!("debug override: {:?}", scm::debug_override());
    let notch = scm::notch_config_path();
    println!(
        "notch config: {} (exists={})",
        notch.display(),
        notch.exists()
    );

    let mut dll = std::path::PathBuf::new();
    let mut api = match Api::load_installed(&mut dll) {
        Ok(a) => a,
        Err(e) => {
            println!("api load: ERROR {e}");
            return ExitCode::FAILURE;
        }
    };
    println!("api dll: {}", dll.display());
    if let Err(e) = api.open() {
        println!("api open: ERROR {e}");
        return ExitCode::FAILURE;
    }
    match api.api_version() {
        Ok(v) => println!("api version: {v:.2}"),
        Err(e) => {
            println!("api version: ERROR {e}");
            ok = false;
        }
    }
    match api.get_devices() {
        Ok(devs) => {
            println!("devices: {}", devs.len());
            for (i, d) in devs.iter().enumerate() {
                println!(
                    "  [{i}] serial={} hwVer={} ({}) tuner={} duoMode={} valid={}",
                    d.serial(),
                    d.hw_ver,
                    d.model(),
                    d.tuner_name(),
                    d.rsp_duo_mode,
                    d.valid
                );
            }
        }
        Err(e) => {
            println!("get devices: ERROR {e}");
            ok = false;
        }
    }
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
