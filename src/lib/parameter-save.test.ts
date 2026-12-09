import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ConnectionSnapshot } from "../types";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { getParameterSaveBlockReason, saveParametersToFlash } from "./parameter-save";

function testGateway() {
  let connection: ConnectionSnapshot = {
    mode: "serial", connectionTarget: "robot", sessionId: 7, label: "COM7",
    telemetryEnabled: false, writesUnlocked: true,
  };
  return {
    get connection() { return { ...connection }; },
    setConnection(patch: Partial<ConnectionSnapshot>) { connection = { ...connection, ...patch }; },
  };
}

beforeEach(() => {
  vi.clearAllMocks();
});

describe("SRAM 参数保存到 Flash（委托 Rust 事务）", () => {
  it.each(["saved", "unchanged"] as const)("透传 Rust 返回的成功结果 %s", async (status) => {
    const gateway = testGateway();
    invoke.mockResolvedValueOnce({ status });
    await expect(saveParametersToFlash(gateway, 7)).resolves.toBe(status);
    expect(invoke).toHaveBeenCalledExactlyOnceWith("save_motion_parameters", { expectedSessionId: 7 }, undefined);
  });

  it("明确固件拒绝后允许手动再次保存", async () => {
    const gateway = testGateway();
    invoke.mockResolvedValueOnce({ status: "error", message: "小车正在启动，当前未保存；请启动完成后手动重试。", unconfirmed: false });
    await expect(saveParametersToFlash(gateway, 7)).rejects.toThrow("正在启动");
    expect(getParameterSaveBlockReason(gateway, 7)).toBeNull();

    invoke.mockResolvedValueOnce({ status: "saved" });
    await expect(saveParametersToFlash(gateway, 7)).resolves.toBe("saved");
  });

  it("未确认结果锁定同会话，重连新会话后恢复", async () => {
    const gateway = testGateway();
    invoke.mockResolvedValueOnce({ status: "error", message: "等待保存回执超时，无法确认参数是否已写入 Flash。", unconfirmed: true });
    await expect(saveParametersToFlash(gateway, 7)).rejects.toThrow("超时");
    expect(getParameterSaveBlockReason(gateway, 7)).toContain("重新连接");
    await expect(saveParametersToFlash(gateway, 7)).rejects.toThrow("上次保存结果未确认");
    expect(invoke).toHaveBeenCalledTimes(1);

    gateway.setConnection({ sessionId: 8 });
    expect(getParameterSaveBlockReason(gateway, 8)).toBeNull();
    invoke.mockResolvedValueOnce({ status: "saved" });
    await expect(saveParametersToFlash(gateway, 8)).resolves.toBe("saved");
  });

  it("阻止并发重复保存，并在取消时通知 Rust 取消并隔离会话", async () => {
    const gateway = testGateway();
    let resolveSave: ((value: unknown) => void) | undefined;
    invoke.mockImplementation((cmd: string) => {
      if (cmd === "save_motion_parameters") {
        return new Promise((resolve) => { resolveSave = resolve; });
      }
      return Promise.resolve(undefined);
    });

    const controller = new AbortController();
    const first = saveParametersToFlash(gateway, 7, controller.signal);
    await expect(saveParametersToFlash(gateway, 7)).rejects.toThrow("请勿重复保存");

    controller.abort();
    expect(invoke).toHaveBeenCalledWith("cancel_save_motion_parameters", { expectedSessionId: 7 }, undefined);
    resolveSave?.({ status: "error", message: "已取消等待保存回执，无法确认参数是否已写入 Flash。", unconfirmed: true });
    await expect(first).rejects.toThrow("已取消等待");
    expect(getParameterSaveBlockReason(gateway, 7)).toContain("重新连接");
  });

  it.each([
    [{ mode: "disconnected" as const }, "设备已断开"],
    [{ sessionId: 8 }, "会话已变化"],
    [{ writesUnlocked: false }, "只读"],
    [{ connectionTarget: "remote" as const }, "遥控器链路"],
  ])("发送前拒绝不可保存的连接：%s", async (connection, message) => {
    const gateway = testGateway();
    gateway.setConnection(connection);
    await expect(saveParametersToFlash(gateway, 7)).rejects.toThrow(message);
    expect(invoke).not.toHaveBeenCalled();
  });

  it("已取消的任务不会发送保存", async () => {
    const gateway = testGateway();
    const controller = new AbortController();
    controller.abort();
    await expect(saveParametersToFlash(gateway, 7, controller.signal)).rejects.toThrow("已取消等待");
    expect(invoke).not.toHaveBeenCalled();
  });
});
