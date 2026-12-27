import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import v22 from "../../lib/__fixtures__/knob-v22-status.json";
import { knobV32Snapshot as snapshot } from "../../lib/__fixtures__/knob-v32";
import { coggingConfirmed, validateKnobCogging, type KnobTelemetry } from "../../lib/knob";
import { KnobCoggingControl } from "./KnobCoggingControl";

const render = (status: KnobTelemetry | null, disabled = false) => renderToStaticMarkup(
  <KnobCoggingControl status={status} draft={status?.config.cogging} disabled={disabled}
    onEdit={vi.fn()} onCommit={vi.fn()} onCalibrate={vi.fn()} onStop={vi.fn()} />,
);

describe("齿槽补偿", () => {
  it("describes the G431 built-in map without offering an unsupported calibration", () => {
    const sample = structuredClone(v22) as KnobTelemetry;
    sample.firmware = "stm32g431-g2208-v1";
    delete sample.cogging;
    delete sample.config.cogging;
    const html = render(sample);
    expect(html).toContain("内置补偿表");
    expect(html).not.toContain("请升级");
    expect(html).not.toContain("<input");
    expect(html).not.toContain("空载标定");
  });

  it("renders the accepted map and mA editor independently of the last attempt and motor limit", () => {
    const sample = snapshot();
    const html = render(sample);
    expect(html).toContain('<details class="knob-cogging" aria-label="齿槽补偿">');
    expect(html).not.toMatch(/<details class="knob-cogging"[^>]*\bopen\b/);
    expect(html).toContain("512 点表有效");
    expect(html).toContain("原表峰值 49.8 mA");
    expect(html).toContain("补偿已关闭");
    expect(html).toContain("正转降低 39.1%");
    expect(html).toMatch(/id="knob-cogging-gain"[^>]*value="0.5"/);
    expect(html).toMatch(/id="knob-cogging-limit"[^>]*max="100"[^>]*value="30"/);
    expect(html).not.toContain("0.8 倍");
    expect(html).toContain("全部 17 个");
    expect(html).toContain("16 · Frictionless");
    expect(html).not.toContain("标定失败");
    sample.cogging_report!.stage = "cancelled";
    sample.cogging_report!.cancelled = true;
    expect(render(sample)).toContain("原补偿表仍有效");
  });

  it("distinguishes enabled, excluded and actually applying current", () => {
    const sample = snapshot();
    sample.config.cogging!.enabled = true;
    sample.config.cogging!.mode_mask = 1 << 16;
    expect(render(sample)).toContain("当前模式未选中");
    sample.config.mode = 16;
    expect(render(sample)).toContain("已开启，等待启动");
    sample.state = "active";
    Object.assign(sample.cogging!, { active: true, current: -.0123 });
    expect(render(sample)).toContain("补偿中 · -12.3 mA");
  });

  it("keeps invalid tables, unverified electrical calibration and old firmware safe", () => {
    const sample = snapshot();
    sample.cogging!.valid = false;
    sample.calibration_quality!.verified = false;
    const html = render(sample);
    expect(html).toContain("尚无有效补偿表");
    expect(html).toMatch(/aria-label="启用齿槽补偿"[^>]*disabled/);
    expect(html).toContain("请先完成电角度校准");
    for (const value of [null, structuredClone(v22) as KnobTelemetry]) {
      const unsupported = render(value);
      expect(unsupported).toContain('<details class="knob-cogging" aria-label="齿槽补偿">');
      expect(unsupported).not.toMatch(/<details class="knob-cogging"[^>]*\bopen\b/);
      expect(unsupported).not.toContain("<input");
      expect(unsupported).not.toContain("空载标定");
    }
  });

  it("shows scan progress and allows cancellation while controls are locked", () => {
    const sample = snapshot();
    Object.assign(sample.cogging_report!, { busy: true, stage: "verify_on", pass: 15, progress: .9 });
    const html = render(sample);
    expect(html).toContain("开启补偿验证");
    expect(html).toContain("90%");
    expect(html).toContain("取消标定");
    expect(html).toMatch(/id="knob-cogging-gain"[^>]*disabled/);
  });

  it("accepts float32 readback including the 100 mA boundary and rejects bad wire fields", () => {
    const expected = { ...snapshot().config.cogging!, gain: .8, current_limit: .1 };
    const actual = { ...expected, gain: Math.fround(.8), current_limit: Math.fround(.1) };
    expect(validateKnobCogging(actual)).toBeNull();
    expect(coggingConfirmed(expected, actual)).toBe(true);
    expect(coggingConfirmed(expected, { ...actual, mode_mask: 0 })).toBe(false);
    for (const update of [{ enabled: 1 }, { static_enabled: null }, { mode_mask: 131072 }, { current_limit: Infinity }, { gain: -.01 }]) {
      expect(validateKnobCogging({ ...expected, ...update } as typeof expected)).toBeTruthy();
    }
  });
});
