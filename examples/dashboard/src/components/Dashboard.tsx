"use client";

// Dashboard — employer/employee PayStream UI
// Implements: #628 lifecycle controls, #629 skeletons/optimistic UI,
//             #630 dark mode toggle, #631 virtualised stream list.

import {
  useCallback,
  useEffect,
  useRef,
  useState,
} from "react";
import {
  approveToken,
  burnRate,
  cancelStream,
  ensureConnected,
  formatAmount,
  getMinDeposit,
  getPaused,
  getTokenAllowance,
  loadEmployeeStreams,
  loadEmployerStreams,
  pauseStream,
  resumeStream,
  STREAM_CONTRACT_ID,
  shortAddr,
  topUpStream,
  updateRate,
  withdraw,
  withdrawAll,
  type StreamRow,
  type StreamStatus,
} from "@/lib/stellar";

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

type Tab = "employer" | "employee";

// ---------------------------------------------------------------------------
// Storage / session helpers
// ---------------------------------------------------------------------------

const STORAGE_KEY = "paystream.session";
const THEME_KEY = "paystream.theme";

type PersistedSession = { address: string; tab: Tab };

function readSession(): PersistedSession | null {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return null;
    const p = JSON.parse(raw) as Partial<PersistedSession>;
    if (typeof p.address !== "string" || !p.address) return null;
    return { address: p.address, tab: p.tab === "employee" ? "employee" : "employer" };
  } catch { return null; }
}
function writeSession(s: PersistedSession) {
  try { window.localStorage.setItem(STORAGE_KEY, JSON.stringify(s)); } catch { /* ignore */ }
}
function clearSession() {
  try { window.localStorage.removeItem(STORAGE_KEY); } catch { /* ignore */ }
}

// ---------------------------------------------------------------------------
// #630 — dark mode
// ---------------------------------------------------------------------------

type Theme = "light" | "dark";

function readTheme(): Theme | null {
  try { return (window.localStorage.getItem(THEME_KEY) as Theme) || null; } catch { return null; }
}
function writeTheme(t: Theme) {
  try { window.localStorage.setItem(THEME_KEY, t); } catch { /* ignore */ }
}

/** Apply `theme` to the <html> element as a data-theme attribute. */
function applyTheme(theme: Theme) {
  document.documentElement.setAttribute("data-theme", theme);
}

function useTheme(): [Theme, () => void] {
  const [theme, setTheme] = useState<Theme>("dark");

  useEffect(() => {
    // On first visit, honour OS preference; afterwards restore persisted choice.
    const stored = readTheme();
    const resolved: Theme = stored
      ?? (window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark");
    setTheme(resolved);
    applyTheme(resolved);
  }, []);

  const toggle = useCallback(() => {
    setTheme((prev) => {
      const next: Theme = prev === "dark" ? "light" : "dark";
      writeTheme(next);
      applyTheme(next);
      return next;
    });
  }, []);

  return [theme, toggle];
}

// ---------------------------------------------------------------------------
// #629 — Skeleton rows
// ---------------------------------------------------------------------------

function SkeletonRow({ cols }: { cols: number }) {
  return (
    <tr aria-hidden="true" className="skeleton-row">
      {Array.from({ length: cols }).map((_, i) => (
        <td key={i}><span className="skeleton-cell" /></td>
      ))}
    </tr>
  );
}

function SkeletonTable({ tab, rows = 4 }: { tab: Tab; rows?: number }) {
  const cols = tab === "employer" ? 6 : 6;
  return (
    <div className="table-wrap" role="status" aria-label="Loading streams…">
      <table>
        <thead>
          <tr>
            <th>ID</th>
            <th>{tab === "employer" ? "Employee" : "Employer"}</th>
            <th>Status</th>
            <th>Claimable</th>
            <th>Rate /s</th>
            <th>Actions</th>
          </tr>
        </thead>
        <tbody>
          {Array.from({ length: rows }).map((_, i) => (
            <SkeletonRow key={i} cols={cols} />
          ))}
        </tbody>
      </table>
    </div>
  );
}

// ---------------------------------------------------------------------------
// #628 — Employer action modals
// ---------------------------------------------------------------------------

interface ConfirmCancelProps {
  stream: StreamRow;
  onConfirm: (reason: string) => void;
  onClose: () => void;
}

function ConfirmCancelModal({ stream, onConfirm, onClose }: ConfirmCancelProps) {
  const [reason, setReason] = useState("");
  const dialogRef = useRef<HTMLDivElement>(null);
  useFocusTrap(dialogRef, true);

  const refund = stream.deposit - stream.withdrawn - stream.claimable;

  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true" aria-labelledby="cancel-title">
      <div className="modal" ref={dialogRef}>
        <h2 id="cancel-title" style={{ marginTop: 0 }}>Cancel stream #{stream.id.toString()}</h2>
        <p style={{ color: "var(--muted)", fontSize: 14 }}>
          Employee receives: <strong>{formatAmount(stream.claimable)}</strong><br />
          Refunded to you: <strong>{formatAmount(refund > 0n ? refund : 0n)}</strong>
        </p>
        <label className="field-label" htmlFor="cancel-reason">Reason (optional)</label>
        <input
          id="cancel-reason"
          type="text"
          placeholder="e.g. role_end"
          value={reason}
          onChange={(e) => setReason(e.target.value)}
          style={{ width: "100%", marginBottom: 16 }}
        />
        <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
          <button className="secondary" onClick={onClose}>Keep stream</button>
          <button
            style={{ background: "var(--red)" }}
            onClick={() => onConfirm(reason.trim())}
          >
            Confirm cancel
          </button>
        </div>
      </div>
    </div>
  );
}

interface TopUpModalProps {
  stream: StreamRow;
  onConfirm: (amount: bigint) => void;
  onClose: () => void;
}

function TopUpModal({ stream, onConfirm, onClose }: TopUpModalProps) {
  const [raw, setRaw] = useState("");
  const [checkingAllowance, setCheckingAllowance] = useState(false);
  const [needsApproval, setNeedsApproval] = useState(false);
  const [approving, setApproving] = useState(false);
  const [approveError, setApproveError] = useState("");
  const dialogRef = useRef<HTMLDivElement>(null);
  useFocusTrap(dialogRef, true);

  const amount: bigint | null = (() => {
    try { return raw.trim() ? BigInt(raw.trim()) : null; } catch { return null; }
  })();

  const checkAllowance = useCallback(async () => {
    if (!amount || amount <= 0n) return;
    setCheckingAllowance(true);
    setApproveError("");
    try {
      const allowance = await getTokenAllowance(stream.employer, stream.token, stream.employer);
      setNeedsApproval(allowance < amount);
    } catch {
      setNeedsApproval(true);
    } finally {
      setCheckingAllowance(false);
    }
  }, [amount, stream.employer, stream.token]);

  useEffect(() => {
    if (amount && amount > 0n) {
      void checkAllowance();
    } else {
      setNeedsApproval(false);
    }
  }, [amount, checkAllowance]);

  const doApprove = async () => {
    if (!amount) return;
    setApproving(true);
    setApproveError("");
    try {
      await approveToken(stream.token, amount);
      setNeedsApproval(false);
    } catch (e) {
      setApproveError(String((e as Error).message ?? e));
    } finally {
      setApproving(false);
    }
  };

  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true" aria-labelledby="topup-title">
      <div className="modal" ref={dialogRef}>
        <h2 id="topup-title" style={{ marginTop: 0 }}>Top up stream #{stream.id.toString()}</h2>
        <label className="field-label" htmlFor="topup-amount">Amount (base units)</label>
        <input
          id="topup-amount"
          type="text"
          inputMode="numeric"
          placeholder="e.g. 10000000"
          value={raw}
          onChange={(e) => setRaw(e.target.value)}
          style={{ width: "100%", marginBottom: 8 }}
        />
        {checkingAllowance && (
          <p className="muted" style={{ fontSize: 13 }}>Checking token allowance…</p>
        )}
        {approveError && <p className="error-inline">{approveError}</p>}
        {needsApproval && !checkingAllowance && (
          <p className="muted" style={{ fontSize: 13 }}>
            The contract needs your approval to spend this token before topping up.
          </p>
        )}
        <div style={{ display: "flex", gap: 8, justifyContent: "flex-end", marginTop: 8 }}>
          <button className="secondary" onClick={onClose}>Cancel</button>
          {needsApproval ? (
            <button onClick={doApprove} disabled={!amount || approving}>
              {approving ? "Approving…" : "Approve token"}
            </button>
          ) : (
            <button
              onClick={() => amount && onConfirm(amount)}
              disabled={!amount || amount <= 0n || checkingAllowance}
            >
              Top up
            </button>
          )}
        </div>
      </div>
    </div>
  );
}

interface UpdateRateModalProps {
  stream: StreamRow;
  onConfirm: (rate: bigint) => void;
  onClose: () => void;
}

function UpdateRateModal({ stream, onConfirm, onClose }: UpdateRateModalProps) {
  const [raw, setRaw] = useState(stream.rate_per_second.toString());
  const dialogRef = useRef<HTMLDivElement>(null);
  useFocusTrap(dialogRef, true);

  const rate: bigint | null = (() => {
    try { return raw.trim() ? BigInt(raw.trim()) : null; } catch { return null; }
  })();

  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true" aria-labelledby="rate-title">
      <div className="modal" ref={dialogRef}>
        <h2 id="rate-title" style={{ marginTop: 0 }}>Update rate — stream #{stream.id.toString()}</h2>
        <p className="muted" style={{ fontSize: 13 }}>
          Current rate: {formatAmount(stream.rate_per_second)}/s
        </p>
        <label className="field-label" htmlFor="new-rate">New rate (base units/s)</label>
        <input
          id="new-rate"
          type="text"
          inputMode="numeric"
          value={raw}
          onChange={(e) => setRaw(e.target.value)}
          style={{ width: "100%", marginBottom: 16 }}
        />
        <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
          <button className="secondary" onClick={onClose}>Cancel</button>
          <button
            onClick={() => rate && onConfirm(rate)}
            disabled={!rate || rate <= 0n}
          >
            Update rate
          </button>
        </div>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Focus-trap hook (accessibility for modals)
// ---------------------------------------------------------------------------

const FOCUSABLE =
  'a[href], button:not([disabled]), textarea:not([disabled]), input:not([disabled]), select:not([disabled]), [tabindex]:not([tabindex="-1"])';

function useFocusTrap(ref: React.RefObject<HTMLElement | null>, active: boolean) {
  useEffect(() => {
    if (!active) return;
    const container = ref.current;
    if (!container) return;
    const prev = document.activeElement as HTMLElement | null;
    const all = () =>
      Array.from(container.querySelectorAll<HTMLElement>(FOCUSABLE)).filter(
        (el) => el.offsetParent !== null || el === document.activeElement,
      );
    (all()[0] ?? container).focus();
    const handler = (e: KeyboardEvent) => {
      if (e.key !== "Tab") return;
      const items = all();
      if (!items.length) { e.preventDefault(); container.focus(); return; }
      const first = items[0], last = items[items.length - 1];
      const cur = document.activeElement as HTMLElement | null;
      if (e.shiftKey) {
        if (cur === first || !container.contains(cur)) { e.preventDefault(); last.focus(); }
      } else if (cur === last || !container.contains(cur)) {
        e.preventDefault(); first.focus();
      }
    };
    container.addEventListener("keydown", handler);
    return () => {
      container.removeEventListener("keydown", handler);
      prev?.focus?.();
    };
  }, [ref, active]);
}

// ---------------------------------------------------------------------------
// #631 — Virtualised stream list
// Renders a fixed-height viewport; only the visible rows + overscan are
// actually in the DOM. Scroll position is preserved across data refreshes.
// For small lists (< 50 rows) it falls back to a plain table.
// ---------------------------------------------------------------------------

const ROW_HEIGHT = 48; // px — must match CSS
const OVERSCAN = 5;
const VIRTUALISE_THRESHOLD = 50;

interface VirtualTableProps {
  tab: Tab;
  streams: StreamRow[];
  busyId: string | null;
  onWithdraw: (id: bigint) => void;
  onTopUp?: (s: StreamRow) => void;
  onPause?: (s: StreamRow) => void;
  onResume?: (s: StreamRow) => void;
  onCancel?: (s: StreamRow) => void;
  onUpdateRate?: (s: StreamRow) => void;
}

function StreamTable(props: VirtualTableProps) {
  const { streams } = props;
  if (streams.length < VIRTUALISE_THRESHOLD) {
    return <PlainStreamTable {...props} />;
  }
  return <VirtualStreamTable {...props} />;
}

function PlainStreamTable({
  tab, streams, busyId, onWithdraw, onTopUp, onPause, onResume, onCancel, onUpdateRate,
}: VirtualTableProps) {
  return (
    <div className="table-wrap">
      <table>
        <StreamThead tab={tab} />
        <tbody>
          {streams.map((s) => (
            <StreamTr
              key={s.id.toString()}
              tab={tab}
              stream={s}
              busyId={busyId}
              onWithdraw={onWithdraw}
              onTopUp={onTopUp}
              onPause={onPause}
              onResume={onResume}
              onCancel={onCancel}
              onUpdateRate={onUpdateRate}
            />
          ))}
        </tbody>
      </table>
    </div>
  );
}

function VirtualStreamTable(props: VirtualTableProps) {
  const { tab, streams, busyId, onWithdraw, onTopUp, onPause, onResume, onCancel, onUpdateRate } = props;
  const viewportRef = useRef<HTMLDivElement>(null);
  const [scrollTop, setScrollTop] = useState(0);
  // Restore scroll position when streams list is refreshed.
  const savedScrollRef = useRef(0);

  const viewportHeight = 400; // px — matches CSS .virtual-viewport
  const totalHeight = streams.length * ROW_HEIGHT;

  const startIndex = Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN);
  const visibleCount = Math.ceil(viewportHeight / ROW_HEIGHT) + OVERSCAN * 2;
  const endIndex = Math.min(streams.length, startIndex + visibleCount);
  const visibleStreams = streams.slice(startIndex, endIndex);

  const onScroll = useCallback((e: React.UIEvent<HTMLDivElement>) => {
    const st = (e.currentTarget as HTMLDivElement).scrollTop;
    savedScrollRef.current = st;
    setScrollTop(st);
  }, []);

  // Restore scroll when the stream list changes (e.g. after refresh).
  useEffect(() => {
    if (viewportRef.current) {
      viewportRef.current.scrollTop = savedScrollRef.current;
    }
  }, [streams]);

  return (
    <div
      className="table-wrap virtual-viewport"
      ref={viewportRef}
      onScroll={onScroll}
      style={{ height: viewportHeight, overflowY: "auto", position: "relative" }}
      aria-label={`Stream list, ${streams.length} streams`}
    >
      {/* Spacer to give the scrollbar the correct total height */}
      <div style={{ height: totalHeight, position: "relative" }}>
        <table
          style={{
            position: "absolute",
            top: startIndex * ROW_HEIGHT,
            width: "100%",
            tableLayout: "fixed",
          }}
        >
          <StreamThead tab={tab} />
          <tbody>
            {visibleStreams.map((s) => (
              <StreamTr
                key={s.id.toString()}
                tab={tab}
                stream={s}
                busyId={busyId}
                onWithdraw={onWithdraw}
                onTopUp={onTopUp}
                onPause={onPause}
                onResume={onResume}
                onCancel={onCancel}
                onUpdateRate={onUpdateRate}
              />
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}

function StreamThead({ tab }: { tab: Tab }) {
  return (
    <thead>
      <tr>
        <th>ID</th>
        <th>{tab === "employer" ? "Employee" : "Employer"}</th>
        <th>Status</th>
        <th>Claimable</th>
        <th>Rate /s</th>
        <th style={{ textAlign: "right" }}>Actions</th>
      </tr>
    </thead>
  );
}

// Status-to-tooltip for disabled employer action buttons (#628)
function disabledTip(action: string, status: StreamStatus): string {
  if (action === "pause" && status !== "Active") return "Only active streams can be paused";
  if (action === "resume" && status !== "Paused") return "Only paused streams can be resumed";
  if (action === "cancel" && (status === "Cancelled" || status === "Exhausted"))
    return "Stream already ended";
  if (action === "topup" && (status === "Cancelled" || status === "Exhausted"))
    return "Cannot top up an ended stream";
  if (action === "rate" && status !== "Active") return "Only active streams support rate changes";
  return "";
}

interface StreamTrProps {
  tab: Tab;
  stream: StreamRow;
  busyId: string | null;
  onWithdraw: (id: bigint) => void;
  onTopUp?: (s: StreamRow) => void;
  onPause?: (s: StreamRow) => void;
  onResume?: (s: StreamRow) => void;
  onCancel?: (s: StreamRow) => void;
  onUpdateRate?: (s: StreamRow) => void;
}

function StreamTr({
  tab, stream: s, busyId, onWithdraw, onTopUp, onPause, onResume, onCancel, onUpdateRate,
}: StreamTrProps) {
  const isBusy = busyId === s.id.toString();
  const anyBusy = busyId !== null;
  const st = s.status_label;

  return (
    <tr style={{ height: ROW_HEIGHT }}>
      <td data-label="ID">{s.id.toString()}</td>
      <td data-label={tab === "employer" ? "Employee" : "Employer"}>
        <code>{shortAddr(tab === "employer" ? s.employee : s.employer)}</code>
      </td>
      <td data-label="Status">
        {/* #629 — optimistic visual while action is in-flight */}
        <span className={`pill ${isBusy ? "pending" : st}`}>
          {isBusy ? "…" : st}
        </span>
      </td>
      <td data-label="Claimable">{formatAmount(s.claimable)}</td>
      <td data-label="Rate /s">
        {st === "Active" ? `${formatAmount(s.rate_per_second)}/s` : "—"}
      </td>
      <td data-label="Actions" style={{ textAlign: "right" }}>
        <div className="action-group">
          {tab === "employee" ? (
            <button
              onClick={() => onWithdraw(s.id)}
              disabled={st !== "Active" || s.claimable <= 0n || anyBusy}
              aria-label={`Withdraw from stream ${s.id}`}
            >
              {isBusy ? "…" : "Withdraw"}
            </button>
          ) : (
            /* Employer actions (#628) */
            <>
              <ActionButton
                label="Top up"
                disabled={st === "Cancelled" || st === "Exhausted" || anyBusy}
                tip={disabledTip("topup", st)}
                onClick={() => onTopUp?.(s)}
              />
              <ActionButton
                label="Pause"
                disabled={st !== "Active" || anyBusy}
                tip={disabledTip("pause", st)}
                onClick={() => onPause?.(s)}
              />
              <ActionButton
                label="Resume"
                disabled={st !== "Paused" || anyBusy}
                tip={disabledTip("resume", st)}
                onClick={() => onResume?.(s)}
              />
              <ActionButton
                label="Rate"
                disabled={st !== "Active" || anyBusy}
                tip={disabledTip("rate", st)}
                onClick={() => onUpdateRate?.(s)}
              />
              <ActionButton
                label="Cancel"
                danger
                disabled={st === "Cancelled" || st === "Exhausted" || anyBusy}
                tip={disabledTip("cancel", st)}
                onClick={() => onCancel?.(s)}
              />
            </>
          )}
        </div>
      </td>
    </tr>
  );
}

function ActionButton({
  label, disabled, tip, onClick, danger,
}: {
  label: string;
  disabled: boolean;
  tip: string;
  onClick: () => void;
  danger?: boolean;
}) {
  return (
    <button
      className={`secondary action-btn${danger ? " danger" : ""}`}
      disabled={disabled}
      title={disabled ? tip : undefined}
      aria-label={label}
      onClick={onClick}
    >
      {label}
    </button>
  );
}

// ---------------------------------------------------------------------------
// Stat card
// ---------------------------------------------------------------------------

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div className="card">
      <div className="label">{label}</div>
      <div className="value">{value}</div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Main Dashboard
// ---------------------------------------------------------------------------

type Modal =
  | { type: "topup"; stream: StreamRow }
  | { type: "cancel"; stream: StreamRow }
  | { type: "rate"; stream: StreamRow }
  | null;

export default function Dashboard() {
  const [theme, toggleTheme] = useTheme();

  const [address, setAddress] = useState("");
  const [tab, setTab] = useState<Tab>("employer");
  const [employerStreams, setEmployerStreams] = useState<StreamRow[]>([]);
  const [employeeStreams, setEmployeeStreams] = useState<StreamRow[]>([]);

  // #629 — separate loading/error states to enable skeleton + stale fallback
  const [loading, setLoading] = useState(false);
  const [prevEmployer, setPrevEmployer] = useState<StreamRow[]>([]);
  const [prevEmployee, setPrevEmployee] = useState<StreamRow[]>([]);
  const [refreshError, setRefreshError] = useState("");

  const [busyId, setBusyId] = useState<string | null>(null);
  const [actionError, setActionError] = useState("");
  const [minDeposit, setMinDeposit] = useState<bigint | null>(null);
  const [paused, setPaused] = useState<boolean | null>(null);

  const [modal, setModal] = useState<Modal>(null);
  const closeModal = () => setModal(null);

  // ---------------------------------------------------------------------------
  // Data loading
  // ---------------------------------------------------------------------------

  const refresh = useCallback(async (addr: string, silent = false) => {
    if (!silent) setLoading(true);
    setRefreshError("");
    try {
      const [emp, epi] = await Promise.all([
        loadEmployerStreams(addr),
        loadEmployeeStreams(addr),
      ]);
      setEmployerStreams(emp);
      setEmployeeStreams(epi);
      setPrevEmployer(emp);
      setPrevEmployee(epi);
    } catch (e) {
      setRefreshError(String((e as Error).message ?? e));
      // #629 — fall back to stale data on error rather than wiping the table
      setEmployerStreams(prevEmployer);
      setEmployeeStreams(prevEmployee);
    } finally {
      if (!silent) setLoading(false);
    }
  }, [prevEmployer, prevEmployee]);

  const connect = async () => {
    try {
      const a = await ensureConnected();
      setAddress(a);
      writeSession({ address: a, tab });
      await refresh(a);
    } catch (e) {
      setActionError(String((e as Error).message ?? e));
    }
  };

  useEffect(() => {
    if (!STREAM_CONTRACT_ID) {
      setRefreshError("NEXT_PUBLIC_STREAM_CONTRACT_ID is not set — copy .env.example to .env.local.");
      return;
    }
    const session = readSession();
    if (session) {
      setAddress(session.address);
      setTab(session.tab);
      void refresh(session.address);
    }
    let cancelled = false;
    (async () => {
      try {
        const dummy = "GAAZI4TCR3TY5OJHCTJC2A4QSY6CJWJH5IAJTGKIN2ER7LBNVKOCCWN";
        const [min, isPaused] = await Promise.all([getMinDeposit(dummy), getPaused(dummy)]);
        if (!cancelled) { setMinDeposit(min); setPaused(isPaused); }
      } catch { /* non-fatal */ }
    })();
    return () => { cancelled = true; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const streams = tab === "employer" ? employerStreams : employeeStreams;
  const totalClaimable = streams
    .filter((s) => s.status_label === "Active")
    .reduce((acc, s) => acc + s.claimable, 0n);

  // ---------------------------------------------------------------------------
  // Employee action
  // ---------------------------------------------------------------------------

  const doWithdraw = async (streamId: bigint) => {
    setBusyId(streamId.toString());
    setActionError("");
    // #629 — optimistic: mark pending immediately
    setEmployeeStreams((prev) =>
      prev.map((s) =>
        s.id === streamId ? { ...s, status_label: s.status_label } : s,
      ),
    );
    try {
      await withdraw(address, streamId);
      await refresh(address, true);
    } catch (e) {
      setActionError(String((e as Error).message ?? e));
      setEmployeeStreams(prevEmployee);
    } finally {
      setBusyId(null);
    }
  };

  const doWithdrawAll = async () => {
    setBusyId("all");
    setActionError("");
    try {
      await withdrawAll(address);
      await refresh(address, true);
    } catch (e) {
      setActionError(String((e as Error).message ?? e));
    } finally {
      setBusyId(null);
    }
  };

  // ---------------------------------------------------------------------------
  // #628 — Employer actions
  // ---------------------------------------------------------------------------

  const optimisticUpdate = (streamId: bigint, patch: Partial<StreamRow>) => {
    setEmployerStreams((prev) =>
      prev.map((s) => (s.id === streamId ? { ...s, ...patch } : s)),
    );
  };

  const doTopUp = async (stream: StreamRow, amount: bigint) => {
    closeModal();
    setBusyId(stream.id.toString());
    setActionError("");
    // Optimistic: increase deposit
    optimisticUpdate(stream.id, { deposit: stream.deposit + amount });
    try {
      await topUpStream(address, stream.id, amount);
      await refresh(address, true);
    } catch (e) {
      setActionError(String((e as Error).message ?? e));
      setEmployerStreams(prevEmployer);
    } finally {
      setBusyId(null);
    }
  };

  const doPause = async (stream: StreamRow) => {
    setBusyId(stream.id.toString());
    setActionError("");
    optimisticUpdate(stream.id, { status_label: "Paused" });
    try {
      await pauseStream(address, stream.id);
      await refresh(address, true);
    } catch (e) {
      setActionError(String((e as Error).message ?? e));
      setEmployerStreams(prevEmployer);
    } finally {
      setBusyId(null);
    }
  };

  const doResume = async (stream: StreamRow) => {
    setBusyId(stream.id.toString());
    setActionError("");
    optimisticUpdate(stream.id, { status_label: "Active" });
    try {
      await resumeStream(address, stream.id);
      await refresh(address, true);
    } catch (e) {
      setActionError(String((e as Error).message ?? e));
      setEmployerStreams(prevEmployer);
    } finally {
      setBusyId(null);
    }
  };

  const doCancel = async (stream: StreamRow, reason: string) => {
    closeModal();
    setBusyId(stream.id.toString());
    setActionError("");
    optimisticUpdate(stream.id, { status_label: "Cancelled" });
    try {
      await cancelStream(address, stream.id, reason || undefined);
      await refresh(address, true);
    } catch (e) {
      setActionError(String((e as Error).message ?? e));
      setEmployerStreams(prevEmployer);
    } finally {
      setBusyId(null);
    }
  };

  const doUpdateRate = async (stream: StreamRow, rate: bigint) => {
    closeModal();
    setBusyId(stream.id.toString());
    setActionError("");
    optimisticUpdate(stream.id, { rate_per_second: rate });
    try {
      await updateRate(address, stream.id, rate);
      await refresh(address, true);
    } catch (e) {
      setActionError(String((e as Error).message ?? e));
      setEmployerStreams(prevEmployer);
    } finally {
      setBusyId(null);
    }
  };

  // ---------------------------------------------------------------------------
  // Render
  // ---------------------------------------------------------------------------

  return (
    <>
      {/* Modals (#628) */}
      {modal?.type === "topup" && (
        <TopUpModal
          stream={modal.stream}
          onConfirm={(amount) => doTopUp(modal.stream, amount)}
          onClose={closeModal}
        />
      )}
      {modal?.type === "cancel" && (
        <ConfirmCancelModal
          stream={modal.stream}
          onConfirm={(reason) => doCancel(modal.stream, reason)}
          onClose={closeModal}
        />
      )}
      {modal?.type === "rate" && (
        <UpdateRateModal
          stream={modal.stream}
          onConfirm={(rate) => doUpdateRate(modal.stream, rate)}
          onClose={closeModal}
        />
      )}

      <main id="main-content">
        <a href="#main-content" className="skip-link">Skip to content</a>

        <header>
          <div>
            <h1>PayStream Dashboard</h1>
            <div className="muted">
              Contract:{" "}
              <code>{STREAM_CONTRACT_ID ? shortAddr(STREAM_CONTRACT_ID) : "not configured"}</code>
            </div>
          </div>
          <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
            {/* #630 — dark/light toggle */}
            <button
              className="secondary"
              onClick={toggleTheme}
              aria-label={`Switch to ${theme === "dark" ? "light" : "dark"} mode`}
              title={`Switch to ${theme === "dark" ? "light" : "dark"} mode`}
            >
              {theme === "dark" ? "☀ Light" : "☾ Dark"}
            </button>
            {address && (
              <button
                className="secondary"
                onClick={() => refresh(address)}
                disabled={loading}
                aria-label="Refresh stream list"
              >
                {loading ? "Refreshing…" : "Refresh"}
              </button>
            )}
            <button onClick={connect} disabled={loading}>
              {address ? shortAddr(address) : "Connect wallet"}
            </button>
          </div>
        </header>

        {(actionError || refreshError) && (
          <div className="error" role="alert">
            {actionError || refreshError}
            {refreshError && (
              <> — <button className="secondary" style={{ marginLeft: 8 }} onClick={() => address && refresh(address)}>Retry</button></>
            )}
          </div>
        )}

        {paused === true && (
          <div className="notice" role="status">
            The contract is currently paused — new streams cannot be created.
          </div>
        )}

        {!address ? (
          <div className="notice">Connect your Freighter wallet to view streams.</div>
        ) : (
          <>
            <div className="tabs" role="tablist">
              <button
                role="tab"
                aria-selected={tab === "employer"}
                className={tab === "employer" ? "active" : ""}
                onClick={() => { setTab("employer"); writeSession({ address, tab: "employer" }); }}
              >
                Employer ({employerStreams.length})
              </button>
              <button
                role="tab"
                aria-selected={tab === "employee"}
                className={tab === "employee" ? "active" : ""}
                onClick={() => { setTab("employee"); writeSession({ address, tab: "employee" }); }}
              >
                Employee ({employeeStreams.length})
              </button>
            </div>

            {tab === "employer" ? (
              <div className="cards">
                <Stat label="Streams" value={String(employerStreams.length)} />
                <Stat label="Burn rate /s" value={formatAmount(burnRate(employerStreams))} />
                <Stat label="Total claimable" value={formatAmount(totalClaimable)} />
                <Stat
                  label="Total remaining"
                  value={formatAmount(employerStreams.reduce((s, x) => s + x.remaining, 0n))}
                />
              </div>
            ) : (
              <div className="cards">
                <Stat label="Streams" value={String(employeeStreams.length)} />
                <Stat label="Claimable now" value={formatAmount(totalClaimable)} />
              </div>
            )}

            {tab === "employee" && totalClaimable > 0n && (
              <p>
                <button onClick={doWithdrawAll} disabled={busyId !== null}>
                  {busyId === "all" ? "Withdrawing…" : "Withdraw all"}
                </button>
              </p>
            )}

            {/* #629 — skeleton while first load, stale table + error on retry failure */}
            {loading && streams.length === 0 ? (
              <SkeletonTable tab={tab} />
            ) : streams.length === 0 ? (
              <div className="notice">
                No {tab === "employer" ? "employer" : "employee"} streams found.
              </div>
            ) : (
              <StreamTable
                tab={tab}
                streams={streams}
                busyId={busyId}
                onWithdraw={doWithdraw}
                onTopUp={(s) => setModal({ type: "topup", stream: s })}
                onPause={doPause}
                onResume={doResume}
                onCancel={(s) => setModal({ type: "cancel", stream: s })}
                onUpdateRate={(s) => setModal({ type: "rate", stream: s })}
              />
            )}
          </>
        )}
      </main>
    </>
  );
}
