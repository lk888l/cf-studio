import { beforeEach, describe, expect, it, vi } from "vitest";
import type { S3Snapshot } from "./sticks3";

const { invoke, runtime } = vi.hoisted(() => ({ invoke: vi.fn(), runtime: vi.fn(() => true) }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("./device", () => ({ isTauriRuntime: runtime, deviceGateway: { listSerialPorts: vi.fn(async () => []) } }));

import { S3Cancelled, StickS3Gateway, wifiCredentialError } from "./sticks3";

const session: S3Snapshot = {
  connected: true,
  sessionId: 7,
  portName: "COM7",
  capabilities: { wifi: true, ble: true, memorySlots: 4 },
};

const withData: S3Snapshot = {
  ...session,
  data: {
    ap: "M5StickS3-test",
    apIp: "192.168.4.1",
    bleServer: "advertising",
    bleSecure: false,
    uptime: 123,
    wifi: {
      enabled: true, scanning: false, state: "connecting", ssid: "Home", ip: "",
      rssi: -40, reason: 0, rememberPending: true, memoryError: 0,
    },
    wifiSaved: [],
    bleSaved: [],
    updatedAt: 1000,
  },
};

beforeEach(() => {
  vi.clearAllMocks();
  runtime.mockReturnValue(true);
  invoke.mockImplementation(async (name: string) => {
    if (name === "sticks3_connect") return { ...session };
    if (name === "sticks3_refresh" || name === "sticks3_execute") return structuredClone(withData);
    if (name === "sticks3_scan_wifi") return { generation: 3, total: 1, rows: [{ ssid: "Home", bssid: "AA:BB:CC:DD:EE:00", rssi: -40, channel: 6, auth: 3 }] };
    if (name === "sticks3_scan_ble") return { generation: 1, total: 1, rows: [{ name: "Beacon", address: "CA:11:22:33:44:55", addressType: 1, rssi: -70, connectable: false }] };
    if (name === "sticks3_ble_services") return ["180A", "180F"];
    return { connected: false };
  });
});

describe("StickS3 协议边界与网关委托", () => {
  it("按 UTF-8 与转义后的 JSON 字节校验凭据", () => {
    expect(wifiCredentialError("我的网络", "hello世界12")).toBeUndefined();
    expect(wifiCredentialError("Open", "")).toBeUndefined();
    expect(wifiCredentialError("PSK", "a".repeat(64))).toBeUndefined();
    expect(wifiCredentialError("x", "z".repeat(64))).toBeDefined();
    expect(wifiCredentialError("网".repeat(11), "password")).toBeDefined();
    expect(wifiCredentialError("Open\0", "")).toBeDefined();
    expect(wifiCredentialError("Home", "\x01".repeat(63))).toContain("256");
  });

  it("浏览器不伪造真实连接", async () => {
    runtime.mockReturnValue(false);
    const gateway = new StickS3Gateway();
    await gateway.initialize();
    await expect(gateway.connect("COM7")).rejects.toThrow("桌面应用");
    expect(invoke).not.toHaveBeenCalled();
  });

  it("refresh / execute / scan / services 委托给类型化 Rust 命令", async () => {
    const gateway = new StickS3Gateway();
    await gateway.connect("COM7");
    const executed = await gateway.execute({ op: "wifi.connect", ssid: "Home", password: "password", remember: true });
    expect(executed.data?.wifi?.state).toBe("connecting");
    expect(invoke).toHaveBeenLastCalledWith("sticks3_execute", {
      expectedSessionId: 7,
      request: { op: "wifi.connect", ssid: "Home", password: "password", remember: true },
    }, undefined);

    const wifiScan = await gateway.scan("wifi");
    expect(wifiScan.rows[0]?.ssid).toBe("Home");
    const bleScan = await gateway.scan("ble");
    expect(bleScan.rows[0]).toMatchObject({ addressType: 1, connectable: false });
    expect(await gateway.services()).toEqual(["180A", "180F"]);
  });

  it("命令失败时同步后端快照（串口断连后清除旧数据）", async () => {
    const gateway = new StickS3Gateway();
    await gateway.connect("COM7");
    await gateway.refresh();
    invoke.mockImplementation(async (name: string) => {
      if (name === "sticks3_execute") throw new Error("响应超时，结果未知");
      return { connected: false };
    });
    await expect(gateway.execute({ op: "ble.disconnect" })).rejects.toThrow("结果未知");
    expect(gateway.snapshot).toEqual({ connected: false });
  });

  it("断开立即取消排队的写操作并释放会话", async () => {
    const gateway = new StickS3Gateway();
    await gateway.connect("COM7");
    const pending = gateway.execute({ op: "wifi.disconnect" });
    const rejected = expect(pending).rejects.toBeInstanceOf(S3Cancelled);
    await gateway.disconnect();
    await rejected;
    expect(invoke.mock.calls.some(([name]) => name === "sticks3_execute")).toBe(false);
    expect(invoke).toHaveBeenCalledWith("sticks3_disconnect", { expectedSessionId: 7 }, undefined);
  });

  it("用户取消握手时释放迟到的新会话", async () => {
    let complete: (snapshot: S3Snapshot) => void = () => { throw new Error("未开始握手"); };
    invoke.mockImplementation((name: string) => name === "sticks3_connect"
      ? new Promise<S3Snapshot>((resolve) => { complete = resolve; }) : Promise.resolve({ connected: false }));
    const gateway = new StickS3Gateway();
    const connecting = gateway.connect("COM7");
    const rejected = expect(connecting).rejects.toBeInstanceOf(S3Cancelled);
    await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("sticks3_connect", { portName: "COM7" }, undefined));
    const disconnecting = gateway.disconnect();
    complete(session);
    await rejected;
    await disconnecting;
    expect(invoke).toHaveBeenCalledWith("sticks3_disconnect", { expectedSessionId: 7 }, undefined);
    expect(gateway.snapshot.connected).toBe(false);
  });

  it("断开失败仍保留会话，允许再次释放", async () => {
    const gateway = new StickS3Gateway();
    await gateway.connect("COM7");
    invoke.mockRejectedValueOnce(new Error("close failed"));
    invoke.mockRejectedValueOnce(new Error("close failed"));
    await expect(gateway.disconnect()).rejects.toThrow("close failed");
    expect(gateway.snapshot.connected).toBe(true);
    await gateway.disconnect();
    expect(gateway.snapshot.connected).toBe(false);
  });
});
