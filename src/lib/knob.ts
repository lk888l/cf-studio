import {
  commands,
  type KnobCalibrationQuality_Serialize,
  type KnobCalibrationReport_Serialize,
  type KnobCoggingConfig,
  type KnobConfig_Serialize,
  type KnobDiagnostic_Serialize,
  type KnobFaultSample_Serialize,
  type KnobFrictionlessConfig,
  type KnobFrictionlessTelemetry_Serialize,
  type KnobReferenceModeConfig_Serialize,
  type KnobRunState,
  type KnobSimpleOp,
  type KnobTelemetry_Serialize,
  type KnobWheelConfig,
} from "../bindings";
import type { SerialPortOption } from "../types";
import { isTauriRuntime } from "./device";

export type KnobConfig = KnobConfig_Serialize;
export type KnobReferenceModeConfig = KnobReferenceModeConfig_Serialize;
export type KnobReferenceModes = Record<string, KnobReferenceModeConfig>;
export type KnobOp = "status" | "configure" | "calibrate" | KnobSimpleOp;
export type { KnobCoggingConfig, KnobFrictionlessConfig, KnobSimpleOp, KnobWheelConfig };
export type KnobFrictionlessTelemetry = KnobFrictionlessTelemetry_Serialize;
export type KnobCalibrationQuality = KnobCalibrationQuality_Serialize & Record<string, unknown>;
export type KnobCalibrationReport = KnobCalibrationReport_Serialize & Record<string, unknown>;
export type KnobFaultSample = KnobFaultSample_Serialize;
export type KnobDiagnostic = KnobDiagnostic_Serialize;
export type KnobState = KnobRunState;
export type KnobTelemetry = KnobTelemetry_Serialize;

export function validateKnobWheelGain(gain: number, min = 0.1, max = 10): string | null {
  return typeof gain !== "number" || !Number.isFinite(gain) || gain < Math.max(0.1, min) || gain > Math.min(10, max)
    ? `滚动速度倍率须为 ${min}–${max} 的有限数值` : null;
}

export function knobWheelCapability(sample: KnobTelemetry | null): { gain: number; min: number; max: number; multiplier: 1 | 120 } | null {
  const w = sample?.usb_wheel;
  if (!w || w.supported !== true || w.high_resolution_supported !== true ||
      ![w.enabled, w.mounted, w.suspended, w.ready].every(value => typeof value === "boolean") ||
      ![w.reports, w.steps].every(value => Number.isInteger(value) && value >= 0 && value <= 0xffffffff) ||
      (w.resolution_multiplier !== 1 && w.resolution_multiplier !== 120) ||
      w.gain === undefined || w.gain_min === undefined || w.gain_max === undefined ||
      [w.gain, w.gain_min, w.gain_max].some(value => validateKnobWheelGain(value) !== null) ||
      w.gain_min > w.gain || w.gain > w.gain_max || !Number.isFinite(w.steps_per_turn) ||
      Math.abs(w.steps_per_turn - 36 * w.gain) > 0.0001) return null;
  return { gain: w.gain, min: Number(w.gain_min.toFixed(6)), max: Number(w.gain_max.toFixed(6)), multiplier: w.resolution_multiplier };
}

export type KnobField = Exclude<keyof KnobConfig, "voltage_limit" | "cogging" | "frictionless" | "reference_modes">;
const editableKnobKeys = [
  "bus_voltage", "sense_gain", "current_limit", "current_kp", "current_ki",
  "width", "strength", "endstop", "damping", "snap", "min_position", "max_position", "mode",
] as const satisfies readonly KnobField[];

export const coggingModeCount = 17;

export function validateKnobCogging(c: KnobCoggingConfig): string | null {
  if (!c || typeof c.enabled !== "boolean" || typeof c.static_enabled !== "boolean") return "齿槽补偿开关无效";
  if (!Number.isInteger(c.mode_mask) || c.mode_mask < 0 || c.mode_mask >= 2 ** coggingModeCount) return "齿槽补偿只能选择模式 0–16";
  if (!Number.isFinite(c.gain) || c.gain < 0 || c.gain > 1) return "齿槽补偿增益范围为 0–1 倍";
  if (!Number.isFinite(c.current_limit) || c.current_limit < 0 || c.current_limit > Math.fround(0.1)) return "齿槽补偿电流上限范围为 0–100 mA";
  return null;
}

export function coggingConfirmed(expected: KnobCoggingConfig, actual: KnobCoggingConfig | undefined) {
  return actual !== undefined && expected.enabled === actual.enabled && expected.static_enabled === actual.static_enabled &&
    expected.mode_mask === actual.mode_mask && Math.fround(expected.gain) === Math.fround(actual.gain) &&
    Math.fround(expected.current_limit) === Math.fround(actual.current_limit);
}

export function knobEditableConfig(config: KnobConfig): KnobConfig {
  const copy = structuredClone(config);
  delete copy.voltage_limit;
  return copy;
}

const frictionlessBounds = { friction: 0.8, viscous: 0.02, scale: 10, hold_kp: 1, hold_ki: 5 } as const;
const referenceNumericBounds = {
  position: [-10000, 10000], min_position: [-10000, 10000], max_position: [-10000, 10000],
  width: [Math.PI / 180, Math.PI], endstop: [0, 20], snap: [0.5, 2], bias: [0, 1.5],
  strength: [0, 100], damping: [0, 5], scale: [0, 1], friction: [0, 0.45], click: [0, 0.45],
} as const;
const referenceNumericKeys = Object.keys(referenceNumericBounds) as (keyof typeof referenceNumericBounds)[];
const referenceScalarKeys = [...referenceNumericKeys, "bounded", "endstop_damping", "click_enabled"] as const;
export const knobReferenceEditableKeys = [...referenceScalarKeys, "magnetic_positions"] as const;
const referenceModeIds = Array.from({ length: 12 }, (_, index) => String(index + 4));

export function validateKnobReferenceConfig(config: KnobReferenceModeConfig, mode: number, version = 1): string | null {
  if (!Number.isInteger(mode) || mode < 4 || mode > 15) return "无效的参考模式编号";
  if (!config || typeof config !== "object" || Array.isArray(config) || typeof config.bounded !== "boolean") return "参考模式缺少有效的行程类型";
  for (const key of referenceNumericKeys) {
    const value = config[key];
    const [min, max] = version === 2 && key === "strength" ? [0, 1000] : version === 2 && key === "damping" ? [0, 0.5] : referenceNumericBounds[key];
    if (typeof value !== "number" || !Number.isFinite(value) || Math.fround(value) < Math.fround(min) || Math.fround(value) > Math.fround(max)) return `参考参数 ${key} 超出范围`;
  }
  if (version === 2 && (typeof config.click_enabled !== "boolean" || typeof config.endstop_damping !== "number" || !Number.isFinite(config.endstop_damping) || config.endstop_damping < 0 || config.endstop_damping > 0.5)) return "新版参考模式需要点击开关和 0–0.5 的端点阻尼";
  for (const key of ["position", "min_position", "max_position"] as const) {
    if (!Number.isInteger(config[key])) return "参考模式的初始档位与行程端点须为整数";
  }
  if (config.bounded && (config.min_position > config.max_position || config.position < config.min_position || config.position > config.max_position)) return "有限行程须包含初始档位，且起点不大于终点";
  if (Math.fround(config.bias) > Math.fround(Math.fround(config.snap) - Math.fround(0.05))) return "中心偏置须比切换点至少小 0.05";
  const magnets = config.magnetic_positions;
  if (!Array.isArray(magnets) || magnets.length > 8 || new Set(magnets).size !== magnets.length ||
      magnets.some(position => !Number.isInteger(position) || position < -10000 || position > 10000 ||
        (config.bounded && (position < config.min_position || position > config.max_position)))) return "磁吸档位须为不重复的整数，最多 8 个，且位于有效行程内";
  if (mode !== 14 && magnets.length !== 0) return "只有磁性档位模式支持磁吸档位列表";
  return null;
}

function validateReferenceBank(value: unknown, version = 1): string | null {
  if (!value || typeof value !== "object" || Array.isArray(value)) return "参考模式参数不是有效对象";
  const bank = value as KnobReferenceModes;
  if (Object.keys(bank).length !== referenceModeIds.length || referenceModeIds.some(mode => !Object.hasOwn(bank, mode))) return "参考模式参数须完整包含模式 4–15";
  for (const mode of referenceModeIds) {
    const error = validateKnobReferenceConfig(bank[mode]!, Number(mode), version);
    if (error) return `模式 ${mode}：${error}`;
  }
  return null;
}

function referenceEntryChanged(left: KnobReferenceModeConfig | undefined, right: KnobReferenceModeConfig | undefined): boolean {
  if (!left || !right) return left !== right;
  if (!Array.isArray(left.magnetic_positions) || !Array.isArray(right.magnetic_positions)) return true;
  return referenceScalarKeys.some(key => left[key] !== right[key]) ||
    left.magnetic_positions.length !== right.magnetic_positions.length ||
    left.magnetic_positions.some((value, index) => value !== right.magnetic_positions[index]);
}

export function knobReferenceChanged(draft: KnobConfig, base: KnobConfig): boolean {
  return referenceModeIds.some(mode => referenceEntryChanged(draft.reference_modes?.[mode], base.reference_modes?.[mode]));
}

const legacyModeNames = ["自由旋转", "虚拟档位", "有限行程", "弹簧回中"];
// The G431 speaks the same v1 protocol and uses the same device tag as the S3.
export function isG431Knob(sample: KnobTelemetry | null): boolean {
  return sample?.firmware?.startsWith("stm32g431-g2208-") ?? false;
}

export function knobModeCount(sample: KnobTelemetry | null): number {
  return sample?.mode_count ?? sample?.modes?.length ?? 4;
}
export function knobModeName(mode: number, sample: KnobTelemetry | null = null): string {
  return sample?.modes?.[mode] ?? (sample?.config.mode === mode ? sample.mode_name : undefined) ?? legacyModeNames[mode] ?? `模式 ${mode}`;
}
export function knobModeOptions(sample: KnobTelemetry | null): { value: number; label: string }[] {
  return Array.from({ length: knobModeCount(sample) }, (_, value) => ({ value, label: knobModeName(value, sample) }));
}

export const maxKnobCurrent = 4.5;
export const maxKnobStrength = 1000;

export function knobCurrentLimitMax(sample: KnobTelemetry | null): number {
  return sample ? Math.min(maxKnobCurrent, Number((sample.current_limit_max ?? 0.8).toFixed(6))) : maxKnobCurrent;
}
export function knobStrengthMax(sample: KnobTelemetry | null): number {
  return sample ? Math.min(maxKnobStrength, Number((sample.strength_max ?? 10).toFixed(6))) : maxKnobStrength;
}

export interface KnobDetentPeak {
  requested: number;
  target: number;
  limited: boolean;
}

export function knobDetentPeak(config: KnobConfig, profile = "smart_knob"): KnobDetentPeak | null {
  if (![1, 2].includes(config.mode) ||
    [config.width, config.strength, config.current_limit, config.snap].some(value => !Number.isFinite(value)) ||
    config.width <= 0 || config.strength < 0 || config.current_limit <= 0 || config.snap < 0.5 || config.snap > 1) return null;
  let requested: number;
  if (profile === "smart_knob") {
    const deadZone = Math.min(config.width * 0.2, Math.PI / 180);
    requested = config.strength * Math.max(config.width * config.snap - deadZone, 0);
  } else if (profile === "localized_barrier") {
    requested = config.strength * config.width / 2;
  } else return null;
  if (!Number.isFinite(requested)) return null;
  return { requested, target: Math.min(config.current_limit, requested), limited: requested >= config.current_limit };
}

// Decode the CRC-checked frame saved at shutdown. Live magnet readings
// may already be normal after the bridge has stopped.
export function knobTrackingHint(sample: KnobTelemetry): string | null {
  if (sample.fault !== "encoder_loss_of_track" && sample.fault !== "encoder_magnet_strength") return null;
  const bits = sample.fault_magnet;
  if (sample.encoder !== "MT6701" || bits === undefined || !Number.isInteger(bits) || bits < 0 || bits > 15) return null;
  const field = bits & 3;
  const code = `故障帧 0x${bits.toString(16).toUpperCase()}`;
  if (field === 1) return `${code} · 磁场过强。停机后检查磁铁是否过近、偏心或松动。`;
  if (field === 2) return `${code} · 磁场过弱。停机后检查磁铁间隙、对中和固定情况。`;
  if (field === 3) return `${code} · 磁场状态码为保留值。请检查传感器供电、接线和磁铁安装。`;
  if (!(bits & 8) || sample.fault !== "encoder_loss_of_track") return null;
  return `${code} · 故障帧未报告磁场过强或过弱。若跨挡时振动，请先降低挡位强度。静止时也失跟，请检查磁铁对中、固定和编码器供电。`;
}

export function knobMagnetStatus(sample: KnobTelemetry | null): string {
  if (!sample) return "—";
  if (["encoder_crc", "encoder_transport", "encoder_stale", "hardware_init_failed", "encoder_i2c", "encoder_magnet_or_i2c"].includes(sample.fault)) {
    return "磁场状态未知（编码器数据无效）";
  }
  if (sample.encoder === "MT6701") {
    if (sample.magnet & 0x08) return "失去角度跟踪";
    switch (sample.magnet & 0x03) {
      case 1: return "磁场过强";
      case 2: return "磁场过弱";
      case 3: return "磁场状态异常（保留值）";
      default: return sample.magnet & 0x04 ? "磁场正常 · 检测到按压" : "磁场正常";
    }
  }
  if (sample.encoder !== undefined && sample.encoder !== "AS5600") return `${sample.encoder}：状态 0x${sample.magnet.toString(16)}`;
  if (!(sample.magnet & 0x20)) return "未检测到磁铁";
  if (sample.magnet & 0x08) return "磁场过强";
  if (sample.magnet & 0x10) return "磁场过弱";
  return "磁场正常";
}

function legacyVoltageLimitMax(busVoltage: number): number {
  return Number.isFinite(busVoltage) && busVoltage >= 4.5 && busVoltage <= 30
    ? Math.min(5, busVoltage * 0.36 / Math.sqrt(3))
    : 0;
}

export function validateKnobConfig(
  c: KnobConfig,
  currentLimitMax = maxKnobCurrent,
  strengthMax = maxKnobStrength,
  voltageLimitMax = legacyVoltageLimitMax(c.bus_voltage),
  modeCount = 4,
  referenceVersion = 1,
): string | null {
  if (editableKnobKeys.some(key => !Number.isFinite(c[key])) ||
      (c.voltage_limit !== undefined && !Number.isFinite(c.voltage_limit))) return "所有参数必须是有限数值";
  if (!Number.isFinite(currentLimitMax) || currentLimitMax < 0.02 || !Number.isFinite(strengthMax) || strengthMax <= 0) return "设备参数上限无效";
  if (!Number.isFinite(voltageLimitMax) || voltageLimitMax < 0.05) return "设备电压上限无效";
  currentLimitMax = Math.min(maxKnobCurrent, currentLimitMax);
  strengthMax = Math.min(maxKnobStrength, strengthMax);
  if (c.bus_voltage < 4.5 || c.bus_voltage > 30) return "母线电压范围为 4.5–30 V";
  if (![0.15, 0.3, 0.6, 1.2].includes(c.sense_gain)) return "选择芯片支持的采样增益";
  if (c.current_limit < 0.02 || c.current_limit > currentLimitMax) return `电流限制范围为 0.02–${currentLimitMax} A`;
  if (c.voltage_limit !== undefined && (c.voltage_limit < 0.05 ||
      c.voltage_limit > Math.min(c.bus_voltage / Math.sqrt(3), voltageLimitMax))) return "旧固件电压限制超出允许范围";
  if (c.current_kp < 0 || c.current_kp > 20 || c.current_ki < 0 || c.current_ki > 1000) return "电流 PI 参数超出范围";
  if (c.width < Math.PI / 180 || c.width > Math.PI || c.snap < 0.5 || c.snap > 1) return "档距须为 1–180°，切换点须为 0.5–1";
  if (c.strength < 0 || c.strength > strengthMax) return `挡位强度范围为 0–${strengthMax}`;
  if (c.endstop < 0 || c.endstop > 20 || c.damping < 0 || c.damping > 0.5) return "手感参数超出范围";
  if (!Number.isInteger(c.min_position) || !Number.isInteger(c.max_position) || c.min_position < -10000 || c.max_position > 10000 || c.min_position > c.max_position) return "行程端点须为有序整数，范围 ±10000";
  if (!Number.isInteger(modeCount) || modeCount < 1 || modeCount > 256 || !Number.isInteger(c.mode) || c.mode < 0 || c.mode >= modeCount) return "无效的旋钮模式";
  if (c.cogging !== undefined) {
    const error = validateKnobCogging(c.cogging);
    if (error) return error;
  }
  if (c.frictionless !== undefined) {
    if (!c.frictionless || typeof c.frictionless !== "object" || Array.isArray(c.frictionless)) return "无效的无摩擦参数";
    for (const key of Object.keys(frictionlessBounds) as (keyof KnobFrictionlessConfig)[]) {
      const value = c.frictionless[key];
      if (typeof value !== "number" || !Number.isFinite(value) || value < 0 || Math.fround(value) > Math.fround(frictionlessBounds[key])) return `无摩擦参数 ${key} 超出范围`;
    }
  }
  if (c.reference_modes !== undefined) {
    const error = validateReferenceBank(c.reference_modes, referenceVersion);
    if (error) return error;
  }
  return null;
}

function isG431Port(port: SerialPortOption): boolean {
  // 1209:0001 is shared by unrelated prototypes. Require the USB product string too.
  return port.vid === 0x1209 && port.pid === 0x0001 && port.product === "SmartKnob G431";
}

export function isKnobPort(port: SerialPortOption): boolean {
  return isG431Port(port) || (port.vid === 0x303a && (port.pid === 0x1001 || port.pid === 0x4005));
}

export function sortKnobPorts(ports: SerialPortOption[]): SerialPortOption[] {
  const rank = (p: SerialPortOption) => isKnobPort(p) ? 0 : p.portType === "usb" ? 1 : 2;
  return [...ports].sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name));
}

export function knobPortLabel(port: SerialPortOption): string {
  if (isG431Port(port)) return "SmartKnob STM32G431 · USB CDC";
  if (port.vid === 0x303a && port.pid === 0x4005) return "SmartKnob USB OTG · HID 滚动 + 调参";
  return port.vid === 0x303a && port.pid === 0x1001 ? "ESP32 原生 USB" : port.product ?? port.manufacturer ?? port.portType;
}

export class KnobGateway {
  private sessionId: number | null = null;
  private tail: Promise<unknown> = Promise.resolve();
  private generation = 0;

  async initialize(): Promise<void> { if (isTauriRuntime()) await this.disconnect(); }
  isConnected(): boolean { return this.sessionId !== null; }
  ports(): Promise<SerialPortOption[]> { return isTauriRuntime() ? commands.listSerialPorts().then(sortKnobPorts) : Promise.resolve([]); }

  async connect(portName: string): Promise<void> {
    if (!isTauriRuntime()) throw new Error("USB 调参请使用桌面应用，当前为界面预览");
    const generation = ++this.generation;
    this.sessionId = null;
    const s = await commands.knobConnect(portName);
    if (!s.connected || s.sessionId === null) throw new Error("未建立旋钮会话");
    if (generation !== this.generation) {
      await commands.knobDisconnect(s.sessionId).catch(() => undefined);
      throw new Error("旋钮会话已改变");
    }
    this.sessionId = s.sessionId;
  }

  async disconnect(): Promise<void> {
    ++this.generation;
    const id = this.sessionId; this.sessionId = null;
    if (isTauriRuntime() && id !== null) await commands.knobDisconnect(id);
  }

  private enqueue<T>(fn: (id: number) => Promise<T>): Promise<T> {
    const id = this.sessionId;
    const run = async (): Promise<T> => {
      if (id === null || this.sessionId !== id) throw new Error("旋钮尚未连接或会话已改变");
      try {
        const result = await fn(id);
        if (this.sessionId !== id) throw new Error("旋钮会话已改变");
        return result;
      } catch (error) {
        if (this.sessionId === id) {
          const snap = await commands.knobSnapshot().catch(() => ({ connected: false, sessionId: null, portName: null }));
          if (this.sessionId === id && (!snap.connected || snap.sessionId !== id)) this.sessionId = null;
        }
        throw error;
      }
    };
    const result = this.tail.then(run, run);
    this.tail = result.then(() => undefined, () => undefined);
    return result;
  }

  request(op: KnobOp, config?: KnobConfig): Promise<KnobTelemetry> {
    const requestedConfig = config ? structuredClone(config) : undefined;
    return this.enqueue(id => {
      if (op === "status") {
        if (requestedConfig) throw new Error("该操作不接受旋钮参数");
        return commands.knobStatus(id);
      }
      if (op === "configure") {
        if (!requestedConfig) throw new Error("缺少旋钮参数");
        return commands.knobConfigure(id, requestedConfig);
      }
      if (op === "calibrate") {
        if (requestedConfig) throw new Error("该操作不接受旋钮参数");
        return commands.knobCalibrate(id);
      }
      if (requestedConfig) throw new Error("该操作不接受旋钮参数");
      return commands.knobCommand(id, op);
    });
  }

  configureWheel(wheel: KnobWheelConfig): Promise<KnobTelemetry> {
    const snapshot = { gain: wheel.gain };
    return this.enqueue(id => {
      const error = validateKnobWheelGain(snapshot.gain);
      if (error) throw new Error(error);
      return commands.knobWheelConfigure(id, snapshot);
    });
  }

  applyPreset(preset: number): Promise<KnobTelemetry> {
    return this.enqueue(id => {
      if (!Number.isInteger(preset) || preset < 0 || preset > 255) throw new Error("无效的设备预设编号");
      return commands.knobApplyPreset(id, preset);
    });
  }

  referenceDefaults(): Promise<KnobReferenceModes> {
    return this.enqueue(id => commands.knobReferenceDefaults(id));
  }
}

export const knobGateway = new KnobGateway();

export const knobMessages: Record<string, string> = {
  preset_invalid: "设备不支持所选手感预设，请重新读取设备",
  cogging_calibrate_first: "请先完成齿槽空载标定",
  verified_calibration_required: "请先完成电角度校准并通过质量验证",
  cogging_busy: "齿槽标定中，请等待结束或停止力反馈",
  cogging_mode_mask: "齿槽补偿只能选择模式 0–16",
  cogging_gain_range: "齿槽补偿增益范围为 0–1 倍",
  cogging_current_limit: "齿槽补偿电流上限范围为 0–100 mA",
  cogging_cancelled: "已取消齿槽标定",
  cogging_feedback: "齿槽标定期间反馈中断", cogging_timeout: "齿槽标定超时",
  cogging_speed: "标定转速过高", cogging_tracking: "转子未跟上标定轨迹",
  cogging_settle: "转子未能停稳", cogging_clipped: "标定时连续限流",
  cogging_coverage: "机械角采样覆盖不足", cogging_current_tracking: "Iq 跟踪误差过大",
  cogging_repeatability: "同向扫描重复性不足", cogging_speed_correlation: "两档转速的扫描结果不一致",
  cogging_peak: "补偿峰值超限", cogging_signal: "齿槽信号过小", cogging_verification: "双向速度验证未通过",
  idle_or_active_required: "当前正在校准或处于故障状态，暂时不能修改参数",
  none: "正常", hardware_init_failed: "硬件初始化失败，查看底层诊断后清除故障", encoder_magnet_or_i2c: "编码器通讯异常或磁铁强度不合适",
  encoder_i2c: "编码器 I²C 通讯失败，请查看错误码", encoder_missing_magnet: "编码器未检测到磁铁", encoder_magnet_strength: "编码器磁场强度超出允许范围",
  encoder_transport: "编码器接口通讯失败，请检查接线和错误码", encoder_crc: "编码器 SSI 数据 CRC 校验失败", encoder_loss_of_track: "编码器失去角度跟踪",
  encoder_not_ready: "编码器数据尚未就绪，请稍后重试", encoder_stale: "编码器角度数据过期，电机已停机",
  overcurrent: "异常过流超过保护阈值", overcurrent_isr: "采样中断检测到异常过流", control_watchdog: "控制任务超时",
  host_timeout: "上位机心跳超时，电机已停机", adc_window_or_control_deadline: "采样窗口或控制周期超时", adc_window_invalid: "电流采样窗口无效，禁止使能",
  offset_mean_drift: "电流零点漂移超限，请静置旋钮并检查电流采样电路",
  offset_mean_uncertain: "电流零点均值不稳定，请检查采样噪声",
  offset_current_noise: "电流零点采样噪声过大",
  offset_mean_out_of_range: "电流零点电压超出范围，请检查驱动器和采样连线",
  invalid_current_offsets_check_mode_gain: "电流零点无效，请检查驱动器 MODE 和 SOA/B/C 连线", keep_rotor_still_for_offsets: "零点采样时旋钮发生转动，请静置重试",
  calibration_current_tracking: "校准电流未跟随目标，请检查采样相序、增益和电流 PI", calibration_motion_mismatch_7pp: "校准运动与 7 极对数不符，请检查相序和磁铁", alignment_unstable: "对齐未稳定", calibrate_first: "请先完成电机校准",
  calibration_alignment_unstable: "校准对齐时转子未停稳",
  disable_before_save: "停机后才能保存", disable_before_electrical_config: "请先停机，再修改电气参数", idle_required: "请先停止当前动作",
  clear_fault_first: "请先清除故障", overspeed: "转速超过手动旋钮范围", encoder_jump: "编码器角度跳变", adc_saturation: "电流 ADC 饱和",
  calibration_motion_too_fast: "校准时转速过高，请静置旋钮后重试", hardware_unavailable: "电机硬件尚未就绪", control_unavailable: "旋钮控制任务不可用，请复位设备",
  current_limit_range: "电流上限超出当前固件允许范围", voltage_limit_range: "电压超出低侧采样窗口允许范围", haptic_range: "手感参数超出当前固件允许范围",
  voltage_limit_automatic: "电压上限由实时母线自动确定，无需设置", adc_transport_failure: "电流采样传输持续失步，电机已停机",
  bus_voltage_invalid: "母线电压测量无效，电机已停机", bus_voltage_stale: "母线电压数据过期，电机已停机",
  bus_voltage_not_ready: "母线电压采样尚未就绪，请稍后重试", hardware_restart_failed: "采样硬件恢复失败，请查看硬件诊断",
  sense_gain_invalid: "采样增益不受驱动器支持", pi_range: "电流 PI 参数超出范围", detent_range: "档距或切换点超出范围",
  bus_voltage_range: "母线电压须为 4.5–30 V", position_range: "行程端点超出范围", mode_invalid: "无效的旋钮模式", non_finite: "参数必须是有限数值",
  enable_first: "请先启用旋钮", disable_first: "请先停机", busy: "设备正在执行其他动作", pwm_failure: "PWM 输出失败，电机已停机", save_failed: "保存设备参数失败",
  disable_before_reference_config: "请先停机，再修改参考模式参数",
  invalid_reference_mode: "参考模式编号无效", invalid_reference_positions: "参考模式初始档位或行程范围无效",
  invalid_reference_width: "参考模式档距须为 1–180°", invalid_reference_endstop: "参考模式端点增益须为 0–20",
  invalid_reference_snap: "参考模式切换点或中心偏置无效", invalid_reference_strength: "参考模式档位增益超出当前固件允许范围",
  invalid_reference_damping: "参考模式速度阻尼超出当前固件允许范围", invalid_reference_scale: "参考模式输出倍率须为 0–1",
  invalid_reference_friction: "参考模式摩擦补偿须为 0–0.45 A", invalid_reference_click: "参考模式点击电流须为 0–0.45 A",
  invalid_reference_magnets: "磁吸档位须为有效行程内不重复的整数，最多 8 个",
  invalid_reference_endstop_damping: "端点阻尼须为 0–0.5 A·s/rad", reference_click_enabled_required: "请明确设置切档点击开关",
  reference_modes_required: "缺少参考模式参数对象", reference_config_required: "缺少完整的参考模式参数",
  reference_duplicate_field: "参考模式参数包含重复字段", reference_field_missing: "参考模式参数字段不完整",
  reference_field_range: "参考模式参数值超出允许范围", reference_bounded_required: "参考模式需要明确指定行程类型",
};
