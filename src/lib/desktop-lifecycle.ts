import { commands } from "../bindings";
import { pcMonitorGateway } from "./pc-monitor";
import { flushUserStorage } from "./user-storage";

export interface DesktopCloseRequest {
  id: number;
  action: "close" | "background" | "quit";
}

/** Native teardown must wait for both queued preferences and automatic saves. */
export async function completeDesktopClose(request: DesktopCloseRequest, discard = false): Promise<void> {
  await pcMonitorGateway.waitForChanges();
  if (!discard) await flushUserStorage();
  await commands.desktopCompleteClose(request.id);
}

export async function cancelDesktopClose(request: DesktopCloseRequest): Promise<void> {
  await commands.desktopCancelClose(request.id);
}
