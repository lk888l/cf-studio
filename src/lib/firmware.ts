import {
  type ChipInfo as GeneratedChipInfo,
  commands,
  type FirmwareFamily,
  type FirmwareReport_Serialize,
  type FirmwareStatus_Serialize,
  type ImageFormat,
  type ImageRequest,
  type ImageSummary,
  type ProbeConfig_Deserialize,
  type ProbeOption_Serialize,
  type TargetSelection,
  type UsbSupport,
} from "../bindings";
import { isTauriRuntime } from "./device";
import { GAMEBOX_APPLICATION_BYTES } from "./gamebox-firmware";
import type { DapProtocol, NetworkDevice, NetworkProbe } from "./sticks3-network";

export const FLASH_START = 0x08000000;
export const MAX_FIRMWARE_SIZE = 16 * 1024 * 1024;
export const FLASH_PAGE_SIZE = 256;
export type FirmwareChip = TargetSelection;
export type FirmwareProduct = "wl1" | "gamebox" | "sticks3" | "programmer";
export type FirmwareFormat = ImageFormat;

const automaticStm32 = {
  chip: "auto", label: "自动识别 STM32", flashSize: null, programSize: null, canErase: true, backupPrefix: "SWD",
} as const;

export const FIRMWARE_TARGETS = {
  wl1: { chip: "stm32f411ceu", label: "STM32F411CEU", flashSize: 512 * 1024, programSize: 512 * 1024, canErase: true, backupPrefix: "WL1" },
  gamebox: { chip: "stm32f103c8t6", label: "STM32F103C8T6", flashSize: 64 * 1024, programSize: GAMEBOX_APPLICATION_BYTES, canErase: false, backupPrefix: "GameBox" },
  sticks3: automaticStm32,
  programmer: automaticStm32,
} as const satisfies Record<FirmwareProduct, FirmwareTarget>;

export interface FirmwareTarget {
  chip: FirmwareChip;
  label: string;
  flashSize: number | null;
  programSize: number | null;
  canErase: boolean;
  backupPrefix: string;
}

export function resolveFirmwareTarget(product: FirmwareProduct, detected: ChipInfo | null): FirmwareTarget {
  const profile = FIRMWARE_TARGETS[product];
  if (profile.chip !== "auto" || !detected) return profile;
  return { ...profile, label: detected.name, flashSize: detected.flashSize, programSize: detected.flashSize, backupPrefix: detected.name.replaceAll("/", "-") };
}

export interface ProbeOption extends ProbeOption_Serialize {
  network?: NetworkDevice;
  protocols?: DapProtocol[];
}

export function networkProbeOption(probe: NetworkProbe): ProbeOption {
  return { id: `tcp:${probe.host}:${probe.port}:${probe.serial}`, name: `Wi-Fi · ${probe.host}:${probe.port}`,
    serialNumber: probe.serial, accessible: true, network: { host: probe.host, port: probe.port, serial: probe.serial },
    protocols: [...(probe.swd ? ["swd" as const] : []), ...(probe.jtag ? ["jtag" as const] : [])] };
}

export function mergeStickS3Probes(usb: ProbeOption[], network: readonly NetworkProbe[]): ProbeOption[] {
  return [...usb.filter((probe) => probe.id.toLowerCase().startsWith("303a:4004:")), ...network.map(networkProbeOption)];
}

export type ProbeConfig = ProbeConfig_Deserialize;
export type FirmwareImage = ImageRequest;
export type { FirmwareFamily, ImageSummary, UsbSupport };
export type FirmwareStatus = FirmwareStatus_Serialize;
export type ChipInfo = Omit<GeneratedChipInfo, "protocol"> & { protocol?: DapProtocol };
export type FirmwareReport = Omit<FirmwareReport_Serialize, "chip"> & { chip: ChipInfo };

export function matchesFirmwareTarget(product: FirmwareProduct, probeId: string, protocol: DapProtocol, info: ChipInfo): boolean {
  const profile = FIRMWARE_TARGETS[product];
  return info.probeId === probeId && (info.protocol ?? "swd") === protocol
    && (profile.chip === "auto" || info.name === profile.label);
}

export function firmwareProbeConfig({ product, probe, protocol, speedKhz, connectUnderReset, detected }: {
  product: FirmwareProduct;
  probe: ProbeOption;
  protocol: DapProtocol;
  speedKhz: number;
  connectUnderReset: boolean;
  detected: ChipInfo | null;
}): ProbeConfig {
  const chip = FIRMWARE_TARGETS[product].chip;
  const config: ProbeConfig = { probeId: probe.id, chip, speedKhz, connectUnderReset };
  if (product === "programmer") {
    config.stlinkOnly = true;
    config.protocol = "swd";
  } else if (product === "sticks3") {
    config.protocol = protocol;
    if (probe.network) config.network = probe.network;
  }
  if (chip === "auto" && detected && matchesFirmwareTarget(product, probe.id, config.protocol ?? "swd", detected)) {
    config.expectedTarget = { deviceId: detected.deviceId, flashSize: detected.flashSize, uid: detected.uid };
  }
  return config;
}

export function sameFlashTarget(a: ChipInfo, b: ChipInfo): boolean {
  return a.probeId === b.probeId && (a.protocol ?? "swd") === (b.protocol ?? "swd") && a.deviceId === b.deviceId && a.flashSize === b.flashSize && a.uid === b.uid;
}

export function firmwareImageRangeError(summary: ImageSummary, { chip, programSize }: FirmwareTarget): string | null {
  if (programSize === null) return null;
  const endExclusive = FLASH_START + programSize;
  if (summary.regions.some(({ address, length }) => address < FLASH_START || !Number.isSafeInteger(address + length) || address + length > endExclusive)) {
    const capacity = `${programSize / 1024} KiB`;
    const area = chip === "auto" ? `实测 ${capacity} Flash` : `目标的 ${capacity} 可写区`;
    return `文件写入范围超出${area}（结束地址 ${hexAddress(endExclusive - 1)}）。请选择适合此容量的固件。`;
  }
  return null;
}

function requireDesktop(): void {
  if (!isTauriRuntime()) throw new Error("调试烧录器需要桌面应用；浏览器预览不能访问真实设备或烧录固件。");
}

async function desktop<T>(run: () => Promise<T>): Promise<T> {
  requireDesktop();
  return run();
}

export const firmwareApi = {
  status: () => desktop(() => commands.firmwareStatus()),
  listProbes: (product: FirmwareProduct) => desktop<ProbeOption[]>(() => commands.firmwareListProbes(product === "programmer" ? true : null)),
  targetFamilies: () => desktop(() => commands.firmwareTargetFamilies()),
  inspect: (image: FirmwareImage) => desktop(() => commands.firmwareInspect(image)),
  read: (config: ProbeConfig) => desktop(() => commands.firmwareRead(config)),
  identify: (config: ProbeConfig) => desktop(() => commands.firmwareIdentify(config)),
  reset: (config: ProbeConfig) => desktop(() => commands.firmwareReset(config)),
  verify: (config: ProbeConfig, image: FirmwareImage) => desktop(() => commands.firmwareVerify(config, image)),
  erase: (config: ProbeConfig, confirmation: string) => desktop(() => commands.firmwareErase(config, confirmation)),
  flash: (config: ProbeConfig, image: FirmwareImage, confirmedSha256: string) =>
    desktop(() => commands.firmwareFlash(config, image, confirmedSha256)),
  usbSupport: (sticks3 = false) => desktop(() => commands.firmwareUsbSupport(sticks3 ? true : null)),
  installUsbSupport: (sticks3 = false) => desktop(() => commands.firmwareInstallUsbSupport(true, sticks3 ? true : null)),
};

export function firmwareFormat(name: string): FirmwareFormat {
  const extension = name.split(".").at(-1)?.toLowerCase();
  if (extension === "bin" || extension === "hex" || extension === "elf") return extension;
  if (extension === "axf") return "elf";
  throw new Error("请选择 .bin、.hex、.elf 或 .axf 固件文件。");
}

export function parseFlashAddress(text: string, size: number): number {
  if (!/^(?:0x)?[0-9a-f]{1,8}$/i.test(text.trim())) throw new Error("请输入十六进制地址，例如 0x08000000。");
  const value = Number.parseInt(text.trim().replace(/^0x/i, ""), 16);
  if (value < FLASH_START || value >= FLASH_START + size) throw new Error("地址超出主 Flash 范围。");
  return value;
}

export function hexAddress(address: number): string {
  return `0x${address.toString(16).toUpperCase().padStart(8, "0")}`;
}

export function flashRows(data: readonly number[], page: number): Array<{ address: string; hex: string; ascii: string }> {
  const start = Math.max(0, Math.floor(page)) * FLASH_PAGE_SIZE;
  const rows = [];
  for (let offset = start; offset < Math.min(start + FLASH_PAGE_SIZE, data.length); offset += 16) {
    const bytes = data.slice(offset, offset + 16);
    rows.push({
      address: hexAddress(FLASH_START + offset),
      hex: bytes.map((byte) => byte.toString(16).toUpperCase().padStart(2, "0")).join(" "),
      ascii: bytes.map((byte) => byte >= 32 && byte <= 126 ? String.fromCharCode(byte) : ".").join(""),
    });
  }
  return rows;
}

export function downloadFlash(data: readonly number[], filename: string): void {
  const url = URL.createObjectURL(new Blob([Uint8Array.from(data)], { type: "application/octet-stream" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = filename;
  document.body.append(link);
  link.click();
  link.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 30_000);
}
