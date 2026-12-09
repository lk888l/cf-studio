import { beforeEach, describe, expect, it, vi } from "vitest";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { GAMEBOX_APPLICATION_BYTES, inspectGameBoxFirmware } from "./gamebox-firmware";

beforeEach(() => {
  vi.clearAllMocks();
});

describe("GameBox 固件本地检查", () => {
  it("非 bin 或超过 16 MiB 的文件在读取前直接拒绝", async () => {
    const readSpy = vi.fn();
    await expect(
      inspectGameBoxFirmware({ name: "firmware.hex", size: 10, arrayBuffer: readSpy } as unknown as File),
    ).rejects.toThrow(".bin");
    await expect(
      inspectGameBoxFirmware({ name: "firmware.bin", size: 16 * 1024 * 1024 + 1, arrayBuffer: readSpy } as unknown as File),
    ).rejects.toThrow("16 MiB");
    expect(readSpy).not.toHaveBeenCalled();
    expect(invoke).not.toHaveBeenCalled();
  });

  it("将原始 .bin 字节委托给 Rust 检查命令并返回报告", async () => {
    const report = {
      name: "game.bin",
      size: GAMEBOX_APPLICATION_BYTES,
      crc32: "CBF43926",
      initialStackPointer: 0x2000_5000,
      resetVector: 0x0800_0009,
      vectorValid: true,
      fitsInternalFlash: true,
      issues: [],
    };
    invoke.mockResolvedValueOnce(report);
    const bytes = new Uint8Array([0x00, 0x50, 0x00, 0x20, 0x09, 0x00, 0x00, 0x08]);
    const file = { name: "game.bin", size: bytes.byteLength, arrayBuffer: async () => bytes.buffer } as unknown as File;

    await expect(inspectGameBoxFirmware(file)).resolves.toEqual(report);
    expect(invoke).toHaveBeenCalledWith(
      "gamebox_inspect_firmware",
      { name: "game.bin", data: Array.from(bytes) },
      undefined,
    );
  });
});
