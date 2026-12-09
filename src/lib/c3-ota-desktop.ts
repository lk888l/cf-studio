import { Channel } from "@tauri-apps/api/core";
import {
  type BleOtaProgress,
  type BluetoothDeviceOption_Serialize,
  commands,
  type WifiOtaProgress_Serialize,
} from "../bindings";
import { maxImageSize, type ImageInfo, type OtaStatus, type WifiOtaProgress } from "./c3-ota";

export interface Firmware {
  bytes: ArrayBuffer;
  info: ImageInfo;
  label: string;
}

async function inspect(bytes: ArrayBuffer, label: string): Promise<Firmware> {
  const info = await commands.c3OtaInspect(Array.from(new Uint8Array(bytes)));
  return { bytes, label, info };
}

export async function localFirmware(file: File): Promise<Firmware> {
  if (!/\.bin$/i.test(file.name) || file.size > maxImageSize)
    throw Error("请选择不超过 1,984 KiB 的签名 .bin 应用镜像");
  return inspect(await file.arrayBuffer(), file.name);
}

export async function bundledFirmware(): Promise<Firmware> {
  const binaries = import.meta.glob<string>("../assets/c3-ota/firmware.bin", {
    query: "?url&inline",
    import: "default",
  });
  const manifests = import.meta.glob<Record<string, unknown>>("../assets/c3-ota/manifest.json", {
    import: "default",
  });
  const load = Object.values(binaries)[0],
    meta = Object.values(manifests)[0];
  if (!load || !meta) throw Error("此工作台尚未内置固件，可选择本地签名镜像");
  const [uri, manifest] = await Promise.all([load(), meta()]);
  const marker = ";base64,";
  if (!uri.startsWith("data:") || !uri.includes(marker)) throw Error("工作台内置固件格式无效");
  const encoded = atob(uri.slice(uri.indexOf(marker) + marker.length));
  const image = await inspect(Uint8Array.from(encoded, (ch) => ch.charCodeAt(0)).buffer, "内置固件");
  if (
    manifest.product !== "espc3_integrated" ||
    manifest.target !== "esp32c3" ||
    image.info.version !== manifest.version ||
    image.info.size !== manifest.size ||
    image.info.sha256 !== manifest.sha256
  )
    throw Error("内置固件与发布清单不一致");
  return image;
}

export const wifiStatus = (host: string): Promise<OtaStatus> => commands.c3OtaStatus(host);

export const cancelWifiInstall = async (): Promise<void> => {
  await commands.c3OtaCancel();
};

export async function installWifiFirmware(
  host: string,
  code: string,
  firmware: Firmware,
  report: (progress: WifiOtaProgress) => void,
  canceled: () => boolean,
): Promise<OtaStatus> {
  if (canceled()) throw Error("已取消传输");
  const progress = new Channel<WifiOtaProgress_Serialize>();
  progress.onmessage = (event) => report(event);
  return commands.c3OtaInstall(
    host,
    code,
    Array.from(new Uint8Array(firmware.bytes)),
    firmware.info,
    progress,
  );
}

export type BleDevice = BluetoothDeviceOption_Serialize;

export const scanBleDevices = (): Promise<BleDevice[]> => commands.c3BleScan();
export const bleStatus = (id: string): Promise<OtaStatus> => commands.c3BleStatus(id);
export const cancelBleInstall = async (id: string): Promise<void> => {
  await commands.c3BleCancel(id);
};

export interface BleProgress {
  received: number;
  phase: "uploading" | "rebooting";
}

export async function installBleFirmware(
  id: string,
  firmware: Firmware,
  report: (p: BleProgress) => void,
  canceled: () => boolean,
): Promise<OtaStatus> {
  const imageBase64 = await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(reader.error ?? Error("读取固件失败"));
    reader.onload = () => resolve(String(reader.result).split(",")[1]!);
    reader.readAsDataURL(new Blob([firmware.bytes]));
  });
  const progress = new Channel<BleOtaProgress>();
  if (canceled()) throw Error("已取消传输");
  progress.onmessage = (event) => report(event as BleProgress);
  const { version, sha256 } = firmware.info;
  return commands.c3BleInstall(id, imageBase64, version, sha256, progress);
}
