// SPDX-License-Identifier: Apache-2.0
"use client";

/**
 * StreamDrawer — slide-over detail panel for a single stream.
 *
 * Issue #634:
 *  - Opens when a table row is clicked.
 *  - Shows every Stream field including start/stop/cliff, pending_accrual,
 *    low_balance_threshold, receipt owner, estimated exhaustion time.
 *  - Row-level actions (Withdraw) are mirrored inside the drawer.
 *  - Keyboard accessible: closes on Esc, focus-trapped while open.
 */

import { useEffect, useRef } from "react";
import { formatAmount } from "@/lib/stellar";
import type { StreamRow } from "@/lib/stellar";
import { useFocusTrap } from "./Dashboard";

interface StreamDrawerProps {
  stream: StreamRow | null;
  busyId: string | null;
  onClose: () => void;
  onWithdraw: (id: bigint) => void;
}

function fmtTime(seconds: bigint): string {
  if (seconds === 0n) return "—";
  const ms = Number(seconds) * 1000;
  return new Date(ms).toLocaleString();
}

function fmtAmount(val: bigint): string {
  return formatAmount(val);
}

/** Estimate when the stream will exhaust given current remaining and rate. */
function estimatedExhaustion(stream: StreamRow): string {
  if (stream.status_label !== "Active" || stream.rate_per_second === 0n) return "—";
  const remaining = stream.deposit - stream.withdrawn;
  if (remaining <= 0n) return "Now";
  const secondsLeft = remaining / stream.rate_per_second;
  const nowSec = BigInt(Math.floor(Date.now() / 1000));
  const exhaustAt = nowSec + secondsLeft;
  return fmtTime(exhaustAt);
}

function Row({ label, value }: { label: string; value: string }) {
  return (
    <div className="drawer-row">
      <span className="drawer-label">{label}</span>
      <span className="drawer-value">{value}</span>
    </div>
  );
}

export function StreamDrawer({ stream, busyId, onClose, onWithdraw }: StreamDrawerProps) {
  const panelRef = useRef<HTMLDivElement>(null);
  useFocusTrap(panelRef, stream !== null);

  // Close on Esc key.
  useEffect(() => {
    if (!stream) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [stream, onClose]);

  if (!stream) return null;

  const canWithdraw =
    stream.status_label === "Active" && stream.claimable > 0n && busyId === null;
  const isBusy = busyId === stream.id.toString();

  return (
    <>
      {/* Backdrop */}
      <div
        className="drawer-backdrop"
        onClick={onClose}
        aria-hidden="true"
      />

      {/* Panel */}
      <div
        ref={panelRef}
        className="drawer-panel"
        role="dialog"
        aria-modal="true"
        aria-label={`Stream ${stream.id.toString()} details`}
        tabIndex={-1}
      >
        <div className="drawer-header">
          <h2 className="drawer-title">Stream {stream.id.toString()}</h2>
          <button className="drawer-close" onClick={onClose} aria-label="Close drawer">
            ×
          </button>
        </div>

        <div className="drawer-body">
          <section className="drawer-section">
            <h3 className="drawer-section-title">Parties</h3>
            <Row label="Employer" value={stream.employer} />
            <Row label="Employee" value={stream.employee} />
            <Row label="Token" value={stream.token} />
          </section>

          <section className="drawer-section">
            <h3 className="drawer-section-title">Status</h3>
            <Row label="Status" value={stream.status_label} />
            <Row label="Type" value={stream.type_label} />
            <Row label="Locked" value={stream.locked ? "Yes" : "No"} />
          </section>

          <section className="drawer-section">
            <h3 className="drawer-section-title">Schedule</h3>
            <Row label="Start time" value={fmtTime(stream.start_time)} />
            <Row label="Stop time" value={fmtTime(stream.stop_time)} />
            <Row label="Last withdraw" value={fmtTime(stream.last_withdraw_time)} />
            <Row label="Est. exhaustion" value={estimatedExhaustion(stream)} />
          </section>

          <section className="drawer-section">
            <h3 className="drawer-section-title">Amounts</h3>
            <Row label="Deposit" value={fmtAmount(stream.deposit)} />
            <Row label="Withdrawn" value={fmtAmount(stream.withdrawn)} />
            <Row label="Claimable now" value={fmtAmount(stream.claimable)} />
            <Row label="Remaining" value={fmtAmount(stream.remaining)} />
            <Row label="Rate / second" value={`${fmtAmount(stream.rate_per_second)}/s`} />
            <Row label="Pending accrual" value={fmtAmount(stream.pending_accrual)} />
            <Row label="Low balance threshold" value={fmtAmount(stream.low_balance_threshold)} />
          </section>
        </div>

        <div className="drawer-footer">
          <button
            onClick={() => onWithdraw(stream.id)}
            disabled={!canWithdraw}
          >
            {isBusy ? "Withdrawing…" : "Withdraw"}
          </button>
          <button className="secondary" onClick={onClose}>
            Close
          </button>
        </div>
      </div>
    </>
  );
}
