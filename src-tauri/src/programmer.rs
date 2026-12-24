//! Standalone build. Only the firmware commands are exposed to its WebView.
use tauri::{AppHandle, Manager};

use crate::firmware::FirmwareState;

pub const APP_ID: &str = "io.github.wl1.programmer";

pub fn is_standalone(app: &AppHandle) -> bool {
    app.config().identifier == APP_ID
}

pub fn run(context: tauri::Context<tauri::Wry>) {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("programmer") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .manage(FirmwareState::default())
        .invoke_handler(tauri::generate_handler![
            crate::firmware::firmware_status,
            crate::firmware::firmware_list_probes,
            crate::firmware_target::firmware_target_families,
            crate::firmware::firmware_inspect,
            crate::firmware::firmware_read,
            crate::firmware::firmware_identify,
            crate::firmware::firmware_verify,
            crate::firmware::firmware_reset,
            crate::firmware::firmware_erase,
            crate::firmware::firmware_flash,
            crate::firmware_usb::firmware_usb_support,
            crate::firmware_usb::firmware_install_usb_support,
        ])
        .build(context)
        .expect("单片机烧录器初始化失败")
        .run(|app, event| match event {
            tauri::RunEvent::WindowEvent {
                event: tauri::WindowEvent::CloseRequested { api, .. },
                ..
            } if app.state::<FirmwareState>().snapshot().busy => api.prevent_close(),
            tauri::RunEvent::ExitRequested { api, .. }
                if app.state::<FirmwareState>().snapshot().busy =>
            {
                api.prevent_exit()
            }
            _ => {}
        });
}
