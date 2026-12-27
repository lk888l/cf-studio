import { describe, expect, it, vi } from "vitest";
import v22 from "./__fixtures__/knob-v22-status.json";
import type { KnobTelemetry } from "./knob";
import {
  beadAt,
  braceletDelta,
  braceletFrame,
  braceletPresetsFor,
  braceletPreview,
  braceletPulses,
  braceletThemeTokens,
  DEFAULT_BRACELET_APPEARANCE,
  DEFAULT_JADE_COLOR,
  DEFAULT_WOOD_COLOR,
  hexToHsl,
  hslToHex,
  loadBraceletAppearance,
  normalizeHexColor,
  sanitizeBraceletAppearance,
  saveBraceletAppearance,
  switchBraceletMaterial,
  turn,
} from "./knob-bracelet";

function sample(position = 0, subPosition = 0, mode = 1) {
  const telemetry = structuredClone(v22) as KnobTelemetry;
  telemetry.state = "active";
  telemetry.config.mode = mode;
  telemetry.position = position;
  telemetry.sub_position = subPosition;
  return telemetry;
}

describe("SmartKnob bracelet", () => {
  it.each([12, 24, 36, 48])("maps the %i detent preset to exactly one revolution", count => {
    const frame = braceletPreview(turn, turn / count);
    expect(frame.count).toBe(count);
    expect(frame.rotation).toBeCloseTo(count);
    expect(beadAt(frame.step, count)).toBe(0);
    expect(braceletPreview(-turn, turn / count).position).toBe(-count);
  });

  it("uses position for clicks even when the encoder and the configured snap point disagree", () => {
    const before = braceletFrame(sample(9, 0.54), true, 1);
    const jitter = braceletFrame(sample(9, 0.52), true, 1);
    const after = braceletFrame(sample(10, -0.44), true, 1);
    expect(before.rotation).toBeCloseTo(9.54);
    expect(after.rotation).toBeCloseTo(9.56);
    expect(braceletDelta(before, jitter)).toBe(0);
    expect(braceletDelta(jitter, after)).toBe(1);
    expect(braceletDelta(after, before)).toBe(-1);
  });

  it("uses the applied reference geometry and reverses both parts of its logical position", () => {
    const data = sample(-2, -0.25, 12);
    data.config.reference_modes!["12"]!.width = turn / 24;
    const frame = braceletFrame(data, true, 1);
    expect(frame.count).toBe(24);
    expect(frame.position).toBe(-2);
    expect(frame.step).toBe(2);
    expect(frame.rotation).toBeCloseTo(2.25);
    data.config.mode = 16;
    data.haptic_paused = true;
    expect(braceletFrame(data, true, 1)).toMatchObject({ count: 36, step: -2, rotation: -2.25, paused: true });
  });

  it("follows the encoder while idle or in spring mode and limits end-stop travel", () => {
    const data = sample(0, 23.8);
    data.state = "idle";
    data.angle = turn / 4;
    const idle = braceletFrame(data, true, 1);
    expect(idle.rotation).toBe(9);
    data.config.mode = 3;
    data.state = "active";
    expect(braceletFrame(data, true, 1).rotation).toBe(9);
    expect(braceletFrame(sample(31, 12.1, 12), true, 1).rotation).toBeCloseTo(-31.55);
    expect(braceletDelta(idle, braceletFrame({ ...data, state: "idle", position: 4 }, true, 1))).toBe(0);
  });

  it("schedules intermediate beads in both directions across a lap with bounded work", () => {
    const start = braceletFrame(sample(34), true, 1);
    const end = braceletFrame(sample(38), true, 1);
    const forward = braceletPulses(end, braceletDelta(start, end), 100);
    expect(forward.map(p => p.bead)).toEqual([1, 0, 35, 34]);
    expect(forward.map(p => p.delay)).toEqual([12.5, 37.5, 62.5, 87.5]);
    expect(braceletPulses(start, braceletDelta(end, start), 100).map(p => p.bead)).toEqual([35, 0, 1, 2]);
    const fast = braceletPulses(end, 1_000_000, 100);
    expect(new Set(fast.map(p => p.bead)).size).toBe(36);
    expect(fast).toHaveLength(36);
    expect(fast.at(-1)?.bead).toBe(34);
    expect(braceletPulses(end, 0, 100)).toHaveLength(0);
  });

  it("never replays motion on opening, reconnecting, zeroing, mode or geometry changes", () => {
    const start = braceletFrame(sample(27), true, 1);
    const data = sample(0);
    const offline = braceletFrame(sample(21), false, 1);
    expect(offline).toEqual(braceletPreview(0));
    expect(braceletDelta(null, start)).toBe(0);
    expect(braceletDelta(braceletPreview(0), start)).toBe(0);
    expect(braceletDelta(start, offline)).toBe(0);
    expect(braceletDelta(offline, start)).toBe(0);
    expect(braceletDelta(start, braceletFrame(data, true, 2))).toBe(0);
    expect(braceletDelta(start, braceletFrame(sample(0, 0, 12), true, 1))).toBe(0);
    data.config.width = turn / 12;
    expect(braceletDelta(start, braceletFrame(data, true, 1))).toBe(0);
    const bounded = sample(11, 0, 2);
    const first = braceletFrame(bounded, true, 1);
    bounded.position = bounded.config.max_position = 4;
    expect(braceletDelta(first, braceletFrame(bounded, true, 1))).toBe(0);
  });

  it("sanitizes appearance, switches wood and jade materials naturally, and persists via localStorage", () => {
    expect(normalizeHexColor("#AABBCC")).toBe("#aabbcc");
    expect(normalizeHexColor("123456")).toBe("#123456");
    expect(normalizeHexColor("not-a-color", DEFAULT_WOOD_COLOR)).toBe(DEFAULT_WOOD_COLOR);

    expect(sanitizeBraceletAppearance(null)).toEqual(DEFAULT_BRACELET_APPEARANCE);
    expect(sanitizeBraceletAppearance({ material: "wood", color: "invalid" })).toEqual({
      material: "wood",
      color: DEFAULT_WOOD_COLOR,
    });
    expect(sanitizeBraceletAppearance({ material: "wood", color: "#AB5F2B" })).toEqual({
      material: "wood",
      color: "#ab5f2b",
    });

    // Switching from a built-in preset switches to the target material's default tone.
    expect(switchBraceletMaterial(DEFAULT_BRACELET_APPEARANCE, "wood")).toEqual({
      material: "wood",
      color: DEFAULT_WOOD_COLOR,
    });
    expect(switchBraceletMaterial({ material: "wood", color: "#ab5f2b" }, "jade")).toEqual({
      material: "jade",
      color: DEFAULT_JADE_COLOR,
    });

    // Switching from a custom user color preserves that custom color for material comparison.
    expect(switchBraceletMaterial({ material: "jade", color: "#345678" }, "wood")).toEqual({
      material: "wood",
      color: "#345678",
    });

    expect(braceletPresetsFor("jade").length).toBeGreaterThanOrEqual(6);
    expect(braceletPresetsFor("wood").length).toBeGreaterThanOrEqual(6);

    const backing = new Map<string, string>();
    vi.stubGlobal("localStorage", {
      getItem: (key: string) => backing.get(key) ?? null,
      setItem: (key: string, value: string) => { backing.set(key, value); },
    });
    try {
      expect(loadBraceletAppearance()).toEqual(DEFAULT_BRACELET_APPEARANCE);
      saveBraceletAppearance({ material: "wood", color: "#B88248" });
      expect(loadBraceletAppearance()).toEqual({ material: "wood", color: "#b88248" });
      backing.set("cf-gui.knob-bracelet.appearance.v1", "{broken");
      expect(loadBraceletAppearance()).toEqual(DEFAULT_BRACELET_APPEARANCE);
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("derives valid HSL conversions and ambient theme tokens across jade, wood, and extreme colors", () => {
    for (const hex of ["#000000", "#ffffff", "#168975", "#822d24", "#ab5f2b"]) {
      const { h, s, l } = hexToHsl(hex);
      expect(hslToHex(h, s, l)).toBe(hex);
    }
    expect(braceletThemeTokens(DEFAULT_BRACELET_APPEARANCE)).toEqual({
      glowPrimary: "#27534680",
      glowSecondary: "#113f406e",
      bgStart: "#102f2d",
      bgEnd: "#081b1d",
      panelBg: "#081b1deb",
      stageCore: "#11393340",
      stageRim: "#73f4c809",
    });
    const woodTheme = braceletThemeTokens({ material: "wood", color: "#822d24" });
    expect(woodTheme.bgStart).toMatch(/^#[0-9a-f]{6}$/);
    expect(woodTheme.bgEnd).toMatch(/^#[0-9a-f]{6}$/);
    expect(woodTheme.glowPrimary).toMatch(/^#[0-9a-f]{8}$/);
  });
});
