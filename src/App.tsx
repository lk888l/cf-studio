import {
  Activity,
  AlertTriangle,
  ArrowLeft,
  Cable,
  ChevronRight,
  Clock3,
  Cpu,
  Gamepad2,
  Gauge,
  LoaderCircle,
  Music2,
  Nfc,
  PawPrint,
  SlidersHorizontal,
} from "lucide-react";
import { lazy, Suspense, useCallback, useEffect, useRef, useState } from "react";

import { ConfirmDialog } from "./components/ConfirmDialog";
import { ConnectionModal } from "./components/ConnectionModal";
import { LiquidGlass, LiquidGlassProvider } from "./components/LiquidGlass";
import { LiveChart } from "./components/LiveChart";
import { CalibrationPage } from "./components/pages/CalibrationPage";
import { ControlPage } from "./components/pages/ControlPage";
import { DiagnosticsPage } from "./components/pages/DiagnosticsPage";
import { FirmwarePage } from "./components/pages/FirmwarePage";
import { KinematicsPage } from "./components/pages/KinematicsPage";
import { OverviewPage } from "./components/pages/OverviewPage";
import { RobotFeaturesPanel } from "./components/pages/RobotFeaturesPanel";
import { TuningPage } from "./components/pages/TuningPage";
import { PcMonitorStatus } from "./components/pet/PcMonitorPanel";
import { ProductHome, type ProductId } from "./components/ProductHome";
import { QuickSwitcher } from "./components/QuickSwitcher";
import { Sidebar } from "./components/Sidebar";
import { ToastHost, toast } from "./components/ToastHost";
import { foc } from "./lib/foc";

const PianoStudio = lazy(() => import("./components/piano/PianoStudio").then((m) => ({ default: m.PianoStudio })));
const MotorStudio = lazy(() => import("./components/motor/MotorStudio").then((m) => ({ default: m.MotorStudio })));
const KnobStudio = lazy(() => import("./components/knob/KnobStudio").then((m) => ({ default: m.KnobStudio })));
const PetStudio = lazy(() => import("./components/pet/PetStudio").then((m) => ({ default: m.PetStudio })));
const GameBoxStudio = lazy(() => import("./components/gamebox/GameBoxStudio").then((m) => ({ default: m.GameBoxStudio })));
const NfcStudio = lazy(() => import("./components/nfc/NfcStudio").then((m) => ({ default: m.NfcStudio })));
const StickS3Studio = lazy(() => import("./components/sticks3/StickS3Studio").then((m) => ({ default: m.StickS3Studio })));
const ProgrammerStudio = lazy(() => import("./components/programmer/ProgrammerStudio").then((m) => ({ default: m.ProgrammerStudio })));
import {
  buildParameterCommand,
  defaultParameterValues,
  parameterDefinitions,
} from "./data/parameters";
import { deviceGateway, motionCommand } from "./lib/device";
import { gameboxGateway } from "./lib/gamebox";
import { nfcGateway } from "./lib/nfc";
import { sticks3Gateway } from "./lib/sticks3";
import { petGateway } from "./lib/pet";
import { BLUETOOTH_COMMAND_INTERVAL_MS, isBluetoothConnection, isRemoteConnection, REMOTE_COMMAND_INTERVAL_MS } from "./lib/connection";
import { appendTelemetrySample, telemetryChannelFresh } from "./lib/telemetry";
import { useRobotFeatures } from "./lib/use-robot-features";
import { useParameterSave } from "./lib/use-parameter-save";
import {
  defaultPersonalization,
  loadPersonalization,
  loadProfiles,
  savePersonalization,
  saveProfiles,
} from "./lib/storage";
import type {
  BluetoothDeviceOption,
  ConnectionSnapshot,
  ConsoleEntry,
  MotionTarget,
  PageId,
  ParameterProfile,
  ParameterValues,
  PersonalizationSettings,
  SerialConfig,
  SerialPortOption,
  TelemetrySample,
} from "./types";

const pageMeta: Record<PageId, { label: string }> = {
  overview: { label: "总览" },
  kinematics: { label: "腿部运动学" },
  tuning: { label: "运动工作台" },
  control: { label: "实时控制" },
  calibration: { label: "标定向导" },
  diagnostics: { label: "诊断终端" },
  firmware: { label: "固件与 Flash" },
};

const builtinProfiles: ParameterProfile[] = [
  {
    id: "builtin-safe",
    name: "保守起点",
    description: "按本地固件默认值整理，仅供架空台架起步，不代表已认证安全参数。",
    updatedAt: 0,
    values: { ...defaultParameterValues },
    builtIn: true,
  },
  {
    id: "builtin-soft",
    name: "柔和响应",
    description: "降低姿态与差速比例，便于架空调试和观察趋势。",
    updatedAt: 0,
    values: { ...defaultParameterValues, angleKd: 48, velocityKp: 0.035, differentialKp: 1.5 },
    builtIn: true,
  },
  {
    id: "builtin-lab",
    name: "实验记录",
    description: "预留轮径与几何参数，作为后续固件接口迁移示例。",
    updatedAt: 0,
    values: { ...defaultParameterValues, legHeight: 55, wheelRadius: 22 },
    builtIn: true,
  },
];

const initialConsole: ConsoleEntry = {
  id: "studio-ready",
  timestamp: Date.now(),
  direction: "system",
  text: "WL1 Studio 已就绪；浏览器可直接使用 Mock 模式。",
};

const delay = (milliseconds: number): Promise<void> => new Promise((resolve) => window.setTimeout(resolve, milliseconds));

type ParameterRequest =
  | { id: string; value: number; automatic?: false }
  | { id: string; automatic: true };

function parseParameterRequest(command: string): ParameterRequest | null {
  const trimmed = command.trim();
  if (trimmed === "anglepid auto") return { id: "angleKp", automatic: true };
  if (trimmed === "anglebias auto") return { id: "angleBias", automatic: true };

  for (const definition of parameterDefinitions) {
    if (!definition.command || definition.support === "reserved") continue;
    const prefix = definition.flag
      ? `${definition.command} -${definition.flag} `
      : `${definition.command} `;
    if (!trimmed.startsWith(prefix)) continue;
    const value = Number(trimmed.slice(prefix.length));
    if (Number.isFinite(value)) return { id: definition.id, value };
  }
  return null;
}

function mergeKnownParameterValues(applied: Partial<ParameterValues>): ParameterValues {
  const next = { ...defaultParameterValues };
  for (const [id, value] of Object.entries(applied)) {
    if (value !== undefined) next[id] = value;
  }
  return next;
}

type AppView = "products" | ProductId;
const studios: Record<ProductId, { title: string; label: string }> = {
  programmer: { title: "单片机烧录器 · STM32", label: "单片机烧录器" },
  wl1: { title: "WL1 Studio · 轮腿控制中心", label: "WL1 Studio" },
  motor: { title: "驱动台 · STM32G431 FOC", label: "G431 驱动台" },
  gamebox: { title: "GameBox Studio · 游戏机工作台", label: "GameBox Studio" },
  nfc: { title: "NFC Studio · PN532 读卡器", label: "NFC Studio" },
  knob: { title: "Knob Studio · 智能旋钮", label: "Knob Studio" },
  pet: { title: "Pet Studio · ESP32-C3 桌宠工作台", label: "Pet Studio" },
  sticks3: { title: "StickS3 Studio · 多功能设备工作台", label: "StickS3 Studio" },
  piano: { title: "KeyNest Studio · 口袋电子琴", label: "KeyNest Studio" },
};
type ProductTransitionState = "idle" | "covering" | "revealing";
type CatalogSafetyState = "checking" | "ready" | "error";

const pianoPreviewEnabled = import.meta.env.DEV
  || import.meta.env.VITE_ENABLE_PIANO_PREVIEW === "true";

interface Wl1StudioProps {
  onBack: () => void;
  personalization: PersonalizationSettings;
}

export default function App() {
  const [personalization, setPersonalization] = useState<PersonalizationSettings>(loadPersonalization);
  const [personalizationPersisted, setPersonalizationPersisted] = useState(true);
  const [view, setView] = useState<AppView>("products");
  const [productTransition, setProductTransition] = useState<ProductTransitionState>("idle");
  const [launchTarget, setLaunchTarget] = useState<ProductId | null>(null);
  const [catalogSafety, setCatalogSafety] = useState<CatalogSafetyState>("checking");
  const [catalogSafetyError, setCatalogSafetyError] = useState<string | null>(null);
  const [catalogSafetyAttempt, setCatalogSafetyAttempt] = useState(0);
  const [quickSwitcherOpen, setQuickSwitcherOpen] = useState(false);
  const [systemDark, setSystemDark] = useState(() =>
    typeof window !== "undefined" && typeof window.matchMedia === "function"
      ? window.matchMedia("(prefers-color-scheme: dark)").matches
      : false,
  );
  const resolvedTheme: "light" | "dark" = personalization.themeMode === "system"
    ? (systemDark ? "dark" : "light")
    : personalization.themeMode;

  useEffect(() => {
    if (typeof window === "undefined" || typeof window.matchMedia !== "function") return;
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const update = () => setSystemDark(media.matches);
    update();
    media.addEventListener("change", update);
    return () => media.removeEventListener("change", update);
  }, []);

  useEffect(() => {
    document.documentElement.dataset.theme = resolvedTheme;
  }, [resolvedTheme]);

  useEffect(() => {
    let cancelled = false;
    void savePersonalization(personalization).then((saved) => {
      if (!cancelled) setPersonalizationPersisted(saved);
    });
    return () => { cancelled = true; };
  }, [personalization]);

  const updatePersonalization = useCallback((next: PersonalizationSettings): void => {
    setPersonalization({ ...defaultPersonalization, ...next });
  }, []);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent): void => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        setQuickSwitcherOpen((open) => !open);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  useEffect(() => {
    // The generation is intentionally read only to make each explicit retry
    // start a fresh initialization attempt.
    void catalogSafetyAttempt;
    let cancelled = false;
    setCatalogSafety("checking");
    setCatalogSafetyError(null);
    void Promise.all([
      foc.initialize(),
      deviceGateway.initialize(),
      gameboxGateway.initialize(),
      nfcGateway.initialize(),
      sticks3Gateway.initialize(),
      petGateway.initialize(),
    ])
      .then(() => {
        if (!cancelled) setCatalogSafety("ready");
      })
      .catch((reason: unknown) => {
        if (cancelled) return;
        const message = reason instanceof Error ? reason.message : String(reason);
        setCatalogSafetyError(message);
        setCatalogSafety("error");
      });
    return () => {
      cancelled = true;
    };
  }, [catalogSafetyAttempt]);

  useEffect(() => {
    document.title = view === "products" ? "设备控制中心 · 选择产品" : studios[view].title;
  }, [view]);

  useEffect(() => {
    if (productTransition === "idle") return;
    const duration = productTransition === "covering" ? 180 : 220;
    const timer = window.setTimeout(() => {
      if (productTransition === "covering") {
        if (!launchTarget) {
          setProductTransition("idle");
          return;
        }
        setView(launchTarget);
        setProductTransition("revealing");
      } else {
        setProductTransition("idle");
        setLaunchTarget(null);
      }
    }, duration);
    return () => window.clearTimeout(timer);
  }, [launchTarget, productTransition]);

  const recordRecentProduct = useCallback((target: ProductId): void => {
    setPersonalization((current) => {
      const nextRecent = [target, ...current.recentProducts.filter((item) => item !== target)].slice(0, 4);
      if (nextRecent.length === current.recentProducts.length
        && nextRecent.every((item, index) => item === current.recentProducts[index])) {
        return current;
      }
      return { ...current, recentProducts: nextRecent };
    });
  }, []);

  const openProduct = useCallback((target: ProductId): void => {
    if (catalogSafety !== "ready" || productTransition !== "idle") return;
    if (target === "piano" && !pianoPreviewEnabled) return;
    recordRecentProduct(target);
    if (personalization.reducedMotion || window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      setView(target);
      return;
    }
    setLaunchTarget(target);
    setProductTransition("covering");
  }, [catalogSafety, personalization.reducedMotion, productTransition, recordRecentProduct]);

  const toggleTheme = useCallback((): void => {
    setPersonalization((current) => ({
      ...current,
      themeMode: resolvedTheme === "dark" ? "light" : "dark",
    }));
  }, [resolvedTheme]);

  const launchLabel = launchTarget ? studios[launchTarget].label : "";
  const studioFallback = (
    <div className="studio-loading" role="status">
      <LoaderCircle size={26} className="spin" />
      <span>正在加载工作台…</span>
    </div>
  );

  return (
    <LiquidGlassProvider strength={personalization.glassStrength} reducedMotion={personalization.reducedMotion}>
      <div
        className="app-stage"
        data-theme={resolvedTheme}
        data-accent={personalization.accent}
        data-glass={personalization.glassStrength}
        data-reduced-motion={personalization.reducedMotion ? "true" : "false"}
      >
        {view === "products" ? (
          <ProductHome
            safetyState={catalogSafety}
            safetyError={catalogSafetyError}
            pianoPreviewEnabled={pianoPreviewEnabled}
            launching={productTransition === "covering" ? launchTarget : null}
            resolvedTheme={resolvedTheme}
            personalization={personalization}
            personalizationPersisted={personalizationPersisted}
            onPersonalizationChange={updatePersonalization}
            onRetrySafety={() => setCatalogSafetyAttempt((value) => value + 1)}
            onOpenQuickSwitcher={() => setQuickSwitcherOpen(true)}
            onOpenProduct={openProduct}
          />
        ) : view === "wl1" ? (
          <Wl1Studio personalization={personalization} onBack={() => setView("products")} />
        ) : (
          <Suspense fallback={studioFallback}>
            {view === "programmer" ? (
              <ProgrammerStudio onBack={() => setView("products")} />
            ) : view === "motor" ? (
              <MotorStudio onBack={() => setView("products")} />
            ) : view === "knob" ? (
              <KnobStudio onBack={() => setView("products")} reducedMotion={personalization.reducedMotion} />
            ) : view === "pet" ? (
              <PetStudio onBack={() => setView("products")} />
            ) : view === "gamebox" ? (
              <GameBoxStudio onBack={() => setView("products")} />
            ) : view === "nfc" ? (
              <NfcStudio onBack={() => setView("products")} />
            ) : view === "sticks3" ? (
              <StickS3Studio onBack={() => setView("products")} />
            ) : (
              <PianoStudio onBack={() => setView("products")} />
            )}
          </Suspense>
        )}

        <PcMonitorStatus />
        <ToastHost />
        <QuickSwitcher
          open={quickSwitcherOpen}
          currentView={view}
          pianoPreviewEnabled={pianoPreviewEnabled}
          safetyReady={catalogSafety === "ready" && view === "products"}
          resolvedTheme={resolvedTheme}
          onClose={() => setQuickSwitcherOpen(false)}
          onGoHome={() => {
            if (view !== "products") {
              toast.info("请点击工作台左上角的返回按钮以安全检查并释放设备连接。");
            }
          }}
          onOpenProduct={openProduct}
          onToggleTheme={toggleTheme}
        />

        {productTransition !== "idle" && (
          <div
            className={`product-transition is-${productTransition}`}
            role="status"
            aria-label={`正在打开 ${launchLabel}`}
          >
            <span className="product-transition__wash" />
            <span className="product-transition__content">
              <span className="product-transition__mark" aria-hidden="true">
                {launchTarget === "piano" ? <Music2 size={29} strokeWidth={2.2} />
                  : launchTarget === "gamebox" ? <Gamepad2 size={29} strokeWidth={2.2} />
                    : launchTarget === "nfc" ? <Nfc size={29} strokeWidth={2.2} />
                      : launchTarget === "pet" ? <PawPrint size={29} strokeWidth={2.2} />
                        : launchTarget === "knob" ? <SlidersHorizontal size={29} strokeWidth={2.2} />
                          : launchTarget === "motor" ? <Activity size={29} strokeWidth={2.2} />
                            : launchTarget === "sticks3" || launchTarget === "programmer" ? <Cpu size={29} strokeWidth={2.2} />
                              : <Gauge size={29} strokeWidth={2.2} />}
                <i />
              </span>
              <span><small>正在打开</small><strong>{launchLabel}</strong></span>
            </span>
          </div>
        )}
      </div>
    </LiquidGlassProvider>
  );
}

function Wl1Studio({ onBack, personalization }: Wl1StudioProps) {
  const [page, setPage] = useState<PageId>("tuning");
  const [firmwareVisited, setFirmwareVisited] = useState(false);
  const [firmwareBusy, setFirmwareBusy] = useState(false);
  const [connection, setConnection] = useState<ConnectionSnapshot>(deviceGateway.connection);
  const [startupReady, setStartupReady] = useState(false);
  const [startupError, setStartupError] = useState<string | null>(null);
  const [startupAttempt, setStartupAttempt] = useState(0);
  const [connectionBusy, setConnectionBusy] = useState(false);
  const [connectionError, setConnectionError] = useState<string | null>(null);
  const [ports, setPorts] = useState<SerialPortOption[]>([]);
  const [bluetoothDevices, setBluetoothDevices] = useState<BluetoothDeviceOption[]>([]);
  const [samples, setSamples] = useState<TelemetrySample[]>([]);
  const [consoleEntries, setConsoleEntries] = useState<ConsoleEntry[]>([initialConsole]);
  const [telemetryEnabled, setTelemetryEnabled] = useState(false);
  const [telemetryBusy, setTelemetryBusy] = useState(false);
  const [telemetryError, setTelemetryError] = useState<string | null>(null);
  const [draftParameters, setDraftParameters] = useState<ParameterValues>({ ...defaultParameterValues });
  const [appliedParameters, setAppliedParameters] = useState<Partial<ParameterValues>>({});
  const [requestedParameterIds, setRequestedParameterIds] = useState<string[]>([]);
  const [profiles, setProfiles] = useState<ParameterProfile[]>(() => [...builtinProfiles, ...loadProfiles()]);
  const [parameterSending, setParameterSending] = useState(false);
  const [parameterNotice, setParameterNotice] = useState<string | null>(null);
  const [lastMotionCommand, setLastMotionCommand] = useState("");
  const [motionHeight, setMotionHeight] = useState<{ value: number; requested: boolean } | null>(null);
  const [freshnessNow, setFreshnessNow] = useState(Date.now());
  const [confirmLeave, setConfirmLeave] = useState(false);
  const parameterOperation = useRef(0);

  const connected = connection.mode !== "disconnected";
  const remote = isRemoteConnection(connection);
  const bluetooth = isBluetoothConnection(connection);
  const writesUnlocked = connected && connection.writesUnlocked;
  const activeSessionId = connection.sessionId;
  const robotFeatures = useRobotFeatures(connection);
  const parameterSave = useParameterSave(connection);
  const saveToFlash = parameterSave.save;
  const requestFlashSave = () => void saveToFlash().catch(() => undefined);
  const latest = samples.at(-1);
  const imuFresh = Boolean(connected && telemetryChannelFresh(latest?.imuTimestamp, freshnessNow));
  const rpmFresh = Boolean(connected && telemetryChannelFresh(latest?.rpmTimestamp, freshnessNow));

  useEffect(() => deviceGateway.subscribe((event) => {
    if (event.type === "telemetry") {
      setSamples((items) => appendTelemetrySample(items, event.sample, 240));
      // Keep the freshness reference at least as new as the sample being
      // rendered. A slower 250 ms wall-clock tick must not classify a newly
      // arrived 20 Hz frame as a future (therefore stale) timestamp.
      setFreshnessNow(Math.max(Date.now(), event.sample.timestamp));
    } else if (event.type === "console") {
      setConsoleEntries((items) => [...items.slice(-599), event.entry]);
    } else {
      parameterOperation.current += 1;
      setConnection(deviceGateway.connection);
      setTelemetryEnabled(false);
      setSamples([]);
      setLastMotionCommand("");
      setAppliedParameters({});
      setRequestedParameterIds([]);
      setMotionHeight(null);
      setConsoleEntries((items) => [...items.slice(-599), {
        id: `disconnect-${Date.now()}`,
        timestamp: Date.now(),
        direction: "system",
        text: `设备掉线：${event.reason ?? "未知原因"}`,
      }]);
    }
  }), []);

  useEffect(() => {
    // Retries deliberately re-run the complete backend cleanup handshake.
    void startupAttempt;
    let cancelled = false;
    setConnectionBusy(true);
    setConnectionError(null);
    void deviceGateway.initialize()
      .then((snapshot) => {
        if (cancelled) return;
        setConnection(snapshot);
        setTelemetryEnabled(false);
        setSamples([]);
        setLastMotionCommand("");
        setAppliedParameters({});
        setRequestedParameterIds([]);
        setMotionHeight(null);
        setStartupError(null);
        setStartupReady(true);
      })
      .catch((reason: unknown) => {
        if (cancelled) return;
        setStartupReady(false);
        const message = reason instanceof Error ? reason.message : String(reason);
        const safetyMessage = `无法确认并清理 Rust 后端遗留设备会话：${message}`;
        setStartupError(safetyMessage);
        setConnectionError(`启动安全检查失败，连接功能保持锁定：${message}。可点击“刷新”重试。`);
      })
      .finally(() => {
        if (!cancelled) setConnectionBusy(false);
      });
    return () => {
      cancelled = true;
    };
  }, [startupAttempt]);

  useEffect(() => {
    // Nothing can become stale while disconnected. Avoid waking and
    // re-rendering the whole product hub four times per second while idle.
    if (!connected || remote) return;
    const timer = window.setInterval(() => setFreshnessNow(Date.now()), 250);
    return () => window.clearInterval(timer);
  }, [connected, remote]);

  const refreshPorts = useCallback(async (): Promise<void> => {
    setConnectionBusy(true);
    setConnectionError(null);
    try {
      setPorts(await deviceGateway.listSerialPorts());
    } catch (reason) {
      setConnectionError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setConnectionBusy(false);
    }
  }, []);

  useEffect(() => {
    if (startupReady) void refreshPorts();
  }, [refreshPorts, startupReady]);

  const scanBluetooth = useCallback(async (): Promise<void> => {
    setConnectionBusy(true);
    setConnectionError(null);
    try {
      const devices = await deviceGateway.scanBluetoothDevices();
      setBluetoothDevices(devices);
      if (!devices.length) setConnectionError("未发现蓝牙设备。请确认 ZX-D30 已上电、未连接其他应用，然后重新扫描。");
    } catch (reason) {
      setBluetoothDevices([]);
      setConnectionError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setConnectionBusy(false);
    }
  }, []);

  const openConnection = useCallback(() => {
    const reducedMotion = personalization.reducedMotion || window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    document.getElementById("device-connection")?.scrollIntoView({ behavior: reducedMotion ? "auto" : "smooth", block: "center" });
    document.querySelector<HTMLElement>("#device-connection select, #device-connection button")?.focus({ preventScroll: true });
  }, [personalization.reducedMotion]);

  const connect = useCallback(async (config: SerialConfig): Promise<void> => {
    if (!startupReady) {
      setConnectionError("启动安全检查尚未成功，连接功能仍被锁定。");
      return;
    }
    setConnectionBusy(true);
    parameterOperation.current += 1;
    setConnectionError(null);
    try {
      const snapshot = await deviceGateway.connect(config);
      setSamples([]);
      setLastMotionCommand("");
      setAppliedParameters({});
      setRequestedParameterIds([]);
      setMotionHeight(null);
      setParameterNotice(isRemoteConnection(snapshot)
        ? "已打开遥控器串口：可发送 PID、姿态偏置与自适应腿高开关；需桥接固件，无法确认小车在线或命令生效。"
        : "已连接：保留当前参数草稿，点击下发即可应用。设备当前参数尚未确认。");
      setConnection(snapshot);
      if (snapshot.mode === "mock") {
        await deviceGateway.setTelemetry({ imu: true, rpm: true });
        setTelemetryEnabled(true);
        setConnection(deviceGateway.connection);
      } else {
        // 真实串口默认保持低流量；用户可在工作台或诊断页开启遥测。
        setTelemetryEnabled(false);
      }
      setPage(isBluetoothConnection(snapshot) ? "control" : "tuning");
    } catch (reason) {
      setConnection(deviceGateway.connection);
      if (deviceGateway.connection.mode === "disconnected") {
        setAppliedParameters({});
        setRequestedParameterIds([]);
        setMotionHeight(null);
      }
      setConnectionError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setConnectionBusy(false);
    }
  }, [startupReady]);

  const disconnect = useCallback(async (): Promise<void> => {
    setConnectionBusy(true);
    parameterOperation.current += 1;
    setConnectionError(null);
    try {
      await deviceGateway.disconnect();
      setConnection(deviceGateway.connection);
      setTelemetryEnabled(false);
      setSamples([]);
      setLastMotionCommand("");
      setAppliedParameters({});
      setRequestedParameterIds([]);
      setMotionHeight(null);
    } catch (reason) {
      setConnectionError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setConnectionBusy(false);
    }
  }, []);

  const recordParameterRequest = useCallback((command: string): void => {
    const request = parseParameterRequest(command);
    if (!request) return;
    if (request.automatic) {
      setAppliedParameters((current) => {
        const next = { ...current };
        delete next[request.id];
        return next;
      });
      return;
    }
    setAppliedParameters((current) => ({ ...current, [request.id]: request.value }));
    setRequestedParameterIds((current) => current.includes(request.id) ? current : [...current, request.id]);
    if (request.id === "legHeight") {
      setMotionHeight({ value: request.value, requested: true });
    }
  }, []);

  const sendText = useCallback(async (command: string): Promise<void> => {
    if (command.trim() === "save") {
      await saveToFlash();
      return;
    }
    await deviceGateway.sendTextCommand(command, activeSessionId);
    recordParameterRequest(command);
  }, [activeSessionId, recordParameterRequest, saveToFlash]);

  const sendMotion = useCallback(async (target: MotionTarget): Promise<void> => {
    const command = motionCommand(target);
    await deviceGateway.sendMotionTarget(target, activeSessionId);
    setLastMotionCommand(command);
    setMotionHeight((current) => current?.value === target.height ? { ...current, requested: true } : current);
  }, [activeSessionId]);

  const changeParameter = useCallback((id: string, next: number): void => {
    const definition = parameterDefinitions.find((item) => item.id === id);
    if (!definition || !Number.isFinite(next)) return;
    const value = Math.min(definition.max, Math.max(definition.min, next));
    setDraftParameters((current) => ({ ...current, [id]: value }));
    if (id === "legHeight") setMotionHeight(null);
  }, []);

  const sendParameter = useCallback(async (id: string): Promise<void> => {
    const definition = parameterDefinitions.find((item) => item.id === id);
    const value = draftParameters[id];
    if (!definition || value === undefined) return;
    const command = buildParameterCommand(definition, value);
    if (!command) {
      setParameterNotice(`${definition.label} 是预留参数，仅保存在本地档案。`);
      return;
    }
    setParameterSending(true);
    setParameterNotice(null);
    try {
      await deviceGateway.sendTextCommand(command, activeSessionId);
      recordParameterRequest(command);
      setParameterNotice(`${definition.label}写入请求已发送（Legacy 固件无 ACK）。`);
    } catch (reason) {
      setParameterNotice(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setParameterSending(false);
    }
  }, [activeSessionId, draftParameters, recordParameterRequest]);

  const sendParameters = useCallback(async (ids: string[]): Promise<void> => {
    const operationId = ++parameterOperation.current;
    setParameterSending(true);
    setParameterNotice(null);
    let sent = 0;
    const expectedSessionId = activeSessionId;
    try {
      for (const id of ids) {
        if (parameterOperation.current !== operationId) throw new Error("页面或设备状态已变化，旧批量任务已取消");
        const definition = parameterDefinitions.find((item) => item.id === id);
        const value = draftParameters[id];
        if (!definition || value === undefined) continue;
        const command = buildParameterCommand(definition, value);
        if (!command) continue;
        await deviceGateway.sendTextCommand(command, expectedSessionId);
        if (parameterOperation.current !== operationId) throw new Error("页面或设备状态已变化，旧批量任务已取消");
        recordParameterRequest(command);
        sent += 1;
        await delay(REMOTE_COMMAND_INTERVAL_MS);
      }
      setParameterNotice(`已按至少 ${REMOTE_COMMAND_INTERVAL_MS} ms 间隔发送 ${sent} 项请求；${remote ? "已写入遥控器串口，小车是否执行仍未知。" : "Legacy 固件无 ACK，设备值仍需人工验证。"}`);
    } catch (reason) {
      setParameterNotice(`批量发送在第 ${sent + 1} 项中止：${reason instanceof Error ? reason.message : String(reason)}`);
    } finally {
      setParameterSending(false);
    }
  }, [activeSessionId, draftParameters, recordParameterRequest, remote]);

  const restoreAutomaticParameter = useCallback(async (id: string): Promise<void> => {
    const command = id === "angleKp" ? "anglepid auto" : id === "angleBias" ? "anglebias auto" : null;
    if (!command) return;
    setParameterSending(true);
    setParameterNotice(null);
    try {
      await deviceGateway.sendTextCommand(command, activeSessionId);
      recordParameterRequest(command);
      setParameterNotice(`已请求 ${command}；HEAD 基线可能忽略该命令，Legacy 固件无 ACK。`);
    } catch (reason) {
      setParameterNotice(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setParameterSending(false);
    }
  }, [activeSessionId, recordParameterRequest]);

  const saveProfile = useCallback((name: string, description: string): void => {
    const profile: ParameterProfile = {
      id: `profile-${Date.now().toString(36)}`,
      name,
      description,
      updatedAt: Date.now(),
      values: { ...draftParameters },
    };
    const next = [...profiles, profile];
    setProfiles(next);
    void saveProfiles(next.filter((item) => !item.builtIn)).then((persisted) => {
      setParameterNotice(persisted
        ? `档案“${name}”已保存在本机。`
        : `档案“${name}”仅保留在当前会话：本机存储写入失败。`);
    });
  }, [draftParameters, profiles]);

  const deleteProfile = useCallback((id: string): void => {
    const next = profiles.filter((item) => item.id !== id);
    setProfiles(next);
    void saveProfiles(next.filter((item) => !item.builtIn)).then((persisted) => {
      if (!persisted) setParameterNotice("档案已从当前列表移除，但本机存储更新失败；刷新后可能重新出现。");
    });
  }, [profiles]);

  const setTelemetry = useCallback(async (enabled: boolean): Promise<void> => {
    await deviceGateway.setTelemetry({ imu: enabled, rpm: enabled }, activeSessionId);
    setTelemetryEnabled(enabled);
    setConnection(deviceGateway.connection);
  }, [activeSessionId]);

  const navigate = useCallback((next: PageId): void => {
    if (firmwareBusy || parameterSave.saving) return;
    if (next !== page) parameterOperation.current += 1;
    if (next === "firmware") setFirmwareVisited(true);
    setPage(next);
  }, [page, firmwareBusy, parameterSave.saving]);

  const returnToProductHome = useCallback((): void => {
    if (connectionBusy || firmwareBusy) {
      const msg = "当前设备操作尚未完成，请等待操作结束后再返回产品首页。";
      setConnectionError(msg);
      toast.warning(msg);
      return;
    }
    if (!startupReady) {
      const msg = "启动安全检查完成前不能离开当前工作台，请先完成安全清理。";
      setConnectionError(msg);
      toast.warning(msg);
      return;
    }
    if (connected) {
      setConfirmLeave(true);
      return;
    }
    parameterOperation.current += 1;
    onBack();
  }, [connected, connectionBusy, firmwareBusy, onBack, startupReady]);

  const confirmDisconnectAndLeave = useCallback(async (): Promise<void> => {
    setConfirmLeave(false);
    setConnectionBusy(true);
    parameterOperation.current += 1;
    setConnectionError(null);
    try {
      await deviceGateway.disconnect();
      setConnection(deviceGateway.connection);
      setTelemetryEnabled(false);
      setSamples([]);
      setLastMotionCommand("");
      setAppliedParameters({});
      setRequestedParameterIds([]);
      setMotionHeight(null);
      onBack();
    } catch (reason) {
      const msg = reason instanceof Error ? reason.message : String(reason);
      setConnectionError(msg);
      toast.error(`断开设备失败：${msg}`);
    } finally {
      setConnectionBusy(false);
    }
  }, [onBack]);

  const currentMeta = pageMeta[page];
  return (
    <div className="app-shell wl1-shell">
      <div className="ambient ambient--one" /><div className="ambient ambient--two" /><div className="ambient ambient--three" />
      <Sidebar page={page} robotName={personalization.robotName} connection={connection} onPageChange={navigate} onConnectionOpen={openConnection} />
      <div className="workspace">
        <LiquidGlass as="header" className="topbar glass-panel">
          <div className="topbar-context">
            <button
              className="icon-button topbar-home-button"
              type="button"
              aria-label="返回产品首页"
              title={connected ? "请先断开当前设备" : "返回产品首页"}
              onClick={returnToProductHome}
            >
              <ArrowLeft size={18} />
            </button>
            <div className="breadcrumbs"><span>WL1 控制台</span><ChevronRight size={14} /><strong>{currentMeta.label}</strong></div>
          </div>
          <div className="topbar-actions">
            <span className="topbar-clock"><Clock3 size={15} />{new Date().toLocaleDateString("zh-CN", { month: "short", day: "numeric" })}</span>
            <button className={connected ? "connection-button is-online" : startupError ? "connection-button is-fault" : "connection-button"} type="button" onClick={openConnection}><span className="status-orb" /><div><small>{remote ? "REMOTE SERIAL OPEN" : connected ? "CONNECTED" : startupError ? "SAFETY LOCKED" : "OFFLINE"}</small><strong>{startupError ? "初始化失败" : connected ? connection.label : "连接设备"}</strong></div><Cable size={17} /></button>
          </div>
        </LiquidGlass>

        <ConnectionModal connection={connection} ports={ports} bluetoothDevices={bluetoothDevices} loading={connectionBusy || firmwareBusy} startupReady={startupReady} error={connectionError} onRefresh={() => { if (startupReady) void refreshPorts(); else setStartupAttempt((value) => value + 1); }} onScanBluetooth={() => void scanBluetooth()} onConnect={(config) => { if (!firmwareBusy) void connect(config); }} onDisconnect={() => void disconnect()} />

        {startupError && (
          <section className="startup-danger-banner" role="alert">
            <AlertTriangle size={22} />
            <div><strong>启动安全检查失败：不要把“离线”视为机器人已经停止</strong><span>{startupError}。请先准备物理断电，再重试安全清理；成功前连接与写入功能保持锁定。</span></div>
            <button className="danger-button" type="button" disabled={connectionBusy} onClick={() => setStartupAttempt((value) => value + 1)}>{connectionBusy ? "正在重试…" : "重试安全清理"}</button>
          </section>
        )}

        <main className="page-content">
          {remote && (page === "control" || page === "calibration") && (
            <div className="page-stack">
              <section className="page-heading"><div><h1>{currentMeta.label}</h1><p>当前通过遥控器进行无线调参。</p></div></section>
              <section className="glass-card capability-note">
                <Cable size={24} />
                <div><h2>{page === "control" ? "运动由实体遥控器控制" : "标定需要直连小车"}</h2><p>{page === "control" ? "遥控器持续发送摇杆目标，运动与腿高请在遥控器上操作。使用电脑实时控制时，请断开后切换为直连小车。" : "当前无线桥接没有 IMU / RPM 回传。请直连小车采样标定；PID、姿态偏置与自适应腿高开关仍可在运动工作台无线下发。"}</p><button className="primary-button" type="button" onClick={() => navigate("tuning")}>前往无线调参</button></div>
              </section>
            </div>
          )}
          {page === "overview" && <OverviewPage connection={connection} samples={samples} imuFresh={imuFresh} rpmFresh={rpmFresh} robotName={personalization.robotName} ledColor={personalization.ledColor} compactTelemetry={personalization.compactTelemetry} onConnect={openConnection} onNavigate={navigate} />}
          {page === "kinematics" && <KinematicsPage />}
          {page === "control" && !remote && <ControlPage commandIntervalMs={bluetooth ? BLUETOOTH_COMMAND_INTERVAL_MS : 50} suggestedHeight={draftParameters.legHeight} key={activeSessionId ?? "disconnected"} connected={connected} writesUnlocked={writesUnlocked} suspended={connectionBusy || parameterSending || parameterSave.saving || telemetryBusy || !startupReady} sample={imuFresh || rpmFresh ? latest : undefined} imuFresh={imuFresh} rpmFresh={rpmFresh} telemetryRequired={telemetryEnabled} telemetryHealthy={!telemetryEnabled || (imuFresh && rpmFresh)} lastCommand={lastMotionCommand} heightTarget={motionHeight?.value ?? null} heightRequested={motionHeight?.requested ?? false} onHeightTargetChange={(value) => setMotionHeight({ value, requested: false })} onSendMotion={sendMotion} />}
          {firmwareVisited && <div hidden={page !== "firmware"}><FirmwarePage product="wl1" connected={connected} connectionBusy={connectionBusy || !startupReady} onBusyChange={setFirmwareBusy} /></div>}
          {page === "tuning" && <TuningPage featurePanel={
            <RobotFeaturesPanel
              connection={connection}
              chipUid={robotFeatures.chipUid}
              autoLeg={robotFeatures.autoLeg}
              busy={robotFeatures.busy}
              disabled={parameterSending || parameterSave.saving || connectionBusy}
              saving={parameterSave.saving}
              saveUnavailableReason={parameterSave.unavailableReason}
              onSaveToFlash={requestFlashSave}
              notice={robotFeatures.notice}
              onReadUid={robotFeatures.readUid}
              onReadAutoLeg={robotFeatures.readAutoLeg}
              onSetAutoLeg={robotFeatures.setAutoLeg}
            />
          } remote={remote} connected={connected} writesUnlocked={writesUnlocked} draft={draftParameters} applied={appliedParameters} requestedIds={requestedParameterIds} profiles={profiles} sending={parameterSending || parameterSave.saving || robotFeatures.busy !== null || connectionBusy} saving={parameterSave.saving} saveUnavailableReason={parameterSave.unavailableReason} saveNotice={parameterSave.notice} onSaveToFlash={requestFlashSave} notice={parameterNotice} onChange={changeParameter} onSendOne={(id) => void sendParameter(id)} onSendMany={(ids) => void sendParameters(ids)} onRestoreAuto={(id) => void restoreAutomaticParameter(id)} onLoadProfile={(profile) => { setMotionHeight(null); setDraftParameters({ ...defaultParameterValues, ...profile.values }); setParameterNotice(`已载入“${profile.name}”到草稿区；设备值未知项也会列为待请求。`); }} onSaveProfile={saveProfile} onDeleteProfile={deleteProfile} onResetDraft={() => { setMotionHeight(null); setDraftParameters(mergeKnownParameterValues(appliedParameters)); }} controlPanel={!remote ? (<ControlPage compact commandIntervalMs={bluetooth ? BLUETOOTH_COMMAND_INTERVAL_MS : 50} suggestedHeight={draftParameters.legHeight} key={activeSessionId ?? "disconnected"} connected={connected} writesUnlocked={writesUnlocked} suspended={connectionBusy || parameterSending || parameterSave.saving || telemetryBusy || !startupReady} sample={imuFresh || rpmFresh ? latest : undefined} imuFresh={imuFresh} rpmFresh={rpmFresh} telemetryRequired={telemetryEnabled} telemetryHealthy={!telemetryEnabled || (imuFresh && rpmFresh)} lastCommand={lastMotionCommand} heightTarget={motionHeight?.value ?? null} heightRequested={motionHeight?.requested ?? false} onHeightTargetChange={(value) => setMotionHeight({ value, requested: false })} onSendMotion={sendMotion} />) : undefined} telemetryPanel={!remote ? (
            <section className="workbench-telemetry glass-card" aria-label="实时反馈">
              <div className="workbench-telemetry__heading"><h2>实时反馈</h2><button className="text-button" type="button" disabled={!connected || connectionBusy || telemetryBusy || parameterSending || parameterSave.saving} onClick={() => {
                setTelemetryBusy(true); setTelemetryError(null);
                void setTelemetry(!telemetryEnabled).catch((reason: unknown) => setTelemetryError(reason instanceof Error ? reason.message : String(reason))).finally(() => setTelemetryBusy(false));
              }}>{telemetryBusy ? "切换中…" : telemetryEnabled ? "关闭遥测" : "开启遥测"}</button></div>
              <div className="workbench-telemetry__values"><div><span>俯仰 / 横滚</span><strong>{imuFresh ? latest?.pitch.toFixed(1) : "--"} / {imuFresh ? latest?.roll.toFixed(1) : "--"}<small> °</small></strong></div><div><span>左轮 / 右轮</span><strong>{rpmFresh ? latest?.leftRpm.toFixed(0) : "--"} / {rpmFresh ? latest?.rightRpm.toFixed(0) : "--"}<small> rpm</small></strong></div></div>
              <LiveChart samples={imuFresh ? samples : []} compact />
              {!telemetryEnabled && <p className="workbench-footnote">开启遥测后，可边调参数边观察姿态与轮速。</p>}
              {telemetryEnabled && (!imuFresh || !rpmFresh) && <p className="workbench-footnote">等待新的姿态与轮速数据…</p>}
              {telemetryError && <div className="inline-error" role="alert">{telemetryError}</div>}
            </section>
          ) : undefined} />}
          {page === "calibration" && !remote && <CalibrationPage connected={connected} writesUnlocked={writesUnlocked} samples={imuFresh ? samples : []} onSendText={sendText} />}
          {page === "diagnostics" && <DiagnosticsPage connection={connection} entries={consoleEntries} telemetryEnabled={telemetryEnabled} writesUnlocked={writesUnlocked} onSend={sendText} onTelemetryChange={setTelemetry} onClear={() => setConsoleEntries([])} onConnectionOpen={openConnection} />}
        </main>
      </div>

      <ConfirmDialog
        open={confirmLeave}
        title="断开 WL1 连接并返回产品库？"
        description={`当前仍连接着「${connection.label}」，返回产品库将先安全断开设备会话。`}
        detail={remote ? "断开遥控器串口不会使小车停车，运动继续由实体遥控器控制。" : "如小车正在运动，请先确保已停止或物理断电。"}
        confirmLabel="断开并返回"
        busy={connectionBusy}
        onCancel={() => setConfirmLeave(false)}
        onConfirm={() => { void confirmDisconnectAndLeave(); }}
      />
    </div>
  );
}
