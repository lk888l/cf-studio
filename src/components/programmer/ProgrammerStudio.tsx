import { ArrowLeft, Cable, Cpu, ShieldCheck } from "lucide-react";
import { useState } from "react";
import { isTauriRuntime } from "../../lib/device";
import { LiquidGlass } from "../LiquidGlass";
import { FirmwarePage } from "../pages/FirmwarePage";
import "./ProgrammerStudio.css";

export function ProgrammerStudio({ onBack }: { onBack?: () => void }) {
  const [busy, setBusy] = useState(false);
  const [showGuide, setShowGuide] = useState(false);
  const desktop = isTauriRuntime();

  return (
    <main className="programmer-studio">
      <div className="programmer-workspace">
        <header className="programmer-header">
          {onBack && (
            <button type="button" className="secondary-button" disabled={busy} onClick={onBack}>
              <ArrowLeft size={16} />返回产品库
            </button>
          )}
          <span className="brand-mark" aria-hidden="true"><Cpu size={27} /></span>
          <div>
            <h1>单片机烧录器</h1>
            <p>STM32 <span>·</span> ST-Link / SWD</p>
          </div>
          <span className="programmer-mode" role="status">
            <ShieldCheck size={16} />
            {busy ? "操作中，请保持连接" : desktop ? "内置引擎 · 离线可用" : "浏览器预览"}
          </span>
          <button type="button" className="secondary-button" aria-expanded={showGuide}
            aria-controls="programmer-guide" onClick={() => setShowGuide((open) => !open)}>
            <Cable size={16} />{showGuide ? "收起接线说明" : "接线说明"}
          </button>
        </header>
        <LiquidGlass as="section" variant="panel" className="glass-card programmer-guide"
          id="programmer-guide" aria-label="ST-Link 接线说明" hidden={!showGuide}>
          <div>
            <h2>ST-Link 与目标板</h2>
            <p>目标板独立供电。按板卡原理图连接同名信号，确认电平与探针匹配。复位下连接还需要接入 NRST。</p>
            <div className="programmer-pins">
              {["GND", "SWDIO", "SWCLK", "VTref", "NRST（可选）"].map((pin) => <code key={pin}>{pin}</code>)}
            </div>
          </div>
          <div>
            <h2>连接与识别</h2>
            <p>关闭占用探针的 IDE 或 OpenOCD，插入 USB 后刷新烧录器。识别失败时可降低 SWD 频率，或接好 NRST 后勾选复位下连接。每次操作结束都会释放探针。</p>
          </div>
        </LiquidGlass>
        <FirmwarePage product="programmer" connected={false} connectionBusy={false} onBusyChange={setBusy} />
      </div>
    </main>
  );
}
