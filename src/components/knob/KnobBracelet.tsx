import { ChevronLeft, ChevronRight, Maximize2, Palette, Pin, PinOff, RotateCcw, Sparkles, X } from "lucide-react";
import {
  useCallback, useEffect, useRef, useState, type CSSProperties, type MouseEvent, type PointerEvent,
} from "react";
import { commands } from "../../bindings";
import { isTauriRuntime } from "../../lib/device";
import {
  braceletChannel,
  braceletDelta,
  braceletPresetsFor,
  braceletPreview,
  braceletThemeTokens,
  DEFAULT_BRACELET_APPEARANCE,
  loadBraceletAppearance,
  normalizeHexColor,
  saveBraceletAppearance,
  switchBraceletMaterial,
  turn,
  type BraceletAppearance,
  type BraceletFrame,
  type BraceletMaterial,
  type BraceletMessage,
} from "../../lib/knob-bracelet";
import { createBraceletScene } from "./bracelet-scene";
import "./KnobBracelet.css";

function statusText(frame: BraceletFrame | null) {
  if (!frame) return "等待旋钮数据";
  switch (frame.state) {
    case "preview": return "离线预览";
    case "snapshot": return "已断开 · 上次快照";
    case "fault": return "故障停机";
    case "active": return frame.paused ? "高速静音 · 仍在计数" : "实时联动";
    case "idle": return "已停机 · 跟随角度";
    default: return "校准中 · 请松开旋钮";
  }
}

export interface KnobBraceletStylePanelProps {
  appearance: BraceletAppearance;
  onSelectMaterial: (material: BraceletMaterial) => void;
  onSelectColor: (color: string) => void;
  onReset: () => void;
  onClose: () => void;
}

export function KnobBraceletStylePanel({
  appearance,
  onSelectMaterial,
  onSelectColor,
  onReset,
  onClose,
}: KnobBraceletStylePanelProps) {
  const presets = braceletPresetsFor(appearance.material);
  const activePreset = presets.find(preset => preset.color === appearance.color);
  const isDefault = appearance.material === DEFAULT_BRACELET_APPEARANCE.material
    && appearance.color === DEFAULT_BRACELET_APPEARANCE.color;

  return <section id="bracelet-style-panel" className="bracelet-style-panel" aria-label="手串材质与颜色">
    <div className="bracelet-style-head">
      <h2>材质与颜色</h2>
      <button type="button" className="bracelet-style-close" aria-label="关闭材质与颜色面板" onClick={onClose}>
        <X size={13} />
      </button>
    </div>
    <div className="bracelet-style-section">
      <div className="bracelet-style-label">
        <span>材质</span>
        <small>{appearance.material === "wood" ? "天然木纹" : "温润玉石"}</small>
      </div>
      <fieldset className="bracelet-material-group" aria-label="手串材质">
        <button
          type="button"
          className={appearance.material === "jade" ? "is-active" : ""}
          aria-pressed={appearance.material === "jade"}
          onClick={() => onSelectMaterial("jade")}
        >玉石</button>
        <button
          type="button"
          className={appearance.material === "wood" ? "is-active" : ""}
          aria-pressed={appearance.material === "wood"}
          onClick={() => onSelectMaterial("wood")}
        >木质</button>
      </fieldset>
    </div>
    <div className="bracelet-style-section">
      <div className="bracelet-style-label">
        <span>预设色板</span>
        <small>{activePreset?.name ?? "自定义"}</small>
      </div>
      <div className="bracelet-preset-grid">
        {presets.map(preset => {
          const selected = appearance.color === preset.color;
          return <button
            key={preset.id}
            type="button"
            className={`bracelet-preset-swatch is-${preset.material}${selected ? " is-selected" : ""}`}
            style={{ "--swatch": preset.color } as CSSProperties}
            aria-label={`${preset.name}（${preset.material === "wood" ? "木质" : "玉石"}）`}
            aria-pressed={selected}
            title={preset.name}
            onClick={() => onSelectColor(preset.color)}
          ><span className="bracelet-preset-bead" aria-hidden="true" /></button>;
        })}
      </div>
    </div>
    <div className="bracelet-style-section">
      <div className="bracelet-style-label">
        <span>自定义颜色</span>
        <code>{appearance.color.toUpperCase()}</code>
      </div>
      <div className="bracelet-custom-color">
        <label className="bracelet-color-picker">
          <input
            type="color"
            aria-label="自定义手串颜色"
            value={appearance.color}
            onChange={event => onSelectColor(normalizeHexColor(event.target.value, appearance.color))}
          />
          <span>取色器</span>
        </label>
        <button
          type="button"
          className="bracelet-style-reset"
          disabled={isDefault}
          title="恢复默认翡翠玉石"
          onClick={onReset}
        ><RotateCcw size={12} />恢复默认</button>
      </div>
    </div>
  </section>;
}

export function KnobBracelet({ channelId }: { channelId: number | null }) {
  const stage = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const scene = useRef<ReturnType<typeof createBraceletScene> | null>(null);
  const latest = useRef<BraceletFrame | null>(null);
  const reduced = useRef(false);
  const [frame, setFrame] = useState<BraceletFrame | null>(null);
  const [total, setTotal] = useState(0);
  const [petMode, setPetMode] = useState(false);
  const [alwaysOnTop, setAlwaysOnTop] = useState(false);
  const [modeBusy, setModeBusy] = useState(false);
  const [petMenuOpen, setPetMenuOpen] = useState(false);
  const [appearance, setAppearance] = useState<BraceletAppearance>(() => loadBraceletAppearance());
  const [styleOpen, setStyleOpen] = useState(false);
  const drag = useRef<{ id: number; angle: number } | null>(null);
  const autoPinned = useRef(false);
  const petModeRef = useRef(false);
  const alwaysOnTopRef = useRef(false);
  const modeBusyRef = useRef(false);
  const styleOpenRef = useRef(false);
  const appearanceRef = useRef(appearance);
  const desktop = isTauriRuntime();

  petModeRef.current = petMode;
  alwaysOnTopRef.current = alwaysOnTop;
  modeBusyRef.current = modeBusy;
  styleOpenRef.current = styleOpen;
  appearanceRef.current = appearance;

  const show = useCallback((next: BraceletFrame) => {
    const previous = latest.current;
    const delta = braceletDelta(previous, next);
    if (previous?.state === "preview" && next.state !== "preview") setTotal(0);
    else if (delta) setTotal(value => value + Math.abs(delta));
    if (next.state !== "preview") drag.current = null;
    latest.current = next;
    setFrame(next);
    scene.current?.update(next, delta, reduced.current);
  }, []);

  const nudge = useCallback((direction: number) => {
    const current = latest.current;
    if (current?.state === "preview") show(braceletPreview((current.position + direction) * current.pitch, current.pitch));
  }, [show]);

  const applyWindowMode = useCallback(async (nextPet: boolean, nextTop: boolean) => {
    if (modeBusyRef.current) return;
    const box = nextPet && !petModeRef.current ? stage.current?.getBoundingClientRect() : undefined;
    if (!desktop) {
      setPetMode(nextPet);
      setAlwaysOnTop(nextTop);
      if (nextPet) setStyleOpen(false);
      else setPetMenuOpen(false);
      return;
    }
    setModeBusy(true);
    try {
      const applied = await commands.knobBraceletSetMode({
        petMode: nextPet,
        alwaysOnTop: nextTop,
        stageX: box ? box.left : null,
        stageY: box ? box.top : null,
        stageSize: box ? box.width : null,
      });
      setPetMode(applied.petMode);
      setAlwaysOnTop(applied.alwaysOnTop);
      if (applied.petMode) setStyleOpen(false);
      else setPetMenuOpen(false);
    } catch {
      // Keep the current state if the native window declined the transition.
    } finally {
      setModeBusy(false);
    }
  }, [desktop]);

  const enterPetMode = useCallback(() => {
    autoPinned.current = !alwaysOnTopRef.current;
    setStyleOpen(false);
    void applyWindowMode(true, true);
  }, [applyWindowMode]);

  const exitPetMode = useCallback(() => {
    const nextTop = autoPinned.current ? false : alwaysOnTopRef.current;
    autoPinned.current = false;
    setPetMenuOpen(false);
    void applyWindowMode(false, nextTop);
  }, [applyWindowMode]);

  const toggleAlwaysOnTop = useCallback(() => {
    autoPinned.current = false;
    void applyWindowMode(petModeRef.current, !alwaysOnTopRef.current);
  }, [applyWindowMode]);

  const closeWindow = useCallback(() => {
    if (desktop) void commands.knobBraceletClose().catch(() => undefined);
    else window.close();
  }, [desktop]);

  const startWindowDrag = useCallback(() => {
    if (desktop) void commands.knobBraceletStartDragging().catch(() => undefined);
  }, [desktop]);

  const selectMaterial = useCallback((material: BraceletMaterial) => {
    setAppearance(current => switchBraceletMaterial(current, material));
  }, []);

  const selectColor = useCallback((color: string) => {
    setAppearance(current => ({ ...current, color: normalizeHexColor(color, current.color) }));
  }, []);

  const resetAppearance = useCallback(() => {
    setAppearance({ ...DEFAULT_BRACELET_APPEARANCE });
  }, []);

  useEffect(() => {
    document.documentElement.classList.toggle("is-pet-mode", petMode);
    return () => { document.documentElement.classList.remove("is-pet-mode"); };
  }, [petMode]);

  useEffect(() => {
    saveBraceletAppearance(appearance);
    scene.current?.setAppearance(appearance);
  }, [appearance]);

  useEffect(() => {
    const drawing = createBraceletScene(canvas.current!, appearanceRef.current);
    scene.current = drawing;
    const channel = channelId === null ? null : new BroadcastChannel(braceletChannel(channelId));
    let pollTimer: number | null = null;
    if (channel) {
      channel.onmessage = ({ data }: MessageEvent<BraceletMessage>) => {
        reduced.current = data.reducedMotion;
        show(data.frame);
      };
      channel.postMessage("ready");
      // Keep real-time motor polling responsive even while the main studio window is minimized.
      pollTimer = window.setInterval(() => {
        if (document.visibilityState === "visible" && latest.current?.state !== "preview") {
          channel.postMessage("poll");
        }
      }, 100);
    } else {
      show(braceletPreview(0));
    }
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        if (styleOpenRef.current) {
          event.preventDefault();
          setStyleOpen(false);
          return;
        }
        if (petModeRef.current) {
          event.preventDefault();
          exitPetMode();
          return;
        }
      }
      if (event.target instanceof HTMLInputElement) return;
      if (latest.current?.state !== "preview" || event.altKey || event.ctrlKey || event.metaKey) return;
      if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
        event.preventDefault();
        nudge(event.key === "ArrowLeft" ? -1 : 1);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      if (pollTimer !== null) window.clearInterval(pollTimer);
      channel?.close();
      drawing.dispose();
      scene.current = null;
      window.removeEventListener("keydown", onKey);
    };
  }, [channelId, exitPetMode, nudge, show]);

  function pointerAngle(event: PointerEvent<HTMLCanvasElement>) {
    const box = event.currentTarget.getBoundingClientRect();
    return Math.atan2(event.clientY - box.top - box.height / 2, event.clientX - box.left - box.width / 2);
  }
  function pointerRadiusRatio(event: PointerEvent<HTMLCanvasElement>) {
    const box = event.currentTarget.getBoundingClientRect();
    const half = Math.min(box.width, box.height) / 2;
    if (!half) return 1;
    return Math.hypot(event.clientX - box.left - box.width / 2, event.clientY - box.top - box.height / 2) / half;
  }
  function startDrag(event: PointerEvent<HTMLCanvasElement>) {
    if (event.button !== 0 || !event.isPrimary) return;
    const isPreview = latest.current?.state === "preview";
    if (petMode) {
      if (!isPreview || pointerRadiusRatio(event) <= 0.58) {
        event.preventDefault();
        startWindowDrag();
        return;
      }
    }
    if (!isPreview) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = { id: event.pointerId, angle: pointerAngle(event) };
  }
  function move(event: PointerEvent<HTMLCanvasElement>) {
    const current = latest.current;
    if (drag.current?.id !== event.pointerId || current?.state !== "preview") return;
    const angle = pointerAngle(event);
    const delta = angle - drag.current.angle;
    drag.current.angle = angle;
    const radians = Math.atan2(Math.sin(delta), Math.cos(delta));
    show(braceletPreview(current.angle + radians / turn * current.count * current.pitch, current.pitch));
  }
  function handleHudPointerDown(event: PointerEvent<HTMLDivElement>) {
    if (!petMode || event.button !== 0 || !event.isPrimary) return;
    if (event.target instanceof Element && event.target.closest("button")) return;
    event.preventDefault();
    startWindowDrag();
  }
  function handleContextMenu(event: MouseEvent<HTMLElement>) {
    if (!petMode) return;
    event.preventDefault();
    setPetMenuOpen(open => !open);
  }

  const preview = frame?.state === "preview";
  const active = frame?.state === "active";
  const theme = braceletThemeTokens(appearance);
  const themeStyle = {
    "--bg-glow-1": theme.glowPrimary,
    "--bg-glow-2": theme.glowSecondary,
    "--bg-start": theme.bgStart,
    "--bg-end": theme.bgEnd,
    "--panel-bg": theme.panelBg,
    "--stage-core": theme.stageCore,
    "--stage-rim": theme.stageRim,
  } as CSSProperties;
  const beadUnit = appearance.material === "wood" ? "木珠" : "玉珠";

  return <main
    className={`bracelet${petMode ? " is-pet" : ""}${petMenuOpen ? " is-menu-open" : ""}`}
    data-state={frame?.state}
    data-material={appearance.material}
    style={themeStyle}
    onContextMenu={handleContextMenu}
    onPointerLeave={() => { if (petMenuOpen) setPetMenuOpen(false); }}
  >
    {!petMode && <header>
      <h1>
        <svg width="32" height="32" viewBox="0 0 36 36" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinejoin="round" aria-hidden="true">
          <path d="M18 29C7 20 14 10 18 6c4 4 11 14 0 23ZM18 29C7 29 4 20 3 13c6 1 11 5 15 16Zm0 0c11 0 14-9 15-16-6 1-11 5-15 16Z" />
          <path d="M9 15 8 9l6 3m13 3 1-6-6 3M11 31h14" />
        </svg>
        电子手串
      </h1>
      <div className="bracelet-controls">
        <span className="bracelet-status" role="status" title={statusText(frame)}><span>{statusText(frame)}</span></span>
        <button
          type="button"
          className={`bracelet-tool bracelet-style-trigger${styleOpen ? " is-active" : ""}`}
          aria-expanded={styleOpen}
          aria-controls="bracelet-style-panel"
          aria-label="修改手串材质与颜色"
          title="修改手串材质与颜色"
          onClick={() => setStyleOpen(open => !open)}
        >
          <span className="bracelet-swatch-dot" style={{ backgroundColor: appearance.color }} aria-hidden="true" />
          <Palette size={14} />
          <span>外观</span>
        </button>
        {desktop && <button
          type="button"
          className={`bracelet-tool${alwaysOnTop ? " is-active" : ""}`}
          aria-pressed={alwaysOnTop}
          aria-label={alwaysOnTop ? "取消置顶" : "置顶于桌面"}
          title={alwaysOnTop ? "取消置顶" : "置顶于桌面"}
          disabled={modeBusy}
          onClick={toggleAlwaysOnTop}
        >{alwaysOnTop ? <Pin size={14} /> : <PinOff size={14} />}</button>}
        <button
          type="button"
          className="bracelet-tool bracelet-pet-trigger"
          aria-label="开启桌宠模式"
          title="开启桌宠模式（隐藏背景并按当前大小置顶）"
          disabled={modeBusy}
          onClick={enterPetMode}
        ><Sparkles size={14} /><span>桌宠</span></button>
      </div>
    </header>}
    {!petMode && styleOpen && <KnobBraceletStylePanel
      appearance={appearance}
      onSelectMaterial={selectMaterial}
      onSelectColor={selectColor}
      onReset={resetAppearance}
      onClose={() => setStyleOpen(false)}
    />}
    <div ref={stage} className="bracelet-stage">
      <canvas ref={canvas} role="img" aria-label={frame ? `${frame.count} 颗${beadUnit}，当前挡位 ${frame.position}` : "等待旋钮数据"}
        onPointerDown={startDrag} onPointerMove={move} onLostPointerCapture={() => { drag.current = null; }} />
      {petMode ? <div className="bracelet-pet-hud" onPointerDown={handleHudPointerDown}>
        <div className="bracelet-pet-readout" title={`${statusText(frame)}${frame ? ` · 挡位 ${frame.position}` : ""}`}>
          <i className="bracelet-pet-dot" aria-hidden="true" />
          <strong className={total >= 10000 ? "is-long" : ""}>{total}</strong>
        </div>
        <div className="bracelet-pet-actions">
          <button type="button" aria-label="退出桌宠模式" title="退出桌宠模式（恢复可缩放窗口 / Esc）" disabled={modeBusy} onClick={exitPetMode}><Maximize2 size={13} /></button>
          {desktop && <button type="button" className={alwaysOnTop ? "is-active" : ""} aria-pressed={alwaysOnTop} aria-label={alwaysOnTop ? "取消置顶" : "置顶于桌面"} title={alwaysOnTop ? "取消置顶" : "置顶于桌面"} disabled={modeBusy} onClick={toggleAlwaysOnTop}>{alwaysOnTop ? <Pin size={13} /> : <PinOff size={13} />}</button>}
          <button type="button" aria-label="计数清零" title="仅清零窗口计数" disabled={!total} onClick={() => setTotal(0)}><RotateCcw size={13} /></button>
          <button type="button" aria-label="关闭手串窗口" title="关闭电子手串" onClick={closeWindow}><X size={13} /></button>
        </div>
      </div> : <div className="bracelet-counter">
        <span>本次拨珠</span>
        <strong className={total >= 10000 ? "is-long" : ""}>{total}</strong>
        <span>{frame ? `${Math.floor(total / frame.count)} 圈 · 每圈 ${frame.count} 颗` : "—"}</span>
        <button type="button" title="仅清零窗口计数" onClick={() => setTotal(0)} disabled={!total}><RotateCcw size={14} />计数清零</button>
      </div>}
    </div>
    {!petMode && <footer>
      {preview ? <div className="bracelet-try">
        <button type="button" aria-label="反向拨一颗" onClick={() => nudge(-1)}><ChevronLeft size={21} /></button>
        <div><strong>挡位 {frame.position}</strong><p>拖动手串，或按 ← → 试拨</p></div>
        <button type="button" aria-label="正向拨一颗" onClick={() => nudge(1)}><ChevronRight size={21} /></button>
      </div> : <dl>
        <div><dt>当前挡位</dt><dd>{frame?.position ?? "—"}</dd></div>
        <div><dt>机械角度</dt><dd>{frame ? (frame.angle * 360 / turn).toFixed(1) : "—"}<small>°</small></dd></div>
        <div><dt>转速</dt><dd>{active || frame?.state === "idle" ? frame.velocity.toFixed(2) : "—"}<small> rad/s</small></dd></div>
      </dl>}
    </footer>}
  </main>;
}
