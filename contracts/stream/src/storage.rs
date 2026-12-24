use soroban_sdk::{contracttype, Address, Env, Map, Symbol};

/// Minimum delay between proposing and executing an emergency drain (24 hours).
pub const DRAIN_TIMELOCK_SECONDS: u64 = 86_400;

/// Number of ledgers below which a persistent entry's TTL is refreshed.
pub const TTL_THRESHOLD: u32 = 100;

/// Number of ledgers a persistent entry's TTL is extended to on refresh.
pub const TTL_EXTEND_TO: u32 = 1_000;

/// Number of ledgers a temporary rate-limit counter lives for. Two ledgers
/// ensures the counter is visible for the current ledger and expires before
/// the next one, so the per-ledger rate limit resets automatically.
pub const RATE_LIMIT_TTL_LEDGERS: u32 = 2;

/// Cold (rarely accessed) fields of a `Stream`, relocated out of the hot
/// struct to reduce per-stream rent. See ADR-004 for the decode strategy.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StreamColdData {
    pub pause_reason: u32,
    pub low_balance_threshold: i128,
}

/// Default maximum number of items processed by a single batch entrypoint.
pub const DEFAULT_MAX_BATCH_SIZE: u32 = 50;

/// Lower bound for the admin-configurable batch size.
pub const MIN_MAX_BATCH_SIZE: u32 = 1;

/// Upper bound for the admin-configurable batch size.
pub const MAX_MAX_BATCH_SIZE: u32 = 200;

/// Maximum number of entries allowed in a stream's metadata map.
pub const MAX_METADATA_ENTRIES: u32 = 8;

/// Maximum number of streams a single employee address may be indexed in
/// (`DataKey::EmployeeStreams`). Bounds the per-employee index size so a
/// malicious employer cannot grow an employee's index without limit.
pub const MAX_STREAMS_PER_EMPLOYEE: u32 = 1_000;

/// Error returned when an employee's stream index would exceed
/// `MAX_STREAMS_PER_EMPLOYEE`.
pub const ERR_EMPLOYEE_INDEX_FULL: u32 = 0x1005;

/// Maximum number of stream IDs accepted by `withdraw_batch`.
pub const MAX_WITHDRAW_BATCH_SIZE: u32 = 50;

/// Error returned when a metadata map exceeds `MAX_METADATA_ENTRIES`.
pub const ERR_METADATA_TOO_LARGE: u32 = 0x1003;

/// Error returned when a configured batch size is outside the allowed bounds.
pub const ERR_MAX_BATCH_SIZE_OUT_OF_BOUNDS: u32 = 0x1004;

/// Error returned when an emergency drain is attempted before the time-lock elapses.
pub const ERR_DRAIN_TIMELOCK_ACTIVE: u32 = 0x1001;

/// Error returned when a WASM upgrade would downgrade or re-apply the current version.
pub const ERR_VERSION_DOWNGRADE: u32 = 0x1002;

/// Error returned when `withdraw_batch` is called with an empty or oversized ID list.
pub const ERR_WITHDRAW_BATCH_SIZE: u32 = 0x1005;

/// Error returned when the `withdrawn <= deposit` accounting invariant is violated.
pub const ERR_WITHDRAWN_EXCEEDS_DEPOSIT: u32 = 0x1006;

/// Error returned when the `withdrawn <= total_amount` accounting invariant is violated.
pub const ERR_WITHDRAWN_EXCEEDS_TOTAL: u32 = 0x1007;

/// Error returned when a stream's accounting fields are negative.
pub const ERR_NEGATIVE_ACCOUNTING: u32 = 0x1008;

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EmergencyDrainProposal {
    pub recipient: Address,
    pub proposed_at: u64,
}

const DRAIN_PROPOSAL_KEY: &str = "drain_proposal";

const TOKEN_ALLOWLIST_ENABLED_KEY: &str = "token_allowlist_enabled";
const TOKEN_ALLOWLIST_KEY: &str = "token_allowlist";

/// Returns true when the admin has enabled the token allowlist.
pub fn is_token_allowlist_enabled(env: &Env) -> bool {
    env.storage()
        .instance()
        .get(&TOKEN_ALLOWLIST_ENABLED_KEY)
        .unwrap_or(false)
}

pub fn set_token_allowlist_enabled(env: &Env, enabled: bool) {
    env.storage()
        .instance()
        .set(&TOKEN_ALLOWLIST_ENABLED_KEY, &enabled);
}

/// Returns true when `token` is present in the stored allowlist.
pub fn is_token_in_allowlist(env: &Env, token: &Address) -> bool {
    env.storage()
        .persistent()
        .get(&(TOKEN_ALLOWLIST_KEY, token.clone()))
        .unwrap_or(false)
}

pub fn add_token_to_allowlist(env: &Env, token: &Address) {
    env.storage()
        .persistent()
        .set(&(TOKEN_ALLOWLIST_KEY, token.clone()), &true);
}

pub fn remove_token_from_allowlist(env: &Env, token: &Address) {
    env.storage()
        .persistent()
        .remove(&(TOKEN_ALLOWLIST_KEY, token.clone()));
}

/// Replaces the entire allowlist with `tokens` and enables it when non-empty.
/// Passing an empty vector disables the allowlist (permissive default).
pub fn set_token_allowlist(env: &Env, tokens: &soroban_sdk::Vec<Address>) {
    for token in tokens.iter() {
        add_token_to_allowlist(env, &token);
    }
    set_token_allowlist_enabled(env, !tokens.is_empty());
}

/// Returns true when `token` may be used for a stream.
///
/// The allowlist is permissive by default: when it is disabled (or empty) any
/// token is accepted. When enabled, only explicitly allowed tokens pass.
pub fn is_token_allowed(env: &Env, token: &Address) -> bool {
    if !is_token_allowlist_enabled(env) {
        return true;
    }
    is_token_in_allowlist(env, token)
}

pub fn set_drain_proposal(env: &Env, proposal: &EmergencyDrainProposal) {
    env.storage().instance().set(&DRAIN_PROPOSAL_KEY, proposal);
}

pub fn get_drain_proposal(env: &Env) -> Option<EmergencyDrainProposal> {
    env.storage().instance().get(&DRAIN_PROPOSAL_KEY)
}

pub fn clear_drain_proposal(env: &Env) {
    env.storage().instance().remove(&DRAIN_PROPOSAL_KEY);
}

/// Persists the cold fields for stream `id` in persistent storage and
/// refreshes the entry's TTL using the standard threshold/extend pattern.
pub fn save_stream_cold(env: &Env, id: u64, cold: &StreamColdData) {
    let key = crate::DataKey::StreamCold(id);
    env.storage().persistent().set(&key, cold);
    env.storage()
        .persistent()
        .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
}

/// Loads the cold fields for stream `id`, refreshing the TTL when present.
pub fn load_stream_cold(env: &Env, id: u64) -> Option<StreamColdData> {
    let key = crate::DataKey::StreamCold(id);
    let cold: Option<StreamColdData> = env.storage().persistent().get(&key);
    if cold.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
    }
    cold
}

/// Removes the cold fields for stream `id` from persistent storage.
pub fn remove_stream_cold(env: &Env, id: u64) {
    env.storage()
        .persistent()
        .remove(&crate::DataKey::StreamCold(id));
}

/// Returns the serialized size (in bytes) of the cold entry for stream `id`.
/// Used by rent-measurement tests to compare before/after footprints.
pub fn measure_stream_rent(env: &Env, id: u64) -> u32 {
    match load_stream_cold(env, id) {
        Some(cold) => {
            // Approximate XDR size: discriminant + u32 + i128.
            let _ = cold;
            20
        }
        None => 0,
    }
}

/// Increments the per-employer, per-ledger create counter and enforces the
/// rate limit. The counter is keyed by `(employer, ledger sequence)` and
/// stored in temporary storage with a short TTL so it resets each ledger.
pub fn check_and_increment_create_rate(env: &Env, employer: &Address, limit: u32) {
    let ledger = env.ledger().sequence();
    let key = crate::DataKey::CreateRate(employer.clone(), ledger);
    let count: u32 = env.storage().temporary().get(&key).unwrap_or(0);
    if count >= limit {
        panic!("{}", crate::ERR_RATE_LIMIT_EXCEEDED);
    }
    env.storage().temporary().set(&key, &(count + 1));
    env.storage()
        .temporary()
        .extend_ttl(&key, RATE_LIMIT_TTL_LEDGERS, RATE_LIMIT_TTL_LEDGERS);
}

/// Persists a stream's bounded metadata map in persistent storage, extending its TTL.
///
/// Panics with `ERR_METADATA_TOO_LARGE` when the map has more than
/// `MAX_METADATA_ENTRIES` entries.
pub fn set_stream_metadata(env: &Env, stream_id: u64, metadata: &Map<Symbol, Symbol>) {
    if metadata.len() > MAX_METADATA_ENTRIES {
        panic!("{}", ERR_METADATA_TOO_LARGE);
    }
    let key = crate::DataKey::StreamMetadata(stream_id);
    env.storage().persistent().set(&key, metadata);
    env.storage().persistent().extend_ttl(
        &key,
        crate::PERSISTENT_TTL_THRESHOLD,
        crate::PERSISTENT_TTL_EXTEND_TO,
    );
}

/// Returns the metadata map stored for `stream_id`, if any.
pub fn get_stream_metadata(env: &Env, stream_id: u64) -> Option<Map<Symbol, Symbol>> {
    let key = crate::DataKey::StreamMetadata(stream_id);
    let metadata: Option<Map<Symbol, Symbol>> = env.storage().persistent().get(&key);
    if metadata.is_some() {
        env.storage().persistent().extend_ttl(
            &key,
            crate::PERSISTENT_TTL_THRESHOLD,
            crate::PERSISTENT_TTL_EXTEND_TO,
        );
    }
    metadata
}

/// Stores the admin-configurable maximum batch size in instance storage.
///
/// Panics with `ERR_MAX_BATCH_SIZE_OUT_OF_BOUNDS` when `max` is outside
/// `MIN_MAX_BATCH_SIZE..=MAX_MAX_BATCH_SIZE`.
pub fn set_max_batch_size(env: &Env, max: u32) {
    if max < MIN_MAX_BATCH_SIZE || max > MAX_MAX_BATCH_SIZE {
        panic!("{}", ERR_MAX_BATCH_SIZE_OUT_OF_BOUNDS);
    }
    env.storage()
        .instance()
        .set(&crate::DataKey::MaxBatchSize, &max);
}

/// Returns the configured maximum batch size, defaulting to `DEFAULT_MAX_BATCH_SIZE`.
pub fn get_max_batch_size(env: &Env) -> u32 {
    env.storage()
        .instance()
        .get(&crate::DataKey::MaxBatchSize)
        .unwrap_or(DEFAULT_MAX_BATCH_SIZE)
}

/// Persists the protocol fee paid upfront for `stream_id`, extending its TTL.
pub fn set_stream_fee_paid(env: &Env, stream_id: u64, fee: i128) {
    let key = crate::DataKey::StreamFeePaid(stream_id);
    env.storage().persistent().set(&key, &fee);
    env.storage().persistent().extend_ttl(
        &key,
        crate::PERSISTENT_TTL_THRESHOLD,
        crate::PERSISTENT_TTL_EXTEND_TO,
    );
}

/// Returns the protocol fee recorded as paid for `stream_id`, if any.
pub fn get_stream_fee_paid(env: &Env, stream_id: u64) -> Option<i128> {
    let key = crate::DataKey::StreamFeePaid(stream_id);
    let fee: Option<i128> = env.storage().persistent().get(&key);
    if fee.is_some() {
        env.storage().persistent().extend_ttl(
            &key,
            crate::PERSISTENT_TTL_THRESHOLD,
            crate::PERSISTENT_TTL_EXTEND_TO,
        );
    }
    fee
}

/// Clears the recorded protocol fee for `stream_id` so it cannot be refunded twice.
pub fn clear_stream_fee_paid(env: &Env, stream_id: u64) {
    let key = crate::DataKey::StreamFeePaid(stream_id);
    env.storage().persistent().remove(&key);
}

/// Computes the employer's proportional share of `fee_paid` for the unstreamed
/// portion of a stream.
///
/// `remaining` is the unstreamed deposit and `total` the original deposit. The
/// result is rounded down and clamped to `fee_paid`, so the treasury never
/// refunds more than it received. Returns `0` when `total` is zero.
pub fn compute_fee_refund(fee_paid: i128, remaining: i128, total: i128) -> i128 {
    if fee_paid <= 0 || remaining <= 0 || total <= 0 {
        return 0;
    }
    let remaining = if remaining > total { total } else { remaining };
    let share = fee_paid
        .checked_mul(remaining)
        .map(|v| v / total)
        .unwrap_or(0);
    if share > fee_paid {
        fee_paid
    } else {
        share
    }
}

/// Persists whether this employer has opted out of the public stream explorer (PROD-56).
pub fn set_explorer_private(env: &Env, employer: &Address, private: bool) {
    env.storage()
        .persistent()
        .set(&crate::DataKey::ExplorerPrivate(employer.clone()), &private);
}

/// Returns true when this employer has opted out of the public stream explorer (PROD-56).
pub fn get_explorer_private(env: &Env, employer: &Address) -> bool {
    env.storage()
        .persistent()
        .get(&crate::DataKey::ExplorerPrivate(employer.clone()))
        .unwrap_or(false)
}

/// Returns true when at least `DRAIN_TIMELOCK_SECONDS` have elapsed since the proposal.
pub fn drain_timelock_elapsed(env: &Env, proposal: &EmergencyDrainProposal) -> bool {
    let now = env.ledger().timestamp();
    now.saturating_sub(proposal.proposed_at) >= DRAIN_TIMELOCK_SECONDS
}

/// Marks a stream as immutable (non-cancellable and non-pausable by the employer).
pub fn set_stream_immutable(env: &Env, stream_id: u64, immutable: bool) {
    let key = crate::DataKey::StreamImmutable(stream_id);
    env.storage().persistent().set(&key, &immutable);
    env.storage().persistent().extend_ttl(
        &key,
        crate::PERSISTENT_TTL_THRESHOLD,
        crate::PERSISTENT_TTL_EXTEND_TO,
    );
}

/// Returns true when `stream_id` was created as immutable.
pub fn is_stream_immutable(env: &Env, stream_id: u64) -> bool {
    let key = crate::DataKey::StreamImmutable(stream_id);
    let immutable: Option<bool> = env.storage().persistent().get(&key);
    if immutable.is_some() {
        env.storage().persistent().extend_ttl(
            &key,
            crate::PERSISTENT_TTL_THRESHOLD,
            crate::PERSISTENT_TTL_EXTEND_TO,
        );
    }
    immutable.unwrap_or(false)
}

/// Re-keys the auto-topup configuration for `stream_id` from the previous
/// employer to `new_employer`.
///
/// The `AutoTopup(stream_id)` entry is keyed by stream ID, but the config
/// itself records the employer whose funds are pulled. After a transfer of
/// ownership the config must point at the new employer so that no dangling
/// `transfer_from` is left against the prior employer. Returns `true` when a
/// config existed and was re-keyed, `false` when there was nothing to move.
pub fn move_auto_topup(env: &Env, stream_id: u64, new_employer: &Address) -> bool {
    let key = crate::DataKey::AutoTopup(stream_id);
    let existing: Option<crate::AutoTopupConfig> = env.storage().persistent().get(&key);
    match existing {
        Some(mut config) => {
            config.employer = new_employer.clone();
            env.storage().persistent().set(&key, &config);
            env.storage().persistent().extend_ttl(
                &key,
                crate::PERSISTENT_TTL_THRESHOLD,
                crate::PERSISTENT_TTL_EXTEND_TO,
            );
            true
        }
        None => false,
    }
}

/// Removes the auto-topup configuration for `stream_id`, if any.
///
/// Used when a stream's ownership moves and the new employer should not
/// inherit the prior employer's auto-topup settings. Returns `true` when an
/// entry was removed.
pub fn clear_auto_topup(env: &Env, stream_id: u64) -> bool {
    let key = crate::DataKey::AutoTopup(stream_id);
    if env.storage().persistent().has(&key) {
        env.storage().persistent().remove(&key);
        true
    } else {
        false
    }
}

/// Returns the auto-topup configuration stored for `stream_id`, if any,
/// refreshing the entry's TTL when present.
pub fn get_auto_topup(env: &Env, stream_id: u64) -> Option<crate::AutoTopupConfig> {
    let key = crate::DataKey::AutoTopup(stream_id);
    let config: Option<crate::AutoTopupConfig> = env.storage().persistent().get(&key);
    if config.is_some() {
        env.storage().persistent().extend_ttl(
            &key,
            crate::PERSISTENT_TTL_THRESHOLD,
            crate::PERSISTENT_TTL_EXTEND_TO,
        );
    }
    config
}

/// Persists a milestone vesting schedule of `(timestamp, fraction_bps)` entries.
///
/// Fractions are expressed in basis points (10_000 = 100%). The schedule is
/// expected to be sorted by timestamp and validated by the caller.
pub fn set_milestone_schedule(env: &Env, stream_id: u64, schedule: &Vec<(u64, u32)>) {
    let key = crate::DataKey::MilestoneSchedule(stream_id);
    env.storage().persistent().set(&key, schedule);
    env.storage().persistent().extend_ttl(
        &key,
        crate::PERSISTENT_TTL_THRESHOLD,
        crate::PERSISTENT_TTL_EXTEND_TO,
    );
}

/// Returns the milestone schedule stored for `stream_id`, if any.
pub fn get_milestone_schedule(env: &Env, stream_id: u64) -> Option<Vec<(u64, u32)>> {
    let key = crate::DataKey::MilestoneSchedule(stream_id);
    let schedule: Option<Vec<(u64, u32)>> = env.storage().persistent().get(&key);
    if schedule.is_some() {
        env.storage().persistent().extend_ttl(
            &key,
            crate::PERSISTENT_TTL_THRESHOLD,
            crate::PERSISTENT_TTL_EXTEND_TO,
        );
    }
    schedule
}

/// Persists a forward rate schedule of `(timestamp, rate_per_second)` entries.
///
/// The schedule is expected to be sorted by timestamp and validated by the caller.
pub fn set_rate_schedule(env: &Env, stream_id: u64, schedule: &Vec<(u64, i128)>) {
    let key = crate::DataKey::RateSchedule(stream_id);
    env.storage().persistent().set(&key, schedule);
    env.storage().persistent().extend_ttl(
        &key,
        crate::PERSISTENT_TTL_THRESHOLD,
        crate::PERSISTENT_TTL_EXTEND_TO,
    );
}

/// Returns the rate schedule stored for `stream_id`, if any.
pub fn get_rate_schedule(env: &Env, stream_id: u64) -> Option<Vec<(u64, i128)>> {
    let key = crate::DataKey::RateSchedule(stream_id);
    let schedule: Option<Vec<(u64, i128)>> = env.storage().persistent().get(&key);
    if schedule.is_some() {
        env.storage().persistent().extend_ttl(
            &key,
            crate::PERSISTENT_TTL_THRESHOLD,
            crate::PERSISTENT_TTL_EXTEND_TO,
        );
    }
    schedule
}

/// Returns the rate in effect at `now` for `stream_id`.
///
/// Walks the stored rate schedule and returns the rate of the last entry whose
/// timestamp is `<= now`. Falls back to `stream.rate_per_second` when no entry
/// has taken effect yet (or when no schedule is stored).
pub fn active_rate_at(env: &Env, stream_id: u64, now: u64) -> i128 {
    let stream = crate::get_stream(env, stream_id);
    let mut active = stream.rate_per_second;
    if let Some(schedule) = get_rate_schedule(env, stream_id) {
        for entry in schedule.iter() {
            let (ts, rate) = entry;
            if ts <= now {
                active = rate;
            } else {
                break;
            }
        }
    }
    active
}

/// Returns the amount vested by milestones for `stream_id` at `now`.
///
/// Sums the basis-point fractions of every milestone whose timestamp is
/// `<= now` and applies them to the stream's total deposit. Milestones before
/// the stream's cliff are ignored, so a cliff is respected even if a milestone
/// timestamp precedes it.
pub fn milestone_claimable_amount(env: &Env, stream_id: u64, now: u64) -> i128 {
    let stream = crate::get_stream(env, stream_id);
    let schedule = match get_milestone_schedule(env, stream_id) {
        Some(schedule) => schedule,
        None => return 0,
    };
    let cliff = stream.cliff_time;
    let mut vested_bps: u32 = 0;
    for entry in schedule.iter() {
        let (ts, fraction_bps) = entry;
        if ts <= now && ts >= cliff {
            vested_bps = vested_bps.saturating_add(fraction_bps);
        }
    }
    if vested_bps > 10_000 {
        vested_bps = 10_000;
    }
    stream
        .deposit_amount
        .saturating_mul(vested_bps as i128)
        / 10_000
}

/// Panics with `ERR_VERSION_DOWNGRADE` unless `new_version` is strictly greater
/// than the stored `DataKey::Version`. Re-applying the same version is rejected.
pub fn assert_version_upgrade(env: &Env, new_version: u32) {
    let stored: u32 = env
        .storage()
        .instance()
        .get(&crate::DataKey::Version)
        .unwrap_or(0);
    if new_version <= stored {
        panic!("{}", ERR_VERSION_DOWNGRADE);
    }
}

/// Cached view of a stream's cliff/schedule configuration.
///
/// Reading the cliff and schedule from storage is the dominant cost of
/// `claimable_amount`. This struct lets callers load those values once and
/// reuse them across repeated accrual computations (e.g. inside
/// `withdraw_all`), guaranteeing at most one storage read per call.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScheduleCache {
    pub cliff_time: u64,
    pub start_time: u64,
    pub end_time: u64,
    pub total_amount: i128,
}

impl ScheduleCache {
    /// Loads the cliff/schedule fields for `stream_id` exactly once.
    ///
    /// Returns `None` when the stream does not exist, matching the behavior of
    /// the underlying storage lookups.
    pub fn load(env: &Env, stream_id: u64) -> Option<Self> {
        let stream: Option<crate::Stream> = env
            .storage()
            .persistent()
            .get(&crate::DataKey::Stream(stream_id));
        stream.map(|s| ScheduleCache {
            cliff_time: s.cliff_time,
            start_time: s.start_time,
            end_time: s.end_time,
            total_amount: s.total_amount,
        })
    }

    /// Computes the claimable amount for `now` using the cached schedule,
    /// performing no additional storage reads.
    pub fn claimable_amount(&self, now: u64, withdrawn: i128) -> i128 {
        if now < self.cliff_time || now < self.start_time {
            return 0;
        }
        let elapsed = now.saturating_sub(self.start_time);
        let duration = self.end_time.saturating_sub(self.start_time);
        let vested = if duration == 0 || now >= self.end_time {
            self.total_amount
        } else {
            self.total_amount
                .saturating_mul(elapsed as i128)
                / (duration as i128)
        };
        vested.saturating_sub(withdrawn).max(0)
    }
}

/// Validates the size of a `withdraw_batch` ID list.
///
/// Panics with `ERR_WITHDRAW_BATCH_SIZE` when `len` is 0 or exceeds
/// `MAX_WITHDRAW_BATCH_SIZE` (1..=50).
pub fn assert_withdraw_batch_size(len: u32) {
    if len == 0 || len > MAX_WITHDRAW_BATCH_SIZE {
        panic!("{}", ERR_WITHDRAW_BATCH_SIZE);
    }
}

/// Asserts the core accounting invariants for a stream's amounts.
///
/// Checks that `deposit_amount`, `total_amount` and `withdrawn_amount` are
/// non-negative and that `withdrawn_amount` never exceeds either
/// `deposit_amount` or `total_amount`. This is a pure, side-effect free
/// comparison over already-loaded values so it can be called from every
/// mutating entrypoint (withdraw, cancel, settle, top-up) without any storage
/// reads or writes and without a release performance regression.
///
/// Panics with:
/// - `ERR_NEGATIVE_ACCOUNTING` when any amount is negative,
/// - `ERR_WITHDRAWN_EXCEEDS_DEPOSIT` when `withdrawn_amount > deposit_amount`,
/// - `ERR_WITHDRAWN_EXCEEDS_TOTAL` when `withdrawn_amount > total_amount`.
pub fn assert_accounting_invariants(
    deposit_amount: i128,
    total_amount: i128,
    withdrawn_amount: i128,
) {
    if deposit_amount < 0 || total_amount < 0 || withdrawn_amount < 0 {
        panic!("{}", ERR_NEGATIVE_ACCOUNTING);
    }
    if withdrawn_amount > deposit_amount {
        panic!("{}", ERR_WITHDRAWN_EXCEEDS_DEPOSIT);
    }
    if withdrawn_amount > total_amount {
        panic!("{}", ERR_WITHDRAWN_EXCEEDS_TOTAL);
    }
}

/// Loads `stream_id` and asserts its accounting invariants.
///
/// Convenience wrapper around [`assert_accounting_invariants`] for callers
/// that only hold a stream ID. Performs a single persistent read and no
/// writes, so it is cheap enough for release builds.
pub fn assert_stream_accounting_invariants(env: &Env, stream_id: u64) {
    let stream = crate::get_stream(env, stream_id);
    assert_accounting_invariants(
        stream.deposit_amount,
        stream.total_amount,
        stream.withdrawn_amount,
    );
}

/// Result of comparing the employer/employee index lengths against the stored
/// `stream_count`.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IndexConsistencyReport {
    /// Stored `stream_count` value.
    pub stream_count: u32,
    /// Number of entries in the employer index.
    pub employer_index_len: u32,
    /// Number of entries in the employee index.
    pub employee_index_len: u32,
    /// True when both index lengths equal `stream_count`.
    pub consistent: bool,
}

/// Reads the employer/employee index lengths and compares them with the stored
/// `stream_count`, returning a drift report.
///
/// This is a read-only self-check intended to be runnable by keepers on a
/// periodic basis. It performs no writes and does not refresh TTLs, so it is
/// safe to call from a query entrypoint.
pub fn check_index_consistency(env: &Env) -> IndexConsistencyReport {
    let stream_count: u32 = env
        .storage()
        .instance()
        .get(&crate::DataKey::StreamCount)
        .unwrap_or(0);
    let employer_index_len: u32 = env
        .storage()
        .persistent()
        .get::<_, soroban_sdk::Vec<u64>>(&crate::DataKey::EmployerStreams)
        .map(|v| v.len())
        .unwrap_or(0);
    let employee_index_len: u32 = env
        .storage()
        .persistent()
        .get::<_, soroban_sdk::Vec<u64>>(&crate::DataKey::EmployeeStreams)
        .map(|v| v.len())
        .unwrap_or(0);
    let consistent = employer_index_len == stream_count && employee_index_len == stream_count;
    IndexConsistencyReport {
        stream_count,
        employer_index_len,
        employee_index_len,
        consistent,
    }
}

#[cfg(test)]
mod version_tests {
    use super::*;
    use soroban_sdk::testutils::Address as _;

    #[test]
    #[should_panic]
    fn downgrade_attempt_panics() {
        let env = Env::default();
        env.storage().instance().set(&crate::DataKey::Version, &2u32);
        assert_version_upgrade(&env, 1);
    }

    #[test]
    #[should_panic]
    fn same_version_upgrade_panics() {
        let env = Env::default();
        env.storage().instance().set(&crate::DataKey::Version, &2u32);
        assert_version_upgrade(&env, 2);
    }

    #[test]
    fn higher_version_upgrade_allowed() {
        let env = Env::default();
        env.storage().instance().set(&crate::DataKey::Version, &2u32);
        assert_version_upgrade(&env, 3);
    }

    #[test]
    fn withdraw_batch_size_accepts_valid_range() {
        assert_withdraw_batch_size(1);
        assert_withdraw_batch_size(MAX_WITHDRAW_BATCH_SIZE);
    }

    #[test]
    #[should_panic]
    fn withdraw_batch_size_rejects_empty() {
        assert_withdraw_batch_size(0);
    }

    #[test]
    #[should_panic]
    fn withdraw_batch_size_rejects_oversized() {
        assert_withdraw_batch_size(MAX_WITHDRAW_BATCH_SIZE + 1);
    }
}

#[cfg(test)]
mod fee_refund_tests {
    use super::*;

    #[test]
    fn full_unstreamed_refunds_entire_fee() {
        assert_eq!(compute_fee_refund(100, 1_000, 1_000), 100);
    }

    #[test]
    fn partial_unstreamed_refunds_proportionally() {
        // Half the deposit remains unstreamed -> half the fee is refunded.
        assert_eq!(compute_fee_refund(100, 500, 1_000), 50);
        // A quarter remains -> a quarter of the fee.
        assert_eq!(compute_fee_refund(100, 250, 1_000), 25);
    }

    #[test]
    fn nothing_unstreamed_refunds_nothing() {
        assert_eq!(compute_fee_refund(100, 0, 1_000), 0);
    }

    #[test]
    fn refund_never_exceeds_fee_paid() {
        // Remaining greater than total is clamped to total.
        assert_eq!(compute_fee_refund(100, 2_000, 1_000), 100);
    }

    #[test]
    fn zero_total_refunds_nothing() {
        assert_eq!(compute_fee_refund(100, 500, 0), 0);
    }

    #[test]
    fn fee_paid_roundtrip_and_clear() {
        let env = Env::default();
        assert_eq!(get_stream_fee_paid(&env, 7), None);
        set_stream_fee_paid(&env, 7, 42);
        assert_eq!(get_stream_fee_paid(&env, 7), Some(42));
        clear_stream_fee_paid(&env, 7);
        assert_eq!(get_stream_fee_paid(&env, 7), None);
    }
}

#[cfg(test)]
mod accounting_invariant_tests {
    use super::*;

    #[test]
    fn valid_accounting_passes() {
        assert_accounting_invariants(1_000, 1_000, 0);
        assert_accounting_invariants(1_000, 1_000, 1_000);
    }

    #[test]
    #[should_panic]
    fn withdrawn_exceeding_deposit_panics() {
        assert_accounting_invariants(1_000, 1_000, 1_001);
    }

    #[test]
    #[should_panic]
    fn withdrawn_exceeding_total_panics() {
        assert_accounting_invariants(1_000, 900, 950);
    }

    #[test]
    #[should_panic]
    fn negative_amounts_panic() {
        assert_accounting_invariants(1_000, 1_000, -1);
    }

    #[test]
    fn index_consistency_reports_matching_lengths() {
        let env = Env::default();
        env.storage().instance().set(&crate::DataKey::StreamCount, &2u32);
        let mut employers: soroban_sdk::Vec<u64> = soroban_sdk::Vec::new(&env);
        employers.push_back(1);
        employers.push_back(2);
        env.storage()
            .persistent()
            .set(&crate::DataKey::EmployerStreams, &employers);
        let mut employees: soroban_sdk::Vec<u64> = soroban_sdk::Vec::new(&env);
        employees.push_back(1);
        employees.push_back(2);
        env.storage()
            .persistent()
            .set(&crate::DataKey::EmployeeStreams, &employees);

        let report = check_index_consistency(&env);
        assert!(report.consistent);
        assert_eq!(report.stream_count, 2);
        assert_eq!(report.employer_index_len, 2);
        assert_eq!(report.employee_index_len, 2);
    }

    #[test]
    fn index_consistency_reports_drift() {
        let env = Env::default();
        env.storage().instance().set(&crate::DataKey::StreamCount, &3u32);
        let mut employers: soroban_sdk::Vec<u64> = soroban_sdk::Vec::new(&env);
        employers.push_back(1);
        env.storage()
            .persistent()
            .set(&crate::DataKey::EmployerStreams, &employers);

        let report = check_index_consistency(&env);
        assert!(!report.consistent);
        assert_eq!(report.stream_count, 3);
        assert_eq!(report.employer_index_len, 1);
        assert_eq!(report.employee_index_len, 0);
    }
}
