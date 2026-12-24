import {
  beadAt,
  braceletPulses,
  DEFAULT_BRACELET_APPEARANCE,
  DEFAULT_JADE_COLOR,
  hexToHsl,
  hslToHex,
  normalizeHexColor,
  sanitizeBraceletAppearance,
  turn,
  withHexAlpha,
  type BraceletAppearance,
  type BraceletFrame,
} from "../../lib/knob-bracelet";

type Context = CanvasRenderingContext2D;
const jade = ["#c2f7d9", "#63cba9", "#168975", "#074d4a", "#062a31"];
const deepJade = ["#82dcbe", "#32af99", "#086760", "#063f40", "#031f29"];
const ivory = ["#fffde8", "#efedcb", "#c9d0aa", "#8d9e85", "#53645e"];
const amber = ["#ffefb1", "#f3b252", "#c67020", "#883a12", "#492113"];
const turquoise = ["#cbf8ef", "#68cfc7", "#1f9490", "#0e565c", "#072c34"];

function clamp(value: number, min: number, max: number) {
  return Math.min(max, Math.max(min, value));
}

function fract(value: number) {
  return value - Math.floor(value);
}

export interface JadePaletteSet {
  primary: string[];
  secondary: string[];
  main: string[];
  side: string[];
}

export interface WoodGrainColors {
  darkGrain: string;
  lightGrain: string;
  pore: string;
  silk: string;
  bounce: string;
}

export interface WoodPaletteSet {
  primary: string[];
  secondary: string[];
  main: string[];
  side: string[];
  grain: WoodGrainColors;
}

export function jadeBeadPalettes(color: string): JadePaletteSet {
  const hex = normalizeHexColor(color, DEFAULT_JADE_COLOR);
  if (hex === DEFAULT_JADE_COLOR) {
    return { primary: jade, secondary: deepJade, main: amber, side: ivory };
  }
  const { h, s, l } = hexToHsl(hex);
  const midL = clamp(l, 0.14, 0.78);
  const primary = [
    hslToHex(h - 10, clamp(s * 0.9, 0.08, 0.85), clamp(midL + 0.44, 0.56, 0.96)),
    hslToHex(h - 5, clamp(s * 0.96, 0.06, 0.9), clamp(midL + 0.21, 0.34, 0.88)),
    hslToHex(h, s, midL),
    hslToHex(h + 8, clamp(s * 1.06, 0.04, 0.95), clamp(midL * 0.54, 0.06, 0.58)),
    hslToHex(h + 14, clamp(s * 1.04, 0.04, 0.92), clamp(midL * 0.32, 0.03, 0.36)),
  ];
  const secondary = [
    hslToHex(h - 6, clamp(s * 0.86, 0.06, 0.8), clamp(midL + 0.34, 0.46, 0.9)),
    hslToHex(h - 2, clamp(s * 0.92, 0.05, 0.86), clamp(midL + 0.14, 0.26, 0.82)),
    hslToHex(h + 4, clamp(s * 1.02, 0.04, 0.92), clamp(midL * 0.84, 0.1, 0.7)),
    hslToHex(h + 10, clamp(s * 1.04, 0.04, 0.92), clamp(midL * 0.45, 0.05, 0.5)),
    hslToHex(h + 16, clamp(s * 1.02, 0.04, 0.9), clamp(midL * 0.26, 0.02, 0.3)),
  ];
  const warmAmber = s > 0.25 && h >= 15 && h <= 65;
  const lightBody = l > 0.68;
  return {
    primary,
    secondary,
    main: warmAmber ? jade : amber,
    side: lightBody ? jade : ivory,
  };
}

export function woodBeadPalettes(color: string): WoodPaletteSet {
  const hex = normalizeHexColor(color);
  const { h, s, l } = hexToHsl(hex);
  const midL = clamp(l, 0.12, 0.72);
  const primary = [
    hslToHex(h + 5, clamp(s * 0.86, 0.08, 0.72), clamp(midL + 0.24, 0.34, 0.86)),
    hslToHex(h + 2, clamp(s * 0.94, 0.06, 0.78), clamp(midL + 0.11, 0.22, 0.78)),
    hslToHex(h, clamp(s, 0, 0.84), midL),
    hslToHex(h - 4, clamp(s * 1.02, 0.05, 0.86), clamp(midL * 0.56, 0.06, 0.46)),
    hslToHex(h - 7, clamp(s * 0.92, 0.04, 0.8), clamp(midL * 0.3, 0.03, 0.24)),
  ];
  const secondary = [
    hslToHex(h + 4, clamp(s * 0.84, 0.07, 0.7), clamp(midL + 0.18, 0.28, 0.8)),
    hslToHex(h + 1, clamp(s * 0.92, 0.06, 0.76), clamp(midL + 0.06, 0.18, 0.72)),
    hslToHex(h - 2, clamp(s * 0.98, 0.05, 0.82), clamp(midL * 0.86, 0.09, 0.64)),
    hslToHex(h - 5, clamp(s * 1.0, 0.04, 0.84), clamp(midL * 0.48, 0.05, 0.4)),
    hslToHex(h - 8, clamp(s * 0.9, 0.04, 0.78), clamp(midL * 0.25, 0.02, 0.2)),
  ];
  const grain: WoodGrainColors = {
    darkGrain: withHexAlpha(hslToHex(h - 8, clamp(s * 1.05, 0.08, 0.82), clamp(midL * 0.26, 0.03, 0.22)), 0.44),
    lightGrain: withHexAlpha(hslToHex(h + 8, clamp(s * 0.78, 0.08, 0.7), clamp(midL + 0.24, 0.36, 0.88)), 0.24),
    pore: withHexAlpha(hslToHex(h - 10, clamp(s * 0.9, 0.05, 0.7), clamp(midL * 0.16, 0.02, 0.14)), 0.38),
    silk: withHexAlpha(hslToHex(h + 14, clamp(s * 0.75, 0.14, 0.72), clamp(midL + 0.32, 0.52, 0.92)), 0.16),
    bounce: withHexAlpha(hslToHex(h + 4, clamp(s * 0.85, 0.08, 0.72), clamp(midL + 0.12, 0.24, 0.72)), 0.22),
  };
  const goldenWood = s > 0.22 && h >= 24 && h <= 62 && midL > 0.3;
  const lightWood = midL > 0.62;
  return {
    primary,
    secondary,
    main: goldenWood ? turquoise : amber,
    side: lightWood ? turquoise : ivory,
    grain,
  };
}

function circle(ctx: Context, x: number, y: number, radius: number) {
  ctx.beginPath();
  ctx.arc(x, y, radius, 0, turn);
}

function glow(ctx: Context, x: number, y: number, radius: number, color: string) {
  const light = ctx.createRadialGradient(x, y, 0, x, y, radius);
  light.addColorStop(0, color);
  light.addColorStop(1, "transparent");
  ctx.fillStyle = light;
  ctx.fillRect(x - radius, y - radius, radius * 2, radius * 2);
}

// Cache the stone bodies. Keep the light source fixed in the room as the beads turn.
function stone(colors: string[], seed: number) {
  const surface = document.createElement("canvas");
  surface.width = surface.height = 144;
  const ctx = surface.getContext("2d")!;
  ctx.translate(72, 72);
  circle(ctx, 0, 0, 71);
  ctx.clip();
  const body = ctx.createRadialGradient(-28, -40, 1, 0, 0, 80);
  colors.forEach((color, i) => { body.addColorStop(i / (colors.length - 1), color); });
  ctx.fillStyle = body;
  ctx.fillRect(-72, -72, 144, 144);
  // Fine, differently oriented mineral inclusions beneath the polished surface.
  ctx.save();
  ctx.rotate(seed * 2.4);
  for (let i = 0; i < 75; i++) {
    const y = Math.sin(i * 17 + seed) * 66;
    const bend = Math.cos(i * 0.4 + seed) * 38;
    ctx.beginPath();
    ctx.moveTo(-72, y + bend);
    ctx.bezierCurveTo(-16, y - bend, 8, y + 30, 72, y - 10);
    ctx.lineWidth = 0.5 + (i % 7) ** 2 * 0.28;
    ctx.strokeStyle = i % 3 ? "#fffce112" : "#001b2512";
    ctx.stroke();
  }
  ctx.restore();
  glow(ctx, 16, 42, 66, colors[1]!);
  const rim = ctx.createRadialGradient(0, 0, 48, 0, 0, 71);
  rim.addColorStop(0, "transparent");
  rim.addColorStop(0.78, "#00101355");
  rim.addColorStop(1, "#f0fff39c");
  ctx.fillStyle = rim;
  ctx.fillRect(-72, -72, 144, 144);
  glow(ctx, -26, -36, 30, "#ffffffb3");
  ctx.fillStyle = "#ffffffde";
  for (const [x, y, w, h] of [[-26, -39, 15, 7], [-43, -23, 4, 3]] as const) {
    ctx.beginPath();
    ctx.ellipse(x, y, w, h, -0.64, 0, turn);
    ctx.fill();
  }
  ctx.beginPath();
  ctx.arc(0, 0, 59, 0.45, 1.24);
  ctx.lineWidth = 2;
  ctx.strokeStyle = "#fff9cf9c";
  ctx.stroke();
  return surface;
}

// Turned wooden bead: layered growth rings, fine timber pores, spherical shadow falloff, and waxed satin sheen.
function woodBead(colors: string[], grain: WoodGrainColors, seed: number) {
  const surface = document.createElement("canvas");
  surface.width = surface.height = 144;
  const ctx = surface.getContext("2d")!;
  ctx.translate(72, 72);
  circle(ctx, 0, 0, 71);
  ctx.clip();

  const body = ctx.createRadialGradient(-25, -34, 4, 4, 6, 86);
  colors.forEach((color, i) => { body.addColorStop(i / (colors.length - 1), color); });
  ctx.fillStyle = body;
  ctx.fillRect(-72, -72, 144, 144);

  ctx.save();
  ctx.rotate(seed * 1.85 + 0.32);

  // Flowing timber grain bands curving around the turned sphere.
  for (let i = 0; i < 28; i++) {
    const y = -78 + i * 5.8 + Math.sin(i * 1.3 + seed) * 2.2;
    const normY = clamp(y / 82, -1, 1);
    const bulge = (1 - normY * normY) * 14 * (y >= 0 ? 1 : -1);
    const wave = Math.sin(i * 0.72 + seed * 1.7) * 8.5;
    ctx.beginPath();
    ctx.moveTo(-84, y + wave * 0.4);
    ctx.bezierCurveTo(-28, y + bulge - wave, 26, y + bulge + wave * 0.7, 84, y - wave * 0.35);
    ctx.lineWidth = 1.1 + (i % 4) * 0.58;
    ctx.strokeStyle = i % 3 === 0 ? grain.lightGrain : grain.darkGrain;
    ctx.stroke();
  }

  // Asymmetric cathedral / eye growth rings characteristic of turned hardwood beads.
  const cx = Math.cos(seed * 2.1 + 0.6) * 26;
  const cy = Math.sin(seed * 1.6 + 0.9) * 24;
  for (let ring = 1; ring <= 9; ring++) {
    const rx = ring * 13.5 + (seed % 3) * 2;
    const ry = ring * 5.6 + Math.sin(ring + seed) * 1.4;
    ctx.beginPath();
    ctx.ellipse(cx, cy, rx, ry, Math.sin(seed) * 0.14, 0, turn);
    ctx.lineWidth = ring % 2 === 0 ? 1.5 : 1.05;
    ctx.strokeStyle = ring % 3 === 0 ? grain.lightGrain : grain.darkGrain;
    ctx.stroke();
  }

  // Fine wood vessels / pores and subtle chatoyant golden fibers.
  ctx.lineCap = "round";
  for (let k = 0; k < 105; k++) {
    const px = (fract(Math.sin(k * 12.9898 + seed * 78.233) * 43758.5453) * 2 - 1) * 70;
    const py = (fract(Math.sin(k * 39.346 + seed * 11.135) * 24634.6345) * 2 - 1) * 70;
    const len = 4.5 + fract(Math.sin(k * 73.156 + seed * 29.7) * 15731.743) * 9.5;
    const curve = Math.sin(py * 0.08 + seed) * 1.6;
    ctx.beginPath();
    ctx.moveTo(px - len / 2, py);
    ctx.quadraticCurveTo(px, py + curve, px + len / 2, py + curve * 0.3);
    ctx.lineWidth = 0.6 + (k % 3) * 0.24;
    ctx.strokeStyle = k % 3 === 0 ? grain.silk : grain.pore;
    ctx.stroke();
  }
  ctx.restore();

  // Wrap spherical volume shading over the wood grain so edges recede naturally.
  const shade = ctx.createRadialGradient(-24, -34, 16, 0, 0, 74);
  shade.addColorStop(0, "transparent");
  shade.addColorStop(0.52, "transparent");
  shade.addColorStop(0.82, "#1207025e");
  shade.addColorStop(1, "#070200b8");
  ctx.fillStyle = shade;
  ctx.fillRect(-72, -72, 144, 144);

  glow(ctx, 20, 40, 52, grain.bounce);
  glow(ctx, -24, -32, 34, "#fff2d945");

  // Satin waxed patina highlight instead of glassy gemstone reflection.
  ctx.fillStyle = "#fff4de4a";
  ctx.beginPath();
  ctx.ellipse(-24, -36, 18, 9.5, -0.62, 0, turn);
  ctx.fill();
  ctx.fillStyle = "#fff6e538";
  ctx.beginPath();
  ctx.ellipse(-40, -21, 5.5, 3.2, -0.62, 0, turn);
  ctx.fill();

  ctx.beginPath();
  ctx.arc(0, 0, 68, -2.55, -1.05);
  ctx.lineWidth = 1.6;
  ctx.strokeStyle = "#ffe9c736";
  ctx.stroke();

  ctx.beginPath();
  ctx.arc(0, 0, 60, 0.5, 1.2);
  ctx.lineWidth = 1.5;
  ctx.strokeStyle = "#ffdfba2a";
  ctx.stroke();

  return surface;
}

function buildBeadTextures(appearance: BraceletAppearance): HTMLCanvasElement[] {
  const clean = sanitizeBraceletAppearance(appearance);
  if (clean.material === "wood") {
    const palettes = woodBeadPalettes(clean.color);
    const body = [palettes.primary, palettes.secondary, palettes.primary, palettes.primary, palettes.secondary];
    return [
      stone(palettes.main, 0),
      stone(palettes.side, 1),
      ...body.map((colors, index) => woodBead(colors, palettes.grain, index + 2)),
    ];
  }
  const palettes = jadeBeadPalettes(clean.color);
  const body = [palettes.primary, palettes.secondary, palettes.primary, palettes.primary, palettes.secondary];
  return [
    stone(palettes.main, 0),
    stone(palettes.side, 1),
    ...body.map((colors, index) => stone(colors, index)),
  ];
}

function spacer(ctx: Context, theta: number, orbit: number, size: number) {
  ctx.save();
  ctx.rotate(theta);
  ctx.translate(0, -orbit);
  ctx.scale(size, size);
  const metal = ctx.createLinearGradient(0, -0.6, 0, 0.6);
  ["#915420", "#fff3b9", "#d39440", "#fff0af", "#81451c"].forEach((color, i) => { metal.addColorStop(i / 4, color); });
  ctx.fillStyle = metal;
  ctx.beginPath();
  ctx.roundRect(-0.15, -0.6, 0.3, 1.2, 0.11);
  ctx.fill();
  ctx.fillStyle = "#663612a0";
  ctx.fillRect(-0.025, -0.6, 0.05, 1.2);
  ctx.restore();
}

interface Pulse { start: number; strength: number }
const pulseMs = 460;

function draw(ctx: Context, stones: HTMLCanvasElement[], frame: BraceletFrame, rotation: number, pulses: Map<number, Pulse>, now: number) {
  const { count } = frame;
  const spacing = turn / count;
  const orbit = 214 / (1 + 0.93 * Math.sin(spacing / 2));
  const radius = 214 - orbit;
  const scale = ctx.canvas.width / 500;
  ctx.setTransform(scale, 0, 0, scale, 250 * scale, 250 * scale);
  ctx.clearRect(-250, -250, 500, 500);
  const angle = (i: number) => (i + rotation) * spacing;
  const main = Math.floor(count / 2);
  const side = Math.round(count / 4);
  const focus = beadAt(Math.abs(frame.step - rotation) <= 0.55 ? frame.step : Math.round(rotation), count);

  circle(ctx, 0, 0, orbit);
  ctx.lineWidth = 3;
  ctx.strokeStyle = "#c38a49";
  ctx.stroke();
  for (const i of [main, side, count - side]) {
    spacer(ctx, angle(i - 0.5), orbit, radius);
    spacer(ctx, angle(i + 0.5), orbit, radius);
  }

  for (let i = 0; i < count; i++) {
    const pulse = pulses.get(i);
    const age = pulse ? (now - pulse.start) / pulseMs : 1;
    const t = age < 0 ? 1 : Math.min(age, 1);
    const lift = t < 0.6 ? Math.sin(t / 0.6 * Math.PI) * (1 - t) : 0;
    const reach = orbit + lift * Math.min(9, radius * 0.42);
    const x = Math.sin(angle(i)) * reach;
    const y = -Math.cos(angle(i)) * reach;
    const size = radius * (1 + lift * 0.12);
    const texture = i === main ? 0 : i === side || i === count - side ? 1 : 2 + i % (stones.length - 2);
    glow(ctx, x + 0.1 * size, y + 0.45 * size, 1.55 * size, "#010b0de8");
    if (t < 1 || i === focus) {
      glow(ctx, x, y, 2.1 * size, t < 1 ? "#ffbc45" : "#eaba646e");
      circle(ctx, x, y, size + 2.3);
      ctx.lineWidth = 1.7;
      ctx.strokeStyle = "#f7d997";
      ctx.stroke();
    }
    ctx.drawImage(stones[texture]!, x - size, y - size, 2 * size, 2 * size);
    if (pulse && t < 1) {
      ctx.globalAlpha = (1 - t) ** 2;
      circle(ctx, x, y, size);
      ctx.fillStyle = "#ffcb5d9e";
      ctx.fill();
      for (const ring of [0, 0.18]) {
        if (t < ring) continue;
        circle(ctx, x, y, size + (1 - (1 - t + ring) ** 3) * pulse.strength * 31);
        ctx.lineWidth = 2 - t;
        ctx.strokeStyle = "#ffe4a1";
        ctx.stroke();
      }
      ctx.globalAlpha = 1;
    }
  }
}

export function createBraceletScene(
  canvas: HTMLCanvasElement,
  initialAppearance: BraceletAppearance = DEFAULT_BRACELET_APPEARANCE,
) {
  const ctx = canvas.getContext("2d")!;
  let appearance = sanitizeBraceletAppearance(initialAppearance);
  let stones = buildBeadTextures(appearance);
  const pulses = new Map<number, Pulse>();
  const reduce = matchMedia("(prefers-reduced-motion: reduce)");
  let frame: BraceletFrame | null = null;
  let request = 0, from = 0, start = 0, duration = 0, lastSample = 0;
  const progress = (now: number) => duration ? Math.max(0, Math.min(1, (now - start) / duration)) : 1;
  const rotation = (now: number) => from + ((frame?.rotation ?? from) - from) * progress(now);

  function paint(now: number) {
    request = 0;
    if (!frame) return;
    for (const [index, pulse] of pulses) if (now >= pulse.start + pulseMs) pulses.delete(index);
    draw(ctx, stones, frame, rotation(now), pulses, now);
    if (progress(now) < 1 || pulses.size) request = requestAnimationFrame(paint);
  }
  function schedule() {
    if (!request) request = requestAnimationFrame(paint);
  }
  const resize = new ResizeObserver(() => {
    if (!canvas.clientWidth) return;
    // Supersample the tiny gemstone rims even on a 1x display.
    const ratio = Math.max(2, window.devicePixelRatio || 1);
    canvas.width = canvas.height = Math.round(canvas.clientWidth * ratio);
    schedule();
  });
  resize.observe(canvas);

  return {
    update(next: BraceletFrame, delta: number, reducedMotion: boolean) {
      const now = performance.now();
      const reset = !frame || next.state !== frame.state || next.origin !== frame.origin;
      const changed = reset || frame?.rotation !== next.rotation || delta !== 0;
      if (reset || reduce.matches || reducedMotion || !["active", "idle", "preview"].includes(next.state)) {
        pulses.clear();
        from = next.rotation;
        duration = 0;
      } else if (changed) {
        from = rotation(now);
        start = now;
        duration = next.state === "preview" ? (delta ? 90 : 26) : Math.min(110, Math.max(40, now - lastSample));
        const strength = 0.8 + Math.min(0.45, Math.abs(next.velocity) / 25);
        for (const { bead, delay } of braceletPulses(next, delta, duration)) {
          pulses.set(bead, { start: now + delay, strength });
        }
      }
      frame = next;
      lastSample = now;
      if (changed) schedule();
    },
    setAppearance(next: BraceletAppearance) {
      const clean = sanitizeBraceletAppearance(next);
      if (clean.material === appearance.material && clean.color === appearance.color) return;
      appearance = clean;
      stones = buildBeadTextures(appearance);
      schedule();
    },
    dispose() {
      resize.disconnect();
      cancelAnimationFrame(request);
    },
  };
}
