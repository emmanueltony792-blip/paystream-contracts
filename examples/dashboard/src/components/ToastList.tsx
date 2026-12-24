// SPDX-License-Identifier: Apache-2.0
"use client";

/**
 * ToastList — renders the live toast queue produced by useToast.
 *
 * Issue #632:
 *  - Success/failure toasts with tx hash and explorer link.
 *  - Errors persist; successes auto-dismiss after 6 s.
 *  - Pending toasts show a spinner + "still pending" note.
 */

import type { Toast } from "@/hooks/useToast";
import { shortAddr } from "@/lib/stellar";

interface ToastListProps {
  toasts: Toast[];
  onDismiss: (id: string) => void;
  explorerHref: (txHash: string) => string;
}

const KIND_STYLE: Record<string, string> = {
  success: "toast-success",
  error: "toast-error",
  pending: "toast-pending",
};

const KIND_ICON: Record<string, string> = {
  success: "✓",
  error: "✕",
  pending: "⟳",
};

export function ToastList({ toasts, onDismiss, explorerHref }: ToastListProps) {
  if (toasts.length === 0) return null;

  return (
    <div
      className="toast-list"
      role="region"
      aria-live="polite"
      aria-label="Notifications"
    >
      {toasts.map((t) => (
        <div
          key={t.id}
          className={`toast ${KIND_STYLE[t.kind] ?? ""} ${t.alive ? "toast-in" : "toast-out"}`}
          role={t.kind === "error" ? "alert" : "status"}
        >
          <span className={`toast-icon ${t.kind === "pending" ? "spinning" : ""}`}>
            {KIND_ICON[t.kind]}
          </span>
          <div className="toast-body">
            <span className="toast-message">{t.message}</span>
            {t.txHash && (
              <a
                href={explorerHref(t.txHash)}
                target="_blank"
                rel="noopener noreferrer"
                className="toast-link"
              >
                {shortAddr(t.txHash)} ↗
              </a>
            )}
          </div>
          <button
            className="toast-close"
            onClick={() => onDismiss(t.id)}
            aria-label="Dismiss notification"
          >
            ×
          </button>
        </div>
      ))}
    </div>
  );
}
