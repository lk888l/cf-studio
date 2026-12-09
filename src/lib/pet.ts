import { Channel } from "@tauri-apps/api/core";
import { commands, type PetSnapshot_Deserialize, type PetUploadProgress } from "../bindings";
import { deviceGateway, isTauriRuntime } from "./device";
import type { PetProject } from "./pet-model";

export type PetSnapshot = PetSnapshot_Deserialize;
export const PET_UPLOAD_CANCELLED_MESSAGE = "桌宠操作已取消。";
export class PetCancelled extends Error {
  constructor() { super(PET_UPLOAD_CANCELLED_MESSAGE); }
}
const closed = (): PetSnapshot => ({ connected: false });

export class PetGateway {
  private state = closed();
  private queue: Promise<unknown> = Promise.resolve();
  private epoch = 0;
  private readonly listeners = new Set<(snapshot: PetSnapshot) => void>();
  get snapshot(): PetSnapshot { return { ...this.state }; }
  subscribe(listener: (snapshot: PetSnapshot) => void): () => void {
    this.listeners.add(listener);
    return () => { this.listeners.delete(listener); };
  }
  private publish(snapshot: PetSnapshot): PetSnapshot {
    this.state = snapshot;
    for (const listener of this.listeners) listener(this.snapshot);
    return this.snapshot;
  }
  private serialize<T>(work: () => Promise<T>): Promise<T> {
    const result = this.queue.then(work);
    this.queue = result.catch(() => undefined);
    return result;
  }
  private async close(all: boolean): Promise<PetSnapshot> {
    if (isTauriRuntime() && (all || this.state.sessionId != null)) {
      await commands.petDisconnect(all ? null : (this.state.sessionId ?? null));
    }
    return this.publish(closed());
  }
  initialize(): Promise<PetSnapshot> {
    ++this.epoch;
    if (isTauriRuntime()) void commands.petCancelUpload().catch(() => undefined);
    return this.serialize(() => this.close(true));
  }
  listSerialPorts() { return deviceGateway.listSerialPorts(); }
  connect(portName: string): Promise<PetSnapshot> {
    const epoch = ++this.epoch;
    return this.serialize(async () => {
      if (!isTauriRuntime()) throw new Error("真实 USB 串口需要在桌面应用中连接。");
      if (!portName.trim()) throw new Error("请选择 ESP32-C3 的 USB 串口。");
      if (epoch !== this.epoch) throw new PetCancelled();
      await this.close(false);
      const snapshot = await commands.petConnect(portName);
      if (epoch !== this.epoch) {
        await commands.petDisconnect(snapshot.sessionId);
        throw new PetCancelled();
      }
      return this.publish(snapshot);
    });
  }
  disconnect(): Promise<PetSnapshot> {
    ++this.epoch;
    if (isTauriRuntime()) void commands.petCancelUpload().catch(() => undefined);
    return this.serialize(() => this.close(false));
  }
  cancelUpload(): Promise<void> {
    if (!isTauriRuntime()) return Promise.resolve();
    return commands.petCancelUpload();
  }
  private async refreshSnapshotOnError(epoch: number): Promise<void> {
    if (epoch === this.epoch) {
      try {
        const snapshot = await commands.petSnapshot();
        if (epoch === this.epoch) this.publish(snapshot);
      } catch {
        /* Explicit disconnect can still release the owned session. */
      }
    }
  }
  private session<T>(work: (sessionId: number, assertCurrent: () => void) => Promise<T>): Promise<T> {
    const epoch = this.epoch;
    const sessionId = this.state.sessionId;
    const assertCurrent = () => {
      if (epoch !== this.epoch || sessionId == null || sessionId !== this.state.sessionId || !this.state.connected) throw new PetCancelled();
    };
    return this.serialize(async () => {
      assertCurrent();
      return work(sessionId!, assertCurrent);
    });
  }
  command(command: string): Promise<string> {
    const epoch = this.epoch;
    return this.session(async (sessionId, assertCurrent) => {
      assertCurrent();
      try {
        const reply = await commands.petCommand(sessionId, command);
        assertCurrent();
        if (!reply.startsWith("pet_ok ")) throw new Error(reply || "设备没有确认桌宠命令。");
        return reply;
      } catch (reason) {
        await this.refreshSnapshotOnError(epoch);
        throw reason;
      }
    });
  }
  upload(
    project: PetProject,
    progress: (sent: number, total: number) => void,
    cancelled: () => boolean,
    onCommitting: () => void = () => undefined,
  ): Promise<void> {
    const epoch = this.epoch;
    return this.session(async (sessionId, assertCurrent) => {
      assertCurrent();
      if (cancelled()) throw new PetCancelled();
      const channel = new Channel<PetUploadProgress>();
      let notifiedCommitting = false;
      channel.onmessage = (event) => {
        if (event.committing && !notifiedCommitting) {
          notifiedCommitting = true;
          onCommitting();
        }
        progress(event.sent, event.total);
        if (cancelled()) {
          void this.cancelUpload().catch(() => undefined);
        }
      };
      try {
        await commands.petUpload(sessionId, project, channel);
        assertCurrent();
      } catch (reason) {
        await this.refreshSnapshotOnError(epoch);
        const message = reason instanceof Error ? reason.message : String(reason);
        if (message === PET_UPLOAD_CANCELLED_MESSAGE) throw new PetCancelled();
        throw reason;
      }
    });
  }
}
export const petGateway = new PetGateway();
