import { afterEach, describe, expect, it, vi } from "vitest";
import { firmwareApi, firmwareFormat, firmwareImageRangeError, firmwareProbeConfig, FIRMWARE_TARGETS, FLASH_START, flashRows, hexAddress, parseFlashAddress, resolveFirmwareTarget, sameFlashTarget, networkProbeOption, mergeStickS3Probes, type ChipInfo, type ImageSummary } from "./firmware";
import type { NetworkProbe } from "./sticks3-network";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

afterEach(() => { vi.unstubAllGlobals(); vi.clearAllMocks(); });

function imageSummary(...regions: ImageSummary["regions"]): ImageSummary {
  const programmedSize = regions.reduce((sum, { length }) => sum + length, 0);
  return { regions, programmedSize, fileSize: programmedSize, sha256: "fixture" };
}

describe("固件文件与 Flash 地址", () => {
  it("shows the last byte of a G431 backup and bounds SWD target addresses", () => {
    const size = 128 * 1024;
    const data = new Array<number>(size).fill(0xff);
    data[data.length - 1] = 0x47;
    expect(flashRows(data, 511).at(-1)?.address).toBe("0x0801FFF0");
    expect(flashRows(data, 511).at(-1)?.ascii).toBe("...............G");
    expect(flashRows(data, 512)).toEqual([]);
    expect(parseFlashAddress("0801ffff", size)).toBe(FLASH_START + 128 * 1024 - 1);
    expect(() => parseFlashAddress("08020000", size)).toThrow();
  });
  it("supports downloaded firmware formats without guessing unknown extensions", () => {
    expect(firmwareFormat("WL1-v2.BIN")).toBe("bin");
    expect(firmwareFormat("motor.axf")).toBe("elf");
    expect(firmwareFormat("car.hex")).toBe("hex");
    expect(() => firmwareFormat("firmware.zip")).toThrow();
    expect(() => firmwareFormat("firmware.bin.exe")).toThrow();
  });

  it("accepts both hexadecimal forms and rejects partial parses or out-of-chip addresses", () => {
    expect(parseFlashAddress("0x08000000", 512 * 1024)).toBe(FLASH_START);
    expect(parseFlashAddress("0807ffff", 512 * 1024)).toBe(FLASH_START + 512 * 1024 - 1);
    for (const value of ["08080000", "07ffffff", "0x08000000oops", "-08000000", "", "100000000", "0x20000000"]) {
      expect(() => parseFlashAddress(value, 512 * 1024)).toThrow();
    }
    expect(parseFlashAddress("08040000", 512 * 1024)).toBe(FLASH_START + 256 * 1024);
  });

  it("shows the complete GameBox settings area but rejects it as a firmware start address", () => {
    const target = FIRMWARE_TARGETS.gamebox;
    const data = new Array<number>(target.flashSize).fill(0xff);
    data[data.length - 1] = 0x41;
    const rows = flashRows(data, 255);
    expect(rows).toHaveLength(16);
    expect(rows.at(-1)?.address).toBe("0x0800FFF0");
    expect(rows.at(-1)?.ascii).toBe("...............A");
    expect(flashRows(data, 256)).toEqual([]);
    expect(parseFlashAddress("0800ffff", target.flashSize)).toBe(FLASH_START + 64 * 1024 - 1);
    expect(parseFlashAddress("0800f7ff", target.programSize)).toBe(FLASH_START + 62 * 1024 - 1);
    expect(() => parseFlashAddress("0800f800", target.programSize)).toThrow();
  });

  it("GameBox 允许最后一个应用字节，但拒绝跨入设置区和整片备份回写", () => {
    const target = resolveFirmwareTarget("gamebox", null);
    const address = 0x0800f7ff;
    expect(firmwareImageRangeError(imageSummary({ address, length: 1 }), target)).toBeNull();
    const error = firmwareImageRangeError(imageSummary({ address, length: 2 }), target);
    expect(error).toContain("62 KiB 可写区");
    expect(error).toContain("0x0800F7FF");
    expect(error).not.toContain("实测");
    expect(firmwareImageRangeError(imageSummary({ address: FLASH_START, length: 64 * 1024 }), target)).not.toBeNull();
  });

  it("GameBox 按每个稀疏段的地址复核，而非按文件或写入字节总数", () => {
    const target = resolveFirmwareTarget("gamebox", null);
    const first = { address: FLASH_START, length: 2 };
    const last = { address: 0x0800f7fe, length: 2 };
    const within = imageSummary(first, last);
    expect(firmwareImageRangeError({ ...within, fileSize: 80 * 1024 }, target)).toBeNull();
    const outside = imageSummary(first, { address: 0x0800f800, length: 2 }, last);
    expect(firmwareImageRangeError(outside, target)).not.toBeNull();
  });

  it("WL1 的整片 512 KiB 仍可写", () => {
    const target = resolveFirmwareTarget("wl1", null);
    expect(firmwareImageRangeError(imageSummary({ address: FLASH_START, length: 512 * 1024 }), target)).toBeNull();
    expect(firmwareImageRangeError(imageSummary({ address: 0x0807ffff, length: 2 }), target)).not.toBeNull();
  });

  it("renders the final byte of a full 512 KiB dump and limits each page to 256 bytes", () => {
    const data = new Array<number>(512 * 1024).fill(0xff);
    data[data.length - 1] = 0x41;
    const rows = flashRows(data, 2047);
    expect(rows).toHaveLength(16);
    expect(rows.at(-1)?.address).toBe("0x0807FFF0");
    expect(rows.at(-1)?.hex).toMatch(/FF 41$/);
    expect(rows.at(-1)?.ascii).toBe("...............A");
    expect(flashRows(data, 2048)).toEqual([]);
    expect(hexAddress(FLASH_START)).toBe("0x08000000");
  });

  it("keeps binary zeroes, printable bytes and partial final lines distinguishable", () => {
    const row = flashRows([0, 31, 32, 65, 126, 127, 255], 0)[0];
    expect(row?.hex).toBe("00 1F 20 41 7E 7F FF");
    expect(row?.ascii).toBe(".. A~..");
  });
});

describe("通用 SWD 按实测容量操作", () => {
  const detected: ChipInfo = {
    name: "STM32F1", target: "STM32F103C8Tx", deviceId: 0x410, revisionId: 0x2000,
    flashStart: FLASH_START, flashSize: 64 * 1024, uid: "00112233445566778899AABB",
    speedKhz: 100, probeId: "303a:4004:fixture",
  };

  it("starts without a guessed capacity and uses all 64 KiB after F1 discovery", () => {
    const pending = resolveFirmwareTarget("sticks3", null);
    expect(pending.chip).toBe("auto");
    expect(pending.flashSize).toBeNull();
    expect(pending.programSize).toBeNull();
    const actual = resolveFirmwareTarget("sticks3", detected);
    expect(actual.flashSize).toBe(64 * 1024);
    expect(actual.programSize).toBe(64 * 1024);
    expect(actual.canErase).toBe(true);
    expect(resolveFirmwareTarget("gamebox", detected).programSize).toBe(62 * 1024);
    expect(resolveFirmwareTarget("gamebox", detected).canErase).toBe(false);
    expect(resolveFirmwareTarget("wl1", detected).flashSize).toBe(512 * 1024);
  });

  it("rechecks every file region when discovered capacity changes", () => {
    const target = resolveFirmwareTarget("sticks3", detected);
    const file = imageSummary({ address: 0x0800ffff, length: 1 });
    expect(firmwareImageRangeError(file, target)).toBeNull();
    const beyond = imageSummary(...file.regions, { address: 0x08010000, length: 1 });
    expect(firmwareImageRangeError(beyond, resolveFirmwareTarget("sticks3", null))).toBeNull();
    expect(firmwareImageRangeError(beyond, target)).toContain("实测 64 KiB");
    expect(firmwareImageRangeError(beyond, resolveFirmwareTarget("sticks3", { ...detected, flashSize: 128 * 1024 }))).toBeNull();
    expect(firmwareImageRangeError(imageSummary({ address: 0x20000000, length: 1 }), target)).not.toBeNull();
  });

  it("distinguishes replacement chips behind the same probe and preserves snapshot identity", () => {
    expect(sameFlashTarget(detected, { ...detected, speedKhz: 1000 })).toBe(true);
    expect(sameFlashTarget(detected, { ...detected, uid: "new-board" })).toBe(false);
    expect(sameFlashTarget(detected, { ...detected, flashSize: 131072 })).toBe(false);
    expect(sameFlashTarget(detected, { ...detected, deviceId: 0x468 })).toBe(false);
  });
});

describe("独立单片机烧录器", () => {
  const probe = { id: "0483:3748:fixture", name: "STLink V2", serialNumber: "fixture", accessible: true };
  const detected: ChipInfo = {
    name: "STM32F1", target: "STM32F103C8Tx", deviceId: 0x410, revisionId: 0x2000,
    flashStart: FLASH_START, flashSize: 64 * 1024, uid: "00112233445566778899AABB",
    speedKhz: 1000, probeId: probe.id, protocol: "swd",
  };
  const settings = { product: "programmer" as const, probe, protocol: "swd" as const, speedKhz: 1000, connectUnderReset: true };

  it("实测容量覆盖主 Flash，专用产品的分区规则保持不变", () => {
    expect(resolveFirmwareTarget("programmer", null)).toMatchObject({ chip: "auto", programSize: null, flashSize: null });
    for (const [name, size] of [["STM32F1", 64], ["STM32F411", 512], ["STM32G431", 128]] as const) {
      const flashSize = size * 1024;
      const target = resolveFirmwareTarget("programmer", { ...detected, name, flashSize });
      expect(target).toMatchObject({ chip: "auto", label: name, backupPrefix: name, programSize: flashSize, flashSize, canErase: true });
      expect(firmwareImageRangeError(imageSummary({ address: FLASH_START, length: flashSize }), target)).toBeNull();
      expect(firmwareImageRangeError(imageSummary({ address: FLASH_START + flashSize, length: 1 }), target)).toContain(`实测 ${size} KiB`);
    }
    const backup = imageSummary({ address: FLASH_START, length: 65536 });
    expect(firmwareImageRangeError(backup, resolveFirmwareTarget("gamebox", detected))).toContain("62 KiB");
  });

  it("从后端加载器件列表，保留系列名称并生成合法的备份文件名", async () => {
    vi.stubGlobal("window", { __TAURI_INTERNALS__: {} });
    const family = { name: "STM32F101/102/103", deviceId: 0x410, capacitiesKib: [64, 128] };
    invoke.mockResolvedValueOnce([family]);
    await expect(firmwareApi.targetFamilies()).resolves.toEqual([family]);
    expect(invoke).toHaveBeenCalledWith("firmware_target_families", undefined, undefined);
    expect(resolveFirmwareTarget("programmer", { ...detected, name: family.name })).toMatchObject({
      label: family.name, backupPrefix: "STM32F101-102-103",
    });
  });

  it("只枚举 ST-Link，识别后把同一目标身份交给烧录和擦除命令", async () => {
    vi.stubGlobal("window", { __TAURI_INTERNALS__: {} });
    invoke.mockResolvedValue(undefined);
    await firmwareApi.listProbes("programmer");
    const initial = firmwareProbeConfig({ ...settings, detected: null });
    expect(initial).toEqual({ chip: "auto", probeId: probe.id, stlinkOnly: true, protocol: "swd", speedKhz: 1000, connectUnderReset: true });
    await firmwareApi.identify(initial);
    const config = firmwareProbeConfig({ ...settings, detected });
    expect(config).toEqual({ ...initial, expectedTarget: { uid: detected.uid, flashSize: 65536, deviceId: 0x410 } });
    const image = { format: "bin" as const, chip: config.chip, baseAddress: FLASH_START + 4096, data: [0, 127, 255] };
    await firmwareApi.flash(config, image, "file-digest");
    await firmwareApi.erase(config, "ERASE");
    await firmwareApi.listProbes("sticks3");
    expect(invoke.mock.calls).toEqual([
      ["firmware_list_probes", { stlinkOnly: true }, undefined],
      ["firmware_identify", { config: initial }, undefined],
      ["firmware_flash", { config, image, confirmedSha256: "file-digest" }, undefined],
      ["firmware_erase", { config, confirmation: "ERASE" }, undefined],
      ["firmware_list_probes", { stlinkOnly: null }, undefined],
    ]);
  });

  it("切换探针或协议时丢弃旧确认，专用工作台继续使用各自的参数", () => {
    expect(firmwareProbeConfig({ ...settings, detected: { ...detected, probeId: "other" } }).expectedTarget).toBeUndefined();
    expect(firmwareProbeConfig({ ...settings, detected: { ...detected, protocol: "jtag" } }).expectedTarget).toBeUndefined();
    expect(firmwareProbeConfig({ ...settings, detected, product: "gamebox" })).toEqual({
      chip: "stm32f103c8t6", probeId: probe.id, speedKhz: 1000, connectUnderReset: true,
    });
    const network = { host: "192.168.0.4", port: 4441, serial: "ABCD" };
    expect(firmwareProbeConfig({ ...settings, product: "sticks3", protocol: "jtag", probe: { ...probe, network }, detected: null }))
      .toEqual({ chip: "auto", probeId: probe.id, protocol: "jtag", network, speedKhz: 1000, connectUnderReset: true });
  });
});

describe("浏览器没有真实烧录能力", () => {
  it("refuses all hardware operations instead of displaying simulated success", async () => {
    vi.stubGlobal("window", {});
    await expect(firmwareApi.listProbes("programmer")).rejects.toThrow("桌面应用");
    await expect(firmwareApi.targetFamilies()).rejects.toThrow("桌面应用");
    const config = { probeId: "0483:3748:test", chip: "stm32f411ceu" as const, speedKhz: 1000, connectUnderReset: false };
    await expect(firmwareApi.read(config)).rejects.toThrow("桌面应用");
    await expect(firmwareApi.erase(config, "ERASE")).rejects.toThrow("桌面应用");
    await expect(firmwareApi.flash(config, { format: "bin", data: [1], baseAddress: FLASH_START, chip: config.chip }, "hash")).rejects.toThrow("桌面应用");
    await expect(firmwareApi.installUsbSupport()).rejects.toThrow("桌面应用");
    await expect(firmwareApi.read({ ...config, chip: "stm32f103c8t6" })).rejects.toThrow("桌面应用");
  });
});

describe("游戏机 SWD 请求", () => {
  it("carries the F103 target through inspection, flashing and reading", async () => {
    vi.stubGlobal("window", { __TAURI_INTERNALS__: {} });
    invoke.mockResolvedValue(undefined);
    const chip = FIRMWARE_TARGETS.gamebox.chip;
    const config = { probeId: "0483:3748:gamebox", chip, speedKhz: 1000, connectUnderReset: false };
    const image = { format: "bin" as const, chip, data: [1, 2, 3, 4], baseAddress: FLASH_START };
    await firmwareApi.inspect(image);
    await firmwareApi.flash(config, image, "confirmed-hash");
    invoke.mockResolvedValueOnce({ data: new Array<number>(64 * 1024).fill(0xff) });
    expect((await firmwareApi.read(config)).data).toHaveLength(64 * 1024);
    expect(invoke.mock.calls).toEqual([
      ["firmware_inspect", { image }, undefined],
      ["firmware_flash", { config, image, confirmedSha256: "confirmed-hash" }, undefined],
      ["firmware_read", { config }, undefined],
    ]);
  });
});

describe("USB 设置须单独确认", () => {
  it("only reads support information until the explicit install action", async () => {
    vi.stubGlobal("window", { __TAURI_INTERNALS__: {} });
    invoke.mockResolvedValueOnce({ platform: "linux", canInstall: true });
    await firmwareApi.usbSupport();
    expect(invoke.mock.calls.map(([command]) => command)).toEqual(["firmware_usb_support"]);
    invoke.mockResolvedValueOnce("设置完成");
    await expect(firmwareApi.installUsbSupport()).resolves.toBe("设置完成");
    expect(invoke).toHaveBeenLastCalledWith("firmware_install_usb_support", { confirmed: true, sticks3: null }, undefined);
  });

  it("keeps system authorization cancellation as an error", async () => {
    vi.stubGlobal("window", { __TAURI_INTERNALS__: {} });
    invoke.mockRejectedValueOnce(new Error("已取消系统授权"));
    await expect(firmwareApi.installUsbSupport()).rejects.toThrow("已取消系统授权");
  });
});

describe("USB 与无线共用 Flash 工作区", () => {
  const probe: NetworkProbe = { host: "172.18.7.163", port: 4441, serial: "14C19FD536F4", vendor: "M5StickS3", product: "StickS3 CMSIS-DAP", firmwareVersion: "2.1.2", swd: true, jtag: true, packetSize: 64 };
  it("USB 刷新保留无线设备，地址与序列号一起确定选择身份", () => {
    const usb = { id: "303a:4004:usb", name: "StickS3", serialNumber: "usb", accessible: true };
    const options = mergeStickS3Probes([usb, { ...usb, id: "0483:3748:other" }], [probe]);
    expect(options).toHaveLength(2);
    expect(options[0]).toEqual(usb);
    expect(options[1]).toMatchObject({ id: "tcp:172.18.7.163:4441:14C19FD536F4", protocols: ["swd", "jtag"], network: { host: probe.host, port: probe.port, serial: probe.serial } });
    expect(mergeStickS3Probes([], [probe])[0]).toEqual(options[1]);
    expect(networkProbeOption({ ...probe, swd: false }).protocols).toEqual(["jtag"]);
    expect(networkProbeOption({ ...probe, host: "192.168.4.1" }).id).not.toBe(options[1]?.id);
  });
  it("识别、读写、校验和擦除均携带同一无线端点及所选 JTAG 协议", async () => {
    vi.stubGlobal("window", { __TAURI_INTERNALS__: {} });
    invoke.mockResolvedValue(undefined);
    const option = networkProbeOption(probe);
    const config = { probeId: option.id, network: option.network, protocol: "jtag" as const, chip: "auto" as const, speedKhz: 100, connectUnderReset: false, expectedTarget: { deviceId: 0x410, flashSize: 65536, uid: "same-board" } };
    const image = { chip: "auto" as const, format: "bin" as const, data: [1], baseAddress: FLASH_START };
    await firmwareApi.identify(config); await firmwareApi.read(config); await firmwareApi.verify(config, image);
    await firmwareApi.flash(config, image, "sha"); await firmwareApi.erase(config, "ERASE"); await firmwareApi.reset(config);
    expect(invoke.mock.calls.map(([, args]) => args.config)).toEqual(Array(6).fill(config));
    expect(invoke.mock.calls.map(([command]) => command)).toEqual(["firmware_identify", "firmware_read", "firmware_verify", "firmware_flash", "firmware_erase", "firmware_reset"]);
  });
  it("切换调试协议使之前的芯片确认与 Flash 快照失效", () => {
    const target: ChipInfo = { name: "STM32F1", target: "STM32F103C8Tx", deviceId: 0x410, revisionId: 0, flashStart: FLASH_START, flashSize: 65536, uid: "board", speedKhz: 100, probeId: networkProbeOption(probe).id, protocol: "swd" };
    expect(sameFlashTarget(target, { ...target, protocol: "jtag" })).toBe(false);
    expect(sameFlashTarget(target, { ...target, speedKhz: 250 })).toBe(true);
  });
});
