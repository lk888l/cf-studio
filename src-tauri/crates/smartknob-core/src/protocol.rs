use std::collections::{BTreeMap, HashSet};
use std::f64::consts::PI;

use serde_json::{json, Map, Value};

use crate::types::{
    KnobCalibrationOptions, KnobCoggingConfig, KnobConfig, KnobDetentPeak, KnobFrictionlessConfig,
    KnobReferenceModeConfig, KnobReferenceModes, KnobRunState, KnobTelemetry, KnobUsbWheel,
    ParsedKnobTelemetry, MAX_KNOB_CURRENT, MAX_KNOB_STRENGTH, MAX_REQUEST_BYTES,
};

const MAX_SAFE_INT_U64: u64 = 9_007_199_254_740_991;
const MAX_SAFE_INT_I64: i64 = 9_007_199_254_740_991;
const MAX_SAFE_INT_F64: f64 = 9_007_199_254_740_991.0;

pub const SENSE_GAINS: [f64; 4] = [0.15, 0.3, 0.6, 1.2];
pub const REFERENCE_MODE_IDS: [&str; 12] = [
    "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15",
];

const FRICTIONLESS_BOUNDS: [(&str, f64); 5] = [
    ("friction", 0.8),
    ("viscous", 0.02),
    ("scale", 10.0),
    ("hold_kp", 1.0),
    ("hold_ki", 5.0),
];

const LEGACY_MODE_NAMES: [&str; 4] = ["自由旋转", "虚拟档位", "有限行程", "弹簧回中"];

const MODERN_VOLTAGE_KEYS: [&str; 3] = [
    "configured_max_voltage_limit",
    "available_voltage_limit",
    "effective_voltage_limit",
];

const EDITABLE_SCALAR_KEYS: [&str; 13] = [
    "bus_voltage",
    "sense_gain",
    "current_limit",
    "current_kp",
    "current_ki",
    "width",
    "strength",
    "endstop",
    "damping",
    "snap",
    "min_position",
    "max_position",
    "mode",
];

#[inline]
pub fn fround(value: f64) -> f64 {
    (value as f32) as f64
}

#[inline]
pub fn to_fixed_6(value: f64) -> f64 {
    format!("{value:.6}").parse::<f64>().unwrap_or(value)
}

pub fn default_knob_config() -> KnobConfig {
    KnobConfig::default()
}

pub fn knob_editable_config(config: &KnobConfig) -> KnobConfig {
    let mut copy = config.clone();
    copy.voltage_limit = None;
    copy
}

pub fn knob_mode_count(sample: Option<&KnobTelemetry>) -> usize {
    match sample {
        Some(s) => s
            .mode_count
            .map(usize::from)
            .or_else(|| s.modes.as_ref().map(Vec::len))
            .unwrap_or(4),
        None => 4,
    }
}

pub fn knob_mode_name(mode: i32, sample: Option<&KnobTelemetry>) -> String {
    if mode >= 0 {
        let index = mode as usize;
        if let Some(name) = sample
            .and_then(|s| s.modes.as_ref())
            .and_then(|modes| modes.get(index))
        {
            return name.clone();
        }
        if let Some(name) = sample.and_then(|s| {
            (s.config.mode == mode)
                .then_some(s.mode_name.as_ref())
                .flatten()
        }) {
            return name.clone();
        }
        if let Some(name) = LEGACY_MODE_NAMES.get(index) {
            return (*name).to_string();
        }
    }
    format!("模式 {mode}")
}

pub fn knob_current_limit_max(sample: Option<&KnobTelemetry>) -> f64 {
    match sample {
        Some(s) => MAX_KNOB_CURRENT.min(to_fixed_6(s.current_limit_max.unwrap_or(0.8))),
        None => MAX_KNOB_CURRENT,
    }
}

pub fn knob_strength_max(sample: Option<&KnobTelemetry>) -> f64 {
    match sample {
        Some(s) => MAX_KNOB_STRENGTH.min(to_fixed_6(s.strength_max.unwrap_or(10.0))),
        None => MAX_KNOB_STRENGTH,
    }
}

pub fn knob_detent_peak(config: &KnobConfig, profile: &str) -> Option<KnobDetentPeak> {
    if !matches!(config.mode, 1 | 2)
        || !config.width.is_finite()
        || !config.strength.is_finite()
        || !config.current_limit.is_finite()
        || !config.snap.is_finite()
        || config.width <= 0.0
        || config.strength < 0.0
        || config.current_limit <= 0.0
        || config.snap < 0.5
        || config.snap > 1.0
    {
        return None;
    }
    let requested = match profile {
        "smart_knob" => {
            let dead_zone = (config.width * 0.2).min(PI / 180.0);
            config.strength * (config.width * config.snap - dead_zone).max(0.0)
        }
        "localized_barrier" => config.strength * config.width / 2.0,
        _ => return None,
    };
    if !requested.is_finite() {
        return None;
    }
    Some(KnobDetentPeak {
        requested,
        target: config.current_limit.min(requested),
        limited: requested >= config.current_limit,
    })
}

fn has_modern_voltage_limits(sample: &KnobTelemetry) -> bool {
    sample.configured_max_voltage_limit.is_some()
        && sample.available_voltage_limit.is_some()
        && sample.effective_voltage_limit.is_some()
}

pub fn voltage_telemetry_close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 2e-6 * 1.0_f64.max(a.abs()).max(b.abs())
}

pub fn knob_voltage_limit_max(bus_voltage: f64, sample: Option<&KnobTelemetry>) -> f64 {
    if !bus_voltage.is_finite() || !(4.5..=30.0).contains(&bus_voltage) {
        return 0.0;
    }
    let span = match sample.and_then(|s| s.pwm_duty_floor.zip(s.pwm_duty_ceiling)) {
        Some((floor, ceiling)) => ceiling - floor,
        None => 0.4 - 0.04,
    };
    if let Some(s) = sample.filter(|s| has_modern_voltage_limits(s)) {
        let window_max = bus_voltage * to_fixed_6(span) / 3.0_f64.sqrt();
        let reported_max =
            s.configured_max_voltage_limit.unwrap_or(0.0) * bus_voltage / s.config.bus_voltage;
        return if voltage_telemetry_close(reported_max, window_max) {
            window_max
        } else {
            window_max.min(reported_max)
        };
    }
    let window_max = 5.0_f64.min(bus_voltage * to_fixed_6(span) / 3.0_f64.sqrt());
    if let Some(s) = sample {
        if let Some(max_v) = s.max_voltage_limit {
            if max_v < 5.0 && s.config.bus_voltage > 0.0 {
                let reported_max = max_v * bus_voltage / s.config.bus_voltage;
                if (reported_max - window_max).abs() >= 1e-6 {
                    return window_max.min(reported_max);
                }
            }
        }
    }
    window_max
}

pub fn knob_magnet_status(sample: Option<&KnobTelemetry>) -> String {
    let Some(sample) = sample else {
        return "—".into();
    };
    if matches!(
        sample.fault.as_str(),
        "encoder_crc"
            | "encoder_transport"
            | "encoder_stale"
            | "hardware_init_failed"
            | "encoder_i2c"
            | "encoder_magnet_or_i2c"
    ) {
        return "磁场状态未知（编码器数据无效）".into();
    }
    if sample.encoder.as_deref() == Some("MT6701") {
        if (sample.magnet & 0x08) != 0 {
            return "失去角度跟踪".into();
        }
        return match sample.magnet & 0x03 {
            1 => "磁场过强".into(),
            2 => "磁场过弱".into(),
            3 => "磁场状态异常（保留值）".into(),
            _ => {
                if (sample.magnet & 0x04) != 0 {
                    "磁场正常 · 检测到按压".into()
                } else {
                    "磁场正常".into()
                }
            }
        };
    }
    if let Some(encoder) = sample.encoder.as_deref() {
        if encoder != "AS5600" {
            return format!("{encoder}：状态 0x{:x}", sample.magnet);
        }
    }
    if (sample.magnet & 0x20) == 0 {
        return "未检测到磁铁".into();
    }
    if (sample.magnet & 0x08) != 0 {
        return "磁场过强".into();
    }
    if (sample.magnet & 0x10) != 0 {
        return "磁场过弱".into();
    }
    "磁场正常".into()
}

pub fn knob_error_message(code: &str) -> &str {
    match code {
        "cogging_calibrate_first" => "请先完成齿槽空载标定",
        "verified_calibration_required" => "请先完成电角度校准并通过质量验证",
        "cogging_busy" => "齿槽标定中，请等待结束或停止力反馈",
        "cogging_mode_mask" => "齿槽补偿只能选择模式 0–16",
        "cogging_gain_range" => "齿槽补偿增益范围为 0–1 倍",
        "cogging_current_limit" => "齿槽补偿电流上限范围为 0–100 mA",
        "idle_or_active_required" => "当前正在校准或处于故障状态，暂时不能修改参数",
        "none" => "正常",
        "hardware_init_failed" => "硬件初始化失败，查看底层诊断后清除故障",
        "encoder_magnet_or_i2c" => "编码器通讯异常或磁铁强度不合适",
        "encoder_i2c" => "编码器 I²C 通讯失败，请查看错误码",
        "encoder_missing_magnet" => "编码器未检测到磁铁",
        "encoder_magnet_strength" => "编码器磁场强度超出允许范围",
        "encoder_transport" => "编码器接口通讯失败，请检查接线和错误码",
        "encoder_crc" => "编码器 SSI 数据 CRC 校验失败",
        "encoder_loss_of_track" => "编码器失去角度跟踪",
        "encoder_not_ready" => "编码器数据尚未就绪，请稍后重试",
        "encoder_stale" => "编码器角度数据过期，电机已停机",
        "overcurrent" => "异常过流超过保护阈值",
        "overcurrent_isr" => "采样中断检测到异常过流",
        "control_watchdog" => "控制任务超时",
        "host_timeout" => "上位机心跳超时，电机已停机",
        "adc_window_or_control_deadline" => "采样窗口或控制周期超时",
        "adc_window_invalid" => "电流采样窗口无效，禁止使能",
        "invalid_current_offsets_check_mode_gain" => {
            "电流零点无效，请检查驱动器 MODE 和 SOA/B/C 连线"
        }
        "offset_mean_drift" => "电流零点漂移超限，请静置旋钮并检查电流采样电路",
        "offset_mean_uncertain" => "电流零点均值不稳定，请检查采样噪声",
        "offset_current_noise" => "电流零点采样噪声过大",
        "offset_mean_out_of_range" => "电流零点电压超出范围，请检查驱动器和采样连线",
        "keep_rotor_still_for_offsets" => "零点采样时旋钮发生转动，请静置重试",
        "calibration_current_tracking" => "校准电流未跟随目标，请检查采样相序、增益和电流 PI",
        "calibration_motion_mismatch_7pp" => "校准运动与 7 极对数不符，请检查相序和磁铁",
        "alignment_unstable" => "对齐未稳定",
        "calibration_alignment_unstable" => "校准对齐时转子未停稳",
        "calibrate_first" => "请先完成电机校准",
        "disable_before_save" => "停机后才能保存",
        "disable_before_electrical_config" => "请先停机，再修改电气参数",
        "idle_required" => "请先停止当前动作",
        "clear_fault_first" => "请先清除故障",
        "overspeed" => "转速超过手动旋钮范围",
        "encoder_jump" => "编码器角度跳变",
        "adc_saturation" => "电流 ADC 饱和",
        "calibration_motion_too_fast" => "校准时转速过高，请静置旋钮后重试",
        "hardware_unavailable" => "电机硬件尚未就绪",
        "control_unavailable" => "旋钮控制任务不可用，请复位设备",
        "current_limit_range" => "电流上限超出当前固件允许范围",
        "voltage_limit_range" => "电压超出低侧采样窗口允许范围",
        "haptic_range" => "手感参数超出当前固件允许范围",
        "voltage_limit_automatic" => "电压上限由实时母线自动确定，无需设置",
        "adc_transport_failure" => "电流采样传输持续失步，电机已停机",
        "bus_voltage_invalid" => "母线电压测量无效，电机已停机",
        "bus_voltage_stale" => "母线电压数据过期，电机已停机",
        "bus_voltage_not_ready" => "母线电压采样尚未就绪，请稍后重试",
        "hardware_restart_failed" => "采样硬件恢复失败，请查看硬件诊断",
        "sense_gain_invalid" => "采样增益不受驱动器支持",
        "pi_range" => "电流 PI 参数超出范围",
        "detent_range" => "档距或切换点超出范围",
        "bus_voltage_range" => "母线电压须为 4.5–30 V",
        "position_range" => "行程端点超出范围",
        "mode_invalid" => "无效的旋钮模式",
        "non_finite" => "参数必须是有限数值",
        "enable_first" => "请先启用旋钮",
        "disable_first" => "请先停机",
        "busy" => "设备正在执行其他动作",
        "pwm_failure" => "PWM 输出失败，电机已停机",
        "save_failed" => "保存设备参数失败",
        "disable_before_reference_config" => "请先停机，再修改参考模式参数",
        "invalid_reference_mode" => "参考模式编号无效",
        "invalid_reference_positions" => "参考模式初始档位或行程范围无效",
        "invalid_reference_width" => "参考模式档距须为 1–180°",
        "invalid_reference_endstop" => "参考模式端点增益须为 0–20",
        "invalid_reference_snap" => "参考模式切换点或中心偏置无效",
        "invalid_reference_strength" => "参考模式档位增益超出当前固件允许范围",
        "invalid_reference_damping" => "参考模式速度阻尼超出当前固件允许范围",
        "invalid_reference_scale" => "参考模式输出倍率须为 0–1",
        "invalid_reference_friction" => "参考模式摩擦补偿须为 0–0.45 A",
        "invalid_reference_click" => "参考模式点击电流须为 0–0.45 A",
        "invalid_reference_magnets" => "磁吸档位须为有效行程内不重复的整数，最多 8 个",
        "invalid_reference_endstop_damping" => "端点阻尼须为 0–0.5 A·s/rad",
        "reference_click_enabled_required" => "请明确设置切档点击开关",
        "reference_modes_required" => "缺少参考模式参数对象",
        "reference_config_required" => "缺少完整的参考模式参数",
        "reference_duplicate_field" => "参考模式参数包含重复字段",
        "reference_field_missing" => "参考模式参数字段不完整",
        "reference_field_range" => "参考模式参数值超出允许范围",
        "reference_bounded_required" => "参考模式需要明确指定行程类型",
        other => other,
    }
}

pub fn validate_knob_reference_config(
    config: &KnobReferenceModeConfig,
    mode: i32,
    version: u8,
) -> Option<String> {
    if !(4..=15).contains(&mode) {
        return Some("无效的参考模式编号".into());
    }
    let strength_max = if version == 2 { 1000.0 } else { 100.0 };
    let damping_max = if version == 2 { 0.5 } else { 5.0 };
    let checks: [(&str, f64, f64, f64); 12] = [
        ("position", f64::from(config.position), -10000.0, 10000.0),
        (
            "min_position",
            f64::from(config.min_position),
            -10000.0,
            10000.0,
        ),
        (
            "max_position",
            f64::from(config.max_position),
            -10000.0,
            10000.0,
        ),
        ("width", config.width, PI / 180.0, PI),
        ("endstop", config.endstop, 0.0, 20.0),
        ("snap", config.snap, 0.5, 2.0),
        ("bias", config.bias, 0.0, 1.5),
        ("strength", config.strength, 0.0, strength_max),
        ("damping", config.damping, 0.0, damping_max),
        ("scale", config.scale, 0.0, 1.0),
        ("friction", config.friction, 0.0, 0.45),
        ("click", config.click, 0.0, 0.45),
    ];
    for (key, value, min, max) in checks {
        if !value.is_finite() || (value as f32) < (min as f32) || (value as f32) > (max as f32) {
            return Some(format!("参考参数 {key} 超出范围"));
        }
    }
    if version == 2 {
        let valid_v2 = config.click_enabled.is_some()
            && config
                .endstop_damping
                .is_some_and(|v| v.is_finite() && (0.0..=0.5).contains(&v));
        if !valid_v2 {
            return Some("新版参考模式需要点击开关和 0–0.5 的端点阻尼".into());
        }
    }
    if config.bounded
        && (config.min_position > config.max_position
            || config.position < config.min_position
            || config.position > config.max_position)
    {
        return Some("有限行程须包含初始档位，且起点不大于终点".into());
    }
    if (config.bias as f32) > ((config.snap as f32) - (0.05_f32)) {
        return Some("中心偏置须比切换点至少小 0.05".into());
    }
    let magnets = &config.magnetic_positions;
    let unique: HashSet<i32> = magnets.iter().copied().collect();
    if magnets.len() > 8
        || unique.len() != magnets.len()
        || magnets.iter().any(|&position| {
            !(-10000..=10000).contains(&position)
                || (config.bounded
                    && (position < config.min_position || position > config.max_position))
        })
    {
        return Some("磁吸档位须为不重复的整数，最多 8 个，且位于有效行程内".into());
    }
    if mode != 14 && !magnets.is_empty() {
        return Some("只有磁性档位模式支持磁吸档位列表".into());
    }
    None
}

pub fn validate_reference_bank(bank: &KnobReferenceModes, version: u8) -> Option<String> {
    if bank.len() != REFERENCE_MODE_IDS.len()
        || REFERENCE_MODE_IDS
            .iter()
            .any(|mode| !bank.contains_key(*mode))
    {
        return Some("参考模式参数须完整包含模式 4–15".into());
    }
    for mode in REFERENCE_MODE_IDS {
        let entry = bank.get(mode)?;
        let mode_num: i32 = mode.parse().ok()?;
        if let Some(error) = validate_knob_reference_config(entry, mode_num, version) {
            return Some(format!("模式 {mode}：{error}"));
        }
    }
    None
}

pub fn reference_entry_changed(
    left: Option<&KnobReferenceModeConfig>,
    right: Option<&KnobReferenceModeConfig>,
) -> bool {
    match (left, right) {
        (None, None) => false,
        (Some(_), None) | (None, Some(_)) => true,
        (Some(l), Some(r)) => {
            l.bounded != r.bounded
                || l.position != r.position
                || l.min_position != r.min_position
                || l.max_position != r.max_position
                || l.width != r.width
                || l.endstop != r.endstop
                || l.snap != r.snap
                || l.bias != r.bias
                || l.strength != r.strength
                || l.damping != r.damping
                || l.scale != r.scale
                || l.friction != r.friction
                || l.click != r.click
                || l.endstop_damping != r.endstop_damping
                || l.click_enabled != r.click_enabled
                || l.magnetic_positions != r.magnetic_positions
        }
    }
}

pub fn knob_reference_changed(draft: &KnobConfig, base: &KnobConfig) -> bool {
    REFERENCE_MODE_IDS.iter().any(|mode| {
        reference_entry_changed(
            draft.reference_modes.as_ref().and_then(|m| m.get(*mode)),
            base.reference_modes.as_ref().and_then(|m| m.get(*mode)),
        )
    })
}

fn validate_cogging(c: &KnobCoggingConfig) -> Result<(), String> {
    if c.mode_mask >= 1 << 17 {
        return Err(knob_error_message("cogging_mode_mask").into());
    }
    if !(0.0..=1.0).contains(&c.gain) {
        return Err(knob_error_message("cogging_gain_range").into());
    }
    // A device at the 100 mA ceiling reports float32(0.1).
    if !(0.0..=fround(0.1)).contains(&c.current_limit) {
        return Err(knob_error_message("cogging_current_limit").into());
    }
    Ok(())
}

pub fn validate_knob_config(
    c: &KnobConfig,
    current_limit_max: f64,
    strength_max: f64,
    voltage_limit_max: f64,
    mode_count: usize,
    reference_version: u8,
) -> Option<String> {
    let scalars = [
        c.bus_voltage,
        c.sense_gain,
        c.current_limit,
        c.current_kp,
        c.current_ki,
        c.width,
        c.strength,
        c.endstop,
        c.damping,
        c.snap,
    ];
    if scalars.iter().any(|v| !v.is_finite()) || c.voltage_limit.is_some_and(|v| !v.is_finite()) {
        return Some("所有参数必须是有限数值".into());
    }
    if !current_limit_max.is_finite()
        || current_limit_max < 0.02
        || !strength_max.is_finite()
        || strength_max <= 0.0
    {
        return Some("设备参数上限无效".into());
    }
    if !voltage_limit_max.is_finite() || voltage_limit_max < 0.05 {
        return Some("设备电压上限无效".into());
    }
    let current_limit_max = MAX_KNOB_CURRENT.min(current_limit_max);
    let strength_max = MAX_KNOB_STRENGTH.min(strength_max);
    if !(4.5..=30.0).contains(&c.bus_voltage) {
        return Some("母线电压范围为 4.5–30 V".into());
    }
    if !SENSE_GAINS.contains(&c.sense_gain) {
        return Some("选择芯片支持的采样增益".into());
    }
    if c.current_limit < 0.02 || c.current_limit > current_limit_max {
        return Some(format!("电流限制范围为 0.02–{current_limit_max} A"));
    }
    if let Some(voltage_limit) = c.voltage_limit {
        if voltage_limit < 0.05
            || voltage_limit > (c.bus_voltage / 3.0_f64.sqrt()).min(voltage_limit_max)
        {
            return Some("旧固件电压限制超出允许范围".into());
        }
    }
    if !(0.0..=20.0).contains(&c.current_kp) || !(0.0..=1000.0).contains(&c.current_ki) {
        return Some("电流 PI 参数超出范围".into());
    }
    if c.width < PI / 180.0 || c.width > PI || !(0.5..=1.0).contains(&c.snap) {
        return Some("档距须为 1–180°，切换点须为 0.5–1".into());
    }
    if c.strength < 0.0 || c.strength > strength_max {
        return Some(format!("挡位强度范围为 0–{strength_max}"));
    }
    if !(0.0..=20.0).contains(&c.endstop) || !(0.0..=0.5).contains(&c.damping) {
        return Some("手感参数超出范围".into());
    }
    if c.min_position < -10000 || c.max_position > 10000 || c.min_position > c.max_position {
        return Some("行程端点须为有序整数，范围 ±10000".into());
    }
    if !(1..=256).contains(&mode_count) || c.mode < 0 || (c.mode as usize) >= mode_count {
        return Some("无效的旋钮模式".into());
    }
    if let Some(error) = c
        .cogging
        .as_ref()
        .and_then(|cfg| validate_cogging(cfg).err())
    {
        return Some(error);
    }
    if let Some(f) = &c.frictionless {
        for (key, value, bound) in [
            ("friction", f.friction, 0.8),
            ("viscous", f.viscous, 0.02),
            ("scale", f.scale, 10.0),
            ("hold_kp", f.hold_kp, 1.0),
            ("hold_ki", f.hold_ki, 5.0),
        ] {
            if !value.is_finite() || value < 0.0 || (value as f32) > (bound as f32) {
                return Some(format!("无摩擦参数 {key} 超出范围"));
            }
        }
    }
    if let Some(bank) = &c.reference_modes {
        if let Some(error) = validate_reference_bank(bank, reference_version) {
            return Some(error);
        }
    }
    None
}

pub fn validate_calibration_options(options: &KnobCalibrationOptions) -> Result<(), String> {
    if !options.current.is_finite()
        || !options.max_current.is_finite()
        || !options.voltage.is_finite()
        || options.current < 0.02
        || options.current > options.max_current
        || options.max_current > 0.25
        || options.voltage < 0.05
        || options.voltage > 3.0
    {
        return Err("自动校准参数超出范围".into());
    }
    Ok(())
}

// ---------- Raw JSON telemetry validation & parsing ----------

fn value_as_finite_f64(value: &Value) -> Option<f64> {
    let f = value.as_f64()?;
    f.is_finite().then_some(f)
}

fn value_is_safe_integer(value: &Value) -> bool {
    if let Some(u) = value.as_u64() {
        return u <= MAX_SAFE_INT_U64;
    }
    if let Some(i) = value.as_i64() {
        return (-MAX_SAFE_INT_I64..=MAX_SAFE_INT_I64).contains(&i);
    }
    if let Some(f) = value.as_f64() {
        return f.is_finite()
            && f.fract() == 0.0
            && (-MAX_SAFE_INT_F64..=MAX_SAFE_INT_F64).contains(&f);
    }
    false
}

fn telemetry_number(
    value: Option<&Value>,
    key: &str,
    min: f64,
    max: f64,
    integer: bool,
) -> Result<f64, String> {
    let Some(v) = value else {
        return Err(format!("无效遥测：{key}"));
    };
    let Some(num) = value_as_finite_f64(v) else {
        return Err(format!("无效遥测：{key}"));
    };
    if num < min || num > max || (integer && !value_is_safe_integer(v)) {
        return Err(format!("无效遥测：{key}"));
    }
    Ok(num)
}

fn telemetry_positive(value: Option<&Value>, key: &str, max: f64) -> Result<f64, String> {
    let Some(v) = value else {
        return Err(format!("无效遥测：{key}"));
    };
    let Some(num) = value_as_finite_f64(v) else {
        return Err(format!("无效遥测：{key}"));
    };
    if num <= 0.0 || num > max {
        return Err(format!("无效遥测：{key}"));
    }
    Ok(num)
}

fn telemetry_array(
    value: Option<&Value>,
    key: &str,
    length: usize,
    min: f64,
    max: f64,
    integer: bool,
) -> Result<(), String> {
    let Some(arr) = value.and_then(Value::as_array) else {
        return Err(format!("无效采样：{key}"));
    };
    if arr.len() != length {
        return Err(format!("无效采样：{key}"));
    }
    for item in arr {
        telemetry_number(Some(item), key, min, max, integer)?;
    }
    Ok(())
}

fn telemetry_object<'a>(
    value: Option<&'a Value>,
    key: &str,
) -> Result<&'a Map<String, Value>, String> {
    value
        .and_then(Value::as_object)
        .ok_or_else(|| format!("无效遥测：{key}"))
}

fn non_empty_string(value: &Value) -> bool {
    value.as_str().is_some_and(|s| !s.trim().is_empty())
}

fn validate_raw_reference_entry(value: &Value, mode: i32, version: u8) -> Result<(), String> {
    let Some(obj) = value.as_object() else {
        return Err("参考模式缺少有效的行程类型".into());
    };
    let Some(bounded) = obj.get("bounded").and_then(Value::as_bool) else {
        return Err("参考模式缺少有效的行程类型".into());
    };
    let strength_max = if version == 2 { 1000.0 } else { 100.0 };
    let damping_max = if version == 2 { 0.5 } else { 5.0 };
    let bounds: [(&str, f64, f64); 12] = [
        ("position", -10000.0, 10000.0),
        ("min_position", -10000.0, 10000.0),
        ("max_position", -10000.0, 10000.0),
        ("width", PI / 180.0, PI),
        ("endstop", 0.0, 20.0),
        ("snap", 0.5, 2.0),
        ("bias", 0.0, 1.5),
        ("strength", 0.0, strength_max),
        ("damping", 0.0, damping_max),
        ("scale", 0.0, 1.0),
        ("friction", 0.0, 0.45),
        ("click", 0.0, 0.45),
    ];
    for (key, min, max) in bounds {
        let Some(num) = obj.get(key).and_then(value_as_finite_f64) else {
            return Err(format!("参考参数 {key} 超出范围"));
        };
        if (num as f32) < (min as f32) || (num as f32) > (max as f32) {
            return Err(format!("参考参数 {key} 超出范围"));
        }
    }
    if version == 2 {
        let click_ok = obj.get("click_enabled").and_then(Value::as_bool).is_some();
        let damp_ok = obj
            .get("endstop_damping")
            .and_then(value_as_finite_f64)
            .is_some_and(|v| (0.0..=0.5).contains(&v));
        if !click_ok || !damp_ok {
            return Err("新版参考模式需要点击开关和 0–0.5 的端点阻尼".into());
        }
    }
    for key in ["position", "min_position", "max_position"] {
        if !obj.get(key).is_some_and(value_is_safe_integer) {
            return Err("参考模式的初始档位与行程端点须为整数".into());
        }
    }
    let pos = obj["position"].as_f64().unwrap() as i32;
    let min_pos = obj["min_position"].as_f64().unwrap() as i32;
    let max_pos = obj["max_position"].as_f64().unwrap() as i32;
    if bounded && (min_pos > max_pos || pos < min_pos || pos > max_pos) {
        return Err("有限行程须包含初始档位，且起点不大于终点".into());
    }
    let bias = obj["bias"].as_f64().unwrap();
    let snap = obj["snap"].as_f64().unwrap();
    if (bias as f32) > ((snap as f32) - (0.05_f32)) {
        return Err("中心偏置须比切换点至少小 0.05".into());
    }
    let Some(magnets) = obj.get("magnetic_positions").and_then(Value::as_array) else {
        return Err("磁吸档位须为不重复的整数，最多 8 个，且位于有效行程内".into());
    };
    if magnets.len() > 8 {
        return Err("磁吸档位须为不重复的整数，最多 8 个，且位于有效行程内".into());
    }
    let mut seen = HashSet::with_capacity(magnets.len());
    for item in magnets {
        if !value_is_safe_integer(item) {
            return Err("磁吸档位须为不重复的整数，最多 8 个，且位于有效行程内".into());
        }
        let p = item.as_f64().unwrap() as i64;
        if !(-10000..=10000).contains(&p)
            || !seen.insert(p)
            || (bounded && (p < i64::from(min_pos) || p > i64::from(max_pos)))
        {
            return Err("磁吸档位须为不重复的整数，最多 8 个，且位于有效行程内".into());
        }
    }
    if mode != 14 && !magnets.is_empty() {
        return Err("只有磁性档位模式支持磁吸档位列表".into());
    }
    Ok(())
}

fn validate_raw_reference_bank(value: Option<&Value>, version: u8) -> Result<(), String> {
    let Some(bank) = value.and_then(Value::as_object) else {
        return Err("参考模式参数不是有效对象".into());
    };
    if bank.len() != REFERENCE_MODE_IDS.len()
        || REFERENCE_MODE_IDS
            .iter()
            .any(|mode| !bank.contains_key(*mode))
    {
        return Err("参考模式参数须完整包含模式 4–15".into());
    }
    for mode in REFERENCE_MODE_IDS {
        let mode_num: i32 = mode.parse().unwrap();
        if let Err(err) = validate_raw_reference_entry(&bank[mode], mode_num, version) {
            return Err(format!("模式 {mode}：{err}"));
        }
    }
    Ok(())
}

fn validate_voltage_telemetry(
    r: &Map<String, Value>,
    config: &Map<String, Value>,
) -> Result<(), String> {
    let automatic = r.get("voltage_limit_automatic") == Some(&Value::Bool(true));
    let modern = automatic || MODERN_VOLTAGE_KEYS.iter().any(|key| r.contains_key(*key));
    if automatic {
        if config.contains_key("voltage_limit") {
            return Err("无效遥测：自动电压模式仍包含可调电压上限".into());
        }
    } else {
        telemetry_number(
            config.get("voltage_limit"),
            "config.voltage_limit",
            0.05,
            30.0,
            false,
        )?;
    }

    let detailed_pwm = r.contains_key("pwm_min_active_duty") || r.contains_key("pwm_zero_clamp");
    if detailed_pwm || modern {
        let floor = telemetry_number(r.get("pwm_duty_floor"), "pwm_duty_floor", 0.0, 1.0, false)?;
        let ceiling = telemetry_positive(r.get("pwm_duty_ceiling"), "pwm_duty_ceiling", 1.0)?;
        let minimum = if automatic {
            telemetry_number(
                r.get("pwm_min_active_duty"),
                "pwm_min_active_duty",
                0.0,
                1.0,
                false,
            )?
        } else {
            telemetry_positive(r.get("pwm_min_active_duty"), "pwm_min_active_duty", 1.0)?
        };
        let Some(zero_clamp) = r.get("pwm_zero_clamp").and_then(Value::as_bool) else {
            return Err("无效遥测：pwm_zero_clamp".into());
        };
        if minimum > ceiling
            || (if zero_clamp {
                floor != 0.0 || minimum > ceiling * 0.09
            } else {
                floor <= 0.0 || !voltage_telemetry_close(floor, minimum)
            })
        {
            return Err("无效遥测：PWM 最小脉宽与零钳位能力不一致".into());
        }
        if let Some(duties) = r.get("duty").and_then(Value::as_array) {
            for item in duties {
                let duty = item.as_f64().unwrap_or(f64::NAN);
                if duty < 0.0
                    || (duty > ceiling && !voltage_telemetry_close(duty, ceiling))
                    || (duty > 0.0 && duty < minimum && !voltage_telemetry_close(duty, minimum))
                {
                    return Err("无效遥测：PWM 占空比超出最小脉宽或上限".into());
                }
            }
        }
    } else if r.get("pwm_duty_floor").and_then(Value::as_f64) == Some(0.0) {
        return Err("无效遥测：零占空比缺少最小脉宽能力".into());
    }

    if !modern {
        if let Some(v) = r.get("max_voltage_limit") {
            telemetry_number(Some(v), "max_voltage_limit", 0.05, 5.0, false)?;
        }
        return Ok(());
    }

    let configured = telemetry_number(
        r.get("configured_max_voltage_limit"),
        "configured_max_voltage_limit",
        0.05,
        30.0,
        false,
    )?;
    let available = telemetry_number(
        r.get("available_voltage_limit"),
        "available_voltage_limit",
        0.0,
        30.0,
        false,
    )?;
    let effective = telemetry_number(
        r.get("effective_voltage_limit"),
        "effective_voltage_limit",
        0.0,
        30.0,
        false,
    )?;
    let max_v = telemetry_number(
        r.get("max_voltage_limit"),
        "max_voltage_limit",
        if automatic { 0.0 } else { 0.05 },
        30.0,
        false,
    )?;
    let cfg_bus = telemetry_number(
        config.get("bus_voltage"),
        "config.bus_voltage",
        4.5,
        30.0,
        false,
    )?;
    let bus = telemetry_number(r.get("bus_voltage"), "bus_voltage", 0.0, 30.0, false)?;
    let (Some(bus_valid), Some(bus_sensing), Some(bus_source)) = (
        r.get("bus_voltage_valid").and_then(Value::as_bool),
        r.get("bus_voltage_sensing").and_then(Value::as_bool),
        r.get("bus_voltage_source").and_then(Value::as_str),
    ) else {
        return Err("无效遥测：母线电压能力不完整".into());
    };
    if bus_source.trim().is_empty() {
        return Err("无效遥测：母线电压能力不完整".into());
    }
    if (bus_source == "configured") == bus_sensing {
        return Err("无效遥测：母线电压来源不一致".into());
    }
    if if bus_valid { bus < 4.5 } else { bus != 0.0 } {
        return Err("无效遥测：母线电压有效性不一致".into());
    }
    if bus_valid && !bus_sensing && !voltage_telemetry_close(bus, cfg_bus) {
        return Err("无效遥测：配置母线电压不一致".into());
    }

    let span = r["pwm_duty_ceiling"].as_f64().unwrap() - r["pwm_duty_floor"].as_f64().unwrap();
    let nominal_max = cfg_bus * span / 3.0_f64.sqrt();
    let live_max = bus * span / 3.0_f64.sqrt();
    if automatic {
        if !voltage_telemetry_close(configured, nominal_max)
            || !voltage_telemetry_close(available, live_max)
            || !voltage_telemetry_close(max_v, available)
            || !voltage_telemetry_close(effective, available)
        {
            return Err("无效遥测：自动电压能力与实时母线不一致".into());
        }
    } else {
        let cfg_v_limit = config["voltage_limit"].as_f64().unwrap();
        if (configured > nominal_max && !voltage_telemetry_close(configured, nominal_max))
            || (available > live_max && !voltage_telemetry_close(available, live_max))
            || !voltage_telemetry_close(max_v, configured)
        {
            return Err("无效遥测：电压能力超过 PWM 范围或上限不一致".into());
        }
        if !voltage_telemetry_close(effective, cfg_v_limit.min(available)) {
            return Err("无效遥测：实际电压上限不一致".into());
        }
    }
    if !bus_valid && (available != 0.0 || effective != 0.0) {
        return Err("无效遥测：无效母线仍允许输出".into());
    }
    Ok(())
}

fn validate_optional_knob_telemetry(r: &Map<String, Value>) -> Result<(), String> {
    if let Some(v) = r.get("live_haptics_config") {
        if !v.is_boolean() {
            return Err("无效遥测：live_haptics_config".into());
        }
    }
    if let Some(v) = r.get("mode_count") {
        telemetry_number(Some(v), "mode_count", 1.0, 256.0, true)?;
    }
    if let Some(v) = r.get("modes") {
        let Some(arr) = v.as_array() else {
            return Err("无效遥测：modes".into());
        };
        if arr.is_empty() || arr.len() > 256 || arr.iter().any(|m| !non_empty_string(m)) {
            return Err("无效遥测：modes".into());
        }
        if let Some(mc) = r.get("mode_count").and_then(Value::as_f64) {
            if mc != arr.len() as f64 {
                return Err("无效遥测：mode_count/modes".into());
            }
        }
    }
    if let Some(v) = r.get("mode_name") {
        if !non_empty_string(v) {
            return Err("无效遥测：mode_name".into());
        }
    }
    if let Some(v) = r.get("reference_preset") {
        telemetry_number(Some(v), "reference_preset", -1.0, 255.0, true)?;
    }
    if let Some(v) = r.get("frictionless") {
        let hold = telemetry_object(Some(v), "frictionless")?;
        telemetry_number(hold.get("phase"), "frictionless.phase", 0.0, 255.0, true)?;
        for key in ["reference", "correction", "feedforward"] {
            telemetry_number(
                hold.get(key),
                &format!("frictionless.{key}"),
                f64::NEG_INFINITY,
                f64::INFINITY,
                false,
            )?;
        }
        if let Some(ac) = hold.get("angle_compensation") {
            if !ac.is_boolean() {
                return Err("无效遥测：frictionless.angle_compensation".into());
            }
        }
    }
    for field in ["calibration_quality", "calibration_report"] {
        let Some(v) = r.get(field) else { continue };
        let cal = telemetry_object(Some(v), field)?;
        if field == "calibration_quality" && !cal.get("verified").is_some_and(Value::is_boolean) {
            return Err("无效遥测：calibration_quality.verified".into());
        }
        if field == "calibration_report"
            && (!cal.get("stage").is_some_and(non_empty_string)
                || !cal.get("error").is_some_and(non_empty_string)
                || !cal.get("passed").is_some_and(Value::is_boolean))
        {
            return Err("无效遥测：calibration_report".into());
        }
        for key in ["method", "stage", "error"] {
            if let Some(val) = cal.get(key) {
                if !non_empty_string(val) {
                    return Err(format!("无效遥测：{field}.{key}"));
                }
            }
        }
        for key in ["verified", "passed", "cancelled", "phase_check_passed"] {
            if let Some(val) = cal.get(key) {
                if !val.is_boolean() {
                    return Err(format!("无效遥测：{field}.{key}"));
                }
            }
        }
        for (key, item) in cal {
            if item.is_number() {
                telemetry_number(
                    Some(item),
                    &format!("{field}.{key}"),
                    f64::NEG_INFINITY,
                    f64::INFINITY,
                    false,
                )?;
            }
        }
        for key in ["elapsed_s", "mechanical_range"] {
            if let Some(value) = cal.get(key) {
                telemetry_number(
                    Some(value),
                    &format!("{field}.{key}"),
                    0.0,
                    f64::INFINITY,
                    false,
                )?;
            }
        }
        if let Some(limit) = cal.get("mechanical_range_limit") {
            telemetry_positive(
                Some(limit),
                &format!("{field}.mechanical_range_limit"),
                f64::INFINITY,
            )?;
        }
        for key in [
            "offset_noise_a",
            "offset_sem_a",
            "offset_drift_a",
            "phase_a_response",
            "phase_b_response",
            "phase_c_response",
        ] {
            if let Some(arr) = cal.get(key) {
                telemetry_array(
                    Some(arr),
                    &format!("{field}.{key}"),
                    3,
                    f64::NEG_INFINITY,
                    f64::INFINITY,
                    false,
                )?;
            }
        }
    }
    for key in ["pwm_duty_floor", "pwm_duty_ceiling"] {
        if let Some(v) = r.get(key) {
            telemetry_number(Some(v), key, 0.0, 1.0, false)?;
        }
    }
    if let (Some(floor), Some(ceiling)) = (
        r.get("pwm_duty_floor").and_then(Value::as_f64),
        r.get("pwm_duty_ceiling").and_then(Value::as_f64),
    ) {
        if floor >= ceiling {
            return Err("无效遥测阈值：pwm_duty_floor/pwm_duty_ceiling".into());
        }
    }
    for key in [
        "firmware",
        "current_sampling",
        "detent_profile",
        "pwm_profile",
        "bus_voltage_source",
        "encoder",
        "encoder_interface",
        "hardware_detail",
        "error",
    ] {
        if let Some(v) = r.get(key) {
            if !non_empty_string(v) {
                return Err(format!("无效遥测：{key}"));
            }
        }
    }
    for key in [
        "current_limited",
        "fault_current_valid",
        "weak_magnet_allowed",
        "encoder_dma",
        "quiet_output",
        "detent_quiet_velocity",
        "haptic_position_filter",
        "current_target_slew",
        "speed_limited",
        "haptic_paused",
        "pwm_zero_clamp",
        "voltage_limit_automatic",
        "bus_voltage_sensing",
        "bus_voltage_valid",
        "adc_sample_valid",
        "sampling_restart_required",
    ] {
        if let Some(v) = r.get(key) {
            if !v.is_boolean() {
                return Err(format!("无效遥测：{key}"));
            }
        }
    }
    for key in [
        "bus_voltage",
        "bus_voltage_measured",
        "bus_voltage_adc_mv",
        "current_phase_skew_us",
    ] {
        if let Some(v) = r.get(key) {
            telemetry_number(Some(v), key, 0.0, f64::INFINITY, false)?;
        }
    }
    if let Some(v) = r.get("bus_voltage_raw") {
        telemetry_number(Some(v), "bus_voltage_raw", 0.0, 4095.0, true)?;
    }
    if let Some(v) = r.get("bus_voltage_divider") {
        telemetry_positive(Some(v), "bus_voltage_divider", f64::INFINITY)?;
    }
    for key in [
        "current_trip_limit",
        "current_target_limit",
        "fault_current_trip_limit",
        "current_feedforward_ohms",
        "haptic_fade_start",
        "haptic_resume_speed",
        "detent_assist_fade_start",
        "elastic_min_damping",
        "control_hz",
        "control_interval_us",
        "control_max_us",
        "encoder_us",
        "control_us",
    ] {
        if let Some(v) = r.get(key) {
            telemetry_number(Some(v), key, 0.0, f64::INFINITY, false)?;
        }
    }
    for key in [
        "strength_max",
        "current_absolute_trip",
        "current_peak_trip",
        "current_peak_trip_ms",
        "current_overload_trip_ms",
        "haptic_speed_cutoff",
        "haptic_resume_hold_ms",
        "haptic_fade_in_ms",
        "detent_assist_cutoff",
    ] {
        if let Some(v) = r.get(key) {
            telemetry_positive(Some(v), key, f64::INFINITY)?;
        }
    }
    for key in [
        "host_lease_ms",
        "reset_reason",
        "uptime_ms",
        "minimum_free_heap",
        "encoder_failures",
        "encoder_retries",
        "reused_samples",
        "missed_samples",
        "control_cycles",
        "encoder_age_us",
        "encoder_age_max_us",
        "bus_voltage_age_us",
        "timing_skips",
        "sampling_recoveries",
        "pwm_deferred",
        "pwm_full_duty_cycles",
    ] {
        if let Some(v) = r.get(key) {
            telemetry_number(Some(v), key, 0.0, MAX_SAFE_INT_F64, true)?;
        }
    }
    for key in ["control_nominal_hz", "encoder_nominal_hz", "pwm_actual_hz"] {
        if let Some(v) = r.get(key) {
            telemetry_number(Some(v), key, 1.0, MAX_SAFE_INT_F64, false)?;
        }
    }
    for key in [
        "pwm_hz",
        "control_carrier_divider",
        "encoder_carrier_divider",
        "current_trip_recovery_ratio",
    ] {
        if let Some(v) = r.get(key) {
            telemetry_number(Some(v), key, 1.0, MAX_SAFE_INT_F64, true)?;
        }
    }
    for key in [
        "id",
        "hardware_error",
        "encoder_error",
        "bus_voltage_error",
        "sample_start_tick",
        "sample_end_tick",
    ] {
        if let Some(v) = r.get(key) {
            telemetry_number(Some(v), key, -MAX_SAFE_INT_F64, MAX_SAFE_INT_F64, true)?;
        }
    }
    for key in ["voltage_d", "voltage_q", "velocity_fast"] {
        if let Some(v) = r.get(key) {
            telemetry_number(Some(v), key, f64::NEG_INFINITY, f64::INFINITY, false)?;
        }
    }
    if let Some(v) = r.get("current_limit_max") {
        telemetry_number(Some(v), "current_limit_max", 0.02, f64::INFINITY, false)?;
    }
    if let Some(v) = r.get("encoder_resolution_bits") {
        telemetry_number(Some(v), "encoder_resolution_bits", 1.0, 32.0, true)?;
    }
    if let Some(v) = r.get("haptic_scale") {
        telemetry_number(Some(v), "haptic_scale", 0.0, 1.0, false)?;
    }
    if let Some(v) = r.get("pwm_peak_duty") {
        telemetry_number(Some(v), "pwm_peak_duty", 0.0, 1.0, false)?;
    }
    if let Some(v) = r.get("fault_magnet") {
        let max = if r.get("encoder").and_then(Value::as_str) == Some("MT6701") {
            15.0
        } else {
            255.0
        };
        telemetry_number(Some(v), "fault_magnet", 0.0, max, true)?;
    }
    if let Some(v) = r.get("adc_dma_words") {
        telemetry_array(Some(v), "adc_dma_words", 2, 0.0, f64::from(u32::MAX), true)?;
    }
    if r.contains_key("fault_currents") || r.get("fault_current_valid") == Some(&Value::Bool(true))
    {
        telemetry_array(
            r.get("fault_currents"),
            "fault_currents",
            3,
            f64::NEG_INFINITY,
            f64::INFINITY,
            false,
        )?;
    }
    for (lower, upper) in [
        ("current_peak_trip", "current_absolute_trip"),
        ("haptic_fade_start", "haptic_speed_cutoff"),
        ("detent_assist_fade_start", "detent_assist_cutoff"),
    ] {
        if let (Some(lo), Some(hi)) = (
            r.get(lower).and_then(Value::as_f64),
            r.get(upper).and_then(Value::as_f64),
        ) {
            if lo >= hi {
                return Err(format!("无效遥测阈值：{lower}/{upper}"));
            }
        }
    }
    if let Some(value) = r.get("detent_limits") {
        let limits = telemetry_object(Some(value), "detent_limits")?;
        for (key, max) in [
            ("speed", f64::INFINITY),
            ("current_limit", MAX_KNOB_CURRENT),
            ("strength_limit", MAX_KNOB_STRENGTH),
            ("damping_floor", 0.5),
        ] {
            telemetry_number(
                limits.get(key),
                &format!("detent_limits.{key}"),
                0.0,
                max,
                false,
            )?;
        }
        for (key, max) in [
            ("spring_limit", MAX_KNOB_CURRENT),
            ("reversal_speed", f64::INFINITY),
        ] {
            if let Some(value) = limits.get(key) {
                telemetry_number(
                    Some(value),
                    &format!("detent_limits.{key}"),
                    0.0,
                    max,
                    false,
                )?;
            }
        }
    }
    if let Some(value) = r.get("current_observer") {
        let obs = telemetry_object(Some(value), "current_observer")?;
        if obs.get("used").and_then(Value::as_bool) == Some(true)
            && obs.get("valid").and_then(Value::as_bool) != Some(true)
        {
            return Err("无效遥测：current_observer.used".into());
        }
        if let Some(offset) = obs.get("common_a") {
            telemetry_number(
                Some(offset),
                "current_observer.common_a",
                -MAX_KNOB_CURRENT,
                MAX_KNOB_CURRENT,
                false,
            )?;
        }
    }
    if let Some(from) = r.get("fault_from") {
        if r.get("state").and_then(Value::as_str) != Some("fault")
            || !matches!(
                from.as_str(),
                Some("idle" | "offsets" | "align" | "sweep" | "settle" | "active")
            )
        {
            return Err("无效遥测：fault_from".into());
        }
    }
    if let Some(v) = r.get("fault_motion") {
        let motion = telemetry_object(Some(v), "fault_motion")?;
        for (key, min, max) in [
            ("recent_speed", 0.0, f64::INFINITY),
            ("reversal_speed", 0.0, f64::INFINITY),
            ("target", -MAX_KNOB_CURRENT, MAX_KNOB_CURRENT),
        ] {
            if let Some(value) = motion.get(key) {
                telemetry_number(Some(value), &format!("fault_motion.{key}"), min, max, false)?;
            }
        }
        for key in ["angle", "velocity", "velocity_fast"] {
            telemetry_number(
                motion.get(key),
                &format!("fault_motion.{key}"),
                f64::NEG_INFINITY,
                f64::INFINITY,
                false,
            )?;
        }
    }
    if let Some(v) = r.get("fault_sample") {
        let sample = telemetry_object(Some(v), "fault_sample")?;
        if !sample.get("valid").is_some_and(Value::is_boolean) {
            return Err("无效遥测：fault_sample.valid".into());
        }
        for key in ["interval_us", "duration_us"] {
            telemetry_number(
                sample.get(key),
                &format!("fault_sample.{key}"),
                0.0,
                f64::INFINITY,
                false,
            )?;
        }
        telemetry_number(
            sample.get("age_us"),
            "fault_sample.age_us",
            f64::NEG_INFINITY,
            f64::INFINITY,
            false,
        )?;
        for key in ["start_tick", "end_tick"] {
            telemetry_number(
                sample.get(key),
                &format!("fault_sample.{key}"),
                -MAX_SAFE_INT_F64,
                MAX_SAFE_INT_F64,
                true,
            )?;
        }
        if let Some(w) = sample.get("adc_dma_words") {
            telemetry_array(
                Some(w),
                "fault_sample.adc_dma_words",
                2,
                0.0,
                f64::from(u32::MAX),
                true,
            )?;
        }
        if let Some(raw) = sample.get("adc_raw") {
            telemetry_array(Some(raw), "fault_sample.adc_raw", 2, 0.0, 4095.0, true)?;
        }
        if let Some(phase) = sample.get("adc_phase") {
            telemetry_array(Some(phase), "fault_sample.adc_phase", 2, 0.0, 2.0, true)?;
        }
    }
    if let Some(v) = r.get("diagnostic") {
        let diag = telemetry_object(Some(v), "diagnostic")?;
        for key in ["busy", "cancelled", "recovered"] {
            if !diag.get(key).is_some_and(Value::is_boolean) {
                return Err(format!("无效遥测：diagnostic.{key}"));
            }
        }
        for key in ["stage", "count", "muted_samples"] {
            telemetry_number(
                diag.get(key),
                &format!("diagnostic.{key}"),
                0.0,
                MAX_SAFE_INT_F64,
                true,
            )?;
        }
        for key in ["peak_speed", "peak_current"] {
            telemetry_number(
                diag.get(key),
                &format!("diagnostic.{key}"),
                0.0,
                f64::INFINITY,
                false,
            )?;
        }
        if let Some(off) = diag.get("offset") {
            telemetry_number(Some(off), "diagnostic.offset", 0.0, MAX_SAFE_INT_F64, true)?;
        }
        if let Some(samples) = diag.get("samples") {
            let Some(rows) = samples.as_array() else {
                return Err("无效遥测：diagnostic.samples".into());
            };
            for row in rows {
                let Some(cols) = row.as_array() else {
                    return Err("无效遥测：diagnostic.samples".into());
                };
                if !matches!(cols.len(), 12 | 16 | 17 | 20) {
                    return Err("无效遥测：diagnostic.samples".into());
                }
                for item in cols {
                    telemetry_number(
                        Some(item),
                        "diagnostic.samples",
                        f64::NEG_INFINITY,
                        f64::INFINITY,
                        false,
                    )?;
                }
            }
        }
    }
    Ok(())
}

pub fn validate_knob_wheel_gain(gain: f64) -> Result<(), String> {
    if !gain.is_finite() || !(0.1..=10.0).contains(&gain) {
        return Err("滚动速度倍率须为 0.1–10 的有限数值".into());
    }
    Ok(())
}

pub fn knob_wheel_gain_bounds(wheel: Option<&KnobUsbWheel>) -> Result<(f64, f64), String> {
    if let Some(w) = wheel {
        if let (Some(gain), Some(min), Some(max)) = (w.gain, w.gain_min, w.gain_max) {
            if w.supported
                && w.high_resolution_supported == Some(true)
                && matches!(w.resolution_multiplier, Some(1 | 120))
                && [gain, min, max]
                    .into_iter()
                    .all(|v| validate_knob_wheel_gain(v).is_ok())
                && min <= gain
                && gain <= max
                && (w.steps_per_turn - 36.0 * gain).abs() <= 0.0001
            {
                return Ok((to_fixed_6(min), to_fixed_6(max)));
            }
        }
    }
    Err("当前固件未提供完整有效的 USB 滚轮速度能力，请升级固件后重连".into())
}

pub fn parse_knob_telemetry(value: Value) -> Result<ParsedKnobTelemetry, String> {
    let Some(r) = value.as_object() else {
        return Err("旋钮回复不是 JSON 对象".into());
    };
    if r.get("ok") == Some(&Value::Bool(false))
        && r.get("error").and_then(Value::as_str) == Some("control_unavailable")
    {
        return Err("旋钮控制任务不可用，请复位设备后重试".into());
    }
    if let Some(transport) = r.get("transport") {
        if !matches!(
            transport.as_str(),
            Some("usb_serial_jtag" | "usb_otg_cdc" | "uart0")
        ) {
            return Err("未知旋钮调参通道".into());
        }
    }
    if let Some(wheel_val) = r.get("usb_wheel") {
        let wheel = telemetry_object(Some(wheel_val), "usb_wheel")?;
        for key in ["supported", "enabled", "mounted", "suspended", "ready"] {
            if !wheel.get(key).is_some_and(Value::is_boolean) {
                return Err(format!("无效遥测：usb_wheel.{key}"));
            }
        }
        telemetry_number(
            wheel.get("steps_per_turn"),
            "usb_wheel.steps_per_turn",
            f64::MIN_POSITIVE,
            f64::from(u32::MAX),
            false,
        )?;
        for key in ["reports", "steps"] {
            telemetry_number(
                wheel.get(key),
                &format!("usb_wheel.{key}"),
                0.0,
                f64::from(u32::MAX),
                true,
            )?;
        }
        if wheel
            .get("high_resolution_supported")
            .is_some_and(|v| !v.is_boolean())
        {
            return Err("无效遥测：usb_wheel.high_resolution_supported".into());
        }
        if wheel
            .get("resolution_multiplier")
            .is_some_and(|v| !matches!(v.as_u64(), Some(1 | 120)))
        {
            return Err("无效遥测：usb_wheel.resolution_multiplier".into());
        }
        if wheel
            .get("output_mode")
            .is_some_and(|v| !matches!(v.as_str(), Some("touchpad" | "wheel")))
        {
            return Err("无效遥测：usb_wheel.output_mode".into());
        }
        if let Some(units) = wheel.get("touchpad_units_per_turn") {
            telemetry_number(
                Some(units),
                "usb_wheel.touchpad_units_per_turn",
                432.0,
                43200.0,
                false,
            )?;
        }
        for key in ["gain", "gain_min", "gain_max"] {
            if let Some(value) = wheel.get(key) {
                telemetry_number(Some(value), &format!("usb_wheel.{key}"), 0.1, 10.0, false)?;
            }
        }
        if let (Some(gain), Some(min), Some(max)) = (
            wheel.get("gain").and_then(Value::as_f64),
            wheel.get("gain_min").and_then(Value::as_f64),
            wheel.get("gain_max").and_then(Value::as_f64),
        ) {
            if min > gain
                || gain > max
                || (wheel["steps_per_turn"].as_f64().unwrap() - 36.0 * gain).abs() > 0.0001
            {
                return Err("无效遥测：usb_wheel 倍率范围或每圈传统刻度不一致".into());
            }
        }
    }
    validate_optional_knob_telemetry(r)?;

    if r.get("device").and_then(Value::as_str) != Some("smartknob-s3")
        || r.get("protocol").and_then(Value::as_u64) != Some(1)
        || !r.get("ok").is_some_and(Value::is_boolean)
        || !matches!(
            r.get("state").and_then(Value::as_str),
            Some("idle" | "offsets" | "align" | "sweep" | "settle" | "active" | "fault")
        )
        || !r.get("fault").is_some_and(Value::is_string)
    {
        return Err("旋钮协议版本或设备身份不匹配".into());
    }
    if !r.get("current_valid").is_some_and(Value::is_boolean) {
        return Err("缺少电流有效性标志".into());
    }
    for key in [
        "angle",
        "velocity",
        "position",
        "sub_position",
        "iq",
        "id_current",
        "target",
        "magnet",
        "rejected_samples",
        "sample_us",
        "loop_us",
    ] {
        telemetry_number(r.get(key), key, f64::NEG_INFINITY, f64::INFINITY, false)?;
    }
    let magnet_max = if r.get("encoder").and_then(Value::as_str) == Some("MT6701") {
        15.0
    } else {
        255.0
    };
    telemetry_number(r.get("magnet"), "magnet", 0.0, magnet_max, true)?;
    for key in ["offset_noise_a", "offset_drift_a"] {
        if let Some(values) = r.get(key) {
            telemetry_array(Some(values), key, 3, 0.0, f64::INFINITY, false)?;
        }
    }
    for key in ["currents", "sense_volts", "offsets", "duty"] {
        telemetry_array(r.get(key), key, 3, f64::NEG_INFINITY, f64::INFINITY, false)?;
    }

    let Some(cfg) = r.get("config").and_then(Value::as_object) else {
        return Err("缺少设备参数".into());
    };
    for key in EDITABLE_SCALAR_KEYS {
        if cfg.get(key).and_then(value_as_finite_f64).is_none() {
            return Err(format!("无效参数：{key}"));
        }
    }
    let Some(cal) = r.get("calibration").and_then(Value::as_object) else {
        return Err("无效校准状态".into());
    };
    let dir_ok = cal
        .get("direction")
        .and_then(|v| value_is_safe_integer(v).then(|| v.as_f64().unwrap() as i64))
        .is_some_and(|d| d == -1 || d == 1);
    let pp_ok = cal
        .get("pole_pairs")
        .and_then(|v| value_is_safe_integer(v).then(|| v.as_f64().unwrap() as i64))
        == Some(7);
    if !cal.get("valid").is_some_and(Value::is_boolean)
        || !dir_ok
        || !pp_ok
        || cal
            .get("electrical_zero")
            .and_then(value_as_finite_f64)
            .is_none()
    {
        return Err("无效校准状态".into());
    }

    let mode_count = r
        .get("mode_count")
        .and_then(Value::as_u64)
        .map(|n| n as usize)
        .or_else(|| r.get("modes").and_then(Value::as_array).map(Vec::len))
        .unwrap_or(4);
    telemetry_number(
        cfg.get("mode"),
        "config.mode",
        0.0,
        (mode_count as f64) - 1.0,
        true,
    )?;

    if let Some(f_val) = cfg.get("frictionless") {
        let frictionless = telemetry_object(Some(f_val), "config.frictionless")?;
        for (key, bound) in FRICTIONLESS_BOUNDS {
            telemetry_number(
                frictionless.get(key),
                &format!("config.frictionless.{key}"),
                0.0,
                bound.max(fround(bound)),
                false,
            )?;
        }
    }

    let has_ref = r.contains_key("reference_config_version")
        || cfg.contains_key("reference_modes")
        || r.contains_key("reference_defaults");
    if has_ref {
        let ver = telemetry_number(
            r.get("reference_config_version"),
            "reference_config_version",
            1.0,
            2.0,
            true,
        )? as u8;
        let limit_max = if ver == 2 {
            MAX_KNOB_CURRENT
        } else {
            0.45_f64.max(fround(0.45))
        };
        telemetry_positive(
            r.get("reference_current_limit"),
            "reference_current_limit",
            limit_max,
        )?;
        validate_raw_reference_bank(cfg.get("reference_modes"), ver)
            .map_err(|e| format!("无效遥测：config.reference_modes：{e}"))?;
        if let Some(defaults) = r.get("reference_defaults") {
            validate_raw_reference_bank(Some(defaults), ver)
                .map_err(|e| format!("无效遥测：reference_defaults：{e}"))?;
        }
    } else if let Some(limit) = r.get("reference_current_limit") {
        telemetry_positive(
            Some(limit),
            "reference_current_limit",
            0.45_f64.max(fround(0.45)),
        )?;
    }

    validate_voltage_telemetry(r, cfg)?;

    let raw_gain = cfg["sense_gain"].as_f64().unwrap();
    let gain = SENSE_GAINS
        .iter()
        .copied()
        .find(|&v| (v - raw_gain).abs() < 1e-5)
        .ok_or_else(|| "无效采样增益".to_string())?;

    let wire_config = value["config"].clone();
    let mut telemetry: KnobTelemetry =
        serde_json::from_value(value).map_err(|e| format!("无效遥测：{e}"))?;

    if let Some(config) = &telemetry.config.cogging {
        validate_cogging(config)?;
    }
    if let Some(table) = &telemetry.cogging {
        if table.points == 0
            || table.current.abs() > fround(0.1)
            || !(0.0..=fround(0.1)).contains(&table.peak)
            || table
                .speed_rms_on
                .iter()
                .chain(&table.speed_rms_off)
                .any(|v| *v < 0.0)
        {
            return Err("无效遥测：cogging".into());
        }
    }
    if let Some(report) = &telemetry.cogging_report {
        if !(0.0..=1.0).contains(&report.progress)
            || report.pass > report.passes
            || report.elapsed_s < 0.0
        {
            return Err("无效遥测：cogging_report".into());
        }
    }

    // Normalize firmware float32 display/validation artifacts while preserving
    // wire_config verbatim for untouched fields on subsequent configure writes.
    telemetry.config.sense_gain = gain;
    telemetry.config.bus_voltage = to_fixed_6(telemetry.config.bus_voltage);
    telemetry.config.current_limit = to_fixed_6(telemetry.config.current_limit);
    telemetry.config.current_kp = to_fixed_6(telemetry.config.current_kp);
    telemetry.config.current_ki = to_fixed_6(telemetry.config.current_ki);
    telemetry.config.strength = to_fixed_6(telemetry.config.strength);
    telemetry.config.endstop = to_fixed_6(telemetry.config.endstop);
    telemetry.config.damping = to_fixed_6(telemetry.config.damping);
    telemetry.config.snap = to_fixed_6(telemetry.config.snap);
    if let Some(v) = telemetry.config.voltage_limit {
        telemetry.config.voltage_limit = Some(to_fixed_6(v));
    }
    for boundary in [PI / 180.0, PI] {
        if (telemetry.config.width - boundary).abs() < 1e-6 {
            telemetry.config.width = boundary;
        }
    }
    let voltage_max = knob_voltage_limit_max(telemetry.config.bus_voltage, Some(&telemetry));
    if let Some(v) = telemetry.config.voltage_limit {
        if (v - voltage_max).abs() < 1e-6 {
            telemetry.config.voltage_limit = Some(voltage_max);
        }
    }

    Ok(ParsedKnobTelemetry {
        telemetry,
        wire_config,
    })
}

fn frictionless_changed(
    cand: &KnobFrictionlessConfig,
    prev: Option<&KnobFrictionlessConfig>,
) -> bool {
    let Some(p) = prev else { return true };
    cand.friction != p.friction
        || cand.viscous != p.viscous
        || cand.scale != p.scale
        || cand.hold_kp != p.hold_kp
        || cand.hold_ki != p.hold_ki
}

fn reference_entry_to_json(entry: &KnobReferenceModeConfig) -> Value {
    serde_json::to_value(entry).unwrap_or_else(|_| Value::Object(Map::new()))
}

/// Builds the minimal wire `config` JSON object for a `configure` request,
/// preserving untouched float32 values and unknown device fields from `wire_config`
/// while ignoring any host-only fields in `config`.
pub fn knob_configure_payload(
    config: &KnobConfig,
    sample: &KnobTelemetry,
    wire_config: &Value,
) -> Result<Value, String> {
    let mut candidate = knob_editable_config(config);
    if sample.voltage_limit_automatic != Some(true) {
        let Some(v) = sample.config.voltage_limit else {
            return Err("设备缺少已确认的电压能力，请重新读取状态".into());
        };
        candidate.voltage_limit = Some(v);
    }
    if let Some(error) = validate_knob_config(
        &candidate,
        knob_current_limit_max(Some(sample)),
        knob_strength_max(Some(sample)),
        knob_voltage_limit_max(candidate.bus_voltage, Some(sample)),
        knob_mode_count(Some(sample)),
        sample.reference_config_version.unwrap_or(1),
    ) {
        return Err(error);
    }

    let original = wire_config
        .as_object()
        .ok_or_else(|| "缺少设备原始参数".to_string())?;
    let mut payload = original.clone();
    payload.remove("voltage_limit");
    payload.remove("cogging");
    payload.remove("frictionless");
    payload.remove("reference_modes");

    macro_rules! update_scalar {
        ($field:ident) => {
            if candidate.$field != sample.config.$field {
                payload.insert(stringify!($field).into(), json!(candidate.$field));
            }
        };
    }
    update_scalar!(bus_voltage);
    update_scalar!(sense_gain);
    update_scalar!(current_limit);
    update_scalar!(current_kp);
    update_scalar!(current_ki);
    update_scalar!(width);
    update_scalar!(strength);
    update_scalar!(endstop);
    update_scalar!(damping);
    update_scalar!(snap);
    update_scalar!(min_position);
    update_scalar!(max_position);
    update_scalar!(mode);

    // Only send the optional five-field group on an actual edit. Keep
    // unknown fields from the device, never from an untrusted draft.
    if let Some(next) = &candidate.cogging {
        if sample.config.cogging.as_ref() != Some(next) {
            let (Some(previous), Some(table), Some(raw)) = (
                sample.config.cogging.as_ref(),
                sample.cogging.as_ref(),
                original.get("cogging").and_then(Value::as_object),
            ) else {
                return Err("当前固件未提供齿槽补偿参数，请升级固件后重连".into());
            };
            if !matches!(sample.state, KnobRunState::Idle | KnobRunState::Active)
                || sample
                    .cogging_report
                    .as_ref()
                    .is_some_and(|report| report.busy)
            {
                return Err("请等待标定结束或处理故障后再调整齿槽补偿".into());
            }
            if next.enabled && !table.valid {
                return Err(knob_error_message("cogging_calibrate_first").into());
            }
            let mut group = raw.clone();
            let before = json!(previous);
            let after = json!(next);
            for key in [
                "enabled",
                "static_enabled",
                "mode_mask",
                "gain",
                "current_limit",
            ] {
                if before[key] != after[key] {
                    group.insert(key.into(), after[key].clone());
                }
            }
            payload.insert("cogging".into(), Value::Object(group));
        }
    }

    if let Some(cand_f) = &candidate.frictionless {
        if frictionless_changed(cand_f, sample.config.frictionless.as_ref()) {
            let mut f_obj = original
                .get("frictionless")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_else(|| {
                    serde_json::to_value(cand_f)
                        .ok()
                        .and_then(|v| v.as_object().cloned())
                        .unwrap_or_default()
                });
            let prev = sample.config.frictionless.as_ref();
            macro_rules! update_f {
                ($k:ident) => {
                    if prev.is_none_or(|p| cand_f.$k != p.$k) {
                        f_obj.insert(stringify!($k).into(), json!(cand_f.$k));
                    }
                };
            }
            update_f!(friction);
            update_f!(viscous);
            update_f!(scale);
            update_f!(hold_kp);
            update_f!(hold_ki);
            payload.insert("frictionless".into(), Value::Object(f_obj));
        }
    }

    if let Some(cand_modes) = &candidate.reference_modes {
        let Some(version) = sample
            .reference_config_version
            .filter(|&v| v == 1 || v == 2)
        else {
            return Err("当前固件尚未开放参考预设参数，请更新固件后重连".into());
        };
        let (Some(sample_modes), Some(wire_modes)) = (
            sample.config.reference_modes.as_ref(),
            original.get("reference_modes").and_then(Value::as_object),
        ) else {
            return Err("当前固件尚未开放参考预设参数，请更新固件后重连".into());
        };
        let mut changes = Map::new();
        for mode in REFERENCE_MODE_IDS {
            let (Some(edited), Some(previous)) = (cand_modes.get(mode), sample_modes.get(mode))
            else {
                continue;
            };
            if !reference_entry_changed(Some(edited), Some(previous)) {
                continue;
            }
            let mut entry = wire_modes
                .get(mode)
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_else(|| {
                    reference_entry_to_json(edited)
                        .as_object()
                        .cloned()
                        .unwrap_or_default()
                });
            macro_rules! update_ref {
                ($k:ident) => {
                    if edited.$k != previous.$k {
                        entry.insert(stringify!($k).into(), json!(edited.$k));
                    }
                };
            }
            update_ref!(position);
            update_ref!(min_position);
            update_ref!(max_position);
            update_ref!(width);
            update_ref!(endstop);
            update_ref!(snap);
            update_ref!(bias);
            update_ref!(strength);
            update_ref!(damping);
            update_ref!(scale);
            update_ref!(friction);
            update_ref!(click);
            if version == 2 {
                if edited.endstop_damping != previous.endstop_damping {
                    if let Some(v) = edited.endstop_damping {
                        entry.insert("endstop_damping".into(), json!(v));
                    }
                }
                if edited.click_enabled != previous.click_enabled {
                    if let Some(v) = edited.click_enabled {
                        entry.insert("click_enabled".into(), json!(v));
                    }
                }
            }
            if edited.bounded != previous.bounded {
                entry.insert("bounded".into(), json!(edited.bounded));
            }
            if edited.magnetic_positions != previous.magnetic_positions {
                entry.insert(
                    "magnetic_positions".into(),
                    json!(edited.magnetic_positions),
                );
            }
            changes.insert(mode.into(), Value::Object(entry));
        }
        if !changes.is_empty() {
            if sample.state != KnobRunState::Idle
                && !(sample.state == KnobRunState::Active
                    && sample.live_haptics_config == Some(true))
            {
                return Err("此固件请先停机，再修改参考参数；升级固件可在线调参".into());
            }
            payload.insert("reference_modes".into(), Value::Object(changes));
        }
    }

    if sample.voltage_limit_automatic != Some(true) {
        if let Some(v) = original.get("voltage_limit") {
            payload.insert("voltage_limit".into(), v.clone());
        }
    }

    Ok(Value::Object(payload))
}

pub fn validate_knob_request_size(request: &Value) -> Result<(), String> {
    let bytes = serde_json::to_vec(request).map_err(|e| e.to_string())?;
    if bytes.len() > MAX_REQUEST_BYTES {
        return Err("参数请求超过 USB 单帧容量，请分批应用参考模式参数".into());
    }
    Ok(())
}

pub fn knob_configure_request_error(
    config: &KnobConfig,
    sample: &KnobTelemetry,
    wire_config: &Value,
) -> Option<String> {
    let payload = match knob_configure_payload(config, sample, wire_config) {
        Ok(p) => p,
        Err(e) => return Some(e),
    };
    validate_knob_request_size(&json!({ "op": "configure", "config": payload })).err()
}

pub fn normalize_reference_defaults_merge(
    current: &KnobReferenceModeConfig,
    defaults: &KnobReferenceModeConfig,
) -> KnobReferenceModeConfig {
    let mut merged = defaults.clone();
    merged.extra = current.extra.clone();
    merged
}

pub fn merge_reference_modes_extra(
    target: &mut KnobReferenceModes,
    source: &BTreeMap<String, KnobReferenceModeConfig>,
) {
    for (k, v) in source {
        if let Some(entry) = target.get_mut(k) {
            entry.extra = v.extra.clone();
        }
    }
}
