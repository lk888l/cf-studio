import { commands } from "../bindings";
import type { DeviceGateway } from "./device";
import { validateFirmwareCommand } from "./protocol";

type SaveGateway = Pick<DeviceGateway, "connection">;
export type ParameterSaveResult = "saved" | "unchanged";

const activeSaves = new WeakSet<SaveGateway>();
const unconfirmedSessions = new WeakMap<SaveGateway, number>();

export function getParameterSaveBlockReason(gateway: SaveGateway, expectedSessionId: number): string | null {
  return unconfirmedSessions.get(gateway) === expectedSessionId
    ? "上次保存结果未确认，请断开并重新连接小车后再保存。"
    : null;
}

function connectionError(gateway: SaveGateway, expectedSessionId: number): Error | null {
  const connection = gateway.connection;
  if (connection.mode === "disconnected" || connection.sessionId === undefined) {
    return new Error("设备已断开，无法确认参数是否已保存到 Flash。");
  }
  if (connection.sessionId !== expectedSessionId) {
    return new Error("设备会话已变化，已取消旧连接的保存任务；无法确认保存结果。");
  }
  if (!connection.writesUnlocked) return new Error("当前为只读连接，不能保存参数到 Flash。");
  const unsupported = validateFirmwareCommand("save", connection.connectionTarget ?? "robot");
  return unsupported ? new Error(unsupported) : null;
}

/** Save the firmware's current SRAM snapshot; never resend drafts or retry a flash write. */
export async function saveParametersToFlash(
  gateway: SaveGateway,
  expectedSessionId: number,
  signal?: AbortSignal,
): Promise<ParameterSaveResult> {
  const cancelled = () => new Error("已取消等待保存回执，无法确认参数是否已写入 Flash。");
  if (signal?.aborted) throw cancelled();
  const invalidConnection = connectionError(gateway, expectedSessionId);
  if (invalidConnection) throw invalidConnection;
  const blocked = getParameterSaveBlockReason(gateway, expectedSessionId);
  if (blocked) throw new Error(blocked);
  if (activeSaves.has(gateway)) throw new Error("已有保存操作正在等待固件回执，请勿重复保存。");
  activeSaves.add(gateway);

  let aborted = false;
  const onAbort = () => {
    aborted = true;
    unconfirmedSessions.set(gateway, expectedSessionId);
    void commands.cancelSaveMotionParameters(expectedSessionId).catch(() => undefined);
  };
  signal?.addEventListener("abort", onAbort, { once: true });

  try {
    const outcome = await commands.saveMotionParameters(expectedSessionId);
    if (aborted || signal?.aborted) {
      unconfirmedSessions.set(gateway, expectedSessionId);
      throw cancelled();
    }
    const afterConnection = connectionError(gateway, expectedSessionId);
    if (afterConnection) {
      unconfirmedSessions.set(gateway, expectedSessionId);
      throw afterConnection;
    }
    if (outcome.status === "error") {
      if (outcome.unconfirmed) unconfirmedSessions.set(gateway, expectedSessionId);
      throw new Error(outcome.message);
    }
    return outcome.status;
  } catch (error) {
    if (aborted || signal?.aborted) {
      unconfirmedSessions.set(gateway, expectedSessionId);
      throw cancelled();
    }
    throw error instanceof Error ? error : new Error(String(error));
  } finally {
    signal?.removeEventListener("abort", onAbort);
    activeSaves.delete(gateway);
  }
}
