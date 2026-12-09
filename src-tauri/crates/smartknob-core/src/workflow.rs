use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use specta::Type;

use crate::protocol::{knob_editable_config, knob_error_message, knob_reference_changed};
use crate::types::{KnobCalibrationOptions, KnobConfig, KnobRunState, KnobSimpleOp, KnobTelemetry};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
pub struct KnobEditor {
    pub base: KnobConfig,
    pub draft: KnobConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
pub struct ElectricalDraft {
    pub bus_voltage: f64,
    pub sense_gain: f64,
    pub current_kp: f64,
    pub current_ki: f64,
}

impl From<&KnobConfig> for ElectricalDraft {
    fn from(c: &KnobConfig) -> Self {
        Self {
            bus_voltage: c.bus_voltage,
            sense_gain: c.sense_gain,
            current_kp: c.current_kp,
            current_ki: c.current_ki,
        }
    }
}

pub fn same_knob_value(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(na), Value::Number(nb)) => match (na.as_f64(), nb.as_f64()) {
            (Some(fa), Some(fb)) => fa.to_bits() == fb.to_bits() || (fa == 0.0 && fb == 0.0),
            _ => na == nb,
        },
        (Value::Array(aa), Value::Array(ab)) => {
            aa.len() == ab.len() && aa.iter().zip(ab.iter()).all(|(x, y)| same_knob_value(x, y))
        }
        (Value::Object(oa), Value::Object(ob)) => {
            oa.len() == ob.len()
                && oa
                    .iter()
                    .all(|(k, va)| ob.get(k).is_some_and(|vb| same_knob_value(va, vb)))
        }
        _ => a == b,
    }
}

pub fn same_knob_config(a: &KnobConfig, b: &KnobConfig) -> bool {
    match (serde_json::to_value(a), serde_json::to_value(b)) {
        (Ok(va), Ok(vb)) => same_knob_value(&va, &vb),
        _ => a == b,
    }
}

pub fn create_knob_editor(config: &KnobConfig) -> KnobEditor {
    let editable = knob_editable_config(config);
    KnobEditor {
        base: editable.clone(),
        draft: editable,
    }
}

pub fn knob_editor_dirty(editor: &KnobEditor) -> bool {
    !same_knob_config(&editor.base, &editor.draft)
}

pub fn reconcile_knob_editor(editor: &KnobEditor, config: &KnobConfig) -> KnobEditor {
    if knob_editor_dirty(editor) {
        editor.clone()
    } else {
        create_knob_editor(config)
    }
}

pub fn knob_editor_conflict(editor: &KnobEditor, config: Option<&KnobConfig>) -> bool {
    config.is_some_and(|cfg| {
        knob_editor_dirty(editor) && !same_knob_config(&editor.base, &knob_editable_config(cfg))
    })
}

fn rebase_value(
    base: &Value,
    draft: &Value,
    sent: &Value,
    actual: &Value,
    submitted: &Value,
) -> Value {
    if same_knob_value(draft, submitted)
        && (same_knob_value(submitted, sent) || same_knob_value(submitted, base))
    {
        return actual.clone();
    }
    let (Some(d_obj), Some(a_obj)) = (draft.as_object(), actual.as_object()) else {
        return draft.clone();
    };
    let empty = Map::new();
    let b_obj = base.as_object().unwrap_or(&empty);
    let s_obj = sent.as_object().unwrap_or(&empty);
    let sub_obj = submitted.as_object().unwrap_or(&empty);
    let mut keys = BTreeSet::new();
    keys.extend(d_obj.keys().cloned());
    keys.extend(a_obj.keys().cloned());
    let mut out = Map::new();
    for key in keys {
        let bv = b_obj.get(&key).unwrap_or(&Value::Null);
        let dv = d_obj.get(&key).unwrap_or(&Value::Null);
        let sv = s_obj.get(&key).unwrap_or(&Value::Null);
        let av = a_obj.get(&key).unwrap_or(&Value::Null);
        let subv = sub_obj.get(&key).unwrap_or(&Value::Null);
        let merged = rebase_value(bv, dv, sv, av, subv);
        if !merged.is_null() {
            out.insert(key, merged);
        }
    }
    Value::Object(out)
}

pub fn acknowledge_knob_editor(
    editor: &KnobEditor,
    sent: &KnobConfig,
    actual: &KnobConfig,
    submitted: Option<&KnobConfig>,
) -> KnobEditor {
    let next = knob_editable_config(actual);
    let submitted_cfg = submitted.unwrap_or(sent);
    let rebased = match (
        serde_json::to_value(&editor.base),
        serde_json::to_value(&editor.draft),
        serde_json::to_value(sent),
        serde_json::to_value(&next),
        serde_json::to_value(submitted_cfg),
    ) {
        (Ok(b), Ok(d), Ok(s), Ok(a), Ok(sub)) => {
            serde_json::from_value(rebase_value(&b, &d, &s, &a, &sub))
                .unwrap_or_else(|_| editor.draft.clone())
        }
        _ => editor.draft.clone(),
    };
    KnobEditor {
        base: next,
        draft: rebased,
    }
}

pub fn knob_reference_apply_blocked(
    draft: &KnobConfig,
    base: &KnobConfig,
    state: KnobRunState,
    live_haptics_config: Option<bool>,
) -> bool {
    knob_reference_changed(draft, base)
        && state != KnobRunState::Idle
        && !(state == KnobRunState::Active && live_haptics_config == Some(true))
}

pub fn knob_sampling_ready(sample: &KnobTelemetry) -> bool {
    sample.state == KnobRunState::Idle
        && sample.sampling_restart_required != Some(true)
        && (sample.bus_voltage_sensing != Some(true) || sample.bus_voltage_valid == Some(true))
        && sample.adc_sample_valid != Some(false)
        && sample.encoder_age_us.is_none_or(|age| age <= 2000)
}

pub fn knob_auto_calibration_options(sample: &KnobTelemetry) -> KnobCalibrationOptions {
    let max_current = 0.25_f64.min(sample.config.current_limit);
    KnobCalibrationOptions {
        current: 0.16_f64.min(max_current),
        max_current,
        voltage: 3.0,
    }
}

pub fn knob_calibration_completed(sample: &KnobTelemetry) -> Result<bool, String> {
    if sample.state == KnobRunState::Fault || sample.fault != "none" {
        return Err(sample_error_text(sample));
    }
    if sample.state != KnobRunState::Idle {
        return Ok(false);
    }
    let failed_report = sample
        .calibration_report
        .as_ref()
        .is_some_and(|r| !r.passed || r.cancelled == Some(true));
    if !sample.calibration.valid || failed_report {
        return Err("自动校准未完成，启动已取消".into());
    }
    Ok(true)
}

pub fn sample_error_text(sample: &KnobTelemetry) -> String {
    let code = sample.error.as_deref().unwrap_or(&sample.fault);
    knob_error_message(code).to_string()
}

pub trait KnobStartupDevice {
    fn status(&mut self) -> Result<KnobTelemetry, String>;
    fn command(&mut self, op: KnobSimpleOp) -> Result<KnobTelemetry, String>;
    fn calibrate(&mut self, options: KnobCalibrationOptions) -> Result<KnobTelemetry, String>;
    fn is_cancelled(&self) -> bool {
        false
    }
    fn on_phase(&mut self, _phase: &str) {}
    fn sleep(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

#[derive(Debug, Clone, Copy)]
pub struct StartupTimeouts {
    pub ready: Duration,
    pub calibrate: Duration,
    pub enable: Duration,
    pub poll_interval: Duration,
}

impl Default for StartupTimeouts {
    fn default() -> Self {
        Self {
            ready: Duration::from_secs(5),
            calibrate: Duration::from_secs(130),
            enable: Duration::from_secs(5),
            poll_interval: Duration::from_millis(100),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StartupOutcome {
    pub sample: KnobTelemetry,
    pub already_active: bool,
    pub calibrated: bool,
}

fn wait_for<D, F>(
    device: &mut D,
    timeout: Duration,
    poll_interval: Duration,
    failure: &str,
    mut predicate: F,
) -> Result<KnobTelemetry, String>
where
    D: KnobStartupDevice,
    F: FnMut(&KnobTelemetry) -> Result<bool, String>,
{
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if device.is_cancelled() {
            return Err("操作已取消".into());
        }
        let sample = device.status()?;
        if !sample.ok {
            return Err(sample_error_text(&sample));
        }
        if sample.state == KnobRunState::Fault || sample.fault != "none" {
            return Err(sample_error_text(&sample));
        }
        if predicate(&sample)? {
            return Ok(sample);
        }
        if device.is_cancelled() {
            return Err("操作已取消".into());
        }
        device.sleep(poll_interval);
    }
    Err(failure.into())
}

/// Executes the deterministic SmartKnob startup sequence:
/// status -> waitFor ready -> (if uncalibrated: calibrate -> waitFor 130s -> save -> waitFor ready)
/// -> enable -> waitFor active.
pub fn run_knob_startup<D: KnobStartupDevice>(
    device: &mut D,
    timeouts: StartupTimeouts,
) -> Result<StartupOutcome, String> {
    let initial = device.status()?;
    if !initial.ok {
        return Err(sample_error_text(&initial));
    }
    if initial.state == KnobRunState::Active {
        return Ok(StartupOutcome {
            sample: initial,
            already_active: true,
            calibrated: false,
        });
    }
    if initial.state != KnobRunState::Idle || initial.fault != "none" {
        return Err("请等待当前动作结束或清除故障后启动".into());
    }

    device.on_phase("等待采样就绪");
    let sample = wait_for(
        device,
        timeouts.ready,
        timeouts.poll_interval,
        "采样或母线未就绪，请检查设备",
        |s| Ok(knob_sampling_ready(s)),
    )?;

    let mut calibrated = false;
    if !sample.calibration.valid {
        device.on_phase("自动校准 · 保持旋钮静置");
        let opts = knob_auto_calibration_options(&sample);
        let reply = device.calibrate(opts)?;
        if !reply.ok {
            return Err(sample_error_text(&reply));
        }
        wait_for(
            device,
            timeouts.calibrate,
            timeouts.poll_interval,
            "自动校准超时，启动已取消",
            knob_calibration_completed,
        )?;
        device.on_phase("保存本次校准和配置");
        let saved = device.command(KnobSimpleOp::Save)?;
        if !saved.ok {
            return Err(sample_error_text(&saved));
        }
        wait_for(
            device,
            timeouts.ready,
            timeouts.poll_interval,
            "保存后采样未就绪，启动已取消",
            |s| Ok(knob_sampling_ready(s)),
        )?;
        calibrated = true;
    }

    device.on_phase("启动力反馈 · 采样零点");
    let enabled = device.command(KnobSimpleOp::Enable)?;
    if !enabled.ok {
        return Err(sample_error_text(&enabled));
    }
    let active = wait_for(
        device,
        timeouts.enable,
        timeouts.poll_interval,
        "启动超时，请读取设备状态",
        |s| Ok(s.state == KnobRunState::Active),
    )?;
    Ok(StartupOutcome {
        sample: active,
        already_active: false,
        calibrated,
    })
}
