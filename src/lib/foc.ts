import catalog from "../../src-tauri/crates/foc-drive/src/objects.csv?raw";
import {
  type Action,
  commands,
  type Discovery_Serialize as Discovery,
  type Feedback,
  type Link,
  type Mode,
  type Pdo,
  type Phase,
  type Service,
  type Snapshot_Serialize as Snapshot,
  type Target,
  type TracePoint,
  type TraceSource,
} from "../bindings";
import { isTauriRuntime } from "./device";

export type { Action, Discovery, Feedback, Link, Mode, Pdo, Phase, Service, Snapshot, Target, TracePoint, TraceSource };

export const defaultLink: Link = {
  channel: 0,
  node: 1,
  nominal: 1000000,
  data: 5000000,
};
export const modes: Record<Mode, string> = {
  velocity: "速度",
  torque: "力矩",
  single_turn: "单圈位置",
  multi_turn: "多圈位置",
  mit: "MIT · 浮点",
  packed_mit: "MIT · 压缩",
};
export const phases: Record<Phase, string> = {
  idle: "监视中",
  await_disabled: "等待关桥反馈",
  shutdown: "准备上电",
  switch_on: "等待接通",
  enable: "等待使能",
  running: "周期驱动中",
  position_low: "等待位置应答清零",
  position_high: "等待目标接受",
  halted: "Halt · 仍使能",
  quick_stop: "快速减速中",
  calibrating: "校准流程中",
  unconfirmed: "关桥或映射恢复未确认",
};
export type ResultOf<A extends Action> = A extends { kind: "read" }
  ? number[]
  : A extends { kind: "read_pdo" }
    ? Pdo
    : A extends { kind: "write" }
      ? number
      : null;
export const foc = {
  initialize: () => (isTauriRuntime() ? commands.focRelease(null, null).then(() => undefined) : Promise.resolve()),
  listen: (link: Link) => commands.focListen(link),
  connect: (link: Link) => commands.focConnect(link),
  snapshot: (session: number, afterSample = 0) => commands.focSnapshot(session, afterSample),
  action: <A extends Action>(session: number, action: A) =>
    commands.focAction(session, action) as Promise<ResultOf<A>>,
  stop: (session: number) => commands.focStop(session).then(() => undefined),
  release: (session: number, physicalOff = false) =>
    commands.focRelease(session, physicalOff).then(() => undefined),
};

export function traceCsv(samples: TracePoint[]) {
  const columns = [
    "status",
    "fault",
    "mode",
    "calibration",
    "position",
    "velocity",
    "torque",
    "id_ma",
    "iq_ma",
    "bus_mv",
    "temperature",
  ] as const;
  const header =
    "sequence,session_ms,source,phase,statusword,fault,mode,calibration,position_rev,velocity_rev_s,torque_permille,id_mA,iq_mA,bus_mV,mcu_temp_dC";
  return (
    [
      header,
      ...samples.map((point) =>
        [point.seq, point.time, point.source, point.phase, ...columns.map((key) => point.feedback[key])].join(
          ",",
        ),
      ),
    ].join("\r\n") + "\r\n"
  );
}

export const hex = (value: number, width = 4) => value.toString(16).toUpperCase().padStart(width, "0");
export function numeric(text: string): number | null {
  const trimmed = text.trim();
  const value = Number(trimmed);
  return trimmed && Number.isFinite(value) ? value : null;
}
export function wireBytes(size: number) {
  return size <= 8 ? size : ([12, 16, 20, 24, 32, 48, 64].find((length) => length >= size) ?? null);
}
export function driveState(status: number) {
  return (
    (
      {
        64: "功率桥已关闭",
        33: "就绪",
        35: "已接通 · 未使能",
        39: "功率输出已使能",
        7: "快速停止中",
        8: "故障锁定",
      } as Record<number, string>
    )[status & 0x6f] ?? "未知驱动状态"
  );
}

export function driveFeedback(view: Snapshot | null, pollError = "") {
  const unconfirmed = view?.phase === "unconfirmed";
  const stale = !!view && (view.reset || !!view.io_error || !!pollError ||
    (view.mode ? view.age_ms > 500 : view.age_ms >= 1000));
  const fault = !!view && (view.feedback.fault !== 0 || (view.feedback.status & 0x6f) === 8);
  const output = !!view && !!view.mode && !stale && !fault && !unconfirmed &&
    view.feedback.calibration === 4 && (view.feedback.status & 0x6f) === 0x27;
  const tone = stale || fault || unconfirmed ? "fault" : view ? "live" : "idle";
  const status = !view ? "未连接" : view.reset ? "节点已复位" : unconfirmed ? phases.unconfirmed
    : stale ? "反馈未刷新" : fault ? `故障 0x${hex(view.feedback.fault)}` : phases[view.phase];
  const detail = !view ? "gs_usb · 尚未连接" : tone === "fault" ? status
    : `${view.source} · ${driveState(view.feedback.status)}`;
  return { stale, fault, output, tone, status, detail };
}

export const calibrationStates = ["待校准", "对齐", "扫描", "停稳计算", "已校准", "校准失败"];
export function canConfigure(view: Snapshot | null) {
  return (
    !!view &&
    !view.reset &&
    view.phase === "idle" &&
    !view.io_error &&
    view.age_ms < 1000 &&
    view.feedback.fault === 0 &&
    (view.feedback.status & 0x6f) === 64 &&
    ![1, 2, 3].includes(view.feedback.calibration)
  );
}

const labels: Record<string, string> = {
  "1003:00": "清除错误历史（写 0）",
  "1005:00": "SYNC COB-ID",
  "1006:00": "SYNC 周期 · µs",
  "1007:00": "SYNC 窗口 · µs",
  "1014:00": "EMCY COB-ID",
  "1015:00": "EMCY 抑制 · 100 µs",
  "1016:01": "主站心跳监测 · (ID << 16) | 超时 ms",
  "1017:00": "心跳周期 · ms",
  "2001:01": "节点 ID · 1–127",
  "2001:02": "仲裁段速率 · bit/s",
  "2001:03": "数据段速率 · bit/s",
  "2001:04": "位速率切换 BRS",
  "2100:06": "基准电流 · (0, 4.9] A",
  "2100:07": "力矩常数 · (0.001, 1] Nm/A",
  "2003:06": "浮点格式附加限流 · 0–1000 ‰",
  "2004:0E": "压缩格式附加限流 · 0–1000 ‰",
  "6065:00": "跟随误差窗口 · rev",
  "6066:00": "跟随误差时间 · ms",
  "6072:00": "全局电流上限 · 0–1000 ‰",
  "6081:00": "轨迹速度上限 · (0, 40] rev/s",
  "6083:00": "加速度 · (0, 100] rev/s²",
  "6084:00": "减速度 · (0, 100] rev/s²",
  "6085:00": "快停减速度 · (0, 100] rev/s²",
  "2100:02": "校准状态",
  "2100:03": "极对数",
  "2100:04": "编码器方向",
  "2100:05": "电角偏置 · rad",
  "2100:08": "命令超时告警 · ms",
  "2100:09": "MCU 温度 · 0.1 °C",
  "2100:0A": "控制周期峰值 · cycles",
};
const mitRangeNames = ["位置 · rev", "速度 · rev/s", "Kp · Nm/rev", "Kd · Nm/(rev/s)", "前馈力矩 · Nm"];
export const objects = catalog
  .trim()
  .split(/\r?\n/)
  .slice(1)
  .map((line) => {
    const [address = "", name = "", scalar = "", access, map, initial] = line.split(",");
    const index = Number.parseInt(address.slice(0, 4), 16),
      sub = Number.parseInt(address.slice(5), 16);
    const pdo = index >= 0x1400 && index < 0x1b00;
    const dedicated =
      pdo ||
      [0x1010, 0x1011, 0x6040, 0x6060, 0x6071, 0x607a, 0x60ff].includes(index) ||
      (index === 0x2100 && sub === 1) ||
      (index === 0x2003 && sub <= 5) ||
      (index === 0x2004 && sub <= 3);
    const group = pdo
      ? "PDO"
      : index === 0x2003 || index === 0x2004
        ? "MIT"
        : index >= 0x6000 || index === 0x2100
          ? "驱动"
          : index < 0x2100
            ? "通信"
            : "诊断";
    const range =
      index === 0x2004 && sub >= 4 && sub <= 13
        ? `压缩${mitRangeNames[Math.floor((sub - 4) / 2)]} · ${sub % 2 ? "最大值" : "最小值"}`
        : null;
    return {
      address,
      index,
      sub,
      name,
      scalar,
      initial,
      group,
      mappable: map === "1",
      writable: access === "rw",
      editable: access === "rw" && !dedicated,
      title: labels[address] ?? range ?? name,
    };
  });
export function mapEntries(text: string, slot: number): number[] | null {
  if (!text.trim()) return [];
  const tokens = text.trim().split(/[\s,;]+/);
  if (tokens.length > 16) return null;
  let size = 0;
  const entries: number[] = [];
  for (const token of tokens) {
    if (!/^(?:0x)?[0-9a-f]{8}$/i.test(token)) return null;
    const word = Number.parseInt(token.replace(/^0x/i, ""), 16);
    const entry = objects.find((item) => item.index === word >>> 16 && item.sub === ((word >>> 8) & 255));
    if (!entry?.mappable || (slot <= 4 && !entry.writable) || (word & 255) !== Number(entry.scalar.slice(1)))
      return null;
    size += (word & 255) / 8;
    entries.push(word);
  }
  return size <= 64 ? entries : null;
}

type PdoDraft = {
  cob: string;
  enabled: boolean;
  type: string;
  timer: string;
  inhibit: string;
  entries: number[] | null;
};

export function pdoChange(loaded: Pdo | null, draft: PdoDraft): { config: Pdo | null; issue?: string } {
  if (!loaded) return { config: null };
  const { enabled, entries } = draft;
  const id = numeric(draft.cob);
  const transmission = numeric(draft.type);
  const timer = numeric(draft.timer);
  const inhibit = numeric(draft.inhibit);
  const invalid = (issue: string) => ({ config: null, issue });
  if (id === null || !Number.isInteger(id) || id < 0 || id > 0x7ff)
    return invalid("COB-ID 请输入 0 至 0x7FF 的整数。");
  if (enabled && !((id >= 0x181 && id <= 0x57f) || (id >= 0x680 && id <= 0x6df)))
    return invalid("启用时请选择未占用的 COB-ID，范围为 0x181–0x57F 或 0x680–0x6DF。");
  if (transmission === null || !Number.isInteger(transmission) || transmission < 0 ||
    transmission > 255 || (transmission > 240 && transmission < 254))
    return invalid("传输类型可选 0 至 240、254 或 255。");
  const isU16 = (value: number | null): value is number =>
    value !== null && Number.isInteger(value) && value >= 0 && value <= 65535;
  if (!isU16(timer) || !isU16(inhibit)) return invalid("定时与抑制时间请输入 0 至 65535 的整数。");
  if (!entries) return invalid("请检查映射方向、对象和位宽，最多可映射 16 项、64 B。");
  if (enabled && !entries.length) return invalid("启用前至少添加一个映射对象。");

  // Keep the device's RTR bit and compare decoded values so alternate number formats don't trigger a write.
  const cob = ((loaded.cob & 0x40000000) | id | (enabled ? 0 : 0x80000000)) >>> 0;
  if (cob === loaded.cob && transmission === loaded.transmission && timer === loaded.timer_ms &&
    inhibit === loaded.inhibit && entries.length === loaded.entries.length &&
    entries.every((word, i) => word === loaded.entries[i])) return { config: null };
  return { config: { slot: loaded.slot, cob, transmission, timer_ms: timer, inhibit, entries } };
}
