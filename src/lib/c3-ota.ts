import type { C3ImageInfo, WifiOtaProgress_Serialize, WifiOtaStatus_Serialize } from "../bindings";

export const maxImageSize = 0x1f0000;

export type ImageInfo = C3ImageInfo;
export type OtaStatus = WifiOtaStatus_Serialize;
export type WifiOtaProgress = WifiOtaProgress_Serialize;

export function newerFirmware(target: string, running: string): boolean {
  const version = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;
  if (!version.test(target) || !version.test(running)) return false;
  const next = target.split(".").map(Number);
  const current = running.split(".").map(Number);
  if ([...next, ...current].some((n) => n > 0xffffffff)) return false;
  const index = next.findIndex((n, i) => n !== current[i]);
  return index >= 0 && next[index]! > current[index]!;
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
