import { ExternalLink } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { commands } from "../../bindings";
import { isTauriRuntime } from "../../lib/device";
import { braceletChannel, braceletFrame, braceletPreview, type BraceletMessage } from "../../lib/knob-bracelet";
import type { KnobTelemetry } from "../../lib/knob";

interface BraceletProps {
  connected: boolean;
  status: KnobTelemetry | null;
  epoch: number;
  preview: number;
  width?: number;
  reducedMotion: boolean;
  onPoll?: () => void;
}

export function KnobBraceletButton({ connected, status, epoch, preview, width, reducedMotion, onPoll }: BraceletProps) {
  const [error, setError] = useState("");
  const [channel, setChannel] = useState<BroadcastChannel | null>(null);
  const [id] = useState(() => crypto.getRandomValues(new Uint32Array(1))[0]!);
  const popup = useRef<Window | null>(null);
  const pending = useRef<Promise<null> | null>(null);

  useEffect(() => {
    if (!channel) return;
    const message: BraceletMessage = {
      frame: status ? braceletFrame(status, connected, epoch) : braceletPreview(preview, width),
      reducedMotion,
    };
    // The child can finish loading after the first sample, or reopen while idle.
    // While the main window is minimized, the visible bracelet window drives poll wakeups.
    channel.onmessage = event => {
      if (event.data === "ready") channel.postMessage(message);
      else if (event.data === "poll") onPoll?.();
    };
    channel.postMessage(message);
  }, [channel, connected, status, epoch, preview, width, reducedMotion, onPoll]);

  useEffect(() => {
    if (!channel) return;
    const close = () => {
      channel.close();
      popup.current?.close();
      if (isTauriRuntime()) {
        // Wait for an in-flight window creation when navigating back immediately.
        void Promise.resolve(pending.current).then(() => commands.knobBraceletWindow(id, false)).catch(() => undefined);
      }
    };
    window.addEventListener("pagehide", close);
    return () => { window.removeEventListener("pagehide", close); close(); };
  }, [channel, id]);

  async function open() {
    if (pending.current) return;
    setError("");
    try {
      if (!channel) setChannel(new BroadcastChannel(braceletChannel(id)));
      if (isTauriRuntime()) {
        pending.current = commands.knobBraceletWindow(id, true);
        await pending.current;
      } else if (popup.current && !popup.current.closed) {
        popup.current.focus();
      } else {
        popup.current = window.open(`bracelet.html?channel=${id}`, braceletChannel(id), "popup,width=520,height=640");
        if (!popup.current) setError("浏览器拦截了手串窗口，请允许此站点打开弹窗。");
      }
    } catch (reason) {
      setError(String(reason));
    } finally {
      pending.current = null;
    }
  }

  return <>
    <button type="button" className="secondary-button knob-bracelet-button" onClick={open}>
      <svg width="20" height="20" viewBox="0 0 24 24" aria-hidden="true">
        {Array.from({ length: 10 }, (_, i) =>
          <circle key={i} cx="12" cy="3.5" r={i === 5 ? 2.7 : 2.1} fill={i === 5 ? "#bf8944" : "currentColor"} transform={`rotate(${i * 36} 12 12)`} />)}
      </svg>
      电子手串 <ExternalLink size={14} />
    </button>
    {error && <span className="knob-validation" role="alert">{error}</span>}
  </>;
}
