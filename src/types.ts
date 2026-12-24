import type {
  BluetoothDeviceOption_Deserialize,
  ConnectionMode,
  ConnectionTarget,
  DeviceCapabilities,
  MotionTargetRequest,
} from "./bindings";

export type { ConnectionMode, ConnectionTarget, DeviceCapabilities };
export type BluetoothDeviceOption = BluetoothDeviceOption_Deserialize;
export type MotionTarget = MotionTargetRequest;

export type PageId =
  | "overview"
  | "kinematics"
  | "tuning"
  | "control"
  | "calibration"
  | "firmware"
  | "diagnostics";

export type ConnectionChoice = ConnectionTarget | "ble" | "mock";

export interface SerialPortOption {
  name: string;
  portType: string;
  vid?: number | null;
  pid?: number | null;
  manufacturer?: string | null;
  product?: string | null;
  serialNumber?: string | null;
}

export interface SerialConfig {
  mode: "mock" | "serial" | "ble";
  connectionTarget?: ConnectionTarget;
  portName?: string;
  bleDeviceId?: string;
  baudRate: number;
  allowUnsafeWrites: boolean;
}

export interface ConnectionSnapshot {
  mode: ConnectionMode;
  connectionTarget?: ConnectionTarget;
  label: string;
  sessionId?: number;
  connectedAt?: number;
  baudRate?: number;
  telemetryEnabled: boolean;
  writesUnlocked: boolean;
}

export interface TelemetrySample {
  timestamp: number;
  imuTimestamp?: number;
  rpmTimestamp?: number;
  roll: number;
  pitch: number;
  yaw: number;
  leftRpm: number;
  rightRpm: number;
  targetHeight?: number;
  linkQuality?: number;
  batteryVoltage?: number;
  accelerationNormG?: number;
  accelerationTrusted?: boolean;
}

export interface TelemetrySubscription {
  imu: boolean;
  rpm: boolean;
}

export type ConsoleDirection = "rx" | "tx" | "system";

export interface ConsoleEntry {
  id: string;
  timestamp: number;
  direction: ConsoleDirection;
  text: string;
}

export type ParameterGroupId = "attitude" | "velocity" | "steering" | "roll" | "geometry";
export type ParameterSupport = "supported" | "derived" | "reserved";

export interface ParameterDefinition {
  id: string;
  group: ParameterGroupId;
  label: string;
  symbol: string;
  description: string;
  unit?: string;
  min: number;
  max: number;
  step: number;
  defaultValue: number;
  decimals: number;
  support: ParameterSupport;
  command?: string;
  flag?: "p" | "i" | "d";
  warning?: string;
}

export type ParameterValues = Record<string, number>;

export interface ParameterProfile {
  id: string;
  name: string;
  description: string;
  updatedAt: number;
  values: ParameterValues;
  builtIn?: boolean;
}

export type DeviceEvent =
  | { type: "telemetry"; sample: TelemetrySample }
  | { type: "console"; entry: ConsoleEntry }
  | { type: "disconnected"; reason?: string };

export type ProductId =
  | "wl1"
  | "piano"
  | "gamebox"
  | "nfc"
  | "sticks3"
  | "pet"
  | "knob"
  | "motor"
  | "programmer";

export type ThemeMode = "light" | "dark" | "system";

export interface PersonalizationSettings {
  accent: "azure" | "violet" | "coral" | "mint";
  themeMode: ThemeMode;
  glassStrength: "soft" | "balanced" | "clear";
  reducedMotion: boolean;
  compactTelemetry: boolean;
  robotName: string;
  ledColor: string;
  bootPose: "balanced" | "low" | "last";
  recentProducts: ProductId[];
}

export interface CalibrationDraft {
  imuRollBias: number;
  imuPitchBias: number;
  imuYawBias: number;
  angleBias: number;
  legHeight: number;
  updatedAt?: number;
}
