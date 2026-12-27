import { describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import v22 from "./__fixtures__/knob-v22-status.json";
import { knobWheelCapability, validateKnobWheelGain, type KnobOp, type KnobTelemetry, type KnobWheelConfig } from "./knob";
import { KnobWorkflow, selectKnobPort, type KnobWorkflowGateway, type KnobWheelEditor } from "./knob-workflow";
import { KnobWheelControl } from "../components/knob/KnobStudio";

const wheel = { supported: true, enabled: false, mounted: true, suspended: false, ready: false, steps_per_turn: 36, reports: 0, steps: 0 };
const speed = { high_resolution_supported: true, resolution_multiplier: 120, gain: 1, gain_min: 0.1, gain_max: 10 };
function packet(modern = true): KnobTelemetry {
  return { ...(structuredClone(v22) as KnobTelemetry), transport: "usb_otg_cdc", usb_wheel: { ...wheel, ...(modern ? speed : {}) } };
}
const editor = (draft = 2): KnobWheelEditor => ({ draft, dirty: true, state: "editing", error: "" });
const render = (sample: KnobTelemetry, connected = true, busy = false, draft = editor()) => renderToStaticMarkup(<KnobWheelControl status={sample} connected={connected} busy={busy} editor={draft} onToggle={() => undefined} onGainChange={() => undefined} onApply={() => undefined} />);
const applyButton = (html: string) => html.match(/<button[^>]*>应用滚动速度<\/button>/)?.[0];
const switchButton = (html: string) => html.match(/<button[^>]*role="switch"[^>]*>/)?.[0];

class Device implements KnobWorkflowGateway {
  connected = false;
  sample = packet();
  calls: { op: string; wheel?: KnobWheelConfig }[] = [];
  reply?: (gain: number) => Promise<KnobTelemetry>;
  async connect() { this.connected = true; }
  async disconnect() { this.connected = false; }
  isConnected() { return this.connected; }
  async referenceDefaults() { return structuredClone(this.sample.config.reference_modes!); }
  async applyPreset(): Promise<KnobTelemetry> { throw new Error("unexpected preset"); }
  async request(op: KnobOp, config?: unknown) {
    expect(config).toBeUndefined(); this.calls.push({ op });
    if (op === "wheel_enable" || op === "wheel_disable") this.sample.usb_wheel!.enabled = op === "wheel_enable";
    else expect(op).toBe("status");
    return structuredClone(this.sample);
  }
  async configureWheel(value: KnobWheelConfig) {
    this.calls.push({ op: "wheel_configure", wheel: value });
    if (this.reply) return this.reply(value.gain);
    const wheel = this.sample.usb_wheel!;
    wheel.gain = Math.fround(value.gain);
    wheel.steps_per_turn = 36 * wheel.gain;
    if (wheel.touchpad_units_per_turn !== undefined) wheel.touchpad_units_per_turn = 4320 * wheel.gain;
    return structuredClone(this.sample);
  }
}
async function setup(sample = packet()) {
  const device = new Device(); device.sample = sample;
  const workflow = new KnobWorkflow(device);
  await workflow.connect("COM_TEST"); device.calls.length = 0;
  return { device, workflow };
}

// All connections below are in-memory doubles; no serial ports are opened.
describe("Native USB wheel", () => {
  it("selects the composite port after USB re-enumeration", () => {
    const port = { name: "COM8", vid: 0x303a, pid: 0x4005, portType: "usb" };
    expect(selectKnobPort([port], "COM7")).toBe("COM8");
    expect(selectKnobPort([port, { ...port, name: "COM9" }])).toBe("");
  });
  it("keeps the legacy switch usable without sending speed commands", () => {
    const sample = packet(false);
    expect(render(sample)).toContain('aria-checked="false"');
    expect(switchButton(render(sample))).not.toContain('disabled=""');
    expect(applyButton(render(sample))).toContain('disabled=""');
    sample.usb_wheel!.enabled = true; sample.usb_wheel!.ready = true;
    expect(render(sample)).toContain("关闭滚轮");
    expect(render(sample)).toContain("每圈 36 个传统刻度");
    expect(render(sample, false)).toContain('aria-checked="false"');
    expect(switchButton(render(sample, true, true))).toContain('disabled=""');
    expect(render(structuredClone(v22) as KnobTelemetry)).toContain("请升级固件后重连");
  });
  it("renders negotiated resolution, fractional traditional ticks, and raw HID counters separately", () => {
    const sample = packet(); Object.assign(sample.usb_wheel!, { gain: 0.125, steps_per_turn: 4.5, steps: 1440, reports: 12 });
    const html = render(sample);
    expect(html).toContain('aria-label="滚动速度倍率"');
    expect(html).toContain('min="0.1" max="10"');
    expect(html).toContain("快捷倍率");
    for (const preset of ["0.5×", "1×", "2×", "4×"]) expect(html).toContain(`>${preset}</button>`);
    expect(applyButton(html)).not.toContain('disabled=""');
    for (const text of ["设备回报倍率：0.125×", "有效传统刻度/圈：4.5", "主机已协商 120×", "累计原始 HID 单位：1440", "不是传统刻度", "不等同原生触控板", "目标软件可能仍整行滚动", "不写 NVS", "重启恢复 1×"]) expect(html).toContain(text);
    expect(html).not.toContain("设备回报倍率：2×");
    sample.usb_wheel!.resolution_multiplier = 1;
    expect(render(sample)).toContain("传统 1× 分辨率");
    sample.usb_wheel!.mounted = false;
    expect(render(sample)).toContain("USB 未挂载");
    expect(render(sample, false)).toContain("设备回报倍率：—");
    expect(render(sample, false)).not.toContain("主机已协商");
  });
  it("renders the reported touchpad route and switches to wheel fallback on a status poll", async () => {
    const sample = packet();
    Object.assign(sample.usb_wheel!, { enabled: true, ready: true, output_mode: "touchpad", touchpad_units_per_turn: 4320 });
    const { device, workflow } = await setup(sample);
    workflow.editWheelGain(2.5);
    const panel = () => {
      const view = workflow.snapshot();
      return render(view.status!, view.connected, view.busy, view.wheelEditor);
    };
    const before = panel();
    expect(before).toContain("Precision Touchpad");
    expect(before).toContain("原生双指滚动");
    expect(before).toContain("逻辑 Y 单位/圈：4320");
    expect(before).toContain("触控面高度 4095");
    expect(before).toContain("设备回报倍率：1×");
    expect(before).not.toMatch(/传统刻度|120×|鼠标滚轮|整行滚动/);
    expect(applyButton(before)).not.toContain('disabled=""');

    await workflow.applyWheel();
    expect(panel()).toContain("设备回报倍率：2.5×");
    expect(panel()).toContain("逻辑 Y 单位/圈：10800");
    // Only the negotiated route changes; both speed mappings and the 120× field are still present.
    device.sample.usb_wheel!.output_mode = "wheel";
    await workflow.poll();
    expect(panel()).toContain("USB 鼠标滚轮（回退）");
    expect(panel()).toContain("主机已协商 120×");
    expect(panel()).toContain("有效传统刻度/圈：90");
    expect(panel()).not.toMatch(/原生双指滚动|逻辑 Y 单位/);
    device.sample.usb_wheel!.resolution_multiplier = 1;
    await workflow.poll();
    expect(panel()).toContain("传统 1× 分辨率");
    expect(device.calls).toEqual([{ op: "wheel_configure", wheel: { gain: 2.5 } }, { op: "status" }, { op: "status" }]);
    await workflow.disconnect();
  });
  it("never infers a negotiated route from a cached sample, gain, or touchpad units", () => {
    const sample = packet();
    const wheel = sample.usb_wheel!;
    wheel.touchpad_units_per_turn = 4320;
    expect(render(sample)).not.toMatch(/原生双指滚动|逻辑 Y 单位|（回退）/);
    wheel.output_mode = "touchpad";
    delete wheel.touchpad_units_per_turn;
    expect(render(sample)).toContain("逻辑 Y 单位/圈：未上报");
    expect(render(sample)).not.toMatch(/传统刻度|120×/);
    wheel.mounted = false;
    expect(render(sample)).toContain("USB 未挂载");
    expect(render(sample)).not.toMatch(/原生双指滚动|逻辑 Y 单位|120×/);
    wheel.mounted = true;
    expect(render(sample, false)).not.toMatch(/原生双指滚动|逻辑 Y 单位|120×/);
  });
  it("disables applying when disconnected, busy, clean, invalid or missing capabilities", () => {
    const sample = packet();
    for (const html of [render(sample, false), render(sample, true, true), render(sample, true, false, { ...editor(1), dirty: false, state: "synced" }), ...[Number.NaN, Infinity, 0.099, 10.001].map(gain => render(sample, true, false, editor(gain)))]) expect(applyButton(html)).toContain('disabled=""');
    for (const field of Object.keys(speed)) {
      const partial = packet(); delete (partial.usb_wheel as unknown as Record<string, unknown>)[field];
      expect(knobWheelCapability(partial)).toBeNull();
      expect(applyButton(render(partial))).toContain('disabled=""');
      expect(render(partial)).toContain("请升级固件后重连");
    }
    for (const patch of [{ gain: NaN }, { gain: null }, { gain_min: 0 }, { gain_max: 0.5 }, { resolution_multiplier: 2 }, { steps_per_turn: 35 }, { reports: -1 }, { high_resolution_supported: false }]) {
      const invalid = packet(); Object.assign(invalid.usb_wheel!, patch);
      expect(knobWheelCapability(invalid)).toBeNull();
      expect(applyButton(render(invalid))).toContain('disabled=""');
    }
  });
  it("toggles while active without changing haptics, saving, or disabling the motor", async () => {
    const sample = packet(); sample.state = "active";
    const before = structuredClone(sample.config);
    const { device, workflow } = await setup(sample);
    await workflow.command("wheel_enable");
    expect(workflow.snapshot().status?.usb_wheel?.enabled).toBe(true);
    await workflow.command("wheel_disable"); await workflow.disconnect();
    expect(device.calls.map(call => call.op)).toEqual(["wheel_enable", "wheel_disable"]);
    expect(sample.state).toBe("active"); expect(sample.config).toEqual(before);
  });
});

describe("USB wheel speed workflow", () => {
  it.each([0.1, 0.125, 1.23456789, 10])("applies %s only through wheel_configure while active and off", async gain => {
    const sample = packet(); sample.state = "active";
    const before = structuredClone(sample);
    const { device, workflow } = await setup(sample);
    workflow.edit("current_limit", 0.4);
    workflow.editWheelGain(gain); await workflow.applyWheel();
    expect(device.calls).toEqual([{ op: "wheel_configure", wheel: { gain } }]);
    expect(workflow.snapshot().wheelEditor).toMatchObject({ dirty: false, state: "applied", error: "" });
    expect(workflow.snapshot().status?.usb_wheel?.gain).toBeCloseTo(gain, 6);
    expect(workflow.snapshot().editor!.draft.current_limit).toBe(0.4);
    expect(sample.config).toEqual(before.config); expect(sample.calibration).toEqual(before.calibration);
    expect(sample.state).toBe("active"); expect(sample.usb_wheel!.enabled).toBe(false);
    await workflow.disconnect();
    expect(device.calls).toHaveLength(1);
  });
  it.each([Number.NaN, Infinity, -Infinity, 0.099, 10.001])("rejects invalid gain %s without any writes", async gain => {
    const { device, workflow } = await setup();
    expect(validateKnobWheelGain(gain)).not.toBeNull();
    workflow.editWheelGain(gain); await workflow.applyWheel();
    expect(device.calls).toEqual([]);
    expect(workflow.snapshot().wheelEditor.state).toBe("failed");
    await workflow.disconnect();
  });
  it("does not send to legacy, incomplete, or disconnected firmware", async () => {
    const partial = packet(); delete partial.usb_wheel!.gain_max;
    for (const sample of [structuredClone(v22) as KnobTelemetry, packet(false), partial]) {
      const { device, workflow } = await setup(sample);
      workflow.editWheelGain(2); await workflow.applyWheel();
      expect(device.calls).toEqual([]);
      expect(workflow.snapshot().wheelEditor.error).toContain("升级固件");
      await workflow.disconnect(); await workflow.applyWheel();
      expect(device.calls).toEqual([]);
      expect(workflow.snapshot().error).toContain("先连接");
    }
  });
  it("polls actual values without overwriting an unsubmitted or empty draft", async () => {
    const { device, workflow } = await setup();
    for (const gain of [2, Number.NaN]) {
      workflow.editWheelGain(gain); device.sample.usb_wheel!.gain = 0.5; device.sample.usb_wheel!.steps_per_turn = 18;
      await workflow.poll();
      expect(workflow.snapshot().wheelEditor.draft).toBe(gain);
      expect(workflow.snapshot().wheelEditor.state).toBe("editing");
      expect(workflow.snapshot().status?.usb_wheel?.gain).toBe(0.5);
    }
    expect(device.calls.every(call => call.op === "status")).toBe(true);
    await workflow.disconnect();
  });
  it.each(["rejected", "mismatched", "missing", "transport"])("does not confirm %s replies or retry implicitly", async failure => {
    const { device, workflow } = await setup();
    device.reply = async () => {
      if (failure === "transport") { device.connected = false; throw new Error("USB timeout"); }
      const reply = structuredClone(device.sample);
      if (failure === "rejected") { reply.ok = false; reply.error = "busy"; }
      if (failure === "missing") delete reply.usb_wheel!.gain;
      return reply;
    };
    workflow.editWheelGain(2); await workflow.applyWheel();
    if (failure === "transport") {
      expect(workflow.snapshot()).toMatchObject({ connected: false, status: null, editor: null, electrical: null });
      expect(workflow.snapshot().error).toContain("未确认");
    } else {
      expect(workflow.snapshot().wheelEditor).toMatchObject({ draft: 2, dirty: true, state: "failed" });
      expect(workflow.snapshot().wheelEditor.error).toContain("未确认");
      expect(workflow.snapshot().status?.usb_wheel?.gain).not.toBe(2);
      await workflow.poll();
      expect(workflow.snapshot().wheelEditor.state).toBe("failed");
    }
    expect(device.calls.filter(call => call.op === "wheel_configure")).toHaveLength(1);
    await workflow.disconnect();
  });
  it("retains newer input when an earlier speed acknowledgement arrives", async () => {
    const { device, workflow } = await setup();
    let resolve!: (sample: KnobTelemetry) => void;
    device.reply = () => new Promise(done => { resolve = done; });
    workflow.editWheelGain(2); const applying = workflow.applyWheel();
    await vi.waitFor(() => expect(device.calls).toHaveLength(1));
    expect(workflow.snapshot().status?.usb_wheel?.gain).toBe(1);
    workflow.editWheelGain(3);
    const ack = packet(); ack.usb_wheel!.gain = 2; ack.usb_wheel!.steps_per_turn = 72;
    resolve(ack); await applying;
    expect(workflow.snapshot().status?.usb_wheel?.gain).toBe(2);
    expect(workflow.snapshot().wheelEditor).toMatchObject({ draft: 3, dirty: true, state: "editing" });
    await workflow.disconnect();
  });
  it("never accepts an acknowledgement from a disconnected session or replays its draft", async () => {
    const { device, workflow } = await setup();
    let resolve!: (sample: KnobTelemetry) => void;
    device.reply = () => new Promise(done => { resolve = done; });
    workflow.editWheelGain(2); const applying = workflow.applyWheel();
    await vi.waitFor(() => expect(device.calls).toHaveLength(1));
    await workflow.disconnect();
    expect(workflow.snapshot().wheelEditor).toMatchObject({ draft: Number.NaN, dirty: false, state: "synced" });
    const reconnecting = workflow.connect("COM_TEST");
    const ack = packet(); ack.usb_wheel!.gain = 2; ack.usb_wheel!.steps_per_turn = 72;
    resolve(ack); await applying; await reconnecting;
    expect(workflow.snapshot().connected).toBe(true);
    expect(workflow.snapshot().status?.usb_wheel?.gain).toBe(1);
    expect(workflow.snapshot().wheelEditor).toMatchObject({ draft: 1, dirty: false, state: "synced" });
    expect(device.calls.map(call => call.op)).toEqual(["wheel_configure", "status"]);
    await workflow.disconnect();
  });
});
