import { useState } from "react";
import { Activity, CirclePause, Crosshair, Play, Send, SlidersHorizontal, Square, Zap } from "lucide-react";
import {
  calibrationStates,
  canConfigure,
  type driveFeedback,
  hex,
  type Mode,
  modes,
  numeric,
  phases,
  type Snapshot,
  type Target,
} from "../../lib/foc";
import { LiquidGlass } from "../LiquidGlass";
import type { Run } from "./useMotor";

type DriveProps = { view: Snapshot | null; busy: boolean; run: Run; feedback: ReturnType<typeof driveFeedback> };
const targetFields = {
  rev: ["位置", "rev"],
  rev_s: ["速度", "rev/s"],
  permille: ["力矩", "‰"],
  kp: ["Kp", "Nm/rev"],
  kd: ["Kd", "Nm/(rev/s)"],
  nm: ["前馈力矩", "Nm"],
} as const;
function TargetForm({ mode, view, busy, run, feedback }: DriveProps & { mode: Mode }) {
  const [draft, setDraft] = useState({
    rev: String(view?.feedback.position ?? 0),
    rev_s: "0",
    permille: "0",
    kp: "0",
    kd: "0",
    nm: "0",
  });
  const [relative, setRelative] = useState(false);
  const position = mode === "single_turn" || mode === "multi_turn";
  const keys: (keyof typeof targetFields)[] =
    mode === "velocity"
      ? ["rev_s"]
      : mode === "torque"
        ? ["permille"]
        : position
          ? ["rev"]
          : ["rev", "rev_s", "kp", "kd", "nm"];
  const limits = {
    rev: [-100000, 100000],
    rev_s: [-40, 40],
    permille: [-1000, 1000],
    kp: [0, mode === "packed_mit" ? 100 : 65.535],
    kd: [0, 20],
    nm: [-1, 1],
  } as const;
  const invalid = keys.find((key) => {
    const value = numeric(draft[key]);
    return value === null || value < limits[key][0] || value > limits[key][1] ||
      (key === "permille" && !Number.isInteger(value));
  });
  const canSend = !busy && !invalid && feedback.output && view?.phase === "running" && view.mode === mode;
  const submit = () => {
    if (!canSend) return;
    const { rev, rev_s, kp, kd, nm, permille } = draft;
    const target: Target = position
      ? { kind: "position", rev: Number(rev), relative }
      : mode === "velocity"
        ? { kind: "velocity", rev_s: Number(rev_s) }
        : mode === "torque"
          ? { kind: "torque", permille: Number(permille) }
          : {
              kind: "mit",
              rev: Number(rev),
              rev_s: Number(rev_s),
              kp: Number(kp),
              kd: Number(kd),
              nm: Number(nm),
            };
    void run(
      { kind: "target", target },
      position ? "位置目标已提交，等待驱动应答。" : "已向 PDO 周期任务提交目标。",
    );
  };
  return (
    <div className="motor-target">
      <div className="motor-section-heading">
        <h3>运动目标</h3>
        {keys.includes("rev") && !relative && view && (
          <button type="button" className="text-button"
            disabled={busy || feedback.stale || view.age_ms > 500}
            onClick={() => setDraft({ ...draft, rev: String(view.feedback.position) })}>
            <Crosshair size={14} />取当前位置
          </button>
        )}
      </div>
      <div className="motor-fields" data-mit={keys.length === 5}>
        {keys.map((key) => (
          <label key={key}>
            <span>{targetFields[key][0]} <small>{targetFields[key][1]}</small></span>
            <input
              type="number"
              step={key === "permille" ? 1 : "any"}
              value={draft[key]}
              min={limits[key][0]}
              max={limits[key][1]}
              aria-invalid={invalid === key}
              title={`${limits[key][0]} 至 ${limits[key][1]} ${targetFields[key][1]}`}
              onChange={(event) => setDraft({ ...draft, [key]: event.target.value })}
            />
          </label>
        ))}
        {position && (
          <label>
            位置基准
            <select
              value={relative ? "relative" : "absolute"}
              onChange={(event) => {
                setRelative(event.target.value === "relative");
                setDraft({
                  ...draft,
                  rev: event.target.value === "relative" ? "0" : String(view?.feedback.position ?? 0),
                });
              }}
            >
              <option value="absolute">绝对坐标</option>
              <option value="relative">相对当前位置</option>
            </select>
          </label>
        )}
      </div>
      <div className="motor-send">
        {invalid ? (
          <p className="motor-warn" role="alert">
            {targetFields[invalid][0]}请输入 {limits[invalid][0]} 至 {limits[invalid][1]}
            {invalid === "permille" && " 的整数"} {targetFields[invalid][1]}
          </p>
        ) : <p>{targetNotes[mode]}</p>}
        <button type="button" className="primary-button" disabled={!canSend} onClick={submit}>
          <Send size={15} />下发目标
        </button>
      </div>
    </div>
  );
}

const targetNotes: Record<Mode, string> = {
  velocity: "速度范围 ±40 rev/s，负值反转。",
  torque: "力矩按基准电流的千分比设置。",
  single_turn: "沿最短路径定位，半圈时取负方向。",
  multi_turn: "位置以圈为单位，可跨多圈定位。",
  mit: "Kp 为位置增益，Kd 为速度增益。",
  packed_mit: "按设备量程量化，零值可能有偏差。",
};

const routes: Record<Mode, string> = {
  velocity: "RPDO1 · 7 B",
  single_turn: "RPDO2 · 7 B",
  multi_turn: "RPDO2 · 7 B",
  torque: "RPDO3 · 5 B",
  mit: "RPDO4 · 20 B FD+BRS",
  packed_mit: "RPDO4 · 8 B + RPDO1 控制字",
};

function driveHint(view: Snapshot | null, feedback: DriveProps["feedback"]) {
  if (!view) return "连接后以中性目标使能，编辑目标不会自动下发。";
  if (view.reset) return "节点已复位，请重新连接。";
  if (view.phase === "unconfirmed") return "未确认关桥或恢复映射，请重试关桥。";
  if (feedback.stale) return "反馈未刷新，请检查总线连接。";
  if (feedback.fault) return "请排除故障，在「校准与存储」中复位。";
  if ((view.phase === "running" || view.phase === "halted") && !feedback.output) return "使能状态异常，请先关桥检查。";
  if (view.phase === "halted") return "暂停时仍使能，恢复后继续执行原目标。";
  if (view.phase === "running") return "更改模式或周期前请先关桥。";
  if (view.phase !== "idle") return phases[view.phase];
  if (view.feedback.calibration !== 4) return "请先在「校准与存储」中完成电角校准。";
  if (!canConfigure(view)) return "请先检查驱动状态并关桥。";
  return "中性目标使能。固定负载，备好物理急停，仅用一个主站。";
}

export function driveControls({ view, busy, run, feedback }: DriveProps, chosen: Mode, period: number) {
  const mode = view?.mode ?? chosen;
  const live = view?.phase === "running";
  const halted = view?.phase === "halted";
  const fastStop = live || halted || view?.phase === "position_low" || view?.phase === "position_high";
  const locked = busy || !!view?.mode;
  const start = !locked && !feedback.stale && canConfigure(view) && view?.feedback.calibration === 4
    ? () => void run({ kind: "start", mode, period_ms: period })
    : undefined;
  const startLabel = mode === "mit" ? "使能 MIT" : mode === "packed_mit" ? "使能压缩 MIT" : "使能 PDO";
  const driveLabel = !view?.mode ? startLabel : feedback.tone === "fault" ? "状态异常"
    : view.phase === "quick_stop" ? "减速中" : !fastStop ? "使能中…" : feedback.output ? "已使能" : "状态异常";
  const toggleHalt = !busy && (live || (halted && feedback.output))
    ? () => void run({ kind: "halt", on: !halted })
    : undefined;
  return { mode, locked, start, driveLabel, halted, toggleHalt, fastStop };
}

export function Operations(props: DriveProps) {
  const { view, busy, run, feedback } = props;
  const [chosen, setChosen] = useState<Mode>("velocity");
  const [period, setPeriod] = useState(10);
  const { mode, locked, start, driveLabel, halted, toggleHalt, fastStop } = driveControls(props, chosen, period);
  return (
    <LiquidGlass as="section" variant="panel" className="motor-card motor-operations glass-card">
      <div className="motor-section-heading">
        <h2><SlidersHorizontal size={18} />驱动模式</h2>
        <label className="motor-period">
          命令周期
          <select value={period} disabled={locked} onChange={(event) => setPeriod(Number(event.target.value))}>
            {[5, 10, 15, 20].map((ms) => <option key={ms} value={ms}>{ms} ms</option>)}
          </select>
        </label>
      </div>
      <fieldset className="motor-segment motor-modes" aria-label="工作模式" disabled={locked}>
        {(Object.keys(modes) as Mode[]).map((key) => (
          <button type="button" key={key} aria-pressed={mode === key} onClick={() => setChosen(key)}>
            {modes[key]}
          </button>
        ))}
      </fieldset>
      <div className="motor-drive-actions">
        <button type="button" className="primary-button" disabled={!start} aria-describedby="motor-drive-hint" onClick={start}>
          <Zap size={15} />{driveLabel}
        </button>
        <button type="button" className="secondary-button"
          disabled={!toggleHalt}
          title={halted ? "继续执行原目标" : "Halt 暂停，功率桥仍使能"}
          onClick={toggleHalt}>
          {halted ? <Play size={15} /> : <CirclePause size={15} />}{halted ? "恢复目标" : "暂停"}
        </button>
        <button type="button" className="secondary-button" disabled={busy || !fastStop}
          title="按快停斜率减速后关桥" onClick={() => void run({ kind: "quick_stop" })}>
          <Square size={14} />快速停止
        </button>
      </div>
      <p className="motor-hint" id="motor-drive-hint">{driveHint(view, feedback)}</p>
      <TargetForm key={`${view?.session ?? "offline"}-${mode}`} {...props} mode={mode} />
      <div className="motor-route"><span>{routes[mode]}</span><span>TPDO4 · 32 B FD+BRS</span></div>
    </LiquidGlass>
  );
}

export function DriveReadout({ view }: { view: Snapshot | null }) {
  const sample = view?.feedback;
  return (
    <div className="motor-readout glass-panel">
      <Activity size={16} />
      <span>状态字 <b>{sample ? `0x${hex(sample.status)}` : "—"}</b></span>
      <span>实际模式 <b>{sample?.mode ?? "—"}</b></span>
      <span>电角校准 <b>{sample ? calibrationStates[sample.calibration] ?? "未知" : "—"}</b></span>
      <span>故障码 <b className={sample?.fault ? "motor-warn" : undefined}>{sample ? `0x${hex(sample.fault)}` : "—"}</b></span>
      <span>位置应答 <b>{sample ? Number(!!(sample.status & 0x1000)) : "—"}</b></span>
      <span>到位 <b>{sample ? Number(!!(sample.status & 0x400)) : "—"}</b></span>
    </div>
  );
}
