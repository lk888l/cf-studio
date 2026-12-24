import {
  ArrowDown,
  Braces,
  CircleStop,
  Clipboard,
  Eraser,
  Pause,
  Play,
  RadioTower,
  Search,
  Send,
  TerminalSquare,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";

import { isRemoteConnection } from "../../lib/connection";
import { commandByteLength, isReadOnlyFirmwareCommand, validateFirmwareCommand } from "../../lib/protocol";
import type { ConnectionSnapshot, ConsoleDirection, ConsoleEntry } from "../../types";
import { LiquidGlass } from "../LiquidGlass";
import { toast } from "../ToastHost";

type ConsoleFilter = "all" | ConsoleDirection;

interface DiagnosticsPageProps {
  connection: ConnectionSnapshot;
  entries: readonly ConsoleEntry[];
  telemetryEnabled: boolean;
  writesUnlocked: boolean;
  onSend: (command: string) => Promise<void>;
  onTelemetryChange: (enabled: boolean) => Promise<void>;
  onClear: () => void;
  onConnectionOpen: () => void;
}

const quickCommands = ["legheight 44.5", "anglebias 12.6", "anglepid -i 0.000", "rollpid -p 0.00"];

const directionLabel: Record<ConsoleDirection, string> = {
  rx: "RX",
  tx: "TX",
  system: "SYS",
};

export function DiagnosticsPage({
  connection,
  entries,
  telemetryEnabled,
  writesUnlocked,
  onSend,
  onTelemetryChange,
  onClear,
  onConnectionOpen,
}: DiagnosticsPageProps) {
  const [filter, setFilter] = useState<ConsoleFilter>("all");
  const [query, setQuery] = useState("");
  const [command, setCommand] = useState("");
  const [history, setHistory] = useState<string[]>([]);
  const [historyIndex, setHistoryIndex] = useState<number | null>(null);
  const [autoScroll, setAutoScroll] = useState(true);
  const [busy, setBusy] = useState(false);
  const scrollRef = useRef<HTMLDivElement>(null);
  const connected = connection.mode !== "disconnected";
  const remote = isRemoteConnection(connection);
  const validation = command ? validateFirmwareCommand(command, connection.connectionTarget ?? "robot") : null;
  const commandAllowed = writesUnlocked || isReadOnlyFirmwareCommand(command);
  const visibleEntries = useMemo(() => entries.filter((entry) => {
    if (filter !== "all" && entry.direction !== filter) return false;
    return !query || entry.text.toLowerCase().includes(query.toLowerCase());
  }), [entries, filter, query]);

  useEffect(() => {
    if (!autoScroll) return;
    const element = scrollRef.current;
    void visibleEntries.length;
    if (element) element.scrollTop = element.scrollHeight;
  }, [autoScroll, visibleEntries.length]);

  const handleConsoleScroll = (): void => {
    const element = scrollRef.current;
    if (!element) return;
    const atBottom = element.scrollHeight - element.scrollTop - element.clientHeight <= 24;
    if (!atBottom && autoScroll) setAutoScroll(false);
    else if (atBottom && !autoScroll) setAutoScroll(true);
  };

  const scrollToBottom = (): void => {
    setAutoScroll(true);
    const element = scrollRef.current;
    if (element) element.scrollTop = element.scrollHeight;
  };

  const send = async (value = command): Promise<void> => {
    if (!connected || busy) return;
    if (!writesUnlocked && !isReadOnlyFirmwareCommand(value)) {
      toast.warning("只读连接仅允许查询 uid、autoleg status 和 rollbias。");
      return;
    }
    const error = validateFirmwareCommand(value, connection.connectionTarget ?? "robot");
    if (error) {
      toast.error(error);
      return;
    }
    const trimmed = value.trim();
    setBusy(true);
    try {
      await onSend(trimmed);
      setHistory((prev) => (prev[prev.length - 1] === trimmed ? prev : [...prev.slice(-39), trimmed]));
      setHistoryIndex(null);
      setCommand("");
      if (trimmed === "save") {
        toast.success(connection.mode === "mock"
          ? "已收到 Mock 保存回执；未写入真实设备。"
          : "已收到固件保存确认；写入或未变化的结果详见 RX 回执。");
      } else if (remote) {
        toast.info("已写入遥控器串口；小车是否收到或执行需现场确认。");
      }
    } catch (reason) {
      toast.error(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setBusy(false);
    }
  };

  const handleComposerKeyDown = (event: KeyboardEvent<HTMLInputElement>): void => {
    if (!history.length) return;
    if (event.key === "ArrowUp") {
      event.preventDefault();
      const nextIndex = historyIndex === null ? history.length - 1 : Math.max(0, historyIndex - 1);
      setHistoryIndex(nextIndex);
      setCommand(history[nextIndex] ?? "");
    } else if (event.key === "ArrowDown") {
      if (historyIndex === null) return;
      event.preventDefault();
      if (historyIndex >= history.length - 1) {
        setHistoryIndex(null);
        setCommand("");
      } else {
        const nextIndex = historyIndex + 1;
        setHistoryIndex(nextIndex);
        setCommand(history[nextIndex] ?? "");
      }
    }
  };

  const toggleTelemetry = async (): Promise<void> => {
    if (!connected || remote || busy) return;
    setBusy(true);
    try {
      await onTelemetryChange(!telemetryEnabled);
      toast.info(`已请求${telemetryEnabled ? "停止" : "开启"} IMU + RPM 遥测；Legacy 固件不返回 ACK。`);
    } catch (reason) {
      toast.error(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setBusy(false);
    }
  };

  const copyConsole = async (): Promise<void> => {
    const text = visibleEntries.map((entry) => `${new Date(entry.timestamp).toISOString()} ${directionLabel[entry.direction]} ${entry.text}`).join("\n");
    try {
      await navigator.clipboard.writeText(text);
      toast.success("当前筛选结果已复制到剪贴板。");
    } catch {
      toast.error("复制失败，请检查剪贴板权限后重试。");
    }
  };

  return (
    <div className="page-stack diagnostics-page">
      <section className="page-heading">
        <div><h1>诊断终端</h1><p>{remote ? "查看遥控器串口日志，并无线下发单条参数命令。" : "查看串口日志，并发送安全白名单内的单条 ASCII 命令。"}</p></div>
        <button className={connected ? "connection-button is-online" : "connection-button"} type="button" onClick={onConnectionOpen}><span className="status-orb" /><div><small>{remote ? "REMOTE SERIAL OPEN" : connected ? "CONNECTED" : "OFFLINE"}</small><strong>{connection.label}</strong></div></button>
      </section>

      {remote && <div className="inline-notice"><RadioTower size={18} /><span>TX 表示电脑已写入遥控器串口。遥控器的无线投递日志也不代表小车执行确认；当前桥接不提供小车遥测、参数回读或运动控制。</span></div>}

      <div className="diagnostics-layout">
        <section className="terminal-card glass-card">
          <header className="terminal-toolbar">
            <div className="terminal-title"><TerminalSquare size={19} /><span><strong>Serial console</strong><small>{visibleEntries.length} / {entries.length} lines</small></span></div>
            <div className="console-filters">
              {(["all", "rx", "tx", "system"] as const).map((item) => <button key={item} type="button" className={filter === item ? "is-active" : ""} onClick={() => setFilter(item)}>{item === "all" ? "全部" : directionLabel[item]}</button>)}
            </div>
            <div className="console-search"><Search size={15} aria-hidden="true" /><input aria-label="过滤日志" value={query} placeholder="过滤日志" onChange={(event) => setQuery(event.target.value)} /></div>
            <button
              className="icon-button"
              type="button"
              aria-label={autoScroll ? "暂停自动滚动" : "恢复自动滚动"}
              title={autoScroll ? "暂停自动滚动" : "恢复自动滚动"}
              onClick={() => { if (autoScroll) setAutoScroll(false); else scrollToBottom(); }}
            >
              {autoScroll ? <Pause size={16} /> : <Play size={16} />}
            </button>
            <button className="icon-button" type="button" aria-label="复制日志" title="复制日志" onClick={() => void copyConsole()}><Clipboard size={17} /></button>
            <button className="icon-button" type="button" aria-label="清空日志" title="清空日志" onClick={onClear}><Eraser size={17} /></button>
          </header>

          <div className="console-stage">
            <div className="console-window" ref={scrollRef} role="log" aria-live="polite" onScroll={handleConsoleScroll}>
              {visibleEntries.map((entry) => (
                <div className={`console-line is-${entry.direction}`} key={entry.id}><time>{new Date(entry.timestamp).toLocaleTimeString("zh-CN", { hour12: false })}</time><b>{directionLabel[entry.direction]}</b><code>{entry.text}</code></div>
              ))}
              {visibleEntries.length === 0 && <div className="console-empty"><Braces size={27} /><strong>这里还很安静</strong><span>连接 Mock 或真实串口后，事件会显示在这里。</span></div>}
            </div>
            {!autoScroll && visibleEntries.length > 0 && (
              <button type="button" className="console-jump-bottom" onClick={scrollToBottom}>
                <ArrowDown size={14} />回到底部
              </button>
            )}
          </div>

          <form className="command-composer" onSubmit={(event) => { event.preventDefault(); void send(); }}>
            <span>&gt;</span><input aria-label="固件命令" value={command} autoComplete="off" spellCheck={false} placeholder={!connected ? "请先连接设备" : writesUnlocked ? remote ? "例如 autoleg off（↑/↓ 查看历史）" : "输入单条固件命令，例如 uid（↑/↓ 查看历史）" : remote ? "只读遥控器链路无法查询小车" : "只读连接可查询 uid、autoleg status 或 rollbias"} disabled={!connected || busy} onChange={(event) => { setCommand(event.target.value); setHistoryIndex(null); }} onKeyDown={handleComposerKeyDown} />
            <small className={validation ? "is-error" : ""}>{commandByteLength(command)}/{remote ? 31 : 32}</small>
            <button className="primary-button" type="submit" disabled={!connected || !commandAllowed || busy || !command.trim() || Boolean(validation)}><Send size={16} />发送</button>
          </form>
          {validation && <div className="composer-error">{validation}</div>}
        </section>

        <aside className="diagnostics-sidebar">
          <LiquidGlass as="section" variant="panel" className="glass-card diagnostic-control">
            <div className="section-title-row"><div><span className="section-kicker">TELEMETRY</span><h2>遥测总开关</h2></div><RadioTower size={19} /></div>
            <p>{remote ? "遥控器无线桥接仅支持参数下发；查看 IMU 和 RPM 请切换为直连小车。" : "一起开启或停止姿态与轮速遥测。固件不返回 ACK，请以收到的实时数据为准。"}</p>
            <button className={!remote && telemetryEnabled ? "telemetry-toggle is-active" : "telemetry-toggle"} type="button" disabled={!connected || remote || busy} onClick={() => void toggleTelemetry()}>
              {!remote && telemetryEnabled ? <CircleStop size={19} /> : <RadioTower size={19} />}<span><strong>{remote ? "无线模式不支持遥测" : telemetryEnabled ? "停止遥测" : "开启遥测"}</strong><small>{remote ? "需要直连小车串口" : telemetryEnabled ? "本会话已请求开启（无 ACK）" : "本会话未请求开启 / 已请求停止（未确认）"}</small></span><i />
            </button>
          </LiquidGlass>

          <LiquidGlass as="section" variant="panel" className="glass-card quick-commands">
            <div className="section-title-row"><div><span className="section-kicker">SHORTCUTS</span><h2>常用命令</h2></div></div>
            {quickCommands.filter((item) => !remote || !item.startsWith("legheight ")).map((item) => <button type="button" key={item} disabled={!connected || !writesUnlocked || busy} onClick={() => void send(item)}><code>{item}</code><Send size={14} /></button>)}
          </LiquidGlass>

          <LiquidGlass as="section" variant="panel" className="glass-card protocol-facts">
            <div><span>传输</span><strong>115200 · 8-N-1</strong></div><div><span>目标</span><strong>{remote ? "遥控器串口桥接" : "小车本体 / 仿真"}</strong></div><div><span>回执</span><strong>{remote ? "不回传小车回执" : "UID / autoleg 可查询"}</strong></div><div><span>{remote ? "命令上限" : "队列"}</span><strong>{remote ? "31 bytes + 换行" : "4 × 32 bytes"}</strong></div>
          </LiquidGlass>
        </aside>
      </div>
    </div>
  );
}
