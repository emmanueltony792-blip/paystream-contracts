// SPDX-License-Identifier: Apache-2.0
"use client";

/**
 * useToast — lightweight toast queue for transaction feedback.
 *
 * Issue #632: success/failure toasts with tx hash + explorer link,
 * auto-dismiss on success, persist on error.
 */

import { useCallback, useEffect, useRef, useState } from "react";
import { NETWORK } from "@/lib/network";

export type ToastKind = "success" | "error" | "pending";

export interface Toast {
  id: string;
  kind: ToastKind;
  message: string;
  /** Transaction hash — drives the explorer link. */
  txHash?: string;
  /** Whether this toast is still alive (false = fading out). */
  alive: boolean;
}

/** How long (ms) a success toast stays before auto-dismissing. */
const SUCCESS_TTL = 6000;

function explorerHref(txHash: string): string {
  const base =
    NETWORK === "mainnet"
      ? "https://stellar.expert/explorer/public/tx"
      : "https://stellar.expert/explorer/testnet/tx";
  return `${base}/${txHash}`;
}

let counter = 0;
function uid() {
  return `toast-${Date.now()}-${++counter}`;
}

export interface UseToastReturn {
  toasts: Toast[];
  pushSuccess: (message: string, txHash?: string) => void;
  pushError: (message: string, txHash?: string) => void;
  pushPending: (message: string, txHash?: string) => string;
  /** Replace a pending toast (by id) with a success or error result. */
  resolvePending: (id: string, kind: "success" | "error", message: string, txHash?: string) => void;
  dismiss: (id: string) => void;
  explorerHref: typeof explorerHref;
}

export function useToast(): UseToastReturn {
  const [toasts, setToasts] = useState<Toast[]>([]);
  // Map of toast id → timer handle for auto-dismiss.
  const timers = useRef<Map<string, ReturnType<typeof setTimeout>>>(new Map());

  const dismiss = useCallback((id: string) => {
    // Mark as dead first so the CSS transition can run, then remove.
    setToasts((prev) => prev.map((t) => (t.id === id ? { ...t, alive: false } : t)));
    setTimeout(() => {
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, 300);
    const h = timers.current.get(id);
    if (h !== undefined) {
      clearTimeout(h);
      timers.current.delete(id);
    }
  }, []);

  const scheduleAutoDismiss = useCallback(
    (id: string, ttl: number) => {
      const h = setTimeout(() => dismiss(id), ttl);
      timers.current.set(id, h);
    },
    [dismiss],
  );

  // Clean up all timers when the hook unmounts.
  useEffect(() => {
    const map = timers.current;
    return () => map.forEach((h) => clearTimeout(h));
  }, []);

  const push = useCallback(
    (kind: ToastKind, message: string, txHash?: string): string => {
      const id = uid();
      setToasts((prev) => [...prev, { id, kind, message, txHash, alive: true }]);
      if (kind === "success") scheduleAutoDismiss(id, SUCCESS_TTL);
      // errors and pending toasts never auto-dismiss
      return id;
    },
    [scheduleAutoDismiss],
  );

  const pushSuccess = useCallback(
    (message: string, txHash?: string) => {
      push("success", message, txHash);
    },
    [push],
  );

  const pushError = useCallback(
    (message: string, txHash?: string) => {
      push("error", message, txHash);
    },
    [push],
  );

  const pushPending = useCallback(
    (message: string, txHash?: string): string => push("pending", message, txHash),
    [push],
  );

  const resolvePending = useCallback(
    (id: string, kind: "success" | "error", message: string, txHash?: string) => {
      setToasts((prev) =>
        prev.map((t) =>
          t.id === id ? { ...t, kind, message, txHash: txHash ?? t.txHash } : t,
        ),
      );
      if (kind === "success") scheduleAutoDismiss(id, SUCCESS_TTL);
    },
    [scheduleAutoDismiss],
  );

  return { toasts, pushSuccess, pushError, pushPending, resolvePending, dismiss, explorerHref };
}
