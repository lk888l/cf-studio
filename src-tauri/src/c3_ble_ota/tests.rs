use super::*;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};

fn example_image() -> Image {
    Image {
        bytes: vec![0xaa; 4096],
        version: "1.4.1".into(),
        digest: std::array::from_fn(|i| i as u8),
    }
}

#[test]
fn shared_wire_vectors() {
    let fixtures: BTreeMap<_, _> = include_str!("../ble_ota_v1.txt")
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| l.split_once(' ').unwrap())
        .collect();
    let expect = |name: &str, frame: &[u8]| {
        let text: String = frame.iter().map(|n| format!("{n:02x}")).collect();
        assert_eq!(text, fixtures[name], "{name}");
    };
    for mtu in [23, 64] {
        let frames = control_frames(Command::Begin, 7, &example_image().metadata(), mtu);
        for (seq, frame) in frames.iter().enumerate() {
            expect(&format!("begin{mtu}_{seq}"), frame);
            assert!(frame.len() <= usize::from(mtu) - 3);
        }
    }
    let job = 0x12345678u32;
    expect("data", &data_frame(job, 1024, &[0xaa, 0xbb, 0xcc]));
    let flush = [job.to_le_bytes(), 1024u32.to_le_bytes()].concat();
    expect("flush", &control_frames(Command::Flush, 8, &flush, 23)[0]);
    expect(
        "finish",
        &control_frames(Command::Finish, 9, &job.to_le_bytes(), 23)[0],
    );
    expect(
        "cancel",
        &control_frames(Command::Cancel, 10, &job.to_le_bytes(), 23)[0],
    );
}

fn receipt(req: u8, state: &str, received: u32) -> OtaStatus {
    OtaStatus {
        job: 42,
        size: 23,
        received,
        state: state.into(),
        req,
        result: "ok".into(),
        version: "1.4.1".into(),
        running: "1.4.0".into(),
        slot: "ota_1".into(),
        error: String::new(),
        busy: state == "receiving",
        https_configured: false,
    }
}

struct Script {
    mtu: u16,
    reads: RefCell<VecDeque<OtaStatus>>,
    writes: RefCell<Vec<Vec<u8>>>,
    lost_cmd: Cell<Option<u8>>,
    lost_read: Cell<Option<u8>>,
}
impl Script {
    fn new(mtu: u16, reads: Vec<OtaStatus>) -> Self {
        Self {
            mtu,
            reads: RefCell::new(reads.into()),
            writes: RefCell::default(),
            lost_cmd: Cell::default(),
            lost_read: Cell::default(),
        }
    }
}
impl Link for Script {
    fn mtu(&self) -> u16 {
        self.mtu
    }
    async fn write(&self, endpoint: Endpoint, packet: &[u8]) -> Result<(), String> {
        assert!(packet.len() <= write_limit(self.mtu));
        self.writes.borrow_mut().push(packet.to_vec());
        if matches!(endpoint, Endpoint::Control) && self.lost_cmd.get() == Some(packet[1]) {
            self.lost_cmd.set(None);
            return Err("ATT response lost".into());
        }
        Ok(())
    }
    async fn status(&self) -> Result<OtaStatus, String> {
        if self
            .lost_read
            .get()
            .is_some_and(|req| self.reads.borrow().front().is_some_and(|s| s.req == req))
        {
            self.lost_read.set(None);
            return Err("ATT read receipt lost".into());
        }
        self.reads
            .borrow_mut()
            .pop_front()
            .ok_or_else(|| "disconnected".into())
    }
}
fn short_image() -> Image {
    let mut image = example_image();
    image.bytes.truncate(23);
    image
}

#[tokio::test]
async fn lost_flush_response_advances_only_after_matching_durable_ack() {
    for mtu in [23, 64] {
        let link = Script::new(
            mtu,
            vec![
                receipt(1, "receiving", 0),
                receipt(1, "receiving", 0),
                receipt(2, "receiving", 23),
                receipt(3, "reboot_pending", 23),
            ],
        );
        link.lost_cmd.set(Some(Command::Flush as u8));
        link.lost_read.set(Some(2));
        let sent = Cell::new(0);
        let job = upload(
            &link,
            receipt(0, "idle", 0),
            &short_image(),
            &AtomicBool::new(false),
            &|p| {
                sent.set(p.received);
                Ok(())
            },
        )
        .await
        .unwrap();
        assert_eq!(job, 42);
        assert_eq!(sent.get(), 23);
        let writes = link.writes.borrow();
        let data: Vec<_> = writes.iter().filter(|p| p[0] == 42).collect();
        assert_eq!(data[0][4..8], 0u32.to_le_bytes());
        assert_eq!(data.iter().map(|p| p.len() - 8).sum::<usize>(), 23);
        if mtu == 23 {
            assert_eq!(data[1][4..8], 12u32.to_le_bytes());
        }
    }
}

#[tokio::test]
async fn wrong_offset_aborts_the_owned_job_without_finishing() {
    let link = Script::new(
        23,
        vec![
            receipt(1, "receiving", 0),
            receipt(2, "receiving", 12),
            receipt(3, "canceled", 12),
        ],
    );
    let err = upload(
        &link,
        receipt(0, "idle", 0),
        &short_image(),
        &AtomicBool::new(false),
        &|_| panic!("no progress"),
    )
    .await
    .unwrap_err();
    assert!(err.contains("偏移"));
    let writes = link.writes.borrow();
    assert_eq!(writes.last().unwrap()[1], Command::Cancel as u8);
    assert!(!writes
        .iter()
        .any(|p| p[0] == 1 && p[1] == Command::Finish as u8));
}

#[tokio::test]
async fn reconnect_restarts_at_zero_and_never_takes_over_an_existing_writer() {
    let link = Script::new(23, vec![]);
    assert!(upload(
        &link,
        receipt(0, "receiving", 12),
        &short_image(),
        &AtomicBool::new(false),
        &|_| Ok(())
    )
    .await
    .is_err());
    assert!(link.writes.borrow().is_empty());
    let restarted = Script::new(
        64,
        vec![
            receipt(1, "receiving", 0),
            receipt(2, "receiving", 23),
            receipt(3, "reboot_pending", 23),
        ],
    );
    upload(
        &restarted,
        receipt(0, "canceled", 12),
        &short_image(),
        &AtomicBool::new(false),
        &|_| Ok(()),
    )
    .await
    .unwrap();
    let frames = restarted.writes.borrow();
    assert_eq!(frames[0][1], Command::Begin as u8);
    assert_eq!(&frames[1][4..8], &[0, 0, 0, 0]);
}

#[test]
fn only_matching_confirmed_image_is_success() {
    let mut s = receipt(0, "confirmed", 23);
    s.running = "1.4.1".into();
    assert!(boot_result(&s, 42, "1.4.1").unwrap());
    assert!(!boot_result(&s, 43, "1.4.1").unwrap());
    assert!(boot_result(&s, 42, "1.4.2").is_err());
    s.state = "rolled_back".into();
    assert!(boot_result(&s, 42, "1.4.1").is_err());
}

#[test]
fn native_ipc_validates_signature_block_and_sha_before_ble() {
    let mut bytes = vec![0u8; 8192];
    bytes[0] = 0xe9;
    bytes[12] = 5;
    bytes[32..36].copy_from_slice(&0xabcd5432u32.to_le_bytes());
    bytes[48..53].copy_from_slice(b"1.4.1");
    bytes[80..96].copy_from_slice(b"espc3_integrated");
    bytes[4096..4098].copy_from_slice(&[0xe7, 2]);
    let encoded = STANDARD.encode(&bytes);
    let sha = hex::encode(Sha256::digest(&bytes));
    assert!(Image::decode(&encoded, "1.4.1".into(), &sha).is_ok());
    assert!(Image::decode(&encoded, "1.4.1".into(), &"0".repeat(64)).is_err());
    bytes[4096] = 0;
    let sha = hex::encode(Sha256::digest(&bytes));
    assert!(Image::decode(&STANDARD.encode(bytes), "1.4.1".into(), &sha).is_err());
    assert!(parse_version("1.04.1").is_none());
}

#[tokio::test]
#[ignore = "requires a local BLE adapter; discovery only"]
async fn discover_c3_boards() {
    let devices = BluetoothState::default().scan_c3().await.unwrap();
    println!("ESP32-C3 OTA scan: {} matching device(s)", devices.len());
    for device in devices {
        println!("{}", device.name);
    }
}

#[test]
fn only_transient_link_errors_can_trigger_rediscovery() {
    use btleplug::Error::*;
    for error in [
        NotConnected,
        NoSuchCharacteristic,
        NotSupported("Service not found for read".into()),
    ] {
        assert!(matches!(
            AccessError::from(error),
            AccessError::Disconnected(_)
        ));
    }
    for error in [
        PermissionDenied,
        DeviceNotFound,
        NoAdapterAvailable,
        NotSupported("ProtocolError".into()),
    ] {
        assert!(!matches!(
            AccessError::from(error),
            AccessError::Disconnected(_)
        ));
    }
}

#[tokio::test]
#[ignore = "read-only board check; requires exact C3_BLE_DEVICE name"]
async fn repeated_native_status_after_reboot() {
    let name = std::env::var("C3_BLE_DEVICE").unwrap();
    let bluetooth = BluetoothState::default();
    let devices = bluetooth.scan_c3().await.unwrap();
    let matching: Vec<_> = devices.iter().filter(|d| d.name == name).collect();
    assert_eq!(matching.len(), 1, "expected one advertising {name}");
    let id = &matching[0].id;
    let initial = read_selected_status(&bluetooth, id).await.unwrap();
    for attempt in 1..=3 {
        let s = read_selected_status(&bluetooth, id).await.unwrap();
        assert_eq!(
            (s.job, &s.running, &s.state, &s.slot),
            (initial.job, &initial.running, &initial.state, &initial.slot)
        );
        println!(
            "read {attempt} id={id} job={} running={} slot={} state={}",
            s.job, s.running, s.slot, s.state
        );
    }
}

#[tokio::test]
#[ignore = "writes selected physical device; requires C3_BLE_DEVICE, C3_BLE_RELEASE and C3_BLE_TRIAL"]
async fn native_c3_ble_upgrade() {
    let name = std::env::var("C3_BLE_DEVICE").expect("set exact C3_BLE_DEVICE name");
    let trial = std::env::var("C3_BLE_TRIAL").unwrap();
    assert!(matches!(
        trial.as_str(),
        "interrupt" | "cancel" | "install" | "rollback"
    ));
    let release = std::path::PathBuf::from(std::env::var_os("C3_BLE_RELEASE").unwrap());
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(release.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["product"], "espc3_integrated");
    assert_eq!(manifest["target"], "esp32c3");
    assert_eq!(
        manifest["test_only"].as_bool().unwrap_or(false),
        trial == "rollback",
        "fault-test release must be used only for rollback"
    );
    let bytes = std::fs::read(release.join("firmware.bin")).unwrap();
    assert_eq!(manifest["size"].as_u64(), Some(bytes.len() as u64));
    let image = Image::decode(
        &STANDARD.encode(bytes),
        manifest["version"].as_str().unwrap().into(),
        manifest["sha256"].as_str().unwrap(),
    )
    .unwrap();
    let bluetooth = BluetoothState::default();
    let candidates: Vec<_> = bluetooth
        .scan_c3()
        .await
        .unwrap()
        .into_iter()
        .filter(|device| device.name == name)
        .collect();
    assert_eq!(
        candidates.len(),
        1,
        "expected exactly one advertising {name}"
    );
    let id = &candidates[0].id;
    let (initial_link, before) = open_selected(&bluetooth, id).await.unwrap();
    let peer = initial_link.peer.clone();
    println!(
        "before={} mtu={} image_bytes={} target={}",
        serde_json::to_string(&before).unwrap(),
        initial_link.mtu(),
        image.bytes.len(),
        image.version
    );
    let start = Instant::now();
    let canceled = AtomicBool::new(false);
    let interrupted = Cell::new(false);
    let checkpoint = Cell::new(0);
    let result = install(initial_link, before.clone(), &image, &canceled, |p| {
        if p.received > 0 && !interrupted.replace(true) {
            if trial == "interrupt" {
                // Tear down the actual OS GATT link during transfer, without sending CANCEL.
                // Finish the disconnect before the synchronous progress callback returns
                // and the uploader can begin its next write.
                let cut_link = peer.clone();
                std::thread::spawn(move || {
                    tauri::async_runtime::block_on(ble_call(IO_TIME, cut_link.disconnect()))
                })
                .join()
                .unwrap()
                .unwrap();
            } else if trial == "cancel" {
                canceled.store(true, Ordering::Release);
            }
        }
        let step = p.received / (64 * 1024);
        if p.phase == "rebooting" || step > checkpoint.get() {
            checkpoint.set(step);
            println!(
                "{} received={} elapsed={:.1}s",
                p.phase,
                p.received,
                start.elapsed().as_secs_f64()
            );
        }
        Ok(())
    })
    .await;
    if trial == "install" {
        let after = result.unwrap();
        assert!(boot_result(&after, after.job, &image.version).unwrap());
        assert_ne!(before.slot, after.slot);
        println!(
            "after={} elapsed={:.1}s",
            serde_json::to_string(&after).unwrap(),
            start.elapsed().as_secs_f64()
        );
    } else {
        let error = result.unwrap_err();
        println!("installation result: {error}");
        assert!(
            interrupted.get(),
            "transfer never reached its first durable block"
        );
        sleep(Duration::from_secs(4)).await;
        let after = read_selected_status(&bluetooth, id).await.unwrap();
        if trial == "rollback" {
            assert_eq!(after.state, "rolled_back");
            assert_eq!(after.version, image.version);
            assert!(error.contains(&format!("作业 {}", after.job)));
        } else {
            assert_eq!(after.state, "canceled");
        }
        assert!(!after.busy);
        assert_ne!(after.job, before.job);
        assert_eq!(after.running, before.running);
        assert_eq!(after.slot, before.slot);
        println!(
            "after={} elapsed={:.1}s",
            serde_json::to_string(&after).unwrap(),
            start.elapsed().as_secs_f64()
        );
    }
}
