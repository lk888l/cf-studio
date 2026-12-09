//! ESP32-C3 BLE OTA v1. Each upload owns one bonded GATT link until boot verification.
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use btleplug::api::{
    CharPropFlags, Characteristic, ConnectionParameterPreset, Peripheral as _, WriteType,
};
use btleplug::platform::Peripheral;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use specta::Type;
use tauri::{ipc::Channel, State};
use tokio::time::{sleep, timeout, Instant};

use crate::bluetooth::BluetoothState;
use crate::types::BluetoothDeviceOption;

const MANAGEMENT: u128 = 0x7f510001_1b15_4c63_9e37_7bd1c340c300;
const SERVICE: u128 = 0x7f510010_1b15_4c63_9e37_7bd1c340c300;
const CONTROL: u128 = 0x7f510011_1b15_4c63_9e37_7bd1c340c300;
const DATA: u128 = 0x7f510012_1b15_4c63_9e37_7bd1c340c300;
const STATUS: u128 = 0x7f510013_1b15_4c63_9e37_7bd1c340c300;
const SLOT_SIZE: usize = 0x1f0000;
const BLOCK: usize = 1024;
const IO_TIME: Duration = Duration::from_secs(8);
const PAIR_TIME: Duration = Duration::from_secs(70);
const ACK_TIME: Duration = Duration::from_secs(35);
const BOOT_TIME: Duration = Duration::from_secs(90);
const OLD_FIRMWARE: &str = "此设备没有 BLE OTA v1 服务。请先通过 Wi-Fi 安装支持蓝牙升级的签名固件；旧单分区设备需先通过 USB 迁移。";

pub fn is_advertisement(uuid: u128) -> bool {
    matches!(uuid, MANAGEMENT | SERVICE)
}

#[derive(Default)]
pub struct OtaState {
    active: Mutex<Option<(String, Arc<AtomicBool>)>>,
}

struct Operation<'a> {
    owner: &'a OtaState,
    canceled: Arc<AtomicBool>,
}

impl OtaState {
    fn start(&self, id: &str) -> Result<Operation<'_>, String> {
        let mut active = self.active.lock().map_err(|_| "蓝牙升级会话不可用")?;
        if active.is_some() {
            return Err("已有蓝牙升级或状态读取正在进行".into());
        }
        let canceled = Arc::new(AtomicBool::new(false));
        *active = Some((id.to_owned(), canceled.clone()));
        Ok(Operation {
            owner: self,
            canceled,
        })
    }

    fn cancel(&self, id: &str) -> Result<(), String> {
        let active = self.active.lock().map_err(|_| "蓝牙升级会话不可用")?;
        if let Some((device, flag)) = &*active {
            if device != id {
                return Err("所选设备与当前蓝牙升级会话不一致".into());
            }
            flag.store(true, Ordering::Release);
        }
        Ok(())
    }
}

impl Drop for Operation<'_> {
    fn drop(&mut self) {
        *self.owner.active.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

#[derive(Deserialize, Serialize, Debug, Clone, Type)]
pub struct OtaStatus {
    job: u32,
    received: u32,
    size: u32,
    state: String,
    error: String,
    version: String,
    running: String,
    slot: String,
    busy: bool,
    https_configured: bool,
    req: u8,
    result: String,
}

#[derive(Serialize, Type)]
#[serde(rename = "BleOtaProgress")]
pub struct Progress {
    received: u32,
    phase: &'static str,
}

fn parse_version(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.');
    let mut numbers = [0; 3];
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

struct Image {
    bytes: Vec<u8>,
    version: String,
    digest: [u8; 32],
}

impl Image {
    fn decode(encoded: &str, version: String, expected: &str) -> Result<Self, String> {
        if encoded.len() > SLOT_SIZE.div_ceil(3) * 4
            || expected.len() != 64
            || version.len() >= 32
            || parse_version(&version).is_none()
        {
            return Err("固件大小、版本或摘要无效".into());
        }
        let bytes = STANDARD.decode(encoded).map_err(|_| "固件编码无效")?;
        let field = |start: usize| {
            let data = bytes.get(start..start + 32)?;
            let end = data.iter().position(|&v| v == 0)?;
            std::str::from_utf8(&data[..end]).ok()
        };
        if !(8192..=SLOT_SIZE).contains(&bytes.len())
            || !bytes.len().is_multiple_of(4096)
            || bytes[0] != 0xe9
            || bytes[12..14] != [5, 0]
            || bytes[32..36] != 0xabcd5432u32.to_le_bytes()
            || field(48) != Some(&version)
            || field(80) != Some("espc3_integrated")
            || bytes[bytes.len() - 4096..bytes.len() - 4094] != [0xe7, 2]
        {
            return Err("请选择适用于此掌机的已签名 ESP32-C3 GameBox 镜像".into());
        }
        let hash = Sha256::digest(&bytes);
        if !expected.eq_ignore_ascii_case(&hex::encode(hash)) {
            return Err("固件 SHA-256 与清单不一致".into());
        }
        Ok(Self {
            bytes,
            version,
            digest: hash.into(),
        })
    }

    fn metadata(&self) -> Vec<u8> {
        let mut bytes = (self.bytes.len() as u32).to_le_bytes().to_vec();
        bytes.extend(self.digest);
        bytes.extend(self.version.bytes());
        bytes
    }
}

/// ATT characteristic values are limited to 512 bytes, independent of a larger MTU.
fn write_limit(mtu: u16) -> usize {
    usize::from(mtu.max(23) - 3).min(512)
}

#[derive(Clone, Copy)]
#[repr(u8)]
enum Command {
    Begin = 1,
    Flush,
    Finish,
    Cancel,
}

fn control_frames(cmd: Command, req: u8, payload: &[u8], mtu: u16) -> Vec<Vec<u8>> {
    let chunks = payload.chunks(write_limit(mtu) - 5);
    let total = chunks.len();
    chunks
        .enumerate()
        .map(|(seq, chunk)| {
            let flags = u8::from(seq == 0) | (u8::from(seq + 1 == total) << 1);
            let mut packet = vec![1, cmd as u8, req, flags, seq as u8];
            packet.extend_from_slice(chunk);
            packet
        })
        .collect()
}

fn data_frame(job: u32, offset: u32, bytes: &[u8]) -> Vec<u8> {
    let mut packet = Vec::with_capacity(8 + bytes.len());
    packet.extend(job.to_le_bytes());
    packet.extend(offset.to_le_bytes());
    packet.extend_from_slice(bytes);
    packet
}

#[derive(Clone, Copy)]
enum Endpoint {
    Control,
    Data,
}

trait Link {
    fn mtu(&self) -> u16;
    async fn write(&self, endpoint: Endpoint, data: &[u8]) -> Result<(), String>;
    async fn status(&self) -> Result<OtaStatus, String>;
}

struct Gatt {
    peer: Peripheral,
    control: Characteristic,
    data: Characteristic,
    status: Characteristic,
}

#[derive(Debug)]
enum AccessError {
    Disconnected(String),
    Authentication(String),
    Other(String),
}

impl AccessError {
    fn message(self) -> String {
        match self {
            Self::Disconnected(e) | Self::Authentication(e) | Self::Other(e) => e,
        }
    }
}

impl From<btleplug::Error> for AccessError {
    fn from(error: btleplug::Error) -> Self {
        use btleplug::Error::*;
        let message = format!("蓝牙操作失败：{error}");
        match error {
            NotConnected | NoSuchCharacteristic | UnexpectedCharacteristic => {
                Self::Disconnected(message)
            }
            NotSupported(reason)
                if matches!(
                    reason.as_str(),
                    "Service not found for read" | "Characteristic not found for read"
                ) =>
            {
                Self::Disconnected(message)
            }
            PermissionDenied => Self::Authentication(message),
            _ => Self::Other(message),
        }
    }
}

async fn ble_access<T>(
    duration: Duration,
    f: impl std::future::Future<Output = btleplug::Result<T>>,
) -> Result<T, AccessError> {
    timeout(duration, f)
        .await
        .map_err(|_| AccessError::Other("蓝牙操作超时".to_owned()))?
        .map_err(AccessError::from)
}

async fn ble_call<T>(
    duration: Duration,
    f: impl std::future::Future<Output = btleplug::Result<T>>,
) -> Result<T, String> {
    ble_access(duration, f).await.map_err(AccessError::message)
}

fn characteristic(
    chars: &BTreeSet<Characteristic>,
    uuid: u128,
    property: CharPropFlags,
) -> Result<Characteristic, AccessError> {
    chars
        .iter()
        .find(|c| {
            c.service_uuid.as_u128() == SERVICE
                && c.uuid.as_u128() == uuid
                && c.properties.contains(property)
        })
        .cloned()
        .ok_or_else(|| AccessError::Other(OLD_FIRMWARE.to_owned()))
}

impl Gatt {
    async fn open_paired(peer: &Peripheral) -> Result<(Self, OtaStatus), AccessError> {
        let link = Self::connect(peer, PAIR_TIME).await?;
        let status = link.paired_status().await?;
        Ok((link, status))
    }

    async fn connect(peer: &Peripheral, deadline: Duration) -> Result<Self, AccessError> {
        if !ble_access(deadline, peer.is_connected()).await? {
            ble_access(deadline, peer.connect()).await?;
        }
        ble_access(deadline, peer.discover_services()).await?;
        #[cfg(target_os = "windows")]
        if !peer.services().iter().any(|s| s.uuid.as_u128() == SERVICE) {
            // btleplug 0.13 enumerates WinRT services from the OS cache. A bonded
            // GameBox can acquire this service through a Wi-Fi upgrade between scans.
            refresh_windows_services(peer, deadline).await?;
            ble_access(deadline, peer.discover_services()).await?;
        }
        let chars = peer.characteristics();
        Ok(Self {
            peer: peer.clone(),
            control: characteristic(&chars, CONTROL, CharPropFlags::WRITE)?,
            data: characteristic(&chars, DATA, CharPropFlags::WRITE)?,
            status: characteristic(&chars, STATUS, CharPropFlags::READ)?,
        })
    }

    async fn read(&self, duration: Duration) -> Result<OtaStatus, AccessError> {
        let value = ble_access(duration, self.peer.read(&self.status)).await?;
        if value.len() > 512 {
            return Err(AccessError::Other("蓝牙状态超过协议上限".into()));
        }
        serde_json::from_slice(&value)
            .map_err(|_| AccessError::Other("掌机返回了无效的 BLE OTA v1 状态".into()))
    }

    async fn paired_status(&self) -> Result<OtaStatus, AccessError> {
        // Some platforms return "insufficient authentication" immediately while the OS is
        // still prompting for a passkey. Keep the same connection throughout that prompt.
        let until = Instant::now() + PAIR_TIME;
        loop {
            let remaining = until.saturating_duration_since(Instant::now());
            match self.read(remaining).await {
                Ok(status) => return Ok(status),
                Err(AccessError::Authentication(e)) => {
                    if remaining.is_zero()
                        || Instant::now() >= until
                        || !ble_call(IO_TIME, self.peer.is_connected())
                            .await
                            .unwrap_or(false)
                    {
                        return Err(AccessError::Authentication(format!(
                            "请在系统蓝牙配对窗口输入掌机 OLED 上的六位码，再重试。{e}"
                        )));
                    }
                }
                Err(e) => return Err(e),
            }
            sleep(Duration::from_millis(500)).await;
        }
    }
}

#[cfg(target_os = "windows")]
async fn refresh_windows_services(
    peer: &Peripheral,
    deadline: Duration,
) -> Result<(), AccessError> {
    use windows::Devices::Bluetooth::GenericAttributeProfile::GattCommunicationStatus;
    use windows::Devices::Bluetooth::{BluetoothCacheMode, BluetoothLEDevice};
    let refresh = async {
        let device = BluetoothLEDevice::FromBluetoothAddressAsync(peer.address().into())?.await?;
        let result = device
            .GetGattServicesWithCacheModeAsync(BluetoothCacheMode::Uncached)?
            .await?;
        result.Status()
    };
    let refreshed = timeout(deadline, refresh)
        .await
        .map_err(|_| AccessError::Other("重新发现掌机蓝牙服务超时".into()))?
        .map_err(|e| AccessError::Other(format!("重新发现蓝牙服务失败：{e}")))?;
    match refreshed {
        GattCommunicationStatus::Success => Ok(()),
        GattCommunicationStatus::Unreachable => {
            Err(AccessError::Disconnected("蓝牙连接已断开".into()))
        }
        _ => Err(AccessError::Other(format!(
            "重新发现掌机蓝牙服务失败（{refreshed:?}）"
        ))),
    }
}

#[cfg(target_os = "windows")]
async fn pair_windows(peer: &Peripheral) -> Result<(), String> {
    use windows::Devices::Bluetooth::BluetoothLEDevice;
    use windows::Devices::Enumeration::{DevicePairingProtectionLevel, DevicePairingResultStatus};
    let pair = async {
        let device = BluetoothLEDevice::FromBluetoothAddressAsync(peer.address().into())?.await?;
        let pairing = device.DeviceInformation()?.Pairing()?;
        if pairing.IsPaired()? {
            return Ok(true);
        }
        let result = pairing
            .PairWithProtectionLevelAsync(
                DevicePairingProtectionLevel::EncryptionAndAuthentication,
            )?
            .await?;
        Ok(matches!(
            result.Status()?,
            DevicePairingResultStatus::Paired | DevicePairingResultStatus::AlreadyPaired
        ))
    };
    let paired: windows::core::Result<bool> = timeout(PAIR_TIME, pair)
        .await
        .map_err(|_| "Windows 蓝牙配对超时，请重新连接并输入掌机六位码")?;
    if !paired.map_err(|e| format!("Windows 蓝牙配对失败，请在系统蓝牙设置中配对后重试：{e}"))?
    {
        return Err("掌机尚未与 Windows 安全配对，请输入掌机上的六位码后重试".into());
    }
    Ok(())
}

impl Link for Gatt {
    fn mtu(&self) -> u16 {
        // btleplug 0.13.2 unwraps BlueZ's optional GattCharacteristic1.MTU.
        // Older BlueZ installations can omit it even after discovery.
        #[cfg(target_os = "linux")]
        {
            23
        }
        #[cfg(not(target_os = "linux"))]
        {
            self.peer.mtu()
        }
    }
    async fn write(&self, endpoint: Endpoint, data: &[u8]) -> Result<(), String> {
        let ch = match endpoint {
            Endpoint::Control => &self.control,
            Endpoint::Data => &self.data,
        };
        ble_call(IO_TIME, self.peer.write(ch, data, WriteType::WithResponse)).await
    }
    async fn status(&self) -> Result<OtaStatus, String> {
        self.read(IO_TIME).await.map_err(AccessError::message)
    }
}

enum ReplyError {
    Rejected(String),
    Uncertain(String),
}
impl ReplyError {
    fn message(self) -> String {
        match self {
            Self::Rejected(e) | Self::Uncertain(e) => e,
        }
    }
}

struct Session<'a, L> {
    link: &'a L,
    req: u8,
}

impl<L: Link> Session<'_, L> {
    async fn command(&mut self, cmd: Command, payload: &[u8]) -> Result<OtaStatus, ReplyError> {
        self.req = self.req % 255 + 1;
        let frames = control_frames(cmd, self.req, payload, self.link.mtu());
        for (i, frame) in frames.iter().enumerate() {
            if let Err(e) = self.link.write(Endpoint::Control, frame).await {
                if i + 1 != frames.len() {
                    return Err(ReplyError::Uncertain(e));
                }
                // The device may already be processing the final fragment after an ATT
                // response loss. Query the application receipt before taking any action.
                break;
            }
        }
        let until = Instant::now() + ACK_TIME;
        let mut read_failures = 0;
        loop {
            let s = match self.link.status().await {
                Ok(s) => s,
                Err(e) => {
                    read_failures += 1;
                    if read_failures >= 2 || Instant::now() >= until {
                        return Err(ReplyError::Uncertain(e));
                    }
                    sleep(Duration::from_millis(60)).await;
                    continue;
                }
            };
            if s.req == self.req {
                return if s.result == "ok" {
                    Ok(s)
                } else {
                    Err(ReplyError::Rejected(format!(
                        "掌机拒绝升级请求：{} {}",
                        s.result, s.error
                    )))
                };
            }
            if Instant::now() >= until {
                return Err(ReplyError::Uncertain("等待设备写入确认超时".into()));
            }
            sleep(Duration::from_millis(30)).await;
        }
    }

    async fn blocks(
        &mut self,
        job: u32,
        image: &Image,
        canceled: &AtomicBool,
        progress: &impl Fn(Progress) -> Result<(), String>,
    ) -> Result<(), String> {
        for (index, block) in image.bytes.chunks(BLOCK).enumerate() {
            let start = (index * BLOCK) as u32;
            let mut offset = start;
            for bytes in block.chunks(write_limit(self.link.mtu()) - 8) {
                check_active(canceled)?;
                let result = self
                    .link
                    .write(Endpoint::Data, &data_frame(job, offset, bytes))
                    .await;
                offset += bytes.len() as u32;
                if let Err(e) = result {
                    if offset != start + block.len() as u32 {
                        return Err(e);
                    }
                    // Only a FLUSH for this exact block can settle a lost final DATA
                    // receipt. The committed offset below detects any missing bytes.
                }
            }
            let mut payload = job.to_le_bytes().to_vec();
            payload.extend(start.to_le_bytes());
            let ack = self
                .command(Command::Flush, &payload)
                .await
                .map_err(ReplyError::message)?;
            if ack.job != job || ack.state != "receiving" || ack.received != offset {
                return Err("掌机确认的作业或写入偏移与本次传输不一致".into());
            }
            progress(Progress {
                received: offset,
                phase: "uploading",
            })?;
        }
        check_active(canceled)
    }
}

fn check_active(canceled: &AtomicBool) -> Result<(), String> {
    if canceled.load(Ordering::Acquire) {
        Err("已取消传输".into())
    } else {
        Ok(())
    }
}

async fn upload(
    link: &impl Link,
    current: OtaStatus,
    image: &Image,
    canceled: &AtomicBool,
    progress: &impl Fn(Progress) -> Result<(), String>,
) -> Result<u32, String> {
    check_active(canceled)?;
    if current.busy {
        return Err("掌机已有升级作业，请稍后再试".into());
    }
    let running = parse_version(&current.running).ok_or("掌机运行版本无效")?;
    if parse_version(&image.version).is_none_or(|v| v <= running) {
        return Err("目标版本必须高于掌机当前运行版本".into());
    }
    let mut session = Session {
        link,
        req: current.req,
    };
    let begun = session
        .command(Command::Begin, &image.metadata())
        .await
        .map_err(ReplyError::message)?;
    let job = begun.job;
    if job == 0
        || begun.state != "receiving"
        || begun.received != 0
        || begun.version != image.version
        || begun.size as usize != image.bytes.len()
    {
        return Err("掌机没有确认新作业从偏移零开始".into());
    }
    let result = session.blocks(job, image, canceled, progress).await;
    if let Err(e) = result {
        // Disconnect below also releases the device job when the link has already gone.
        let _ = timeout(
            IO_TIME,
            session.command(Command::Cancel, &job.to_le_bytes()),
        )
        .await;
        return Err(e);
    }
    match session.command(Command::Finish, &job.to_le_bytes()).await {
        Ok(s) if s.job != job => return Err("提交回执属于另一个作业".into()),
        Err(ReplyError::Rejected(e)) => return Err(e),
        _ => {} // A reboot can win the race against the final ATT read.
    }
    Ok(job)
}

fn boot_result(s: &OtaStatus, job: u32, version: &str) -> Result<bool, String> {
    if s.job != job {
        return Ok(false);
    }
    match s.state.as_str() {
        "confirmed" if s.running == version && s.version == version => Ok(true),
        "confirmed" => Err("掌机确认的运行版本与所选镜像不符".into()),
        "failed" | "rolled_back" | "canceled" => Err(format!(
            "掌机升级未成功（作业 {job}），状态 {} {}，当前运行 {}（{}）",
            s.state, s.error, s.running, s.slot
        )),
        _ => Ok(false),
    }
}

async fn wait_boot(peer: &Peripheral, job: u32, version: &str) -> Result<OtaStatus, String> {
    // Reuse this exact OS peripheral identity even in rooms with identical product names.
    timeout(BOOT_TIME, async {
        loop {
            sleep(Duration::from_secs(1)).await;
            let result = async { Gatt::connect(peer, IO_TIME).await?.read(IO_TIME).await }.await;
            match result {
                Ok(s) if boot_result(&s, job, version)? => return Ok(s),
                Ok(_) => (),
                Err(_) => {
                    let _ = ble_call(IO_TIME, peer.disconnect()).await;
                }
            }
        }
    })
    .await
    .map_err(|_| "新版本尚未确认，请重连原掌机读取升级结果".to_owned())?
}

#[tauri::command]
pub async fn c3_ble_scan(
    bluetooth: State<'_, BluetoothState>,
) -> Result<Vec<BluetoothDeviceOption>, String> {
    bluetooth.scan_c3().await
}

/// Retry only the connection, discovery and initial read. No OTA command has been sent.
async fn open_selected(bluetooth: &BluetoothState, id: &str) -> Result<(Gatt, OtaStatus), String> {
    let mut peer = bluetooth.c3_peripheral(id)?;
    let identity = peer.id();
    #[cfg(target_os = "windows")]
    pair_windows(&peer).await?;
    let mut refreshed = false;
    loop {
        let error = match Gatt::open_paired(&peer).await {
            Ok(link) => return Ok(link),
            Err(e) => e,
        };
        let _ = ble_call(IO_TIME, peer.disconnect()).await;
        if refreshed || !matches!(error, AccessError::Disconnected(_)) {
            return Err(error.message());
        }
        refreshed = true;
        bluetooth.scan_c3().await?;
        peer = bluetooth.c3_peripheral(id)?;
        if peer.id() != identity {
            return Err("重新发现的设备与原掌机不一致".into());
        }
    }
}

async fn read_selected_status(bluetooth: &BluetoothState, id: &str) -> Result<OtaStatus, String> {
    let (link, status) = open_selected(bluetooth, id).await?;
    let _ = ble_call(IO_TIME, link.peer.disconnect()).await;
    Ok(status)
}

#[tauri::command]
pub async fn c3_ble_status(
    id: String,
    bluetooth: State<'_, BluetoothState>,
    state: State<'_, OtaState>,
) -> Result<OtaStatus, String> {
    let _operation = state.start(&id)?;
    read_selected_status(&bluetooth, &id).await
}

#[tauri::command]
pub async fn c3_ble_install(
    id: String,
    image_base64: String,
    version: String,
    sha256: String,
    progress: Channel<Progress>,
    bluetooth: State<'_, BluetoothState>,
    state: State<'_, OtaState>,
) -> Result<OtaStatus, String> {
    let operation = state.start(&id)?;
    let image = Image::decode(&image_base64, version, &sha256)?;
    drop(image_base64);
    let (link, initial) = open_selected(&bluetooth, &id).await?;
    install(link, initial, &image, &operation.canceled, |p| {
        progress
            .send(p)
            .map_err(|_| "升级窗口已关闭，已停止传输".to_owned())
    })
    .await
}

async fn install(
    link: Gatt,
    initial: OtaStatus,
    image: &Image,
    canceled: &AtomicBool,
    report: impl Fn(Progress) -> Result<(), String>,
) -> Result<OtaStatus, String> {
    let peer = &link.peer;
    let result = async {
        // The OS owns link timing. A platform that declines the throughput hint can
        // still transfer with the negotiated interval and MTU.
        let _ = ble_call(
            IO_TIME,
            peer.request_connection_parameters(ConnectionParameterPreset::ThroughputOptimized),
        )
        .await;
        report(Progress {
            received: 0,
            phase: "uploading",
        })?;
        let job = upload(&link, initial, image, canceled, &report).await?;
        let _ = report(Progress {
            received: image.bytes.len() as u32,
            phase: "rebooting",
        });
        wait_boot(peer, job, &image.version).await
    }
    .await;
    let _ = ble_call(IO_TIME, peer.disconnect()).await;
    result
}

#[tauri::command]
pub fn c3_ble_cancel(id: String, state: State<'_, OtaState>) -> Result<(), String> {
    state.cancel(&id)
}

#[cfg(test)]
mod tests;
