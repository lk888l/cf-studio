import { Cable, LoaderCircle, Radio, Unplug, X } from "lucide-react";
import { useState } from "react";
import { isTauriRuntime } from "../../lib/device";
import { defaultLink, type Discovery, foc, hex, type Link } from "../../lib/foc";
import { LiquidGlass } from "../LiquidGlass";
import type { Ask, useMotor } from "./useMotor";

const rates = [
  ["nominal", "仲裁段速率", [125000, 250000, 500000, 1000000]],
  ["data", "数据段速率", [1000000, 2000000, 4000000, 5000000, 8000000]],
] as const;

const rateLabel = (rate: number) => rate >= 1000000 ? `${rate / 1000000} Mbit/s` : `${rate / 1000} kbit/s`;

type Connection = Pick<ReturnType<typeof useMotor>, "view" | "busy" | "perform" | "connect" | "release">;

export function MotorConnection({ motor, ask }: { motor: Connection; ask: Ask }) {
  const { view, busy } = motor;
  const [draft, setDraft] = useState<Link>(defaultLink);
  const [discovery, setDiscovery] = useState<Discovery | null>(null);
  const [listening, setListening] = useState(false);
  const link = view?.link ?? draft;
  const valid = Number.isInteger(link.node) && link.node >= 1 && link.node <= 127;
  const canConnect = !busy && isTauriRuntime() && valid;
  const change = (patch: Partial<Link>) => {
    setDraft((old) => ({ ...old, ...patch }));
    if (patch.node === undefined) setDiscovery(null);
  };
  const listen = async () => {
    setDiscovery(null);
    setListening(true);
    const result = await motor.perform(() => foc.listen(link));
    if (result) setDiscovery(result);
    setListening(false);
  };

  return (
    <LiquidGlass as="section" className="motor-connection glass-panel" aria-label="总线接入">
      <div className="motor-link-icon"><Cable size={21} /><strong>USB-CAN FD</strong></div>
      <fieldset disabled={!!view || busy} aria-label="CAN FD 连接参数">
        <label>
          适配器通道
          <select value={link.channel} onChange={(event) => change({ channel: Number(event.target.value) })}>
            {[0, 1, 2, 3].map((channel) => (
              <option key={channel} value={channel}>gs_usb · can{channel}</option>
            ))}
          </select>
        </label>
        <label>
          节点 ID
          <input type="number" min={1} max={127} aria-invalid={!valid} value={link.node || ""}
            onChange={(event) => change({ node: Number(event.target.value) })} />
        </label>
        {rates.map(([key, name, options]) => (
          <label key={key}>
            {name}
            <select value={link[key]} onChange={(event) => change({ [key]: Number(event.target.value) })}>
              {options.map((rate) => <option key={rate} value={rate}>{rateLabel(rate)}</option>)}
            </select>
          </label>
        ))}
      </fieldset>
      <div className="motor-buttons">
        {view ? (
          <>
            {view.phase === "unconfirmed" && (
              <button type="button" className="danger-button" disabled={busy}
                onClick={() => ask("强制释放通道",
                  "请先在现场切断电机功率电源。强制释放不会恢复未完成的 RAM 映射。",
                  () => void motor.release(true))}>
                已断电，强制释放
              </button>
            )}
            <button type="button" className="secondary-button" disabled={busy} onClick={() => void motor.release()}>
              <Unplug size={16} />{view.phase === "idle" ? "断开连接" : "停机并断开"}
            </button>
          </>
        ) : (
          <>
            <button type="button" className="secondary-button" disabled={!canConnect} onClick={() => void listen()}>
              {listening ? <LoaderCircle size={15} className="spin" /> : <Radio size={15} />}
              {listening ? "监听中…" : "被动监听 2 s"}
            </button>
            <button type="button" className="primary-button" disabled={!canConnect}
              title="只读取节点身份和反馈，不使能电机"
              onClick={() => { setDiscovery(null); void motor.connect(link); }}>
              {busy && !listening ? <LoaderCircle size={15} className="spin" /> : <Cable size={16} />}
              {busy && !listening ? "连接中…" : "读取并连接"}
            </button>
          </>
        )}
      </div>
      {!valid && <p className="motor-warn">节点 ID 请输入 1 到 127 的整数。</p>}
      {discovery && !view && (
        <div className="motor-discovery">
          <div className="motor-buttons">
            <strong>监听结果</strong>
            {discovery.nodes.map(([node, state]) => (
              <button type="button" key={node} className="small-action" aria-pressed={node === link.node}
                onClick={() => change({ node })}>
                节点 {node} · 心跳 0x{hex(state, 2)}
              </button>
            ))}
            <button type="button" className="icon-button" aria-label="关闭监听结果" onClick={() => setDiscovery(null)}>
              <X size={15} />
            </button>
          </div>
          <p>{discovery.ids.length
            ? `观测 ID　${discovery.ids.map((id) => hex(id, 3)).join(" / ")}`
            : "未观测到帧，请检查节点和总线速率。"}</p>
          {discovery.health && <p>{discovery.health}</p>}
        </div>
      )}
    </LiquidGlass>
  );
}
