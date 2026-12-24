import { ChevronDown, CircleCheck, Waves } from "lucide-react";
import { useState } from "react";
import {
  coggingModeCount, knobMessages, knobModeOptions, validateKnobCogging, type KnobCoggingConfig, type KnobTelemetry,
} from "../../lib/knob";
import { KnobNumberInput } from "./KnobNumberInput";
import "./KnobCoggingControl.css";

interface Props {
  status: KnobTelemetry | null;
  draft?: KnobCoggingConfig;
  disabled: boolean;
  calibrationBlock?: string;
  onEdit: (changes: Partial<KnobCoggingConfig>) => void;
  onCommit: (delay?: number) => void;
  onCalibrate: () => void;
  onStop: () => void;
}

const phases: Record<string, string> = {
  offsets: "采样零点", ramp: "加速", forward: "正转采样", reverse: "反转采样",
  verify_off: "关闭补偿验证", verify_on: "开启补偿验证", brake: "减速", evaluate: "检查数据",
  settle: "等待停稳", retry: "整圈重采", resume: "等待续扫", reposition: "返回采样位置",
};

function CalibrateButton({ blocked, onCalibrate }: { blocked?: string; onCalibrate: () => void }) {
  const [confirm, setConfirm] = useState(false);
  if (confirm && !blocked) return <fieldset className="cogging-confirm" aria-label="确认齿槽标定">
    <p>请固定底座，确保旋钮空载、可自由旋转。电机会自动正反转约 3–5 分钟，期间请勿触碰。可随时停止力反馈。</p>
    <button type="button" className="secondary-button" onClick={() => setConfirm(false)}>取消</button>
    <button type="button" className="primary-button" onClick={() => { setConfirm(false); onCalibrate(); }}>确认空载并开始标定</button>
  </fieldset>;
  return <div className="cogging-start">
    <button type="button" disabled={!!blocked} title={blocked} className="secondary-button" onClick={() => setConfirm(true)}>空载标定</button>
    <span>{blocked ?? "已通过的表会保留到新表验证成功。停机保存后可在重启时加载。"}</span>
  </div>;
}

const display = (value: number) => Number(value.toPrecision(7));

export function KnobCoggingControl({ status, draft, disabled, calibrationBlock, onEdit, onCommit, onCalibrate, onStop }: Props) {
  const table = status?.cogging;
  const device = status?.config.cogging;
  if (!status || !draft || !table || !device) return <details className="knob-cogging" aria-label="齿槽补偿">
    <summary className="cogging-title">
      <h3><Waves size={17} />齿槽补偿</h3>
      <span className="cogging-actual">{status ? "当前固件未提供" : "未连接"}</span>
      <ChevronDown size={15} className="cogging-chevron" />
    </summary>
    <div className="cogging-body">
      <p className="knob-caption">
        {status ? "当前固件未提供齿槽补偿，请升级至支持此功能的固件。" : "齿槽补偿 · 连接后读取补偿表和参数。"}
      </p>
    </div>
  </details>;

  const report = status.cogging_report;
  const scanning = report?.busy === true;
  const locked = disabled || scanning;
  const error = validateKnobCogging(draft);
  const modes = knobModeOptions(status).slice(0, coggingModeCount);
  const all = 2 ** modes.length - 1;
  const currentBit = status.config.mode < modes.length ? 1 << status.config.mode : 0;
  const selected = modes.filter(({ value }) => draft.mode_mask & (1 << value)).length;
  const blocked = !status.calibration.valid || !status.calibration_quality?.verified
    ? "请先完成电角度校准并通过验证。" : calibrationBlock;
  const apply = (changes: Partial<KnobCoggingConfig>, delay = 0) => { onEdit(changes); onCommit(delay); };
  const effective = !device.enabled ? "补偿已关闭"
    : !(device.mode_mask & currentBit) ? "当前模式未选中"
    : !device.gain || !device.current_limit ? "增益或上限为零"
    : status.state === "idle" ? "已开启，等待启动"
    : table.active ? `补偿中 · ${(table.current * 1000).toFixed(1)} mA` : "已开启，暂未介入";

  return <details className="knob-cogging" aria-label="齿槽补偿">
    <summary className="cogging-title">
      <h3><Waves size={17} />齿槽补偿</h3>
      <span className={table.valid ? "cogging-valid" : "cogging-missing"}>
        {table.valid && <CircleCheck size={13} />}{table.valid ? `${table.points} 点表有效` : "尚无有效补偿表"}
      </span>
      <span className="cogging-actual">{scanning ? "标定中" : table.valid ? effective : "需空载标定"}</span>
      <ChevronDown size={15} className="cogging-chevron" />
    </summary>
    <div className="cogging-body">
    <div className="cogging-switches">
      <label><input type="checkbox" role="switch" aria-label="启用齿槽补偿" aria-checked={draft.enabled} checked={draft.enabled}
        disabled={locked || (!table.valid && !draft.enabled)} onChange={e => apply({ enabled: e.target.checked })} />
        启用补偿</label>
      <label><input type="checkbox" role="switch" aria-label="静止补偿" aria-checked={draft.static_enabled} checked={draft.static_enabled}
        disabled={locked} onChange={e => apply({ static_enabled: e.target.checked })} />
        静止补偿</label>
      <span>{draft.static_enabled ? "停稳后仍可能有保持电流" : "仅在转动时补偿"}</span>
    </div>
    <div className="cogging-parameters">
      <div>
        <div className="cogging-gain">
          <label htmlFor="knob-cogging-gain">补偿增益</label>
          {[0.5, 0.8].map(gain => <button type="button" key={gain} disabled={locked}
            aria-pressed={Math.fround(draft.gain) === Math.fround(gain)} onClick={() => apply({ gain })}>{gain} 倍</button>)}
        </div>
        <div className="cogging-slider">
          <input aria-label="补偿增益滑块" type="range" disabled={locked} min={0} max={1} step={0.01}
            value={Number.isFinite(draft.gain) ? draft.gain : device.gain}
            onChange={e => apply({ gain: Number(e.target.value) }, 150)} />
          <KnobNumberInput id="knob-cogging-gain" aria-label="补偿增益" disabled={locked} min={0} max={1} step={0.01}
            value={display(draft.gain)} onChange={gain => onEdit({ gain })} onCommit={onCommit} />
          <span>倍</span>
        </div>
      </div>
      <label htmlFor="knob-cogging-limit">补偿电流上限
        <span className="cogging-limit">
          <KnobNumberInput id="knob-cogging-limit" aria-label="补偿电流上限" disabled={locked} min={0} max={100} step={1}
            value={display(draft.current_limit * 1000)} onChange={mA => onEdit({ current_limit: mA / 1000 })} onCommit={onCommit} />
          <span>mA</span>
        </span>
      </label>
    </div>
    {error ? <p className="knob-validation" role="alert">{error}</p>
      : <p className="knob-caption">调整后实时写入。要在重启后保留，请停机并点击「保存到设备 NVS」。</p>}
    <details className="cogging-scope">
      <summary>适用模式<span>{selected === modes.length ? `全部 ${selected} 个` : `已选 ${selected} / ${modes.length}`}</span><ChevronDown size={15} /></summary>
      <div className="cogging-choices">
        <button type="button" disabled={locked} onClick={() => apply({ mode_mask: all })}>全选</button>
        <button type="button" disabled={locked || !currentBit} onClick={() => apply({ mode_mask: currentBit })}>仅当前模式</button>
        <button type="button" disabled={locked} onClick={() => apply({ mode_mask: 0 })}>清空</button>
      </div>
      <div className="cogging-modes">
        {modes.map(({ value, label }) => {
          const bit = 1 << value;
          return <label key={value} className={currentBit === bit ? "is-current" : ""}>
            <input type="checkbox" disabled={locked} checked={!!(draft.mode_mask & bit)}
              onChange={e => apply({ mode_mask: e.target.checked ? draft.mode_mask | bit : draft.mode_mask & ~bit }, 150)} />
            <span>{value} · {label}</span>
          </label>;
        })}
      </div>
    </details>
    {selected === 0 && <p className="knob-hint">尚未选择模式，补偿不会介入。</p>}
    {scanning && report ? <div className="cogging-progress">
      <div><strong>{phases[report.stage] ?? report.stage}</strong>
        <span>{report.pass} / {report.passes} 圈 · {Math.round(report.progress * 100)}% · {Math.round(report.elapsed_s)} 秒</span>
        <button className="secondary-button" type="button" onClick={onStop}>取消标定</button>
      </div>
      <progress aria-label="齿槽标定进度" max={1} value={report.progress} />
    </div> : <>
      {report && report.stage !== "not_run" && <p className={report.passed || report.cancelled ? "knob-caption" : "knob-validation"} role="status">
        {report.passed ? "最近一次齿槽标定通过。" : report.cancelled ? "最近一次齿槽标定已取消。" : `最近一次标定失败，${knobMessages[report.error] ?? report.error}。`}
        {!report.passed && table.valid && "原补偿表仍有效。"}
      </p>}
      <details className="cogging-table" open={!table.valid}>
        <summary>补偿表与空载标定<span>{table.valid && `原表峰值 ${(table.peak * 1000).toFixed(1)} mA`}</span><ChevronDown size={15} /></summary>
        {table.valid && table.speed_rms_off.every(v => v > 0) && <p className="knob-caption">
          标定时以 0.5 倍、30 mA 验证，速度误差 RMS
          {table.speed_rms_off.map((off, i) => ` ${i === 0 ? "正转" : "反转"}降低 ${(100 * (1 - table.speed_rms_on[i]! / off)).toFixed(1)}%`).join("，")}。
        </p>}
        {report && <CalibrateButton key={blocked ?? "ready"} blocked={blocked} onCalibrate={onCalibrate} />}
      </details>
    </>}
    </div>
  </details>;
}
