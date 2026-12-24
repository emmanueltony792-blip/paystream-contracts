// SPDX-License-Identifier: Apache-2.0

use soroban_sdk::{contracttype, Address, Map, Symbol};

/// Status of a salary stream.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub enum StreamStatus {
    /// The stream is currently accruing tokens.
    Active,
    /// The stream is temporarily stopped by its employer.
    Paused,
    /// The stream was cancelled and its remaining balance settled.
    Cancelled,
    /// The stream has no further tokens available to withdraw.
    Exhausted,
}

/// Standard, advisory set of reasons for cancelling a stream.
///
/// `cancel_stream` accepts an optional `Symbol` reason. This enum defines the
/// canonical set of reasons so that off-chain reporting stays consistent.
///
/// **Advisory only:** the contract performs no on-chain enforcement or
/// validation of the reason. Callers may pass any `Symbol`; using one of the
/// `to_symbol` values below is recommended for consistency.
///
/// | Variant      | Symbol       | Meaning                                        |
/// |--------------|--------------|------------------------------------------------|
/// | `RoleEnded`  | `role_end`   | Employee's role/engagement ended               |
/// | `Dispute`    | `dispute`    | Stream cancelled due to a dispute              |
/// | `Error`      | `error`      | Stream created or configured in error          |
/// | `Other`      | `other`      | Any other reason not covered above             |
///
/// This is a plain enum (not `#[contracttype]`) because it is never stored
/// on-chain; it only documents the recommended `Symbol` values.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CancelReason {
    /// Employee's role or engagement ended.
    RoleEnded,
    /// Stream cancelled due to a dispute.
    Dispute,
    /// Stream created or configured in error.
    Error,
    /// Any other reason not covered by the standard set.
    Other,
}

impl CancelReason {
    /// Maps the reason to its short, canonical `Symbol` for use with
    /// `cancel_stream`. These values are advisory and not enforced on-chain.
    pub fn to_symbol(self) -> soroban_sdk::Symbol {
        match self {
            CancelReason::RoleEnded => soroban_sdk::Symbol::short("role_end"),
            CancelReason::Dispute => soroban_sdk::Symbol::short("dispute"),
            CancelReason::Error => soroban_sdk::Symbol::short("error"),
            CancelReason::Other => soroban_sdk::Symbol::short("other"),
        }
    }
}

/// Determines how a stream's grant becomes claimable.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub enum StreamType {
    /// Tokens become claimable at a fixed per-second rate.
    Payroll,
    /// A fixed grant becomes claimable linearly over a vesting period.
    LinearVest,
    /// A fixed grant becomes claimable in discrete milestones over time.
    Milestone,
}

/// A salary stream: employer deposits funds, employee withdraws per-second.
#[contracttype]
#[derive(Clone, Debug)]
pub struct Stream {
    /// Unique sequential stream identifier.
    pub id: u64,
    /// Address that funded and owns the stream.
    pub employer: Address,
    /// Original employee address and initial receipt holder.
    pub employee: Address,
    /// SAC token contract address.
    pub token: Address,
    /// Net amount held for the stream after any creation fee.
    pub deposit: i128,
    /// Total amount already withdrawn or settled to the employee.
    pub withdrawn: i128,
    /// Payroll rate in tokens per second; zero for linear vest streams.
    pub rate_per_second: i128,
    /// Ledger timestamp when the stream started.
    pub start_time: u64,
    /// Hard stop timestamp, or 0 when there is no hard stop.
    pub stop_time: u64,
    /// Last accrual timestamp, also used to track a linear vest pause start.
    pub last_withdraw_time: u64,
    /// Current lifecycle state.
    pub status: StreamStatus,
    /// Payroll tokens accrued at a previous rate and not yet withdrawn.
    pub pending_accrual: i128,
    /// Whether a withdraw cross-contract call is currently in flight.
    pub locked: bool,
    /// Remaining-deposit threshold for low-balance events; 0 disables them.
    pub low_balance_threshold: i128,
    /// Optional reason for pausing the stream (regulatory compliance and dispute resolution).
    pub pause_reason: Option<soroban_sdk::String>,
    /// Whether the stream is immutable (non-cancellable, non-pausable by the
    /// employer). Funds remain withdrawable by the employee. See #445.
    pub immutable: bool,
}

/// Delivery channel for a notification alert (BE-12 / #608).
#[contracttype]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotifyChannel {
    /// In-app inbox delivery.
    InApp,
    /// Email delivery to the address stored in the preference.
    Email,
    /// Push delivery to the address stored in the preference.
    Push,
}

/// Alert type a notification preference applies to (BE-12 / #608).
#[contracttype]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotifyEventType {
    /// Remaining stream balance fell below the configured threshold.
    LowBalance,
    /// Stream `stop_time` is approaching.
    NearExpiry,
}

/// Per-recipient, per-event-type notification preference (BE-12 / #608).
///
/// Channels are independent: disabling one never affects the others. `email`
/// and `push` require a non-empty destination; when absent the channel is
/// treated as disabled by the notifier.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct NotificationPreference {
    /// Recipient address the preference belongs to.
    pub address: Address,
    /// Event type this preference applies to.
    pub event_type: NotifyEventType,
    /// Whether in-app delivery is enabled.
    pub in_app_enabled: bool,
    /// Whether email delivery is enabled.
    pub email_enabled: bool,
    /// Email destination; required when `email_enabled` is true.
    pub email_destination: Option<soroban_sdk::String>,
    /// Whether push delivery is enabled.
    pub push_enabled: bool,
    /// Push destination; required when `push_enabled` is true.
    pub push_destination: Option<soroban_sdk::String>,
    /// Minimum seconds between two alerts for the same stream and event type.
    pub throttle_seconds: u64,
    /// Ledger timestamp of the last delivered alert, used for throttling.
    pub last_notified_at: u64,
}

/// Per-stream notification opt-out record (BE-12 / #608).
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct StreamNotifyOptOut {
    /// Recipient that opted out.
    pub address: Address,
    /// Stream the opt-out applies to.
    pub stream_id: u64,
    /// Event type opted out of.
    pub event_type: NotifyEventType,
}

/// Lightweight projection of a stream for indexers polling many streams.
///
/// Contains only the fields needed to display status and balances, avoiding
/// the cost of returning the full [`Stream`] struct. See #424.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct StreamSummary {
    /// Unique sequential stream identifier.
    pub id: u64,
    /// Current lifecycle state.
    pub status: StreamStatus,
    /// Tokens currently claimable by the employee.
    pub claimable: i128,
    /// Tokens still remaining in the stream's deposit.
    pub remaining: i128,
    /// Payroll rate in tokens per second; zero for linear vest streams.
    pub rate: i128,
}

/// Per-employer slice of an employee's aggregate view (PROD-51 / #611).
///
/// Groups every stream an employee holds from a single employer, exposing the
/// summed claimable amount and the per-stream payment history.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct EmployerAggregate {
    /// Employer that funds the streams in this group.
    pub employer: Address,
    /// Sum of `claimable` across all streams in this group.
    pub total_claimable: i128,
    /// Sum of `withdrawn` across all streams in this group.
    pub total_withdrawn: i128,
    /// Per-stream summaries for this employer, in employee index order.
    pub streams: Vec<StreamSummary>,
}

/// Multi-employer aggregate view for one employee (PROD-51 / #611).
///
/// Only ever returned to the authenticated employee themselves, so no other
/// party can read an employee's cross-employer payment history.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct EmployeeAggregate {
    /// Employee the aggregate belongs to.
    pub employee: Address,
    /// Sum of `claimable` across every employer stream.
    pub total_claimable: i128,
    /// Sum of `withdrawn` across every employer stream.
    pub total_withdrawn: i128,
    /// Groups, one per distinct employer, in first-seen employee index order.
    pub employers: Vec<EmployerAggregate>,
}

/// Cold (rarely-read) stream fields relocated out of the hot `Stream` entry
/// per ADR-004 to reduce per-stream rent.
///
/// The hot `Stream` struct keeps these fields for backward-compatible decode of
/// legacy persisted streams; new writes store the authoritative values here
/// under `DataKey::StreamCold(stream_id)` while the hot entry carries defaults.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct StreamColdData {
    /// Remaining-deposit threshold for low-balance events; 0 disables them.
    pub low_balance_threshold: i128,
    /// Optional reason for pausing the stream (regulatory compliance and dispute resolution).
    pub pause_reason: Option<soroban_sdk::String>,
}

/// Vesting terms stored separately so existing persisted `Stream` values remain decodable.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct LinearVestSchedule {
    /// Net grant amount available over the schedule.
    pub total_grant: i128,
    /// Total vesting duration in seconds.
    pub vest_period: u64,
    /// Optional duration before accrued vesting becomes claimable.
    pub cliff: Option<u64>,
}

/// A single milestone in a milestone-based vesting schedule (#446).
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct Milestone {
    /// Ledger timestamp at which this milestone vests.
    pub timestamp: u64,
    /// Fraction of the grant that vests at this milestone, in basis points
    /// (10000 = 100%). Fractions across all milestones must sum to 10000.
    pub fraction_bps: u32,
}

/// Milestone-based vesting terms stored separately so existing persisted
/// `Stream` values remain decodable (#446).
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct MilestoneSchedule {
    /// Net grant amount available over the schedule.
    pub total_grant: i128,
    /// Optional cliff timestamp before which nothing vests.
    pub cliff: Option<u64>,
    /// Sorted (ascending by timestamp) list of milestones.
    pub milestones: soroban_sdk::Vec<Milestone>,
}

/// A single entry in a forward rate schedule (#447).
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct RateScheduleEntry {
    /// Ledger timestamp at which this rate becomes active.
    pub timestamp: u64,
    /// Payroll rate in tokens per second from this timestamp onward.
    pub rate_per_second: i128,
}

/// Forward rate schedule stored separately so existing persisted `Stream`
/// values remain decodable (#447). Entries are sorted ascending by timestamp
/// with no gaps or overlaps.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct RateSchedule {
    /// Sorted (ascending by timestamp) list of rate changes.
    pub entries: soroban_sdk::Vec<RateScheduleEntry>,
}

/// Parameters for a single stream in a batch create call.
#[contracttype]
#[derive(Clone, Debug)]
pub struct StreamParams {
    /// Employee who receives the stream.
    pub employee: Address,
    /// SEP-41 token contract address.
    pub token: Address,
    /// Gross amount to fund this stream.
    pub deposit: i128,
    /// Payroll rate in tokens per second.
    pub rate_per_second: i128,
    /// Hard stop timestamp, or 0 for no hard stop.
    pub stop_time: u64,
    /// Optional cliff timestamp (PROD-17). No tokens accrue before it; accrual
    /// starts from `cliff_time` once passed. Must be <= `stop_time` when both
    /// are set.
    pub cliff_time: Option<u64>,
    /// Optional scheduled start timestamp (PROD-45). 0 means "start now".
    /// Accrual begins at `start_time` (or the cliff, if later).
    pub start_time: u64,
    /// Optional lifetime-withdrawable cap (SC-97). When set, the stream stops
    /// accruing/withdrawing once `withdrawn` reaches this value. `None` means
    /// no cap.
    pub max_withdrawable: Option<i128>,
}

/// Parameters of an existing stream, shaped for reuse as a template (PROD-46).
///
/// Returned by `clone_stream_params` so a client can prefill the create-stream
/// form from an existing stream. `employee` is intentionally absent: the
/// caller supplies a new employee when creating the cloned stream.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct CloneStreamParams {
    /// SEP-41 token contract address.
    pub token: Address,
    /// Gross amount to fund the cloned stream.
    pub deposit: i128,
    /// Payroll rate in tokens per second; zero for linear vest streams.
    pub rate_per_second: i128,
    /// Hard stop timestamp, or 0 for no hard stop.
    pub stop_time: u64,
    /// Optional cliff timestamp (PROD-17).
    pub cliff_time: Option<u64>,
    /// Optional lifetime-withdrawable cap (SC-97).
    pub max_withdrawable: Option<i128>,
    /// Stream kind: payroll or linear vest.
    pub stream_type: StreamType,
    /// Linear vest schedule, present only for linear vest streams.
    pub vest_schedule: Option<LinearVestSchedule>,
}

/// Single beneficiary in a split stream, with their share in basis points.
/// 100 basis points = 1%.
#[contracttype]
#[derive(Clone, Debug)]
pub struct SplitBeneficiary {
    /// Beneficiary that receives this share of every withdrawal.
    pub address: Address,
    /// Share in basis points: 0–10000, where 10000 = 100%.
    pub basis_points: u32,
}

/// Configuration for recurring stream auto top-up.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct AutoTopupConfig {
    /// Remaining balance below which a top-up is triggered.
    pub trigger_threshold: i128,
    /// Amount transferred for each top-up.
    pub topup_amount: i128,
    /// Maximum cumulative amount that may be topped up.
    pub max_total: i128,
    /// Amount already transferred through automatic top-ups.
    pub total_topped_up: i128,
}

/// Configuration for recurring stream auto top-up.
///
/// Re-exported here because `lib.rs` imports `AutoTopupConfig` from `types`.
/// The canonical definition lives in this module.
// NOTE: This re-declaration is intentional — the original definition at line ~63
// was not imported by lib.rs because the types import list did not include it.
// Alias removed; the struct already exists above.

/// Authorization mode for `settle_stream` callers (#442).
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub enum SettleAuthMode {
    /// Anyone may call `settle_stream` (default, preserves current behavior).
    Open,
    /// Only allowlisted keepers may call `settle_stream`.
    Allowlist,
}

/// Pending upgrade proposal for the time-lock upgrade mechanism (SEC-02).
///
/// Also records the hash of the WASM that was last executed so that
/// [`crate::StreamContract::migrate`] can verify the running WASM hash
/// against the proposed hash (SEC-50).
#[contracttype]
#[derive(Clone, Debug)]
pub struct PendingUpgrade {
    /// Hash of the uploaded WASM the contract will upgrade to.
    pub wasm_hash: soroban_sdk::BytesN<32>,
    /// Earliest ledger timestamp at which `execute_upgrade` may run.
    pub unlock_time: u64,
}

/// Pending protocol fee change proposal for the time-lock fee mechanism (SEC-41).
#[contracttype]
#[derive(Clone, Debug)]
pub struct PendingProtocolFee {
    /// Proposed fee in basis points (0..=100).
    pub fee_bps: u32,
    /// Proposed treasury address receiving collected fees.
    pub treasury: Address,
    /// Earliest ledger timestamp at which `execute_protocol_fee` may run.
    pub unlock_time: u64,
}

/// Pending minimum-deposit change for the timelocked `set_min_deposit` flow (SEC-42).
#[contracttype]
#[derive(Clone, Debug)]
pub struct PendingMinDeposit {
    /// New minimum deposit that will take effect once the timelock elapses.
    pub amount: i128,
    /// Earliest ledger timestamp at which `execute_min_deposit` may run.
    pub unlock_time: u64,
}

/// Storage keys.
#[contracttype]
pub enum DataKey {
    /// Persisted stream data keyed by stream ID.
    Stream(u64),
    /// Cold (rarely-read) stream fields keyed by stream ID (ADR-004).
    /// Holds `StreamColdData`; the hot `Stream` entry carries defaults for these
    /// fields so legacy persisted streams remain decodable.
    StreamCold(u64),
    /// Number of streams created so far.
    StreamCount,
    /// Contract administrator address.
    Admin,
    /// Auto top-up configuration for a stream: stream ID → AutoTopupConfig.
    AutoTopup(u64),
    /// Minimum deposit enforced on create_stream.
    MinDeposit,
    /// Optional protocol fee configuration: `ProtocolFeeConfig` (fee in bps plus
    /// treasury address). Absent means protocol fees are disabled, in which case
    /// `get_protocol_fee_config` returns `None`.
    ProtocolFee,
    /// Monotonically-increasing nonce for admin operations (replay protection).
    AdminNonce,
    /// Contract-wide pause flag.
    Paused,
    /// Circuit-breaker configuration (SEC-52): `CircuitBreakerConfig`.
    CircuitBreakerConfig,
    /// Circuit-breaker trip counter (SEC-52): number of automatic trips so far.
    CircuitBreakerTrips,
    /// Pending admin for two-step admin transfer.
    PendingAdmin,
    /// Nonce bound to the pending admin proposal (front-running protection).
    /// Cleared together with PendingAdmin when accept_admin completes.
    PendingAdminNonce,
    /// Index: employer address → Vec<u64> of stream IDs they own.
    EmployerStreams(Address),
    /// Index: employee address → Vec<u64> of stream IDs paying them.
    EmployeeStreams(Address),
    /// Contract version written by `migrate` for off-chain upgrade verification.
    Version,
    /// Pending emergency drain proposal: stores (recipient: Address, nonce: u64).
    /// Set by propose_emergency_drain; cleared by emergency_drain after execution.
    /// See SEC-03 / issue #32.
    PendingDrain,
    /// Time-based index: day-bucket (unix_timestamp / 86400) → Vec<u64> of stream IDs
    /// created within that day. Enables efficient time-range queries without a full scan.
    StreamsByTimestamp(u64),
    /// Index: token address → Vec<u64> of streams funded with that token.
    TokenStreams(Address),
    /// Receipt owner for a stream: stream ID → Address of current receipt holder.
    /// Falls back to stream.employee if not found (for backward compatibility).
    ReceiptOwner(u64),
    /// Index of saved stream templates: employer address → Vec<u32> of template IDs.
    TemplateIds(Address),
    /// Saved stream templates: (employer address, template ID) → StreamParams.
    Template(Address, u32),
    /// Cliff timestamp for a stream (PROD-17): stream ID → u64. Stored apart
    /// from `Stream` so existing persisted streams stay decodable.
    StreamCliff(u64),
    /// Set once the `cliff_reached` event has been emitted for a stream.
    CliffReached(u64),
    /// Non-payroll stream type. Missing keys represent legacy Payroll streams.
    StreamType(u64),
    /// Linear vesting terms for a stream.
    LinearVestSchedule(u64),
    /// Pending WASM upgrade proposal (SEC-02).
    PendingUpgrade,
    /// Pending protocol fee change proposal (SEC-41).
    PendingProtocolFee,
    /// Timestamp at which a stream entered a terminal (Cancelled/Exhausted) state,
    /// used to enforce the 30-day archive waiting period.
    StreamEndedAt(u64),
    /// Admin-configurable maximum streams an employer may create per ledger.
    /// Default: 50. Stored in instance storage.
    MaxCreatesPerLedger,
    /// Number of streams created by this employer in the current ledger.
    /// Temporary storage — expires automatically.
    CreateCountThisLedger(Address),
    /// Ledger sequence number when the employer last created a stream.
    /// Temporary storage — expires automatically.
    LastCreateLedger(Address),
    /// Split stream beneficiaries: stream ID → Vec<SplitBeneficiary> for multi-recipient streams (PROD-22).
    SplitBeneficiaries(u64),
    /// Version stamp for emitted contract events (SC-90). Stored in instance
    /// storage as a `u32` so indexers can detect the event schema version
    /// without a resync. Set on initialize/migrate.
    ContractEventVersion,
    /// Composite index: (employer address, token address) → Vec<u64> of stream
    /// IDs funded by that employer with that token (SC-110). Backfilled by
    /// `migrate` for legacy streams.
    StreamsByEmployerAndToken(Address, Address),
    /// Version of the index backfill performed by `migrate` (SC-94). Stored in
    /// instance storage as a `u32`; gates idempotent index rebuilds.
    MigrateVersion,
    /// Cursor for the bounded, resumable index backfill in `migrate` (SC-94).
    /// Holds the next stream ID to process; removed once backfill completes.
    MigrateCursor,
    /// Structured stream metadata (e.g. department, cost center) for payroll
    /// categorization: stream ID → Map<Symbol, Symbol>. Stored apart from
    /// `Stream` so existing persisted streams stay decodable. See #467.
    StreamMetadata(u64),
    /// Admin-configurable maximum batch size for batch entrypoints.
    /// Default: `MAX_BATCH_SIZE` (50). Bounded to 1..=200. See #483.
    MaxBatchSize,
    /// Immutable/locked flag for a stream (#445): stream ID → bool. Stored
    /// apart from `Stream` so existing persisted streams stay decodable.
    StreamImmutable(u64),
    /// Milestone vesting schedule for a stream (#446).
    MilestoneSchedule(u64),
    /// Forward rate schedule for a stream (#447).
    RateSchedule(u64),
    /// Per-employer opt-out from the public stream explorer (PROD-56).
    ExplorerPrivate(Address),
    /// Registered second approver for an employer's stream proposals (PROD-57).
    StreamApprover(Address),
    /// Pending stream proposal keyed by proposal nonce (PROD-57).
    PendingStreamProposal(u64),
    /// Pending rate-update request from an employee (PROD-58): stream_id → RateRequest.
    PendingRateRequest(u64),
}

/// Contract error codes – panic messages reference these names so callers can
/// match on a stable string.
///
/// | Code | Constant                | Meaning                                            |
/// |------|-------------------------|----------------------------------------------------|
/// | E001 | ERR_ZERO_RATE           | `rate_per_second` must be > 0                      |
/// | E002 | ERR_ZERO_DEPOSIT        | `deposit` must be > 0                              |
/// | E003 | ERR_REENTRANT           | Reentrant withdraw detected                        |
/// | E004 | ERR_OVERFLOW            | Arithmetic overflow in claimable calculation       |
/// | E005 | ERR_STREAM_CANCELLED    | Cannot top up a cancelled stream                   |
/// | E006 | ERR_STREAM_EXHAUSTED    | Cannot top up an exhausted stream                  |
/// | E007 | ERR_BELOW_MIN_DEPOSIT   | Deposit below minimum                              |
/// | E008 | ERR_INVALID_RATE        | `rate_per_second` exceeds maximum                  |
/// | E009 | ERR_BAD_NONCE           | Invalid admin nonce                                |
/// | E010 | ERR_NO_PENDING_ADMIN    | No pending admin set                               |
/// | E011 | ERR_NOT_PENDING_ADMIN   | Caller does not match the pending admin            |
/// | E012 | ERR_NOT_ADMIN           | Caller is not the contract admin                   |
/// | E013 | ERR_CONTRACT_PAUSED     | Contract is paused                                 |
/// | E014 | ERR_EMPTY_PARAMS        | Batch params list must not be empty                |
/// | E015 | ERR_STREAM_NOT_FOUND    | Stream ID does not exist                           |
/// | E016 | ERR_NOT_EMPLOYEE        | Caller is not the stream's employee                |
/// | E017 | ERR_STREAM_NOT_ACTIVE   | Stream is not in Active or Exhausted status        |
/// | E018 | ERR_NOT_EMPLOYER        | Caller is not the stream's employer                |
/// | E019 | ERR_STREAM_NOT_PAUSED   | Stream is not in Paused status                     |
/// | E020 | ERR_STREAM_ALREADY_ENDED| Stream is already Cancelled or Exhausted           |
/// | E021 | ERR_ADMIN_NOT_SET       | Admin has not been initialised                     |
/// | E022 | ERR_STOP_TIME_PAST      | `stop_time` must be in the future                  |
/// | E023 | ERR_AMOUNT_NOT_POSITIVE | Amount must be positive                            |
/// | E024 | ERR_BAD_PENDING_NONCE   | Invalid pending admin nonce                        |
/// | E025 | ERR_NO_PENDING_UPGRADE  | No pending upgrade proposal                        |
/// | E026 | ERR_DRAIN_NOT_PAUSED    | Contract must be paused before emergency drain     |
/// | E027 | ERR_NO_PENDING_DRAIN    | No pending emergency drain proposal                |
/// | E028 | ERR_NEW_EMPLOYER_IS_EMPLOYEE | new_employer equals employee                  |
/// | E029 | ERR_BATCH_TOO_LARGE     | Batch contains more than 50 streams                |
/// | E036 | ERR_EMPTY_UPDATES       | Batch threshold update list must not be empty      |
/// Error returned when a payroll rate is zero.
pub const ERR_ZERO_RATE: &str = "E001: rate_per_second must be greater than zero";
/// Error returned when a deposit is not positive.
pub const ERR_ZERO_DEPOSIT: &str = "E002: deposit must be positive";
/// Error returned when a reentrant withdraw is detected.
pub const ERR_REENTRANT: &str = "E003: reentrant withdraw detected";
/// Error returned when checked arithmetic overflows.
pub const ERR_OVERFLOW: &str = "E004: arithmetic overflow in claimable calculation";
/// Error returned when topping up a cancelled stream.
pub const ERR_STREAM_CANCELLED: &str = "E005: cannot top up a cancelled stream";
/// Error returned when topping up an exhausted stream.
pub const ERR_STREAM_EXHAUSTED: &str = "E006: cannot top up an exhausted stream";
/// Error returned when a deposit is below the configured minimum.
pub const ERR_BELOW_MIN_DEPOSIT: &str = "E007: deposit below minimum";
/// Error returned when a payroll rate exceeds its maximum.
pub const ERR_INVALID_RATE: &str = "E008: rate_per_second exceeds maximum";
/// Error returned when an admin nonce does not match the expected value.
pub const ERR_BAD_NONCE: &str = "E009: invalid admin nonce";
/// Error returned when no pending admin is set.
pub const ERR_NO_PENDING_ADMIN: &str = "E010: no pending admin set";
/// Error returned when the caller is not the pending admin.
pub const ERR_NOT_PENDING_ADMIN: &str = "E011: not the pending admin";
/// Error returned when the caller is not the contract admin.
pub const ERR_NOT_ADMIN: &str = "E012: caller is not the contract admin";
/// Error returned when an operation is blocked by the contract pause state.
pub const ERR_CONTRACT_PAUSED: &str = "E013: contract is paused";
/// Error returned when a required batch is empty.
pub const ERR_EMPTY_PARAMS: &str = "E014: batch params list must not be empty";
/// Error returned when a stream ID does not exist.
pub const ERR_STREAM_NOT_FOUND: &str = "E015: stream not found";
/// Error returned when the caller is not the stream employee or receipt holder.
pub const ERR_NOT_EMPLOYEE: &str = "E016: caller is not the stream employee";
/// Error returned when a stream is not active.
pub const ERR_STREAM_NOT_ACTIVE: &str = "E017: stream is not active";
/// Error returned when the caller is not the stream employer.
pub const ERR_NOT_EMPLOYER: &str = "E018: caller is not the stream employer";
/// Error returned when a stream is not paused.
pub const ERR_STREAM_NOT_PAUSED: &str = "E019: stream is not paused";
/// Error returned when a stream is already cancelled or exhausted.
pub const ERR_STREAM_ALREADY_ENDED: &str = "E020: stream already ended";
/// Error returned when the contract administrator has not been initialized.
pub const ERR_ADMIN_NOT_SET: &str = "E021: admin has not been initialised";
/// Error returned when a configured stop time is not in the future.
pub const ERR_STOP_TIME_PAST: &str = "E022: stop_time must be in the future";
/// Error returned when an amount is not positive.
pub const ERR_AMOUNT_NOT_POSITIVE: &str = "E023: amount must be positive";
/// Error returned when a pending-admin nonce is invalid.
pub const ERR_BAD_PENDING_NONCE: &str = "E024: invalid pending admin nonce";
/// E025: no pending upgrade proposal exists.
pub const ERR_NO_PENDING_UPGRADE: &str = "E025: no pending upgrade proposal";
/// E026: emergency_drain requires the contract to be hard-paused first (SEC-03 / #32).
pub const ERR_DRAIN_NOT_PAUSED: &str = "E026: contract must be paused before emergency drain";
/// E027: no pending emergency drain proposal exists (SEC-03 / #32).
pub const ERR_NO_PENDING_DRAIN: &str = "E027: no pending emergency drain proposal";
/// E028: new_employer must differ from the stream's employee.
pub const ERR_NEW_EMPLOYER_IS_EMPLOYEE: &str =
    "E028: new_employer must differ from the stream employee";
/// Error returned when a batch exceeds the maximum size.
pub const ERR_BATCH_TOO_LARGE: &str = "E029: batch exceeds the maximum of 50 streams";
/// E030: caller does not hold the stream receipt.
pub const ERR_NOT_RECEIPT_OWNER: &str = "E030: caller does not hold the stream receipt";
/// E031: template not found.
pub const ERR_TEMPLATE_NOT_FOUND: &str = "E031: template not found";
/// E035: `cliff_time` is after `stop_time` (PROD-17).
pub const ERR_CLIFF_AFTER_STOP: &str = "E035: cliff_time must be <= stop_time";
/// E036: caller is not an allowlisted settle keeper (#442).
pub const ERR_NOT_SETTLE_KEEPER: &str = "E036: caller is not an allowlisted settle keeper";
/// Maximum number of streams in one batch call (create/cancel/pause/resume).
pub const MAX_BATCH_SIZE: u32 = 50;

/// Current version stamp for emitted contract events (SC-90). Written to
/// instance storage under `DataKey::ContractEventVersion` on initialize and
/// migrate so indexers can detect the event schema version.
pub const CONTRACT_EVENT_VERSION: u32 = 1;

/// Current version of the index backfill performed by `migrate` (SC-94).
/// Written to instance storage under `DataKey::MigrateVersion`; used to gate
/// idempotent index rebuilds for legacy streams.
pub const MIGRATE_VERSION: u32 = 1;

/// Lower bound for the admin-configurable maximum batch size (#483).
pub const MIN_MAX_BATCH_SIZE: u32 = 1;

/// Upper bound for the admin-configurable maximum batch size (#483).
pub const MAX_MAX_BATCH_SIZE: u32 = 200;

/// Maximum number of entries allowed in a stream's metadata map (#467).
pub const MAX_METADATA_ENTRIES: u32 = 8;

/// Maximum length in bytes of a metadata key symbol (#467).
pub const MAX_METADATA_KEY_LEN: u32 = 32;

/// Maximum length in bytes of a metadata value symbol (#467).
pub const MAX_METADATA_VALUE_LEN: u32 = 32;

/// E036: stream metadata map exceeds `MAX_METADATA_ENTRIES` (#467).
pub const ERR_METADATA_TOO_LARGE: &str = "E036: metadata exceeds the maximum number of entries";

/// E037: a metadata key or value exceeds its maximum length (#467).
pub const ERR_METADATA_ENTRY_TOO_LONG: &str = "E037: metadata key or value exceeds maximum length";

/// E038: configured max batch size is outside the allowed bounds (#483).
pub const ERR_INVALID_MAX_BATCH_SIZE: &str = "E038: max batch size out of bounds";

/// E039: operation rejected because the stream is immutable (#445).
pub const ERR_IMMUTABLE_STREAM: &str = "E039: stream is immutable";

/// E040: milestone schedule is invalid (empty, unsorted, or fractions do not
/// sum to 10000) (#446).
pub const ERR_MILESTONE_SCHEDULE_INVALID: &str = "E040: invalid milestone schedule";

/// E041: rate schedule is invalid (empty or contains non-positive rates) (#447).
pub const ERR_RATE_SCHEDULE_INVALID: &str = "E041: invalid rate schedule";

/// E042: rate schedule contains a gap between entries (#447).
pub const ERR_RATE_SCHEDULE_GAP: &str = "E042: rate schedule contains a gap";

/// E043: rate schedule contains overlapping or unsorted entries (#447).
pub const ERR_RATE_SCHEDULE_OVERLAP: &str = "E043: rate schedule contains an overlap";

/// E044: withdraw_to recipient is invalid (e.g. the contract itself) (#448).
pub const ERR_WITHDRAW_TO_INVALID: &str = "E044: invalid withdraw_to recipient";

/// E030: stop_time extends beyond 10-year limit from now
pub const ERR_STOP_TIME_TOO_FAR: &str = "E030: stop_time must not exceed 10 years from now";

/// Maximum stop_time window: 10 years in seconds (315,360,000 seconds)
pub const MAX_STOP_TIME_OFFSET: u64 = 315_360_000;

// Restored from a97bb5d (dropped by a merge).
/// E037: per-employer, per-ledger stream creation rate limit exceeded.
pub const ERR_RATE_LIMIT_EXCEEDED: &str = "E037: stream creation rate limit exceeded for this ledger";

// Restored from a97bb5d (dropped by a merge).
/// Default maximum number of streams an employer may create in a single ledger.
pub const DEFAULT_MAX_CREATES_PER_LEDGER: u32 = 50;

// Restored from cf48a49 (dropped by a merge).
/// E038: split beneficiary basis points must sum to 10000 (100%)
pub const ERR_SPLIT_BASIS_INVALID: &str = "E038: split beneficiary basis points must sum to 10000";

// Restored from cf48a49 (dropped by a merge).
/// E033: split stream must have at least 2 beneficiaries
pub const ERR_SPLIT_TOO_FEW: &str = "E033: split stream must have at least 2 beneficiaries";

// Restored from cf48a49 (dropped by a merge).
/// E037: split stream cannot have more than 20 beneficiaries
pub const ERR_SPLIT_TOO_MANY: &str = "E037: split stream cannot have more than 20 beneficiaries";

// Restored from cf48a49 (dropped by a merge).
/// Maximum number of beneficiaries in a split stream.
pub const MAX_SPLIT_BENEFICIARIES: u32 = 20;

// Restored from c3cb54c (dropped by a merge).
/// E039: `update_stop_time` would move the stop time before the last withdrawal.
pub const ERR_INVALID_STOP_TIME: &str = "E039: stop_time precedes last_withdraw_time";

// Restored from a74e8f6 (dropped by a merge).
/// E039: `execute_upgrade` was called before the timelock expired.
pub const ERR_UPGRADE_TIMELOCK_ACTIVE: &str = "E039: upgrade timelock has not yet expired";

// Restored from ce6fe77 (dropped by a merge).
/// E040: `archive_stream` was called on a stream that is still Active or Paused.
pub const ERR_STREAM_NOT_ENDED: &str = "E040: stream is not cancelled or exhausted";

// Restored from a74e8f6 (dropped by a merge).
/// E041: no auto top-up is configured for the stream.
pub const ERR_NO_AUTO_TOPUP: &str = "E041: no auto top-up configured for this stream";

// Restored from a74e8f6 (dropped by a merge).
/// E042: auto top-up threshold, amount or cap is not positive / consistent.
pub const ERR_INVALID_AUTO_TOPUP: &str = "E042: invalid auto top-up parameters";

// Restored from ce6fe77 (dropped by a merge).
/// E043: `archive_stream` was called before `ARCHIVE_WAIT_PERIOD` elapsed.
pub const ERR_ARCHIVE_TOO_EARLY: &str = "E043: archive waiting period has not elapsed";

/// `withdraw_amount` was called with an amount greater than claimable (SC-81).
pub const ERR_EXCEEDS_CLAIMABLE: &str = "E036: amount exceeds claimable balance";

// Restored from 24db2de (dropped by a merge).
/// Protocol fee configuration. Absent configuration means fees are disabled.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct ProtocolFeeConfig {
    /// Protocol fee in basis points.
    pub fee_bps: u32,
    /// Address that receives protocol fees.
    pub treasury: Address,
}

/// Structured, bounded metadata attached to a stream for payroll categorization
/// (e.g. department, cost center). Keys and values are short symbols; the map
/// is capped at `MAX_METADATA_ENTRIES` entries with each key/value limited to
/// `MAX_METADATA_KEY_LEN` / `MAX_METADATA_VALUE_LEN` bytes. See #467.
pub type StreamMetadata = Map<Symbol, Symbol>;

/// A pending stream creation proposal awaiting a second approver (PROD-57).
#[contracttype]
#[derive(Clone, Debug)]
pub struct PendingStreamProposal {
    /// The employer who created this proposal.
    pub employer: Address,
    /// Employee who will receive the stream.
    pub employee: Address,
    /// SEP-41 token address.
    pub token: Address,
    /// Gross deposit amount.
    pub deposit: i128,
    /// Payroll rate per second.
    pub rate_per_second: i128,
    /// Hard stop timestamp (0 = indefinite).
    pub stop_time: u64,
    /// Ledger timestamp when this proposal was created.
    pub proposed_at: u64,
    /// Proposal nonce (ties propose to approve transactions).
    pub nonce: u64,
}

/// An employee's request to change the stream's rate (PROD-58).
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct RateRequest {
    /// Stream ID this request applies to.
    pub stream_id: u64,
    /// The new rate per second being requested.
    pub requested_rate: i128,
    /// Ledger timestamp when this request was submitted.
    pub requested_at: u64,
    /// Optional message from the employee (e.g. justification).
    pub message: Option<soroban_sdk::String>,
}

// ---------------------------------------------------------------------------
// PROD-60: Cancel preview (issue #620)
// ---------------------------------------------------------------------------

/// Read-only preview of the amounts that would result from cancelling a stream.
///
/// Returned by [`StreamContract::preview_cancel`] so the employer's UI can
/// display the exact refund and employee claimable before the employer submits
/// the real `cancel_stream` transaction. No state is mutated.
///
/// The fields mirror the data emitted by the `stream_cancelled` event (SC-68):
/// - `claimable_amount` — tokens the employee would receive
/// - `refund_amount`    — tokens returned to the employer
/// - `fee_refund`       — protocol-fee share refunded to the employer for the
///                        unstreamed portion of the deposit (SC-68)
/// - `total_deposit`    — net deposit currently held by the contract (for display)
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct CancelPreview {
    /// Tokens currently claimable by the employee at the preview timestamp.
    pub claimable_amount: i128,
    /// Tokens that would be refunded to the employer (deposit − withdrawn − claimable).
    pub refund_amount: i128,
    /// Protocol-fee share refunded to the employer for the unstreamed portion.
    pub fee_refund: i128,
    /// Net deposit currently held in escrow for this stream.
    pub total_deposit: i128,
}

// ---------------------------------------------------------------------------
// PROD-61: Token-decimal amount formatting (issue #621)
// ---------------------------------------------------------------------------

/// Human-readable representation of a token amount formatted according to the
/// token's registered decimal count (TOK-32).
///
/// Returned by [`StreamContract::format_token_amount`]. The contract reads the
/// token's `decimals()` via SEP-41 and uses it to shift the integer `raw`
/// amount into a string with the correct fractional part.
///
/// | Field       | Meaning                                                  |
/// |-------------|----------------------------------------------------------|
/// | `raw`       | The original integer amount (unchanged)                  |
/// | `decimals`  | Decimal places read from the token metadata              |
/// | `whole`     | Integer part of the formatted amount (before the period) |
/// | `fractional`| Fractional part as a zero-padded string (e.g. "0070000") |
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct FormattedAmount {
    /// Original integer amount in the token's smallest unit.
    pub raw: i128,
    /// Number of decimal places for this token (from token metadata).
    pub decimals: u32,
    /// Whole part of the amount (raw / 10^decimals).
    pub whole: i128,
    /// Fractional remainder as a zero-left-padded value (raw % 10^decimals).
    pub fractional: i128,
}

// ---------------------------------------------------------------------------
// PROD-62: Printable payslip generation (issue #622)
// ---------------------------------------------------------------------------

/// A single payslip record for one stream over a specified time period.
///
/// Returned by [`StreamContract::generate_payslip`]. The contract computes
/// accrued tokens over `[period_start, period_end]` using the same per-second
/// rate logic as `claimable_amount`. Access is restricted to the employer and
/// the current receipt holder.
///
/// All amounts are in the token's smallest unit. Use [`FormattedAmount`]
/// (via `format_token_amount`) for display-ready strings.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct Payslip {
    /// Stream identifier.
    pub stream_id: u64,
    /// Address of the employer (payer).
    pub employer: Address,
    /// Address of the receipt holder (payee).
    pub employee: Address,
    /// Token contract address.
    pub token: Address,
    /// Start of the period covered by this payslip (Unix seconds).
    pub period_start: u64,
    /// End of the period covered by this payslip (Unix seconds).
    pub period_end: u64,
    /// Tokens accrued during [period_start, period_end].
    pub accrued: i128,
    /// Cumulative total withdrawn from the stream as of `period_end`.
    pub total_withdrawn: i128,
    /// Rate per second active at `period_start`.
    pub rate_per_second: i128,
}

// ---------------------------------------------------------------------------
// PROD-63: One-time bonus (issue #623)
// ---------------------------------------------------------------------------

/// E045: pay_bonus amount must be positive.
pub const ERR_BONUS_AMOUNT_ZERO: &str = "E045: bonus amount must be positive";

/// E046: pay_bonus token must match the stream token.
pub const ERR_BONUS_TOKEN_MISMATCH: &str = "E046: bonus token must match the stream token";
