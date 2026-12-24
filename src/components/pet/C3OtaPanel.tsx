import { useEffect, useRef, useState } from "react";
import { Bluetooth, Upload, Wifi } from "lucide-react";
import { LiquidGlass } from "../LiquidGlass";
import { isTauriRuntime } from "../../lib/device";
import { describeStatus, newerFirmware, type OtaStatus } from "../../lib/c3-ota";
import {
  bleStatus,
  bundledFirmware,
  cancelBleInstall,
  cancelWifiInstall,
  installBleFirmware,
  installWifiFirmware,
  localFirmware,
  scanBleDevices,
  wifiStatus,
  type BleDevice,
  type Firmware,
} from "../../lib/c3-ota-desktop";

export interface C3OtaStatusSummary {
  label: string;
  online: boolean;
  busy: boolean;
}

export function C3OtaPanel({
  onBusy,
  onStatusChange,
}: {
  onBusy: (active: boolean) => void;
  onStatusChange?: (summary: C3OtaStatusSummary) => void;
}) {
  const [transport, setTransport] = useState<"wifi" | "ble">("wifi");
  const [devices, setDevices] = useState<BleDevice[]>([]), [deviceId, setDeviceId] = useState("");
  const device = devices.find((entry) => entry.id === deviceId);
  const bluetooth = transport === "ble";
  const activeBle = useRef("");
  const activeWifi = useRef(false);
  const [host, setHost] = useState("192.168.4.1"),
    [code, setCode] = useState("");
  const [firmware, setFirmware] = useState<Firmware | null>(null),
    [status, setStatus] = useState<OtaStatus | null>(null);
  const [busy, setBusy] = useState(false),
    [sent, setSent] = useState(0),
    [message, setMessage] = useState(""),
    [error, setError] = useState("");
  const working = useRef(false),
    stop = useRef(false),
    mounted = useRef(false);
  const [cancelable, setCancelable] = useState(false);
  const [installing, setInstalling] = useState(false);
  const newer = !!firmware && !!status && newerFirmware(firmware.info.version, status.running);
  const readyToInstall = bluetooth ? !!device && newer && !status?.busy : code.length === 6;
  useEffect(() => {
    const label = busy
      ? (installing ? "固件写入中 · 暂不可切换" : "操作进行中 · 暂不可切换")
      : status
        ? `${bluetooth ? "蓝牙" : "Wi-Fi"} · v${status.running}`
        : `${bluetooth ? "蓝牙" : "Wi-Fi"} · 未读取设备`;
    onStatusChange?.({ label, online: Boolean(status), busy });
  }, [bluetooth, busy, installing, onStatusChange, status]);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      stop.current = true;
      if (activeBle.current) void cancelBleInstall(activeBle.current).catch(() => {});
      if (activeWifi.current) void cancelWifiInstall().catch(() => {});
    };
  }, []);
  async function run(work: () => Promise<void>) {
    if (working.current) return;
    working.current = true;
    setBusy(true);
    onBusy(true);
    setError("");
    setMessage("");
    stop.current = false;
    try {
      await work();
    } catch (e) {
      if (mounted.current) {
        setMessage("");
        setError(e instanceof Error ? e.message : String(e));
      }
    } finally {
      working.current = false;
      if (mounted.current) {
        setInstalling(false);
        setCancelable(false);
        setBusy(false);
        onBusy(false);
      }
    }
  }
  async function select(load: () => Promise<Firmware>) {
    await run(async () => {
      setFirmware(null);
      const img = await load();
      if (mounted.current) setFirmware(img);
    });
  }
  async function statusNow() {
    await run(async () => {
      setStatus(null);
      const result = bluetooth ? await bleStatus(deviceId) : await wifiStatus(host);
      if (mounted.current) setStatus(result);
    });
  }
  function switchTransport(next: "ble" | "wifi") {
    setTransport(next);
    setStatus(null);
    setMessage("");
    setError("");
  }
  async function scan() {
    await run(async () => {
      setDevices([]);
      setDeviceId("");
      setStatus(null);
      const found = await scanBleDevices();
      if (!mounted.current) return;
      setDevices(found);
      if (!found.length) setMessage("未发现掌机。请打开系统蓝牙，将掌机靠近电脑，并断开其他蓝牙客户端。");
      if (found.length === 1) setDeviceId(found[0]!.id);
    });
  }
  async function cancel() {
    stop.current = true;
    setCancelable(false);
    setMessage("正在取消传输");
    if (activeBle.current) {
      try { await cancelBleInstall(activeBle.current); }
      catch (e) { if (mounted.current && activeBle.current) setError(String(e)); }
    } else if (activeWifi.current) {
      try { await cancelWifiInstall(); }
      catch (e) { if (mounted.current && activeWifi.current) setError(String(e)); }
    }
  }
  async function install() {
    if (!firmware || !readyToInstall) return;
    await run(async () => {
      setInstalling(true);
      setSent(0);
      if (bluetooth) {
        if (!device) return;
        activeBle.current = device.id;
        try {
          const final = await installBleFirmware(device.id, firmware, (p) => {
            if (!mounted.current || stop.current) return;
            setSent(p.received);
            setCancelable(p.phase === "uploading" && p.received < firmware.info.size);
            if (p.phase === "rebooting") setMessage("已提交镜像，等待掌机重启并确认运行版本。");
          }, () => !mounted.current);
          if (mounted.current) {
            setStatus(final);
            setMessage("升级成功，掌机正在运行 " + final.running + "（" + final.slot + "）");
          }
        } catch (e) {
          if (mounted.current) setStatus(null);
          throw e;
        } finally {
          activeBle.current = "";
        }
        return;
      }
      setCancelable(true);
      activeWifi.current = true;
      try {
        const final = await installWifiFirmware(
          host,
          code,
          firmware,
          (p) => {
            if (!mounted.current || stop.current) return;
            if (p.phase === "uploading") {
              if (p.received === 0) setCode("");
              setSent(p.received);
              if (p.received === firmware.info.size) setCancelable(false);
            } else {
              setCode("");
              setSent(p.received);
              setCancelable(false);
              setMessage("固件已传输，正在等待设备重启并确认版本。");
              if (p.status) setStatus(p.status);
            }
          },
          () => !mounted.current || stop.current,
        );
        if (mounted.current && !stop.current) {
          setStatus(final);
          setMessage("升级成功，掌机正在运行 " + final.running + "（" + final.slot + "）");
        }
      } finally {
        activeWifi.current = false;
      }
    });
  }
  return (
    <div className="pet-content">
      <LiquidGlass as="section" variant="panel" className="pet-card c3-ota">
        <h2><Upload size={20} /> 固件升级</h2>
        <fieldset className="c3-ota-fields" aria-label="升级方式">
          <button type="button" className={`pet-button${bluetooth ? " is-primary" : ""}`} aria-pressed={bluetooth} disabled={busy} onClick={() => switchTransport("ble")}><Bluetooth size={15} />蓝牙</button>
          <button type="button" className={`pet-button${bluetooth ? "" : " is-primary"}`} aria-pressed={!bluetooth} disabled={busy} onClick={() => switchTransport("wifi")}><Wifi size={15} />Wi-Fi</button>
        </fieldset>
        <p>{bluetooth ? "首次配对时，在系统蓝牙窗口输入掌机显示的六位码。选择掌机后，读取设备状态以核对版本。" : "在掌机 Settings → Firmware Update 打开升级窗口，电脑连到同一局域网或掌机热点。"}</p>
        <div className="c3-ota-fields">
          {bluetooth ? <>
            <button className="pet-button" type="button" disabled={busy || !isTauriRuntime()} onClick={scan}>搜索附近掌机</button>
            <label>目标掌机
              <select value={deviceId} disabled={busy || !devices.length} onChange={(e) => { setDeviceId(e.target.value); setStatus(null); setMessage(""); setError(""); }}>
                <option value="">请选择掌机</option>
                {devices.map((d) => <option key={d.id} value={d.id}>{d.name} · {d.address}</option>)}
              </select>
            </label>
          </> : <>
          <label>
            掌机 IPv4
            <input
              value={host}
              disabled={busy}
              onChange={(e) => {
                setHost(e.target.value);
                setStatus(null);
              }}
            />
          </label>
          <label>
            六位升级码
            <input
              value={code}
              disabled={busy}
              inputMode="numeric"
              maxLength={6}
              autoComplete="off"
              onChange={(e) => setCode(e.target.value.replace(/\D/g, ""))}
            />
          </label>
          </>}
          <button
            className="pet-button"
            type="button"
            disabled={busy || !isTauriRuntime() || (bluetooth && !deviceId)}
            onClick={statusNow}
          >
            读取设备状态
          </button>
        </div>
        {status && <p>{installing ? `当前运行 ${status.running} · ${status.slot}` : describeStatus(status)}</p>}
        <div className="c3-ota-fields">
          <button
            className="pet-button"
            type="button"
            disabled={busy}
            onClick={() => select(bundledFirmware)}
          >
            使用内置固件
          </button>
          <label className="pet-button c3-ota-file">
            选择本地 .bin
            <input
              aria-label="选择本地签名固件"
              type="file"
              accept=".bin"
              disabled={busy}
              onChange={(e) => {
                const file = e.target.files?.[0];
                e.target.value = "";
                if (file) void select(() => localFirmware(file));
              }}
            />
          </label>
        </div>
        {firmware && (
          <p>
            {firmware.label} · 版本 {firmware.info.version} · {firmware.info.size.toLocaleString()} 字节
          </p>
        )}
        {bluetooth && firmware && status && !newer &&
          <p role="status">请选择高于当前版本 {status.running} 的签名固件。</p>}
        {bluetooth && status?.busy && <p role="status">掌机已有升级作业，请在结束后刷新状态。</p>}
        <div className="c3-ota-fields">
          <button
            className="pet-button is-primary"
            type="button"
            disabled={busy || !firmware || !isTauriRuntime() || !readyToInstall}
            onClick={install}
          >
            <Upload size={15} />
            {bluetooth && firmware && device ? `确认将 ${firmware.info.version} 安装到 ${device.name}` : "安装到掌机"}
          </button>
          {cancelable && (
            <button
              className="pet-button"
              type="button"
              onClick={cancel}
            >
              取消
            </button>
          )}
        </div>
        {installing && firmware && (
          <div className="c3-ota-progress">
            <span>设备已写入 {Math.floor((sent * 100) / firmware.info.size)}% · {sent.toLocaleString()} / {firmware.info.size.toLocaleString()} 字节</span>
            <progress max={firmware.info.size} value={sent} aria-label="设备确认写入进度" />
          </div>
        )}
        {message && <p role="status">{message}</p>}
        {error && <p role="alert">{error}</p>}
        {!isTauriRuntime() && <p>连接掌机并安装固件需要桌面版工作台。</p>}
      </LiquidGlass>
    </div>
  );
}
