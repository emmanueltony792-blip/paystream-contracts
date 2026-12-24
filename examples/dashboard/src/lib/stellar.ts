// Shared helpers for talking to the PayStream stream contract from the browser
// with @stellar/stellar-sdk and signing through the Freighter wallet.
"use client";

import {
  Contract,
  TransactionBuilder,
  nativeToScVal,
  rpc,
  scValToNative,
  xdr,
  Address,
} from "@stellar/stellar-sdk";
import {
  getAddress,
  getNetwork,
  isConnected,
  requestAccess,
  signTransaction,
} from "@stellar/freighter-api";
import {
  NETWORK_PASSPHRASE,
  RPC_URL,
  STREAM_CONTRACT_ID,
} from "./network";

export { NETWORK_PASSPHRASE, STREAM_CONTRACT_ID };

const CONTRACT_ID_ENV = "NEXT_PUBLIC_STREAM_CONTRACT_ID";

// StrKey contract addresses are base32 (RFC 4648, no padding) and start with
// "C"; the version byte + 32-byte payload + CRC16 checksum encode to 56 chars.
const CONTRACT_ID_RE = /^C[A-Z2-7]{55}$/;

/**
 * Validate a Stellar contract address (StrKey "C..." form).
 *
 * Throws a clear error naming NEXT_PUBLIC_STREAM_CONTRACT_ID when the value is
 * missing or malformed, so misconfiguration fails fast at startup/build time
 * instead of surfacing as an opaque runtime error.
 */
export function validateContractId(id: string | undefined): string {
  const value = (id ?? "").trim();
  if (!value) {
    throw new Error(
      `Missing required environment variable ${CONTRACT_ID_ENV}: set it to the deployed PayStream contract address (a Stellar contract ID starting with "C").`,
    );
  }
  if (!CONTRACT_ID_RE.test(value)) {
    throw new Error(
      `Invalid ${CONTRACT_ID_ENV} "${value}": expected a Stellar contract address (56 characters, starting with "C", base32).`,
    );
  }
  return value;
}

/**
 * Startup check: ensure the contract ID is configured and well-formed.
 * Call this once when the app boots so a bad env var fails loudly.
 */
export function assertContractIdConfigured(): string {
  return validateContractId(process.env.NEXT_PUBLIC_STREAM_CONTRACT_ID);
}

// Derived via the validator so an invalid value fails fast. The env var is
// inlined at build time by Next.js; during static prerender it may be unset,
// in which case we fall back to "" and defer the error to `assertContractIdConfigured`.
export const VALIDATED_CONTRACT_ID = process.env.NEXT_PUBLIC_STREAM_CONTRACT_ID
  ? validateContractId(process.env.NEXT_PUBLIC_STREAM_CONTRACT_ID)
  : "";

export const server = new rpc.Server(RPC_URL);
// Built lazily: `new Contract("")` throws, and this module is also evaluated
// during static prerender where the env var may be unset.
let _stream: Contract | null = null;
const stream = () => (_stream ??= new Contract(assertContractIdConfigured()));

// Argument helpers (mirrors docs/client-guide.md)
const addr = (a: string) => new Address(a).toScVal();
const u64 = (n: bigint) => nativeToScVal(n, { type: "u64" });
const i128 = (n: bigint) => nativeToScVal(n, { type: "i128" });
const scVec = (values: xdr.ScVal[]) => xdr.ScVal.scvVec(values);
const scOption = (val: xdr.ScVal | null) =>
  val === null
    ? xdr.ScVal.scvVoid()
    : xdr.ScVal.scvVec([val]);

/** Lifecycle state of a stream, as decoded from the contract's StreamStatus enum. */
export type StreamStatus = "Active" | "Paused" | "Cancelled" | "Exhausted";

/** Stream kind, as decoded from the contract's StreamType enum. */
export type StreamType = "Payroll" | "LinearVest";

/** A linear vest schedule as returned by get_linear_vest_schedule. */
export interface LinearVestSchedule {
  /** Unix seconds when vesting begins. */
  start_time: bigint;
  /** Unix seconds when the full amount has vested. */
  end_time: bigint;
  /** Unix seconds of the cliff; nothing is claimable before it. */
  cliff_time: bigint;
  /** Total amount that vests over the schedule (base units). */
  total_amount: bigint;
}

/** A stream as returned by get_stream / get_streams_batch (token amounts in base units). */
export interface Stream {
  id: bigint;
  employer: string;
  employee: string;
  token: string;
  deposit: bigint;
  withdrawn: bigint;
  rate_per_second: bigint;
  start_time: bigint;
  stop_time: bigint;
  last_withdraw_time: bigint;
  status: string;
  pending_accrual: bigint;
  locked: boolean;
  low_balance_threshold: bigint;
  /** Present for LinearVest streams; absent/undefined for Payroll streams. */
  stream_type?: string;
  /**
   * Employer-supplied reason for pausing the stream (PROD-59).
   * Present only when the stream is Paused and a reason was provided.
   * null/undefined when the stream has not been paused with a reason.
   */
  pause_reason?: string | null;
}

/** One beneficiary of a split stream, with their basis-point share (of 10_000). */
export interface SplitBeneficiary {
  address: string;
  basis_points: number;
}

/** A stream enriched with client-side values for the dashboard tables. */
export interface StreamRow extends Stream {
  status_label: StreamStatus;
  type_label: StreamType;
  claimable: bigint;
  remaining: bigint;
  /**
   * Employer-supplied pause reason surfaced from the stream's cold data (PROD-59).
   * null/undefined when no reason was provided or stream is not paused.
   */
  pause_reason?: string | null;
  /**
   * Present only for split streams: every beneficiary with their basis-point
   * share. Undefined for regular (single-beneficiary) streams.
   */
  split_beneficiaries?: SplitBeneficiary[];
}

/** Total basis points used for split shares (100%). */
export const SPLIT_BPS_DENOMINATOR = 10_000n;

/**
 * Compute a beneficiary's share of a claimable amount using the same integer
 * math as the on-chain split logic: floor(claimable * basis_points / 10_000).
 */
export function beneficiaryClaimableShare(
  claimable: bigint,
  basisPoints: number | bigint,
): bigint {
  const bps = BigInt(basisPoints);
  if (bps <= 0n || claimable <= 0n) return 0n;
  return (claimable * bps) / SPLIT_BPS_DENOMINATOR;
}

// The ScVal for a unit enum variant decodes to its name (e.g. "Active"); fall
// back to a naive match so display never breaks on an unexpected encoding.
function normalizeStatus(raw: unknown): StreamStatus {
  const name = String(typeof raw === "object" && raw !== null ? Object.keys(raw)[0] : raw);
  const match = ["Active", "Paused", "Cancelled", "Exhausted"].find(
    (s) => s.toLowerCase() === name.toLowerCase(),
  );
  return (match as StreamStatus) || "Active";
}

// Same decoding strategy as normalizeStatus, for the StreamType enum. Streams
// created before the vest feature existed carry no type, so default to Payroll.
function normalizeType(raw: unknown): StreamType {
  if (raw === undefined || raw === null) return "Payroll";
  const name = String(typeof raw === "object" && raw !== null ? Object.keys(raw)[0] : raw);
  const match = ["Payroll", "LinearVest"].find((s) => s.toLowerCase() === name.toLowerCase());
  return (match as StreamType) || "Payroll";
}

/**
 * Thrown when polling exceeds the 60-second timeout (issue #632).
 * Callers can inspect `txHash` to show a manual check link.
 */
export class PollTimeoutError extends Error {
  constructor(
    message: string,
    public readonly txHash: string,
  ) {
    super(message);
    this.name = "PollTimeoutError";
  }
}

/** Base fee (stroops) used when a simulation yields no resource fee. */
const BASE_FEE = "100";

/** Default multiplier applied to the simulated resource fee for congestion headroom. */
export const DEFAULT_FEE_BUMP_MULTIPLIER = 1;

/** Result of estimating the fee for a contract invocation. */
export interface FeeEstimate {
  /** Total fee in stroops (base fee + simulated resource fee, scaled by the bump). */
  fee: string;
  /** Base fee in stroops. */
  baseFee: string;
  /** Simulated resource fee in stroops (0 when unavailable). */
  resourceFee: string;
  /** Multiplier applied to the resource fee for congestion headroom. */
  bumpMultiplier: number;
}

/** Thrown when the connected wallet's network does not match the configured one. */
export class NetworkMismatchError extends Error {
  constructor(
    public readonly walletPassphrase: string | null,
    public readonly expectedPassphrase: string = NETWORK_PASSPHRASE,
  ) {
    super(
      `Wallet network mismatch: Freighter is on "${walletPassphrase ?? "unknown"}" but this app is configured for "${expectedPassphrase}". Switch networks in Freighter to continue.`,
    );
    this.name = "NetworkMismatchError";
  }
}

/**
 * Thrown when the transaction lands but its status is FAILED (issue #632).
 * Callers can inspect `txHash` to link the user to the explorer.
 */
export class TxFailedError extends Error {
  constructor(
    message: string,
    public readonly txHash: string,
  ) {
    super(message);
    this.name = "TxFailedError";
  }
}

/**
 * Compare a wallet network passphrase against the configured network.
 * Returns true only when both are non-empty and identical.
 */
export function isNetworkPassphraseMatch(
  walletPassphrase: string | null | undefined,
  expectedPassphrase: string = NETWORK_PASSPHRASE,
): boolean {
  if (!walletPassphrase || !expectedPassphrase) return false;
  return walletPassphrase === expectedPassphrase;
}

/**
 * Read the wallet's active network passphrase without prompting.
 * Returns null when unavailable.
 */
export async function getWalletNetworkPassphrase(): Promise<string | null> {
  try {
    const { networkPassphrase, error } = await getNetwork();
    if (error || !networkPassphrase) return null;
    return networkPassphrase;
  } catch {
    return null;
  }
}

/**
 * Assert the wallet is on the configured network, throwing a
 * NetworkMismatchError with a clear message when it is not.
 */
export async function assertWalletNetwork(): Promise<void> {
  const passphrase = await getWalletNetworkPassphrase();
  if (!isNetworkPassphraseMatch(passphrase, NETWORK_PASSPHRASE)) {
    throw new NetworkMismatchError(passphrase, NETWORK_PASSPHRASE);
  }
}

/** Read-only contract call, simulated with the connected account as source. */
async function read(publicKey: string, method: string, ...args: xdr.ScVal[]) {
  const account = await server.getAccount(publicKey);
  const tx = new TransactionBuilder(account, {
    fee: BASE_FEE,
    networkPassphrase: NETWORK_PASSPHRASE,
  })
    .addOperation(stream().call(method, ...args))
    .setTimeout(30)
    .build();
  const sim = await server.simulateTransaction(tx);
  if (rpc.Api.isSimulationError(sim)) throw new Error(sim.error);
  return scValToNative(sim.result!.retval);
}

/**
 * Build an unsigned transaction for a contract call, simulate it, and derive
 * an estimated fee from the simulation's resource metrics. Throws a clear
 * error when simulation fails so the UI can surface the reason.
 */
async function buildAndEstimate(
  publicKey: string,
  method: string,
  args: xdr.ScVal[],
  bumpMultiplier = DEFAULT_FEE_BUMP_MULTIPLIER,
): Promise<{ tx: ReturnType<TransactionBuilder["build"]>; estimate: FeeEstimate }> {
  const account = await server.getAccount(publicKey);
  const tx = new TransactionBuilder(account, {
    fee: BASE_FEE,
    networkPassphrase: NETWORK_PASSPHRASE,
  })
    .addOperation(stream().call(method, ...args))
    .setTimeout(30)
    .build();

  const sim = await server.simulateTransaction(tx);
  if (rpc.Api.isSimulationError(sim)) {
    throw new Error(`Fee simulation failed: ${sim.error}`);
  }

  const resourceFee = BigInt(sim.minResourceFee ?? "0");
  const multiplier = Math.max(1, bumpMultiplier);
  const scaledResourceFee = resourceFee * BigInt(Math.ceil(multiplier * 100)) / 100n;
  const totalFee = BigInt(BASE_FEE) + scaledResourceFee;

  return {
    tx,
    estimate: {
      fee: totalFee.toString(),
      baseFee: BASE_FEE,
      resourceFee: resourceFee.toString(),
      bumpMultiplier: multiplier,
    },
  };
}

/**
 * Estimate the fee (in stroops) for a contract invocation without signing.
 * Useful for showing the user an estimated cost before they sign.
 */
export async function estimateInvokeFee(
  method: string,
  args: xdr.ScVal[] = [],
  bumpMultiplier = DEFAULT_FEE_BUMP_MULTIPLIER,
): Promise<FeeEstimate> {
  const { address } = await getAddress();
  const { estimate } = await buildAndEstimate(address, method, args, bumpMultiplier);
  return estimate;
}

/**
 * Sign and submit a state-changing call through Freighter. Verifies the wallet
 * network, builds the transaction, simulates it to attach the Soroban auth
 * footprint and estimate the fee, asks Freighter to sign, then submits the
 * signed envelope and waits for success.
 */
async function invoke(
  method: string,
  ...args: xdr.ScVal[]
): Promise<unknown> {
  await assertWalletNetwork();
  const { address } = await getAddress();
  const { tx, estimate } = await buildAndEstimate(address, method, args);

  const prepared = await server.prepareTransaction(tx);
  // Apply the estimated fee (with congestion headroom) to the prepared tx.
  prepared.setFee(estimate.fee);
  const { signedTxXdr } = await signTransaction(prepared.toXDR(), {
    networkPassphrase: NETWORK_PASSPHRASE,
  });
  const signed = TransactionBuilder.fromXDR(signedTxXdr, NETWORK_PASSPHRASE);

  const sent = await server.sendTransaction(signed);
  if (sent.status === "ERROR") {
    throw new Error(`Submission failed: ${JSON.stringify(sent.errorResult)}`);
  }

  // Poll with a 60-second timeout. After that we throw a PollTimeoutError so
  // callers can show a "still pending" state with the hash and a manual check
  // link, rather than spinning forever (issue #632).
  const POLL_INTERVAL_MS = 1000;
  const POLL_TIMEOUT_MS = 60_000;
  const deadline = Date.now() + POLL_TIMEOUT_MS;

  let res = await server.getTransaction(sent.hash);
  while (res.status === rpc.Api.GetTransactionStatus.NOT_FOUND) {
    if (Date.now() >= deadline) {
      const err = new PollTimeoutError(
        `Transaction is still pending after ${POLL_TIMEOUT_MS / 1000}s`,
        sent.hash,
      );
      throw err;
    }
    await new Promise((r) => setTimeout(r, POLL_INTERVAL_MS));
    res = await server.getTransaction(sent.hash);
  }
  if (res.status !== rpc.Api.GetTransactionStatus.SUCCESS) {
    throw new TxFailedError(`Transaction failed`, sent.hash);
  }
  return res.returnValue ? scValToNative(res.returnValue) : undefined;
}

/** Fetch every stream owned by `employer`, chunked 50 at a time, with claimable amounts. */
export async function loadEmployerStreams(employer: string): Promise<StreamRow[]> {
  const ids: bigint[] = ((await read(employer, "streams_by_employer", addr(employer))) as bigint[]) || [];
  return hydrate(employer, ids);
}

/** Fetch every stream paying `employee`, paginated 50 at a time, with claimable amounts. */
export async function loadEmployeeStreams(employee: string): Promise<StreamRow[]> {
  const ids: bigint[] = [];
  let startAfter = 0n;
  for (;;) {
    const page: bigint[] =
      ((await read(
        employee,
        "streams_by_employee_paginated",
        addr(employee),
        u64(startAfter),
        nativeToScVal(50, { type: "u32" }),
      )) as bigint[]) || [];
    if (page.length === 0) break;
    ids.push(...page);
    startAfter = page[page.length - 1];
  }
  return hydrate(employee, ids);
}

/**
 * Fetch the beneficiaries of a split stream (address + basis points).
 * Returns an empty array when the stream is not a split stream or the
 * contract has no split configuration for it.
 */
export async function loadSplitBeneficiaries(
  source: string,
  streamId: bigint,
): Promise<SplitBeneficiary[]> {
  let raw: unknown;
  try {
    raw = await read(source, "get_split_beneficiaries", u64(streamId));
  } catch {
    // Contract has no split beneficiary entrypoint / no split config.
    return [];
  }
  if (!Array.isArray(raw)) return [];
  return raw
    .map((entry): SplitBeneficiary | null => {
      if (Array.isArray(entry)) {
        const [address, bps] = entry as [unknown, unknown];
        if (typeof address !== "string") return null;
        return { address, basis_points: Number(bps ?? 0) };
      }
      if (entry && typeof entry === "object") {
        const obj = entry as Record<string, unknown>;
        const address = (obj.address ?? obj.beneficiary ?? obj.employee) as unknown;
        const bps = (obj.basis_points ?? obj.bps ?? obj.share) as unknown;
        if (typeof address !== "string") return null;
        return { address, basis_points: Number(bps ?? 0) };
      }
      return null;
    })
    .filter((b): b is SplitBeneficiary => b !== null);
}

// A stream is treated as a split stream when the contract reports more than
// one beneficiary for it.
async function loadSplitForStream(
  source: string,
  streamId: bigint,
): Promise<SplitBeneficiary[] | undefined> {
  const beneficiaries = await loadSplitBeneficiaries(source, streamId);
  return beneficiaries.length > 1 ? beneficiaries : undefined;
}

// Shared read path: get_streams_batch (chunks of 50) + claimable_batch, then
// derive remaining = deposit − withdrawn − claimable per the data model.
async function hydrate(source: string, ids: bigint[]): Promise<StreamRow[]> {
  const rows: StreamRow[] = [];
  for (let i = 0; i < ids.length; i += 50) {
    const chunk = ids.slice(i, i + 50);
    const streams = (await read(
      source,
      "get_streams_batch",
      scVec(chunk.map((id) => u64(id))),
    )) as Stream[];
    const claimables = (await read(
      source,
      "claimable_batch",
      scVec(chunk.map((id) => u64(id))),
    )) as bigint[];
    const splits = await Promise.all(
      chunk.map((id) => loadSplitForStream(source, id)),
    );
    streams.forEach((s, j) => {
      const status_label = normalizeStatus(s.status);
      const type_label = normalizeType(s.stream_type);
      const claimable = status_label === "Active" ? claimables[j] : 0n;
      const split_beneficiaries = splits[j];
      rows.push({
        ...s,
        status_label,
        type_label,
        claimable,
        remaining: s.deposit - s.withdrawn - claimable,
        ...(split_beneficiaries ? { split_beneficiaries } : {}),
      });
    });
  }
  return rows;
}

/**
 * Read a LinearVest stream's schedule (vest start/end, cliff, total amount).
 * Returns null when the contract has no schedule for the id (e.g. Payroll).
 */
export async function loadLinearVestSchedule(
  source: string,
  streamId: bigint,
): Promise<LinearVestSchedule | null> {
  const raw = (await read(source, "get_linear_vest_schedule", u64(streamId))) as
    | Partial<LinearVestSchedule>
    | null
    | undefined;
  if (!raw) return null;
  return {
    start_time: BigInt(raw.start_time ?? 0n),
    end_time: BigInt(raw.end_time ?? 0n),
    cliff_time: BigInt(raw.cliff_time ?? 0n),
    total_amount: BigInt(raw.total_amount ?? 0n),
  };
}

/**
 * Poll claimable_batch for `ids` every `intervalMs` and invoke `onTick` with a
 * map of stream id → claimable amount. Returns an unsubscribe function.
 * Errors are surfaced via `onError` (if provided) and do not stop the ticker.
 */
export function subscribeClaimable(
  source: string,
  ids: bigint[],
  onTick: (claimable: Map<string, bigint>) => void,
  intervalMs = 5000,
  onError?: (err: unknown) => void,
): () => void {
  let stopped = false;
  let timer: ReturnType<typeof setTimeout> | null = null;

  const tick = async () => {
    if (stopped) return;
    try {
      const result = new Map<string, bigint>();
      for (let i = 0; i < ids.length; i += 50) {
        const chunk = ids.slice(i, i + 50);
        const claimables = (await read(
          source,
          "claimable_batch",
          scVec(chunk.map((id) => u64(id))),
        )) as bigint[];
        chunk.forEach((id, j) => result.set(id.toString(), claimables[j] ?? 0n));
      }
      if (!stopped) onTick(result);
    } catch (err) {
      if (!stopped) onError?.(err);
    } finally {
      if (!stopped) timer = setTimeout(tick, intervalMs);
    }
  };

  void tick();

  return () => {
    stopped = true;
    if (timer) clearTimeout(timer);
  };
}

/** Σ rate_per_second over the employer's Active streams (base units / second). */
export function burnRate(streams: StreamRow[]): bigint {
  return streams
    .filter((s) => s.status_label === "Active")
    .reduce((sum, s) => sum + s.rate_per_second, 0n);
}

/**
 * Withdraw a single stream's claimable amount (beneficiary signs).
 * For split streams the contract distributes the claimable amount across
 * beneficiaries according to their basis-point shares, so this always calls
 * the on-chain `withdraw` entrypoint rather than splitting client-side.
 */
export const withdraw = (employee: string, streamId: bigint) =>
  invoke("withdraw", addr(employee), u64(streamId));

/** Withdraw every eligible stream in one transaction (employee signs). */
export const withdrawAll = (employee: string) =>
  invoke("withdraw_all", addr(employee)) as Promise<[bigint, bigint][]>;

/** Read the contract's minimum deposit (base units) for validating new streams. */
export async function getMinDeposit(source: string): Promise<bigint> {
  return (await read(source, "get_min_deposit")) as bigint;
}

/** Read whether the contract is paused; new streams should be blocked when true. */
export async function getPaused(source: string): Promise<boolean> {
  return (await read(source, "get_paused")) as boolean;
}

// ---------------------------------------------------------------------------
// Employer lifecycle actions (#628)
// ---------------------------------------------------------------------------

/**
 * Top up a stream's deposit.
 * The employer must have already approved the contract to spend `amount` of
 * the stream's token, or the caller must call `approveToken` first.
 */
export const topUpStream = (employer: string, streamId: bigint, amount: bigint) =>
  invoke("top_up", addr(employer), u64(streamId), i128(amount));

/** Pause an active stream (employer signs). */
export const pauseStream = (employer: string, streamId: bigint) =>
  invoke("pause_stream", addr(employer), u64(streamId));

/** Resume a paused stream (employer signs). */
export const resumeStream = (employer: string, streamId: bigint) =>
  invoke("resume_stream", addr(employer), u64(streamId));

/**
 * Cancel a stream. Any claimable amount goes to the employee; the remainder
 * is refunded to the employer. `reason` is an optional advisory Symbol string.
 */
export const cancelStream = (employer: string, streamId: bigint, reason?: string) =>
  invoke(
    "cancel_stream",
    addr(employer),
    u64(streamId),
    reason ? nativeToScVal(reason, { type: "symbol" }) : xdr.ScVal.scvVoid(),
  );

/** Update the per-second payroll rate on an active stream (employer signs). */
export const updateRate = (employer: string, streamId: bigint, newRate: bigint) =>
  invoke("update_rate", addr(employer), u64(streamId), i128(newRate));

/**
 * Read the current token allowance the employer has granted to the stream
 * contract address. Returns 0n when no approval exists.
 *
 * We call the SEP-41 `allowance` entry point directly on the token contract
 * rather than going through the stream contract.
 */
export async function getTokenAllowance(
  source: string,
  tokenAddress: string,
  owner: string,
): Promise<bigint> {
  const contractAddress = VALIDATED_CONTRACT_ID || assertContractIdConfigured();
  const tokenContract = new Contract(tokenAddress);
  const account = await server.getAccount(source);
  const tx = new TransactionBuilder(account, {
    fee: "100",
    networkPassphrase: NETWORK_PASSPHRASE,
  })
    .addOperation(
      tokenContract.call(
        "allowance",
        addr(owner),
        addr(contractAddress),
      ),
    )
    .setTimeout(30)
    .build();
  const sim = await server.simulateTransaction(tx);
  if (rpc.Api.isSimulationError(sim)) return 0n;
  return BigInt((scValToNative(sim.result!.retval) as bigint | number | null) ?? 0n);
}

/**
 * Approve the stream contract to spend `amount` of `tokenAddress` on behalf
 * of the connected wallet. The expiration ledger is set 100 ledgers ahead.
 * This is a two-step helper: call it, then call `topUpStream`.
 */
export async function approveToken(
  tokenAddress: string,
  amount: bigint,
): Promise<void> {
  const { address } = await getAddress();
  const contractAddress = VALIDATED_CONTRACT_ID || assertContractIdConfigured();
  const account = await server.getAccount(address);
  const ledger = await server.getLatestLedger();
  const expirationLedger = ledger.sequence + 100;
  const tokenContract = new Contract(tokenAddress);
  const tx = new TransactionBuilder(account, {
    fee: "100",
    networkPassphrase: NETWORK_PASSPHRASE,
  })
    .addOperation(
      tokenContract.call(
        "approve",
        addr(address),
        addr(contractAddress),
        i128(amount),
        nativeToScVal(expirationLedger, { type: "u32" }),
      ),
    )
    .setTimeout(30)
    .build();
  const prepared = await server.prepareTransaction(tx);
  const { signedTxXdr } = await signTransaction(prepared.toXDR(), {
    networkPassphrase: NETWORK_PASSPHRASE,
  });
  const signed = TransactionBuilder.fromXDR(signedTxXdr, NETWORK_PASSPHRASE);
  const sent = await server.sendTransaction(signed);
  if (sent.status === "ERROR") {
    throw new Error(`Approval failed: ${JSON.stringify(sent.errorResult)}`);
  }
  let res = await server.getTransaction(sent.hash);
  while (res.status === rpc.Api.GetTransactionStatus.NOT_FOUND) {
    await new Promise((r) => setTimeout(r, 1000));
    res = await server.getTransaction(sent.hash);
  }
  if (res.status !== rpc.Api.GetTransactionStatus.SUCCESS) {
    throw new Error(`Approval transaction failed: ${sent.hash}`);
  }
}

// --- Wallet + formatting helpers ---

export async function ensureConnected(): Promise<string> {
  if (!(await isConnected()).isConnected) {
    const res = await requestAccess();
    if (!res.address) throw new Error("No account selected in Freighter");
  }
  const { address } = await getAddress();
  await assertWalletNetwork();
  return address;
}

/**
 * Non-prompting wallet check for restoring a persisted session on load.
 * Never calls requestAccess(), so it cannot trigger a Freighter popup.
 * Returns the connected address, or null if the wallet is unavailable.
 */
export async function checkWalletConnection(): Promise<string | null> {
  try {
    const { isConnected: connected } = await isConnected();
    if (!connected) return null;
    const { address, error } = await getAddress();
    if (error || !address) return null;
    return address;
  } catch {
    return null;
  }
}

/**
 * Non-prompting network check: compares the wallet's active network
 * passphrase against the one this app is configured for.
 */
export async function checkWalletNetwork(): Promise<boolean> {
  const passphrase = await getWalletNetworkPassphrase();
  return isNetworkPassphraseMatch(passphrase, NETWORK_PASSPHRASE);
}

/**
 * Non-prompting network status for UI banners: reports whether the wallet
 * matches the configured network and, when it does not, the wallet's
 * passphrase so the banner can explain the mismatch.
 */
export async function getWalletNetworkStatus(): Promise<{
  matches: boolean;
  walletPassphrase: string | null;
  expectedPassphrase: string;
}> {
  const walletPassphrase = await getWalletNetworkPassphrase();
  return {
    matches: isNetworkPassphraseMatch(walletPassphrase, NETWORK_PASSPHRASE),
    walletPassphrase,
    expectedPassphrase: NETWORK_PASSPHRASE,
  };
}

/** Format a base-unit amount for a 7-decimal Stellar asset. */
export function formatAmount(base: bigint, decimals = 7): string {
  const neg = base < 0n;
  const abs = (neg ? -base : base).toString().padStart(decimals + 1, "0");
  const int = abs.slice(0, -decimals) || "0";
  const frac = abs.slice(-decimals).replace(/0+$/, "");
  return `${neg ? "-" : ""}${int}${frac ? "." + frac : ""}`;
}

export const shortAddr = (a: string) => `${a.slice(0, 6)}…${a.slice(-4)}`;
