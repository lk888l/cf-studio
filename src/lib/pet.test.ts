import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PetUploadProgress } from "../bindings";
import type { PetSnapshot } from "./pet";

const { invoke, runtime, MockChannel } = vi.hoisted(() => {
  class FakeChannel<T> {
    onmessage: ((message: T) => void) | null = null;
  }
  return { invoke: vi.fn(), runtime: vi.fn(() => true), MockChannel: FakeChannel };
});
vi.mock("@tauri-apps/api/core", () => ({ invoke, Channel: MockChannel }));
vi.mock("./device", () => ({ isTauriRuntime: runtime, deviceGateway: { listSerialPorts: vi.fn(async () => []) } }));
import { PET_UPLOAD_CANCELLED_MESSAGE, PetCancelled, PetGateway } from "./pet";
import { newPetProject } from "./pet-model";

const session: PetSnapshot = { connected: true, sessionId: 7, portName: "/dev/ttyACM0" };
interface Arguments {
  command?: string;
  expectedSessionId?: number | null;
  progress?: InstanceType<typeof MockChannel<PetUploadProgress>>;
}
function backend(name: string, args?: Arguments) {
  if (name === "pet_connect" || name === "pet_snapshot") return { ...session };
  if (name === "pet_command") {
    const fields = args?.command?.split(" ") ?? [];
    return `pet_ok ${fields[1]}`;
  }
  if (name === "pet_upload") {
    args?.progress?.onmessage?.({ sent: 0, total: 320, committing: false });
    args?.progress?.onmessage?.({ sent: 320, total: 320, committing: false });
    args?.progress?.onmessage?.({ sent: 320, total: 320, committing: true });
    return null;
  }
  if (name === "pet_cancel_upload") return undefined;
  return { connected: false };
}
const sentCommands = (): string[] => invoke.mock.calls.filter(([name]) => name === "pet_command").map(([, args]) => (args as Arguments).command ?? "");
beforeEach(() => { vi.clearAllMocks(); runtime.mockReturnValue(true); invoke.mockImplementation(async (name: string, args?: Arguments) => backend(name, args)); });

describe("桌宠 USB 会话和上传网关", () => {
  it("浏览器离线模式不伪造 USB 设备", async () => {
    runtime.mockReturnValue(false);
    const gateway = new PetGateway(); await gateway.initialize();
    await expect(gateway.connect("/dev/ttyACM0")).rejects.toThrow("桌面应用");
    expect(gateway.snapshot.connected).toBe(false); expect(invoke).not.toHaveBeenCalled();
  });
  it("上传委托给 Rust pet_upload 并转发进度与 committing 回调", async () => {
    const gateway = new PetGateway(); await gateway.connect("/dev/ttyACM0");
    const project = newPetProject();
    const progress = vi.fn();
    const committing = vi.fn();
    await gateway.upload(project, progress, () => false, committing);
    expect(invoke).toHaveBeenCalledWith(
      "pet_upload",
      expect.objectContaining({ expectedSessionId: 7, project }),
      undefined,
    );
    expect(progress).toHaveBeenCalledWith(0, 320);
    expect(progress).toHaveBeenLastCalledWith(320, 320);
    expect(committing).toHaveBeenCalledTimes(1);
  });
  it("Rust 返回取消错误或前端取消时映射为 PetCancelled 并通知 cancelUpload", async () => {
    const gateway = new PetGateway(); await gateway.connect("/dev/ttyACM0");
    let cancel = false;
    invoke.mockImplementation(async (name: string, args?: Arguments) => {
      if (name === "pet_upload") {
        args?.progress?.onmessage?.({ sent: 64, total: 320, committing: false });
        throw new Error(PET_UPLOAD_CANCELLED_MESSAGE);
      }
      return backend(name, args);
    });
    await expect(gateway.upload(newPetProject(), (sent) => { if (sent > 0) cancel = true; }, () => cancel)).rejects.toBeInstanceOf(PetCancelled);
    expect(invoke).toHaveBeenCalledWith("pet_cancel_upload", undefined, undefined);
    expect(gateway.snapshot.connected).toBe(true);
  });
  it("上传前已取消时立即抛出 PetCancelled，不调用 pet_upload", async () => {
    const gateway = new PetGateway(); await gateway.connect("/dev/ttyACM0");
    await expect(gateway.upload(newPetProject(), vi.fn(), () => true)).rejects.toBeInstanceOf(PetCancelled);
    expect(invoke.mock.calls.some(([name]) => name === "pet_upload")).toBe(false);
  });
  it("断开立即取消排队动作，不把旧命令写入新会话", async () => {
    const gateway = new PetGateway(); await gateway.connect("/dev/ttyACM0");
    const pending = gateway.command("pet action happy"); const rejected = expect(pending).rejects.toBeInstanceOf(PetCancelled);
    await gateway.disconnect(); await rejected;
    expect(sentCommands()).toEqual([]); expect(invoke).toHaveBeenLastCalledWith("pet_disconnect", { expectedSessionId: 7 }, undefined);
  });
  it("超时刷新失效状态，不重发动作", async () => {
    const gateway = new PetGateway(); await gateway.connect("/dev/ttyACM0");
    invoke.mockImplementation(async (name: string) => { if (name === "pet_command") throw new Error("timeout"); return { connected: false }; });
    await expect(gateway.command("pet action dance")).rejects.toThrow("timeout");
    expect(sentCommands()).toEqual(["pet action dance"]); expect(gateway.snapshot.connected).toBe(false);
  });
  it("握手期间断开会释放迟到的会话", async () => {
    let complete: (snapshot: PetSnapshot) => void = () => { throw new Error("not started"); };
    invoke.mockImplementation((name: string) => name === "pet_connect" ? new Promise<PetSnapshot>((resolve) => { complete = resolve; }) : Promise.resolve({ connected: false }));
    const gateway = new PetGateway(); const opening = gateway.connect("/dev/ttyACM0");
    const rejected = expect(opening).rejects.toBeInstanceOf(PetCancelled);
    await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("pet_connect", { portName: "/dev/ttyACM0" }, undefined));
    const closing = gateway.disconnect(); complete(session); await rejected; await closing;
    expect(invoke).toHaveBeenCalledWith("pet_disconnect", { expectedSessionId: 7 }, undefined); expect(gateway.snapshot.connected).toBe(false);
  });
});
