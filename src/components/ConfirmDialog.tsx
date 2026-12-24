import { AlertTriangle, Info, LoaderCircle } from "lucide-react";
import { useEffect, useId, useRef } from "react";

interface ConfirmDialogProps {
  open: boolean;
  title: string;
  description: string;
  detail?: string;
  confirmLabel?: string;
  cancelLabel?: string;
  tone?: "warning" | "danger" | "info";
  busy?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}

export function ConfirmDialog({
  open,
  title,
  description,
  detail,
  confirmLabel = "确认",
  cancelLabel = "取消",
  tone = "warning",
  busy = false,
  onConfirm,
  onCancel,
}: ConfirmDialogProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const descId = useId();

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (open && !dialog.open) dialog.showModal();
    else if (!open && dialog.open) dialog.close();
  }, [open]);

  if (!open) return null;

  return (
    <dialog
      ref={dialogRef}
      className={`confirm-dialog is-${tone}`}
      aria-labelledby={titleId}
      aria-describedby={descId}
      onCancel={(event) => {
        event.preventDefault();
        if (!busy) onCancel();
      }}
    >
      <div className="confirm-dialog__head">
        <span className={`confirm-dialog__icon is-${tone}`} aria-hidden="true">
          {tone === "info" ? <Info size={20} /> : <AlertTriangle size={20} />}
        </span>
        <div>
          <h2 id={titleId}>{title}</h2>
          <p id={descId}>{description}</p>
        </div>
      </div>
      {detail && <p className="confirm-dialog__detail">{detail}</p>}
      <div className="confirm-dialog__actions">
        <button type="button" className="secondary-button" disabled={busy} onClick={onCancel}>
          {cancelLabel}
        </button>
        <button
          type="button"
          className={tone === "danger" ? "danger-button" : "primary-button"}
          disabled={busy}
          onClick={onConfirm}
        >
          {busy && <LoaderCircle size={15} className="spin" />}
          {confirmLabel}
        </button>
      </div>
    </dialog>
  );
}
