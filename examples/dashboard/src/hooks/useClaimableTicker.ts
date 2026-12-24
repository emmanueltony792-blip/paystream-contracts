// SPDX-License-Identifier: Apache-2.0
"use client";

/**
 * useClaimableTicker — client-side per-second claimable counter.
 *
 * Issue #633: computes claimable locally from rate_per_second so the displayed
 * value increments every second without extra RPC calls.
 *
 * Rules:
 *  - Only Active streams tick.
 *  - Value is capped at min(remaining deposit, stop_time cap).
 *  - The ticker pauses while the browser tab is hidden (Page Visibility API).
 *  - Values reset cleanly when the underlying streams change (pause/cancel).
 */

import { useCallback, useEffect, useRef, useState } from "react";
import type { StreamRow } from "@/lib/stellar";

/** Map from stream id (string) to live claimable amount. */
export type ClaimableMap = Map<string, bigint>;

function computeClaimable(stream: StreamRow, nowSec: bigint): bigint {
  if (stream.status_label !== "Active") return 0n;

  const lastWithdraw = stream.last_withdraw_time;
  const stopTime = stream.stop_time;

  // Time elapsed since the last withdraw, capped at stop_time.
  const effectiveNow = nowSec > stopTime ? stopTime : nowSec;
  if (effectiveNow <= lastWithdraw) return 0n;

  const elapsed = effectiveNow - lastWithdraw;
  const accrued = elapsed * stream.rate_per_second + stream.pending_accrual;

  // Cap by remaining deposit (deposit - withdrawn).
  const maxClaimable = stream.deposit - stream.withdrawn;
  return accrued > maxClaimable ? maxClaimable : accrued;
}

export function useClaimableTicker(streams: StreamRow[]): ClaimableMap {
  const [claimable, setClaimable] = useState<ClaimableMap>(new Map());
  const rafRef = useRef<number | null>(null);
  const streamsRef = useRef<StreamRow[]>(streams);

  // Keep the ref in sync so the RAF callback always reads the latest streams
  // without needing to re-register itself every render.
  useEffect(() => {
    streamsRef.current = streams;
  }, [streams]);

  const tick = useCallback(() => {
    if (document.hidden) {
      // Paused while tab is hidden — reschedule with setTimeout to avoid
      // burning a RAF budget while invisible.
      rafRef.current = window.setTimeout(tick, 1000) as unknown as number;
      return;
    }

    const now = BigInt(Math.floor(Date.now() / 1000));
    const next = new Map<string, bigint>();
    for (const s of streamsRef.current) {
      next.set(s.id.toString(), computeClaimable(s, now));
    }
    setClaimable(next);

    // Schedule next tick in ~1 second (not RAF so we don't burn 60fps).
    rafRef.current = window.setTimeout(tick, 1000) as unknown as number;
  }, []);

  useEffect(() => {
    // Kick off the ticker immediately.
    tick();

    const onVisibilityChange = () => {
      if (!document.hidden && rafRef.current !== null) {
        // Tab became visible again — cancel the pending timeout and tick now.
        clearTimeout(rafRef.current);
        rafRef.current = null;
        tick();
      }
    };

    document.addEventListener("visibilitychange", onVisibilityChange);

    return () => {
      document.removeEventListener("visibilitychange", onVisibilityChange);
      if (rafRef.current !== null) clearTimeout(rafRef.current);
    };
  }, [tick]);

  return claimable;
}
