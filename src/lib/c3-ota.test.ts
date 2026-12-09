import { beforeEach, describe, expect, it, vi } from "vitest";
import type { WifiOtaProgress_Serialize } from "../bindings";

const { invoke, MockChannel } = vi.hoisted(() => {
  class FakeChannel<T> {
    onmessage: ((message: T) => void) | null = null;
  }
  return { invoke: vi.fn(), MockChannel: FakeChannel };
});
vi.mock("@tauri-apps/api/core", () => ({ invoke, Channel: MockChannel }));

import { describeStatus, maxImageSize, newerFirmware } from "./c3-ota";
import { cancelWifiInstall, installWifiFirmware, localFirmware, wifiStatus } from "./c3-ota-desktop";

beforeEach(() => vi.clearAllMocks());

describe("ESP32-C3 OTA 前端适配层", () => {
  it("使用实际 OTA 槽容量和设备相同的递增版本规则", () => {
    expect(maxImageSize).toBe(0x1f0000);
    expect(newerFirmware("1.10.0", "1.9.99")).toBe(true);
    for (const v of ["1.3.3", "1.2.10", "1.3", "1.03.4", "4294967296.0.0"]) {
      expect(newerFirmware(v, "1.3.3")).toBe(false);
    }
  });

  it("格式化设备状态摘要并在读取前过滤非法本地文件", async () => {
    expect(describeStatus({
      job: 1,
      received: 0,
      size: 20480,
      state: "confirmed",
      error: "",
      version: "2.0.1",
      running: "2.0.1",
      slot: "ota_1",
      busy: false,
      https_configured: false,
    })).toBe("当前版本 2.0.1 · ota_1 · 新版本已确认");

    await expect(localFirmware({ name: "bad.hex", size: 100 } as File)).rejects.toThrow(".bin");
    await expect(localFirmware({ name: "big.bin", size: maxImageSize + 1 } as File)).rejects.toThrow("1,984 KiB");
    expect(invoke).not.toHaveBeenCalled();
  });

  it("将 Wi-Fi 状态读取、安装与取消委托给 Rust 命令", async () => {
    const status = {
      job: 5,
      size: 20480,
      received: 20480,
      state: "confirmed",
      version: "2.0.1",
      running: "2.0.1",
      slot: "ota_1",
      error: "",
      busy: false,
      https_configured: false,
    };
    invoke.mockImplementation(async (name: string, args?: { progress?: InstanceType<typeof MockChannel<WifiOtaProgress_Serialize>> }) => {
      if (name === "c3_ota_status") return status;
      if (name === "c3_ota_install") {
        args?.progress?.onmessage?.({ phase: "uploading", received: 16384 });
        args?.progress?.onmessage?.({ phase: "rebooting", received: 20480, status });
        return status;
      }
      return null;
    });

    await expect(wifiStatus("192.168.4.1")).resolves.toEqual(status);
    expect(invoke).toHaveBeenCalledWith("c3_ota_status", { host: "192.168.4.1" }, undefined);

    const events: WifiOtaProgress_Serialize[] = [];
    const bytes = new Uint8Array(20480).buffer;
    const result = await installWifiFirmware(
      "192.168.4.1",
      "000123",
      { bytes, label: "firmware.bin", info: { version: "2.0.1", size: 20480, sha256: "a".repeat(64) } },
      (e) => events.push(e),
      () => false,
    );
    expect(result).toEqual(status);
    expect(events).toHaveLength(2);
    await cancelWifiInstall();
    expect(invoke).toHaveBeenCalledWith("c3_ota_cancel", undefined, undefined);
  });
});
