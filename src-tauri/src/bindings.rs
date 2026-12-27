use serde::{Deserialize, Serialize};
#[cfg(test)]
use specta_typescript::Typescript;
use tauri_specta::{collect_commands, Builder, ErrorHandlingMode};

/// Transparent `u64` wrapper serialized as a JSON number and exported to TypeScript as `number`.
/// Safe for monotonic session IDs, millisecond timestamps, and byte counts (< 2^53).
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct JsU64(pub u64);

impl From<u64> for JsU64 {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<JsU64> for u64 {
    fn from(value: JsU64) -> Self {
        value.0
    }
}

impl specta::Type for JsU64 {
    fn definition(types: &mut specta::Types) -> specta::datatype::DataType {
        <specta_typescript::Number as specta::Type>::definition(types)
    }
}

/// Transparent `f64` wrapper exported to TypeScript as `number` (finite floats only).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct JsF64(pub f64);

impl From<f64> for JsF64 {
    fn from(value: f64) -> Self {
        Self(value)
    }
}

impl From<JsF64> for f64 {
    fn from(value: JsF64) -> Self {
        value.0
    }
}

impl specta::Type for JsF64 {
    fn definition(types: &mut specta::Types) -> specta::datatype::DataType {
        <specta_typescript::Number as specta::Type>::definition(types)
    }
}

/// Transparent dynamic JSON wrapper exported to TypeScript as `unknown`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct JsJson(pub serde_json::Value);

impl From<serde_json::Value> for JsJson {
    fn from(value: serde_json::Value) -> Self {
        Self(value)
    }
}

impl From<JsJson> for serde_json::Value {
    fn from(value: JsJson) -> Self {
        value.0
    }
}

impl specta::Type for JsJson {
    fn definition(types: &mut specta::Types) -> specta::datatype::DataType {
        <specta_typescript::Unknown as specta::Type>::definition(types)
    }
}

pub fn builder() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .error_handling(ErrorHandlingMode::Throw)
        .typ::<crate::types::TelemetryFrame>()
        .typ::<crate::types::ConsoleEvent>()
        .typ::<crate::types::DisconnectedEvent>()
        .typ::<crate::gamebox::GameBoxEvent>()
        .typ::<crate::nfc::NfcEvent>()
        .commands(collect_commands![
            crate::desktop::desktop_enter_background,
            crate::desktop::desktop_save_preferences,
            crate::desktop::storage_api::user_config_status,
            crate::desktop::storage_api::user_config_get,
            crate::desktop::storage_api::user_config_set,
            crate::desktop::storage_api::user_config_import,
            crate::desktop::storage_api::user_config_retry,
            crate::desktop::storage_api::user_config_reset,
            crate::desktop::storage_api::user_config_flush,
            crate::desktop::lifecycle::desktop_ui_ready,
            crate::desktop::lifecycle::desktop_complete_close,
            crate::desktop::lifecycle::desktop_cancel_close,
            crate::pc_monitor::pc_monitor_start,
            crate::pc_monitor::pc_monitor_stop,
            crate::pc_monitor::pc_monitor_snapshot,
            crate::pc_monitor::pc_monitor_devices,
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
            crate::firmware_image::gamebox_inspect_firmware,
            crate::firmware_usb::firmware_usb_support,
            crate::firmware_usb::firmware_install_usb_support,
            crate::commands::list_serial_ports,
            crate::foc::foc_connect,
            crate::foc::foc_listen,
            crate::foc::foc_snapshot,
            crate::foc::foc_action,
            crate::foc::foc_stop,
            crate::foc::foc_release,
            crate::knob::knob_bracelet_window,
            crate::knob::knob_bracelet_set_mode,
            crate::knob::knob_bracelet_start_dragging,
            crate::knob::knob_bracelet_close,
            crate::knob::knob_connect,
            crate::knob::knob_disconnect,
            crate::knob::knob_snapshot,
            crate::knob::knob_status,
            crate::knob::knob_command,
            crate::knob::knob_configure,
            crate::knob::knob_wheel_configure,
            crate::knob::knob_calibrate,
            crate::knob::knob_apply_preset,
            crate::knob::knob_reference_defaults,
            crate::commands::scan_bluetooth_devices,
            crate::commands::connect_device,
            crate::commands::disconnect_device,
            crate::commands::send_text_command,
            crate::commands::send_motion_target,
            crate::commands::save_motion_parameters,
            crate::commands::cancel_save_motion_parameters,
            crate::commands::set_telemetry,
            crate::commands::connection_snapshot,
            crate::commands::device_capabilities,
            crate::kinematics::leg_kinematics_profile,
            crate::kinematics::leg_kinematics_solve,
            crate::commands::gamebox_connect,
            crate::commands::gamebox_disconnect,
            crate::commands::gamebox_snapshot,
            crate::commands::nfc_connect,
            crate::commands::nfc_disconnect,
            crate::commands::nfc_snapshot,
            crate::commands::nfc_cancel,
            crate::commands::nfc_read_card,
            crate::commands::nfc_write_card,
            crate::nfc_diff::nfc_compare_dumps,
            crate::commands::sticks3_connect,
            crate::commands::sticks3_disconnect,
            crate::commands::sticks3_snapshot,
            crate::commands::sticks3_refresh,
            crate::commands::sticks3_execute,
            crate::commands::sticks3_scan_wifi,
            crate::commands::sticks3_scan_ble,
            crate::commands::sticks3_ble_services,
            crate::commands::pet_connect,
            crate::commands::pet_disconnect,
            crate::commands::pet_snapshot,
            crate::commands::pet_command,
            crate::deskpet::pet_preset,
            crate::deskpet::pet_validate_project,
            crate::deskpet::pet_encode_package,
            crate::deskpet::pet_cancel_upload,
            crate::deskpet::pet_upload,
            crate::c3_ota::c3_ota_inspect,
            crate::c3_ota::c3_ota_status,
            crate::c3_ota::c3_ota_install,
            crate::c3_ota::c3_ota_cancel,
            crate::c3_ble_ota::c3_ble_scan,
            crate::c3_ble_ota::c3_ble_status,
            crate::c3_ble_ota::c3_ble_install,
            crate::c3_ble_ota::c3_ble_cancel,
            crate::sticks3_network::sticks3_network_discover,
            crate::sticks3_network::sticks3_network_probe,
        ])
}

#[cfg(test)]
pub fn typescript_exporter() -> Typescript {
    Typescript::default().header("// Auto-generated by tauri-specta. Do not edit manually.\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn typescript_bindings_are_up_to_date() {
        let bindings_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../src/bindings.ts");
        let builder = builder();
        if std::env::var_os("EXPORT_BINDINGS").is_some() {
            builder
                .export(typescript_exporter(), &bindings_path)
                .expect("failed to export TypeScript bindings");
            return;
        }
        let temp_path =
            std::env::temp_dir().join(format!("wl1-studio-bindings-{}.ts", std::process::id()));
        builder
            .export(typescript_exporter(), &temp_path)
            .expect("failed to render TypeScript bindings");
        let generated =
            std::fs::read_to_string(&temp_path).expect("failed to read generated bindings");
        let _ = std::fs::remove_file(&temp_path);
        let existing = std::fs::read_to_string(&bindings_path).unwrap_or_default();
        assert_eq!(
            existing.replace("\r\n", "\n"),
            generated.replace("\r\n", "\n"),
            "src/bindings.ts is out of date. Run: EXPORT_BINDINGS=1 cargo test --manifest-path src-tauri/Cargo.toml typescript_bindings_are_up_to_date"
        );
    }
}
