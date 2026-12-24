import type { KnobState, KnobTelemetry } from "./knob";

export const turn = Math.PI * 2;
const defaultPitch = turn / 36;
export const braceletChannel = (id: number) => `knob-bracelet-${id}`;

export type BraceletMaterial = "jade" | "wood";

export interface BraceletAppearance {
  material: BraceletMaterial;
  color: string;
}

export interface BraceletPreset {
  id: string;
  name: string;
  material: BraceletMaterial;
  color: string;
}

export const DEFAULT_JADE_COLOR = "#168975";
export const DEFAULT_WOOD_COLOR = "#822d24";

export const DEFAULT_BRACELET_APPEARANCE: BraceletAppearance = {
  material: "jade",
  color: DEFAULT_JADE_COLOR,
};

export const BRACELET_PRESETS: readonly BraceletPreset[] = [
  { id: "jade-emerald", name: "翡翠绿", material: "jade", color: "#168975" },
  { id: "jade-white", name: "和田白", material: "jade", color: "#c5cbb0" },
  { id: "jade-amber", name: "蜜蜡金", material: "jade", color: "#c67020" },
  { id: "jade-agate", name: "南红玛瑙", material: "jade", color: "#b83228" },
  { id: "jade-lapis", name: "青金蓝", material: "jade", color: "#265ca3" },
  { id: "jade-violet", name: "紫罗兰", material: "jade", color: "#7e52a0" },
  { id: "wood-rosewood", name: "小叶紫檀", material: "wood", color: "#822d24" },
  { id: "wood-huali", name: "黄花梨", material: "wood", color: "#ab5f2b" },
  { id: "wood-sandalwood", name: "老山檀香", material: "wood", color: "#b88248" },
  { id: "wood-agarwood", name: "沉香木", material: "wood", color: "#6f4e37" },
  { id: "wood-nanmu", name: "金丝楠木", material: "wood", color: "#9c7a36" },
  { id: "wood-ebony", name: "乌木黑檀", material: "wood", color: "#3b3330" },
];

const APPEARANCE_STORAGE_KEY = "cf-gui.knob-bracelet.appearance.v1";

export function braceletPresetsFor(material: BraceletMaterial): BraceletPreset[] {
  return BRACELET_PRESETS.filter(preset => preset.material === material);
}

export function normalizeHexColor(value: unknown, fallback = DEFAULT_JADE_COLOR): string {
  if (typeof value !== "string") return fallback;
  const match = /^#?([0-9a-f]{6})$/i.exec(value.trim());
  return match ? `#${match[1]!.toLowerCase()}` : fallback;
}

export function sanitizeBraceletAppearance(value: unknown): BraceletAppearance {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    return { ...DEFAULT_BRACELET_APPEARANCE };
  }
  const candidate = value as Record<string, unknown>;
  const material: BraceletMaterial = candidate.material === "wood" ? "wood" : "jade";
  const fallback = material === "wood" ? DEFAULT_WOOD_COLOR : DEFAULT_JADE_COLOR;
  return {
    material,
    color: normalizeHexColor(candidate.color, fallback),
  };
}

export function switchBraceletMaterial(current: BraceletAppearance, material: BraceletMaterial): BraceletAppearance {
  if (current.material === material) return current;
  const color = normalizeHexColor(current.color, current.material === "wood" ? DEFAULT_WOOD_COLOR : DEFAULT_JADE_COLOR);
  const usingCurrentPreset = braceletPresetsFor(current.material).some(preset => preset.color === color);
  return {
    material,
    color: usingCurrentPreset ? (material === "wood" ? DEFAULT_WOOD_COLOR : DEFAULT_JADE_COLOR) : color,
  };
}

export function loadBraceletAppearance(): BraceletAppearance {
  try {
    if (typeof localStorage === "undefined") return { ...DEFAULT_BRACELET_APPEARANCE };
    const raw = localStorage.getItem(APPEARANCE_STORAGE_KEY);
    if (!raw) return { ...DEFAULT_BRACELET_APPEARANCE };
    return sanitizeBraceletAppearance(JSON.parse(raw));
  } catch {
    return { ...DEFAULT_BRACELET_APPEARANCE };
  }
}

export function saveBraceletAppearance(appearance: BraceletAppearance): void {
  try {
    if (typeof localStorage === "undefined") return;
    localStorage.setItem(APPEARANCE_STORAGE_KEY, JSON.stringify(sanitizeBraceletAppearance(appearance)));
  } catch {
    // Keep the active selection in memory when browser storage is unavailable.
  }
}

export interface BraceletThemeTokens {
  glowPrimary: string;
  glowSecondary: string;
  bgStart: string;
  bgEnd: string;
  panelBg: string;
  stageCore: string;
  stageRim: string;
}

interface Hsl { h: number; s: number; l: number }

export function hexToHsl(hex: string): Hsl {
  const normalized = normalizeHexColor(hex);
  const r = Number.parseInt(normalized.slice(1, 3), 16) / 255;
  const g = Number.parseInt(normalized.slice(3, 5), 16) / 255;
  const b = Number.parseInt(normalized.slice(5, 7), 16) / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  const d = max - min;
  if (d === 0) return { h: 0, s: 0, l };
  const s = d / (1 - Math.abs(2 * l - 1));
  let h = 0;
  if (max === r) h = ((g - b) / d + (g < b ? 6 : 0)) * 60;
  else if (max === g) h = ((b - r) / d + 2) * 60;
  else h = ((r - g) / d + 4) * 60;
  return { h, s, l };
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

export function hslToHex(h: number, s: number, l: number): string {
  const hue = ((h % 360) + 360) % 360;
  const sat = clamp(s, 0, 1);
  const light = clamp(l, 0, 1);
  const c = (1 - Math.abs(2 * light - 1)) * sat;
  const x = c * (1 - Math.abs(((hue / 60) % 2) - 1));
  const m = light - c / 2;
  let r = 0, g = 0, b = 0;
  if (hue < 60) [r, g, b] = [c, x, 0];
  else if (hue < 120) [r, g, b] = [x, c, 0];
  else if (hue < 180) [r, g, b] = [0, c, x];
  else if (hue < 240) [r, g, b] = [0, x, c];
  else if (hue < 300) [r, g, b] = [x, 0, c];
  else [r, g, b] = [c, 0, x];
  const channel = (v: number) => Math.round(clamp(v + m, 0, 1) * 255).toString(16).padStart(2, "0");
  return `#${channel(r)}${channel(g)}${channel(b)}`;
}

export function withHexAlpha(hex: string, alpha: number): string {
  const byte = Math.round(clamp(alpha, 0, 1) * 255).toString(16).padStart(2, "0");
  return `${normalizeHexColor(hex)}${byte}`;
}

export function braceletThemeTokens(appearance: BraceletAppearance): BraceletThemeTokens {
  const clean = sanitizeBraceletAppearance(appearance);
  if (clean.material === "jade" && clean.color === DEFAULT_JADE_COLOR) {
    return {
      glowPrimary: "#27534680",
      glowSecondary: "#113f406e",
      bgStart: "#102f2d",
      bgEnd: "#081b1d",
      panelBg: "#081b1deb",
      stageCore: "#11393340",
      stageRim: "#73f4c809",
    };
  }
  const { h, s } = hexToHsl(clean.color);
  const baseHue = clean.material === "wood" && s < 0.08 ? 26 : h;
  const baseSat = clean.material === "wood" ? clamp(s * 0.48, 0.16, 0.42) : clamp(s * 0.45, 0.1, 0.42);
  const bgEnd = hslToHex(baseHue + 8, clamp(baseSat * 0.85, 0.08, 0.32), 0.07);
  return {
    glowPrimary: withHexAlpha(hslToHex(baseHue - 6, clamp(baseSat * 1.15, 0.12, 0.5), 0.24), 0.5),
    glowSecondary: withHexAlpha(hslToHex(baseHue + 14, clamp(baseSat * 1.1, 0.1, 0.48), 0.16), 0.43),
    bgStart: hslToHex(baseHue, clamp(baseSat * 0.9, 0.08, 0.36), 0.125),
    bgEnd,
    panelBg: withHexAlpha(bgEnd, 0.92),
    stageCore: withHexAlpha(hslToHex(baseHue, clamp(baseSat, 0.1, 0.42), 0.15), 0.28),
    stageRim: withHexAlpha(hslToHex(baseHue - 4, clamp(baseSat * 1.3, 0.12, 0.65), 0.68), 0.045),
  };
}

export interface BraceletMessage {
  frame: BraceletFrame;
  reducedMotion: boolean;
}

/** Only the display data travels to the second window. Positions are in bead spacings. */
export interface BraceletFrame {
  state: KnobState | "preview" | "snapshot";
  origin: string;
  count: number;
  pitch: number;
  position: number;
  step: number;
  rotation: number;
  angle: number;
  velocity: number;
  paused: boolean;
}

function beadCount(pitch: number): number {
  // Match the 12/24/36/48 presets. Outside this range prioritize one bead per step.
  return Math.min(48, Math.max(12, Math.round(turn / pitch)));
}

export function braceletPreview(angle: number, width = defaultPitch): BraceletFrame {
  const pitch = Number.isFinite(width) && width > 0 ? width : defaultPitch;
  const rotation = angle / pitch;
  const position = Math.round(rotation);
  return {
    state: "preview", origin: `preview/${pitch}`, count: beadCount(pitch), pitch,
    position, step: position, rotation, angle, velocity: 0, paused: false,
  };
}

export function braceletFrame(sample: KnobTelemetry, connected: boolean, epoch: number): BraceletFrame {
  const { state, config, angle, velocity, position, sub_position } = sample;
  const { mode } = config;
  // ReferenceHaptics counts down on positive rotation. Frictionless (16)
  // still runs the ordinary free-rotation tracker.
  const reference = mode >= 4 && mode <= 15;
  const geometry = reference ? config.reference_modes?.[String(mode)] : config;
  const pitch = geometry?.width ?? defaultPitch;
  const count = beadCount(pitch);
  const step = reference ? -position : position;
  const bounded = mode === 2 || (reference && config.reference_modes?.[String(mode)]?.bounded);
  const bounds = bounded ? [geometry?.min_position, geometry?.max_position] : [];
  // At an end stop sub_position can be many turns beyond the last detent.
  // Idle and spring mode have a moving encoder but no advancing detent lattice.
  const offset = Math.max(-0.55, Math.min(0.55, sub_position));
  const rotation = state === "active" && mode !== 3
    ? step + (reference ? -offset : offset)
    : angle / turn * count;
  return {
    state: connected ? state : "snapshot",
    origin: [epoch, state, mode, pitch, ...bounds].join("/"),
    count, pitch, position, step, rotation, angle, velocity, paused: !!sample.haptic_paused,
  };
}

export function beadAt(step: number, count: number): number {
  return ((-step % count) + count) % count;
}

/** Never infer a crossing from encoder noise, a reset, or a changed configuration. */
export function braceletDelta(previous: BraceletFrame | null, next: BraceletFrame): number {
  if (!previous || previous.state !== next.state || previous.origin !== next.origin ||
      (next.state !== "active" && next.state !== "preview")) return 0;
  const delta = next.step - previous.step;
  return Number.isSafeInteger(delta) ? delta : 0;
}

export function braceletPulses(frame: BraceletFrame, delta: number, duration: number) {
  const steps = Math.abs(delta);
  // Keep the newest pulse for each physical bead, even for multi-turn jumps.
  return Array.from({ length: Math.min(steps, frame.count) }, (_, i) => {
    const remaining = Math.min(steps, frame.count) - i - 1;
    return {
      bead: beadAt(frame.step - Math.sign(delta) * remaining, frame.count),
      delay: duration * (1 - (remaining + 0.5) / steps),
    };
  });
}
