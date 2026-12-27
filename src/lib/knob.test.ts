import { beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import recordedReferencePacket from "./__fixtures__/knob-reference-modes-status.json";
import recordedV8Packet from "./__fixtures__/knob-v8-status.json";
import recordedV22Defaults from "./__fixtures__/knob-v22-defaults.json";
import {
  KnobGateway,
  knobCurrentLimitMax,
  knobDetentPeak,
  knobEditableConfig,
  knobMagnetStatus,
  knobMessages,
  knobModeCount,
  knobModeName,
  knobModeOptions,
  knobPortLabel,
  knobStrengthMax,
  maxKnobCurrent,
  maxKnobStrength,
  sortKnobPorts,
  validateKnobConfig,
  type KnobTelemetry,
} from "./knob";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("./device", () => ({ isTauriRuntime: () => true }));

const asTelemetry = (raw: unknown): KnobTelemetry => structuredClone(raw) as KnobTelemetry;
const sampleConfig = { ...knobEditableConfig(asTelemetry(recordedV8Packet).config),
  mode: 1, width: Math.PI / 18, snap: 0.55, sense_gain: 0.15 };

describe("SmartKnob UI helpers & validation", () => {
  it("enforces motor current, gain, detent and range limits", () => {
    expect(validateKnobConfig(sampleConfig)).toBeNull();
    expect(maxKnobCurrent).toBe(4.5);
    expect(maxKnobStrength).toBe(1000);
    expect(knobCurrentLimitMax(null)).toBe(4.5);
    expect(knobStrengthMax(null)).toBe(1000);
    for (const patch of [
      { current_limit: 4.51 },
      { current_limit: -0.1 },
      { strength: 1000.01 },
      { width: 0 },
      { width: Number.NaN },
      { sense_gain: 0.2 },
      { bus_voltage: 4.5, voltage_limit: 1.5 },
      { snap: 0.49 },
      { min_position: 12, max_position: 11 },
      { max_position: 1.5 },
      { mode: 4 },
    ]) {
      expect(validateKnobConfig({ ...sampleConfig, ...patch })).not.toBeNull();
    }
  });

  it("computes static detent peak previews for smart_knob and legacy profiles", () => {
    const config = { ...sampleConfig, strength: 5, current_limit: 4.5 };
    for (const [snap, peakDegrees] of [[0.55, 4.5], [0.75, 6.5]] as const) {
      const peak = knobDetentPeak({ ...config, snap }, "smart_knob");
      expect(peak?.requested).toBeCloseTo(5 * peakDegrees * Math.PI / 180, 12);
      expect(peak?.target).toBe(peak?.requested);
      expect(peak?.limited).toBe(false);
    }
    const fine = { ...sampleConfig, width: Math.PI / 180, strength: 5, current_limit: 4.5 };
    expect(knobDetentPeak(fine)?.requested).toBeCloseTo(5 * 0.35 * Math.PI / 180, 12);
    expect(knobDetentPeak(fine, "localized_barrier")?.requested).toBeCloseTo(5 * 0.5 * Math.PI / 180, 12);
    expect(knobDetentPeak({ ...sampleConfig, mode: 0 })).toBeNull();
    expect(knobDetentPeak(sampleConfig, "unknown_profile")).toBeNull();
  });

  it("decodes MT6701, AS5600, unknown encoder, and fault-invalidated magnetic statuses", () => {
    const base = asTelemetry(recordedV8Packet);
    expect(knobMagnetStatus(null)).toBe("—");
    expect(knobMagnetStatus({ ...base, encoder: "MT6701", magnet: 0, fault: "none" })).toBe("磁场正常");
    expect(knobMagnetStatus({ ...base, encoder: "MT6701", magnet: 4, fault: "none" })).toBe("磁场正常 · 检测到按压");
    expect(knobMagnetStatus({ ...base, encoder: "MT6701", magnet: 8, fault: "none" })).toBe("失去角度跟踪");
    expect(knobMagnetStatus({ ...base, encoder: "MT6701", magnet: 0, fault: "encoder_crc" })).toBe("磁场状态未知（编码器数据无效）");
    expect(knobMagnetStatus({ ...base, encoder: "AS5600", magnet: 0, fault: "none" })).toBe("未检测到磁铁");
    expect(knobMagnetStatus({ ...base, encoder: "future", magnet: 0, fault: "none" })).toBe("future：状态 0x0");
    expect(knobMessages.overcurrent).toBeTruthy();
  });

  it("prefers native ESP32 USB ports and reads advertised mode lists", () => {
    const native = { name: "/dev/ttyACM1", portType: "usb", vid: 0x303a, pid: 0x1001 };
    const otg = { name: "/dev/ttyACM2", portType: "usb", vid: 0x303a, pid: 0x4005 };
    const ports = [
      { name: "/dev/ttyS0", portType: "unknown" },
      { name: "/dev/ttyACM0", portType: "usb", vid: 0x1a86, pid: 0x55d3 },
      native,
    ];
    expect(sortKnobPorts(ports).map(p => p.name)).toEqual(["/dev/ttyACM1", "/dev/ttyACM0", "/dev/ttyS0"]);
    expect(knobPortLabel(native)).toBe("ESP32 原生 USB");
    expect(knobPortLabel(otg)).toBe("SmartKnob USB OTG · HID 滚动 + 调参");
    const ref = asTelemetry(recordedReferencePacket);
    expect(knobModeCount(null)).toBe(4);
    expect(knobModeOptions(ref)).toHaveLength(17);
    expect(knobModeName(16, ref)).toBe("Frictionless");
  });
});

describe("SmartKnob typed Rust IPC gateway", () => {
  const mockedInvoke = vi.mocked(invoke);
  beforeEach(() => mockedInvoke.mockReset());

  it("initialization and teardown without an owned session send no unscoped action", async () => {
    const gateway = new KnobGateway();
    await gateway.initialize(); await gateway.disconnect();
    expect(mockedInvoke).not.toHaveBeenCalled();
    expect(gateway.isConnected()).toBe(false);
  });

  it("connect/status/detach invoke typed Rust commands without motor mutations", async () => {
    const gateway = new KnobGateway();
    mockedInvoke
      .mockResolvedValueOnce({ connected: true, sessionId: 81, portName: "COM7" })
      .mockResolvedValueOnce(recordedReferencePacket)
      .mockResolvedValueOnce(undefined);
    await gateway.connect("COM7");
    await gateway.request("status");
    await gateway.disconnect();
    expect(mockedInvoke.mock.calls.map(([command]) => command)).toEqual([
      "knob_connect", "knob_status", "knob_disconnect",
    ]);
    expect(mockedInvoke.mock.calls[1]?.[1]).toEqual({ expectedSessionId: 81 });
    expect(mockedInvoke.mock.calls[2]?.[1]).toEqual({ expectedSessionId: 81 });
  });

  it("cancels a pending connect by releasing only its returned session", async () => {
    let resolveConnect!: (value: unknown) => void;
    mockedInvoke.mockImplementationOnce(() => new Promise(resolve => { resolveConnect = resolve; }));
    const gateway = new KnobGateway();
    const connected = gateway.connect("COM7");
    const rejected = expect(connected).rejects.toThrow("会话已改变");
    await gateway.disconnect();
    expect(mockedInvoke).toHaveBeenCalledTimes(1);
    mockedInvoke.mockResolvedValueOnce(undefined);
    resolveConnect({ connected: true, sessionId: 82, portName: "COM7" });
    await rejected;
    expect(mockedInvoke).toHaveBeenLastCalledWith("knob_disconnect", { expectedSessionId: 82 }, undefined);
    expect(gateway.isConnected()).toBe(false);
  });

  it("snapshots queued nested parameters and keeps connection on firmware rejection", async () => {
    const gateway = new KnobGateway();
    mockedInvoke
      .mockResolvedValueOnce({ connected: true, sessionId: 83, portName: "COM7" })
      .mockResolvedValueOnce(recordedReferencePacket);
    await gateway.connect("COM7");
    const sample = await gateway.request("status");
    const draft = knobEditableConfig(sample.config);
    draft.frictionless!.friction = 0.03;
    mockedInvoke.mockResolvedValueOnce({ ...recordedReferencePacket, ok: false, error: "busy" });
    const configured = gateway.request("configure", draft);
    draft.frictionless!.friction = 0.04;
    const reply = await configured;
    expect(reply.ok).toBe(false);
    expect(gateway.isConnected()).toBe(true);
    expect(mockedInvoke).toHaveBeenLastCalledWith(
      "knob_configure",
      { expectedSessionId: 83, config: expect.objectContaining({ frictionless: expect.objectContaining({ friction: 0.03 }) }) },
      undefined,
    );
  });

  it("snapshots wheel parameters into the independent typed IPC endpoint", async () => {
    const gateway = new KnobGateway();
    mockedInvoke.mockResolvedValueOnce({ connected: true, sessionId: 91, portName: "COM_TEST" }).mockResolvedValueOnce(recordedV8Packet);
    await gateway.connect("COM_TEST");
    const wheel = { gain: 0.125 };
    const pending = gateway.configureWheel(wheel); wheel.gain = 2;
    await pending;
    expect(mockedInvoke.mock.calls.map(([command]) => command)).toEqual(["knob_connect", "knob_wheel_configure"]);
    expect(mockedInvoke).toHaveBeenLastCalledWith("knob_wheel_configure", { expectedSessionId: 91, wheel: { gain: 0.125 } }, undefined);
    mockedInvoke.mockResolvedValue({ connected: true, sessionId: 91, portName: "COM_TEST" });
    await expect(gateway.configureWheel({ gain: Number.NaN })).rejects.toThrow("有限数值");
    expect(mockedInvoke.mock.calls.filter(([command]) => command === "knob_wheel_configure")).toHaveLength(1);
  });

  it("delegates commands, calibration, and referenceDefaults to typed Rust endpoints and syncs dropped sessions", async () => {
    const gateway = new KnobGateway();
    mockedInvoke
      .mockResolvedValueOnce({ connected: true, sessionId: 90, portName: "COM7" })
      .mockResolvedValueOnce(recordedV8Packet)
      .mockResolvedValueOnce(recordedV8Packet)
      .mockResolvedValueOnce(recordedV8Packet)
      .mockResolvedValueOnce(recordedV22Defaults.reference_defaults);
    await gateway.connect("COM7");
    await gateway.request("enable");
    await gateway.request("calibrate");
    expect(mockedInvoke).toHaveBeenLastCalledWith("knob_calibrate", { expectedSessionId: 90 }, undefined);
    await gateway.applyPreset(2);
    expect(mockedInvoke).toHaveBeenLastCalledWith("knob_apply_preset", { expectedSessionId: 90, preset: 2 }, undefined);
    const defaults = await gateway.referenceDefaults();
    expect(Object.keys(defaults)).toHaveLength(12);
    expect(mockedInvoke.mock.calls.map(([cmd]) => cmd)).toEqual([
      "knob_connect", "knob_command", "knob_calibrate", "knob_apply_preset", "knob_reference_defaults",
    ]);

    // Pre-send validation error keeps session connected according to Rust snapshot
    mockedInvoke
      .mockRejectedValueOnce(new Error("当前固件不支持 USB 滚轮"))
      .mockResolvedValueOnce({ connected: true, sessionId: 90, portName: "COM7" });
    await expect(gateway.request("wheel_enable")).rejects.toThrow("USB 滚轮");
    expect(gateway.isConnected()).toBe(true);

    // Transport/parse error drops session according to Rust snapshot
    mockedInvoke
      .mockRejectedValueOnce(new Error("无效遥测：自动电压能力与实时母线不一致"))
      .mockResolvedValueOnce({ connected: false, sessionId: null, portName: null });
    await expect(gateway.request("status")).rejects.toThrow("自动电压能力");
    expect(gateway.isConnected()).toBe(false);
  });
});
