import {
  commands,
  type BlePeripheral,
  type BleScanResults,
  type BleStatus,
  type RadioData_Serialize,
  type RadioMemory_Serialize,
  type RadioMutation,
  type StickS3Snapshot_Serialize,
  type WifiNetwork,
  type WifiScanResults,
  type WifiStatus,
} from "../bindings";
import { deviceGateway, isTauriRuntime } from "./device";

export type Radio = "wifi" | "ble";
export type {
  BlePeripheral,
  BleScanResults,
  BleStatus,
  RadioMutation,
  WifiNetwork,
  WifiScanResults,
  WifiStatus,
};
export type RadioMemory = RadioMemory_Serialize;
export type RadioData = RadioData_Serialize;
export type ScanResults<T> = { generation: number; total: number; rows: T[] };
export type S3Snapshot = {
  connected: boolean;
  sessionId?: number | null;
  portName?: string | null;
  capabilities?: { wifi: boolean; ble: boolean; memorySlots: number } | null;
  data?: RadioData;
};

const closed = (): S3Snapshot => ({ connected: false });

export function wifiCredentialError(ssid: string, password: string): string | undefined {
  const bytes = (value: string) => new TextEncoder().encode(value).length;
  if (ssid.includes("\0") || bytes(ssid) < 1 || bytes(ssid) > 32) return "Wi-Fi 名称须为 1–32 个 UTF-8 字节。";
  if (password.includes("\0") || !(password === "" || (bytes(password) >= 8 && bytes(password) <= 63)
    || /^[0-9a-fA-F]{64}$/.test(password))) return "密码须为 8–63 个 UTF-8 字节或 64 位十六进制 PSK；开放网络留空。";
  const envelope = { v: 1, id: 2147483647, op: "wifi.connect", ssid, password, remember: true };
  if (bytes(JSON.stringify(envelope)) > 256) return "转义后的请求超过设备 256 字节上限，请缩短名称或密码。";
  return undefined;
}

export function wifiStateLabel(state?: string): string {
  const labels: Record<string, string> = {
    off: "已关闭",
    ap: "仅热点 / STA 未连接",
    connecting: "正在连接",
    connected: "已取得 IP",
    retry: "等待重试",
    failed: "连接失败",
  };
  return state ? labels[state] ?? `未知状态 (${state})` : "等待连接设备";
}

export function bleStateLabel(status?: BleStatus): string {
  if (!status) return "等待连接设备";
  if (!status.enabled) return "已关闭";
  if (status.switching) return "正在切换目标";
  if (status.connecting) return "正在连接";
  return status.connected ? "外设已连接" : status.error ? `连接错误 (${status.error})` : "未连接外设";
}

export function addressTypeLabel(type: number): string {
  return ["公共地址", "随机地址", "公共身份", "随机身份"][type] ?? "未知地址类型";
}

export class S3Cancelled extends Error {
  constructor() {
    super("S3 会话已结束，操作已取消。");
  }
}

export class StickS3Gateway {
  private state = closed();
  private queue: Promise<unknown> = Promise.resolve();
  private epoch = 0;
  private readonly listeners = new Set<(snapshot: S3Snapshot) => void>();

  get snapshot(): S3Snapshot {
    return structuredClone(this.state);
  }

  subscribe(listener: (snapshot: S3Snapshot) => void): () => void {
    this.listeners.add(listener);
    return () => { this.listeners.delete(listener); };
  }

  private publish(state: S3Snapshot): S3Snapshot {
    this.state = state;
    for (const listener of this.listeners) listener(this.snapshot);
    return this.snapshot;
  }

  private serialize<T>(work: () => Promise<T>): Promise<T> {
    const result = this.queue.then(work);
    this.queue = result.catch(() => undefined);
    return result;
  }

  private async close(all: boolean): Promise<S3Snapshot> {
    if (isTauriRuntime() && (all || this.state.sessionId != null)) {
      await commands.sticks3Disconnect(all ? null : (this.state.sessionId ?? null));
    }
    return this.publish(closed());
  }

  initialize(): Promise<S3Snapshot> {
    ++this.epoch;
    return this.serialize(() => this.close(true));
  }

  listSerialPorts() {
    return deviceGateway.listSerialPorts();
  }

  connect(portName: string): Promise<S3Snapshot> {
    const epoch = ++this.epoch;
    return this.serialize(async () => {
      if (!isTauriRuntime()) throw new Error("真实 USB 连接需要在桌面应用中使用。");
      if (!portName.trim()) throw new Error("请选择 StickS3 的 USB 串口。");
      if (epoch !== this.epoch) throw new S3Cancelled();
      await this.close(false);
      const snapshot = await commands.sticks3Connect(portName);
      if (epoch !== this.epoch) {
        await commands.sticks3Disconnect(snapshot.sessionId);
        throw new S3Cancelled();
      }
      return this.publish(snapshot);
    });
  }

  disconnect(): Promise<S3Snapshot> {
    // Cancel queued writes immediately and wake up any in-flight Rust poll.
    ++this.epoch;
    const expected = this.state.sessionId ?? null;
    if (isTauriRuntime() && expected != null) {
      void commands.sticks3Disconnect(expected).catch(() => undefined);
    }
    return this.serialize(() => this.close(false));
  }

  private withSession<T>(work: (sessionId: number) => Promise<T>): Promise<T> {
    const epoch = this.epoch;
    const sessionId = this.state.sessionId;
    const assertCurrent = (): number => {
      if (epoch !== this.epoch || sessionId == null || sessionId !== this.state.sessionId || !this.state.connected) {
        throw new S3Cancelled();
      }
      return sessionId;
    };
    return this.serialize(async () => {
      const id = assertCurrent();
      try {
        const result = await work(id);
        assertCurrent();
        return result;
      } catch (error) {
        if (epoch === this.epoch) {
          try {
            const backend = await commands.sticks3Snapshot();
            if (epoch === this.epoch) this.publish(backend);
          } catch { /* Keep the session ID so explicit close can still release it. */ }
        }
        if (epoch !== this.epoch) throw new S3Cancelled();
        throw error;
      }
    });
  }

  refresh(): Promise<S3Snapshot> {
    return this.withSession(async (sessionId) => {
      const snapshot: StickS3Snapshot_Serialize = await commands.sticks3Refresh(sessionId);
      return this.publish(snapshot);
    });
  }

  execute(request: RadioMutation): Promise<S3Snapshot> {
    if (request.op === "wifi.connect") {
      const error = wifiCredentialError(request.ssid, request.password);
      if (error) return Promise.reject(new Error(error));
    }
    return this.withSession(async (sessionId) => {
      const snapshot = await commands.sticks3Execute(sessionId, request);
      return this.publish(snapshot);
    });
  }

  scan(radio: "wifi"): Promise<ScanResults<WifiNetwork>>;
  scan(radio: "ble"): Promise<ScanResults<BlePeripheral>>;
  scan(radio: Radio): Promise<ScanResults<WifiNetwork> | ScanResults<BlePeripheral>> {
    return this.withSession<ScanResults<WifiNetwork> | ScanResults<BlePeripheral>>((sessionId) =>
      radio === "wifi" ? commands.sticks3ScanWifi(sessionId) : commands.sticks3ScanBle(sessionId),
    );
  }

  services(): Promise<string[]> {
    return this.withSession((sessionId) => commands.sticks3BleServices(sessionId));
  }
}

export const sticks3Gateway = new StickS3Gateway();
