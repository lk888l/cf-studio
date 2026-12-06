export const maxImageSize = 0x1f0000;

export function newerFirmware(target: string, running: string): boolean {
  const version = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;
  if (!version.test(target) || !version.test(running)) return false;
  const next = target.split(".").map(Number);
  const current = running.split(".").map(Number);
  if ([...next, ...current].some((n) => n > 0xffffffff)) return false;
  const index = next.findIndex((n, i) => n !== current[i]);
  return index >= 0 && next[index]! > current[index]!;
}
export interface ImageInfo {
  size: number;
  version: string;
  sha256: string;
}
export interface OtaStatus {
  job: number;
  state: string;
  error: string;
  received: number;
  size: number;
  version: string;
  running: string;
  slot: string;
  busy: boolean;
  https_configured: boolean;
  available?: string;
  available_size?: number;
}
export function readStatus(data: Record<string, unknown>): OtaStatus {
  for (const key of ["job", "received", "size"]) {
    if (!Number.isSafeInteger(data[key]) || Number(data[key]) < 0) throw Error("掌机升级状态无效");
  }
  for (const key of ["state", "error", "version", "running", "slot"]) {
    if (typeof data[key] !== "string") throw Error("掌机升级状态无效");
  }
  if (typeof data.busy !== "boolean" || typeof data.https_configured !== "boolean")
    throw Error("掌机升级状态无效");
  return data as unknown as OtaStatus;
}
export function checkHost(host: string): string {
  const parts = host.trim().split(".");
  if (
    parts.length !== 4 ||
    parts.some((p) => !/^(0|[1-9]\d{0,2})$/.test(p) || Number(p) > 255) ||
    Number(parts[0]) === 0 ||
    Number(parts[0]) === 127 ||
    Number(parts[0]) >= 224
  )
    throw Error("请输入掌机显示的 Wi-Fi IPv4 地址");
  return parts.join(".");
}
export function imageVersion(bytes: Uint8Array): string {
  const text = (start: number) => {
    let value = "";
    for (let i = start; i < start + 32 && bytes[i]; i++) value += String.fromCharCode(bytes[i]!);
    return value;
  };
  const version = text(48);
  if (
    bytes.length < 8192 ||
    bytes.length > maxImageSize ||
    bytes.length % 4096 !== 0 ||
    bytes[0] !== 0xe9 ||
    bytes[12] !== 5 ||
    bytes[13] !== 0 ||
    new DataView(bytes.buffer, bytes.byteOffset).getUint32(32, true) !== 0xabcd5432 ||
    text(80) !== "espc3_integrated" ||
    !/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(version) ||
    bytes[bytes.length - 4096] !== 0xe7 ||
    bytes[bytes.length - 4095] !== 2
  )
    throw Error("请选择已签名的 ESP32-C3 GameBox 应用镜像 firmware.bin");
  return version;
}
export interface OtaRequest {
  (
    path: string,
    token?: string,
    body?: ArrayBuffer | Record<string, unknown> | null,
  ): Promise<Record<string, unknown>>;
}
export async function uploadFirmware(
  request: OtaRequest,
  code: string,
  bytes: ArrayBuffer,
  info: ImageInfo,
  progress: (received: number) => void,
  canceled: () => boolean,
): Promise<number> {
  if (!/^\d{6}$/.test(code)) throw Error("请输入掌机显示的六位升级码");
  if (
    info.size !== bytes.byteLength ||
    imageVersion(new Uint8Array(bytes)) !== info.version ||
    !/^[a-f0-9]{64}$/.test(info.sha256)
  )
    throw Error("固件清单与镜像不一致");
  const assertActive = () => {
    if (canceled()) throw Error("已取消传输");
  };
  assertActive();
  const { token } = await request("session", undefined, { code });
  if (typeof token !== "string" || !/^[0-9a-f]{32}$/i.test(token))
    throw Error("掌机未返回有效会话，请重新开启升级");
  assertActive();
  const { job } = await request("begin", token, { ...info });
  if (typeof job !== "number" || !Number.isSafeInteger(job) || job < 1) throw Error("掌机未返回有效任务编号");
  let finishing = false;
  try {
    progress(0);
    for (let offset = 0; offset < bytes.byteLength; ) {
      assertActive();
      const end = Math.min(offset + 16384, bytes.byteLength);
      let received: unknown;
      try {
        ({ received } = await request(
          "chunk?job=" + job + "&offset=" + offset,
          token,
          bytes.slice(offset, end),
        ));
      } catch (error) {
        const status = readStatus(await request("status"));
        if (status.job !== job || status.state !== "receiving" || status.received !== end) throw error;
        received = status.received;
      }
      if (received !== end) throw Error("设备回执偏移与固件不一致");
      offset = end;
      progress(end);
    }
    assertActive();
    finishing = true;
    try {
      const result = await request("finish?job=" + job, token, null);
      if (result.accepted !== true) throw Error("掌机未确认固件提交");
    } catch (error) {
      // A reboot can close the connection before the final response reaches the client.
      const status = await request("status")
        .then(readStatus)
        .catch(() => undefined);
      if (status && !["reboot_pending", "verifying", "confirmed"].includes(status.state)) throw error;
    }
    return job;
  } catch (error) {
    if (!finishing) await request("cancel?job=" + job, token, null).catch(() => undefined);
    throw error;
  }
}
export async function waitForBoot(
  request: OtaRequest,
  version: string,
  job: number,
  active: () => boolean,
  report: (s: OtaStatus) => void,
  delay = () => new Promise<void>((done) => setTimeout(done, 1000)),
): Promise<OtaStatus> {
  for (let attempt = 0; attempt < 60; attempt++) {
    if (!active()) throw Error("等待已停止，可重新读取设备状态");
    const status = await request("status")
      .then(readStatus)
      .catch(() => undefined);
    if (status) {
      report(status);
      if (status.job === job && status.state === "confirmed" && status.running === version) return status;
      if (status.job === job && ["failed", "rolled_back", "canceled"].includes(status.state))
        throw Error("掌机升级未成功：" + (status.error || status.state));
    }
    await delay();
  }
  throw Error("尚未确认新版本，请重新打开掌机升级页并读取状态");
}

const stateLabels: Record<string, string> = {
  idle: "等待更新",
  receiving: "正在接收固件",
  checking: "正在检查发布源",
  downloading: "正在下载固件",
  available: "发现新版本",
  up_to_date: "已是最新版本",
  verifying: "正在校验镜像",
  reboot_pending: "等待重启",
  validating: "首次启动自检",
  confirmed: "新版本已确认",
  failed: "升级失败",
  rolled_back: "已自动回滚",
  canceled: "已取消",
};
export function describeStatus(s: OtaStatus): string {
  return (
    "当前版本 " +
    s.running +
    " · " +
    s.slot +
    " · " +
    (stateLabels[s.state] || s.state) +
    (s.error ? "（" + s.error + "）" : "")
  );
}
