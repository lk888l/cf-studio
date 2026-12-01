import { useEffect, useRef, useState } from "react";
import { Upload, Wifi } from "lucide-react";
import { LiquidGlass } from "../LiquidGlass";
import { isTauriRuntime } from "../../lib/device";
import { describeStatus, readStatus, uploadFirmware, waitForBoot, type OtaStatus } from "../../lib/c3-ota";
import { bundledFirmware, desktopRequest, localFirmware, type Firmware } from "../../lib/c3-ota-desktop";

export function C3OtaPanel({ onBusy }: { onBusy: (active: boolean) => void }) {
  const [host, setHost] = useState("192.168.4.1"),
    [code, setCode] = useState("");
  const [firmware, setFirmware] = useState<Firmware | null>(null),
    [status, setStatus] = useState<OtaStatus | null>(null);
  const [busy, setBusy] = useState(false),
    [sent, setSent] = useState(0),
    [message, setMessage] = useState(""),
    [error, setError] = useState("");
  const generation = useRef(0),
    working = useRef(false),
    stop = useRef(false),
    mounted = useRef(false);
  const [cancelable, setCancelable] = useState(false);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      ++generation.current;
      stop.current = true;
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
      const result = readStatus(await desktopRequest(host)("status"));
      setStatus(result);
    });
  }
  async function install() {
    if (!firmware) return;
    await run(async () => {
      setSent(0);
      setCancelable(true);
      const request = desktopRequest(host),
        image = firmware,
        current = ++generation.current;
      const active = () => mounted.current && current === generation.current && !stop.current;
      const job = await uploadFirmware(
        request,
        code,
        image.bytes,
        image.info,
        (n) => {
          if (mounted.current) {
            if (n === 0) setCode("");
            setSent(n);
            if (n === image.info.size) setCancelable(false);
          }
        },
        () => !active(),
      );
      setCode("");
      setMessage("固件已传输，正在等待设备重启并确认版本。");
      const final = await waitForBoot(request, image.info.version, job, active, setStatus);
      if (active()) setMessage("升级成功，掌机正在运行 " + final.running + "（" + final.slot + "）");
    });
  }
  return (
    <div className="pet-content">
      <LiquidGlass as="section" variant="panel" className="pet-card c3-ota">
        <h2>
          <Wifi size={20} /> Wi-Fi 固件升级
        </h2>
        <p>在掌机 Settings → Firmware Update 打开升级窗口，电脑连到同一局域网或掌机热点。</p>
        <div className="c3-ota-fields">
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
          <button
            className="pet-button"
            type="button"
            disabled={busy || !isTauriRuntime()}
            onClick={statusNow}
          >
            读取设备状态
          </button>
        </div>
        {status && <p>{describeStatus(status)}</p>}
        <div className="c3-ota-fields">
          <button
            className="pet-button"
            type="button"
            disabled={busy}
            onClick={() => select(bundledFirmware)}
          >
            使用内置固件
          </button>
          <label className="pet-button">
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
        <div className="c3-ota-fields">
          <button
            className="pet-button is-primary"
            type="button"
            disabled={busy || !firmware || code.length !== 6 || !isTauriRuntime()}
            onClick={install}
          >
            <Upload size={15} />
            安装到掌机
          </button>
          {cancelable && (
            <button
              className="pet-button"
              type="button"
              onClick={() => {
                stop.current = true;
                setMessage("正在取消传输");
              }}
            >
              取消
            </button>
          )}
        </div>
        {busy && firmware && <progress max={firmware.info.size} value={sent} aria-label="设备确认写入进度" />}
        {message && <p role="status">{message}</p>}
        {error && <p role="alert">{error}</p>}
        {!isTauriRuntime() && <p>Wi-Fi 传输需要桌面版工作台。</p>}
      </LiquidGlass>
    </div>
  );
}
