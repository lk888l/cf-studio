use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use reqwest::{redirect::Policy, Client};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use specta::Type;
use tauri::{ipc::Channel, State};

pub const MAX_IMAGE_SIZE: usize = 0x1f0000;
const CHUNK_SIZE: usize = 16384;
const BOOT_POLL_ATTEMPTS: usize = 60;
const BOOT_POLL_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct WifiOtaState {
    active: Mutex<Option<Arc<AtomicBool>>>,
}

struct ActiveOperation<'a> {
    owner: &'a WifiOtaState,
    canceled: Arc<AtomicBool>,
}

impl WifiOtaState {
    fn start(&self) -> Result<ActiveOperation<'_>, String> {
        let mut active = self.active.lock().map_err(|_| "Wi-Fi 升级会话不可用")?;
        if active.is_some() {
            return Err("已有 Wi-Fi 升级正在进行".into());
        }
        let canceled = Arc::new(AtomicBool::new(false));
        *active = Some(canceled.clone());
        Ok(ActiveOperation {
            owner: self,
            canceled,
        })
    }

    pub fn cancel(&self) -> Result<(), String> {
        let active = self.active.lock().map_err(|_| "Wi-Fi 升级会话不可用")?;
        if let Some(flag) = active.as_ref() {
            flag.store(true, Ordering::Release);
        }
        Ok(())
    }
}

impl Drop for ActiveOperation<'_> {
    fn drop(&mut self) {
        *self.owner.active.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct C3ImageInfo {
    pub size: u32,
    pub version: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct WifiOtaStatus {
    pub job: u32,
    pub state: String,
    pub error: String,
    pub received: u32,
    pub size: u32,
    pub version: String,
    pub running: String,
    pub slot: String,
    pub busy: bool,
    pub https_configured: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub available: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub available_size: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct WifiOtaProgress {
    pub phase: String,
    pub received: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<WifiOtaStatus>,
}

pub fn parse_version(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.');
    let mut numbers = [0u32; 3];
    for dst in &mut numbers {
        let part = parts.next()?;
        if part.is_empty()
            || (part.len() > 1 && part.starts_with('0'))
            || !part.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        *dst = part.parse().ok()?;
    }
    parts.next().is_none().then_some(numbers)
}

#[cfg(test)]
pub fn newer_firmware(target: &str, running: &str) -> bool {
    match (parse_version(target), parse_version(running)) {
        (Some(next), Some(current)) => next > current,
        _ => false,
    }
}

pub fn check_host(host: &str) -> Result<Ipv4Addr, String> {
    let trimmed = host.trim();
    let parts: Vec<&str> = trimmed.split('.').collect();
    if parts.len() != 4
        || parts.iter().any(|p| {
            p.is_empty()
                || p.len() > 3
                || (p.len() > 1 && p.starts_with('0'))
                || !p.bytes().all(|b| b.is_ascii_digit())
        })
    {
        return Err("请输入掌机显示的 Wi-Fi IPv4 地址".into());
    }
    let addr: Ipv4Addr = trimmed
        .parse()
        .map_err(|_| "请输入掌机显示的 Wi-Fi IPv4 地址".to_string())?;
    if addr.octets()[0] == 0 || addr.is_loopback() || addr.octets()[0] >= 224 {
        return Err("请输入掌机显示的 Wi-Fi IPv4 地址".into());
    }
    Ok(addr)
}

pub fn inspect_image(bytes: &[u8]) -> Result<C3ImageInfo, String> {
    let field = |start: usize| -> Option<&str> {
        let data = bytes.get(start..start + 32)?;
        let end = data.iter().position(|&v| v == 0).unwrap_or(data.len());
        std::str::from_utf8(&data[..end]).ok()
    };
    let version = field(48).unwrap_or("");
    if !(8192..=MAX_IMAGE_SIZE).contains(&bytes.len())
        || !bytes.len().is_multiple_of(4096)
        || bytes[0] != 0xe9
        || bytes[12..14] != [5, 0]
        || bytes[32..36] != 0xabcd5432u32.to_le_bytes()
        || field(80) != Some("espc3_integrated")
        || parse_version(version).is_none()
        || bytes[bytes.len() - 4096..bytes.len() - 4094] != [0xe7, 2]
    {
        return Err("请选择已签名的 ESP32-C3 GameBox 应用镜像 firmware.bin".into());
    }
    let digest = Sha256::digest(bytes);
    Ok(C3ImageInfo {
        size: bytes.len() as u32,
        version: version.to_string(),
        sha256: hex::encode(digest),
    })
}

fn allowed_operation(path: &str) -> bool {
    if matches!(path, "status" | "session" | "begin") {
        return true;
    }
    let Some((action, args)) = path.split_once("?job=") else {
        return false;
    };
    let (job, offset) = args.split_once("&offset=").unwrap_or((args, ""));
    let valid_job = job.parse::<u32>().is_ok_and(|n| n > 0);
    valid_job
        && match action {
            "finish" | "cancel" => args == job,
            "chunk" => offset.parse::<usize>().is_ok_and(|n| n <= 2 * 1024 * 1024),
            _ => false,
        }
}

fn parse_status_value(data: &Value) -> Result<WifiOtaStatus, String> {
    let obj = data.as_object().ok_or("掌机升级状态无效")?;
    let u32_field = |key: &str| -> Result<u32, String> {
        let value = obj
            .get(key)
            .and_then(Value::as_u64)
            .ok_or("掌机升级状态无效")?;
        u32::try_from(value).map_err(|_| "掌机升级状态无效".to_string())
    };
    let str_field = |key: &str| -> Result<String, String> {
        obj.get(key)
            .and_then(Value::as_str)
            .map(ToOwned::to_owned)
            .ok_or_else(|| "掌机升级状态无效".to_string())
    };
    let bool_field = |key: &str| -> Result<bool, String> {
        obj.get(key)
            .and_then(Value::as_bool)
            .ok_or_else(|| "掌机升级状态无效".to_string())
    };
    let available = obj
        .get("available")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    let available_size = obj
        .get("available_size")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok());
    Ok(WifiOtaStatus {
        job: u32_field("job")?,
        received: u32_field("received")?,
        size: u32_field("size")?,
        state: str_field("state")?,
        error: str_field("error")?,
        version: str_field("version")?,
        running: str_field("running")?,
        slot: str_field("slot")?,
        busy: bool_field("busy")?,
        https_configured: bool_field("https_configured")?,
        available,
        available_size,
    })
}

fn http_client() -> Result<&'static Client, String> {
    static CLIENT: OnceLock<Result<Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            Client::builder()
                .no_proxy()
                .redirect(Policy::none())
                .connect_timeout(Duration::from_secs(3))
                .timeout(Duration::from_secs(18))
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)
}

async fn send_request_to_base(
    client: &Client,
    base_url: &str,
    path: &str,
    token: Option<&str>,
    json_body: Option<&Value>,
    bytes: Option<&[u8]>,
) -> Result<Value, String> {
    if !allowed_operation(path) {
        return Err("升级请求地址无效".into());
    }
    if token.is_some_and(|v| v.len() != 32 || !v.bytes().all(|b| b.is_ascii_hexdigit()))
        || bytes.is_some_and(|b| b.is_empty() || b.len() > 32768)
    {
        return Err("升级请求参数无效".into());
    }
    let url = format!("{base_url}/api/v1/ota/{path}");
    let mut request = if path == "status" {
        client.get(url)
    } else {
        client.post(url)
    };
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    if let Some(value) = json_body {
        let text = serde_json::to_vec(value).map_err(|_| "升级请求参数无效")?;
        if text.len() > 512 {
            return Err("升级请求参数过长".into());
        }
        request = request
            .header("Content-Type", "application/json")
            .body(text);
    } else if let Some(data) = bytes {
        request = request
            .header("Content-Type", "application/octet-stream")
            .body(data.to_vec());
    } else if path != "status" {
        request = request.header("Content-Length", "0").body(Vec::new());
    }
    let mut response = request
        .send()
        .await
        .map_err(|_| "无法连接掌机，请检查升级页、IP 和局域网")?;
    let status = response.status();
    let mut buffer = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| "掌机响应中断")? {
        if buffer.len() + chunk.len() > 4096 {
            return Err("掌机响应超限".into());
        }
        buffer.extend_from_slice(&chunk);
    }
    let data: Value = serde_json::from_slice(&buffer)
        .map_err(|_| format!("掌机返回无效响应（HTTP {status}）"))?;
    if !status.is_success() {
        return Err(format!(
            "掌机拒绝请求（HTTP {}）：{}",
            status.as_u16(),
            data["error"].as_str().unwrap_or("unknown")
        ));
    }
    Ok(data)
}

async fn read_status_from_base(client: &Client, base_url: &str) -> Result<WifiOtaStatus, String> {
    let data = send_request_to_base(client, base_url, "status", None, None, None).await?;
    parse_status_value(&data)
}

#[allow(clippy::too_many_arguments)]
async fn install_to_base(
    client: &Client,
    base_url: &str,
    code: &str,
    bytes: &[u8],
    expected: &C3ImageInfo,
    canceled: &AtomicBool,
    poll_interval: Duration,
    mut on_progress: impl FnMut(WifiOtaProgress),
) -> Result<WifiOtaStatus, String> {
    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return Err("请输入掌机显示的六位升级码".into());
    }
    let actual = inspect_image(bytes).map_err(|_| "固件清单与镜像不一致".to_string())?;
    if actual.size != expected.size
        || actual.version != expected.version
        || expected.sha256.len() != 64
        || !expected
            .sha256
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        || actual.sha256 != expected.sha256
    {
        return Err("固件清单与镜像不一致".into());
    }
    let assert_active = || -> Result<(), String> {
        if canceled.load(Ordering::Acquire) {
            Err("已取消传输".into())
        } else {
            Ok(())
        }
    };
    assert_active()?;
    let session = send_request_to_base(
        client,
        base_url,
        "session",
        None,
        Some(&json!({ "code": code })),
        None,
    )
    .await?;
    let token = session
        .get("token")
        .and_then(Value::as_str)
        .filter(|value| value.len() == 32 && value.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("掌机未返回有效会话，请重新开启升级")?
        .to_string();

    assert_active()?;
    let begin = send_request_to_base(
        client,
        base_url,
        "begin",
        Some(&token),
        Some(&json!({
            "size": expected.size,
            "version": expected.version,
            "sha256": expected.sha256,
        })),
        None,
    )
    .await?;
    let job = begin
        .get("job")
        .and_then(Value::as_u64)
        .and_then(|v| u32::try_from(v).ok())
        .filter(|&v| v >= 1)
        .ok_or("掌机未返回有效任务编号")?;

    let mut finishing = false;
    let upload_result: Result<(), String> = async {
        on_progress(WifiOtaProgress {
            phase: "uploading".into(),
            received: 0,
            status: None,
        });
        let mut offset = 0usize;
        while offset < bytes.len() {
            assert_active()?;
            let end = (offset + CHUNK_SIZE).min(bytes.len());
            let chunk_path = format!("chunk?job={job}&offset={offset}");
            let received = match send_request_to_base(
                client,
                base_url,
                &chunk_path,
                Some(&token),
                None,
                Some(&bytes[offset..end]),
            )
            .await
            {
                Ok(reply) => reply
                    .get("received")
                    .and_then(Value::as_u64)
                    .and_then(|v| usize::try_from(v).ok()),
                Err(error) => {
                    let status = read_status_from_base(client, base_url).await?;
                    if status.job != job
                        || status.state != "receiving"
                        || status.received as usize != end
                    {
                        return Err(error);
                    }
                    Some(status.received as usize)
                }
            };
            if received != Some(end) {
                return Err("设备回执偏移与固件不一致".into());
            }
            offset = end;
            on_progress(WifiOtaProgress {
                phase: "uploading".into(),
                received: end as u32,
                status: None,
            });
        }
        assert_active()?;
        finishing = true;
        let finish_path = format!("finish?job={job}");
        match send_request_to_base(client, base_url, &finish_path, Some(&token), None, None).await {
            Ok(result) => {
                if result.get("accepted").and_then(Value::as_bool) != Some(true) {
                    return Err("掌机未确认固件提交".into());
                }
            }
            Err(error) => {
                // A reboot can close the connection before the final response reaches the client.
                if let Ok(status) = read_status_from_base(client, base_url).await {
                    if !matches!(
                        status.state.as_str(),
                        "reboot_pending" | "verifying" | "confirmed"
                    ) {
                        return Err(error);
                    }
                }
            }
        }
        Ok(())
    }
    .await;

    if let Err(error) = upload_result {
        if !finishing {
            let cancel_path = format!("cancel?job={job}");
            let _ = send_request_to_base(client, base_url, &cancel_path, Some(&token), None, None)
                .await;
        }
        return Err(error);
    }

    on_progress(WifiOtaProgress {
        phase: "rebooting".into(),
        received: expected.size,
        status: None,
    });
    for _ in 0..BOOT_POLL_ATTEMPTS {
        if canceled.load(Ordering::Acquire) {
            return Err("等待已停止，可重新读取设备状态".into());
        }
        if let Ok(status) = read_status_from_base(client, base_url).await {
            on_progress(WifiOtaProgress {
                phase: "rebooting".into(),
                received: expected.size,
                status: Some(status.clone()),
            });
            if status.job == job
                && status.state == "confirmed"
                && status.running == expected.version
            {
                return Ok(status);
            }
            if status.job == job
                && matches!(status.state.as_str(), "failed" | "rolled_back" | "canceled")
            {
                let detail = if status.error.is_empty() {
                    status.state.as_str()
                } else {
                    status.error.as_str()
                };
                return Err(format!("掌机升级未成功：{detail}"));
            }
        }
        tokio::time::sleep(poll_interval).await;
    }
    Err("尚未确认新版本，请重新打开掌机升级页并读取状态".into())
}

#[tauri::command]
pub fn c3_ota_inspect(data: Vec<u8>) -> Result<C3ImageInfo, String> {
    inspect_image(&data)
}

#[tauri::command]
pub async fn c3_ota_status(host: String) -> Result<WifiOtaStatus, String> {
    let addr = check_host(&host)?;
    let client = http_client()?;
    read_status_from_base(client, &format!("http://{addr}")).await
}

#[tauri::command]
pub async fn c3_ota_install(
    state: State<'_, WifiOtaState>,
    host: String,
    code: String,
    data: Vec<u8>,
    expected: C3ImageInfo,
    progress: Channel<WifiOtaProgress>,
) -> Result<WifiOtaStatus, String> {
    let addr = check_host(&host)?;
    let operation = state.start()?;
    let client = http_client()?;
    install_to_base(
        client,
        &format!("http://{addr}"),
        &code,
        &data,
        &expected,
        &operation.canceled,
        BOOT_POLL_INTERVAL,
        |event| {
            let _ = progress.send(event);
        },
    )
    .await
}

#[tauri::command]
pub fn c3_ota_cancel(state: State<'_, WifiOtaState>) -> Result<(), String> {
    state.cancel()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    fn fixture_image() -> Vec<u8> {
        let mut data = vec![0u8; 20480];
        data[0] = 0xe9;
        data[12] = 5;
        data[32..36].copy_from_slice(&0xabcd5432u32.to_le_bytes());
        data[48..53].copy_from_slice(b"2.0.1");
        data[80..96].copy_from_slice(b"espc3_integrated");
        let len = data.len();
        data[len - 4096] = 0xe7;
        data[len - 4095] = 2;
        data
    }

    #[test]
    fn only_device_ota_routes() {
        assert!(allowed_operation("chunk?job=2&offset=16384"));
        assert!(allowed_operation("finish?job=2"));
        for invalid in [
            "../../",
            "chunk?job=0&offset=0",
            "finish?job=2&offset=0",
            "chunk?job=3",
            "http://example/",
        ] {
            assert!(!allowed_operation(invalid));
        }
    }

    #[test]
    fn rejects_invalid_images_and_hosts() {
        let mut bytes = fixture_image();
        let info = inspect_image(&bytes).unwrap();
        assert_eq!(info.version, "2.0.1");
        assert_eq!(info.size, 20480);
        assert_eq!(info.sha256.len(), 64);

        bytes[12] = 0;
        assert!(inspect_image(&bytes).is_err());
        let truncated = &fixture_image()[..16384];
        assert!(inspect_image(truncated).is_err());
        assert!(check_host("192.168.1.2:8000").is_err());
        assert!(check_host("127.0.0.1").is_err());
        assert!(check_host("0.0.0.1").is_err());
        assert!(check_host("224.0.0.1").is_err());
        assert!(check_host("192.168.4.1").is_ok());
    }

    #[test]
    fn version_comparison_and_slot_capacity_match_device() {
        assert_eq!(MAX_IMAGE_SIZE, 0x1f0000);
        assert!(newer_firmware("1.10.0", "1.9.99"));
        for version in ["1.3.3", "1.2.10", "1.3", "1.03.4", "4294967296.0.0"] {
            assert!(!newer_firmware(version, "1.3.3"));
        }
    }

    #[test]
    fn bundled_firmware_matches_manifest() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../src/assets/c3-ota");
        let bin_path = dir.join("firmware.bin");
        let manifest_path = dir.join("manifest.json");
        if !bin_path.exists() || !manifest_path.exists() {
            return;
        }
        let bytes = std::fs::read(&bin_path).expect("read bundled firmware");
        let manifest: Value =
            serde_json::from_slice(&std::fs::read(&manifest_path).expect("read manifest"))
                .expect("parse manifest");
        let info = inspect_image(&bytes).expect("inspect bundled firmware");
        assert_eq!(manifest["product"].as_str(), Some("espc3_integrated"));
        assert_eq!(manifest["target"].as_str(), Some("esp32c3"));
        assert_eq!(manifest["version"].as_str(), Some(info.version.as_str()));
        assert_eq!(manifest["size"].as_u64(), Some(u64::from(info.size)));
        assert_eq!(manifest["sha256"].as_str(), Some(info.sha256.as_str()));
    }

    async fn read_http_request(socket: &mut tokio::net::TcpStream) -> (String, String, Vec<u8>) {
        let mut buf = Vec::new();
        let mut tmp = [0u8; 4096];
        let header_end = loop {
            let n = socket.read(&mut tmp).await.unwrap();
            assert!(n > 0);
            buf.extend_from_slice(&tmp[..n]);
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break pos + 4;
            }
        };
        let header_text = String::from_utf8_lossy(&buf[..header_end]).into_owned();
        let mut lines = header_text.lines();
        let first = lines.next().unwrap();
        let mut first_parts = first.split_whitespace();
        let method = first_parts.next().unwrap().to_string();
        let path = first_parts.next().unwrap().to_string();
        let content_length = lines
            .find_map(|line| {
                let (k, v) = line.split_once(':')?;
                k.eq_ignore_ascii_case("content-length")
                    .then(|| v.trim().parse::<usize>().ok())
                    .flatten()
            })
            .unwrap_or(0);
        let mut body = buf[header_end..].to_vec();
        while body.len() < content_length {
            let n = socket.read(&mut tmp).await.unwrap();
            assert!(n > 0);
            body.extend_from_slice(&tmp[..n]);
        }
        body.truncate(content_length);
        (method, path, body)
    }

    async fn write_json_response(socket: &mut tokio::net::TcpStream, status: u16, body: Value) {
        let payload = serde_json::to_vec(&body).unwrap();
        let resp = format!(
            "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            payload.len()
        );
        socket.write_all(resp.as_bytes()).await.unwrap();
        socket.write_all(&payload).await.unwrap();
    }

    #[tokio::test(flavor = "current_thread")]
    async fn uploads_chunks_verifies_offsets_and_confirms_boot() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let bytes = fixture_image();
        let info = inspect_image(&bytes).unwrap();
        let expected_len = bytes.len();

        let server = tokio::spawn(async move {
            let mut received = 0usize;
            for step in 0..6 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let (_method, path, body) = read_http_request(&mut socket).await;
                match path.as_str() {
                    "/api/v1/ota/session" => {
                        let parsed: Value = serde_json::from_slice(&body).unwrap();
                        assert_eq!(parsed["code"], "000123");
                        write_json_response(&mut socket, 200, json!({ "token": "b".repeat(32) }))
                            .await;
                    }
                    "/api/v1/ota/begin" => {
                        write_json_response(&mut socket, 200, json!({ "job": 5 })).await;
                    }
                    p if p.starts_with("/api/v1/ota/chunk?job=5&offset=") => {
                        let offset: usize = p
                            .strip_prefix("/api/v1/ota/chunk?job=5&offset=")
                            .unwrap()
                            .parse()
                            .unwrap();
                        assert_eq!(offset, received);
                        received += body.len();
                        write_json_response(&mut socket, 200, json!({ "received": received }))
                            .await;
                    }
                    "/api/v1/ota/finish?job=5" => {
                        assert_eq!(received, expected_len);
                        write_json_response(&mut socket, 200, json!({ "accepted": true })).await;
                    }
                    "/api/v1/ota/status" => {
                        let state = if step < 5 {
                            "reboot_pending"
                        } else {
                            "confirmed"
                        };
                        let running = if state == "confirmed" {
                            "2.0.1"
                        } else {
                            "1.0.0"
                        };
                        write_json_response(
                            &mut socket,
                            200,
                            json!({
                                "job": 5,
                                "size": expected_len,
                                "received": received,
                                "state": state,
                                "version": "2.0.1",
                                "running": running,
                                "slot": "ota_1",
                                "error": "",
                                "busy": false,
                                "https_configured": false
                            }),
                        )
                        .await;
                    }
                    other => panic!("unexpected path {other}"),
                }
            }
        });

        let canceled = AtomicBool::new(false);
        let mut events = Vec::new();
        let status = install_to_base(
            http_client().unwrap(),
            &format!("http://{addr}"),
            "000123",
            &bytes,
            &info,
            &canceled,
            Duration::from_millis(5),
            |event| events.push(event),
        )
        .await
        .unwrap();
        server.await.unwrap();
        assert_eq!(status.running, "2.0.1");
        assert_eq!(status.slot, "ota_1");
        assert!(events
            .iter()
            .any(|e| e.phase == "uploading" && e.received == 0));
        assert!(events
            .iter()
            .any(|e| e.phase == "uploading" && e.received == info.size));
        assert!(events.iter().any(|e| e.phase == "rebooting"));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn cancels_active_upload_and_sends_cancel_to_device() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let bytes = fixture_image();
        let info = inspect_image(&bytes).unwrap();
        let canceled = Arc::new(AtomicBool::new(false));
        let cancel_trigger = canceled.clone();

        let server = tokio::spawn(async move {
            let mut saw_cancel = false;
            for _ in 0..4 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let (_method, path, body) = read_http_request(&mut socket).await;
                match path.as_str() {
                    "/api/v1/ota/session" => {
                        write_json_response(&mut socket, 200, json!({ "token": "c".repeat(32) }))
                            .await;
                    }
                    "/api/v1/ota/begin" => {
                        write_json_response(&mut socket, 200, json!({ "job": 9 })).await;
                    }
                    "/api/v1/ota/chunk?job=9&offset=0" => {
                        write_json_response(&mut socket, 200, json!({ "received": body.len() }))
                            .await;
                    }
                    "/api/v1/ota/cancel?job=9" => {
                        saw_cancel = true;
                        write_json_response(&mut socket, 200, json!({ "canceled": true })).await;
                    }
                    other => panic!("unexpected path {other}"),
                }
            }
            assert!(saw_cancel);
        });

        let err = install_to_base(
            http_client().unwrap(),
            &format!("http://{addr}"),
            "000123",
            &bytes,
            &info,
            &canceled,
            Duration::from_millis(5),
            move |event| {
                if event.received > 0 {
                    cancel_trigger.store(true, Ordering::Release);
                }
            },
        )
        .await
        .unwrap_err();
        server.await.unwrap();
        assert_eq!(err, "已取消传输");
    }

    #[tokio::test(flavor = "current_thread")]
    #[ignore = "requires an ESP32-C3 with a reachable OTA status endpoint"]
    async fn board_reports_running_application() {
        let host = std::env::var("C3_OTA_TEST_HOST").expect("set C3_OTA_TEST_HOST");
        let status = super::c3_ota_status(host)
            .await
            .expect("read public board status");
        assert!(!status.running.is_empty());
        assert!(matches!(status.slot.as_str(), "ota_0" | "ota_1"));
        println!("C3 OTA {:?}", status);
    }
}
