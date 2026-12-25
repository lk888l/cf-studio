import { Activity, useEffect, useRef, useState } from "react";
import {
  Activity as Pulse, AlertTriangle, ChevronRight, ArrowLeft, CircleCheck, CircleStop, CircleDot,
  Download, ListTree, Orbit, Route, Wrench,
} from "lucide-react";
import { isTauriRuntime } from "../../lib/device";
import { canConfigure, driveFeedback } from "../../lib/foc";
import { LiquidGlass } from "../LiquidGlass";
import { Maintenance, Parameters, PdoEditor } from "./Configuration";
import { MotorConnection } from "./MotorConnection";
import { MotorRotor } from "./MotorRotor";
import { MotorScope, Telemetry } from "./MotorScope";
import { DriveReadout, Operations } from "./Operations";
import type { Channel } from "./scope";
import { useMotor, type Ask } from "./useMotor";
import "./MotorStudio.css";

const pages = [
  { title: "运动台", heading: "运动控制", caption: "Motion control", icon: Pulse },
  { title: "参数字典", heading: "参数字典", caption: "Object dictionary", icon: ListTree },
  { title: "PDO 路由", heading: "PDO 路由", caption: "Process data", icon: Route },
  { title: "校准与存储", heading: "校准与存储", caption: "Maintenance", icon: Wrench },
] as const;

type Decision = {
  label: string;
  message: string;
  execute: () => void;
  session?: number;
  requiresIdle?: boolean;
};

export function MotorStudio({ onBack }: { onBack: () => void }) {
  const motor = useMotor();
  const { view, busy, recording, logged, stopping, pollError } = motor;
  const [tab, setTab] = useState(0);
  const [channel, setChannel] = useState<Channel>("velocity");
  const [scopeExpanded, setScopeExpanded] = useState(false);
  const [decision, setDecision] = useState<Decision | null>(null);
  const dialog = useRef<HTMLDialogElement>(null);
  const page = pages[tab]!;
  const desktop = isTauriRuntime();
  const active = !!view && view.phase !== "idle";
  const feedback = driveFeedback(view, pollError);
  const { stale, tone, status, detail } = feedback;
  const errors = [...new Set([motor.error, view?.error, view?.io_error, pollError].filter(Boolean))];
  const ask: Ask = (label, message, execute) => setDecision({ label, message, execute, session: view?.session });
  const askIdle: Ask = (label, message, execute) =>
    setDecision({ label, message, execute, session: view?.session, requiresIdle: true });
  const confirmDisabled = busy || decision?.session !== view?.session ||
    (decision?.requiresIdle && (Boolean(pollError) || !canConfigure(view)));

  useEffect(() => {
    if (decision) dialog.current?.showModal();
    else dialog.current?.close();
  }, [decision]);

  const leave = () => {
    const back = async () => {
      if (await motor.release()) onBack();
    };
    if (active || motor.unexported) {
      ask(active ? "停机并返回产品库" : "返回产品库",
        [active && "将先停机并释放 CAN 通道。", motor.unexported && "未导出的录制数据会丢失。"].filter(Boolean).join(""),
        () => void back());
    } else void back();
  };
  const stopOutput = () => {
    setDecision(null);
    void motor.stop();
  };
  const stopButton = (
    <button type="button" className="stop-button motor-stop" data-active={active || tone === "fault"}
      disabled={!view || stopping || view.reset} onClick={stopOutput}>
      <CircleStop size={18} />{stopping ? "正在关桥…" : "立即关桥"}
    </button>
  );
  const config = { view, busy: busy || !!pollError, run: motor.run };
  const logControls = (
    <div className="motor-log" data-recording={recording}>
      <span>{recording && "录制中 · "}{logged.toLocaleString()} 个样本</span>
      <button type="button" className="secondary-button" disabled={!recording && (!view || view.reset)}
        onClick={() => {
          if (!recording && motor.unexported) {
            ask("重新录制", "未导出的样本会被替换。如需保留，请先导出 CSV。", motor.toggleLog);
          } else motor.toggleLog();
        }}>
        {recording ? <CircleStop size={16} /> : <CircleDot size={16} />}
        {recording ? "停止录制" : logged ? "重新录制" : "开始录制"}
      </button>
      <button type="button" className="secondary-button" disabled={!logged} onClick={motor.exportLog}>
        <Download size={15} />导出 CSV
      </button>
    </div>
  );

  return (
    <div className="motor-studio" data-scope-expanded={scopeExpanded}>
      <LiquidGlass as="aside" className="motor-sidebar glass-panel">
        <button type="button" className="motor-back" disabled={busy} onClick={leave}>
          <ArrowLeft size={16} />返回产品库
        </button>
        <div className="motor-brand">
          <span className="brand-mark"><Orbit size={27} /></span>
          <div><strong>G431</strong><small>无刷电机驱动台</small></div>
        </div>
        <span className="motor-nav-title">工作空间</span>
        <nav aria-label="驱动台功能">
          {pages.map(({ title, icon: Icon }, index) => (
            <button type="button" key={title} aria-current={tab === index ? "page" : undefined}
              onClick={() => { setTab(index); window.scrollTo(0, 0); }}>
              <Icon size={18} /><span>{title}</span>{tab === index && <ChevronRight size={14} />}
            </button>
          ))}
        </nav>
        <MotorRotor position={view?.feedback.position} stale={stale} />
        <div className="motor-device" data-tone={tone}>
          <i />
          <div>
            <strong>{view ? `can${view.link.channel} · 节点 ${view.link.node}` : "USB-CAN FD"}</strong>
            <span>{detail}</span>
          </div>
        </div>
      </LiquidGlass>

      <main className="motor-main">
        <LiquidGlass as="header" className="motor-head glass-panel">
          <div className="motor-breadcrumb">
            <span>设备控制中心</span><ChevronRight size={14} />G431<ChevronRight size={14} />
            <strong>{scopeExpanded ? "反馈示波" : page.title}</strong>
          </div>
          {logControls}
          <div className="motor-status" role="status" data-tone={tone}>
            <i />{status}
          </div>
          {stopButton}
        </LiquidGlass>
        <div className="motor-content">
          <div className="motor-page-heading">
            <div>
              <span className="section-kicker">{page.caption}</span>
              <h1>{page.heading}</h1>
            </div>
            {logControls}
          </div>
          <MotorConnection motor={motor} ask={ask} />
          <div className="motor-feedback">
            {errors.length > 0 ? (
              <p className="inline-error" role="alert"><AlertTriangle size={16} />{errors.join(" · ")}</p>
            ) : view?.reset ? (
              <p className="readonly-banner" role="status">请断开连接，按已保存的节点 ID 和速率重新连接。</p>
            ) : motor.notice && tone !== "fault" ? (
              <p className="motor-notice" role="status"><CircleCheck size={14} />{motor.notice}</p>
            ) : !view ? (
              <p>{desktop ? "连接仅读取节点身份和反馈，不会使能电机。" : "浏览器仅供预览，连接 USB-CAN FD 设备请使用桌面版。"}</p>
            ) : (
              <p>{detail}
                {view.phase === "unconfirmed" && "，请重试关桥。仅在物理断电后可强制释放通道。"}
              </p>
            )}
          </div>
          <Activity mode={tab === 0 ? "visible" : "hidden"}>
            <div className="motor-motion">
              <Telemetry channel={channel} onChannelChange={setChannel} feedback={view?.feedback} stale={stale} />
              <div className="motor-workbench">
                <MotorScope key={view?.session ?? "offline"} points={motor.points} stale={stale}
                  channel={channel} onChannelChange={setChannel}
                  expanded={scopeExpanded} onExpandedChange={setScopeExpanded} />
                <Operations {...config} feedback={feedback} />
              </div>
              <DriveReadout view={view} />
            </div>
          </Activity>
          <div className="motor-config" key={view?.session ?? "offline"}>
            {tab === 1 && <Parameters {...config} ask={askIdle} />}
            {tab === 2 && <PdoEditor {...config} />}
            {tab === 3 && <Maintenance {...config} ask={askIdle} />}
          </div>
        </div>
      </main>

      <dialog className="confirm-dialog motor-dialog" ref={dialog} onCancel={() => setDecision(null)}
        aria-labelledby="motor-confirm-title" aria-describedby="motor-confirm-message">
        <div className="confirm-dialog__head">
          <span className="confirm-dialog__icon is-warning"><AlertTriangle size={20} /></span>
          <div>
            <h2 id="motor-confirm-title">确认{decision?.label}？</h2>
            <p id="motor-confirm-message">{decision?.message}</p>
          </div>
        </div>
        <div className="confirm-dialog__actions">
          <button type="button" className="secondary-button" onClick={() => setDecision(null)}>取消</button>
          {active && stopButton}
          <button type="button" className="primary-button" disabled={confirmDisabled}
            onClick={() => {
              if (!confirmDisabled) decision?.execute();
              setDecision(null);
            }}>
            {decision?.label}
          </button>
        </div>
      </dialog>
    </div>
  );
}
