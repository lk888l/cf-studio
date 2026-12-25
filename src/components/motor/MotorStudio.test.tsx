import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import { defaultLink, driveFeedback, modes, type Mode, type Snapshot } from "../../lib/foc";
import { MotorRotor } from "./MotorRotor";
import { MotorStudio } from "./MotorStudio";
import { driveControls, Operations } from "./Operations";

const idle: Snapshot = {
  session: 1,
  link: defaultLink,
  phase: "idle",
  mode: null,
  sample: 1,
  age_ms: 0,
  source: "SDO",
  error: null,
  io_error: null,
  reset: false,
  recent: [],
  feedback: {
    status: 0x240, fault: 0, mode: 0, calibration: 4, position: 0.25, velocity: 0,
    torque: 0, id_ma: 0, iq_ma: 0, bus_mv: 24000, temperature: 320,
  },
};
const running: Snapshot = {
  ...idle, phase: "running", mode: "mit", source: "TPDO4",
  feedback: { ...idle.feedback, status: 0x227, mode: 5 },
};
const controls = (view: Snapshot | null, busy = false, pollError = "") =>
  ({ view, busy, feedback: driveFeedback(view, pollError), run: vi.fn() });

function button(html: string, text: string) {
  const match = html.match(/<button\b[^>]*>[\s\S]*?<\/button>/g)?.find((item) => item.includes(text));
  expect(match, text).toBeDefined();
  return match!;
}

describe("G431 运动台", () => {
  it("在产品库入口同时显示六种模式、示波和目标，未连接时禁用输出", () => {
    const html = renderToStaticMarkup(<MotorStudio onBack={vi.fn()} />);
    for (const label of ["返回产品库", "参数字典", "PDO 路由", "校准与存储", "反馈示波", ...Object.values(modes)]) {
      expect(html).toContain(label);
    }
    for (const label of ["使能 PDO", "下发目标", "立即关桥"]) expect(button(html, label)).toContain("disabled");
    expect(html).not.toMatch(/<dialog[^>]*\bopen\b/);
  });

  it.each(Object.keys(modes) as Mode[])("%s 一次使能只发送握手命令，目标单独下发", (mode) => {
    const props = controls(idle);
    const { start, driveLabel } = driveControls(props, mode, 15);
    if (mode === "mit") expect(driveLabel).toBe("使能 MIT");
    if (mode === "packed_mit") expect(driveLabel).toBe("使能压缩 MIT");
    expect(props.run).not.toHaveBeenCalled();
    start?.();
    expect(props.run.mock.calls).toEqual([[{ kind: "start", mode, period_ms: 15 }]]);
  });

  it("连接、校准、状态字、故障和反馈时效都参与使能判断", () => {
    for (const props of [
      controls(null), controls(idle, true), controls(idle, false, "中断"),
      controls({ ...idle, age_ms: 1000 }), controls({ ...idle, phase: "unconfirmed" }),
      controls({ ...idle, feedback: { ...idle.feedback, calibration: 0 } }),
      controls({ ...idle, feedback: { ...idle.feedback, status: 8 } }),
      controls({ ...idle, feedback: { ...idle.feedback, fault: 0x2310 } }),
      controls(running),
    ]) {
      expect(driveControls(props, "mit", 10).start).toBeUndefined();
    }
  });

  it("握手、暂停或反馈失效时禁止下发，暂停后只有新鲜的使能反馈才允许恢复", () => {
    const render = (view: Snapshot) => renderToStaticMarkup(<Operations {...controls(view)} />);
    const halted: Snapshot = { ...running, phase: "halted" };
    expect(button(render(running), "下发目标")).not.toContain("disabled");
    expect(button(render(halted), "恢复目标")).not.toContain("disabled");
    expect(button(render({ ...halted, age_ms: 501 }), "恢复目标")).toContain("disabled");
    for (const view of [idle, halted, { ...running, phase: "enable" as const }, { ...running, age_ms: 501 },
      { ...running, feedback: { ...running.feedback, status: 8 } }]) {
      expect(button(render(view), "下发目标")).toContain("disabled");
    }
  });

  it("关桥未确认时不沿用上一次的正常状态，通信中断时不宣称已使能", () => {
    const pending = driveFeedback({ ...idle, phase: "unconfirmed" });
    expect(pending.tone).toBe("fault");
    expect(pending.detail).toContain("未确认");
    expect(pending.detail).not.toContain("已关闭");
    const stale = controls(running, false, "中断");
    expect(stale.feedback.output).toBe(false);
    expect(driveControls(stale, "mit", 10).driveLabel).not.toBe("已使能");
  });

  it("负向圈数折算为单圈轴角，离线时不显示虚构角度", () => {
    const render = (position?: number) => renderToStaticMarkup(<MotorRotor position={position} stale={false} />);
    expect(render(-1.25)).toContain("270.0°");
    expect(render(0.99999)).toContain("0.0°");
    expect(render()).toContain("—°");
  });
});
