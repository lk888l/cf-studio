//! StickS3's physical USB radio console (API v1), independent of WL1 commands.
//! Only RS-prefixed records are consumed: boot logs can contain setup secrets.

use std::io::{ErrorKind, Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use serialport::{DataBits, FlowControl, Parity, StopBits};
use specta::Type;

use crate::bindings::JsU64;

const MAX_REQUEST: usize = 256;
const MAX_RECORD: usize = 4096;
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(3);
const CANCELLED_ERROR: &str = "S3 会话已结束，操作已取消。";
static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);
// IDs also advance across port reopens, so buffered replies cannot match a new session.
static NEXT_REQUEST: AtomicU64 = AtomicU64::new(1);
// Firmware CLI / invalid-line replies use only 1..=0x3fffffff. Keep our
// requests in the upper half, including the first handshake after NUL + LF.
const CLIENT_ID_BASE: u64 = 0x4000_0000;

#[derive(Clone, Copy)]
struct PollTimings {
    command_timeout: Duration,
    command_poll: Duration,
    scan_timeout: Duration,
    scan_poll: Duration,
}

const DEFAULT_TIMINGS: PollTimings = PollTimings {
    command_timeout: Duration::from_secs(6),
    command_poll: Duration::from_millis(180),
    scan_timeout: Duration::from_secs(25),
    scan_poll: Duration::from_millis(350),
};

// No Debug: Wi-Fi requests hold a password and must never enter logs.
#[derive(Deserialize, Serialize, Type)]
#[serde(tag = "op", deny_unknown_fields)]
pub enum RadioMutation {
    #[serde(rename = "wifi.connect")]
    WifiConnect {
        ssid: String,
        password: String,
        remember: bool,
    },
    #[serde(rename = "ble.connect")]
    BleConnect {
        address: String,
        address_type: u8,
        remember: bool,
    },
    #[serde(rename = "wifi.use")]
    WifiUse { slot: u8 },
    #[serde(rename = "ble.use")]
    BleUse { slot: u8 },
    #[serde(rename = "wifi.forget")]
    WifiForget { slot: u8 },
    #[serde(rename = "ble.forget")]
    BleForget { slot: u8 },
    #[serde(rename = "wifi.remember")]
    WifiRemember,
    #[serde(rename = "ble.remember")]
    BleRemember,
    #[serde(rename = "wifi.reconnect")]
    WifiReconnect,
    #[serde(rename = "ble.reconnect")]
    BleReconnect,
    #[serde(rename = "wifi.disconnect")]
    WifiDisconnect,
    #[serde(rename = "ble.disconnect")]
    BleDisconnect,
    #[serde(rename = "wifi.enable")]
    WifiEnable,
    #[serde(rename = "ble.enable")]
    BleEnable,
    #[serde(rename = "wifi.disable")]
    WifiDisable,
    #[serde(rename = "ble.disable")]
    BleDisable,
}

// No Debug: Wi-Fi requests hold a password and must never enter logs.
#[derive(Deserialize, Serialize)]
#[serde(tag = "op", deny_unknown_fields)]
pub enum RadioRequest {
    #[serde(rename = "status")]
    Status,
    #[serde(rename = "wifi.status")]
    WifiStatus,
    #[serde(rename = "ble.status")]
    BleStatus,
    #[serde(rename = "wifi.scan.results")]
    WifiResults {
        #[serde(default)]
        index: u8,
    },
    #[serde(rename = "ble.scan.results")]
    BleResults {
        #[serde(default)]
        index: u8,
    },
    #[serde(rename = "ble.peer")]
    BlePeer {
        #[serde(default)]
        index: u8,
    },
    #[serde(rename = "wifi.saved")]
    WifiSaved {
        #[serde(default)]
        index: u8,
    },
    #[serde(rename = "ble.saved")]
    BleSaved {
        #[serde(default)]
        index: u8,
    },
    #[serde(rename = "command.result")]
    CommandResult { ticket: u32 },
    #[serde(rename = "wifi.scan")]
    WifiScan,
    #[serde(rename = "ble.scan")]
    BleScan,
    #[serde(rename = "wifi.connect")]
    WifiConnect {
        ssid: String,
        password: String,
        remember: bool,
    },
    #[serde(rename = "ble.connect")]
    BleConnect {
        address: String,
        address_type: u8,
        remember: bool,
    },
    #[serde(rename = "wifi.use")]
    WifiUse { slot: u8 },
    #[serde(rename = "ble.use")]
    BleUse { slot: u8 },
    #[serde(rename = "wifi.forget")]
    WifiForget { slot: u8 },
    #[serde(rename = "ble.forget")]
    BleForget { slot: u8 },
    #[serde(rename = "wifi.remember")]
    WifiRemember,
    #[serde(rename = "ble.remember")]
    BleRemember,
    #[serde(rename = "wifi.reconnect")]
    WifiReconnect,
    #[serde(rename = "ble.reconnect")]
    BleReconnect,
    #[serde(rename = "wifi.disconnect")]
    WifiDisconnect,
    #[serde(rename = "ble.disconnect")]
    BleDisconnect,
    #[serde(rename = "wifi.enable")]
    WifiEnable,
    #[serde(rename = "ble.enable")]
    BleEnable,
    #[serde(rename = "wifi.disable")]
    WifiDisable,
    #[serde(rename = "ble.disable")]
    BleDisable,
}

impl From<RadioMutation> for RadioRequest {
    fn from(mutation: RadioMutation) -> Self {
        match mutation {
            RadioMutation::WifiConnect {
                ssid,
                password,
                remember,
            } => Self::WifiConnect {
                ssid,
                password,
                remember,
            },
            RadioMutation::BleConnect {
                address,
                address_type,
                remember,
            } => Self::BleConnect {
                address,
                address_type,
                remember,
            },
            RadioMutation::WifiUse { slot } => Self::WifiUse { slot },
            RadioMutation::BleUse { slot } => Self::BleUse { slot },
            RadioMutation::WifiForget { slot } => Self::WifiForget { slot },
            RadioMutation::BleForget { slot } => Self::BleForget { slot },
            RadioMutation::WifiRemember => Self::WifiRemember,
            RadioMutation::BleRemember => Self::BleRemember,
            RadioMutation::WifiReconnect => Self::WifiReconnect,
            RadioMutation::BleReconnect => Self::BleReconnect,
            RadioMutation::WifiDisconnect => Self::WifiDisconnect,
            RadioMutation::BleDisconnect => Self::BleDisconnect,
            RadioMutation::WifiEnable => Self::WifiEnable,
            RadioMutation::BleEnable => Self::BleEnable,
            RadioMutation::WifiDisable => Self::WifiDisable,
            RadioMutation::BleDisable => Self::BleDisable,
        }
    }
}

impl RadioRequest {
    fn validate(&self) -> Result<(), String> {
        match self {
            Self::WifiConnect { ssid, password, .. } => {
                if ssid.is_empty() || ssid.len() > 32 || ssid.contains('\0') {
                    return Err("Wi-Fi 名称必须为 1–32 个 UTF-8 字节，且不能包含 NUL".into());
                }
                if password.contains('\0')
                    || !(password.is_empty()
                        || (8..=63).contains(&password.len())
                        || (password.len() == 64
                            && password.bytes().all(|b| b.is_ascii_hexdigit())))
                {
                    return Err(
                        "Wi-Fi 密码须为 8–63 个 UTF-8 字节或 64 位十六进制 PSK；开放网络留空"
                            .into(),
                    );
                }
            }
            Self::BleConnect {
                address,
                address_type,
                ..
            } if *address_type > 3
                || address.len() != 17
                || !address.bytes().enumerate().all(|(i, b)| {
                    if i % 3 == 2 {
                        b == b':'
                    } else {
                        b.is_ascii_hexdigit()
                    }
                }) =>
            {
                return Err("BLE 地址或地址类型无效，请重新扫描并选择设备".into());
            }
            Self::WifiUse { slot }
            | Self::BleUse { slot }
            | Self::WifiForget { slot }
            | Self::BleForget { slot }
                if *slot >= 4 =>
            {
                return Err("连接记忆槽必须在 0–3 之间".into());
            }
            Self::WifiSaved { index } | Self::BleSaved { index } if *index >= 4 => {
                return Err("连接记忆槽必须在 0–3 之间".into());
            }
            Self::WifiResults { index } | Self::BleResults { index } if *index >= 16 => {
                return Err("扫描结果索引必须在 0–15 之间".into());
            }
            Self::BlePeer { index } if *index >= 8 => return Err("BLE 服务索引超出范围".into()),
            Self::CommandResult { ticket: 0 } => return Err("命令 ticket 无效".into()),
            _ => {}
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Type)]
#[serde(rename_all = "camelCase")]
pub struct RadioCapabilities {
    pub wifi: bool,
    pub ble: bool,
    pub memory_slots: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Type)]
#[serde(rename_all = "camelCase")]
pub struct WifiStatus {
    pub enabled: bool,
    pub scanning: bool,
    pub state: String,
    pub ssid: String,
    pub ip: String,
    pub rssi: i32,
    pub reason: i32,
    pub remember_pending: bool,
    pub memory_error: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Type)]
#[serde(rename_all = "camelCase")]
pub struct BleStatus {
    pub enabled: bool,
    pub scanning: bool,
    pub connected: bool,
    pub connecting: bool,
    pub switching: bool,
    pub address: String,
    pub address_type: u8,
    pub identity: String,
    pub encrypted: bool,
    pub bonded: bool,
    pub error: i32,
    pub remember_pending: bool,
    pub memory_error: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Type)]
#[serde(rename_all = "camelCase")]
pub struct RadioMemory {
    pub slot: u8,
    pub label: String,
    pub preferred: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address_type: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Type)]
#[serde(rename_all = "camelCase")]
pub struct WifiNetwork {
    pub ssid: String,
    pub bssid: String,
    pub rssi: i32,
    pub channel: u8,
    pub auth: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Type)]
#[serde(rename_all = "camelCase")]
pub struct BlePeripheral {
    pub name: String,
    pub address: String,
    pub address_type: u8,
    pub rssi: i32,
    pub connectable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Type)]
#[serde(rename_all = "camelCase")]
pub struct WifiScanResults {
    pub generation: u32,
    pub total: u32,
    pub rows: Vec<WifiNetwork>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Type)]
#[serde(rename_all = "camelCase")]
pub struct BleScanResults {
    pub generation: u32,
    pub total: u32,
    pub rows: Vec<BlePeripheral>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Type)]
#[serde(rename_all = "camelCase")]
pub struct RadioData {
    pub ap: String,
    pub ap_ip: String,
    pub ble_server: String,
    pub ble_secure: bool,
    pub uptime: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wifi: Option<WifiStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ble: Option<BleStatus>,
    pub wifi_saved: Vec<RadioMemory>,
    pub ble_saved: Vec<RadioMemory>,
    pub updated_at: JsU64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq, Type)]
#[serde(rename_all = "camelCase")]
pub struct StickS3Snapshot {
    pub connected: bool,
    #[specta(type = Option<specta_typescript::Number>)]
    pub session_id: Option<u64>,
    pub port_name: Option<String>,
    pub capabilities: Option<RadioCapabilities>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<RadioData>,
}

fn capabilities(reply: &Value) -> Result<RadioCapabilities, String> {
    if reply["ok"] != true
        || reply["api"] != 1
        || reply["memory_slots"] != 4
        || reply["serial_framing"] != "RS-JSON-LF"
        || reply["auth"] != "physical"
        || reply["request_bytes"]
            .as_u64()
            .is_none_or(|n| n < MAX_REQUEST as u64)
        || !matches!(reply["wifi"].as_u64(), Some(0 | 1))
        || !matches!(reply["ble"].as_u64(), Some(0 | 1))
    {
        return Err("该串口不是兼容的 StickS3 USB 无线控制台；请使用支持 radio-console API v1 的固件，并退出 USB DAP 页面".into());
    }
    Ok(RadioCapabilities {
        wifi: reply["wifi"] == 1,
        ble: reply["ble"] == 1,
        memory_slots: 4,
    })
}

fn field_i64(reply: &Value, key: &str, min: i64, max: i64) -> Result<i64, String> {
    let Some(raw) = reply.get(key) else {
        return Err(format!("S3 响应字段 {key} 无效，请核对固件版本。"));
    };
    let parsed = raw
        .as_i64()
        .or_else(|| raw.as_u64().and_then(|v| i64::try_from(v).ok()));
    match parsed {
        Some(value) if (min..=max).contains(&value) => Ok(value),
        _ => Err(format!("S3 响应字段 {key} 无效，请核对固件版本。")),
    }
}

fn field_i32(reply: &Value, key: &str) -> Result<i32, String> {
    let value = field_i64(reply, key, i32::MIN as i64, i32::MAX as i64)?;
    Ok(value as i32)
}

fn field_u32(reply: &Value, key: &str, min: u32, max: u32) -> Result<u32, String> {
    let value = field_i64(reply, key, min as i64, max as i64)?;
    Ok(value as u32)
}

fn field_u8(reply: &Value, key: &str, min: u8, max: u8) -> Result<u8, String> {
    let value = field_i64(reply, key, min as i64, max as i64)?;
    Ok(value as u8)
}

fn field_text(reply: &Value, key: &str) -> Result<String, String> {
    reply
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| format!("S3 响应缺少 {key}，请核对固件版本。"))
}

fn field_flag(reply: &Value, key: &str) -> Result<bool, String> {
    Ok(field_i64(reply, key, 0, 1)? == 1)
}

fn map_error_code(code: &str) -> String {
    match code {
        "busy" => "设备命令队列已满，请稍后手动重试。".into(),
        "disabled" => "该无线功能未启用或未编译进当前固件。".into(),
        "unavailable" => "设备尚未准备好，请稍后重试。".into(),
        "unknown_ticket" => "命令记录已过期或设备已重启；请查询当前状态，勿重复提交。".into(),
        "invalid_credentials" => "Wi-Fi 名称或密码不符合固件要求。".into(),
        "invalid_peer" => "BLE 目标地址或地址类型无效，请重新扫描。".into(),
        "unauthorized" => "当前连接不是受支持的物理 USB 控制台。".into(),
        other => format!("S3 拒绝操作：{other}"),
    }
}

fn check_reply(reply: Value) -> Result<Value, String> {
    let Some(ok) = reply.get("ok").and_then(Value::as_bool) else {
        return Err("S3 响应格式不兼容。".into());
    };
    if reply.get("v").and_then(Value::as_u64) != Some(1) {
        return Err("S3 响应格式不兼容。".into());
    }
    if !ok {
        let code = reply
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("unknown_error");
        return Err(map_error_code(code));
    }
    Ok(reply)
}

pub fn used_memory_slots(mask: u8) -> Result<Vec<u8>, String> {
    if mask > 15 {
        return Err("设备记忆槽掩码无效。".into());
    }
    Ok((0u8..4).filter(|slot| (mask & (1 << slot)) != 0).collect())
}

#[derive(Default)]
struct RecordFramer {
    bytes: Vec<u8>,
    recording: bool,
}

impl RecordFramer {
    fn push(&mut self, byte: u8) -> Option<Value> {
        if byte == 0x1e {
            self.bytes.clear();
            self.recording = true;
        } else if self.recording && byte == b'\n' {
            self.recording = false;
            let record = serde_json::from_slice::<Value>(&self.bytes).ok();
            self.bytes.clear();
            return record.filter(|v| {
                v["v"] == 1
                    && v["id"].as_u64().is_some_and(|id| id <= i32::MAX as u64)
                    && v["ok"].is_boolean()
            });
        } else if self.recording {
            if self.bytes.len() >= MAX_RECORD {
                self.bytes.clear();
                self.recording = false;
            } else {
                self.bytes.push(byte);
            }
        }
        None
    }
}

fn encode_request(mut request: Value, id: u64) -> Result<Vec<u8>, String> {
    request["v"] = Value::from(1);
    request["id"] = Value::from(id);
    let mut bytes = serde_json::to_vec(&request).map_err(|_| "无法编码 S3 请求")?;
    if bytes.len() > MAX_REQUEST {
        return Err("转义后的请求超过固件 256 字节上限，请缩短名称或密码".into());
    }
    bytes.push(b'\n');
    Ok(bytes)
}

fn exchange<T: Read + Write + ?Sized>(
    port: &mut T,
    framer: &mut RecordFramer,
    request: Value,
    timeout: Duration,
) -> Result<Value, String> {
    let id = CLIENT_ID_BASE + NEXT_REQUEST.fetch_add(1, Ordering::Relaxed) % CLIENT_ID_BASE;
    let bytes = encode_request(request, id)?;
    port.write_all(&bytes)
        .map_err(|error| format!("S3 串口写入失败：{error}；操作结果未知，请重连后查询状态"))?;
    // Never retry a write or flush (tcdrain may block indefinitely on a removed USB device).
    let deadline = Instant::now() + timeout;
    let mut buffer = [0u8; 512];
    while Instant::now() < deadline {
        match port.read(&mut buffer) {
            Ok(0) => {
                return Err("S3 USB 已断开；请退出 USB DAP 页面或重新插入设备，再连接串口".into())
            }
            Ok(count) => {
                let mut matched = None;
                for &byte in &buffer[..count] {
                    if let Some(reply) = framer.push(byte) {
                        if reply["id"].as_u64() == Some(id) {
                            matched = Some(reply);
                        }
                    }
                }
                if let Some(reply) = matched {
                    return Ok(reply);
                }
            }
            Err(error)
                if matches!(
                    error.kind(),
                    ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted
                ) => {}
            Err(error) => {
                return Err(format!(
                    "S3 串口读取失败：{error}；请重新连接并查询操作结果"
                ))
            }
        }
    }
    Err(
        "S3 响应超时，操作结果未知，未自动重发。请重新连接后查看状态；USB DAP 活动时控制串口不可用"
            .into(),
    )
}

fn sleep_cancellable(duration: Duration, cancel: &AtomicBool) -> Result<(), String> {
    let deadline = Instant::now() + duration;
    loop {
        if cancel.load(Ordering::Acquire) {
            return Err(CANCELLED_ERROR.into());
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Ok(());
        }
        std::thread::sleep(remaining.min(Duration::from_millis(50)));
    }
}

trait RadioPort: Read + Write + Send {}
impl<T: Read + Write + Send> RadioPort for T {}

enum QueryError {
    Transport(String),
    Protocol(String),
}

impl From<QueryError> for String {
    fn from(error: QueryError) -> Self {
        match error {
            QueryError::Transport(message) | QueryError::Protocol(message) => message,
        }
    }
}

struct Session {
    snapshot: StickS3Snapshot,
    port: Box<dyn RadioPort>,
    framer: RecordFramer,
    cancel: Arc<AtomicBool>,
    timings: PollTimings,
}

impl Session {
    fn ensure_not_cancelled(&self) -> Result<(), QueryError> {
        if self.cancel.load(Ordering::Acquire) {
            Err(QueryError::Protocol(CANCELLED_ERROR.into()))
        } else {
            Ok(())
        }
    }

    fn send_raw(&mut self, request: RadioRequest) -> Result<Value, QueryError> {
        self.ensure_not_cancelled()?;
        request.validate().map_err(QueryError::Protocol)?;
        let value = serde_json::to_value(request)
            .map_err(|_| QueryError::Protocol("无法编码 S3 操作".into()))?;
        encode_request(value.clone(), i32::MAX as u64).map_err(QueryError::Protocol)?;
        exchange(&mut *self.port, &mut self.framer, value, RESPONSE_TIMEOUT)
            .map_err(QueryError::Transport)
    }

    fn query(&mut self, request: RadioRequest) -> Result<Value, QueryError> {
        let reply = self.send_raw(request)?;
        self.ensure_not_cancelled()?;
        check_reply(reply).map_err(QueryError::Protocol)
    }

    fn apply(&mut self, request: RadioRequest) -> Result<(), QueryError> {
        let accepted = self.query(request)?;
        if accepted.get("result").and_then(Value::as_str) != Some("accepted") {
            return Err(QueryError::Protocol(
                "设备未确认接收命令，请查询状态后再操作。".into(),
            ));
        }
        let ticket = field_u32(&accepted, "ticket", 1, u32::MAX).map_err(QueryError::Protocol)?;
        let deadline = Instant::now() + self.timings.command_timeout;
        loop {
            let result = self.query(RadioRequest::CommandResult { ticket })?;
            let returned_ticket =
                field_u32(&result, "ticket", 1, u32::MAX).map_err(QueryError::Protocol)?;
            if returned_ticket != ticket {
                return Err(QueryError::Protocol(
                    "设备返回了其他命令的执行结果。".into(),
                ));
            }
            match result.get("state").and_then(Value::as_str) {
                Some("applied") => return Ok(()),
                Some("failed") => {
                    let error_name =
                        field_text(&result, "error_name").map_err(QueryError::Protocol)?;
                    let error_code =
                        field_i32(&result, "error_code").map_err(QueryError::Protocol)?;
                    return Err(QueryError::Protocol(format!(
                        "设备执行失败：{error_name} ({error_code})"
                    )));
                }
                Some("queued") => {}
                _ => return Err(QueryError::Protocol("设备命令状态无效。".into())),
            }
            if Instant::now() >= deadline {
                return Err(QueryError::Protocol(
                    "设备尚未确认执行，操作结果未知。请刷新状态，命令不会自动重发。".into(),
                ));
            }
            sleep_cancellable(self.timings.command_poll, &self.cancel)
                .map_err(QueryError::Protocol)?;
        }
    }

    fn memories(&mut self, is_ble: bool) -> Result<Vec<RadioMemory>, QueryError> {
        let req = |index| {
            if is_ble {
                RadioRequest::BleSaved { index }
            } else {
                RadioRequest::WifiSaved { index }
            }
        };
        let first = self.query(req(0))?;
        let mask = field_u8(&first, "used_mask", 0, 15).map_err(QueryError::Protocol)?;
        let slots = used_memory_slots(mask).map_err(QueryError::Protocol)?;
        let preferred = field_i64(&first, "preferred", -1, 3).map_err(QueryError::Protocol)?;
        let mut rows = Vec::with_capacity(slots.len());
        for slot in slots {
            let row = if slot == 0 {
                first.clone()
            } else {
                self.query(req(slot))?
            };
            let row_mask = field_u8(&row, "used_mask", 0, 15).map_err(QueryError::Protocol)?;
            let row_pref = field_i64(&row, "preferred", -1, 3).map_err(QueryError::Protocol)?;
            let row_slot = field_u8(&row, "slot", 0, 3).map_err(QueryError::Protocol)?;
            let occupied = field_flag(&row, "occupied").map_err(QueryError::Protocol)?;
            if row_mask != mask || row_pref != preferred || row_slot != slot || !occupied {
                return Err(QueryError::Protocol(
                    "设备连接记忆已变化，请刷新后重试。".into(),
                ));
            }
            let label = field_text(&row, if is_ble { "address" } else { "ssid" })
                .map_err(QueryError::Protocol)?;
            let address_type = if is_ble {
                Some(field_u8(&row, "address_type", 0, 3).map_err(QueryError::Protocol)?)
            } else {
                None
            };
            rows.push(RadioMemory {
                slot,
                label,
                preferred: i64::from(slot) == preferred,
                address_type,
            });
        }
        Ok(rows)
    }

    fn refresh(&mut self) -> Result<StickS3Snapshot, QueryError> {
        let summary = self.query(RadioRequest::Status)?;
        let caps = self.snapshot.capabilities.clone();
        let mut data = RadioData {
            ap: field_text(&summary, "ap").map_err(QueryError::Protocol)?,
            ap_ip: field_text(&summary, "ap_ip").map_err(QueryError::Protocol)?,
            ble_server: field_text(&summary, "ble").map_err(QueryError::Protocol)?,
            ble_secure: field_flag(&summary, "ble_secure").map_err(QueryError::Protocol)?,
            uptime: field_u32(&summary, "uptime_s", 0, u32::MAX).map_err(QueryError::Protocol)?,
            wifi: None,
            ble: None,
            wifi_saved: Vec::new(),
            ble_saved: Vec::new(),
            updated_at: JsU64(crate::state::unix_millis()),
        };
        if caps.as_ref().is_some_and(|c| c.wifi) {
            let wifi = self.query(RadioRequest::WifiStatus)?;
            data.wifi = Some(WifiStatus {
                enabled: field_flag(&wifi, "enabled").map_err(QueryError::Protocol)?,
                scanning: field_flag(&wifi, "scanning").map_err(QueryError::Protocol)?,
                state: field_text(&wifi, "state").map_err(QueryError::Protocol)?,
                ssid: field_text(&wifi, "ssid").map_err(QueryError::Protocol)?,
                ip: field_text(&wifi, "ip").map_err(QueryError::Protocol)?,
                rssi: field_i32(&wifi, "rssi").map_err(QueryError::Protocol)?,
                reason: field_i32(&wifi, "reason").map_err(QueryError::Protocol)?,
                remember_pending: field_flag(&wifi, "remember_pending")
                    .map_err(QueryError::Protocol)?,
                memory_error: field_i32(&wifi, "memory_error").map_err(QueryError::Protocol)?,
            });
            data.wifi_saved = self.memories(false)?;
        }
        if caps.as_ref().is_some_and(|c| c.ble) {
            let ble = self.query(RadioRequest::BleStatus)?;
            data.ble = Some(BleStatus {
                enabled: field_flag(&ble, "enabled").map_err(QueryError::Protocol)?,
                scanning: field_flag(&ble, "scanning").map_err(QueryError::Protocol)?,
                connected: field_flag(&ble, "connected").map_err(QueryError::Protocol)?,
                connecting: field_flag(&ble, "connecting").map_err(QueryError::Protocol)?,
                switching: field_flag(&ble, "switching").map_err(QueryError::Protocol)?,
                address: field_text(&ble, "address").map_err(QueryError::Protocol)?,
                address_type: field_u8(&ble, "address_type", 0, 3).map_err(QueryError::Protocol)?,
                identity: field_text(&ble, "identity").map_err(QueryError::Protocol)?,
                encrypted: field_flag(&ble, "encrypted").map_err(QueryError::Protocol)?,
                bonded: field_flag(&ble, "bonded").map_err(QueryError::Protocol)?,
                error: field_i32(&ble, "error").map_err(QueryError::Protocol)?,
                remember_pending: field_flag(&ble, "remember_pending")
                    .map_err(QueryError::Protocol)?,
                memory_error: field_i32(&ble, "memory_error").map_err(QueryError::Protocol)?,
            });
            data.ble_saved = self.memories(true)?;
        }
        self.snapshot.data = Some(data);
        Ok(self.snapshot.clone())
    }

    fn scan_wifi(&mut self) -> Result<WifiScanResults, QueryError> {
        let previous = self.query(RadioRequest::WifiResults { index: 0 })?;
        if field_flag(&previous, "scanning").map_err(QueryError::Protocol)? {
            return Err(QueryError::Protocol(
                "设备已有扫描正在进行，请等待完成后重试。".into(),
            ));
        }
        let generation =
            field_u32(&previous, "generation", 0, u32::MAX).map_err(QueryError::Protocol)?;
        let prev_error = field_i32(&previous, "error").map_err(QueryError::Protocol)?;
        self.apply(RadioRequest::WifiScan)?;
        let deadline = Instant::now() + self.timings.scan_timeout;
        loop {
            let head = self.query(RadioRequest::WifiResults { index: 0 })?;
            let current =
                field_u32(&head, "generation", 0, u32::MAX).map_err(QueryError::Protocol)?;
            let error = field_i32(&head, "error").map_err(QueryError::Protocol)?;
            if error != 0 && (current != generation || error != prev_error) {
                return Err(QueryError::Protocol(format!(
                    "设备扫描失败 ({error})，请确认无线已开启。"
                )));
            }
            if !field_flag(&head, "scanning").map_err(QueryError::Protocol)?
                && current != generation
            {
                let count = field_u8(&head, "count", 0, 16).map_err(QueryError::Protocol)?;
                let mut rows = Vec::with_capacity(usize::from(count));
                let mut stable = true;
                for index in 0..count {
                    let row = if index == 0 {
                        head.clone()
                    } else {
                        self.query(RadioRequest::WifiResults { index })?
                    };
                    let row_gen =
                        field_u32(&row, "generation", 0, u32::MAX).map_err(QueryError::Protocol)?;
                    let row_count = field_u8(&row, "count", 0, 16).map_err(QueryError::Protocol)?;
                    let row_scanning =
                        field_flag(&row, "scanning").map_err(QueryError::Protocol)?;
                    if row_gen != current || row_count != count || row_scanning {
                        stable = false;
                        break;
                    }
                    if field_u8(&row, "index", 0, 15).map_err(QueryError::Protocol)? != index {
                        return Err(QueryError::Protocol(
                            "设备扫描分页索引不一致，请重新扫描。".into(),
                        ));
                    }
                    rows.push(WifiNetwork {
                        ssid: field_text(&row, "ssid").map_err(QueryError::Protocol)?,
                        bssid: field_text(&row, "bssid").map_err(QueryError::Protocol)?,
                        rssi: field_i32(&row, "rssi").map_err(QueryError::Protocol)?,
                        channel: field_u8(&row, "channel", 0, 14).map_err(QueryError::Protocol)?,
                        auth: field_u8(&row, "auth", 0, 255).map_err(QueryError::Protocol)?,
                    });
                }
                let tail = self.query(RadioRequest::WifiResults { index: 0 })?;
                if stable
                    && field_u32(&tail, "generation", 0, u32::MAX).map_err(QueryError::Protocol)?
                        == current
                    && field_u8(&tail, "count", 0, 16).map_err(QueryError::Protocol)? == count
                    && !field_flag(&tail, "scanning").map_err(QueryError::Protocol)?
                    && field_i32(&tail, "error").map_err(QueryError::Protocol)? == 0
                {
                    return Ok(WifiScanResults {
                        generation: current,
                        total: field_u32(&head, "total", 0, u32::MAX)
                            .map_err(QueryError::Protocol)?,
                        rows,
                    });
                }
            }
            if Instant::now() >= deadline {
                return Err(QueryError::Protocol(
                    "扫描未在 25 秒内完成，或结果持续变化；请查看设备状态后重试。".into(),
                ));
            }
            sleep_cancellable(self.timings.scan_poll, &self.cancel)
                .map_err(QueryError::Protocol)?;
        }
    }

    fn scan_ble(&mut self) -> Result<BleScanResults, QueryError> {
        let previous = self.query(RadioRequest::BleResults { index: 0 })?;
        if field_flag(&previous, "scanning").map_err(QueryError::Protocol)? {
            return Err(QueryError::Protocol(
                "设备已有扫描正在进行，请等待完成后重试。".into(),
            ));
        }
        let generation =
            field_u32(&previous, "generation", 0, u32::MAX).map_err(QueryError::Protocol)?;
        let prev_error = field_i32(&previous, "error").map_err(QueryError::Protocol)?;
        self.apply(RadioRequest::BleScan)?;
        let deadline = Instant::now() + self.timings.scan_timeout;
        loop {
            let head = self.query(RadioRequest::BleResults { index: 0 })?;
            let current =
                field_u32(&head, "generation", 0, u32::MAX).map_err(QueryError::Protocol)?;
            let error = field_i32(&head, "error").map_err(QueryError::Protocol)?;
            if error != 0 && (current != generation || error != prev_error) {
                return Err(QueryError::Protocol(format!(
                    "设备扫描失败 ({error})，请确认无线已开启。"
                )));
            }
            if !field_flag(&head, "scanning").map_err(QueryError::Protocol)?
                && current != generation
            {
                let count = field_u8(&head, "count", 0, 16).map_err(QueryError::Protocol)?;
                let mut rows = Vec::with_capacity(usize::from(count));
                let mut stable = true;
                for index in 0..count {
                    let row = if index == 0 {
                        head.clone()
                    } else {
                        self.query(RadioRequest::BleResults { index })?
                    };
                    let row_gen =
                        field_u32(&row, "generation", 0, u32::MAX).map_err(QueryError::Protocol)?;
                    let row_count = field_u8(&row, "count", 0, 16).map_err(QueryError::Protocol)?;
                    let row_scanning =
                        field_flag(&row, "scanning").map_err(QueryError::Protocol)?;
                    if row_gen != current || row_count != count || row_scanning {
                        stable = false;
                        break;
                    }
                    if field_u8(&row, "index", 0, 15).map_err(QueryError::Protocol)? != index {
                        return Err(QueryError::Protocol(
                            "设备扫描分页索引不一致，请重新扫描。".into(),
                        ));
                    }
                    rows.push(BlePeripheral {
                        name: field_text(&row, "name").map_err(QueryError::Protocol)?,
                        address: field_text(&row, "address").map_err(QueryError::Protocol)?,
                        address_type: field_u8(&row, "address_type", 0, 3)
                            .map_err(QueryError::Protocol)?,
                        rssi: field_i32(&row, "rssi").map_err(QueryError::Protocol)?,
                        connectable: field_flag(&row, "connectable")
                            .map_err(QueryError::Protocol)?,
                    });
                }
                let tail = self.query(RadioRequest::BleResults { index: 0 })?;
                if stable
                    && field_u32(&tail, "generation", 0, u32::MAX).map_err(QueryError::Protocol)?
                        == current
                    && field_u8(&tail, "count", 0, 16).map_err(QueryError::Protocol)? == count
                    && !field_flag(&tail, "scanning").map_err(QueryError::Protocol)?
                    && field_i32(&tail, "error").map_err(QueryError::Protocol)? == 0
                {
                    return Ok(BleScanResults {
                        generation: current,
                        total: field_u32(&head, "total", 0, u32::MAX)
                            .map_err(QueryError::Protocol)?,
                        rows,
                    });
                }
            }
            if Instant::now() >= deadline {
                return Err(QueryError::Protocol(
                    "扫描未在 25 秒内完成，或结果持续变化；请查看设备状态后重试。".into(),
                ));
            }
            sleep_cancellable(self.timings.scan_poll, &self.cancel)
                .map_err(QueryError::Protocol)?;
        }
    }

    fn ble_services(&mut self) -> Result<Vec<String>, QueryError> {
        let head = self.query(RadioRequest::BlePeer { index: 0 })?;
        if !field_flag(&head, "connected").map_err(QueryError::Protocol)? {
            return Err(QueryError::Protocol(
                "请先由 S3 主动连接一个 BLE 外设。".into(),
            ));
        }
        let head_address = field_text(&head, "address").map_err(QueryError::Protocol)?;
        let count = field_u8(&head, "service_count", 0, 8).map_err(QueryError::Protocol)?;
        let mut services = Vec::with_capacity(usize::from(count));
        for index in 0..count {
            let row = if index == 0 {
                head.clone()
            } else {
                self.query(RadioRequest::BlePeer { index })?
            };
            let connected = field_flag(&row, "connected").map_err(QueryError::Protocol)?;
            let address = field_text(&row, "address").map_err(QueryError::Protocol)?;
            let row_count = field_u8(&row, "service_count", 0, 8).map_err(QueryError::Protocol)?;
            if !connected || address != head_address || row_count != count {
                return Err(QueryError::Protocol(
                    "BLE 连接已变化，请重新读取服务。".into(),
                ));
            }
            services.push(field_text(&row, "service").map_err(QueryError::Protocol)?);
        }
        Ok(services)
    }
}

#[derive(Default)]
pub struct StickS3State {
    session: Mutex<Option<Session>>,
    active_cancel: Mutex<Option<(u64, Arc<AtomicBool>)>>,
}

impl StickS3State {
    pub fn snapshot(&self) -> Result<StickS3Snapshot, String> {
        let guard = self.session.lock().map_err(|_| "S3 会话锁已损坏")?;
        Ok(guard
            .as_ref()
            .map(|s| s.snapshot.clone())
            .unwrap_or_default())
    }

    fn signal_cancel(&self, expected: Option<u64>) {
        if let Ok(guard) = self.active_cancel.lock() {
            if let Some((session_id, flag)) = guard.as_ref() {
                if expected.is_none_or(|id| id == *session_id) {
                    flag.store(true, Ordering::Release);
                }
            }
        }
    }

    pub fn disconnect(&self, expected: Option<u64>) -> Result<StickS3Snapshot, String> {
        // Wake up any in-flight poll before waiting on the session mutex.
        self.signal_cancel(expected);
        let mut guard = self.session.lock().map_err(|_| "S3 会话锁已损坏")?;
        if expected.is_none()
            || guard
                .as_ref()
                .is_some_and(|s| s.snapshot.session_id == expected)
        {
            // Closing the console leaves radio links and persistent memories intact.
            *guard = None;
            if let Ok(mut cancel_guard) = self.active_cancel.lock() {
                *cancel_guard = None;
            }
        }
        Ok(guard
            .as_ref()
            .map(|s| s.snapshot.clone())
            .unwrap_or_default())
    }

    pub fn connect(&self, port_name: &str) -> Result<StickS3Snapshot, String> {
        self.signal_cancel(None);
        let mut guard = self.session.lock().map_err(|_| "S3 会话锁已损坏")?;
        *guard = None;
        let mut port = serialport::new(port_name, 115_200)
            .data_bits(DataBits::Eight)
            .parity(Parity::None)
            .stop_bits(StopBits::One)
            .flow_control(FlowControl::None)
            .timeout(Duration::from_millis(80))
            .preserve_dtr_on_open()
            .open()
            .map_err(|error| format!("无法打开 S3 串口 {port_name}：{error}"))?;
        // NUL invalidates the entire old line before LF. A bare LF could execute
        // another console client's unfinished mutation when reopening its port.
        port.write_all(b"\0\n")
            .map_err(|error| format!("无法初始化 S3 控制台：{error}"))?;
        let mut framer = RecordFramer::default();
        let deadline = Instant::now() + Duration::from_secs(12);
        let caps = loop {
            let reply = exchange(
                &mut *port,
                &mut framer,
                serde_json::json!({"op": "capabilities"}),
                Duration::from_millis(700),
            );
            match reply {
                Ok(value) if value["error"] != "unavailable" => break capabilities(&value)?,
                _ if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(150)),
                _ => return Err("未收到 S3 USB 控制台握手。请关闭其他串口监视器，确认固件支持 API v1，退出 USB DAP 后刷新串口重试".into()),
            }
        };
        let session_id = NEXT_SESSION.fetch_add(1, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        let snapshot = StickS3Snapshot {
            connected: true,
            session_id: Some(session_id),
            port_name: Some(port_name.into()),
            capabilities: Some(caps),
            data: None,
        };
        *guard = Some(Session {
            snapshot: snapshot.clone(),
            port: Box::new(port),
            framer,
            cancel: Arc::clone(&cancel),
            timings: DEFAULT_TIMINGS,
        });
        if let Ok(mut cancel_guard) = self.active_cancel.lock() {
            *cancel_guard = Some((session_id, cancel));
        }
        Ok(snapshot)
    }

    fn with_session<T>(
        &self,
        expected: u64,
        work: impl FnOnce(&mut Session) -> Result<T, QueryError>,
    ) -> Result<T, String> {
        let mut guard = self.session.lock().map_err(|_| "S3 会话锁已损坏")?;
        let session = guard
            .as_mut()
            .filter(|s| s.snapshot.session_id == Some(expected))
            .ok_or("S3 会话已过期，请重新连接")?;
        match work(session) {
            Ok(value) => Ok(value),
            Err(QueryError::Transport(message)) => {
                *guard = None;
                if let Ok(mut cancel_guard) = self.active_cancel.lock() {
                    *cancel_guard = None;
                }
                Err(message)
            }
            Err(QueryError::Protocol(message)) => Err(message),
        }
    }

    pub fn refresh(&self, expected: u64) -> Result<StickS3Snapshot, String> {
        self.with_session(expected, |session| session.refresh())
    }

    pub fn execute(
        &self,
        expected: u64,
        request: RadioMutation,
    ) -> Result<StickS3Snapshot, String> {
        let req = RadioRequest::from(request);
        req.validate()?;
        let value = serde_json::to_value(&req).map_err(|_| "无法编码 S3 操作")?;
        // Validate escaped size before touching the port or invalidating the session.
        encode_request(value, i32::MAX as u64)?;
        self.with_session(expected, |session| {
            session.apply(req)?;
            session.refresh()
        })
    }

    pub fn scan_wifi(&self, expected: u64) -> Result<WifiScanResults, String> {
        self.with_session(expected, |session| session.scan_wifi())
    }

    pub fn scan_ble(&self, expected: u64) -> Result<BleScanResults, String> {
        self.with_session(expected, |session| session.scan_ble())
    }

    pub fn ble_services(&self, expected: u64) -> Result<Vec<String>, String> {
        self.with_session(expected, |session| session.ble_services())
    }

    #[cfg(test)]
    pub fn request(&self, expected: u64, request: RadioRequest) -> Result<Value, String> {
        self.with_session(expected, |session| session.send_raw(request))
    }

    #[cfg(test)]
    fn attach_mock(
        &self,
        port: Box<dyn RadioPort>,
        capabilities: RadioCapabilities,
        timings: PollTimings,
    ) -> StickS3Snapshot {
        let session_id = NEXT_SESSION.fetch_add(1, Ordering::Relaxed);
        let cancel = Arc::new(AtomicBool::new(false));
        let snapshot = StickS3Snapshot {
            connected: true,
            session_id: Some(session_id),
            port_name: Some("MOCK".into()),
            capabilities: Some(capabilities),
            data: None,
        };
        *self.session.lock().unwrap() = Some(Session {
            snapshot: snapshot.clone(),
            port,
            framer: RecordFramer::default(),
            cancel: Arc::clone(&cancel),
            timings,
        });
        *self.active_cancel.lock().unwrap() = Some((session_id, cancel));
        snapshot
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    const FAST_TIMINGS: PollTimings = PollTimings {
        command_timeout: Duration::from_millis(120),
        command_poll: Duration::from_millis(5),
        scan_timeout: Duration::from_millis(80),
        scan_poll: Duration::from_millis(5),
    };

    type ReplyHandler = Box<dyn FnMut(&Value) -> std::io::Result<Value> + Send>;

    struct ScriptedPort {
        log: Arc<Mutex<Vec<Value>>>,
        handler: ReplyHandler,
        buf: Cursor<Vec<u8>>,
        line: Vec<u8>,
    }

    impl ScriptedPort {
        fn new(
            log: Arc<Mutex<Vec<Value>>>,
            handler: impl FnMut(&Value) -> std::io::Result<Value> + Send + 'static,
        ) -> Self {
            Self {
                log,
                handler: Box::new(handler),
                buf: Cursor::new(Vec::new()),
                line: Vec::new(),
            }
        }
    }

    impl Write for ScriptedPort {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.line.extend_from_slice(bytes);
            if let Some(pos) = self.line.iter().position(|&b| b == b'\n') {
                let raw: Vec<u8> = self.line.drain(..=pos).collect();
                let req: Value = serde_json::from_slice(&raw[..raw.len() - 1]).unwrap();
                self.log.lock().unwrap().push(req.clone());
                let mut reply = (self.handler)(&req)?;
                reply["v"] = Value::from(1);
                reply["id"] = req["id"].clone();
                if reply.get("ok").is_none() {
                    reply["ok"] = Value::from(true);
                }
                let mut out = vec![0x1e];
                out.extend_from_slice(&serde_json::to_vec(&reply).unwrap());
                out.push(b'\n');
                self.buf = Cursor::new(out);
            }
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl Read for ScriptedPort {
        fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
            self.buf.read(bytes)
        }
    }

    fn default_reply(req: &Value) -> Value {
        match req["op"].as_str().unwrap_or("") {
            "status" => serde_json::json!({
                "ap": "M5StickS3-test",
                "ap_ip": "192.168.4.1",
                "ble": "advertising",
                "ble_secure": 0,
                "uptime_s": 123
            }),
            "wifi.status" => serde_json::json!({
                "enabled": 1,
                "scanning": 0,
                "state": "connecting",
                "ssid": "Home",
                "ip": "",
                "rssi": -40,
                "reason": 0,
                "remember_pending": 1,
                "memory_error": 0
            }),
            "ble.status" => serde_json::json!({
                "enabled": 1,
                "scanning": 0,
                "connected": 0,
                "connecting": 0,
                "switching": 0,
                "address": "",
                "address_type": 0,
                "identity": "",
                "encrypted": 0,
                "bonded": 0,
                "error": 0,
                "remember_pending": 0,
                "memory_error": 0
            }),
            "wifi.saved" | "ble.saved" => serde_json::json!({
                "used_mask": 0,
                "preferred": -1,
                "slot": req["index"].as_u64().unwrap_or(0),
                "occupied": 0,
                "count": 0
            }),
            "command.result" => serde_json::json!({
                "ticket": req["ticket"],
                "state": "applied",
                "error_code": 0,
                "error_name": "ESP_OK"
            }),
            _ => serde_json::json!({ "result": "accepted", "ticket": 19 }),
        }
    }

    fn mock_state(
        handler: impl FnMut(&Value) -> std::io::Result<Value> + Send + 'static,
    ) -> (StickS3State, u64, Arc<Mutex<Vec<Value>>>) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let port = ScriptedPort::new(Arc::clone(&log), handler);
        let state = StickS3State::default();
        let snap = state.attach_mock(
            Box::new(port),
            RadioCapabilities {
                wifi: true,
                ble: true,
                memory_slots: 4,
            },
            FAST_TIMINGS,
        );
        (state, snap.session_id.unwrap(), log)
    }

    #[test]
    #[ignore = "Requires STICKS3_TEST_PORT and STICKS3_TEST_IP; reads USB status without changing Wi-Fi"]
    fn hardware_usb_wifi_status() {
        let port = std::env::var("STICKS3_TEST_PORT").expect("Set the authorized USB console port");
        let ip = std::env::var("STICKS3_TEST_IP").expect("Set the expected device IP");
        let state = StickS3State::default();
        let connected = state.connect(&port).expect("USB capability handshake");
        let session = connected.session_id.unwrap();
        let status = state.request(session, RadioRequest::WifiStatus).unwrap();
        assert_eq!(status["ok"], true);
        assert_eq!(status["state"], "connected");
        assert_eq!(status["ip"], ip);
        let saved = state
            .request(session, RadioRequest::WifiSaved { index: 0 })
            .unwrap();
        assert_eq!(saved["ok"], true);
        assert!(saved["used_mask"].is_u64());
        println!(
            "USB capability handshake and Wi-Fi status passed: IP={ip}, used_mask={}",
            saved["used_mask"]
        );
        assert!(!state.disconnect(Some(session)).unwrap().connected);
    }

    #[test]
    fn used_memory_slots_decodes_sparse_bitmask_and_rejects_out_of_range() {
        assert_eq!(used_memory_slots(10).unwrap(), vec![1, 3]);
        assert_eq!(used_memory_slots(0).unwrap(), Vec::<u8>::new());
        assert!(used_memory_slots(16).is_err());
    }

    #[test]
    fn execute_polls_ticket_and_does_not_treat_applied_as_connected() {
        let mut polls = 0;
        let (state, sid, log) = mock_state(move |req| {
            if req["op"] == "command.result" {
                polls += 1;
                return Ok(serde_json::json!({
                    "ticket": 19,
                    "state": if polls < 3 { "queued" } else { "applied" }
                }));
            }
            Ok(default_reply(req))
        });

        let snap = state
            .execute(
                sid,
                RadioMutation::WifiConnect {
                    ssid: "Home".into(),
                    password: "password".into(),
                    remember: true,
                },
            )
            .unwrap();
        let wifi = snap.data.as_ref().unwrap().wifi.as_ref().unwrap();
        assert_eq!(wifi.state, "connecting");
        assert_eq!(wifi.ip, "");
        assert!(wifi.remember_pending);
        assert!(snap.data.as_ref().unwrap().wifi_saved.is_empty());

        let requests = log.lock().unwrap();
        assert_eq!(
            requests
                .iter()
                .filter(|r| r["op"] == "wifi.connect")
                .count(),
            1
        );
        assert_eq!(
            requests
                .iter()
                .filter(|r| r["op"] == "command.result" && r["ticket"] == 19)
                .count(),
            3
        );
    }

    #[test]
    fn execute_does_not_retry_busy_or_failed_mutations_and_keeps_session_open() {
        let (state, sid, log) = mock_state(|req| {
            if req["op"] == "wifi.enable" {
                return Ok(serde_json::json!({ "ok": false, "error": "busy" }));
            }
            if req["op"] == "command.result" {
                return Ok(serde_json::json!({
                    "ticket": 19,
                    "state": "failed",
                    "error_name": "ESP_ERR_NO_MEM",
                    "error_code": 257
                }));
            }
            Ok(default_reply(req))
        });
        let err = state.execute(sid, RadioMutation::WifiEnable).unwrap_err();
        assert!(err.contains("队列已满"));
        assert_eq!(
            log.lock()
                .unwrap()
                .iter()
                .filter(|r| r["op"] == "wifi.enable")
                .count(),
            1
        );
        let err = state.execute(sid, RadioMutation::WifiRemember).unwrap_err();
        assert!(err.contains("ESP_ERR_NO_MEM"));
        assert!(state.snapshot().unwrap().connected);
    }

    #[test]
    fn transport_error_drops_session_without_retrying_mutation() {
        let (state, sid, log) = mock_state(|req| {
            if req["op"] == "ble.disconnect" {
                return Err(std::io::Error::new(ErrorKind::BrokenPipe, "usb removed"));
            }
            Ok(default_reply(req))
        });
        let err = state
            .execute(sid, RadioMutation::BleDisconnect)
            .unwrap_err();
        assert!(err.contains("操作结果未知"));
        assert!(!state.snapshot().unwrap().connected);
        assert_eq!(
            log.lock()
                .unwrap()
                .iter()
                .filter(|r| r["op"] == "ble.disconnect")
                .count(),
            1
        );
    }

    #[test]
    fn refresh_reads_sparse_memory_slots_1_and_3() {
        let (state, sid, _) = mock_state(|req| {
            if req["op"] == "wifi.saved" {
                let slot = req["index"].as_u64().unwrap_or(0);
                return Ok(serde_json::json!({
                    "used_mask": 10,
                    "preferred": 3,
                    "slot": slot,
                    "occupied": if slot == 1 || slot == 3 { 1 } else { 0 },
                    "ssid": format!("Network {slot}")
                }));
            }
            Ok(default_reply(req))
        });
        let snap = state.refresh(sid).unwrap();
        assert_eq!(
            snap.data.unwrap().wifi_saved,
            vec![
                RadioMemory {
                    slot: 1,
                    label: "Network 1".into(),
                    preferred: false,
                    address_type: None,
                },
                RadioMemory {
                    slot: 3,
                    label: "Network 3".into(),
                    preferred: true,
                    address_type: None,
                },
            ]
        );
    }

    #[test]
    fn scan_wifi_rereads_if_generation_changes_mid_page_and_sends_scan_once() {
        let mut heads = 0u32;
        let (state, sid, log) = mock_state(move |req| {
            if req["op"] == "wifi.scan.results" {
                let index = req["index"].as_u64().unwrap_or(0);
                if index == 0 {
                    heads += 1;
                }
                let generation = if heads == 1 {
                    1
                } else if heads == 2 && index == 0 {
                    2
                } else {
                    3
                };
                return Ok(serde_json::json!({
                    "enabled": 1,
                    "scanning": 0,
                    "generation": generation,
                    "error": 0,
                    "count": 2,
                    "total": 2,
                    "index": index,
                    "ssid": format!("Round{generation}-{index}"),
                    "bssid": format!("AA:BB:CC:DD:EE:0{index}"),
                    "rssi": -40,
                    "channel": 6,
                    "auth": 3
                }));
            }
            Ok(default_reply(req))
        });

        let scan = state.scan_wifi(sid).unwrap();
        assert_eq!(scan.generation, 3);
        let ssids: Vec<&str> = scan.rows.iter().map(|r| r.ssid.as_str()).collect();
        assert_eq!(ssids, vec!["Round3-0", "Round3-1"]);
        assert_eq!(
            log.lock()
                .unwrap()
                .iter()
                .filter(|r| r["op"] == "wifi.scan")
                .count(),
            1
        );
    }

    #[test]
    fn scan_ble_times_out_when_generation_unchanged_and_preserves_address_type() {
        let (state, sid, _) = mock_state(|req| {
            if req["op"] == "ble.scan.results" {
                return Ok(serde_json::json!({
                    "enabled": 1,
                    "scanning": 0,
                    "generation": 4,
                    "error": 0,
                    "count": 0,
                    "total": 0
                }));
            }
            Ok(default_reply(req))
        });
        assert!(state.scan_ble(sid).unwrap_err().contains("25 秒"));

        let mut heads = 0u32;
        let (state, sid, _) = mock_state(move |req| {
            if req["op"] == "ble.scan.results" {
                heads += 1;
                return Ok(serde_json::json!({
                    "enabled": 1,
                    "scanning": 0,
                    "generation": if heads == 1 { 0 } else { 1 },
                    "error": 0,
                    "count": 1,
                    "total": 1,
                    "index": 0,
                    "name": "Beacon",
                    "address": "CA:11:22:33:44:55",
                    "address_type": 1,
                    "rssi": -70,
                    "connectable": 0
                }));
            }
            Ok(default_reply(req))
        });
        let scan = state.scan_ble(sid).unwrap();
        assert_eq!(scan.rows[0].address_type, 1);
        assert!(!scan.rows[0].connectable);
    }

    #[test]
    fn ble_services_reads_primary_services_and_rejects_mid_read_disconnect() {
        let (state, sid, _) = mock_state(|req| {
            if req["op"] == "ble.peer" {
                let idx = req["index"].as_u64().unwrap_or(0);
                return Ok(serde_json::json!({
                    "connected": 1,
                    "address": "AA:BB:CC:DD:EE:FF",
                    "service_count": 2,
                    "service": if idx == 0 { "180A" } else { "180F" }
                }));
            }
            Ok(default_reply(req))
        });
        assert_eq!(state.ble_services(sid).unwrap(), vec!["180A", "180F"]);
    }

    #[test]
    fn frames_only_rs_records_and_recovers_after_damage() {
        let mut framer = RecordFramer::default();
        let mut replies = Vec::new();
        let stream = b"secret setup log\n{\"v\":1,\"id\":1,\"ok\":true}\n\x1ebroken\n\x1e{\"v\":2,\"id\":1,\"ok\":true}\n\x1e{\"v\":1,\"id\":1,\"ok\":true}\r\n\x1epartial\x1e{\"v\":1,\"id\":2,\"ok\":false}\n";
        for chunk in stream.chunks(3) {
            for &byte in chunk {
                if let Some(value) = framer.push(byte) {
                    replies.push(value);
                }
            }
        }
        assert_eq!(replies.len(), 2);
        assert_eq!(replies[0]["id"], 1);
        assert_eq!(replies[1]["id"], 2);
        framer.push(0x1e);
        for _ in 0..MAX_RECORD + 50 {
            assert!(framer.push(b'a').is_none());
        }
        assert!(framer.bytes.len() <= MAX_RECORD);
        for &byte in b"{\"v\":1,\"id\":3,\"ok\":true}\n" {
            assert!(framer.push(byte).is_none());
        }
        let values: Vec<_> = b"\x1e{\"v\":1,\"id\":4,\"ok\":true}\n"
            .iter()
            .filter_map(|&b| framer.push(b))
            .collect();
        assert_eq!(values.len(), 1);
    }

    #[test]
    fn credentials_use_utf8_bytes_and_json_escaping() {
        let valid = RadioRequest::WifiConnect {
            ssid: "家庭网络".into(),
            password: "pa\"ss\\word".into(),
            remember: true,
        };
        valid.validate().unwrap();
        let encoded = encode_request(serde_json::to_value(valid).unwrap(), 7).unwrap();
        let decoded: Value = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(decoded["password"], "pa\"ss\\word");
        assert_eq!(encoded.last(), Some(&b'\n'));
        for (ssid, password) in [
            ("网".repeat(11), String::new()),
            ("ok".into(), "short".into()),
            ("ok".into(), "z".repeat(64)),
            ("ok\0".into(), String::new()),
        ] {
            assert!(RadioRequest::WifiConnect {
                ssid,
                password,
                remember: false
            }
            .validate()
            .is_err());
        }
        assert!(encode_request(serde_json::json!({"op":"wifi.connect", "ssid":"x", "password":"\u{1}".repeat(63), "remember":true}), 1).is_err());
    }

    #[test]
    fn rejects_unlisted_operations_fields_and_invalid_targets() {
        for value in [
            serde_json::json!({"op":"wifi.clear"}),
            serde_json::json!({"op":"wifi.forget","slot":0,"all":true}),
            serde_json::json!({"op":"wifi.connect","ssid":"x","password":"","remember":true,"token":"x"}),
        ] {
            assert!(serde_json::from_value::<RadioRequest>(value).is_err());
        }
        assert!(RadioRequest::WifiUse { slot: 4 }.validate().is_err());
        assert!(RadioRequest::CommandResult { ticket: 0 }
            .validate()
            .is_err());
        assert!(RadioRequest::BleConnect {
            address: "AA:BB:CC:DD:EE:FF".into(),
            address_type: 4,
            remember: true
        }
        .validate()
        .is_err());
    }

    #[test]
    fn handshake_requires_physical_console_capabilities() {
        let mut reply = serde_json::json!({"ok":true,"api":1,"memory_slots":4,"wifi":1,"ble":0,"request_bytes":256,"serial_framing":"RS-JSON-LF","auth":"physical"});
        assert!(!capabilities(&reply).unwrap().ble);
        reply["auth"] = Value::from("token");
        assert!(capabilities(&reply).is_err());
    }

    #[test]
    fn exchange_ignores_stale_ids_and_writes_a_mutation_once() {
        struct FakePort {
            written: Vec<u8>,
            response: std::io::Cursor<Vec<u8>>,
        }
        impl Write for FakePort {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.written.extend_from_slice(bytes);
                let request: Value = serde_json::from_slice(&self.written).unwrap();
                self.response = std::io::Cursor::new(format!("boot log\n\x1e{{\"v\":1,\"id\":2147483647,\"ok\":true}}\n\x1e{{\"v\":1,\"id\":{},\"ok\":true,\"ticket\":42}}\n", request["id"]).into_bytes());
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                panic!("USB flush is not bounded")
            }
        }
        impl Read for FakePort {
            fn read(&mut self, bytes: &mut [u8]) -> std::io::Result<usize> {
                self.response.read(&mut bytes[..3])
            }
        }
        let mut port = FakePort {
            written: Vec::new(),
            response: std::io::Cursor::new(Vec::new()),
        };
        let reply = exchange(
            &mut port,
            &mut RecordFramer::default(),
            serde_json::json!({"op":"wifi.scan"}),
            RESPONSE_TIMEOUT,
        )
        .unwrap();
        assert_eq!(reply["ticket"], 42);
        assert_eq!(port.written.iter().filter(|&&b| b == b'\n').count(), 1);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn serial_session_handshakes_clears_partial_input_and_isolates_old_ids() {
        use serialport::SerialPort;

        let (mut peer, slave) = serialport::TTYPort::pair().unwrap();
        peer.set_timeout(Duration::from_secs(2)).unwrap();
        let path = slave.name().unwrap();
        let (stop, stopped) = std::sync::mpsc::channel();
        let device = std::thread::spawn(move || {
            let mut line = Vec::new();
            let mut byte = [0u8; 1];
            let mut seen = Vec::new();
            for _ in 0..3 {
                line.clear();
                loop {
                    peer.read_exact(&mut byte).unwrap();
                    if byte[0] == b'\n' {
                        break;
                    }
                    line.push(byte[0]);
                }
                if line == b"\0" {
                    seen.push("invalidated_partial".to_owned());
                    peer.write_all(
                        b"\x1e{\"v\":1,\"id\":1,\"ok\":false,\"error\":\"invalid_line\"}\n",
                    )
                    .unwrap();
                    continue;
                }
                let request: Value = serde_json::from_slice(&line).unwrap();
                assert!(request["id"].as_u64().unwrap() >= CLIENT_ID_BASE);
                seen.push(request["op"].as_str().unwrap().to_owned());
                let mut reply = if request["op"] == "capabilities" {
                    serde_json::json!({"api":1,"memory_slots":4,"wifi":1,"ble":1,"request_bytes":256,"serial_framing":"RS-JSON-LF","auth":"physical"})
                } else {
                    assert_eq!(request["op"], "wifi.scan");
                    serde_json::json!({"result":"accepted","ticket":37})
                };
                reply["v"] = Value::from(1);
                reply["id"] = request["id"].clone();
                reply["ok"] = Value::from(true);
                // Mixed logs, fragmented records and CRLF cross the real serialport path.
                peer.write_all(b"I boot: setup log ignored\n\x1e").unwrap();
                let encoded = serde_json::to_vec(&reply).unwrap();
                for chunk in encoded.chunks(7) {
                    peer.write_all(chunk).unwrap();
                }
                peer.write_all(b"\r\n").unwrap();
            }
            stopped.recv_timeout(Duration::from_secs(5)).unwrap();
            seen
        });
        let state = StickS3State::default();
        let snapshot = state.connect(&path).unwrap();
        let id = snapshot.session_id.unwrap();
        assert!(state.request(id + 1, RadioRequest::WifiScan).is_err());
        assert!(state.disconnect(Some(id + 1)).unwrap().connected);
        let response = state.request(id, RadioRequest::WifiScan).unwrap();
        assert_eq!(response["ticket"], 37);
        assert!(!state.disconnect(Some(id)).unwrap().connected);
        assert!(state.request(id, RadioRequest::WifiScan).is_err());
        stop.send(()).unwrap();
        assert_eq!(
            device.join().unwrap(),
            ["invalidated_partial", "capabilities", "wifi.scan"]
        );
    }
}
