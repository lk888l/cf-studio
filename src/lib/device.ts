import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  commands,
  type ConnectionSnapshot_Serialize,
  type ConsoleEvent,
  type DisconnectedEvent,
  type TelemetryFrame,
} from "../bindings";
import type {
  BluetoothDeviceOption,
  ConnectionSnapshot,
  ConsoleDirection,
  DeviceEvent,
  MotionTarget,
  SerialConfig,
  SerialPortOption,
  TelemetrySample,
  TelemetrySubscription,
} from "../types";
import { isRemoteConnection, REMOTE_MOTION_UNAVAILABLE, REMOTE_TELEMETRY_UNAVAILABLE } from "./connection";
import { buildMotionCommand, isReadOnlyFirmwareCommand, validateFirmwareCommand } from "./protocol";
import { mergeTelemetrySample } from "./telemetry";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

type DeviceListener = (event: DeviceEvent) => void;

const numeric = (value: unknown): number | undefined =>
  typeof value === "number" && Number.isFinite(value) ? value : undefined;

const nullableNumeric = (value: unknown): number | null | undefined =>
  value === null ? null : numeric(value);

const nowSample = (): TelemetrySample => ({
  timestamp: Date.now(),
  roll: 0,
  pitch: 0,
  yaw: 0,
  leftRpm: 0,
  rightRpm: 0,
});

const uid = (): string => `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;

const toSnapshot = (raw: ConnectionSnapshot_Serialize): ConnectionSnapshot => ({
  mode: raw.mode,
  connectionTarget: raw.connectionTarget ?? "robot",
  label: raw.label,
  sessionId: raw.sessionId ?? undefined,
  connectedAt: raw.connectedAt ?? undefined,
  baudRate: raw.baudRate ?? undefined,
  telemetryEnabled: raw.telemetryEnabled,
  writesUnlocked: raw.writesUnlocked,
});

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && window.__TAURI_INTERNALS__ !== undefined;
}

export class DeviceGateway {
  private readonly listeners = new Set<DeviceListener>();
  private snapshot: ConnectionSnapshot = {
    mode: "disconnected",
    label: "未连接",
    telemetryEnabled: false,
    writesUnlocked: false,
  };
  private lastTelemetry = nowSample();
  private unlisteners: UnlistenFn[] = [];
  private installingEvents: Promise<void> | undefined;
  private initializing: Promise<ConnectionSnapshot> | undefined;
  private connecting = false;
  private readonly pendingDisconnects = new Map<number, DisconnectedEvent>();

  get connection(): ConnectionSnapshot {
    return { ...this.snapshot };
  }

  async initialize(): Promise<ConnectionSnapshot> {
    if (this.initializing) return this.initializing;
    this.initializing = (async () => {
      if (isTauriRuntime()) {
        await this.installTauriEvents();
        this.snapshot = toSnapshot(await commands.disconnectDevice(null));
      } else {
        this.snapshot = {
          mode: "disconnected",
          label: "未连接",
          telemetryEnabled: false,
          writesUnlocked: false,
        };
      }
      this.lastTelemetry = nowSample();
      return this.connection;
    })().finally(() => {
      this.initializing = undefined;
    });
    return this.initializing;
  }

  subscribe(listener: DeviceListener): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  async listSerialPorts(): Promise<SerialPortOption[]> {
    if (!isTauriRuntime()) return [];
    return commands.listSerialPorts();
  }

  async scanBluetoothDevices(): Promise<BluetoothDeviceOption[]> {
    if (!isTauriRuntime()) throw new Error("蓝牙连接需要在桌面端运行。");
    return commands.scanBluetoothDevices();
  }

  async connect(config: SerialConfig): Promise<ConnectionSnapshot> {
    if (!isTauriRuntime()) {
      throw new Error("设备连接与仿真模式均由 Rust 后端驱动，需要在桌面端运行。");
    }
    await this.disconnect(true);
    this.lastTelemetry = nowSample();

    if (config.mode === "serial" && !config.portName) throw new Error("请选择串口");
    if (config.mode === "ble" && !config.bleDeviceId) throw new Error("请扫描并选择蓝牙设备");
    await this.installTauriEvents();
    this.connecting = true;
    try {
      const backendSnapshot = await commands.connectDevice({
        mode: config.mode,
        connectionTarget: config.mode === "serial" ? config.connectionTarget ?? "robot" : "robot",
        portName: config.portName,
        ...(config.mode === "ble" ? { bleDeviceId: config.bleDeviceId } : {}),
        baudRate: config.baudRate,
        allowUnsafeWrites: config.mode === "mock" || config.allowUnsafeWrites,
      });
      this.snapshot = {
        ...toSnapshot(backendSnapshot),
        label: backendSnapshot.label || (config.mode === "mock" ? "WL1-MOCK-01" : config.portName ?? "WL1"),
        connectedAt: backendSnapshot.connectedAt ?? Date.now(),
        baudRate: config.mode === "ble" ? undefined : backendSnapshot.baudRate ?? config.baudRate,
        telemetryEnabled: backendSnapshot.telemetryEnabled ?? false,
        writesUnlocked: backendSnapshot.writesUnlocked ?? (config.mode === "mock" || config.allowUnsafeWrites),
      };
      const sessionId = this.snapshot.sessionId;
      const earlyDisconnect = sessionId === undefined ? undefined : this.pendingDisconnects.get(sessionId);
      if (this.snapshot.mode === "disconnected" || sessionId === undefined || earlyDisconnect) {
        if (sessionId !== undefined) {
          await commands.disconnectDevice(sessionId).catch(() => undefined);
        }
        this.snapshot = { mode: "disconnected", label: "未连接", telemetryEnabled: false, writesUnlocked: false };
        throw new Error(earlyDisconnect?.reason ?? "设备在连接建立阶段已中断，请检查设备后重试");
      }
      return this.connection;
    } finally {
      this.connecting = false;
      this.pendingDisconnects.clear();
    }
  }

  async disconnect(callBackend = true): Promise<void> {
    const expectedSessionId = this.snapshot.sessionId;
    if (callBackend && isTauriRuntime()) {
      const backendSnapshot = toSnapshot(await commands.disconnectDevice(expectedSessionId ?? null));
      if (backendSnapshot.mode !== "disconnected") {
        this.snapshot = backendSnapshot;
        return;
      }
    }
    this.snapshot = {
      mode: "disconnected",
      label: "未连接",
      telemetryEnabled: false,
      writesUnlocked: false,
    };
    this.lastTelemetry = nowSample();
  }

  async sendTextCommand(command: string, expectedSessionId?: number): Promise<void> {
    const error = validateFirmwareCommand(command, isRemoteConnection(this.snapshot) ? "remote" : "robot");
    if (error) throw new Error(error);
    const sessionId = isReadOnlyFirmwareCommand(command)
      ? this.requireSession(expectedSessionId)
      : this.requireWritableSession(expectedSessionId);
    const trimmed = command.trim();
    await commands.sendTextCommand(trimmed, sessionId);
    this.requireSession(sessionId);
  }

  async sendMotionTarget(target: MotionTarget, expectedSessionId?: number): Promise<void> {
    if (isRemoteConnection(this.snapshot)) throw new Error(REMOTE_MOTION_UNAVAILABLE);
    buildMotionCommand(target);
    const sessionId = this.requireWritableSession(expectedSessionId);
    await commands.sendMotionTarget(target, sessionId);
    this.requireSession(sessionId);
  }

  async setTelemetry(next: TelemetrySubscription, expectedSessionId?: number): Promise<void> {
    const sessionId = this.requireSession(expectedSessionId);
    if (isRemoteConnection(this.snapshot) && (next.imu || next.rpm)) {
      throw new Error(REMOTE_TELEMETRY_UNAVAILABLE);
    }
    await commands.setTelemetry(next.imu || next.rpm, sessionId);
    this.requireSession(sessionId);
    this.snapshot = { ...this.snapshot, telemetryEnabled: next.imu || next.rpm };
  }

  async dispose(): Promise<void> {
    await this.disconnect();
    for (const unlisten of this.unlisteners.splice(0)) unlisten();
  }

  private emit(event: DeviceEvent): void {
    for (const listener of this.listeners) listener(event);
  }

  private requireWritableSession(expectedSessionId?: number): number {
    const sessionId = this.requireSession(expectedSessionId);
    if (!this.snapshot.writesUnlocked) {
      throw new Error("当前为只读连接，不能下发参数或运动目标。");
    }
    return sessionId;
  }

  private requireSession(expectedSessionId?: number): number {
    if (this.snapshot.mode === "disconnected" || this.snapshot.sessionId === undefined) {
      throw new Error("请先连接设备");
    }
    const sessionId = expectedSessionId ?? this.snapshot.sessionId;
    if (sessionId !== this.snapshot.sessionId) {
      throw new Error("设备会话已变化；已取消旧连接遗留的发送任务");
    }
    return sessionId;
  }

  private emitConsole(direction: ConsoleDirection, text: string, timestamp = Date.now()): void {
    this.emit({
      type: "console",
      entry: { id: uid(), timestamp, direction, text },
    });
  }

  private async installTauriEvents(): Promise<void> {
    if (this.unlisteners.length > 0) return;
    if (this.installingEvents) return this.installingEvents;
    this.installingEvents = (async () => {
      const telemetryUnlisten = await listen<Partial<TelemetryFrame>>("wl1://telemetry", ({ payload }) => {
        const eventSessionId = numeric(payload.sessionId);
        if (eventSessionId === undefined || eventSessionId !== this.snapshot.sessionId) return;
        if (isRemoteConnection(this.snapshot)) return;
        const patch: Partial<TelemetrySample> = {};
        const timestamp = numeric(payload.timestamp);
        const roll = numeric(payload.roll);
        const pitch = numeric(payload.pitch);
        const yaw = numeric(payload.yaw);
        const imuTimestamp = nullableNumeric(payload.imuTimestamp);
        const rpmTimestamp = nullableNumeric(payload.rpmTimestamp);
        if (timestamp !== undefined) patch.timestamp = timestamp;
        if (roll !== undefined) patch.roll = roll;
        if (pitch !== undefined) patch.pitch = pitch;
        if (yaw !== undefined) patch.yaw = yaw;
        if (imuTimestamp !== undefined) patch.imuTimestamp = imuTimestamp ?? undefined;
        if (rpmTimestamp !== undefined) patch.rpmTimestamp = rpmTimestamp ?? undefined;
        const leftRpm = numeric(payload.leftRpm);
        const rightRpm = numeric(payload.rightRpm);
        const targetHeight = nullableNumeric(payload.targetHeight);
        const linkQuality = nullableNumeric(payload.linkQuality);
        const batteryVoltage = nullableNumeric(payload.batteryVoltage);
        const accelerationNormG = nullableNumeric(payload.accelerationNormG);
        const accelerationTrusted = typeof payload.accelerationTrusted === "boolean"
          ? payload.accelerationTrusted
          : payload.accelerationTrusted === null
            ? null
            : undefined;
        if (leftRpm !== undefined) patch.leftRpm = leftRpm;
        if (rightRpm !== undefined) patch.rightRpm = rightRpm;
        if (targetHeight !== undefined) patch.targetHeight = targetHeight ?? undefined;
        if (linkQuality !== undefined) patch.linkQuality = linkQuality ?? undefined;
        if (batteryVoltage !== undefined) patch.batteryVoltage = batteryVoltage ?? undefined;
        if (accelerationNormG !== undefined) patch.accelerationNormG = accelerationNormG ?? undefined;
        if (accelerationTrusted !== undefined) patch.accelerationTrusted = accelerationTrusted ?? undefined;
        this.lastTelemetry = mergeTelemetrySample(this.lastTelemetry, patch);
        this.emit({ type: "telemetry", sample: { ...this.lastTelemetry } });
      });
      const lineUnlisten = await listen<Partial<ConsoleEvent>>("wl1://console", ({ payload }) => {
        const eventSessionId = numeric(payload.sessionId);
        if (eventSessionId === undefined || eventSessionId !== this.snapshot.sessionId) return;
        const direction = (payload.direction as ConsoleDirection | undefined) ?? "rx";
        this.emitConsole(direction, payload.text ?? "", payload.timestamp);
      });
      const disconnectUnlisten = await listen<DisconnectedEvent>("wl1://disconnected", ({ payload }) => {
        const eventSessionId = numeric(payload.sessionId);
        if (eventSessionId === undefined) return;
        if (eventSessionId !== this.snapshot.sessionId) {
          if (this.connecting) this.pendingDisconnects.set(eventSessionId, payload);
          return;
        }
        // 仅释放产生该事件的会话；迟到的旧事件不得影响新连接。
        void commands.disconnectDevice(eventSessionId).catch(() => undefined);
        this.lastTelemetry = nowSample();
        this.snapshot = { mode: "disconnected", label: "未连接", telemetryEnabled: false, writesUnlocked: false };
        this.emit({ type: "disconnected", reason: payload.reason });
      });
      this.unlisteners.push(telemetryUnlisten, lineUnlisten, disconnectUnlisten);
    })().finally(() => {
      this.installingEvents = undefined;
    });
    return this.installingEvents;
  }
}

export const deviceGateway = new DeviceGateway();

export function motionCommand(target: MotionTarget): string {
  return buildMotionCommand(target);
}
