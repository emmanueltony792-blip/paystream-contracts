// SPDX-License-Identifier: Apache-2.0
"use client";

/**
 * Dashboard — employer/employee stream viewer.
 *
 * Implements:
 *   #632 – transaction result toasts + 60 s polling timeout
 *   #633 – live per-second claimable countdown
 *   #634 – stream detail drawer
 *   #635 – CSV export of employer streams
 */

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useLocale, useTranslations } from "next-intl";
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
  getMinDeposit,
  getPaused,
  getTokenAllowance,
  loadEmployeeStreams,
  loadEmployerStreams,
  pauseStream,
  resumeStream,
  NETWORK,
  NETWORK_PASSPHRASE,
  PollTimeoutError,
  shortAddr,
  STREAM_CONTRACT_ID,
  TxFailedError,
  withdraw,
  withdrawAll,
  type StreamRow,
  type StreamStatus,
} from "@/lib/stellar";
import { NETWORK } from "@/lib/network";
import { useToast } from "@/hooks/useToast";
import { useClaimableTicker } from "@/hooks/useClaimableTicker";
import { ToastList } from "./ToastList";
import { StreamDrawer } from "./StreamDrawer";
import { csvFilename, exportStreams, streamsToCsv, downloadBlob } from "@/lib/exportCsv";
import { formatAmount as formatAmountLocalized, formatRate } from "@/lib/format";

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------
type Tab = "employer" | "employee";

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------
const STORAGE_KEY = "paystream.session";

const FOCUSABLE_SELECTOR =
  'a[href], button:not([disabled]), textarea:not([disabled]), input:not([disabled]), select:not([disabled]), [tabindex]:not([tabindex="-1"])';

// ---------------------------------------------------------------------------
// useFocusTrap — exported so StreamDrawer can import it without a cycle
// ---------------------------------------------------------------------------
export function useFocusTrap(
  containerRef: React.RefObject<HTMLElement | null>,
  active: boolean,
) {
  useEffect(() => {
    if (!active) return;
    const container = containerRef.current;
    if (!container) return;

    const previouslyFocused = document.activeElement as HTMLElement | null;

type Tab = "employer" | "employee";

// ---------------------------------------------------------------------------
// Storage / session helpers
// ---------------------------------------------------------------------------

const STORAGE_KEY = "paystream.session";
const THEME_KEY = "paystream.theme";

// ---------------------------------------------------------------------------
// Session persistence helpers
// ---------------------------------------------------------------------------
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

function writePersistedSession(session: PersistedSession) {
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(session));
  } catch {
    /* ignore */
  }
}

function clearPersistedSession() {
  try {
    window.localStorage.removeItem(STORAGE_KEY);
  } catch {
    /* ignore */
  }
}

/**
 * Compare the wallet's network passphrase against the configured network.
 * Returns true when they match (or when no wallet passphrase is available).
 */
export function isNetworkMismatch(
  walletPassphrase: string | null | undefined,
  configuredPassphrase: string = NETWORK_PASSPHRASE,
): boolean {
  if (!walletPassphrase || !configuredPassphrase) return false;
  return walletPassphrase !== configuredPassphrase;
}

type FeeEstimate = {
  fee: string;
  reason?: string;
  loading: boolean;
};

const BASE_FEE = 100n;

function estimateFeeFromResources(resources?: {
  cpuInsns?: bigint | number | string;
  memBytes?: bigint | number | string;
} | null): bigint {
  if (!resources) return BASE_FEE;
  const cpu = BigInt(resources.cpuInsns ?? 0);
  const mem = BigInt(resources.memBytes ?? 0);
  // Scale fee with simulated resource usage; keep a sane floor.
  const scaled = BASE_FEE + cpu / 100_000n + mem / 10_000n;
  return scaled > BASE_FEE ? scaled : BASE_FEE;
}

// ---------------------------------------------------------------------------
// formatRate helper
// ---------------------------------------------------------------------------
function formatRate(ratePerSecond: bigint): string {
  return `${formatAmount(ratePerSecond)}/s`;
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
// StreamTable
// ---------------------------------------------------------------------------
function StreamTable({
  tab,
  streams,
  busyId,
  selectedId,
  liveClaimable,
  onSelect,
  onWithdraw,
}: {
  tab: Tab;
  streams: StreamRow[];
  busyId: string | null;
  selectedId: string | null;
  /** Live per-second claimable map from useClaimableTicker */
  liveClaimable: Map<string, bigint>;
  onSelect: (id: string) => void;
  onWithdraw: (id: bigint) => void;
}) {
  return (
    <div className="table-wrap">
      <table>
        <thead>
          <tr>
            <th>ID</th>
            <th>{tab === "employer" ? "Employee" : "Employer"}</th>
            <th>Status</th>
            <th>Claimable</th>
            <th>Rate</th>
            {tab === "employee" && <th />}
          </tr>
        </thead>
        <tbody>
          {streams.map((s) => {
            const displayClaimable =
              s.status_label === "Active"
                ? (liveClaimable.get(s.id.toString()) ?? s.claimable)
                : s.claimable;
            return (
              <tr
                key={s.id.toString()}
                tabIndex={0}
                onClick={() => onSelect(s.id.toString())}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") onSelect(s.id.toString());
                }}
                style={{
                  cursor: "pointer",
                  background:
                    selectedId === s.id.toString() ? "rgba(0,0,0,0.05)" : undefined,
                }}
                aria-selected={selectedId === s.id.toString()}
              >
                <td data-label="ID">{s.id.toString()}</td>
                <td data-label={tab === "employer" ? "Employee" : "Employer"}>
                  <code>{shortAddr(tab === "employer" ? s.employee : s.employer)}</code>
                </td>
                <td data-label="Status">
                  <span className={`pill ${s.status_label}`}>{s.status_label}</span>
                </td>
                <td data-label="Claimable">{formatAmount(displayClaimable)}</td>
                <td data-label="Rate">
                  {s.status_label === "Active" ? formatRate(s.rate_per_second) : "—"}
                </td>
                {tab === "employee" && (
                  <td data-label="Actions" style={{ textAlign: "right" }}>
                    <button
                      onClick={(e) => {
                        e.stopPropagation();
                        onWithdraw(s.id);
                      }}
                      disabled={
                        s.status_label !== "Active" ||
                        displayClaimable <= 0n ||
                        busyId !== null
                      }
                    >
                      {busyId === s.id.toString() ? "…" : "Withdraw"}
                    </button>
                  </td>
                )}
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Dashboard (default export)
// ---------------------------------------------------------------------------
export default function Dashboard() {
  const [address, setAddress] = useState("");
  const [tab, setTab] = useState<Tab>("employer");
  const [employerStreams, setEmployerStreams] = useState<StreamRow[]>([]);
  const [employeeStreams, setEmployeeStreams] = useState<StreamRow[]>([]);
  const [loading, setLoading] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [error, setError] = useState("");
  const [minDeposit, setMinDeposit] = useState<bigint | null>(null);
  const [paused, setPaused] = useState<boolean | null>(null);
  const [deposit, setDeposit] = useState("");
  const [creating, setCreating] = useState(false);
  /** Stream id string selected for the detail drawer (#634). */
  const [drawerStreamId, setDrawerStreamId] = useState<string | null>(null);
  /** Warning message shown when CSV export may be incomplete (#635). */
  const [exportWarning, setExportWarning] = useState<string | null>(null);

  // Toast system (#632)
  const { toasts, pushSuccess, pushError, pushPending, resolvePending, dismiss, explorerHref } =
    useToast();

  // Live claimable ticker — runs for whatever streams are currently shown (#633)
  const allStreams = [...employerStreams, ...employeeStreams];
  const liveClaimable = useClaimableTicker(allStreams);

  const [networkMismatch, setNetworkMismatch] = useState(false);
  const [walletPassphrase, setWalletPassphrase] = useState<string | null>(null);
  const [feeEstimate, setFeeEstimate] = useState<FeeEstimate>({
    fee: BASE_FEE.toString(),
    loading: false,
  });
  const [feeBump, setFeeBump] = useState(false);
  const [selectedStreamId, setSelectedStreamId] = useState<string | null>(null);
  const [history, setHistory] = useState<HistoryEvent[]>([]);
  const [historyLoading, setHistoryLoading] = useState(false);
  const [historyError, setHistoryError] = useState("");

  const createDialogRef = useRef<HTMLDivElement | null>(null);
  const [createDialogOpen, setCreateDialogOpen] = useState(false);
  useFocusTrap(createDialogRef, createDialogOpen);

  // Restore persisted session
  useEffect(() => {
    const session = readPersistedSession();
    if (session) {
      setAddress(session.address);
      setTab(session.tab);
      void refresh(session.address);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const refresh = useCallback(async (addr: string) => {
    setLoading(true);
    setError("");
    try {
      const [emp, epi] = await Promise.all([
        loadEmployerStreams(addr),
        loadEmployeeStreams(addr),
      ]);
      setEmployerStreams(emp);
      setEmployeeStreams(epi);
    } catch (e) {
      setError(String((e as Error).message ?? e));
    } finally {
      setLoading(false);
    }
  }, []);

  const checkNetwork = useCallback(async (): Promise<boolean> => {
    try {
      const passphrase =
        typeof (window as unknown as { freighterApi?: { getNetwork?: () => Promise<{ networkPassphrase?: string }> } })
          .freighterApi?.getNetwork === "function"
          ? (await (
              window as unknown as { freighterApi: { getNetwork: () => Promise<{ networkPassphrase?: string }> } }
            ).freighterApi.getNetwork()).networkPassphrase ?? null
          : null;
      setWalletPassphrase(passphrase);
      const mismatch = isNetworkMismatch(passphrase, NETWORK_PASSPHRASE);
      setNetworkMismatch(mismatch);
      return mismatch;
    } catch {
      // If we cannot read the wallet network, do not block the user.
      setNetworkMismatch(false);
      return false;
    }
  }, []);

  const connect = async () => {
    try {
      const addr = await ensureConnected();
      setAddress(addr);
      writePersistedSession({ address: addr, tab });
      await checkNetwork();
      await refresh(addr);
    } catch (e) {
      setError(String((e as Error).message ?? e));
    }
  };

  useEffect(() => {
    if (!STREAM_CONTRACT_ID) {
      setError(
        "NEXT_PUBLIC_STREAM_CONTRACT_ID is not set — copy .env.example to .env.local.",
      );
      return;
    }
    let cancelled = false;
    (async () => {
      try {
        const [min, isPaused] = await Promise.all([
          getMinDeposit(address || "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF"),
          getPaused(address || "GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF"),
        ]);
        if (!cancelled) {
          setMinDeposit(min);
          setPaused(isPaused);
        }
      } catch (e) {
        if (!cancelled) setError(String((e as Error).message ?? e));
      }
    })();
    return () => {
      cancelled = true;
    };
  // eslint-disable-next-line react-hooks/exhaustive-deps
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

  const createDisabled = creating || paused === true || paused === null;

  // ---------------------------------------------------------------------------
  // Transaction helpers (#632 – toast on success/failure, bounded polling)
  // ---------------------------------------------------------------------------

  /** Handle a PollTimeoutError or TxFailedError with the right toast. */
  function handleTxError(toastId: string, e: unknown) {
    if (e instanceof PollTimeoutError) {
      resolvePending(
        toastId,
        "error",
        `Transaction still pending after 60 s — check the explorer.`,
        e.txHash,
      );
    } else if (e instanceof TxFailedError) {
      resolvePending(toastId, "error", `Transaction failed`, e.txHash);
    } else {
      resolvePending(toastId, "error", String((e as Error).message ?? e));
    }
  }

  const invokeBlocked = networkMismatch;

  const doWithdraw = async (streamId: bigint) => {
    if (await checkNetwork()) return;
    setBusyId(streamId.toString());
    setError("");
    const toastId = pushPending(`Withdrawing stream ${streamId}…`);
    try {
      await withdraw(address, streamId);
      resolvePending(toastId, "success", `Withdrawal complete — stream ${streamId}`);
      await refresh(address);
    } catch (e) {
      handleTxError(toastId, e);
      setError(String((e as Error).message ?? e));
    } finally {
      setBusyId(null);
    }
  };

  const doWithdrawAll = async () => {
    setBusyId("all");
    setError("");
    const toastId = pushPending("Withdrawing all eligible streams…");
    try {
      await withdrawAll(address);
      resolvePending(toastId, "success", "Withdraw all complete");
      await refresh(address);
    } catch (e) {
      handleTxError(toastId, e);
      setError(String((e as Error).message ?? e));
    } finally {
      setBusyId(null);
    }
  };

  const doCreate = async () => {
    if (depositAmount === null) return;
    if (await checkNetwork()) return;
    setCreating(true);
    setError("");
    try {
      const [min, isPaused] = await Promise.all([
        getMinDeposit(address),
        getPaused(address),
      ]);
      setMinDeposit(min);
      setPaused(isPaused);
      if (isPaused) {
        setError("Contract is paused — new streams cannot be created right now.");
        return;
      }
      if (depositAmount < min) {
        setError(`Deposit is below the minimum of ${formatAmount(min)}.`);
        return;
      }
      await refresh(address);
    } catch (e) {
      setError(String((e as Error).message ?? e));
    } finally {
      setCreating(false);
    }
  };

  // ---------------------------------------------------------------------------
  // CSV export (#635)
  // ---------------------------------------------------------------------------
  const doExportCsv = () => {
    setExportWarning(null);
    const warning = exportStreams(employerStreams, address);
    if (warning) setExportWarning(warning);
  };

  const doWithdrawAll = async () => {
    if (await checkNetwork()) return;
    setBusyId("all");
    setError("");
    try {
      await withdrawAll(address);
      await refresh(address);
    } catch (e) {
      setError(String((e as Error).message ?? e));
    } finally {
      setBusyId(null);
  };

  // ---------------------------------------------------------------------------
  // Drawer stream lookup (#634)
  // ---------------------------------------------------------------------------
  const drawerStream =
    drawerStreamId !== null
      ? (allStreams.find((s) => s.id.toString() === drawerStreamId) ?? null)
      : null;

  const streams = tab === "employer" ? employerStreams : employeeStreams;
  const totalClaimable = streams
    .filter((s) => s.status_label === "Active")
    .reduce((sum, s) => sum + (liveClaimable.get(s.id.toString()) ?? s.claimable), 0n);

  const selectedStream =
    streams.find((s) => s.id.toString() === selectedStreamId) ?? null;

  const lowBalanceStreams = employerStreams.filter(
    (s) => s.status_label === "Active" && s.remaining < s.low_balance_threshold,
  );

  const estimatedFeeDisplay = useMemo(() => {
    const base = BigInt(feeEstimate.fee || BASE_FEE.toString());
    const bumped = feeBump ? base * 2n : base;
    return formatAmount(bumped);
  }, [feeEstimate.fee, feeBump]);

  const loadHistory = useCallback(async (streamId: string) => {
    setHistoryLoading(true);
    setHistoryError("");
    try {
      // History loading is provided by the parent/indexer integration.
      setHistory([]);
    } catch (e) {
      setHistoryError(String((e as Error).message ?? e));
    } finally {
      setHistoryLoading(false);
    }
  }, []);

  useEffect(() => {
    if (selectedStreamId) {
      void loadHistory(selectedStreamId);
    }
  }, [selectedStreamId, loadHistory]);

  return (
    <>
      {/* Toast overlay (#632) */}
      <ToastList toasts={toasts} onDismiss={dismiss} explorerHref={explorerHref} />

      {/* Stream detail drawer (#634) */}
      <StreamDrawer
        stream={drawerStream}
        busyId={busyId}
        onClose={() => setDrawerStreamId(null)}
        onWithdraw={(id) => {
          setDrawerStreamId(null);
          void doWithdraw(id);
        }}
      />

      <main id="main-content">
        <a href="#main-content" className="skip-link">
          Skip to content
        </a>
        <header>
          <div>
            <h1>PayStream Dashboard</h1>
            <div className="muted">
              Contract{" "}
              <code>
                {STREAM_CONTRACT_ID ? shortAddr(STREAM_CONTRACT_ID) : "(unset)"}
              </code>{" "}
              · {NETWORK}
            </div>
          </div>
          <div style={{ display: "flex", gap: 8 }}>
            {address && (
              <button
                className="secondary"
                onClick={() => refresh(address)}
                disabled={loading}
                aria-label={t("refresh")}
              >
                {loading ? t("refreshing") : t("refresh")}
              </button>
            )}
            <button
              onClick={connect}
              disabled={loading}
              aria-label={address ? shortAddr(address) : t("connect")}
            >
              {address ? shortAddr(address) : t("connect")}
            </button>
          </div>
        </header>

        {networkMismatch && (
          <div className="notice" role="alert" aria-live="polite">
            Wallet network does not match the configured network ({NETWORK}). Submissions are
            disabled. Switch your wallet to the configured network to continue.
          </div>
        )}

        {error && (
          <div className="error" role="alert">
            {error}
          </div>
        )}

        {paused === true && (
          <div className="notice" role="status">
            The contract is currently paused — new streams cannot be created.
          </div>
        )}

        {STREAM_CONTRACT_ID && (
          <div className="card" style={{ marginBottom: 16 }}>
            <div className="label">Create stream</div>
            <div style={{ display: "flex", gap: 8, alignItems: "center", marginTop: 8 }}>
              <input
                type="text"
                inputMode="numeric"
                placeholder="Deposit amount"
                aria-label="Deposit amount"
                value={deposit}
                onChange={(e) => setDeposit(e.target.value)}
                disabled={creating}
              />
              <button
                onClick={doCreate}
                disabled={createDisabled || depositTooLow || invokeBlocked}
                aria-label="Create stream"
              >
                {creating ? "Creating…" : "Create stream"}
              </button>
              <span className="muted" aria-live="polite">
                Est. fee: {estimatedFeeDisplay}
              </span>
            </div>
            {minDeposit !== null && (
              <div className="muted" style={{ marginTop: 8 }}>
                Minimum deposit: {formatAmount(minDeposit)}
              </div>
            )}
            {depositTooLow && deposit.trim() !== "" && (
              <div className="muted" style={{ marginTop: 4 }}>
                Deposit must be at least {minDeposit !== null ? formatAmount(minDeposit) : "the minimum"}.
              </div>
            )}
            {feeEstimate.reason && (
              <div className="muted" role="status" style={{ marginTop: 4 }}>
                Fee simulation failed: {feeEstimate.reason}
              </div>
            )}
            <label style={{ display: "flex", gap: 8, alignItems: "center", marginTop: 8 }}>
              <input
                type="checkbox"
                checked={feeBump}
                onChange={(e) => setFeeBump(e.target.checked)}
                aria-label="Enable fee bump for congestion"
              />
              <span className="muted">Fee bump for congestion</span>
            </label>
          </div>
        )}

        {!address ? (
          <div className="notice">{t("connectNotice")}</div>
        ) : (
          <>
            <div className="tabs" role="tablist" aria-label="Stream views">
              <button
                role="tab"
                aria-selected={tab === "employer"}
                className={tab === "employer" ? "active" : ""}
                onClick={() => setTab("employer")}
              >
                {t("tabs.employer", { count: employerStreams.length })}
              </button>
              <button
                role="tab"
                aria-selected={tab === "employee"}
                className={tab === "employee" ? "active" : ""}
                onClick={() => setTab("employee")}
              >
                {t("tabs.employee", { count: employeeStreams.length })}
              </button>
            </div>

            {tab === "employer" ? (
              <div className="cards">
                <Stat label={t("stats.streams")} value={String(employerStreams.length)} />
                <Stat
                  label={t("stats.burnRate")}
                  value={formatRate(burnRate(employerStreams), locale)}
                />
                <Stat label={t("stats.totalClaimable")} value={formatAmount(totalClaimable, locale)} />
                <Stat
                  label={t("stats.totalRemaining")}
                  value={formatAmount(
                    employerStreams.reduce((s, x) => s + x.remaining, 0n),
                    locale,
                  )}
                />
              </div>
            ) : (
              <div className="cards">
                <Stat label={t("stats.streams")} value={String(employeeStreams.length)} />
                <Stat label={t("stats.claimableNow")} value={formatAmount(totalClaimable, locale)} />
              </div>
            )}

            {tab === "employee" && totalClaimable > 0n && (
              <p>
                <button
                  onClick={doWithdrawAll}
                  disabled={busyId !== null || invokeBlocked}
                  aria-label={t("withdrawAll")}
                >
                  {busyId === "all" ? t("withdrawing") : t("withdrawAll")}
                </button>
                <span className="muted" aria-live="polite" style={{ marginLeft: 8 }}>
                  Est. fee: {estimatedFeeDisplay}
                </span>
              </p>
            )}

        {error && <div className="error">{error}</div>}
        {exportWarning && (
          <div className="notice" style={{ marginBottom: 16 }}>
            {exportWarning}
          </div>
        )}

        {paused === true && (
          <div className="notice">
            The contract is currently paused — new streams cannot be created.
          </div>
        )}

        {lowBalanceStreams.length > 0 && (
          <div className="low-balance-banner">
            <div className="banner-body">
              Low balance on {lowBalanceStreams.length} stream
              {lowBalanceStreams.length !== 1 ? "s" : ""}:
              <ul>
                {lowBalanceStreams.map((s) => (
                  <li key={s.id.toString()}>
                    Stream {s.id.toString()} — {formatAmount(s.remaining)} remaining
                  </li>
                ))}
              </ul>
            </div>
          </div>
        )}

        {STREAM_CONTRACT_ID && (
          <div className="card" style={{ marginBottom: 16 }}>
            <div className="label">Create stream</div>
            <div
              style={{ display: "flex", gap: 8, alignItems: "center", marginTop: 8 }}
            >
              <input
                type="text"
                inputMode="numeric"
                placeholder="Deposit amount"
                value={deposit}
                onChange={(e) => setDeposit(e.target.value)}
                disabled={creating}
              />
              <button onClick={doCreate} disabled={createDisabled || depositTooLow}>
                {creating ? "Creating…" : "Create stream"}
              </button>
            </div>
            {minDeposit !== null && (
              <div className="muted" style={{ marginTop: 8 }}>
                Minimum deposit: {formatAmount(minDeposit)}
              </div>
            )}
            {depositTooLow && deposit.trim() !== "" && (
              <div className="muted" style={{ marginTop: 4 }}>
                Deposit must be at least{" "}
                {minDeposit !== null ? formatAmount(minDeposit) : "the minimum"}.
              </div>
            )}
          </div>
        )}

        {!address ? (
          <div className="notice">Connect your wallet to view streams.</div>
        ) : (
          <>
            <div className="tabs">
              <button
                className={tab === "employer" ? "active" : ""}
                onClick={() => {
                  setTab("employer");
                  writePersistedSession({ address, tab: "employer" });
                }}
              >
                Employer ({employerStreams.length})
              </button>
              <button
                className={tab === "employee" ? "active" : ""}
                onClick={() => {
                  setTab("employee");
                  writePersistedSession({ address, tab: "employee" });
                }}
              >
                Employee ({employeeStreams.length})
              </button>
            </div>

            {tab === "employer" ? (
              <div className="cards">
                <Stat label="Streams" value={String(employerStreams.length)} />
                <Stat
                  label="Burn rate"
                  value={formatRate(burnRate(employerStreams))}
                />
                <Stat label="Total claimable" value={formatAmount(totalClaimable)} />
                <Stat
                  label="Total remaining"
                  value={formatAmount(
                    employerStreams.reduce((s, x) => s + x.remaining, 0n),
                  )}
                />
              </div>
            ) : (
              <div className="cards">
                <Stat label="Streams" value={String(employeeStreams.length)} />
                <Stat label="Claimable now" value={formatAmount(totalClaimable)} />
              </div>
            )}

            {/* Employer actions bar: CSV export (#635) */}
            {tab === "employer" && employerStreams.length > 0 && (
              <div style={{ display: "flex", justifyContent: "flex-end", marginBottom: 12 }}>
                <button className="secondary" onClick={doExportCsv}>
                  Export CSV
                </button>
              </div>
            )}

            {tab === "employee" && totalClaimable > 0n && (
              <p>
                <button onClick={doWithdrawAll} disabled={busyId !== null}>
                  {busyId === "all" ? "Withdrawing…" : "Withdraw all"}
                </button>
              </p>
            )}

            {streams.length === 0 ? (
              <div className="notice">
                No {tab === "employer" ? "employer" : "employee"} streams found.
              </div>
            ) : (
              <StreamTable
                tab={tab}
                streams={streams}
                busyId={busyId}
                selectedId={drawerStreamId}
                liveClaimable={liveClaimable}
                onSelect={(id) => setDrawerStreamId(id)}
                onWithdraw={doWithdraw}
                invokeBlocked={invokeBlocked}
                estimatedFee={estimatedFeeDisplay}
              />
              {selectedStream && (
                <SplitBeneficiaries
                  stream={selectedStream}
                  busyId={busyId}
                  onWithdraw={doWithdraw}
                />
              )}
              <TransactionHistory
                streamId={selectedStreamId}
                events={history}
                loading={historyLoading}
                error={historyError}
                onRetry={() => selectedStreamId && loadHistory(selectedStreamId)}
              />
            </>
          )}
        </>
      )}
    </main>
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

/**
 * Employee earnings history view: per-stream and aggregated withdrawal
 * history sourced from the indexer, with date filtering, CSV/JSON export and
 * an explicit empty state.
 */
function EarningsHistory({
  streams,
  events,
  loading,
  error,
  onRetry,
}: {
  streams: StreamRow[];
  events: HistoryEvent[];
  loading: boolean;
  error: string;
  onRetry: () => void;
}) {
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const [streamFilter, setStreamFilter] = useState<string>("all");

  const fromMs = from ? new Date(`${from}T00:00:00Z`).getTime() : null;
  const toMs = to ? new Date(`${to}T23:59:59Z`).getTime() : null;

  const filtered = events.filter((ev) => {
    const ts = Number(ev.timestamp) * 1000;
    if (fromMs !== null && ts < fromMs) return false;
    if (toMs !== null && ts > toMs) return false;
    if (streamFilter !== "all" && String(ev.stream_id) !== streamFilter) return false;
    return true;
  });

  const perStream = new Map<string, bigint>();
  let total = 0n;
  for (const ev of filtered) {
    const key = String(ev.stream_id);
    perStream.set(key, (perStream.get(key) ?? 0n) + ev.amount);
    total += ev.amount;
  }

  const exportCsv = () =>
    downloadFile("earnings-history.csv", eventsToCsv(filtered), "text/csv");
  const exportJson = () =>
    downloadFile(
      "earnings-history.json",
      JSON.stringify(filtered, null, 2),
      "application/json",
    );

  return (
    <section style={{ marginTop: 24 }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
        <h2 style={{ fontSize: 16 }}>Earnings history</h2>
        <div style={{ display: "flex", gap: 8 }}>
          <button className="secondary" onClick={exportCsv} disabled={filtered.length === 0}>
            Export CSV
          </button>
          <button className="secondary" onClick={exportJson} disabled={filtered.length === 0}>
            Export JSON
          </button>
        </div>
      </div>

      <div style={{ display: "flex", gap: 8, alignItems: "center", marginTop: 8 }}>
        <label>
          From{" "}
          <input type="date" value={from} onChange={(e) => setFrom(e.target.value)} />
        </label>
        <label>
          To <input type="date" value={to} onChange={(e) => setTo(e.target.value)} />
        </label>
        <label>
          Stream{" "}
          <select value={streamFilter} onChange={(e) => setStreamFilter(e.target.value)}>
            <option value="all">All streams</option>
            {streams.map((s) => (
              <option key={s.id.toString()} value={s.id.toString()}>
                #{s.id.toString()}
              </option>
            ))}
          </select>
        </label>
      </div>

      {loading ? (
        <div className="notice">Loading earnings history…</div>
      ) : error ? (
        <div className="notice">
          Earnings history is unavailable right now ({error}).{" "}
          <button className="secondary" onClick={onRetry}>
            Retry
          </button>
        </div>
      ) : filtered.length === 0 ? (
        <div className="notice">
          No withdrawals found for the selected period — earnings will appear here after your
          first withdrawal.
        </div>
      ) : (
        <>
          <div className="cards" style={{ marginTop: 12 }}>
            <Stat label="Total withdrawn" value={formatAmount(total)} />
            <Stat label="Withdrawals" value={String(filtered.length)} />
          </div>
          <table style={{ marginTop: 12 }}>
            <thead>
              <tr>
                <th>Stream</th>
                <th>Amount</th>
                <th>Date</th>
              </tr>
            </thead>
            <tbody>
              {Array.from(perStream.entries()).map(([id, amount]) => (
                <tr key={id}>
                  <td>#{id}</td>
                  <td>{formatAmount(amount)}</td>
                  <td>—</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
    </section>
  );
}

function TransactionHistory({
  streamId,
  events,
  loading,
  error,
  onRetry,
}: {
  streamId: string | null;
  events: HistoryEvent[];
  loading: boolean;
  error: string;
  onRetry: () => void;
}) {
  if (!streamId) {
    return (
      <div className="notice">Select a stream to view its transaction history.</div>
    );
  }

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

const BPS_DENOMINATOR = 10_000n;

function formatBps(bps: number | bigint): string {
  const value = typeof bps === "bigint" ? bps : BigInt(Math.trunc(bps));
  const whole = value / 100n;
  const frac = (value % 100n).toString().padStart(2, "0");
  return `${whole}.${frac}%`;
}

function SplitBeneficiaries({
  stream,
  busyId,
  onWithdraw,
}: {
  stream: StreamRow;
  busyId: string | null;
  onWithdraw: (id: bigint) => void;
}) {
  const t = useTranslations("Dashboard");
  const locale = useLocale();
  const beneficiaries = stream.beneficiaries ?? [];
  if (beneficiaries.length === 0) return null;

  const totalBps = beneficiaries.reduce(
    (sum, b) => sum + BigInt(Math.trunc(b.bps)),
    0n,
  );
  const isSplit = beneficiaries.length > 1 || totalBps < BPS_DENOMINATOR;

  if (!isSplit) return null;

  return (
    <section style={{ marginTop: 24 }}>
      <h2 style={{ fontSize: 16 }}>
        Beneficiaries · stream {stream.id.toString()}
      </h2>
      <table>
        <thead>
          <tr>
            <th>Beneficiary</th>
            <th>Share</th>
            <th>Claimable split</th>
          </tr>
        </thead>
        <tbody>
          {beneficiaries.map((b) => {
            const bps = BigInt(Math.trunc(b.bps));
            const share = (stream.claimable * bps) / BPS_DENOMINATOR;
            return (
              <tr key={b.address}>
                <td>
                  <code>{shortAddr(b.address)}</code>
                </td>
                <td>{formatBps(bps)}</td>
                <td>{formatAmount(share, locale)}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
      <p>
        <button
          onClick={() => onWithdraw(stream.id)}
          disabled={
            stream.status_label !== "Active" ||
            stream.claimable <= 0n ||
            busyId !== null
          }
        >
          {busyId === stream.id.toString() ? t("table.busy") : t("table.withdraw")}
        </button>
      </p>
    </section>
  );
}

function StreamTable({
  tab,
  streams,
  busyId,
  selectedId,
  onSelect,
  onWithdraw,
  invokeBlocked,
  estimatedFee,
  onTopUp,
  onPause,
  onResume,
  onCancel,
  onUpdateRate,
}: {
  tab: Tab;
  streams: StreamRow[];
  busyId: string | null;
  selectedId: string | null;
  onSelect: (id: string) => void;
  onWithdraw: (id: bigint) => void;
  invokeBlocked: boolean;
  estimatedFee: string;
  onTopUp?: (stream: StreamRow) => void;
  onPause?: (stream: StreamRow) => void;
  onResume?: (stream: StreamRow) => void;
  onCancel?: (stream: StreamRow) => void;
  onUpdateRate?: (stream: StreamRow) => void;
}) {
  const t = useTranslations("Dashboard");
  const locale = useLocale();
  return (
    <div role="region" aria-label={`${tab} streams`}>
      <table aria-label={`${tab} streams`}>
        <thead>
          <tr>
            <th scope="col">{t("table.id")}</th>
            <th scope="col">{tab === "employer" ? t("table.employee") : t("table.employer")}</th>
            <th scope="col">{t("table.status")}</th>
            <th scope="col">{t("table.claimable")}</th>
            <th scope="col">{t("table.burnRate")}</th>
            {/* PROD-59: show pause reason column in the employee tab */}
            {tab === "employee" && <th scope="col">Pause reason</th>}
            {tab === "employee" && <th scope="col">Actions</th>}
            {tab === "employer" && <th scope="col">Actions</th>}
          </tr>
        </thead>
        <tbody>
          {streams.map((s) => (
            <tr
              key={s.id.toString()}
              onClick={() => onSelect(s.id.toString())}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  onSelect(s.id.toString());
                }
              }}
              tabIndex={0}
              aria-selected={selectedId === s.id.toString()}
              style={{
                cursor: "pointer",
                background: selectedId === s.id.toString() ? "rgba(0,0,0,0.05)" : undefined,
              }}
            >
              <td>{s.id.toString()}</td>
              <td>
                <code>{shortAddr(tab === "employer" ? s.employee : s.employer)}</code>
              </td>
              <td>
                <span
                  className={`pill ${s.status_label}`}
                  role="status"
                  aria-label={`Status: ${
                    t.has(`status.${s.status_label}`)
                      ? t(`status.${s.status_label}`)
                      : s.status_label
                  }`}
                >
                  {t.has(`status.${s.status_label}`)
                    ? t(`status.${s.status_label}`)
                    : s.status_label}
                </span>
              </td>
              <td>{formatAmount(s.claimable, locale)}</td>
              <td>
                {s.status_label === "Active"
                  ? formatRate(s.rate_per_second, locale)
                  : t("table.dash")}
              </td>
              {/* PROD-59: pause reason cell, visible in employee tab only */}
              {tab === "employee" && (
                <td data-label="Pause reason">
                  {s.status_label === "Paused" && s.pause_reason
                    ? s.pause_reason
                    : "—"}
                </td>
              )}
              {tab === "employee" && (
                <td style={{ textAlign: "right" }}>
                  <button
                    onClick={() => onWithdraw(s.id)}
                    disabled={
                      s.status_label !== "Active" ||
                      s.claimable <= 0n ||
                      busyId !== null ||
                      invokeBlocked
                    }
                    aria-label={`Withdraw from stream ${s.id.toString()}`}
                  >
                    {busyId === s.id.toString() ? t("table.busy") : t("table.withdraw")}
                  </button>
                  <span className="muted" aria-live="polite" style={{ marginLeft: 8 }}>
                    Est. fee: {estimatedFee}
                  </span>
                </td>
              )}
              {tab === "employer" && (
                <td style={{ textAlign: "right" }}>
                  <button
                    className="secondary action-btn"
                    onClick={() => onTopUp?.(s)}
                    disabled={busyId !== null || invokeBlocked}
                  >
                    Top up
                  </button>
                  {s.status_label === "Active" ? (
                    <button
                      className="secondary action-btn"
                      onClick={() => onPause?.(s)}
                      disabled={busyId !== null || invokeBlocked}
                    >
                      Pause
                    </button>
                  ) : s.status_label === "Paused" ? (
                    <button
                      className="secondary action-btn"
                      onClick={() => onResume?.(s)}
                      disabled={busyId !== null || invokeBlocked}
                    >
                      Resume
                    </button>
                  ) : null}
                  <button
                    className="secondary action-btn"
                    onClick={() => onUpdateRate?.(s)}
                    disabled={busyId !== null || invokeBlocked}
                  >
                    Update rate
                  </button>
                  <button
                    className="secondary action-btn danger"
                    onClick={() => onCancel?.(s)}
                    disabled={busyId !== null || invokeBlocked}
                  >
                    Cancel
                  </button>
                </td>
              )}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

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

  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [invokeBlocked, setInvokeBlocked] = useState(false);
  const [estimatedFee, setEstimatedFee] = useState("—");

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
              <>
                <StreamTable
                  tab={tab}
                  streams={streams}
                  busyId={busyId}
                  selectedId={selectedId}
                  onSelect={setSelectedId}
                  onWithdraw={doWithdraw}
                  invokeBlocked={invokeBlocked}
                  estimatedFee={estimatedFee}
                  onTopUp={(s) => setModal({ type: "topup", stream: s })}
                  onPause={doPause}
                  onResume={doResume}
                  onCancel={(s) => setModal({ type: "cancel", stream: s })}
                  onUpdateRate={(s) => setModal({ type: "rate", stream: s })}
                />
                {selectedId &&
                  streams
                    .filter((s) => s.id.toString() === selectedId)
                    .map((s) => (
                      <SplitBeneficiaries
                        key={s.id.toString()}
                        stream={s}
                        busyId={busyId}
                        onWithdraw={doWithdraw}
                      />
                    ))}
              </>
            )}
          </>
        )}
      </main>
    </>
  );
}