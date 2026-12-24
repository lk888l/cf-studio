import { AlertTriangle, CheckCircle2, Info, X, XCircle } from "lucide-react";
import { useSyncExternalStore } from "react";

export type ToastTone = "info" | "success" | "warning" | "error";

export interface ToastMessage {
  id: number;
  tone: ToastTone;
  text: string;
  durationMs: number;
}

let nextToastId = 1;
let toasts: ToastMessage[] = [];
const listeners = new Set<() => void>();
const timers = new Map<number, ReturnType<typeof setTimeout>>();

function emit(): void {
  for (const listener of listeners) listener();
}

export function dismissToast(id: number): void {
  const timer = timers.get(id);
  if (timer) {
    clearTimeout(timer);
    timers.delete(id);
  }
  const next = toasts.filter((item) => item.id !== id);
  if (next.length !== toasts.length) {
    toasts = next;
    emit();
  }
}

function scheduleDismiss(item: ToastMessage): void {
  if (item.durationMs <= 0) return;
  const existing = timers.get(item.id);
  if (existing) clearTimeout(existing);
  timers.set(item.id, setTimeout(() => dismissToast(item.id), item.durationMs));
}

export function pushToast(text: string, tone: ToastTone = "info", durationMs?: number): number {
  const trimmed = text.trim();
  if (!trimmed) return 0;
  // Deduplicate identical consecutive toast messages.
  const duplicate = toasts.find((item) => item.text === trimmed && item.tone === tone);
  if (duplicate) {
    scheduleDismiss(duplicate);
    return duplicate.id;
  }
  const duration = durationMs ?? (tone === "error" || tone === "warning" ? 6500 : 4200);
  const item: ToastMessage = { id: nextToastId++, tone, text: trimmed, durationMs: duration };
  toasts = [...toasts.slice(-3), item];
  emit();
  scheduleDismiss(item);
  return item.id;
}

export const toast = {
  info: (text: string, durationMs?: number) => pushToast(text, "info", durationMs),
  success: (text: string, durationMs?: number) => pushToast(text, "success", durationMs),
  warning: (text: string, durationMs?: number) => pushToast(text, "warning", durationMs),
  error: (text: string, durationMs?: number) => pushToast(text, "error", durationMs),
  dismiss: dismissToast,
};

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}

function getSnapshot(): readonly ToastMessage[] {
  return toasts;
}

export function ToastHost() {
  const items = useSyncExternalStore(subscribe, getSnapshot, getSnapshot);
  if (items.length === 0) return null;

  return (
    <section className="toast-host" aria-live="polite" aria-label="系统通知">
      {items.map((item) => {
        const Icon = item.tone === "success"
          ? CheckCircle2
          : item.tone === "warning"
            ? AlertTriangle
            : item.tone === "error"
              ? XCircle
              : Info;
        return (
          <div
            key={item.id}
            className={`toast-item is-${item.tone}`}
            role={item.tone === "error" ? "alert" : "status"}
          >
            <Icon size={17} aria-hidden="true" />
            <span>{item.text}</span>
            <button
              type="button"
              className="toast-item__close"
              aria-label="关闭通知"
              onClick={() => dismissToast(item.id)}
            >
              <X size={14} />
            </button>
          </div>
        );
      })}
    </section>
  );
}
