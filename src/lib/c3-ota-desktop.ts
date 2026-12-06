import { Channel, invoke } from "@tauri-apps/api/core";
import { checkHost, imageVersion, maxImageSize, readStatus, type ImageInfo, type OtaRequest } from "./c3-ota";

export interface Firmware {
  bytes: ArrayBuffer;
  info: ImageInfo;
  label: string;
}
async function inspect(bytes: ArrayBuffer, label: string): Promise<Firmware> {
  const version = imageVersion(new Uint8Array(bytes));
  const digest = await crypto.subtle.digest("SHA-256", bytes);
  const sha256 = Array.from(new Uint8Array(digest), (b) => b.toString(16).padStart(2, "0")).join("");
  return { bytes, label, info: { version, size: bytes.byteLength, sha256 } };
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
export function desktopRequest(host: string): OtaRequest {
  const address = checkHost(host);
  return (path, token, body) =>
    invoke("c3_ota_request", {
      host: address,
      path,
      token: token ?? null,
      bytes: body instanceof ArrayBuffer ? Array.from(new Uint8Array(body)) : null,
      json: body && !(body instanceof ArrayBuffer) ? body : null,
    });
}

export interface BleDevice {
  id: string;
  name: string;
  address: string;
  rssi: number | null;
}

export const scanBleDevices = () => invoke<BleDevice[]>("c3_ble_scan");
export const bleStatus = async (id: string) =>
  readStatus(await invoke<Record<string, unknown>>("c3_ble_status", { id }));
export const cancelBleInstall = (id: string) => invoke<void>("c3_ble_cancel", { id });

export interface BleProgress {
  received: number;
  phase: "uploading" | "rebooting";
}

export async function installBleFirmware(id: string, firmware: Firmware, report: (p: BleProgress) => void, canceled: () => boolean) {
  const imageBase64 = await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(reader.error ?? Error("读取固件失败"));
    reader.onload = () => resolve(String(reader.result).split(",")[1]!);
    reader.readAsDataURL(new Blob([firmware.bytes]));
  });
  const progress = new Channel<BleProgress>();
  if (canceled()) throw Error("已取消传输");
  progress.onmessage = report;
  const { version, sha256 } = firmware.info;
  return readStatus(await invoke<Record<string, unknown>>("c3_ble_install", { id, imageBase64, version, sha256, progress }));
}
