//! Versioned SmartKnob USB configuration and observation session.
//! Firmware owns motor settings and control. Connecting only reads status; detaching,
//! dropping a session, or losing transport never sends a motor command.
use crate::bindings::JsU64;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use serialport::SerialPort;
use smartknob_core::{
    knob_configure_payload, knob_error_message, knob_wheel_gain_bounds, parse_knob_telemetry,
    validate_knob_request_size, validate_knob_wheel_gain, KnobConfig, KnobReferenceModes,
    KnobRunState, KnobSimpleOp, KnobTelemetry, KnobWheelConfig, ParsedKnobTelemetry,
};
use specta::Type;
use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Mutex,
};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);
const DEADLINE: Duration = Duration::from_millis(1800);
const HANDSHAKE_DEADLINE: Duration = Duration::from_secs(3);
// Per-mode settings plus an explicitly requested default bank can exceed 16 KiB.
const MAX_LINE: usize = 32768;

trait KnobTransport: Read + Write + Send {}
impl<T: Read + Write + Send> KnobTransport for T {}

#[derive(Clone, Default, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct KnobSnapshot {
    pub connected: bool,
    #[specta(type = Option<specta_typescript::Number>)]
    pub session_id: Option<u64>,
    pub port_name: Option<String>,
}
#[derive(Debug)]
enum RequestError {
    Timeout,
    Transport(String),
}
struct Session {
    port: Box<dyn KnobTransport>,
    id: u64,
    sequence: u32,
    port_name: String,
    last_parsed: Option<ParsedKnobTelemetry>,
}
fn valid_request(request: &Value) -> bool {
    request.is_object()
        && matches!(
            request.get("op").and_then(Value::as_str),
            Some(
                "status"
                    | "configure"
                    | "preset"
                    | "calibrate"
                    | "calibrate_cogging"
                    | "enable"
                    | "disable"
                    | "clear"
                    | "zero"
                    | "pulse"
                    | "save"
                    | "wheel_enable"
                    | "wheel_disable"
                    | "wheel_configure"
            )
        )
        && request.to_string().len() <= 1900
        && (request["op"] != "calibrate"
            || request.as_object().is_some_and(|fields| fields.len() == 1))
        && (request["op"] != "configure" || request["config"].is_object())
        && (request["op"] != "preset"
            || (request.as_object().is_some_and(|fields| fields.len() == 2)
                && request["preset"]
                    .as_u64()
                    .is_some_and(|id| id <= u8::MAX.into())))
        && (request["op"] != "wheel_configure"
            || serde_json::from_value::<KnobWheelConfig>(request["wheel"].clone())
                .is_ok_and(|wheel| validate_knob_wheel_gain(wheel.gain).is_ok()))
}
fn matching_reply(line: &[u8], id: u32) -> Option<Value> {
    let value: Value = serde_json::from_slice(line).ok()?;
    (value["device"] == "smartknob-s3"
        && value["protocol"] == 1
        && value["id"] == id
        && value["ok"].is_boolean())
    .then_some(value)
}
struct ReplyDecoder {
    line: Vec<u8>,
    overflow: bool,
}
impl ReplyDecoder {
    fn new() -> Self {
        Self {
            line: Vec::with_capacity(2048),
            overflow: false,
        }
    }
    fn push(&mut self, byte: u8, id: u32) -> Option<Value> {
        if byte == b'\n' {
            let reply = (!self.overflow)
                .then(|| matching_reply(&self.line, id))
                .flatten();
            self.line.clear();
            self.overflow = false;
            reply
        } else {
            if self.line.len() < MAX_LINE && !self.overflow {
                self.line.push(byte);
            } else {
                self.overflow = true;
            }
            None
        }
    }
}
impl Session {
    fn request(&mut self, request: Value) -> Result<Value, String> {
        if !valid_request(&request) {
            return Err("无效的旋钮请求".into());
        }
        self.exchange(request).map_err(|error| match error {
            RequestError::Timeout => {
                "旋钮响应超时；连接已释放，设备运行状态和指令结果尚未确认。请重新连接读取状态"
                    .into()
            }
            RequestError::Transport(message) => message,
        })
    }

    fn identify(&mut self) -> Result<(), String> {
        // Opening a serial port can overlap a reboot. Retry only this read-only
        // probe; motor commands and established sessions are never retried.
        let deadline = Instant::now() + HANDSHAKE_DEADLINE;
        loop {
            match self.exchange(json!({"op": "status"})) {
                Ok(reply) => {
                    if reply["ok"] != true {
                        return Err(format!(
                            "旋钮未就绪：{}",
                            reply["error"].as_str().unwrap_or("未知错误")
                        ));
                    }
                    return Ok(());
                }
                Err(RequestError::Timeout) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(60));
                }
                Err(RequestError::Timeout) => return Err(
                    "串口已打开，但未收到 SmartKnob 协议 v1 回复。原生 USB 口需要 USB 调参固件；旧版 COM 固件请连接 COM 口.".replace('.', "。"),
                ),
                Err(RequestError::Transport(message)) => return Err(message),
            }
        }
    }

    fn exchange(&mut self, mut request: Value) -> Result<Value, RequestError> {
        self.sequence = (self.sequence % 2_000_000_000) + 1;
        request["id"] = json!(self.sequence);
        let mut bytes =
            serde_json::to_vec(&request).map_err(|e| RequestError::Transport(e.to_string()))?;
        bytes.push(b'\n');
        self.port.write_all(&bytes).map_err(|e| {
            RequestError::Transport(format!(
                "旋钮 USB 写入失败：{e}；请确认固件启用了当前 USB/COM 调参通道"
            ))
        })?;
        let end = Instant::now() + DEADLINE;
        let mut decoder = ReplyDecoder::new();
        let mut buffer = [0u8; 256];
        while Instant::now() < end {
            match self.port.read(&mut buffer) {
                Ok(count) => {
                    for byte in &buffer[..count] {
                        if let Some(reply) = decoder.push(*byte, self.sequence) {
                            return Ok(reply);
                        }
                    }
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted
                    ) => {}
                Err(e) => return Err(RequestError::Transport(format!("旋钮 USB 读取失败：{e}"))),
            }
        }
        Err(RequestError::Timeout)
    }
}
fn open_port(name: &str) -> Result<Box<dyn KnobTransport>, String> {
    let mut port = serialport::new(name, 115200)
        .timeout(Duration::from_millis(50))
        .flow_control(serialport::FlowControl::None)
        .dtr_on_open(false)
        .open_native()
        .map_err(|e| format!("无法打开旋钮串口：{e}"))?;
    // Do not pulse the ESP32 USB reset/boot control lines on attachment.
    port.write_data_terminal_ready(false)
        .map_err(|e| format!("无法设置旋钮 DTR：{e}"))?;
    port.write_request_to_send(false)
        .map_err(|e| format!("无法设置旋钮 RTS：{e}"))?;
    #[cfg(windows)]
    {
        // Extended firmware status exceeds Windows' default 4 KiB RX queue.
        serial_windows::configure_queues(&port, 65536, 8192)
            .map_err(|e| format!("无法设置旋钮 USB 接收缓冲：{e}"))?;
    }
    Ok(Box::new(port))
}
#[derive(Default)]
pub struct KnobState(Mutex<Option<Session>>);
impl KnobState {
    pub fn snapshot(&self) -> Result<KnobSnapshot, String> {
        let lock = self.0.lock().map_err(|_| "旋钮会话锁已损坏")?;
        Ok(lock
            .as_ref()
            .map_or_else(KnobSnapshot::default, |s| KnobSnapshot {
                connected: true,
                session_id: Some(s.id),
                port_name: Some(s.port_name.clone()),
            }))
    }
    fn connect(&self, name: &str) -> Result<KnobSnapshot, String> {
        self.disconnect(None)?;
        let port = open_port(name)?;
        let session = Session {
            port,
            id: NEXT_SESSION.fetch_add(1, Ordering::Relaxed),
            sequence: 0,
            port_name: name.into(),
            last_parsed: None,
        };
        self.establish(session)
    }
    fn establish(&self, mut session: Session) -> Result<KnobSnapshot, String> {
        // Attaching observes the running device without changing its mode,
        // calibration, persistent configuration, or enable state.
        session.identify()?;
        *self.0.lock().map_err(|_| "旋钮会话锁已损坏")? = Some(session);
        self.snapshot()
    }
    pub fn disconnect(&self, expected: Option<u64>) -> Result<(), String> {
        let mut lock = self.0.lock().map_err(|_| "旋钮会话锁已损坏")?;
        if expected.is_some_and(|id| lock.as_ref().is_none_or(|s| id != s.id)) {
            return Ok(());
        }
        // Releasing a connection is independent of the firmware's run state.
        // The explicit `disable` operation remains the only host stop request.
        lock.take();
        Ok(())
    }
    #[cfg(test)]
    fn request(&self, id: u64, request: Value) -> Result<Value, String> {
        if !valid_request(&request) {
            return Err("无效的旋钮请求".into());
        }
        let mut lock = self.0.lock().map_err(|_| "旋钮会话锁已损坏")?;
        let session = lock
            .as_mut()
            .filter(|s| s.id == id)
            .ok_or("旋钮会话已失效")?;
        let result = session.request(request);
        if result.is_err() {
            lock.take();
        }
        result
    }
    fn exchange_parsed(&self, id: u64, request: Value) -> Result<KnobTelemetry, String> {
        validate_knob_request_size(&request)?;
        if !valid_request(&request) {
            return Err("无效的旋钮请求".into());
        }
        let mut lock = self.0.lock().map_err(|_| "旋钮会话锁已损坏")?;
        let session = lock
            .as_mut()
            .filter(|s| s.id == id)
            .ok_or("旋钮会话已失效")?;
        if request["op"] == "preset" {
            let status = &session
                .last_parsed
                .as_ref()
                .ok_or("请先读取旋钮状态")?
                .telemetry;
            let index = request["preset"].as_u64().ok_or("缺少手感预设编号")? as usize;
            if status
                .motion_presets
                .as_ref()
                .and_then(|list| list.get(index))
                .is_none()
            {
                return Err("设备未提供此手感预设".into());
            }
            if !matches!(status.state, KnobRunState::Idle | KnobRunState::Active)
                || status.fault != "none"
            {
                return Err("请等待当前动作结束或清除故障后再选择预设".into());
            }
        }
        if request["op"] == "calibrate_cogging" {
            let status = &session
                .last_parsed
                .as_ref()
                .ok_or("请先读取旋钮状态")?
                .telemetry;
            let Some(report) = &status.cogging_report else {
                return Err("当前固件不支持齿槽标定".into());
            };
            if status.config.cogging.is_none() || status.cogging.is_none() {
                return Err("当前固件未提供齿槽补偿参数".into());
            }
            if status.state != KnobRunState::Idle || status.fault != "none" || report.busy {
                return Err("请先停机并清除故障后再进行齿槽标定".into());
            }
            if !status.calibration.valid
                || !status
                    .calibration_quality
                    .as_ref()
                    .is_some_and(|q| q.verified)
            {
                return Err(knob_error_message("verified_calibration_required").into());
            }
        }
        if request["op"] == "wheel_configure" {
            let (min, max) = knob_wheel_gain_bounds(
                session
                    .last_parsed
                    .as_ref()
                    .and_then(|p| p.telemetry.usb_wheel.as_ref()),
            )?;
            let gain = request["wheel"]["gain"]
                .as_f64()
                .ok_or("缺少滚轮速度倍率")?;
            if !(min..=max).contains(&gain) {
                return Err("滚动速度倍率超出设备允许范围".into());
            }
        }
        let parsed = session.request(request).and_then(parse_knob_telemetry);
        match parsed {
            Ok(mut sample) => {
                let defaults = sample.telemetry.reference_defaults.take();
                let mut telemetry = sample.telemetry.clone();
                telemetry.reference_defaults = defaults;
                session.last_parsed = Some(sample);
                Ok(telemetry)
            }
            Err(error) => {
                lock.take();
                Err(error)
            }
        }
    }
    pub fn wheel_configure(
        &self,
        id: u64,
        wheel: KnobWheelConfig,
    ) -> Result<KnobTelemetry, String> {
        validate_knob_wheel_gain(wheel.gain)?;
        self.exchange_parsed(id, json!({ "op": "wheel_configure", "wheel": wheel }))
    }
    pub fn status(&self, id: u64) -> Result<KnobTelemetry, String> {
        self.exchange_parsed(id, json!({ "op": "status" }))
    }
    pub fn command(&self, id: u64, op: KnobSimpleOp) -> Result<KnobTelemetry, String> {
        if matches!(op, KnobSimpleOp::WheelEnable | KnobSimpleOp::WheelDisable) {
            let lock = self.0.lock().map_err(|_| "旋钮会话锁已损坏")?;
            let session = lock
                .as_ref()
                .filter(|s| s.id == id)
                .ok_or("旋钮会话已失效")?;
            let supported = session
                .last_parsed
                .as_ref()
                .and_then(|p| p.telemetry.usb_wheel.as_ref())
                .is_some_and(|w| w.supported);
            if !supported {
                return Err("当前固件不支持 USB 滚轮，请升级固件后重连".into());
            }
        }
        self.exchange_parsed(id, json!({ "op": op.as_str() }))
    }
    pub fn configure(&self, id: u64, config: KnobConfig) -> Result<KnobTelemetry, String> {
        let mut lock = self.0.lock().map_err(|_| "旋钮会话锁已损坏")?;
        let session = lock
            .as_mut()
            .filter(|s| s.id == id)
            .ok_or("旋钮会话已失效")?;
        let Some(last) = session.last_parsed.as_ref() else {
            return Err("请先读取设备状态，再修改旋钮参数".into());
        };
        let payload = knob_configure_payload(&config, &last.telemetry, &last.wire_config)?;
        if payload.as_object().is_some_and(|fields| fields.is_empty()) {
            return Ok(last.telemetry.clone());
        }
        let request = json!({ "op": "configure", "config": payload });
        validate_knob_request_size(&request)?;
        if !valid_request(&request) {
            return Err("无效的旋钮请求".into());
        }
        let parsed = session.request(request).and_then(parse_knob_telemetry);
        match parsed {
            Ok(sample) => {
                let telemetry = sample.telemetry.clone();
                session.last_parsed = Some(sample);
                Ok(telemetry)
            }
            Err(error) => {
                lock.take();
                Err(error)
            }
        }
    }
    pub fn calibrate(&self, id: u64) -> Result<KnobTelemetry, String> {
        self.exchange_parsed(id, json!({ "op": "calibrate" }))
    }
    pub fn apply_preset(&self, id: u64, preset: u8) -> Result<KnobTelemetry, String> {
        self.exchange_parsed(id, json!({ "op": "preset", "preset": preset }))
    }
    pub fn reference_defaults(&self, id: u64) -> Result<KnobReferenceModes, String> {
        {
            let lock = self.0.lock().map_err(|_| "旋钮会话锁已损坏")?;
            let session = lock
                .as_ref()
                .filter(|s| s.id == id)
                .ok_or("旋钮会话已失效")?;
            let supported = matches!(
                session
                    .last_parsed
                    .as_ref()
                    .and_then(|p| p.telemetry.reference_config_version),
                Some(1 | 2)
            );
            if !supported {
                return Err("当前固件尚未开放参考预设参数，请更新固件后重连".into());
            }
        }
        let sample =
            self.exchange_parsed(id, json!({ "op": "status", "reference_defaults": true }))?;
        if !sample.ok {
            let code = sample.error.as_deref().unwrap_or("");
            let msg = if code.is_empty() {
                "读取参考默认参数失败"
            } else {
                knob_error_message(code)
            };
            return Err(msg.into());
        }
        sample
            .reference_defaults
            .ok_or_else(|| "设备没有提供参考默认参数".into())
    }
}
const BRACELET_LABEL_PREFIX: &str = "knob-bracelet-";
const BRACELET_DEFAULT_WIDTH: f64 = 520.0;
const BRACELET_DEFAULT_HEIGHT: f64 = 640.0;
const BRACELET_MIN_WIDTH: f64 = 136.0;
const BRACELET_MIN_HEIGHT: f64 = 168.0;
const BRACELET_MIN_PET_SIZE: f64 = 80.0;

#[derive(Clone, Debug, PartialEq)]
struct BraceletSavedWindow {
    inner_width: f64,
    inner_height: f64,
    stage_offset_x: f64,
    stage_offset_y: f64,
    frame_left_px: i32,
    frame_top_px: i32,
}

#[derive(Default)]
struct BraceletWindowRecord {
    pet_mode: bool,
    always_on_top: bool,
    saved_normal: Option<BraceletSavedWindow>,
}

#[derive(Default)]
pub struct BraceletWindowState(Mutex<HashMap<String, BraceletWindowRecord>>);

#[derive(Clone, Debug, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct BraceletModeRequest {
    pub pet_mode: bool,
    pub always_on_top: bool,
    pub stage_x: Option<f64>,
    pub stage_y: Option<f64>,
    pub stage_size: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct BraceletWindowMode {
    pub pet_mode: bool,
    pub always_on_top: bool,
}

#[derive(Clone, Copy, Debug)]
struct PhysicalBounds {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

fn ensure_bracelet_window(window: &tauri::WebviewWindow) -> Result<(), String> {
    if window.label().starts_with(BRACELET_LABEL_PREFIX) {
        Ok(())
    } else {
        Err("仅电子手串独立窗口支持此操作".into())
    }
}

fn bracelet_enter_pet_geometry(
    inner_size_px: (u32, u32),
    inner_pos_px: (i32, i32),
    outer_pos_px: (i32, i32),
    scale: f64,
    stage_x: Option<f64>,
    stage_y: Option<f64>,
    stage_size: Option<f64>,
) -> (BraceletSavedWindow, f64, (i32, i32)) {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let inner_width =
        (inner_size_px.0 as f64 / scale).clamp(BRACELET_MIN_WIDTH, BRACELET_DEFAULT_WIDTH);
    let inner_height =
        (inner_size_px.1 as f64 / scale).clamp(BRACELET_MIN_HEIGHT, BRACELET_DEFAULT_HEIGHT);
    let max_stage = inner_width.min(inner_height);
    let min_stage = BRACELET_MIN_PET_SIZE.min(max_stage);
    let pet_size = match stage_size {
        Some(size) if size.is_finite() && size > 0.0 => size.clamp(min_stage, max_stage),
        _ => max_stage,
    };
    let max_x = (inner_width - pet_size).max(0.0);
    let max_y = (inner_height - pet_size).max(0.0);
    let stage_offset_x = match stage_x {
        Some(x) if x.is_finite() => x.clamp(0.0, max_x),
        _ => max_x / 2.0,
    };
    let stage_offset_y = match stage_y {
        Some(y) if y.is_finite() => y.clamp(0.0, max_y),
        _ => max_y / 2.0,
    };
    let frame_left_px = inner_pos_px.0.saturating_sub(outer_pos_px.0);
    let frame_top_px = inner_pos_px.1.saturating_sub(outer_pos_px.1);
    let pet_x = inner_pos_px
        .0
        .saturating_add((stage_offset_x * scale).round() as i32);
    let pet_y = inner_pos_px
        .1
        .saturating_add((stage_offset_y * scale).round() as i32);
    let saved = BraceletSavedWindow {
        inner_width,
        inner_height,
        stage_offset_x,
        stage_offset_y,
        frame_left_px,
        frame_top_px,
    };
    (saved, pet_size, (pet_x, pet_y))
}

fn bracelet_restore_outer_position(
    pet_pos_px: (i32, i32),
    scale: f64,
    saved: &BraceletSavedWindow,
    bounds: Option<PhysicalBounds>,
) -> (i32, i32) {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let mut x = pet_pos_px
        .0
        .saturating_sub((saved.stage_offset_x * scale).round() as i32)
        .saturating_sub(saved.frame_left_px);
    let mut y = pet_pos_px
        .1
        .saturating_sub((saved.stage_offset_y * scale).round() as i32)
        .saturating_sub(saved.frame_top_px);
    if let Some(area) = bounds {
        let outer_w = (saved.inner_width * scale).round() as i32 + saved.frame_left_px * 2;
        let outer_h =
            (saved.inner_height * scale).round() as i32 + saved.frame_top_px + saved.frame_left_px;
        let max_x = area
            .x
            .saturating_add(area.width as i32)
            .saturating_sub(outer_w.min(area.width as i32));
        let max_y = area
            .y
            .saturating_add(area.height as i32)
            .saturating_sub(outer_h.min(area.height as i32));
        x = x.clamp(area.x, max_x.max(area.x));
        y = y.clamp(area.y, max_y.max(area.y));
    }
    (x, y)
}

/// The studio owns the serial session. Its companion only receives display frames.
#[tauri::command]
pub async fn knob_bracelet_window(
    window: tauri::WebviewWindow,
    channel: u32,
    open: bool,
) -> Result<(), String> {
    if window.label() != "main" {
        return Err("请从智能旋钮工作台打开电子手串".into());
    }
    let app = window.app_handle();
    let label = format!("{BRACELET_LABEL_PREFIX}{channel}");
    if let Some(child) = app.get_webview_window(&label) {
        if !open {
            if let Ok(mut records) = app.state::<BraceletWindowState>().0.lock() {
                records.remove(&label);
            }
            return child.destroy().map_err(|error| error.to_string());
        }
        child.unminimize().map_err(|error| error.to_string())?;
        child.show().map_err(|error| error.to_string())?;
        return child.set_focus().map_err(|error| error.to_string());
    }
    if open {
        crate::desktop::ensure_foreground(app)?;
        let url = tauri::WebviewUrl::App(format!("bracelet.html?channel={channel}").into());
        let created = tauri::WebviewWindowBuilder::new(app, &label, url)
            .title("电子手串 · Smart Knob")
            .transparent(true)
            .shadow(false)
            .decorations(true)
            .resizable(true)
            .maximizable(false)
            .inner_size(BRACELET_DEFAULT_WIDTH, BRACELET_DEFAULT_HEIGHT)
            .min_inner_size(BRACELET_MIN_WIDTH, BRACELET_MIN_HEIGHT)
            .max_inner_size(BRACELET_DEFAULT_WIDTH, BRACELET_DEFAULT_HEIGHT)
            .center()
            .build()
            .map_err(|error| format!("无法打开电子手串：{error}"))?;
        let app_handle = app.clone();
        let tracked_label = label;
        created.on_window_event(move |event| {
            if matches!(event, tauri::WindowEvent::Destroyed) {
                if let Ok(mut records) = app_handle.state::<BraceletWindowState>().0.lock() {
                    records.remove(&tracked_label);
                }
            }
        });
    }
    Ok(())
}

#[tauri::command]
pub async fn knob_bracelet_set_mode(
    window: tauri::WebviewWindow,
    request: BraceletModeRequest,
) -> Result<BraceletWindowMode, String> {
    ensure_bracelet_window(&window)?;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let target = window.clone();
    window
        .run_on_main_thread(move || {
            let result = apply_bracelet_window_mode(&target, request);
            let _ = tx.send(result);
        })
        .map_err(|error| format!("无法切换电子手串窗口模式：{error}"))?;
    rx.await
        .map_err(|_| "电子手串窗口模式切换已取消".to_string())?
}

fn apply_bracelet_window_mode(
    window: &tauri::WebviewWindow,
    request: BraceletModeRequest,
) -> Result<BraceletWindowMode, String> {
    let label = window.label().to_string();
    let app = window.app_handle();
    let state = app.state::<BraceletWindowState>();
    let (was_pet, saved_normal) = {
        let records = state.0.lock().map_err(|_| "电子手串窗口状态锁已损坏")?;
        records
            .get(&label)
            .map(|record| (record.pet_mode, record.saved_normal.clone()))
            .unwrap_or((false, None))
    };

    if request.pet_mode == was_pet {
        window
            .set_always_on_top(request.always_on_top)
            .map_err(|error| error.to_string())?;
        let mut records = state.0.lock().map_err(|_| "电子手串窗口状态锁已损坏")?;
        let record = records.entry(label).or_default();
        record.always_on_top = request.always_on_top;
        return Ok(BraceletWindowMode {
            pet_mode: record.pet_mode,
            always_on_top: record.always_on_top,
        });
    }

    let scale = window.scale_factor().map_err(|error| error.to_string())?;
    if request.pet_mode {
        let inner_size = window.inner_size().map_err(|error| error.to_string())?;
        let inner_pos = window.inner_position().map_err(|error| error.to_string())?;
        let outer_pos = window.outer_position().map_err(|error| error.to_string())?;
        let (saved, pet_size, (pet_x, pet_y)) = bracelet_enter_pet_geometry(
            (inner_size.width, inner_size.height),
            (inner_pos.x, inner_pos.y),
            (outer_pos.x, outer_pos.y),
            scale,
            request.stage_x,
            request.stage_y,
            request.stage_size,
        );
        window
            .set_resizable(false)
            .map_err(|error| error.to_string())?;
        let _ = window.set_shadow(false);
        window
            .set_decorations(false)
            .map_err(|error| error.to_string())?;
        window
            .set_min_size::<tauri::LogicalSize<f64>>(None)
            .map_err(|error| error.to_string())?;
        window
            .set_max_size::<tauri::LogicalSize<f64>>(None)
            .map_err(|error| error.to_string())?;
        window
            .set_size(tauri::LogicalSize::new(pet_size, pet_size))
            .map_err(|error| error.to_string())?;
        window
            .set_position(tauri::PhysicalPosition::new(pet_x, pet_y))
            .map_err(|error| error.to_string())?;
        window
            .set_always_on_top(request.always_on_top)
            .map_err(|error| error.to_string())?;
        let mut records = state.0.lock().map_err(|_| "电子手串窗口状态锁已损坏")?;
        let record = records.entry(label).or_default();
        record.pet_mode = true;
        record.always_on_top = request.always_on_top;
        record.saved_normal = Some(saved);
    } else {
        let pet_pos = window.outer_position().map_err(|error| error.to_string())?;
        let saved = saved_normal.unwrap_or(BraceletSavedWindow {
            inner_width: BRACELET_DEFAULT_WIDTH,
            inner_height: BRACELET_DEFAULT_HEIGHT,
            stage_offset_x: 0.0,
            stage_offset_y: 0.0,
            frame_left_px: 0,
            frame_top_px: 0,
        });
        let bounds = window.current_monitor().ok().flatten().map(|monitor| {
            let area = monitor.work_area();
            PhysicalBounds {
                x: area.position.x,
                y: area.position.y,
                width: area.size.width,
                height: area.size.height,
            }
        });
        let (restore_x, restore_y) =
            bracelet_restore_outer_position((pet_pos.x, pet_pos.y), scale, &saved, bounds);
        window
            .set_decorations(true)
            .map_err(|error| error.to_string())?;
        window
            .set_min_size(Some(tauri::LogicalSize::new(
                BRACELET_MIN_WIDTH,
                BRACELET_MIN_HEIGHT,
            )))
            .map_err(|error| error.to_string())?;
        window
            .set_max_size(Some(tauri::LogicalSize::new(
                BRACELET_DEFAULT_WIDTH,
                BRACELET_DEFAULT_HEIGHT,
            )))
            .map_err(|error| error.to_string())?;
        window
            .set_resizable(true)
            .map_err(|error| error.to_string())?;
        window
            .set_size(tauri::LogicalSize::new(
                saved.inner_width,
                saved.inner_height,
            ))
            .map_err(|error| error.to_string())?;
        window
            .set_position(tauri::PhysicalPosition::new(restore_x, restore_y))
            .map_err(|error| error.to_string())?;
        window
            .set_always_on_top(request.always_on_top)
            .map_err(|error| error.to_string())?;
        let mut records = state.0.lock().map_err(|_| "电子手串窗口状态锁已损坏")?;
        let record = records.entry(label).or_default();
        record.pet_mode = false;
        record.always_on_top = request.always_on_top;
        record.saved_normal = None;
    }

    Ok(BraceletWindowMode {
        pet_mode: request.pet_mode,
        always_on_top: request.always_on_top,
    })
}

#[tauri::command]
pub async fn knob_bracelet_start_dragging(window: tauri::WebviewWindow) -> Result<(), String> {
    ensure_bracelet_window(&window)?;
    window.start_dragging().map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn knob_bracelet_close(window: tauri::WebviewWindow) -> Result<(), String> {
    ensure_bracelet_window(&window)?;
    window.close().map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn knob_connect(app: AppHandle, port_name: String) -> Result<KnobSnapshot, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let lifecycle = app.state::<crate::commands::ProductSessionLifecycle>();
        let _guard = lifecycle.0.lock().map_err(|_| "产品会话锁已损坏")?;
        crate::desktop::ensure_foreground(&app)?;
        app.state::<crate::firmware::FirmwareState>()
            .ensure_idle()?;
        let name = port_name.trim();
        if !crate::commands::list_serial_ports()?
            .iter()
            .any(|p| p.name == name)
        {
            return Err("串口不可用，请刷新列表".into());
        }
        crate::desktop::disconnect_products(&app)?;
        app.state::<KnobState>().connect(name)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn knob_disconnect(
    app: AppHandle,
    expected_session_id: Option<JsU64>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let lifecycle = app.state::<crate::commands::ProductSessionLifecycle>();
        let _guard = lifecycle.0.lock().map_err(|_| "产品会话锁已损坏")?;
        app.state::<KnobState>()
            .disconnect(expected_session_id.map(Into::into))
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn knob_status(
    app: AppHandle,
    expected_session_id: JsU64,
) -> Result<KnobTelemetry, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<KnobState>().status(expected_session_id.0)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn knob_command(
    app: AppHandle,
    expected_session_id: JsU64,
    op: KnobSimpleOp,
) -> Result<KnobTelemetry, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<KnobState>().command(expected_session_id.0, op)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn knob_wheel_configure(
    app: AppHandle,
    expected_session_id: JsU64,
    wheel: KnobWheelConfig,
) -> Result<KnobTelemetry, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<KnobState>()
            .wheel_configure(expected_session_id.0, wheel)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn knob_configure(
    app: AppHandle,
    expected_session_id: JsU64,
    config: KnobConfig,
) -> Result<KnobTelemetry, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<KnobState>()
            .configure(expected_session_id.0, config)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub fn knob_snapshot(app: AppHandle) -> Result<KnobSnapshot, String> {
    app.state::<KnobState>().snapshot()
}
#[tauri::command]
pub async fn knob_calibrate(
    app: AppHandle,
    expected_session_id: JsU64,
) -> Result<KnobTelemetry, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<KnobState>().calibrate(expected_session_id.0)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn knob_apply_preset(
    app: AppHandle,
    expected_session_id: JsU64,
    preset: u8,
) -> Result<KnobTelemetry, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<KnobState>()
            .apply_preset(expected_session_id.0, preset)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn knob_reference_defaults(
    app: AppHandle,
    expected_session_id: JsU64,
) -> Result<KnobReferenceModes, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<KnobState>()
            .reference_defaults(expected_session_id.0)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[cfg(test)]
mod tests {
    use super::*;
    use smartknob_core::KnobWheelOutputMode;
    use std::collections::VecDeque;
    use std::sync::Arc;

    #[derive(Default)]
    struct MockState {
        requests: Vec<Value>,
        reply: Option<Value>,
        incoming: VecDeque<u8>,
        fail_read: bool,
        dropped: bool,
    }
    struct MockPort(Arc<Mutex<MockState>>);
    impl Read for MockPort {
        fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
            let mut state = self.0.lock().unwrap();
            if state.fail_read {
                return Err(std::io::Error::new(ErrorKind::BrokenPipe, "USB removed"));
            }
            let count = bytes.len().min(137).min(state.incoming.len());
            for byte in &mut bytes[..count] {
                *byte = state.incoming.pop_front().unwrap();
            }
            Ok(count)
        }
    }
    impl Write for MockPort {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            let request: Value = serde_json::from_slice(bytes).unwrap();
            let mut state = self.0.lock().unwrap();
            let mut reply = state.reply.clone().unwrap_or_else(|| {
                json!({"device":"smartknob-s3","protocol":1,"ok":true,"state":"active",
                    "config":{"mode":16},"mode_count":17,"frictionless":{"phase":2}})
            });
            reply["id"] = request["id"].clone();
            state.incoming.extend(serde_json::to_vec(&reply).unwrap());
            state.incoming.push_back(b'\n');
            state.requests.push(request);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            panic!("serial flush may block indefinitely on Windows")
        }
    }
    impl Drop for MockPort {
        fn drop(&mut self) {
            self.0.lock().unwrap().dropped = true;
        }
    }
    fn mock_session(id: u64) -> (Session, Arc<Mutex<MockState>>) {
        let mock = Arc::new(Mutex::new(MockState::default()));
        (
            Session {
                port: Box::new(MockPort(mock.clone())),
                id,
                sequence: 0,
                port_name: "mock".into(),
                last_parsed: None,
            },
            mock,
        )
    }
    #[test]
    fn cogging_scan_requires_verified_idle_device_and_is_never_automatic() {
        let packet: Value = serde_json::from_str(include_str!(
            "../../src/lib/__fixtures__/knob-v32-status.json"
        ))
        .unwrap();
        let (session, mock) = mock_session(32);
        let state = KnobState::default();
        mock.lock().unwrap().reply = Some(packet.clone());
        state.establish(session).unwrap();
        let scan = || state.command(32, KnobSimpleOp::CalibrateCogging);
        assert!(scan().is_err()); // No parsed status yet.
        for (field, value) in [
            ("/state", json!("active")),
            ("/fault", json!("overcurrent")),
            ("/calibration_quality/verified", json!(false)),
            ("/calibration/valid", json!(false)),
            ("/cogging_report/busy", json!(true)),
            ("/cogging_report", Value::Null),
        ] {
            let mut blocked = packet.clone();
            *blocked.pointer_mut(field).unwrap() = value;
            mock.lock().unwrap().reply = Some(blocked);
            state.status(32).unwrap();
            assert!(scan().is_err());
        }
        mock.lock().unwrap().reply = Some(packet.clone());
        state.status(32).unwrap();
        assert!(mock
            .lock()
            .unwrap()
            .requests
            .iter()
            .all(|r| r["op"] == "status"));
        let mut started = packet;
        started["state"] = json!("offsets");
        started["cogging_report"]["busy"] = json!(true);
        mock.lock().unwrap().reply = Some(started);
        assert!(scan().unwrap().cogging_report.unwrap().busy);
        assert!(scan().is_err());
        let guard = mock.lock().unwrap();
        assert_eq!(guard.requests.last().unwrap()["op"], "calibrate_cogging");
        assert_eq!(
            guard
                .requests
                .iter()
                .filter(|r| r["op"] != "status")
                .count(),
            1
        );
    }

    #[test]
    fn wheel_configure_validates_required_gain_before_writing() {
        for wheel in [
            json!(null),
            json!({}),
            json!({"gain":"1"}),
            json!({"gain":null}),
            json!({"gain":0.099}),
            json!({"gain":10.001}),
            json!({"gain":1,"enabled":true}),
        ] {
            assert!(!valid_request(
                &json!({"op":"wheel_configure","wheel":wheel})
            ));
        }
        assert!(!valid_request(&json!({"op":"wheel_configure"})));
        for gain in [0.1, 0.125, 1.0, 10.0] {
            assert!(valid_request(
                &json!({"op":"wheel_configure","wheel":{"gain":gain}})
            ));
        }
    }

    #[test]
    fn wheel_configure_is_capability_gated_and_independent_of_active_motor() {
        let mut packet: Value = serde_json::from_str(include_str!(
            "../../src/lib/__fixtures__/knob-v22-status.json"
        ))
        .unwrap();
        packet["state"] = json!("active");
        let (mut session, mock) = mock_session(91);
        session.last_parsed = Some(parse_knob_telemetry(packet.clone()).unwrap());
        let state = KnobState::default();
        state.establish(session).unwrap();
        assert_eq!(
            mock.lock().unwrap().requests,
            vec![json!({"op":"status","id":1})]
        );
        mock.lock().unwrap().requests.clear();
        assert!(state
            .wheel_configure(91, KnobWheelConfig { gain: 1.0 })
            .unwrap_err()
            .contains("升级固件"));
        assert!(state.snapshot().unwrap().connected);
        assert!(mock.lock().unwrap().requests.is_empty());

        packet["usb_wheel"] = json!({"supported":true,"enabled":false,"mounted":true,"suspended":false,"ready":false,
            "steps_per_turn":36,"reports":0,"steps":0,"high_resolution_supported":true,"resolution_multiplier":120,
            "gain":1,"gain_min":0.1,"gain_max":10});
        state.0.lock().unwrap().as_mut().unwrap().last_parsed =
            Some(parse_knob_telemetry(packet.clone()).unwrap());
        for gain in [f64::NAN, f64::INFINITY, 0.099, 10.001] {
            assert!(state.wheel_configure(91, KnobWheelConfig { gain }).is_err());
        }
        assert!(state
            .wheel_configure(92, KnobWheelConfig { gain: 0.125 })
            .is_err());
        assert!(mock.lock().unwrap().requests.is_empty());
        packet["usb_wheel"]["gain"] = json!(0.125);
        packet["usb_wheel"]["steps_per_turn"] = json!(4.5);
        mock.lock().unwrap().reply = Some(packet.clone());
        let reply = state
            .wheel_configure(91, KnobWheelConfig { gain: 0.125 })
            .unwrap();
        assert_eq!(reply.state, smartknob_core::KnobRunState::Active);
        assert!(!reply.usb_wheel.unwrap().enabled);
        assert_eq!(
            serde_json::to_value(reply.calibration).unwrap(),
            packet["calibration"]
        );
        assert_eq!(
            mock.lock().unwrap().requests,
            vec![json!({"id":2,"op":"wheel_configure","wheel":{"gain":0.125}})]
        );

        packet["ok"] = json!(false);
        packet["error"] = json!("busy");
        mock.lock().unwrap().reply = Some(packet);
        assert!(
            !state
                .wheel_configure(91, KnobWheelConfig { gain: 2.0 })
                .unwrap()
                .ok
        );
        assert!(state.snapshot().unwrap().connected);
        mock.lock().unwrap().fail_read = true;
        assert!(state
            .wheel_configure(91, KnobWheelConfig { gain: 2.0 })
            .is_err());
        assert!(!state.snapshot().unwrap().connected);
        assert_eq!(mock.lock().unwrap().requests.len(), 3);
    }

    #[test]
    fn wheel_switch_only_sends_device_operations() {
        let (mut session, mock) = mock_session(7);
        for op in ["wheel_enable", "wheel_disable"] {
            let reply = session.request(json!({"op": op})).unwrap();
            assert_eq!(reply["state"], "active");
        }
        let state = mock.lock().unwrap();
        assert_eq!(state.requests.len(), 2);
        assert_eq!(state.requests[0], json!({"op":"wheel_enable", "id":1}));
        assert_eq!(state.requests[1], json!({"op":"wheel_disable", "id":2}));
    }

    #[test]
    fn attach_observes_active_motor_and_detach_only_releases_port() {
        let (session, mock) = mock_session(7);
        let state = KnobState::default();
        assert!(state.establish(session).unwrap().connected);
        let reply = state.request(7, json!({"op":"status"})).unwrap();
        assert_eq!(reply["state"], "active");
        assert_eq!(reply["config"]["mode"], 16);
        state.disconnect(Some(7)).unwrap();
        assert!(!state.snapshot().unwrap().connected);
        let trace = mock.lock().unwrap();
        assert!(trace.dropped);
        assert_eq!(trace.requests.len(), 2);
        assert!(trace
            .requests
            .iter()
            .all(|request| request["op"] == "status"));
    }
    #[test]
    fn dropping_active_session_does_not_send_a_motor_command() {
        let (session, mock) = mock_session(7);
        let state = KnobState::default();
        state.establish(session).unwrap();
        drop(state);
        let trace = mock.lock().unwrap();
        assert!(trace.dropped);
        assert_eq!(trace.requests.len(), 1);
        assert_eq!(trace.requests[0]["op"], "status");
    }
    #[test]
    fn stale_session_cannot_mutate_or_detach_another_connection() {
        let (session, mock) = mock_session(7);
        let state = KnobState::default();
        state.establish(session).unwrap();
        assert!(state.request(6, json!({"op":"enable"})).is_err());
        state.disconnect(Some(6)).unwrap();
        assert_eq!(state.snapshot().unwrap().session_id, Some(7));
        assert_eq!(mock.lock().unwrap().requests.len(), 1);
    }
    #[test]
    fn transport_error_releases_without_retry_or_implicit_disable() {
        let (session, mock) = mock_session(7);
        let state = KnobState::default();
        state.establish(session).unwrap();
        mock.lock().unwrap().fail_read = true;
        assert!(state.request(7, json!({"op":"enable"})).is_err());
        assert!(!state.snapshot().unwrap().connected);
        let trace = mock.lock().unwrap();
        assert!(trace.dropped);
        assert_eq!(trace.requests.len(), 2);
        assert_eq!(trace.requests[1]["op"], "enable");
    }
    #[test]
    fn firmware_rejection_keeps_connection_and_unknown_configuration_fields() {
        let (session, mock) = mock_session(7);
        let state = KnobState::default();
        state.establish(session).unwrap();
        mock.lock().unwrap().reply = Some(json!({"device":"smartknob-s3","protocol":1,
            "ok":false,"error":"frictionless_range","state":"active","config":{"mode":16}}));
        let config = json!({"mode":16,"future_extension":{"keep":true},
            "frictionless":{"friction":0.022,"viscous":0.000304,"scale":1,"hold_kp":0.016,"hold_ki":0.024}});
        let reply = state
            .request(7, json!({"op":"configure","config":config}))
            .unwrap();
        assert_eq!(reply["ok"], false);
        assert!(state.snapshot().unwrap().connected);
        assert_eq!(mock.lock().unwrap().requests[1]["config"], config);
        assert!(state.request(7, json!({"op":"unknown"})).is_err());
        assert!(state.snapshot().unwrap().connected);
        assert_eq!(mock.lock().unwrap().requests.len(), 2);
    }
    #[test]
    #[ignore = "Requires an idle, calibrated USB G431 on SMARTKNOB_G431_TEST_PORT. Changes RAM only."]
    fn real_g431_device_owned_motion_presets() -> Result<(), String> {
        let port = std::env::var("SMARTKNOB_G431_TEST_PORT").map_err(|e| e.to_string())?;
        let state = KnobState::default();
        let id = state.connect(&port)?.session_id.ok_or("no session")?;
        let idle = |s: &KnobTelemetry| {
            if s.ok
                && s.firmware.as_deref() == Some("stm32g431-g2208-v1")
                && s.state == KnobRunState::Idle
                && s.fault == "none"
                && s.calibration.valid
                && s.adc_sample_valid == Some(true)
                && s.bus_voltage_valid == Some(true)
                && !s.current_valid
                && s.duty.iter().all(|d| *d == 0.0)
                && s.target == 0.0
                && s.velocity.abs() < 0.5
            {
                Ok(())
            } else {
                Err("idle G431 required".to_owned())
            }
        };
        let first = state.status(id)?;
        idle(&first)?;
        let labels = first
            .motion_presets
            .as_ref()
            .ok_or("missing device presets")?;
        let defaults = state.reference_defaults(id)?;
        if labels.len() != 6 || defaults.len() != 12 {
            return Err("missing device defaults".into());
        }
        // Retain only the exact five affected wire fields for this idle test.
        let restore: Value = {
            let lock = state.0.lock().unwrap();
            let original = &lock
                .as_ref()
                .unwrap()
                .last_parsed
                .as_ref()
                .unwrap()
                .wire_config;
            ["mode", "width", "strength", "damping", "snap"]
                .into_iter()
                .map(|key| (key, original[key].clone()))
                .collect()
        };
        let exercise = || -> Result<(), String> {
            let mut seen = Vec::new();
            for index in 0..labels.len() {
                idle(&state.status(id)?)?;
                let reply = state.apply_preset(id, index as u8)?;
                idle(&reply)?;
                let status = state.status(id)?;
                idle(&status)?;
                let mut expected = first.config.clone();
                let c = &reply.config;
                expected.mode = c.mode;
                expected.width = c.width;
                expected.strength = c.strength;
                expected.damping = c.damping;
                expected.snap = c.snap;
                if c != &expected
                    || status.config != expected
                    || seen.contains(c)
                    || status.calibration != first.calibration
                    || status.motion_presets != first.motion_presets
                {
                    return Err(
                        "preset changed unrelated fields, duplicated a setting or failed readback"
                            .into(),
                    );
                }
                seen.push(expected);
            }
            let mut mode_only = state.status(id)?.config;
            mode_only.mode = first.config.mode;
            if state.configure(id, mode_only.clone())?.config != mode_only {
                return Err("mode switch changed unrelated fields".into());
            }
            Ok(())
        };
        let result = exercise();
        idle(&state.status(id)?)?;
        state.exchange_parsed(id, json!({"op":"configure","config":restore}))?;
        let after = state.status(id)?;
        idle(&after)?;
        if after.config != first.config
            || after.calibration != first.calibration
            || after.calibration_quality != first.calibration_quality
            || state.reference_defaults(id)? != defaults
        {
            return Err("configuration was not restored".into());
        }
        state.disconnect(Some(id))?;
        let new_id = state.connect(&port)?.session_id.ok_or("reconnect failed")?;
        if state.apply_preset(new_id, 0).is_ok() {
            return Err("stale preset capability".into());
        }
        let reconnect = state.status(new_id)?;
        idle(&reconnect)?;
        state.disconnect(Some(new_id))?;
        if reconnect.config != first.config || reconnect.calibration != first.calibration {
            return Err("unexpected configuration after reconnect".into());
        }
        result
    }

    #[test]
    fn preset_and_calibration_never_send_desktop_motor_settings() {
        let mut packet: Value = serde_json::from_str(include_str!(
            "../../src/lib/__fixtures__/knob-v22-status.json"
        ))
        .unwrap();
        packet["firmware"] = json!("stm32g431-g2208-v1");
        packet["state"] = json!("idle");
        packet["fault"] = json!("none");
        let (session, mock) = mock_session(42);
        let state = KnobState::default();
        mock.lock().unwrap().reply = Some(packet.clone());
        state.establish(session).unwrap();
        assert!(state.apply_preset(42, 0).is_err());
        let initial = state.status(42).unwrap();
        state.configure(42, initial.config).unwrap();
        assert!(state.apply_preset(42, 0).is_err());
        packet["motion_presets"] = json!(["设备选项"]);
        mock.lock().unwrap().reply = Some(packet);
        state.status(42).unwrap();
        assert!(state.apply_preset(41, 0).is_err());
        assert!(state.apply_preset(42, 1).is_err());
        assert!(!valid_request(
            &json!({"op":"preset","preset":0,"config":{}})
        ));
        assert!(!valid_request(&json!({"op":"calibrate","current":0.1})));
        state.apply_preset(42, 0).unwrap();
        state.calibrate(42).unwrap();
        state.disconnect(Some(42)).unwrap();
        assert!(state.0.lock().unwrap().is_none());
        let requests = &mock.lock().unwrap().requests;
        assert_eq!(requests.len(), 5);
        assert_eq!(requests[3], json!({"id":4,"op":"preset","preset":0}));
        assert_eq!(requests[4], json!({"id":5,"op":"calibrate"}));
    }

    #[test]
    fn only_explicit_motor_operations_are_written() {
        let (session, mock) = mock_session(7);
        let state = KnobState::default();
        state.establish(session).unwrap();
        state.request(7, json!({"op":"enable"})).unwrap();
        state.request(7, json!({"op":"disable"})).unwrap();
        state.disconnect(None).unwrap();
        let trace = mock.lock().unwrap();
        assert_eq!(
            trace
                .requests
                .iter()
                .map(|request| request["op"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["status", "enable", "disable"]
        );
    }

    #[test]
    fn typed_session_enforces_status_first_preserves_wire_values_and_drops_on_corrupt_reply() {
        let v8: Value = serde_json::from_str(include_str!(
            "../../src/lib/__fixtures__/knob-v8-status.json"
        ))
        .unwrap();
        let v5: Value = serde_json::from_str(include_str!(
            "../../src/lib/__fixtures__/knob-v5-status.json"
        ))
        .unwrap();
        let v22: Value = serde_json::from_str(include_str!(
            "../../src/lib/__fixtures__/knob-v22-status.json"
        ))
        .unwrap();
        let v22_defaults: Value = serde_json::from_str(include_str!(
            "../../src/lib/__fixtures__/knob-v22-defaults.json"
        ))
        .unwrap();

        // 1. Configure before status fails without disconnecting
        let (session, mock) = mock_session(80);
        mock.lock().unwrap().reply = Some(v8.clone());
        let state = KnobState::default();
        state.establish(session).unwrap();
        assert!(state
            .configure(
                80,
                parse_knob_telemetry(v8.clone()).unwrap().telemetry.config
            )
            .unwrap_err()
            .contains("先读取设备状态"));
        assert!(state.snapshot().unwrap().connected);

        // 2. Status + configure omits voltage_limit on v8 and keeps untouched float32 values
        let sample = state.status(80).unwrap();
        let mut draft = sample.config.clone();
        draft.mode = 2;
        draft.voltage_limit = Some(9.9);
        state.configure(80, draft).unwrap();
        {
            let trace = mock.lock().unwrap();
            let sent = trace.requests.last().unwrap();
            assert_eq!(sent["op"], "configure");
            assert_eq!(sent["config"]["mode"], 2);
            assert!(sent["config"].get("voltage_limit").is_none());
            assert_eq!(
                sent["config"]["current_limit"],
                v8["config"]["current_limit"]
            );
        }

        // 3. Wheel enable without usb_wheel.supported fails without disconnecting
        assert!(state
            .command(80, KnobSimpleOp::WheelEnable)
            .unwrap_err()
            .contains("USB 滚轮"));
        assert!(state.snapshot().unwrap().connected);

        // 4. Corrupt telemetry disconnects session
        let mut corrupt = v8.clone();
        corrupt["effective_voltage_limit"] = json!(2);
        mock.lock().unwrap().reply = Some(corrupt);
        assert!(state.status(80).unwrap_err().contains("自动电压能力"));
        assert!(!state.snapshot().unwrap().connected);

        // 5. Legacy v5 preserves wire voltage_limit read-only
        let (session5, mock5) = mock_session(81);
        mock5.lock().unwrap().reply = Some(v5.clone());
        state.establish(session5).unwrap();
        let sample5 = state.status(81).unwrap();
        let mut draft5 = smartknob_core::knob_editable_config(&sample5.config);
        draft5.mode = 3;
        draft5.voltage_limit = Some(999.0);
        state.configure(81, draft5).unwrap();
        assert_eq!(
            mock5.lock().unwrap().requests.last().unwrap()["config"]["voltage_limit"],
            v5["config"]["voltage_limit"]
        );

        // 6. v22 reference defaults query returns typed map and keeps session alive
        let (session22, mock22) = mock_session(82);
        mock22.lock().unwrap().reply = Some(v22.clone());
        state.establish(session22).unwrap();
        let _ = state.status(82).unwrap();
        mock22.lock().unwrap().reply = Some(v22_defaults);
        let defaults = state.reference_defaults(82).unwrap();
        assert_eq!(defaults.len(), 12);
        assert_eq!(
            mock22.lock().unwrap().requests.last().unwrap()["reference_defaults"],
            json!(true)
        );
        assert!(state.snapshot().unwrap().connected);
    }

    // These tests only change legacy fields. Keep the full snapshot for
    // verification, but do not resend v21's unchanged reference-mode bank.
    fn legacy_hardware_config(config: &Value) -> Value {
        let mut request_config = config.clone();
        request_config
            .as_object_mut()
            .expect("Hardware status configuration must be an object")
            .remove("reference_modes");
        request_config
    }

    const V25_WHEEL_STATUS: &str = include_str!("../../src/lib/__fixtures__/knob-v25-status.json");
    const V25_WHEEL_MIN_STATUS: &str =
        include_str!("../../src/lib/__fixtures__/knob-v25-wheel-min-status.json");

    fn last_wheel_sample(state: &KnobState) -> Result<ParsedKnobTelemetry, String> {
        state
            .0
            .lock()
            .map_err(|_| "Wheel test session lock poisoned")?
            .as_ref()
            .and_then(|s| s.last_parsed.clone())
            .ok_or_else(|| "Missing parsed wheel telemetry".into())
    }

    // Deliberately separate from RestoreHardwareConfig: even unwinding or a lost
    // session may ONLY read status, restore wheel gain and release the port.
    struct RestoreWheelGain<'a> {
        state: &'a KnobState,
        port: &'a str,
        baseline: ParsedKnobTelemetry,
        gain: f64,
        restored: bool,
    }
    impl RestoreWheelGain<'_> {
        fn check(&self, sample: &KnobTelemetry, gain: f64) -> Result<(), String> {
            let baseline = &self.baseline.telemetry;
            let wheel = sample
                .usb_wheel
                .as_ref()
                .ok_or("Missing wheel acknowledgement")?;
            let original = baseline
                .usb_wheel
                .as_ref()
                .ok_or("Missing baseline wheel")?;
            if !sample.ok {
                return Err(format!("Wheel request rejected: {:?}", sample.error));
            }
            if sample.firmware != baseline.firmware
                || sample.host_lease_ms != baseline.host_lease_ms
                || sample.config != baseline.config
                || last_wheel_sample(self.state)?.wire_config != self.baseline.wire_config
                || sample.calibration != baseline.calibration
                || sample.calibration_quality != baseline.calibration_quality
                || sample.calibration_report != baseline.calibration_report
                || sample.state != baseline.state
                || sample.fault != baseline.fault
                || sample.duty != baseline.duty
            {
                return Err(
                    "Motor config/calibration/state/fault/duty changed during wheel-only test"
                        .into(),
                );
            }
            if wheel.enabled
                || wheel.ready
                || !wheel.mounted
                || wheel.suspended
                || wheel.resolution_multiplier != original.resolution_multiplier
                || wheel.output_mode != original.output_mode
                || wheel.reports != original.reports
                || wheel.steps != original.steps
            {
                return Err(
                    "Wheel output or negotiated resolution changed during wheel-only test".into(),
                );
            }
            knob_wheel_gain_bounds(Some(wheel))?;
            if wheel.gain != Some(smartknob_core::fround(gain))
                || (wheel.steps_per_turn - 36.0 * gain).abs() > 0.0001
                || (wheel.output_mode == Some(KnobWheelOutputMode::Touchpad)
                    && wheel.touchpad_units_per_turn != Some(smartknob_core::fround(4320.0 * gain)))
            {
                return Err(format!(
                    "Wheel gain not confirmed: requested {gain}, reply {wheel:?}"
                ));
            }
            println!(
                "wheel-check {}",
                json!({"id":sample.id,"gain":wheel.gain,"steps_per_turn":wheel.steps_per_turn,
                "output_mode":wheel.output_mode,"touchpad_units_per_turn":wheel.touchpad_units_per_turn,
                "mode":sample.config.mode,"ready":wheel.ready,"reports":wheel.reports,"steps":wheel.steps,
                "gain_min":wheel.gain_min,"resolution_multiplier":wheel.resolution_multiplier,
                "enabled":wheel.enabled,"state":sample.state,"fault":sample.fault,"duty":sample.duty,
                "config_unchanged":true,"calibration_unchanged":true})
            );
            Ok(())
        }
        fn restore(&mut self) -> Result<(), String> {
            if self.restored {
                return Ok(());
            }
            let id = match self.state.snapshot()?.session_id {
                Some(id) => id,
                None => self
                    .state
                    .connect(self.port)?
                    .session_id
                    .ok_or("Restore connection has no session ID")?,
            };
            // Refresh the capability after a reconnect before the only permitted write.
            let status = self.state.status(id)?;
            if !status.ok || status.firmware != self.baseline.telemetry.firmware {
                return Err("Restore status rejected or firmware identity changed".into());
            }
            let reply = self
                .state
                .wheel_configure(id, KnobWheelConfig { gain: self.gain })?;
            self.check(&reply, self.gain)?;
            self.check(&self.state.status(id)?, self.gain)?;
            self.state.disconnect(Some(id))?;
            self.restored = true;
            println!(
                "wheel-cleanup: initial gain {} restored and port released",
                self.gain
            );
            Ok(())
        }
    }
    impl Drop for RestoreWheelGain<'_> {
        fn drop(&mut self) {
            // A retry here is bounded, test-only rollback, never a motor action.
            for _ in 0..2 {
                match self.restore() {
                    Ok(()) => return,
                    Err(error) => eprintln!("Wheel-only restore failed: {error}"),
                }
                let _ = self.state.disconnect(None);
            }
        }
    }

    #[test]
    fn wheel_configure_accepts_recorded_v25_float32_minimum() {
        let (session, mock) = mock_session(95);
        mock.lock().unwrap().reply = Some(serde_json::from_str(V25_WHEEL_STATUS).unwrap());
        let state = KnobState::default();
        state.establish(session).unwrap();
        let initial = state.status(95).unwrap();
        let min_reply = serde_json::from_str(V25_WHEEL_MIN_STATUS).unwrap();
        mock.lock().unwrap().reply = Some(min_reply);
        let reply = state
            .wheel_configure(95, KnobWheelConfig { gain: 0.1 })
            .unwrap();
        let wheel = reply.usb_wheel.unwrap();
        assert_eq!(wheel.gain, Some(smartknob_core::fround(0.1)));
        assert_eq!(wheel.gain_min, wheel.gain);
        assert_eq!(reply.config, initial.config);
        assert_eq!(reply.calibration, initial.calibration);
        assert_eq!(reply.state, initial.state);
        assert_eq!(reply.fault, initial.fault);
        assert_eq!(reply.duty, initial.duty);
        assert_eq!(
            mock.lock().unwrap().requests.last().unwrap(),
            &json!({"id":3,"op":"wheel_configure","wheel":{"gain":0.1}})
        );
        state.disconnect(Some(95)).unwrap();
    }

    #[test]
    fn wheel_only_restore_survives_assertion_panic_without_motor_commands() {
        let (session, mock) = mock_session(96);
        mock.lock().unwrap().reply = Some(serde_json::from_str(V25_WHEEL_STATUS).unwrap());
        let state = KnobState::default();
        state.establish(session).unwrap();
        state.status(96).unwrap();
        let baseline = last_wheel_sample(&state).unwrap();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _restore = RestoreWheelGain {
                state: &state,
                port: "mock",
                baseline,
                gain: 1.0,
                restored: false,
            };
            let reply = state
                .wheel_configure(96, KnobWheelConfig { gain: 2.5 })
                .unwrap();
            // Inject an assertion failure after a write; the mock acknowledges the old gain.
            assert_eq!(reply.usb_wheel.unwrap().gain, Some(2.5));
        }));
        assert!(outcome.is_err());
        assert!(!state.snapshot().unwrap().connected);
        let trace = mock.lock().unwrap();
        assert!(trace.dropped);
        assert_eq!(
            trace
                .requests
                .iter()
                .map(|v| v["op"].as_str().unwrap())
                .collect::<Vec<_>>(),
            [
                "status",
                "status",
                "wheel_configure",
                "status",
                "wheel_configure",
                "status"
            ]
        );
        assert_eq!(trace.requests[4]["wheel"], json!({"gain":1.0}));
    }

    #[test]
    #[ignore = "Requires explicit SMARTKNOB_V27_TEST_PORT, idle v27 in mode 8, touchpad negotiated and output off"]
    fn real_board_v27_touchpad_gain_readback() -> Result<(), String> {
        let port = std::env::var("SMARTKNOB_V27_TEST_PORT")
            .map_err(|_| "Explicitly set SMARTKNOB_V27_TEST_PORT; no default port")?;
        assert!(!port.trim().is_empty());
        let state = KnobState::default();
        let id = state.connect(&port)?.session_id.ok_or("No session ID")?;
        let initial = state.status(id)?;
        let wheel = initial.usb_wheel.as_ref().ok_or("Missing wheel status")?;
        println!(
            "v27 baseline {}",
            json!({"port":port,"firmware":initial.firmware,"state":initial.state,"fault":initial.fault,
                "duty":initial.duty,"mode":initial.config.mode,"host_lease_ms":initial.host_lease_ms,"wheel":wheel})
        );
        assert_eq!(initial.firmware.as_deref(), Some("dma-v27-touchpad-scroll"));
        assert_eq!(initial.state, smartknob_core::KnobRunState::Idle);
        assert_eq!(initial.fault, "none");
        assert_eq!(initial.duty, [0.0; 3]);
        assert_eq!(initial.config.mode, 8);
        assert_eq!(initial.host_lease_ms, Some(0));
        assert_eq!(wheel.output_mode, Some(KnobWheelOutputMode::Touchpad));
        assert_eq!(knob_wheel_gain_bounds(Some(wheel))?, (0.1, 10.0));
        let gain = wheel.gain.ok_or("Missing initial gain")?;
        assert_eq!(gain, 1.0);
        let mut restore = RestoreWheelGain {
            state: &state,
            port: &port,
            baseline: last_wheel_sample(&state)?,
            gain,
            restored: true,
        };
        // Failed preconditions must not write anything, even during cleanup.
        restore.check(&initial, gain)?;
        restore.restored = false;
        for gain in [0.5, 2.0] {
            println!("v27 wheel_configure {gain}: acknowledgement, then independent status");
            restore.check(&state.wheel_configure(id, KnobWheelConfig { gain })?, gain)?;
            restore.check(&state.status(id)?, gain)?;
        }
        restore.restore()?;
        assert!(!state.snapshot()?.connected);
        Ok(())
    }

    #[test]
    #[ignore = "Requires explicit SMARTKNOB_TEST_PORT, encoder_crc fault, zero duty, wheel off and host resolution 120; wheel gain only"]
    fn real_board_wheel_gain_preserves_faulted_motor() {
        let port = std::env::var("SMARTKNOB_TEST_PORT")
            .expect("Explicitly set SMARTKNOB_TEST_PORT; no default port");
        assert!(
            !port.trim().is_empty(),
            "An explicit hardware port is required"
        );
        let state = KnobState::default();
        let id = state
            .connect(&port)
            .expect("Native serial handshake")
            .session_id
            .unwrap();
        let initial = state.status(id).expect("Parse initial v25 telemetry");
        // Refuse mismatched preconditions rather than attempting to prepare the motor or wheel.
        assert!(initial.ok);
        assert_eq!(initial.firmware.as_deref(), Some("dma-v25-smooth-wheel"));
        assert_eq!(initial.state, smartknob_core::KnobRunState::Fault);
        assert_eq!(initial.fault, "encoder_crc");
        assert_eq!(initial.duty, [0.0, 0.0, 0.0]);
        assert_eq!(initial.host_lease_ms, Some(0));
        let wheel = initial.usb_wheel.as_ref().expect("Wheel telemetry");
        assert!(!wheel.enabled && !wheel.ready && wheel.mounted && !wheel.suspended);
        assert_eq!(wheel.resolution_multiplier, Some(120));
        assert_eq!(knob_wheel_gain_bounds(Some(wheel)).unwrap(), (0.1, 10.0));
        let initial_gain = wheel.gain.unwrap();
        let mut restore = RestoreWheelGain {
            state: &state,
            port: &port,
            baseline: last_wheel_sample(&state).unwrap(),
            gain: initial_gain,
            restored: false,
        };
        println!("wheel-start: port={port}, initial_gain={initial_gain}; motor commands forbidden");
        restore.check(&initial, initial_gain).unwrap();
        for gain in [0.1, 0.125, 2.5, 10.0] {
            println!("wheel-request: gain={gain}");
            let reply = state
                .wheel_configure(id, KnobWheelConfig { gain })
                .expect("Typed wheel_configure");
            restore.check(&reply, gain).unwrap();
            restore.check(&state.status(id).unwrap(), gain).unwrap();
        }
        state.disconnect(Some(id)).unwrap();
        assert!(!state.snapshot().unwrap().connected);
        let reconnected = state.connect(&port).unwrap().session_id.unwrap();
        assert_ne!(reconnected, id);
        restore
            .check(&state.status(reconnected).unwrap(), 10.0)
            .unwrap();
        println!("wheel-reconnect: gain 10 retained, wheel off and motor invariants unchanged");
        restore
            .restore()
            .expect("Restore the original gain without motor operations");
        // Keep rollback armed until the restored value also survives reconnect.
        restore.restored = false;
        let final_id = state.connect(&port).unwrap().session_id.unwrap();
        restore
            .check(&state.status(final_id).unwrap(), initial_gain)
            .unwrap();
        state.disconnect(Some(final_id)).unwrap();
        assert!(!state.snapshot().unwrap().connected);
        restore.restored = true;
        println!("wheel-final: original gain confirmed after reconnect; port released; no motor operations");
    }

    // Hardware tests must restore settings even if an assertion panics after
    // accepting the maximum limit. Reconnecting here is cleanup only; the
    // production session never retries motor commands or reconnects itself.
    struct RestoreHardwareConfig<'a> {
        state: &'a KnobState,
        port: &'a str,
        config: Value,
        restored: bool,
    }
    impl RestoreHardwareConfig<'_> {
        fn restore(&mut self) -> Result<(), String> {
            if self.restored {
                return Ok(());
            }
            let id = match self.state.snapshot()?.session_id {
                Some(id) => id,
                None => self
                    .state
                    .connect(self.port)?
                    .session_id
                    .ok_or("Cleanup connection has no session ID")?,
            };
            let stopped = self.state.request(id, json!({"op":"disable"}))?;
            if stopped["ok"] != true || !matches!(stopped["state"].as_str(), Some("idle" | "fault"))
            {
                return Err("Hardware cleanup did not confirm disable".into());
            }
            let restored = self.state.request(
                id,
                json!({"op":"configure", "config":legacy_hardware_config(&self.config)}),
            )?;
            if restored["ok"] != true || restored["config"] != self.config {
                return Err("Hardware cleanup did not restore the original configuration".into());
            }
            self.state.disconnect(Some(id))?;
            self.restored = true;
            Ok(())
        }
    }
    impl Drop for RestoreHardwareConfig<'_> {
        fn drop(&mut self) {
            for _ in 0..2 {
                match self.restore() {
                    Ok(()) => return,
                    Err(error) => eprintln!("SmartKnob hardware test cleanup: {error}"),
                }
            }
            let _ = self.state.disconnect(None);
        }
    }

    #[test]
    fn v21_legacy_hardware_requests_fit_limit_and_preserve_full_restore_snapshot() {
        let initial: Value = serde_json::from_str(include_str!(
            "../../src/lib/__fixtures__/knob-v21-status.json"
        ))
        .unwrap();
        let original = serde_json::to_vec(&initial).unwrap();
        assert_eq!(
            initial["config"]["reference_modes"]
                .as_object()
                .unwrap()
                .len(),
            12
        );
        assert!(!valid_request(
            &json!({"op":"configure", "config":initial["config"]})
        ));
        for (field, value) in [
            ("mode", json!(16)),
            ("current_limit", json!(4.51)),
            ("strength", json!(1000.01)),
            ("current_limit", json!(4.5)),
            ("strength", json!(1000)),
        ] {
            let mut config = legacy_hardware_config(&initial["config"]);
            config[field] = value;
            let request = json!({"op":"configure", "config":config});
            assert!(valid_request(&request));
            assert!(serde_json::to_vec(&request).unwrap().len() <= 1900);
            assert!(request["config"].get("reference_modes").is_none());
        }

        let (session, mock) = mock_session(7);
        mock.lock().unwrap().reply = Some(initial.clone());
        let state = KnobState::default();
        state.establish(session).unwrap();
        let mut restore = RestoreHardwareConfig {
            state: &state,
            port: "mock",
            config: initial["config"].clone(),
            restored: false,
        };
        restore.restore().unwrap();
        assert_eq!(restore.config, initial["config"]);
        assert_eq!(serde_json::to_vec(&initial).unwrap(), original);
        assert!(!state.snapshot().unwrap().connected);
        let trace = mock.lock().unwrap();
        assert_eq!(trace.requests.len(), 3);
        assert_eq!(trace.requests[1]["op"], "disable");
        assert_eq!(trace.requests[2]["op"], "configure");
        assert_eq!(
            trace.requests[2]["config"],
            legacy_hardware_config(&initial["config"])
        );
        assert!(valid_request(&trace.requests[2]));
    }

    #[test]
    #[ignore = "Requires SMARTKNOB_TEST_PORT, an idle calibrated unloaded ESP32, and lease=0"]
    fn real_board_keeps_running_while_detached() {
        let port = std::env::var("SMARTKNOB_TEST_PORT").expect("Set the dedicated hardware port");
        let state = KnobState::default();
        let id = state.connect(&port).unwrap().session_id.unwrap();
        let initial = state.request(id, json!({"op":"status"})).unwrap();
        // Do not interrupt a user-owned active session to prepare this test.
        assert_eq!(initial["state"], "idle", "hardware test requires idle");
        assert_eq!(initial["fault"], "none");
        assert_eq!(initial["host_lease_ms"], 0);
        assert_eq!(initial["calibration"]["valid"], true);
        let mut restore = RestoreHardwareConfig {
            state: &state,
            port: &port,
            config: initial["config"].clone(),
            restored: false,
        };
        let mut config = legacy_hardware_config(&initial["config"]);
        config["mode"] = json!(16);
        assert_eq!(
            state
                .request(id, json!({"op":"configure","config":config}))
                .unwrap()["ok"],
            true
        );
        assert_eq!(
            state.request(id, json!({"op":"enable"})).unwrap()["ok"],
            true
        );
        let deadline = Instant::now() + Duration::from_secs(2);
        let before = loop {
            let status = state.request(id, json!({"op":"status"})).unwrap();
            assert_eq!(status["fault"], "none");
            if status["state"] == "active" {
                break status;
            }
            assert!(Instant::now() < deadline, "enable did not reach active");
            std::thread::sleep(Duration::from_millis(30));
        };
        state.disconnect(Some(id)).unwrap();
        std::thread::sleep(Duration::from_secs(5));
        let attached = state.connect(&port).unwrap().session_id.unwrap();
        let after = state.request(attached, json!({"op":"status"})).unwrap();
        assert_eq!(after["state"], "active");
        assert_eq!(after["fault"], "none");
        assert_eq!(after["config"], before["config"]);
        assert!(after["uptime_ms"].as_u64().unwrap() > before["uptime_ms"].as_u64().unwrap());
        assert!(
            after["control_cycles"].as_u64().unwrap()
                > before["control_cycles"].as_u64().unwrap() + 5000
        );
        restore.restore().unwrap();
        let final_id = state.connect(&port).unwrap().session_id.unwrap();
        let final_state = state.request(final_id, json!({"op":"status"})).unwrap();
        state.disconnect(Some(final_id)).unwrap();
        assert_eq!(final_state["state"], "idle");
        assert_eq!(final_state["fault"], "none");
        assert_eq!(final_state["config"], initial["config"]);
        assert_eq!(final_state["calibration"], initial["calibration"]);
        assert_eq!(
            final_state["calibration_quality"],
            initial["calibration_quality"]
        );
        // Hardware test reports must never persist config or calibration values.
        let report = json!({"passed":true, "running_while_detached":true,
            "restored":true, "final_state":final_state["state"]});
        println!("{}", serde_json::to_string_pretty(&report).unwrap());
        if let Ok(path) = std::env::var("SMARTKNOB_TEST_REPORT") {
            let file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
                .unwrap();
            serde_json::to_writer_pretty(file, &report).unwrap();
        }
    }

    #[test]
    #[ignore = "Requires SMARTKNOB_TEST_PORT and an attached commissioned ESP32-S3"]
    fn real_board_session_reads_parameters_and_stops() {
        let port = std::env::var("SMARTKNOB_TEST_PORT").expect("Set the dedicated hardware port");
        let state = KnobState::default();
        let connected = state.connect(&port).expect("Native serial handshake");
        let id = connected.session_id.unwrap();
        let reply = state.request(id, json!({"op":"status"})).unwrap();
        assert_eq!(reply["state"], "idle");
        assert_eq!(reply["fault"], "none");
        assert_eq!(reply["current_valid"], false);
        assert_eq!(reply["calibration"]["valid"], true);
        assert_eq!(reply["calibration"]["pole_pairs"], 7);
        assert_eq!(reply["duty"], json!([0, 0, 0]));
        assert!(!reply["firmware"].as_str().unwrap().is_empty());
        assert_eq!(reply["current_limit_max"], 4.5);
        let strength_max = reply["strength_max"].as_f64().unwrap();
        assert!(strength_max.is_finite() && strength_max > 0.0);
        assert_eq!(reply["current_peak_trip"], 5);
        assert_eq!(reply["current_absolute_trip"], 6);
        assert_eq!(reply["current_peak_trip_ms"], 1);
        assert_eq!(reply["current_overload_trip_ms"], 20);
        assert_eq!(reply["current_trip_recovery_ratio"], 4);
        assert_eq!(reply["detent_quiet_velocity"], false);
        assert_eq!(reply["haptic_position_filter"], false);
        assert_eq!(reply["current_target_slew"], false);
        let mut restore = RestoreHardwareConfig {
            state: &state,
            port: &port,
            config: reply["config"].clone(),
            restored: false,
        };
        for (field, value, error) in [
            ("current_limit", 4.51, "current_limit_range"),
            ("strength", strength_max + 0.01, "haptic_range"),
        ] {
            let mut config = legacy_hardware_config(&reply["config"]);
            config[field] = json!(value);
            let rejected = state
                .request(id, json!({"op":"configure", "config":config}))
                .unwrap();
            assert_eq!(rejected["ok"], false);
            assert_eq!(rejected["error"], error);
            assert_eq!(rejected["state"], "idle");
            assert_eq!(rejected["config"], reply["config"]);
            assert_eq!(rejected["duty"], json!([0, 0, 0]));
        }
        let mut config = legacy_hardware_config(&reply["config"]);
        config["current_limit"] = json!(4.5);
        config["strength"] = json!(strength_max);
        let accepted = state
            .request(id, json!({"op":"configure", "config":config}))
            .unwrap();
        assert_eq!(accepted["ok"], true);
        assert_eq!(accepted["state"], "idle");
        assert_eq!(accepted["duty"], json!([0, 0, 0]));
        assert_eq!(accepted["config"]["current_limit"], 4.5);
        assert_eq!(accepted["config"]["strength"], strength_max);
        assert_eq!(accepted["current_trip_limit"], 5);
        restore
            .restore()
            .expect("Restore original configuration and stop");
        assert!(!state.snapshot().unwrap().connected);
    }

    #[test]
    fn decodes_split_v4_reply_larger_than_4096_bytes() {
        let reply = json!({
            "device":"smartknob-s3", "protocol":1, "id":42, "ok":true,
            "firmware":"dma-localized-v4", "state":"fault", "fault":"overcurrent",
            "current_limit_max":4.5, "strength_max":100, "current_peak_trip":5,
            "current_absolute_trip":6, "host_lease_ms":0,
            "fault_sample":{"adc_raw":[2000, 2100], "adc_phase":[0, 1]},
            "diagnostic":{"samples":vec![vec![0.0; 16]; 80]}
        });
        let mut bytes = serde_json::to_vec(&reply).unwrap();
        assert!(bytes.len() > 4096 && bytes.len() < MAX_LINE);
        bytes.push(b'\n');
        let mut decoder = ReplyDecoder::new();
        let mut decoded = Vec::new();
        for chunk in bytes.chunks(137) {
            for &byte in chunk {
                if let Some(value) = decoder.push(byte, 42) {
                    decoded.push(value);
                }
            }
        }
        assert_eq!(decoded, vec![reply]);
    }

    #[test]
    fn frame_size_boundary_and_oversize_recovery_preserve_reply_identity() {
        let padded = |length: usize| {
            let mut value = json!({
                "device":"smartknob-s3", "protocol":1, "id":7, "ok":true,
                "firmware":"dma-localized-v4", "extension":""
            });
            let base = serde_json::to_vec(&value).unwrap().len();
            value["extension"] = json!("x".repeat(length - base));
            let mut bytes = serde_json::to_vec(&value).unwrap();
            assert_eq!(bytes.len(), length);
            bytes.push(b'\n');
            bytes
        };
        let mut decoder = ReplyDecoder::new();
        let boundary: Vec<_> = padded(MAX_LINE)
            .into_iter()
            .filter_map(|byte| decoder.push(byte, 7))
            .collect();
        assert_eq!(boundary.len(), 1);
        for byte in padded(MAX_LINE + 1) {
            assert!(decoder.push(byte, 7).is_none());
            assert!(decoder.line.len() <= MAX_LINE);
        }
        let stream = concat!(
            "ESP-ROM:boot\n",
            "{\"device\":\"other\",\"protocol\":1,\"id\":7,\"ok\":true}\n",
            "{\"device\":\"smartknob-s3\",\"protocol\":1,\"id\":6,\"ok\":true}\n",
            "{\"device\":\"smartknob-s3\",\"protocol\":1,\"id\":7,\"ok\":true,\"state\":\"idle\"}\n"
        );
        let decoded: Vec<_> = stream
            .bytes()
            .filter_map(|byte| decoder.push(byte, 7))
            .collect();
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0]["state"], "idle");
    }
    #[test]
    fn rejects_wrong_identity_stale_ack_and_unknown_operations() {
        assert!(
            matching_reply(br#"{"device":"other","protocol":1,"id":1,"ok":true}"#, 1).is_none()
        );
        assert!(matching_reply(
            br#"{"device":"smartknob-s3","protocol":1,"id":2,"ok":true}"#,
            1
        )
        .is_none());
        assert!(matching_reply(
            br#"{"device":"smartknob-s3","protocol":1,"id":1,"ok":true}"#,
            1
        )
        .is_some());
        assert!(!valid_request(&json!({"op":"reboot"})));
        assert!(!valid_request(&json!({"op":"configure","config":null})));
        assert!(valid_request(&json!({"op":"disable"})));
    }

    #[test]
    fn bracelet_pet_geometry_preserves_current_stage_size_and_roundtrips_position() {
        let (saved, pet_size, pet_pos) = bracelet_enter_pet_geometry(
            (450, 555),
            (312, 240),
            (300, 194),
            1.5,
            Some(25.0),
            Some(55.0),
            Some(250.0),
        );
        assert_eq!(saved.inner_width, 300.0);
        assert_eq!(saved.inner_height, 370.0);
        assert_eq!(pet_size, 250.0);
        assert_eq!(pet_pos, (350, 323));
        assert_eq!(saved.frame_left_px, 12);
        assert_eq!(saved.frame_top_px, 46);

        let moved_pet = (pet_pos.0 + 120, pet_pos.1 - 60);
        let restored = bracelet_restore_outer_position(
            moved_pet,
            1.5,
            &saved,
            Some(PhysicalBounds {
                x: 0,
                y: 0,
                width: 2560,
                height: 1400,
            }),
        );
        assert_eq!(restored, (300 + 120, 194 - 60));
    }

    #[test]
    fn bracelet_pet_geometry_clamps_bounds_and_keeps_restored_titlebar_on_screen() {
        let (saved, pet_size, _) = bracelet_enter_pet_geometry(
            (90, 100),
            (100, 100),
            (92, 62),
            1.0,
            Some(-50.0),
            Some(999.0),
            Some(900.0),
        );
        assert_eq!(saved.inner_width, BRACELET_MIN_WIDTH);
        assert_eq!(saved.inner_height, BRACELET_MIN_HEIGHT);
        assert_eq!(pet_size, BRACELET_MIN_WIDTH);
        assert_eq!(saved.stage_offset_x, 0.0);
        assert_eq!(
            saved.stage_offset_y,
            BRACELET_MIN_HEIGHT - BRACELET_MIN_WIDTH
        );

        let restored = bracelet_restore_outer_position(
            (4, 10),
            1.0,
            &saved,
            Some(PhysicalBounds {
                x: 0,
                y: 0,
                width: 1920,
                height: 1040,
            }),
        );
        assert_eq!(restored, (0, 0));
    }
}

#[cfg(all(test, unix))]
mod serial_tests {
    use super::*;
    fn pair() -> (Session, serialport::TTYPort) {
        let (mut host, mut device) = serialport::TTYPort::pair().expect("PTY pair");
        host.set_timeout(Duration::from_millis(10)).unwrap();
        device.set_timeout(Duration::from_secs(3)).unwrap();
        (
            Session {
                port: Box::new(host),
                id: 1,
                sequence: 0,
                port_name: "pty".into(),
                last_parsed: None,
            },
            device,
        )
    }
    #[test]
    fn reads_split_response_and_discards_boot_logs_and_stale_ids() {
        let (mut session, mut device) = pair();
        let worker = std::thread::spawn(move || {
            let mut command = Vec::new();
            loop {
                let mut byte = [0];
                device.read_exact(&mut byte).unwrap();
                if byte[0] == b'\n' {
                    break;
                }
                command.push(byte[0]);
            }
            let request: Value = serde_json::from_slice(&command).unwrap();
            assert_eq!(request["id"], 1);
            device.write_all(b"ESP-ROM:boot\n{\"device\":\"smartknob-s3\",\"protocol\":1,\"id\":999,\"ok\":true}\n").unwrap();
            // A frame longer than the bound must not poison the following frame.
            device.write_all(&vec![b'x'; MAX_LINE + 5]).unwrap();
            device.write_all(b"\n").unwrap();
            let reply = br#"{"device":"smartknob-s3","protocol":1,"id":1,"ok":true,"state":"idle"}
"#;
            for part in reply.chunks(13) {
                device.write_all(part).unwrap();
                std::thread::sleep(Duration::from_millis(1));
            }
            std::thread::sleep(Duration::from_millis(25));
        });
        let reply = session.request(json!({"op":"status"})).unwrap();
        assert_eq!(reply["state"], "idle");
        worker.join().unwrap();
    }
    #[test]
    fn initial_handshake_tolerates_boot_delay_without_retrying_motor_commands() {
        let (mut session, mut device) = pair();
        let worker = std::thread::spawn(move || {
            for attempt in 1..=2 {
                let mut line = Vec::new();
                loop {
                    let mut byte = [0];
                    device.read_exact(&mut byte).unwrap();
                    if byte[0] == b'\n' {
                        break;
                    }
                    line.push(byte[0]);
                }
                let request: Value = serde_json::from_slice(&line).unwrap();
                assert_eq!(request["op"], "status");
                assert_eq!(request["id"], attempt);
                if attempt == 2 {
                    let reply =
                        json!({"device": "smartknob-s3", "protocol": 1, "id": attempt, "ok": true});
                    writeln!(device, "{reply}").unwrap();
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        });
        session.identify().unwrap();
        worker.join().unwrap();
    }

    #[test]
    fn established_command_timeout_does_not_resend_enable() {
        let (mut session, mut device) = pair();
        assert!(session.request(json!({"op": "enable"})).is_err());
        let mut buffer = [0; 256];
        let count = device.read(&mut buffer).unwrap();
        let commands = std::str::from_utf8(&buffer[..count]).unwrap();
        assert_eq!(commands.lines().count(), 1);
        assert_eq!(
            serde_json::from_str::<Value>(commands.trim()).unwrap()["op"],
            "enable"
        );
    }

    #[test]
    fn stale_session_cannot_send_motor_command_or_disconnect_new_session() {
        let (mut session, _device) = pair();
        session.id = 7;
        let state = KnobState(Mutex::new(Some(session)));
        assert!(state.request(6, json!({"op":"enable"})).is_err());
        state.disconnect(Some(6)).unwrap();
        assert_eq!(state.snapshot().unwrap().session_id, Some(7));
    }
}
