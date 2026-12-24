use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use specta::Type;

pub const MAX_KNOB_CURRENT: f64 = 4.5;
pub const MAX_KNOB_STRENGTH: f64 = 1000.0;
pub const MAX_REQUEST_BYTES: usize = 1900;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum KnobOp {
    Status,
    Configure,
    Calibrate,
    CalibrateCogging,
    Enable,
    Disable,
    Clear,
    Zero,
    Pulse,
    Save,
    WheelEnable,
    WheelDisable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum KnobSimpleOp {
    CalibrateCogging,
    Enable,
    Disable,
    Clear,
    Zero,
    Pulse,
    Save,
    WheelEnable,
    WheelDisable,
}

impl KnobSimpleOp {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CalibrateCogging => "calibrate_cogging",
            Self::Enable => "enable",
            Self::Disable => "disable",
            Self::Clear => "clear",
            Self::Zero => "zero",
            Self::Pulse => "pulse",
            Self::Save => "save",
            Self::WheelEnable => "wheel_enable",
            Self::WheelDisable => "wheel_disable",
        }
    }
}

impl From<KnobSimpleOp> for KnobOp {
    fn from(op: KnobSimpleOp) -> Self {
        match op {
            KnobSimpleOp::CalibrateCogging => Self::CalibrateCogging,
            KnobSimpleOp::Enable => Self::Enable,
            KnobSimpleOp::Disable => Self::Disable,
            KnobSimpleOp::Clear => Self::Clear,
            KnobSimpleOp::Zero => Self::Zero,
            KnobSimpleOp::Pulse => Self::Pulse,
            KnobSimpleOp::Save => Self::Save,
            KnobSimpleOp::WheelEnable => Self::WheelEnable,
            KnobSimpleOp::WheelDisable => Self::WheelDisable,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum KnobRunState {
    Idle,
    Offsets,
    Align,
    Sweep,
    Settle,
    Active,
    Fault,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum KnobTransportKind {
    UsbSerialJtag,
    UsbOtgCdc,
    Uart0,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct KnobCoggingConfig {
    pub enabled: bool,
    pub static_enabled: bool,
    pub mode_mask: u32,
    #[specta(type = specta_typescript::Number)]
    pub gain: f64,
    #[specta(type = specta_typescript::Number)]
    pub current_limit: f64,
}

/// The accepted table survives a rejected or cancelled calibration attempt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct KnobCoggingTelemetry {
    pub valid: bool,
    pub active: bool,
    pub points: u16,
    #[specta(type = specta_typescript::Number)]
    pub current: f64,
    #[specta(type = specta_typescript::Number)]
    pub peak: f64,
    #[specta(type = [specta_typescript::Number; 2])]
    pub speed_rms_off: [f64; 2],
    #[specta(type = [specta_typescript::Number; 2])]
    pub speed_rms_on: [f64; 2],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct KnobCoggingReport {
    pub stage: String,
    pub error: String,
    pub busy: bool,
    pub passed: bool,
    pub cancelled: bool,
    pub pass: u16,
    pub passes: u16,
    #[specta(type = specta_typescript::Number)]
    pub progress: f64,
    #[specta(type = specta_typescript::Number)]
    pub elapsed_s: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct KnobFrictionlessConfig {
    #[specta(type = specta_typescript::Number)]
    pub friction: f64,
    #[specta(type = specta_typescript::Number)]
    pub viscous: f64,
    #[specta(type = specta_typescript::Number)]
    pub scale: f64,
    #[specta(type = specta_typescript::Number)]
    pub hold_kp: f64,
    #[specta(type = specta_typescript::Number)]
    pub hold_ki: f64,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[specta(skip)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct KnobReferenceModeConfig {
    pub bounded: bool,
    pub position: i32,
    pub min_position: i32,
    pub max_position: i32,
    #[specta(type = specta_typescript::Number)]
    pub width: f64,
    #[specta(type = specta_typescript::Number)]
    pub endstop: f64,
    #[specta(type = specta_typescript::Number)]
    pub snap: f64,
    #[specta(type = specta_typescript::Number)]
    pub bias: f64,
    #[specta(type = specta_typescript::Number)]
    pub strength: f64,
    #[specta(type = specta_typescript::Number)]
    pub damping: f64,
    #[specta(type = specta_typescript::Number)]
    pub scale: f64,
    #[specta(type = specta_typescript::Number)]
    pub friction: f64,
    #[specta(type = specta_typescript::Number)]
    pub click: f64,
    pub magnetic_positions: Vec<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub endstop_damping: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub click_enabled: Option<bool>,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[specta(skip)]
    pub extra: BTreeMap<String, Value>,
}

pub type KnobReferenceModes = BTreeMap<String, KnobReferenceModeConfig>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct KnobConfig {
    #[specta(type = specta_typescript::Number)]
    pub bus_voltage: f64,
    #[specta(type = specta_typescript::Number)]
    pub sense_gain: f64,
    #[specta(type = specta_typescript::Number)]
    pub current_limit: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub voltage_limit: Option<f64>,
    #[specta(type = specta_typescript::Number)]
    pub current_kp: f64,
    #[specta(type = specta_typescript::Number)]
    pub current_ki: f64,
    #[specta(type = specta_typescript::Number)]
    pub width: f64,
    #[specta(type = specta_typescript::Number)]
    pub strength: f64,
    #[specta(type = specta_typescript::Number)]
    pub endstop: f64,
    #[specta(type = specta_typescript::Number)]
    pub damping: f64,
    #[specta(type = specta_typescript::Number)]
    pub snap: f64,
    pub min_position: i32,
    pub max_position: i32,
    pub mode: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cogging: Option<KnobCoggingConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frictionless: Option<KnobFrictionlessConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_modes: Option<KnobReferenceModes>,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[specta(skip)]
    pub extra: BTreeMap<String, Value>,
}

impl Default for KnobConfig {
    fn default() -> Self {
        Self {
            bus_voltage: 11.62,
            sense_gain: 0.15,
            current_limit: 0.8,
            voltage_limit: None,
            current_kp: 0.4,
            current_ki: 200.0,
            width: std::f64::consts::PI / 18.0,
            strength: 20.0,
            endstop: 8.0,
            damping: 0.003,
            snap: 0.55,
            min_position: 0,
            max_position: 11,
            mode: 1,
            cogging: None,
            frictionless: None,
            reference_modes: None,
            extra: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct KnobFrictionlessTelemetry {
    pub phase: u8,
    #[specta(type = specta_typescript::Number)]
    pub reference: f64,
    #[specta(type = specta_typescript::Number)]
    pub correction: f64,
    #[specta(type = specta_typescript::Number)]
    pub feedforward: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle_compensation: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct KnobWheelConfig {
    #[specta(type = specta_typescript::Number)]
    pub gain: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum KnobWheelOutputMode {
    Touchpad,
    Wheel,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct KnobUsbWheel {
    pub supported: bool,
    pub enabled: bool,
    pub mounted: bool,
    pub suspended: bool,
    pub ready: bool,
    #[specta(type = specta_typescript::Number)]
    pub steps_per_turn: f64,
    pub reports: u32,
    // Raw HID units, not traditional wheel ticks; resolution can change at runtime.
    pub steps: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub high_resolution_supported: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution_multiplier: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_mode: Option<KnobWheelOutputMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub touchpad_units_per_turn: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub gain: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub gain_min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub gain_max: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct KnobCalibration {
    pub valid: bool,
    pub direction: i8,
    pub pole_pairs: u8,
    #[specta(type = specta_typescript::Number)]
    pub electrical_zero: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct KnobCalibrationQuality {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    pub verified: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase_check_passed: Option<bool>,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[specta(skip)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct KnobCalibrationReport {
    pub stage: String,
    pub error: String,
    pub passed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cancelled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub elapsed_s: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub mechanical_range: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub mechanical_range_limit: Option<f64>,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[specta(skip)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct KnobCurrentObserver {
    pub mode: String,
    pub valid: bool,
    pub used: bool,
    #[specta(type = specta_typescript::Number)]
    pub id: f64,
    #[specta(type = specta_typescript::Number)]
    pub iq: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub common_a: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updates: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub downweighted: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mismatches: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_limited: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery_limited: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct KnobDetentLimits {
    #[specta(type = specta_typescript::Number)]
    pub speed: f64,
    #[specta(type = specta_typescript::Number)]
    pub current_limit: f64,
    #[specta(type = specta_typescript::Number)]
    pub strength_limit: f64,
    #[specta(type = specta_typescript::Number)]
    pub damping_floor: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub spring_limit: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub reversal_speed: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct KnobFaultMotion {
    #[specta(type = specta_typescript::Number)]
    pub angle: f64,
    #[specta(type = specta_typescript::Number)]
    pub velocity: f64,
    #[specta(type = specta_typescript::Number)]
    pub velocity_fast: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub recent_speed: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub reversal_speed: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub target: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct KnobFaultSample {
    #[specta(type = specta_typescript::Number)]
    pub interval_us: f64,
    #[specta(type = specta_typescript::Number)]
    pub age_us: f64,
    #[specta(type = specta_typescript::Number)]
    pub start_tick: i64,
    #[specta(type = specta_typescript::Number)]
    pub end_tick: i64,
    #[specta(type = specta_typescript::Number)]
    pub duration_us: f64,
    pub valid: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adc_dma_words: Option<Vec<u32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adc_raw: Option<Vec<u16>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adc_phase: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct KnobDiagnostic {
    pub busy: bool,
    pub cancelled: bool,
    #[specta(type = specta_typescript::Number)]
    pub stage: u64,
    #[specta(type = specta_typescript::Number)]
    pub count: u64,
    #[specta(type = specta_typescript::Number)]
    pub peak_speed: f64,
    #[specta(type = specta_typescript::Number)]
    pub peak_current: f64,
    #[specta(type = specta_typescript::Number)]
    pub muted_samples: u64,
    pub recovered: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub offset: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<Vec<Vec<specta_typescript::Number>>>)]
    pub samples: Option<Vec<Vec<f64>>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct KnobTelemetry {
    pub device: String,
    pub protocol: u32,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub state: KnobRunState,
    pub fault: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fault_from: Option<KnobRunState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firmware: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_sampling: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detent_profile: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detent_limits: Option<KnobDetentLimits>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_observer: Option<KnobCurrentObserver>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pwm_profile: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode_count: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modes: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_preset: Option<i16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_config_version: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub reference_current_limit: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_defaults: Option<KnobReferenceModes>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live_haptics_config: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usb_wheel: Option<KnobUsbWheel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cogging: Option<KnobCoggingTelemetry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cogging_report: Option<KnobCoggingReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frictionless: Option<KnobFrictionlessTelemetry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calibration_quality: Option<KnobCalibrationQuality>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calibration_report: Option<KnobCalibrationReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub control_nominal_hz: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub encoder_nominal_hz: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub pwm_hz: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub pwm_actual_hz: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub control_carrier_divider: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub encoder_carrier_divider: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub pwm_duty_floor: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub pwm_duty_ceiling: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub max_voltage_limit: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub pwm_min_active_duty: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pwm_zero_clamp: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voltage_limit_automatic: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub configured_max_voltage_limit: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub available_voltage_limit: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub effective_voltage_limit: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bus_voltage_sensing: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bus_voltage_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub bus_voltage: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bus_voltage_valid: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub bus_voltage_age_us: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bus_voltage_comparisons: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bus_voltage_raw_steps: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bus_voltage_filtered_steps: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bus_voltage_raw: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub bus_voltage_adc_mv: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub bus_voltage_measured: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub bus_voltage_error: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub bus_voltage_divider: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adc_sample_valid: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sampling_restart_required: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub current_phase_skew_us: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub host_lease_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub current_feedforward_ohms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub reset_reason: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub uptime_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub minimum_free_heap: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transport: Option<KnobTransportKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoder_interface: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoder_resolution_bits: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoder_dma: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub current_limit_max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub current_trip_limit: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub current_absolute_trip: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub current_target_limit: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_limited: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub strength_max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub current_peak_trip: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub current_peak_trip_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub current_overload_trip_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub current_trip_recovery_ratio: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quiet_output: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detent_quiet_velocity: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub haptic_position_filter: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_target_slew: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub haptic_scale: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_limited: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub haptic_paused: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub haptic_fade_start: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub haptic_speed_cutoff: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub haptic_resume_speed: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub haptic_resume_hold_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub haptic_fade_in_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub detent_assist_fade_start: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub detent_assist_cutoff: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub elastic_min_damping: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fault_current_valid: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<Vec<specta_typescript::Number>>)]
    pub fault_currents: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub fault_current_trip_limit: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fault_motion: Option<KnobFaultMotion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fault_sample: Option<KnobFaultSample>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weak_magnet_allowed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hardware_detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub hardware_error: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub encoder_error: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fault_magnet: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub encoder_failures: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub encoder_retries: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub voltage_d: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub voltage_q: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub velocity_fast: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub reused_samples: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub missed_samples: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub control_cycles: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub timing_skips: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub sampling_recoveries: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub pwm_deferred: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub pwm_peak_duty: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub pwm_full_duty_cycles: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub control_hz: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub control_interval_us: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub control_max_us: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub encoder_age_us: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub encoder_age_max_us: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adc_dma_words: Option<Vec<u32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub sample_start_tick: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub sample_end_tick: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub encoder_us: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<specta_typescript::Number>)]
    pub control_us: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnostic: Option<KnobDiagnostic>,
    #[specta(type = specta_typescript::Number)]
    pub angle: f64,
    #[specta(type = specta_typescript::Number)]
    pub velocity: f64,
    #[specta(type = specta_typescript::Number)]
    pub position: f64,
    #[specta(type = specta_typescript::Number)]
    pub sub_position: f64,
    #[specta(type = specta_typescript::Number)]
    pub iq: f64,
    #[specta(type = specta_typescript::Number)]
    pub id_current: f64,
    #[specta(type = specta_typescript::Number)]
    pub target: f64,
    pub magnet: u8,
    #[specta(type = specta_typescript::Number)]
    pub rejected_samples: f64,
    #[specta(type = specta_typescript::Number)]
    pub sample_us: f64,
    #[specta(type = specta_typescript::Number)]
    pub loop_us: f64,
    pub current_valid: bool,
    #[specta(type = Vec<specta_typescript::Number>)]
    pub currents: Vec<f64>,
    #[specta(type = Vec<specta_typescript::Number>)]
    pub sense_volts: Vec<f64>,
    #[specta(type = Vec<specta_typescript::Number>)]
    pub offsets: Vec<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<Vec<specta_typescript::Number>>)]
    pub offset_noise_a: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(type = Option<Vec<specta_typescript::Number>>)]
    pub offset_drift_a: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endstop_released_turns: Option<u32>,
    #[specta(type = Vec<specta_typescript::Number>)]
    pub duty: Vec<f64>,
    pub config: KnobConfig,
    pub calibration: KnobCalibration,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
pub struct KnobCalibrationOptions {
    #[specta(type = specta_typescript::Number)]
    pub current: f64,
    #[specta(type = specta_typescript::Number)]
    pub max_current: f64,
    #[specta(type = specta_typescript::Number)]
    pub voltage: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
pub struct KnobDetentPeak {
    #[specta(type = specta_typescript::Number)]
    pub requested: f64,
    #[specta(type = specta_typescript::Number)]
    pub target: f64,
    pub limited: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedKnobTelemetry {
    pub telemetry: KnobTelemetry,
    pub wire_config: Value,
}
