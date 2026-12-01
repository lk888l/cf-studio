use std::{net::Ipv4Addr, sync::OnceLock, time::Duration};

use reqwest::{redirect::Policy, Client};
use serde_json::Value;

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

#[tauri::command]
pub async fn c3_ota_request(
    host: String,
    path: String,
    token: Option<String>,
    json: Option<Value>,
    bytes: Option<Vec<u8>>,
) -> Result<Value, String> {
    let addr: Ipv4Addr = host.parse().map_err(|_| "掌机 IPv4 地址无效")?;
    if addr.octets()[0] == 0
        || addr.is_loopback()
        || addr.octets()[0] >= 224
        || !allowed_operation(&path)
    {
        return Err("升级请求地址无效".into());
    }
    if token
        .as_ref()
        .is_some_and(|v| v.len() != 32 || !v.bytes().all(|b| b.is_ascii_hexdigit()))
        || bytes
            .as_ref()
            .is_some_and(|b| b.is_empty() || b.len() > 32768)
    {
        return Err("升级请求参数无效".into());
    }
    let url = format!("http://{addr}/api/v1/ota/{path}");
    static CLIENT: OnceLock<Result<Client, String>> = OnceLock::new();
    let client = CLIENT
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
        .map_err(Clone::clone)?;
    let mut request = if path == "status" {
        client.get(url)
    } else {
        client.post(url)
    };
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    if let Some(value) = json {
        let text = serde_json::to_vec(&value).map_err(|_| "升级请求参数无效")?;
        if text.len() > 512 {
            return Err("升级请求参数过长".into());
        }
        request = request
            .header("Content-Type", "application/json")
            .body(text);
    } else if let Some(data) = bytes {
        request = request
            .header("Content-Type", "application/octet-stream")
            .body(data);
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
#[cfg(test)]
mod tests {
    use super::allowed_operation;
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

    #[tokio::test(flavor = "current_thread")]
    #[ignore = "requires an ESP32-C3 with a reachable OTA status endpoint"]
    async fn board_reports_running_application() {
        let host = std::env::var("C3_OTA_TEST_HOST").expect("set C3_OTA_TEST_HOST");
        let status = super::c3_ota_request(host, "status".into(), None, None, None)
            .await
            .expect("read public board status");
        assert!(status["running"].as_str().is_some_and(|v| !v.is_empty()));
        assert!(matches!(status["slot"].as_str(), Some("ota_0" | "ota_1")));
        println!("C3 OTA {}", status);
    }
}
