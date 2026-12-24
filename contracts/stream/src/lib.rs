// SPDX-License-Identifier: Apache-2.0

//! PayStream salary-streaming contract: employers lock tokens that accrue to
//! employees per second and can be withdrawn at any time.

#![no_std]
// `missing_docs` is denied per module (storage, validate, utils) rather than
// crate-wide: since soroban-sdk 28 the `#[contract]` / `#[contracttype]`
// macros emit undocumented public items into the crate root and `types`,
// which no attribute can reach. Hand-written items there are still documented.

mod events;
/// Persistent storage helpers and stream accounting calculations.
pub mod storage;
/// Public contract data types, storage keys, and error constants.
pub mod types;
/// Network helpers such as the native XLM SAC address.
pub mod utils;
/// Input validation shared by the stream entrypoints.
pub mod validate;

#[cfg(test)]
mod test;

use soroban_sdk::{contract, contractimpl, token, Address, BytesN, Env, Map, Symbol, Vec};

/// Compile-time contract version.  Increment this constant with every
/// WASM upgrade so that `migrate` stamps the new version into instance
/// storage and `version()` can be queried off-chain.
pub const CONTRACT_VERSION: u32 = 1;

/// Version stamp for the emitted event schema (SC-90).
///
/// Indexers read this value (via [`StreamContract::contract_event_version`])
/// to detect which event schema the running WASM emits, so a future schema
/// change can be handled without a full resync. Bump this constant whenever
/// the shape of any emitted event changes.
pub const CONTRACT_EVENT_VERSION: u32 = 1;

/// Maximum number of streams backfilled per `migrate` call (SC-94).
pub const MIGRATE_BATCH_SIZE: u32 = 50;

/// Maximum page size returned by `get_streams_by_employer_and_token` (SC-110).
pub const MAX_QUERY_PAGE_SIZE: u32 = 50;

fn get_contract_event_version(env: &Env) -> u32 {
    env.storage()
        .instance()
        .get(&DataKey::ContractEventVersion)
        .unwrap_or(0)
}

fn set_contract_event_version(env: &Env, version: u32) {
    env.storage()
        .instance()
        .set(&DataKey::ContractEventVersion, &version);
}

fn get_migrate_version(env: &Env) -> u32 {
    env.storage()
        .instance()
        .get(&DataKey::MigrateVersion)
        .unwrap_or(0)
}

fn set_migrate_version(env: &Env, version: u32) {
    env.storage()
        .instance()
        .set(&DataKey::MigrateVersion, &version);
}
use storage::{
    set_protocol_fee,
    check_and_increment_create_rate, get_stream_ended_at, load_stream_any, set_split_beneficiaries,
    get_split_beneficiaries,
    ARCHIVE_WAIT_PERIOD, GRACE_PERIOD, SECONDS_PER_DAY, get_linear_vest_schedule, get_protocol_fee, get_stream_type, linear_vest_claimable_amount, set_linear_vest_schedule, set_stream_ended_at, set_max_creates_per_ledger as store_max_creates,
    accrual_start, active_rate_at, claimable_amount, clear_pending_admin, clear_pending_upgrade,
    consume_admin_nonce, delete_template, get_admin, get_admin_nonce, get_auto_topup,
    get_employee_streams, get_employer_streams, get_max_batch_size, get_min_deposit, get_pending_admin,
    get_pending_admin_nonce, get_pending_upgrade, get_split_beneficiaries, get_stream_cliff, get_stream_metadata, get_streams_in_range,
    get_streams_in_time_range, get_template_ids, get_token_streams, index_employee_stream,
    index_employer_stream, index_stream_by_timestamp, index_token_stream, load_stream,
    load_template, mark_cliff_reached, next_id, receipt_owner, remove_auto_topup,
    remove_employer_stream, save_stream, save_template, set_admin, set_auto_topup, set_max_batch_size, set_min_deposit,
    set_pending_admin, set_pending_admin_nonce, set_pending_upgrade, set_receipt_owner,
    set_stream_cliff, set_stream_metadata, stream_ids_by_employee, stream_ids_by_employer, TIMELOCK_DELAY,
    get_milestone_schedule, set_milestone_schedule, milestone_claimable_amount,
    get_rate_schedule, set_rate_schedule, get_stream_immutable, set_stream_immutable,
};
/// Standard advisory cancellation reasons (SC-100).
///
/// `cancel_stream` accepts an optional `Symbol` reason. These constants define
/// the recommended standard set so that off-chain reporting and indexers see
/// consistent values. They are **advisory only** — the contract performs no
/// validation and records any `Symbol` verbatim. See `docs/events-schema.md`.
pub mod cancel_reason {
    use soroban_sdk::{symbol_short, Symbol};

    /// The employee's role or engagement ended.
    pub fn role_ended() -> Symbol {
        symbol_short!("role_end")
    }
    /// The stream is being cancelled because of a dispute.
    pub fn dispute() -> Symbol {
        symbol_short!("dispute")
    }
    /// The stream was cancelled due to an operational error.
    pub fn error() -> Symbol {
        symbol_short!("error")
    }
    /// Funding for the stream stopped.
    pub fn funding_stopped() -> Symbol {
        symbol_short!("fund_stop")
    }
    /// Both parties agreed to cancel.
    pub fn mutual_agreement() -> Symbol {
        symbol_short!("mutual")
    }
    /// Any other reason not covered by the standard set.
    pub fn other() -> Symbol {
        symbol_short!("other")
    }
}

use types::{
    AutoTopupConfig, CancelPreview, FormattedAmount, Payslip, PendingUpgrade, SplitBeneficiary,
    StreamSummary,
    ERR_ARCHIVE_TOO_EARLY, ERR_BELOW_MIN_DEPOSIT, ERR_BONUS_AMOUNT_ZERO, ERR_INVALID_AUTO_TOPUP, ERR_INVALID_RATE, ERR_NO_AUTO_TOPUP, ERR_NO_PENDING_UPGRADE, ERR_STOP_TIME_PAST, ERR_STOP_TIME_TOO_FAR, ERR_STREAM_NOT_ENDED, ERR_UPGRADE_TIMELOCK_ACTIVE, ERR_ZERO_RATE,
    DataKey, LinearVestSchedule, MAX_STOP_TIME_OFFSET, Stream, StreamParams, StreamStatus, StreamType,
    ERR_ADMIN_NOT_SET, ERR_BAD_PENDING_NONCE,
    ERR_BATCH_TOO_LARGE, ERR_CONTRACT_PAUSED, ERR_EMPTY_PARAMS, ERR_NEW_EMPLOYER_IS_EMPLOYEE, ERR_NOT_ADMIN,
    ERR_INVALID_STOP_TIME, ERR_NOT_EMPLOYEE, ERR_NOT_EMPLOYER, ERR_NOT_PENDING_ADMIN,
    ERR_NO_PENDING_ADMIN, ERR_OVERFLOW,
    ERR_REENTRANT, ERR_STREAM_ALREADY_ENDED, ERR_STREAM_CANCELLED, ERR_STREAM_EXHAUSTED,
    ERR_STREAM_NOT_ACTIVE, ERR_STREAM_NOT_FOUND, ERR_STREAM_NOT_PAUSED, ERR_ZERO_DEPOSIT,
    ERR_NOT_RECEIPT_OWNER, ERR_TEMPLATE_NOT_FOUND,
    ERR_IMMUTABLE_STREAM, ERR_INVALID_MILESTONE_SCHEDULE, ERR_INVALID_RATE_SCHEDULE,
    ERR_INVALID_WITHDRAW_TO,
};
use validate::{
    validate_cliff, validate_create_stream, validate_metadata, validate_rate,
    validate_split_beneficiaries, validate_top_up, validate_milestone_schedule,
    validate_rate_schedule, validate_stop_time_cap, validate_withdraw_to,
};

/// Maximum number of stream IDs returned by [`StreamContract::streams_expiring_before`].
pub const MAX_EXPIRING_RESULTS: u32 = 50;

/// Maximum number of streams an aggregate query will iterate before erroring.
pub const MAX_AGGREGATE_ITERATIONS: u32 = 100;

fn get_paused(env: &Env) -> bool {
    env.storage()
        .instance()
        .get(&DataKey::Paused)
        .unwrap_or(false)
}

fn set_paused(env: &Env, paused: bool) {
    env.storage().instance().set(&DataKey::Paused, &paused);
}

fn protocol_fee_amount(deposit: i128, fee_bps: u32) -> i128 {
    let fee_bps = fee_bps as i128;
    (deposit / 10_000) * fee_bps + ((deposit % 10_000) * fee_bps) / 10_000
}

fn stream_claimable_amount(env: &Env, stream: &Stream, now: u64) -> i128 {
    match get_stream_type(env, stream.id) {
        StreamType::Milestone => {
            let schedule = get_milestone_schedule(env, stream.id).unwrap_or_default();
            milestone_claimable_amount(stream, &schedule, now)
        }
        StreamType::LinearVest => match get_linear_vest_schedule(env, stream.id) {
            Some(schedule) => linear_vest_claimable_amount(stream, &schedule, now),
            None => claimable_amount(stream, now),
        },
        StreamType::Payroll => claimable_amount(stream, now),
    }
}

/// Panics with `ERR_IMMUTABLE_STREAM` when the stream was created immutable.
fn assert_not_immutable(env: &Env, stream_id: u64) {
    assert!(
        !get_stream_immutable(env, stream_id),
        "{}",
        ERR_IMMUTABLE_STREAM
    );
}

fn assert_payroll_stream(env: &Env, stream_id: u64) {
    assert_eq!(
        get_stream_type(env, stream_id),
        StreamType::Payroll,
        "operation not supported for linear vest streams"
    );
}

/// Returns the split beneficiaries for a stream, if it is a split stream.
fn split_beneficiaries(env: &Env, stream_id: u64) -> Option<Vec<SplitBeneficiary>> {
    get_split_beneficiaries(env, stream_id)
}

/// Pays `amount` to the stream's recipients, honouring split beneficiaries
/// when configured. Returns the nominal recipient used for event emission.
fn pay_recipients(env: &Env, stream: &Stream, amount: i128) -> Address {
    let this = env.current_contract_address();
    let token_client = token::Client::new(env, &stream.token);
    let owner = receipt_owner(env, stream);
    match split_beneficiaries(env, stream.id) {
        Some(beneficiaries) => {
            let mut distributed: i128 = 0;
            let count = beneficiaries.len();
            let mut index: u32 = 0;
            for benef in beneficiaries.iter() {
                index += 1;
                let share = if index == count {
                    // Last beneficiary absorbs rounding dust.
                    amount.saturating_sub(distributed)
                } else {
                    amount
                        .checked_mul(benef.basis_points as i128)
                        .expect(ERR_OVERFLOW)
                        / 10_000
                };
                if share > 0 {
                    token_client.transfer(&this, &benef.address, &share);
                    distributed = distributed.checked_add(share).expect(ERR_OVERFLOW);
                }
            }
            owner
        }
        None => {
            token_client.transfer(&this, &owner, &amount);
            owner
        }
    }
}

/// Assert the core accounting invariant `withdrawn <= deposit` (SC-105).
///
/// Also verifies that the currently claimable amount cannot exceed the
/// un-withdrawn remainder (`claimable <= deposit - withdrawn`). This catches
/// accounting drift early — e.g. a double-counted withdrawal or a top-up that
/// failed to credit `deposit` — before it can be exploited.
///
/// The check is compiled in for debug/test builds and for release builds
/// unless the `no-invariants` feature is enabled, so release deployments keep
/// minimal overhead while still failing loudly on corruption.
#[inline]
fn assert_accounting_invariant(env: &Env, stream: &Stream, now: u64) {
    #[cfg(any(debug_assertions, test, not(feature = "no-invariants")))]
    {
        assert!(
            stream.withdrawn <= stream.deposit,
            "invariant violated: withdrawn ({}) > deposit ({})",
            stream.withdrawn,
            stream.deposit
        );
        let claimable = stream_claimable_amount(env, stream, now);
        let remaining = stream.deposit - stream.withdrawn;
        assert!(
            claimable <= remaining,
            "invariant violated: claimable ({}) > deposit - withdrawn ({})",
            claimable,
            remaining
        );
    }
    #[cfg(not(any(debug_assertions, test, not(feature = "no-invariants"))))]
    {
        let _ = (env, stream, now);
    }
}

/// Applies a pre-authorized auto top-up after a withdraw when the stream's
/// remaining balance falls below the configured trigger threshold.
///
/// Uses `transfer_from`, so the employer must have approved the contract as
/// spender. The top-up is skipped (never reverts the withdraw) when the cap is
/// reached, the stream has ended, or allowance/balance is insufficient.
///
/// # Re-entrancy (SC-104)
///
/// `transfer_from` is an external call into a potentially malicious token
/// contract. The stream's `locked` flag is asserted clear before the call and
/// set for the duration of the top-up, so a re-entrant call into any guarded
/// entrypoint (`withdraw`, `withdraw_to`, `settle_stream`, or a nested
/// `maybe_auto_topup`) fails with `ERR_REENTRANT` instead of double-counting
/// `deposit` or `total_topped_up`. The flag is cleared once state is finalised.
fn maybe_auto_topup(env: &Env, stream: &mut Stream, now: u64) {
    let mut config = match get_auto_topup(env, stream.id) {
        Some(c) => c,
        None => return,
    };
    if stream.stop_time > 0 && now >= stream.stop_time {
        return;
    }
    let remaining = stream.deposit.saturating_sub(stream.withdrawn);
    if remaining >= config.trigger_threshold {
        return;
    }
    let headroom = config.max_total.saturating_sub(config.total_topped_up);
    let amount = config.topup_amount.min(headroom);
    if amount <= 0 {
        return;
    }

    // SC-104: guard the top-up path against re-entrancy via token hooks.
    assert!(!stream.locked, "{}", ERR_REENTRANT);
    stream.locked = true;
    save_stream(env, stream);

    let this = env.current_contract_address();
    let token_client = token::Client::new(env, &stream.token);
    if !matches!(
        token_client.try_transfer_from(&this, &stream.employer, &this, &amount),
        Ok(Ok(()))
    ) {
        // Transfer failed: release the guard and leave state untouched.
        stream.locked = false;
        save_stream(env, stream);
        return;
    }

    stream.deposit = stream.deposit.checked_add(amount).expect(ERR_OVERFLOW);
    if stream.status == StreamStatus::Exhausted {
        stream.status = StreamStatus::Active;
    }
    config.total_topped_up = config
        .total_topped_up
        .checked_add(amount)
        .expect(ERR_OVERFLOW);
    set_auto_topup(env, stream.id, &config);
    stream.locked = false;
    save_stream(env, stream);
    assert_accounting_invariant(env, stream, now);
    events::auto_topped_up(env, stream.id, amount, config.total_topped_up);
}

#[contract]
/// PayStream contract entry points.
pub struct StreamContract;

#[contractimpl]
impl StreamContract {
    /// Initialise the contract with an admin address.
    ///
    /// Must be called once after deployment. The `admin` address gains the
    /// ability to pause/unpause the contract, set the minimum deposit, and
    /// perform upgrades.
    ///
    /// Emits a `contract_initialized` event on success so off-chain indexers
    /// can determine when and by whom the contract was initialised without
    /// scanning raw ledger metadata.
    ///
    /// # Parameters
    /// - `admin` — address that becomes the contract admin (requires auth)
    ///
    /// # Errors
    /// - Panics if `admin` auth fails (SDK-enforced; cannot be returned as `Error`)
    /// - [`Error::AlreadyInitialized`] if the contract has already been initialised
    pub fn initialize(env: Env, admin: Address) -> Result<(), Error> {
        // SEC-51: on mainnet the admin must be a multisig account; the
        // signer set and threshold are configured via `set_admin_signers`.
        if env.storage().instance().has(&DataKey::Admin) {
            return Err(Error::AlreadyInitialized);
        }
        admin.require_auth();
        set_admin(&env, &admin);
        set_contract_event_version(&env, CONTRACT_EVENT_VERSION);
        events::contract_initialized(&env, &admin);
        events::contract_event_version_set(&env, CONTRACT_EVENT_VERSION);
    }

    /// Step 1 of two-step admin transfer: current admin proposes a new admin.
    ///
    /// The nominated address must call [`accept_admin`] with the same `nonce`
    /// to complete the transfer. Binding a nonce to the proposal makes the
    /// transfer intent non-replayable: an attacker who observes the proposal
    /// on-chain cannot front-run acceptance without knowing the nonce.
    ///
    /// # Parameters
    /// - `new_admin` — address being nominated as the next admin
    /// - `nonce` — current admin nonce; consumed here for replay protection
    ///   and also stored so `accept_admin` can verify it
    ///
    /// # Errors
    /// - Panics if the current admin auth fails (SDK-enforced)
    /// - [`Error::BadNonce`] (E009) if `nonce` does not match the stored admin nonce
    pub fn propose_admin(env: Env, new_admin: Address, nonce: u64) -> Result<(), Error> {
        let current = get_admin(&env);
        current.require_auth();
        consume_admin_nonce(&env, nonce);
        set_pending_admin(&env, &new_admin);
        set_pending_admin_nonce(&env, nonce);
        Ok(())
    }

    /// Step 2 of two-step admin transfer: proposed admin accepts and becomes admin.
    ///
    /// # Parameters
    /// - `new_admin` — must match the address set by [`propose_admin`] (requires auth)
    /// - `nonce` — must match the nonce stored by [`propose_admin`]
    ///
    /// # Errors
    /// - Panics if `new_admin` auth fails (SDK-enforced)
    /// - [`Error::NoPendingAdmin`] (E010) if there is no pending admin
    /// - [`Error::NotPendingAdmin`] (E011) if `new_admin` does not match the pending admin
    /// - [`Error::BadPendingNonce`] (E024) if `nonce` does not match the nonce stored by propose_admin
    pub fn accept_admin(env: Env, new_admin: Address, nonce: u64) -> Result<(), Error> {
        new_admin.require_auth();
        let pending = get_pending_admin(&env).ok_or(Error::NoPendingAdmin)?;
        if pending != new_admin {
            return Err(Error::NotPendingAdmin);
        }
        let stored_nonce = get_pending_admin_nonce(&env).ok_or(Error::NoPendingAdmin)?;
        if nonce != stored_nonce {
            return Err(Error::BadPendingNonce);
        }
        set_admin(&env, &new_admin);
        clear_pending_admin(&env);
        Ok(())
    }

    /// Admin pauses the entire contract — blocks new streams and withdrawals.
    ///
    /// While paused, `create_stream`, `create_streams_batch`, and `withdraw`
    /// will all panic. Admin operations (top-up, cancel, etc.) remain available.
    ///
    /// # Parameters
    /// - `nonce` — current admin nonce; must match the stored value (replay protection)
    ///
    /// # Errors
    /// - Panics if admin auth fails (SDK-enforced)
    /// - [`Error::BadNonce`] (E009) if `nonce` does not match the stored nonce
    pub fn pause_contract(env: Env, nonce: u64) -> Result<(), Error> {
        let admin = get_admin(&env);
        admin.require_auth();
        consume_admin_nonce(&env, nonce);
        set_paused(&env, true);
        events::contract_paused(&env, true);
        Ok(())
    }

    /// Admin unpauses the contract, restoring normal operation.
    ///
    /// # Parameters
    /// - `nonce` — current admin nonce; must match the stored value (replay protection)
    ///
    /// # Errors
    /// - Panics if admin auth fails (SDK-enforced)
    /// - [`Error::BadNonce`] (E009) if `nonce` does not match the stored nonce
    pub fn unpause_contract(env: Env, nonce: u64) -> Result<(), Error> {
        let admin = get_admin(&env);
        admin.require_auth();
        consume_admin_nonce(&env, nonce);
        set_paused(&env, false);
        events::contract_paused(&env, false);
        Ok(())
    }

    /// Set the minimum deposit enforced on `create_stream`.
    ///
    /// Streams created after this call must have `deposit >= amount`.
    /// Existing streams are unaffected.
    ///
    /// # Parameters
    /// - `admin` — must match the stored admin (requires auth)
    /// - `nonce` — current admin nonce (replay protection)
    /// - `amount` — new minimum deposit (must be > 0)
    ///
    /// # Errors
    /// - Panics if `admin` auth fails (SDK-enforced)
    /// - [`Error::NotAdmin`] if `admin` does not match the stored admin
    /// - [`Error::BadNonce`] (E009) if `nonce` is wrong
    /// - [`Error::ZeroDeposit`] (E002) if `amount` ≤ 0
    pub fn set_min_deposit(env: Env, admin: Address, nonce: u64, amount: i128) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin = get_admin(&env);
        if admin != stored_admin {
            return Err(Error::NotAdmin);
        }
        consume_admin_nonce(&env, nonce);
        assert!(amount > 0, "{}", ERR_ZERO_DEPOSIT);
        let old_amount = get_min_deposit(&env);
        set_min_deposit(&env, amount);
        events::min_deposit_updated(&env, old_amount, amount);
    }

    /// Set the maximum deposit enforced on `create_stream` (SC-66).
    ///
    /// Streams created after this call must have `deposit <= amount`. A value
    /// of `0` disables the cap (unlimited), which is the default for backward
    /// compatibility. Existing streams are unaffected.
    ///
    /// # Parameters
    /// - `admin` — must match the stored admin (requires auth)
    /// - `nonce` — current admin nonce (replay protection)
    /// - `amount` — new maximum deposit (must be ≥ 0; 0 = unlimited)
    ///
    /// # Errors
    /// - Panics if `admin` auth fails or does not match stored admin
    /// - E009 if `nonce` is wrong
    /// - Panics if `amount` < 0
    pub fn set_max_deposit(env: Env, admin: Address, nonce: u64, amount: i128) {
        admin.require_auth();
        let stored_admin = get_admin(&env);
        assert_eq!(admin, stored_admin, "{}", ERR_NOT_ADMIN);
        consume_admin_nonce(&env, nonce);
        assert!(amount >= 0, "max deposit must be non-negative");
        set_max_deposit(&env, amount);
        events::max_deposit_updated(&env, amount);
    }

    /// Set the maximum number of streams an employer may create per ledger.
    ///
    /// The default is 50. The new value takes effect immediately for the next
    /// `create_stream` or `create_streams_batch` call.
    ///
    /// # Parameters
    /// - `admin` — must match the stored admin (requires auth)
    /// - `nonce` — current admin nonce (replay protection)
    /// - `max` — new per-ledger limit (must be ≥ 1)
    ///
    /// # Errors
    /// - Panics if `admin` auth fails (SDK-enforced)
    /// - [`Error::NotAdmin`] if `admin` does not match the stored admin
    /// - [`Error::BadNonce`] (E009) if `nonce` is wrong
    /// - [`Error::InvalidMaxCreates`] if `max` is 0
    pub fn set_max_creates_per_ledger(env: Env, admin: Address, nonce: u64, max: u32) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin = get_admin(&env);
        if admin != stored_admin {
            return Err(Error::NotAdmin);
        }
        consume_admin_nonce(&env, nonce);
        if max < 1 {
            return Err(Error::InvalidMaxCreates);
        }
        store_max_creates(&env, max);
        events::max_creates_per_ledger_updated(&env, max);
        Ok(())
    }

    /// Enable or disable the token allowlist (SC-67).
    ///
    /// When enabled, `create_stream`, `create_linear_vest`, and
    /// `create_streams_batch` reject any token not present in the allowlist.
    /// An empty allowlist is permissive: even when the flag is enabled, an
    /// empty set allows every token.
    ///
    /// Set the maximum number of entries allowed in a single batch entrypoint.
    ///
    /// The default is 50. The value is bounded to `1..=200` so a misconfigured
    /// admin cannot make batch calls exceed the network's resource limits.
    ///
    /// # Parameters
    /// - `admin` — must match the stored admin (requires auth)
    /// - `nonce` — current admin nonce (replay protection)
    /// - `enabled` — whether the allowlist is enforced
    /// - `max` — new batch size limit (1 through 200)
    ///
    /// # Errors
    /// - Panics if admin auth fails or does not match the stored admin
    /// - E009 if `nonce` is wrong
    /// - Panics if `max` is 0 or greater than 200
    pub fn set_token_allowlist_enabled(env: Env, admin: Address, nonce: u64, enabled: bool) {
        admin.require_auth();
        let stored_admin = get_admin(&env);
        assert_eq!(admin, stored_admin, "{}", ERR_NOT_ADMIN);
        consume_admin_nonce(&env, nonce);
        storage::set_token_allowlist_enabled(&env, enabled);
    }

    /// Replace the token allowlist with `tokens` (SC-67).
    ///
    /// The allowlist is enforced only when enabled via
    /// [`set_token_allowlist_enabled`]. An empty vector is permissive.
    ///
    /// # Parameters
    /// - `admin` — must match the stored admin (requires auth)
    /// - `nonce` — current admin nonce (replay protection)
    /// - `tokens` — addresses of allowed SEP-41 tokens
    ///
    /// # Errors
    /// - Panics if admin auth fails or does not match the stored admin
    /// - E009 if `nonce` is wrong
    pub fn set_token_allowlist(env: Env, admin: Address, nonce: u64, tokens: Vec<Address>) {
        admin.require_auth();
        let stored_admin = get_admin(&env);
        assert_eq!(admin, stored_admin, "{}", ERR_NOT_ADMIN);
        consume_admin_nonce(&env, nonce);
        storage::set_token_allowlist(&env, &tokens);
    }

    /// Add or remove a single token from the allowlist (SC-67).
    ///
    /// # Parameters
    /// - `admin` — must match the stored admin (requires auth)
    /// - `nonce` — current admin nonce (replay protection)
    /// - `token` — token address to toggle
    /// - `allowed` — `true` to allow, `false` to disallow
    ///
    /// # Errors
    /// - Panics if admin auth fails or does not match the stored admin
    /// - E009 if `nonce` is wrong
    pub fn set_token_allowed(env: Env, admin: Address, nonce: u64, token: Address, allowed: bool) {
        admin.require_auth();
        let stored_admin = get_admin(&env);
        assert_eq!(admin, stored_admin, "{}", ERR_NOT_ADMIN);
        consume_admin_nonce(&env, nonce);
        storage::set_token_allowed(&env, &token, allowed);
    }

    /// Return whether the token allowlist is currently enforced.
    pub fn token_allowlist_enabled(env: Env) -> bool {
        storage::token_allowlist_enabled(&env)
    }

    /// Return the current token allowlist.
    pub fn token_allowlist(env: Env) -> Vec<Address> {
        storage::token_allowlist(&env)
    }

    /// Set the maximum number of items processed in a single batch.
    ///
    /// # Parameters
    /// - `admin` — must match the stored admin (requires auth)
    /// - `nonce` — current admin nonce (replay protection)
    /// - `max` — maximum batch size, within 1..=200
    ///
    /// # Errors
    /// - Panics if admin auth fails or does not match the stored admin
    /// - E009 if `nonce` is wrong
    /// - Panics if `max` is outside 1..=200
    pub fn set_max_batch_size(env: Env, admin: Address, nonce: u64, max: u32) {
        admin.require_auth();
        let stored_admin = get_admin(&env);
        assert_eq!(admin, stored_admin, "{}", ERR_NOT_ADMIN);
        consume_admin_nonce(&env, nonce);
        assert!(max >= 1 && max <= 200, "max batch size must be within 1..=200");
        set_max_batch_size(&env, max);
        events::max_batch_size_updated(&env, max);
    }

    /// Set the protocol creation fee and its treasury destination.
    ///
    /// The fee is deducted from gross stream deposits. A value of 0 disables
    /// fees; non-zero values are capped at 100 basis points (1%).
    ///
    /// # Parameters
    /// - `admin` — must match the stored admin (requires auth)
    /// - `nonce` — current admin nonce (replay protection)
    /// - `fee_bps` — fee in basis points, from 0 through 100
    /// - `treasury` — address receiving collected fees
    ///
    /// # Errors
    /// - Panics if admin auth fails (SDK-enforced)
    /// - [`Error::NotAdmin`] if `admin` does not match the stored admin
    /// - [`Error::BadNonce`] (E009) if `nonce` is wrong
    /// - [`Error::FeeTooHigh`] if `fee_bps` exceeds 100
    pub fn set_protocol_fee(env: Env, admin: Address, nonce: u64, fee_bps: u32, treasury: Address) -> Result<(), Error> {
        admin.require_auth();
        let stored_admin = get_admin(&env);
        if admin != stored_admin {
            return Err(Error::NotAdmin);
        }
        if fee_bps > 100 {
            return Err(Error::FeeTooHigh);
        }
        consume_admin_nonce(&env, nonce);
        set_protocol_fee(&env, fee_bps, &treasury);
        events::protocol_fee_updated(&env, fee_bps, &treasury);
    }

    /// Employer creates a salary stream and deposits funds into the contract escrow.
    ///
    /// Tokens are transferred from `employer` to the contract immediately.
    /// The employee can call [`withdraw`] at any time to claim earned tokens.
    ///
    /// # Parameters
    /// - `employer` — employer address; funds are pulled from here (requires auth)
    /// - `employee` — employee address; receives streamed tokens
    /// - `token_address` — SEP-41 token contract address
    /// - `deposit` — gross tokens to fund the stream (must be ≥ min deposit and,
    ///   when a max deposit is configured, ≤ max deposit); any configured
    ///   protocol fee is deducted before the net amount is locked
    /// - `rate_per_second` — tokens streamed per second (1 – 1,000,000,000)
    /// - `stop_time` — hard stop timestamp in seconds; 0 means indefinite
    /// - `low_balance_threshold` — optional low-balance alert level
    /// - `cliff_time` — optional cliff timestamp (PROD-17). Nothing accrues
    ///   before it; once passed, accrual runs from `cliff_time` (not from the
    ///   start time). A cliff at or before `now` has no effect.
    ///
    /// # Returns
    /// The new stream ID as `u64`.
    ///
    /// # Errors
    /// - Panics if `employer` auth fails (SDK-enforced)
    /// - [`Error::ContractPaused`] if contract is paused
    /// - [`Error::ZeroDeposit`] (E002) if `deposit` ≤ 0
    /// - [`Error::BelowMinDeposit`] (E007) if `deposit` < minimum deposit
    /// - [`Error::ZeroRate`] (E001) if `rate_per_second` ≤ 0
    /// - [`Error::InvalidRate`] (E008) if `rate_per_second` > 1,000,000,000
    /// - [`Error::StopTimePast`] if `stop_time` is non-zero and in the past
    /// - [`Error::SameEmployerEmployee`] if `employer` == `employee`
    /// - [`Error::CliffExceedsStopTime`] (E035) if `cliff_time` > `stop_time` (when `stop_time` is set)
    /// - [`Error::TreasuryNotConfigured`] if a fee applies but no treasury is set
    /// - Panics if the token transfer fails (SEP-41 token contract panics propagate)
    pub fn create_stream(
        env: Env,
        employer: Address,
        employee: Address,
        token_address: Address,
        deposit: i128,
        rate_per_second: i128,
        stop_time: u64,
        low_balance_threshold: Option<i128>,
        cliff_time: Option<u64>,
        metadata: Option<Map<Symbol, Symbol>>,
        immutable: bool,
        milestone_schedule: Option<Vec<(u64, u32)>>,
        rate_schedule: Option<Vec<(u64, i128)>>,
    ) -> u64 {
        employer.require_auth();
        assert!(!get_paused(&env), "{}", ERR_CONTRACT_PAUSED);
        validate_metadata(&metadata);
        if let Some(schedule) = &milestone_schedule {
            validate_milestone_schedule(schedule);
        }
        if let Some(schedule) = &rate_schedule {
            validate_rate_schedule(schedule);
        }

        // SC-67: reject tokens not on the allowlist when it is enforced.
        storage::assert_token_allowed(&env, &token_address);

        // SEC-24: enforce per-employer, per-ledger stream creation rate limit.
        check_and_increment_create_rate(&env, &employer, 1);

        let now = env.ledger().timestamp();
        let min_deposit = get_min_deposit(&env);
        let max_deposit = get_max_deposit(&env);
        validate_create_stream(
            deposit,
            min_deposit,
            max_deposit,
            rate_per_second,
            stop_time,
            now,
            &employer,
            &employee,
        );
        validate_cliff(cliff_time, stop_time);
        validate_stop_time_cap(stop_time, now);
        // A cliff that has already passed is a no-op.
        let cliff = cliff_time.filter(|c| *c > now);

        let (fee_bps, treasury) = get_protocol_fee(&env);
        let fee = protocol_fee_amount(deposit, fee_bps);
        let stream_deposit = deposit - fee;
        let token_client = token::Client::new(&env, &token_address);
        token_client.balance(&employer); // SEP-41 probe
        token_client.transfer(&employer, &env.current_contract_address(), &stream_deposit);
        if fee > 0 {
            let treasury = treasury.ok_or(Error::TreasuryNotConfigured)?;
            token_client.transfer(&employer, &treasury, &fee);
        }

        let id = next_id(&env);
        let stream = Stream {
            id,
            employer: employer.clone(),
            employee: employee.clone(),
            token: token_address,
            deposit: stream_deposit,
            withdrawn: 0,
            rate_per_second,
            start_time: now,
            stop_time,
            // PROD-17: accrual is measured from last_withdraw_time, so anchoring
            // it at the cliff makes claimable_amount return 0 until the cliff
            // and accrue from cliff_time afterwards.
            last_withdraw_time: cliff.unwrap_or(now),
            status: StreamStatus::Active,
            pending_accrual: 0,
            locked: false,
            // SC-107: cold fields live in a separate entry; the hot struct keeps
            // zeroed defaults for legacy decode compatibility (ADR-004).
            low_balance_threshold: 0,
            pause_reason: None,
        };
        save_stream(&env, &stream);
        save_stream_cold(&env, id, low_balance_threshold.unwrap_or(0), None);
        if let Some(c) = cliff {
            set_stream_cliff(&env, id, c);
        }
        if let Some(m) = metadata {
            set_stream_metadata(&env, id, &m);
        }
        if immutable {
            set_stream_immutable(&env, id, true);
        }
        if let Some(schedule) = milestone_schedule {
            set_milestone_schedule(&env, id, &schedule);
            events::milestone_schedule_set(&env, id, schedule.len());
        }
        if let Some(schedule) = rate_schedule {
            set_rate_schedule(&env, id, &schedule);
            events::rate_schedule_set(&env, id, schedule.len());
        }
        index_employer_stream(&env, &employer, id);
        index_employee_stream(&env, &employee, id);
        index_token_stream(&env, &stream.token, id);
        index_employer_token_stream(&env, &employer, &stream.token, id);
        index_stream_by_timestamp(&env, now, id);
        events::stream_created(&env, id, &employer, &employee, rate_per_second);
        Ok(id)
    }

    /// Employer creates a grant that vests linearly over a fixed period.
    ///
    /// The optional cliff delays access to all accrued vesting until the cliff
    /// duration has elapsed; vesting itself accrues from `start_time`.
    ///
    /// # Errors
    /// - Panics if `employer` auth fails (SDK-enforced)
    /// - [`Error::ContractPaused`] if contract is paused
    /// - [`Error::ZeroDeposit`] if `total_grant` ≤ 0
    /// - [`Error::BelowMinDeposit`] if `total_grant` < minimum deposit
    /// - [`Error::ZeroVestPeriod`] if `vest_period` is 0
    /// - [`Error::CliffExceedsVestPeriod`] if `cliff` > `vest_period`
    /// - [`Error::SameEmployerEmployee`] if `employer` == `employee`
    /// - [`Error::Overflow`] if `now + vest_period` overflows
    /// - [`Error::TreasuryNotConfigured`] if a fee applies but no treasury is set
    /// - Panics if the token transfer fails (SEP-41 token contract panics propagate)
    pub fn create_linear_vest(
        env: Env,
        employer: Address,
        employee: Address,
        token_address: Address,
        total_grant: i128,
        vest_period: u64,
        cliff: Option<u64>,
    ) -> u64 {
        Self::create_linear_vest_inner(
            env,
            employer,
            employee,
            token_address,
            total_grant,
            vest_period,
            cliff,
            None,
        )
    }

    /// Employer creates a linear vest grant split across multiple beneficiaries.
    ///
    /// Equivalent to [`create_linear_vest`], but claimable vesting is distributed
    /// among `beneficiaries` according to their basis-point allocation. The first
    /// beneficiary is used as the nominal employee for indexing and events.
    ///
    /// # Errors
    /// - Same validations as [`create_linear_vest`]
    /// - E031 if fewer than 2 beneficiaries
    /// - E032 if more than 20 beneficiaries
    /// - E030 if basis points do not sum to exactly 10000
    pub fn create_split_vest(
        env: Env,
        employer: Address,
        token: Address,
        total_grant: i128,
        vest_period: u64,
        cliff: Option<u64>,
        beneficiaries: Vec<SplitBeneficiary>,
    ) -> u64 {
        validate_split_beneficiaries(&beneficiaries);
        let first = beneficiaries.get(0).expect("beneficiary missing");
        let id = Self::create_linear_vest_inner(
            env.clone(),
            employer,
            first.address.clone(),
            token,
            total_grant,
            vest_period,
            cliff,
            Some(beneficiaries.clone()),
        );
        for benef in beneficiaries.iter() {
            index_employee_stream(&env, &benef.address, id);
        }
        events::split_stream_created(&env, id, &employer, 0);
        id
    }

    fn create_linear_vest_inner(
        env: Env,
        employer: Address,
        employee: Address,
        token_address: Address,
        total_grant: i128,
        vest_period: u64,
        cliff: Option<u64>,
        beneficiaries: Option<Vec<SplitBeneficiary>>,
    ) -> u64 {
        employer.require_auth();
        if get_paused(&env) {
            return Err(Error::ContractPaused);
        }

        let now = env.ledger().timestamp();
        assert!(total_grant > 0, "{}", ERR_ZERO_DEPOSIT);
        assert!(
            total_grant >= get_min_deposit(&env),
            "{}",
            ERR_BELOW_MIN_DEPOSIT
        );
        let max_deposit = get_max_deposit(&env);
        assert!(
            max_deposit == 0 || total_grant <= max_deposit,
            "{}",
            ERR_ABOVE_MAX_DEPOSIT
        );
        assert!(vest_period > 0, "vest period must be greater than zero");
        assert!(
            cliff.is_none_or(|cliff_duration| cliff_duration <= vest_period),
            "cliff cannot exceed vest period"
        );
        assert!(employer != employee, "employer and employee must differ");
        // SC-67: reject tokens not on the allowlist when it is enforced.
        storage::assert_token_allowed(&env, &token_address);
        let stop_time = now.checked_add(vest_period).expect(ERR_OVERFLOW);

        let (fee_bps, treasury) = get_protocol_fee(&env);
        let fee = protocol_fee_amount(total_grant, fee_bps);
        let net_grant = total_grant - fee;
        let token_client = token::Client::new(&env, &token_address);
        token_client.balance(&employer); // SEP-41 probe
        token_client.transfer(&employer, &env.current_contract_address(), &net_grant);
        if fee > 0 {
            let treasury = treasury.ok_or(Error::TreasuryNotConfigured)?;
            token_client.transfer(&employer, &treasury, &fee);
        }

        let id = next_id(&env);
        let stream = Stream {
            id,
            employer: employer.clone(),
            employee: employee.clone(),
            token: token_address.clone(),
            deposit: net_grant,
            withdrawn: 0,
            rate_per_second: 0,
            start_time: now,
            stop_time,
            last_withdraw_time: now,
            status: StreamStatus::Active,
            pending_accrual: 0,
            locked: false,
            low_balance_threshold: 0,
            pause_reason: None,
        };
        save_stream(&env, &stream);
        set_linear_vest_schedule(
            &env,
            id,
            &LinearVestSchedule {
                total_grant: net_grant,
                vest_period,
                cliff,
            },
        );
        if let Some(b) = beneficiaries {
            set_split_beneficiaries(&env, id, &b);
        }
        index_employer_stream(&env, &employer, id);
        index_employee_stream(&env, &employee, id);
        index_token_stream(&env, &token_address, id);
        index_employer_token_stream(&env, &employer, &token_address, id);
        index_stream_by_timestamp(&env, now, id);
        events::stream_created(&env, id, &employer, &employee, 0);
        Ok(id)
    }

    /// Employer creates multiple salary streams atomically in a single transaction.
    ///
    /// All streams succeed or all revert. Cheaper than N individual
    /// `create_stream` calls for N ≥ 2 because Stellar charges one base fee
    /// per transaction.
    ///
    /// # Parameters
    /// - `employer` — employer address (requires auth)
    /// - `params` — list of [`StreamParams`]; must contain 1–50 entries
    ///
    /// # Returns
    /// `Vec<u64>` of new stream IDs in the same order as `params`.
    ///
    /// # Errors
    /// - Panics if `employer` auth fails (SDK-enforced)
    /// - [`Error::ContractPaused`] if contract is paused
    /// - [`Error::EmptyParams`] if `params` is empty
    /// - [`Error::BatchTooLarge`] (E029) if `params` contains more than 50 entries
    /// - Same per-stream validations as [`create_stream`], returned as the
    ///   corresponding [`Error`] variant. The failing entry's zero-based index
    ///   is not encoded in the error; callers should validate entries individually
    ///   to identify the offending stream.
    pub fn create_streams_batch(
        env: Env,
        employer: Address,
        params: Vec<StreamParams>,
    ) -> Result<Vec<u64>, Error> {
        employer.require_auth();
        assert!(!get_paused(&env), "{}", ERR_CONTRACT_PAUSED);
        assert!(!params.is_empty(), "{}", ERR_EMPTY_PARAMS);
        assert!(
            params.len() <= get_max_batch_size(&env),
            "{}",
            ERR_BATCH_TOO_LARGE
        );

        // SEC-24: count the entire batch against the per-ledger rate limit so a
        // single batch call cannot bypass the cap.
        check_and_increment_create_rate(&env, &employer, params.len());

        let now = env.ledger().timestamp();
        let min_deposit = get_min_deposit(&env);
        let max_deposit = get_max_deposit(&env);
        let mut ids: Vec<u64> = Vec::new(&env);
        let mut index: u32 = 0;

        // Validate each stream and sum net deposits per token so each token is
        // pulled from the employer with one escrow transfer.
        let (fee_bps, treasury) = get_protocol_fee(&env);
        let mut totals: Map<Address, i128> = Map::new(&env);
        let mut fee_totals: Map<Address, i128> = Map::new(&env);
        for p in params.iter() {
            // Validate each parameter independently and prefix any panic with the
            // stream index so callers can identify which entry failed.
            assert!(p.deposit > 0, "stream[{}]: {}", index, ERR_ZERO_DEPOSIT);
            assert!(
                p.deposit >= min_deposit,
                "stream[{}]: {}",
                index,
                ERR_BELOW_MIN_DEPOSIT
            );
            assert!(
                max_deposit == 0 || p.deposit <= max_deposit,
                "stream[{}]: {}",
                index,
                ERR_ABOVE_MAX_DEPOSIT
            );
            assert!(
                p.rate_per_second > 0,
                "stream[{}]: {}",
                index,
                ERR_ZERO_RATE
            );
            assert!(
                p.rate_per_second <= validate::MAX_RATE_PER_SECOND,
                "stream[{}]: {}",
                index,
                ERR_INVALID_RATE
            );
            if p.stop_time > 0 {
                assert!(
                    p.stop_time > now,
                    "stream[{}]: {}",
                    index,
                    ERR_STOP_TIME_PAST
                );
                assert!(
                    p.stop_time <= now.saturating_add(MAX_STOP_TIME_OFFSET),
                    "stream[{}]: {}",
                    index,
                    ERR_STOP_TIME_TOO_FAR
                );
            }
            validate_cliff(p.cliff_time, p.stop_time);
            // SC-67: reject tokens not on the allowlist when it is enforced.
            storage::assert_token_allowed(&env, &p.token);
            validate_metadata(&p.metadata);
            assert!(
                employer != p.employee,
                "stream[{}]: employer and employee must differ",
                index
            );
            let fee = protocol_fee_amount(p.deposit, fee_bps);
            let net_deposit = p.deposit - fee;
            let total = totals
                .get(p.token.clone())
                .unwrap_or(0)
                .checked_add(net_deposit)
                .ok_or(Error::Overflow)?;
            totals.set(p.token.clone(), total);
            if fee > 0 {
                let fee_total = fee_totals
                    .get(p.token.clone())
                    .unwrap_or(0)
                    .checked_add(fee)
                    .ok_or(Error::Overflow)?;
                fee_totals.set(p.token.clone(), fee_total);
            }
        }

        for (token_address, total) in totals.iter() {
            let token_client = token::Client::new(&env, &token_address);
            token_client.balance(&employer); // SEP-41 probe
            token_client.transfer(&employer, &env.current_contract_address(), &total);
        }
        if fee_bps > 0 {
            let treasury = treasury.ok_or(Error::TreasuryNotConfigured)?;
            for (token_address, total_fee) in fee_totals.iter() {
                let token_client = token::Client::new(&env, &token_address);
                token_client.transfer(&employer, &treasury, &total_fee);
            }
        }

        let mut ids: Vec<u64> = Vec::new(&env);
        for p in params.iter() {
            let id = next_id(&env);
            let stream = Stream {
                id,
                employer: employer.clone(),
                employee: p.employee.clone(),
                token: p.token.clone(),
                deposit: p.deposit - protocol_fee_amount(p.deposit, fee_bps),
                withdrawn: 0,
                rate_per_second: p.rate_per_second,
                start_time: now,
                stop_time: p.stop_time,
                last_withdraw_time: p.cliff_time.filter(|c| *c > now).unwrap_or(now),
                status: StreamStatus::Active,
                pending_accrual: 0,
                locked: false,
                // SC-107: cold fields are written via `save_stream_cold` below.
                low_balance_threshold: 0,
                pause_reason: None,
            };
            save_stream(&env, &stream);
            save_stream_cold(&env, id, 0, None);
            if let Some(c) = p.cliff_time.filter(|c| *c > now) {
                set_stream_cliff(&env, id, c);
            }
            if let Some(m) = p.metadata.clone() {
                set_stream_metadata(&env, id, &m);
            }
            index_employer_stream(&env, &employer, id);
            index_employee_stream(&env, &p.employee, id);
            index_token_stream(&env, &p.token, id);
            index_employer_token_stream(&env, &employer, &p.token, id);
            index_stream_by_timestamp(&env, now, id);
            events::stream_created(&env, id, &employer, &p.employee, p.rate_per_second);
            ids.push_back(id);
            index += 1;
        }

        Ok(ids)
    }

    /// Create a multi-beneficiary stream that splits earnings across multiple recipients (PROD-22).
    ///
    /// The deposit is locked on-chain and accrues at the specified rate per second.
    /// When withdrawn, earnings are split among beneficiaries according to their
    /// basis points allocation (e.g., 5000 basis points = 50% of earnings).
    ///
    /// # Parameters
    /// - `employer` — stream owner who deposits funds (requires auth)
    /// - `token` — token contract address (SEP-41 or SAC)
    /// - `deposit` — total tokens to lock (must be > 0 and >= minimum)
    /// - `rate_per_second` — tokens accrued per second (must be > 0)
    /// - `stop_time` — optional hard stop timestamp (0 = no limit; if set, must be in future)
    /// - `beneficiaries` — recipients and their earnings split; must have 2-20 entries with basis points summing to 10000
    /// - `low_balance_threshold` — optional alert threshold (0 = disabled)
    ///
    /// # Returns
    /// Stream ID as `u64`.
    ///
    /// # Errors
    /// - Panics if contract is paused
    /// - E007 if deposit < minimum
    /// - E036 if a max deposit is configured and deposit > max deposit
    /// - E001 if rate_per_second ≤ 0
    /// - E008 if rate_per_second exceeds maximum
    /// - E022 if stop_time is set and in the past
    /// - E031 if fewer than 2 beneficiaries
    /// - E032 if more than 20 beneficiaries
    /// - E030 if basis points do not sum to exactly 10000
    pub fn create_split_stream(
        env: Env,
        employer: Address,
        token: Address,
        deposit: i128,
        rate_per_second: i128,
        stop_time: u64,
        beneficiaries: Vec<SplitBeneficiary>,
        low_balance_threshold: Option<i128>,
    ) -> u64 {
        employer.require_auth();
        assert!(!get_paused(&env), "{}", ERR_CONTRACT_PAUSED);

        let now = env.ledger().timestamp();
        let min_deposit = get_min_deposit(&env);
        let max_deposit = get_max_deposit(&env);

        // Validate the base stream parameters
        assert!(deposit > 0, "{}", ERR_ZERO_DEPOSIT);
        assert!(deposit >= min_deposit, "{}", ERR_BELOW_MIN_DEPOSIT);
        assert!(
            max_deposit == 0 || deposit <= max_deposit,
            "{}",
            ERR_ABOVE_MAX_DEPOSIT
        );
        assert!(rate_per_second > 0, "{}", ERR_ZERO_RATE);
        assert!(
            rate_per_second <= validate::MAX_RATE_PER_SECOND,
            "{}",
            ERR_INVALID_RATE
        );
        if stop_time > 0 {
            assert!(stop_time > now, "{}", ERR_STOP_TIME_PAST);
        }

        // Validate beneficiary configuration
        validate_split_beneficiaries(&beneficiaries);

        // Transfer deposit from employer to contract
        let this = env.current_contract_address();
        let token_client = token::Client::new(&env, &token);
        token_client.transfer(&employer, &this, &deposit);

        // Create the stream with the first beneficiary as the nominal employee
        // (used for event emission and historical compatibility)
        let first_beneficiary = beneficiaries.get(0).expect("beneficiary missing");
        let stream_id = next_id(&env);
        let stream = Stream {
            id: stream_id,
            employer: employer.clone(),
            employee: first_beneficiary.address.clone(),
            token: token.clone(),
            deposit,
            withdrawn: 0,
            rate_per_second,
            start_time: now,
            stop_time,
            last_withdraw_time: now,
            status: StreamStatus::Active,
            pending_accrual: 0,
            locked: false,
            // SC-107: cold fields are written via `save_stream_cold` below.
            low_balance_threshold: 0,
            pause_reason: None,
        };

        save_stream(&env, &stream);
        save_stream_cold(&env, stream_id, low_balance_threshold.unwrap_or(0), None);
        set_split_beneficiaries(&env, stream_id, &beneficiaries);
        index_employer_stream(&env, &employer, stream_id);
        index_token_stream(&env, &token, stream_id);
        index_employer_token_stream(&env, &employer, &token, stream_id);
        index_stream_by_timestamp(&env, now, stream_id);

        // Index all beneficiaries so they can query their streams
        for benef in beneficiaries.iter() {
            index_employee_stream(&env, &benef.address, stream_id);
        }

        events::split_stream_created(&env, stream_id, &employer, rate_per_second);
        stream_id
    }

    /// Employee withdraws all claimable tokens earned so far.
    ///
    /// Claimable amount is `min((now - last_withdraw_time) * rate_per_second, remaining_deposit)`.
    /// Returns 0 without reverting if nothing is claimable yet.
    /// Marks the stream Exhausted when the full deposit has been withdrawn.
    /// Also transitions the stream to Exhausted when `stop_time` has passed and
    /// no tokens remain claimable (SC-02).
    ///
    /// # Parameters
    /// - `employee` — must hold the stream receipt (requires auth)
    /// - `stream_id` — ID of the stream to withdraw from
    ///
    /// # Returns
    /// Amount transferred as `i128`; 0 if nothing was claimable.
    ///
    /// # Errors
    /// - Panics if contract is paused
    /// - Panics if stream not found
    /// - E016 if caller does not hold the stream receipt
    /// - Panics if stream is not Active or Exhausted
    /// - E003 if a reentrant withdraw is detected
    pub fn withdraw(env: Env, employee: Address, stream_id: u64) -> i128 {
        employee.require_auth();
        assert!(!get_paused(&env), "{}", ERR_CONTRACT_PAUSED);
        let mut stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        // PROD-01: the current receipt holder, not the original employee, may withdraw.
        assert_eq!(
            receipt_owner(&env, &stream),
            employee,
            "{}",
            ERR_NOT_EMPLOYEE
        );
        assert!(
            stream.status == StreamStatus::Active || stream.status == StreamStatus::Exhausted,
            "{}",
            ERR_STREAM_NOT_ACTIVE
        );

        let now = env.ledger().timestamp();
        if let Some(c) = mark_cliff_reached(&env, stream.id, now) {
            events::cliff_reached(&env, stream.id, c);
        }
        let amount = stream_claimable_amount(&env, &stream, now);

        // SC-02: if stop_time has passed and nothing is left to claim, settle
        // the stream to Exhausted so off-chain indexers get an accurate status.
        if amount == 0 {
            if stream.status == StreamStatus::Active
                && stream.stop_time > 0
                && now >= stream.stop_time
            {
                stream.status = StreamStatus::Exhausted;
                save_stream(&env, &stream);
                events::stream_status_changed(&env, stream_id, &StreamStatus::Exhausted);
            }
            return 0;
        }

        assert!(!stream.locked, "{}", ERR_REENTRANT);
        stream.locked = true;
        save_stream(&env, &stream);

        stream.withdrawn = stream
            .withdrawn
            .checked_add(amount)
            .expect(ERR_OVERFLOW);
        stream.last_withdraw_time = accrual_start(&env, stream.id, now);
        // Clear any banked pre-rate-change accrual now that it has been paid out.
        stream.pending_accrual = 0;
        if stream.withdrawn >= stream.deposit {
            set_stream_ended_at(&env, stream_id, now);
            stream.status = StreamStatus::Exhausted;
        }

        // SC-113: on a split stream the receipt holder authorises the withdraw
        // but the payout is distributed across the configured beneficiaries.
        // `payout` honours the split and never silently skips a beneficiary.
        payout(&env, &stream, &employee, amount);
        maybe_auto_topup(&env, &mut stream, now);

        stream.locked = false;
        save_stream(&env, &stream);
        events::withdrawn(&env, stream_id, &employee, amount);
        let remaining = stream.deposit - stream.withdrawn;
        if stream.low_balance_threshold > 0 && remaining < stream.low_balance_threshold {
            events::low_balance(
                &env,
                stream_id,
                &stream.employer,
                remaining,
                stream.low_balance_threshold,
            );
        }
        amount
    }

    /// Employee withdraws up to a requested amount from a stream (SC-81).
    ///
    /// Behaves like [`withdraw`] but caps the transferred amount at
    /// `requested_amount` instead of always claiming everything. The
    /// remainder, if any, stays claimable and can be withdrawn later. Useful
    /// for partial payouts.
    ///
    /// # Parameters
    /// - `employee` — employee address; must authenticate (requires auth)
    /// - `stream_id` — ID of the stream to withdraw from
    /// - `requested_amount` — amount to withdraw, capped at the claimable total
    ///
    /// # Returns
    /// The actual amount transferred (`min(requested_amount, claimable)`).
    ///
    /// # Errors
    /// - Panics if contract is paused
    /// - E015 if stream not found
    /// - E016 if caller is not the receipt holder
    /// - E017 if stream is not Active/Exhausted
    /// - E023 if `requested_amount` is not positive
    /// - E036 if `requested_amount` exceeds the claimable amount
    /// - E003 if a reentrant withdraw is detected
    pub fn withdraw_amount(
        env: Env,
        employee: Address,
        stream_id: u64,
        requested_amount: i128,
    ) -> i128 {
        employee.require_auth();
        assert!(!get_paused(&env), "{}", ERR_CONTRACT_PAUSED);
        assert!(requested_amount > 0, "{}", ERR_AMOUNT_NOT_POSITIVE);
        let mut stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        assert_eq!(
            receipt_owner(&env, &stream),
            employee,
            "{}",
            ERR_NOT_EMPLOYEE
        );
        assert!(
            stream.status == StreamStatus::Active || stream.status == StreamStatus::Exhausted,
            "{}",
            ERR_STREAM_NOT_ACTIVE
        );

        let now = env.ledger().timestamp();
        if let Some(c) = mark_cliff_reached(&env, stream.id, now) {
            events::cliff_reached(&env, stream.id, c);
        }
        let claimable = stream_claimable_amount(&env, &stream, now);
        assert!(requested_amount <= claimable, "{}", ERR_EXCEEDS_CLAIMABLE);

        if claimable == 0 {
            if stream.status == StreamStatus::Active
                && stream.stop_time > 0
                && now >= stream.stop_time
            {
                stream.status = StreamStatus::Exhausted;
                save_stream(&env, &stream);
                events::stream_status_changed(&env, stream_id, &StreamStatus::Exhausted);
            }
            return 0;
        }

        assert!(!stream.locked, "{}", ERR_REENTRANT);
        stream.locked = true;
        save_stream(&env, &stream);

        let amount = requested_amount;
        stream.withdrawn = stream
            .withdrawn
            .checked_add(amount)
            .expect(ERR_OVERFLOW);
        // Only advance the accrual clock and clear banked accrual when the
        // full claimable amount was withdrawn; a partial withdraw leaves the
        // remainder claimable from the same accrual point.
        if amount == claimable {
            stream.last_withdraw_time = accrual_start(&env, stream.id, now);
            stream.pending_accrual = 0;
        }
        if stream.withdrawn >= stream.deposit {
            set_stream_ended_at(&env, stream_id, now);
            stream.status = StreamStatus::Exhausted;
        }

        let token_client = token::Client::new(&env, &stream.token);
        token_client.transfer(&env.current_contract_address(), &employee, &amount);
        maybe_auto_topup(&env, &mut stream, now);

        stream.locked = false;
        save_stream(&env, &stream);
        events::withdrawn(&env, stream_id, &employee, amount);
        let remaining = stream.deposit - stream.withdrawn;
        if stream.low_balance_threshold > 0 && remaining < stream.low_balance_threshold {
            events::low_balance(
                &env,
                stream_id,
                &stream.employer,
                remaining,
                stream.low_balance_threshold,
            );
        }
        amount
    }

    /// Employee withdraws all claimable tokens from every stream they receive.
    ///
    /// Iterates the employee's stream index and calls the withdraw logic on
    /// each stream in a single transaction. Auth is checked once up front.
    ///
    /// Streams that are Cancelled or Paused are skipped without reverting.
    /// Streams where the claimable amount is zero are also skipped.
    ///
    /// # Chunking limit (SC-58)
    /// At most [`MAX_WITHDRAW_ALL_BATCH`] (50) streams are processed per call to
    /// stay within the Soroban instruction budget. When the employee has more
    /// streams than the limit, only the first chunk is processed; the number of
    /// streams remaining is emitted via the `withdraw_all_chunked` event so
    /// callers can loop until it reports zero. Each call is atomic: either the
    /// whole chunk is applied or the transaction reverts, so no partial state
    /// is left behind.
    ///
    /// # Parameters
    /// - `employee` — employee address; must authenticate (requires auth, called once)
    ///
    /// # Returns
    /// `Vec<i128>` — amounts transferred, in employee stream-index order,
    /// with one entry for each stream from which tokens were transferred.
    /// Empty if nothing was claimable.
    ///
    /// # Errors
    /// - Panics if contract is paused
    /// - E003 if a reentrant withdraw is detected on any stream
    pub fn withdraw_all(env: Env, employee: Address) -> Vec<i128> {
        employee.require_auth();
        assert!(!get_paused(&env), "contract is paused");

        let stream_ids = get_employee_streams(&env, &employee);
        let mut results: Vec<i128> = Vec::new(&env);

        // Return empty results gracefully if employee has no streams
        if stream_ids.is_empty() {
            return results;
        }

        let now = env.ledger().timestamp();

        // SC-58: cap the number of streams processed per call so a large
        // employee index cannot exceed the instruction budget.
        let total = stream_ids.len();
        let processed = total.min(MAX_WITHDRAW_ALL_BATCH);
        let remaining = total - processed;

        for stream_id in stream_ids.iter().take(processed) {
            let mut stream = match load_stream(&env, stream_id) {
                Some(s) => s,
                None => continue,
            };

            // PROD-01: skip streams whose receipt has been transferred away.
            if receipt_owner(&env, &stream) != employee {
                continue;
            }
            if let Some(c) = mark_cliff_reached(&env, stream.id, now) {
                events::cliff_reached(&env, stream.id, c);
            }

            // Skip streams that cannot be withdrawn from
            if stream.status == StreamStatus::Cancelled || stream.status == StreamStatus::Paused {
                continue;
            }

            // Only Active and Exhausted streams are eligible
            if stream.status != StreamStatus::Active && stream.status != StreamStatus::Exhausted {
                continue;
            }

            let amount = stream_claimable_amount(&env, &stream, now);
            if amount == 0 {
                continue;
            }

            assert!(!stream.locked, "{}", ERR_REENTRANT);
            stream.locked = true;
            save_stream(&env, &stream);

            stream.withdrawn = stream
                .withdrawn
                .checked_add(amount)
                .expect(ERR_OVERFLOW);
            stream.last_withdraw_time = accrual_start(&env, stream.id, now);
            // Clear any banked pre-rate-change accrual now that it has been paid out.
            stream.pending_accrual = 0;
            if stream.withdrawn >= stream.deposit {
                set_stream_ended_at(&env, stream_id, now);
                stream.status = StreamStatus::Exhausted;
            }

            // SC-113: honour the split configuration for split streams.
            payout(&env, &stream, &employee, amount);
            maybe_auto_topup(&env, &mut stream, now);

            stream.locked = false;
            save_stream(&env, &stream);
            events::withdrawn(&env, stream_id, &employee, amount);

            results.push_back(amount);
        }

        // Signal how many streams were left unprocessed so callers can loop.
        events::withdraw_all_chunked(&env, &employee, processed, remaining);
        results
    }

    /// Employer tops up an active stream with additional funds.
    ///
    /// Increases `deposit` by `amount`. The stream's rate and timeline are
    /// unchanged; the extra funds simply extend how long the stream can run.
    ///
    /// The employer must approve the stream contract as a spender for at least
    /// `amount` tokens before calling this function.  An explicit allowance
    /// pre-check (SEC-23) is performed before the `transfer_from` call so that
    /// insufficient allowance produces a clear error message and no state is
    /// mutated.
    ///
    /// # Parameters
    /// - `employer` — must match the stream's employer (requires auth)
    /// - `stream_id` — ID of the stream to top up
    /// - `amount` — additional tokens to deposit (must be > 0)
    ///
    /// # Errors
    /// - Panics if stream not found
    /// - Panics if caller is not the stream's employer
    /// - E005 if stream is Cancelled
    /// - E006 if stream is Exhausted
    /// - Panics if `amount` ≤ 0
    /// - Panics with "insufficient allowance" if the employer has not approved enough
    /// - Panics if the token transfer fails
    pub fn top_up(
        env: Env,
        employer: Address,
        stream_id: u64,
        amount: i128,
        low_balance_threshold: Option<i128>,
    ) {
        employer.require_auth();
        validate_top_up(amount);
        let mut stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        assert_eq!(stream.employer, employer, "{}", ERR_NOT_EMPLOYER);
        assert_payroll_stream(&env, stream_id);
        assert!(
            stream.status != StreamStatus::Cancelled,
            "{}",
            ERR_STREAM_CANCELLED
        );
        assert!(
            stream.status != StreamStatus::Exhausted,
            "{}",
            ERR_STREAM_EXHAUSTED
        );

        let this = env.current_contract_address();
        let token_client = token::Client::new(&env, &stream.token);
        // SEC-23: pre-check allowance so the contract can emit a clear error
        // before any state is mutated, rather than letting the token contract
        // fail deep inside a cross-contract call.
        let allowed = token_client.allowance(&employer, &this);
        assert!(
            allowed >= amount,
            "insufficient allowance: employer must approve the stream contract for at least the top-up amount"
        );
        token_client.transfer_from(&this, &employer, &this, &amount);

        stream.deposit = stream.deposit.checked_add(amount).expect(ERR_OVERFLOW);
        if let Some(threshold) = low_balance_threshold {
            stream.low_balance_threshold = threshold;
        }
        save_stream(&env, &stream);
        events::topped_up(&env, stream_id, &employer, amount);
    }

    /// Update the low-balance alert threshold for a stream.
    ///
    /// The employer can adjust or disable the alert threshold at any time
    /// without topping up. A threshold of 0 disables the alert.
    ///
    /// # Parameters
    /// - `employer` — must match the stream's employer (requires auth)
    /// - `stream_id` — ID of the stream to update
    /// - `threshold` — new alert threshold in deposit tokens (≥ 0; 0 disables alert)
    ///
    /// # Errors
    /// - Panics if caller is not the stream's employer (E018)
    /// - Panics if stream not found (E015)
    /// - Panics if stream is Cancelled (E005) or Exhausted (E006)
    /// - Panics if threshold is negative
    pub fn set_low_balance_threshold(env: Env, employer: Address, stream_id: u64, threshold: i128) {
        employer.require_auth();
        assert!(threshold >= 0, "threshold must be non-negative");

        let mut stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        assert_eq!(stream.employer, employer, "{}", ERR_NOT_EMPLOYER);
        assert!(
            stream.status != StreamStatus::Cancelled,
            "{}",
            ERR_STREAM_CANCELLED
        );
        assert!(
            stream.status != StreamStatus::Exhausted,
            "{}",
            ERR_STREAM_EXHAUSTED
        );

        let old_threshold = stream.low_balance_threshold;
        // SC-107: the threshold is a cold field; persist it to the cold entry.
        save_stream_cold(&env, stream_id, threshold, stream.pause_reason.clone());
        events::threshold_updated(&env, stream_id, old_threshold, threshold);
    }

    /// Update the low-balance alert threshold for multiple streams atomically.
    ///
    /// All updates succeed or the whole call reverts. Each stream must belong
    /// to `employer` and be non-terminal (Active or Paused). A threshold of 0
    /// disables the alert for that stream.
    ///
    /// # Parameters
    /// - `employer` — must own every stream in `updates` (requires auth once)
    /// - `updates` — 1–50 `(stream_id, threshold)` pairs
    ///
    /// # Errors
    /// - Panics if `updates` is empty
    /// - Panics with E029 if `updates` contains more than 50 entries
    /// - Panics if any threshold is negative
    /// - E015 if any stream is not found
    /// - E018 if any stream does not belong to `employer`
    /// - E020 if any stream is Cancelled or Exhausted
    pub fn set_low_balance_threshold_batch(
        env: Env,
        employer: Address,
        updates: Vec<(u64, i128)>,
    ) {
        employer.require_auth();
        assert!(!updates.is_empty(), "updates must not be empty");
        assert!(updates.len() <= MAX_BATCH_SIZE, "{}", ERR_BATCH_TOO_LARGE);

        // Validate every entry before mutating any state so the batch is
        // all-or-nothing.
        let mut validated: Vec<(Stream, i128)> = Vec::new(&env);
        for (stream_id, threshold) in updates.iter() {
            assert!(threshold >= 0, "threshold must be non-negative");
            let stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
            assert_eq!(stream.employer, employer, "{}", ERR_NOT_EMPLOYER);
            assert!(
                stream.status == StreamStatus::Active || stream.status == StreamStatus::Paused,
                "{}",
                ERR_STREAM_ALREADY_ENDED
            );
            validated.push_back((stream, threshold));
        }

        for (mut stream, threshold) in validated.iter() {
            let old_threshold = stream.low_balance_threshold;
            stream.low_balance_threshold = threshold;
            save_stream(&env, &stream);
            events::threshold_updated(&env, stream.id, old_threshold, threshold);
        }
    }

    /// Employer pre-authorizes recurring top-ups for a stream.
    ///
    /// After each withdraw, if `deposit - withdrawn < trigger_threshold`, the
    /// contract pulls `topup_amount` from the employer via `transfer_from`,
    /// until `max_total` has been transferred in total. The employer must
    /// approve the stream contract as spender for at least that allowance.
    /// Calling again replaces the configuration and resets the running total.
    ///
    /// # Parameters
    /// - `employer` — must match the stream's employer (requires auth)
    /// - `stream_id` — ID of the stream
    /// - `trigger_threshold` — remaining balance below which to top up (> 0)
    /// - `topup_amount` — amount per top-up (> 0, ≤ `max_total`)
    /// - `max_total` — cap on cumulative auto top-ups (> 0)
    ///
    /// # Errors
    /// - Panics if stream not found or caller is not the employer
    /// - E005 if stream is Cancelled
    /// - E025 if parameters are invalid
    pub fn set_auto_topup(
        env: Env,
        employer: Address,
        stream_id: u64,
        trigger_threshold: i128,
        topup_amount: i128,
        max_total: i128,
    ) {
        employer.require_auth();
        assert!(
            trigger_threshold > 0 && topup_amount > 0 && topup_amount <= max_total,
            "{}",
            ERR_INVALID_AUTO_TOPUP
        );
        let stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        assert_eq!(stream.employer, employer, "{}", ERR_NOT_EMPLOYER);
        assert_payroll_stream(&env, stream_id);
        assert!(
            stream.status != StreamStatus::Cancelled,
            "{}",
            ERR_STREAM_CANCELLED
        );
        set_auto_topup(
            &env,
            stream_id,
            &AutoTopupConfig {
                trigger_threshold,
                topup_amount,
                max_total,
                total_topped_up: 0,
            },
        );
        events::auto_topup_set(&env, stream_id, true);
    }

    /// Employer revokes a stream's recurring top-up authorization.
    ///
    /// # Errors
    /// - Panics if stream not found or caller is not the employer
    /// - E026 if no auto top-up is configured
    pub fn cancel_auto_topup(env: Env, employer: Address, stream_id: u64) {
        employer.require_auth();
        let stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        assert_eq!(stream.employer, employer, "{}", ERR_NOT_EMPLOYER);
        assert!(
            get_auto_topup(&env, stream_id).is_some(),
            "{}",
            ERR_NO_AUTO_TOPUP
        );
        remove_auto_topup(&env, stream_id);
        events::auto_topup_set(&env, stream_id, false);
    }

    /// Returns the stream's recurring auto top-up configuration, if any.
    ///
    /// # Parameters
    /// - `stream_id` — ID of the stream to query
    ///
    /// # Returns
    /// `Some(AutoTopupConfig)` if configured, or `None` if no auto top-up is set.
    pub fn get_auto_topup_config(env: Env, stream_id: u64) -> Option<AutoTopupConfig> {
        get_auto_topup(&env, stream_id)
    }

    /// Alias for [`get_auto_topup_config`].
    pub fn get_auto_topup(env: Env, stream_id: u64) -> Option<AutoTopupConfig> {
        Self::get_auto_topup_config(env, stream_id)
    }

    /// Employer pauses an active stream, stopping token accrual.
    ///
    /// The employee cannot withdraw while the stream is paused. Call
    /// [`resume_stream`] to restart accrual; paused time is excluded from
    /// the claimable calculation.
    ///
    /// # Parameters
    /// - `employer` — must match the stream's employer (requires auth)
    /// - `stream_id` — ID of the stream to pause
    /// - `pause_reason` — optional reason for pausing (regulatory compliance and dispute resolution)
    ///
    /// # Errors
    /// - Panics if stream not found
    /// - Panics if caller is not the stream's employer
    /// - Panics if stream is not Active
    pub fn pause_stream(
        env: Env,
        employer: Address,
        stream_id: u64,
        pause_reason: Option<soroban_sdk::String>,
    ) {
        employer.require_auth();
        assert_not_immutable(&env, stream_id);
        let mut stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        assert_eq!(stream.employer, employer, "{}", ERR_NOT_EMPLOYER);
        assert_eq!(
            stream.status,
            StreamStatus::Active,
            "{}",
            ERR_STREAM_NOT_ACTIVE
        );
        if get_stream_type(&env, stream_id) == StreamType::LinearVest {
            stream.last_withdraw_time = accrual_start(&env, stream.id, env.ledger().timestamp());
        }
        stream.status = StreamStatus::Paused;
        save_stream(&env, &stream);
        // SC-107: the pause reason is a cold field; persist it separately.
        save_stream_cold(
            &env,
            stream_id,
            stream.low_balance_threshold,
            pause_reason,
        );
        events::stream_status_changed(&env, stream_id, &StreamStatus::Paused);
        // PROD-59: emit reason so employee dashboard and notification service can surface it.
        if let Some(reason) = &pause_reason {
            events::stream_paused_with_reason(&env, stream_id, reason);
        }
    }

    /// Employer pauses multiple Active streams atomically.
    ///
    /// Every stream must exist, belong to `employer`, and be Active. If any
    /// stream fails validation, the transaction reverts all status changes.
    ///
    /// # Parameters
    /// - `employer` — must own every stream (requires auth once)
    /// - `stream_ids` — IDs of 1–50 streams to pause
    ///
    /// # Errors
    /// - Panics if `stream_ids` is empty or exceeds 50 entries
    /// - Panics if any stream is not found, does not belong to `employer`, or is not Active
    pub fn pause_stream_batch(env: Env, employer: Address, stream_ids: Vec<u64>) {
        employer.require_auth();
        assert!(!stream_ids.is_empty(), "stream_ids must not be empty");
        assert!(
            stream_ids.len() <= get_max_batch_size(&env),
            "{}",
            ERR_BATCH_TOO_LARGE
        );

        let now = env.ledger().timestamp();
        for stream_id in stream_ids.iter() {
            assert_not_immutable(&env, stream_id);
            let mut stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
            assert_eq!(stream.employer, employer, "{}", ERR_NOT_EMPLOYER);
            assert_eq!(
                stream.status,
                StreamStatus::Active,
                "{}",
                ERR_STREAM_NOT_ACTIVE
            );

            if get_stream_type(&env, stream_id) == StreamType::LinearVest {
                stream.last_withdraw_time = accrual_start(&env, stream.id, now);
            }
            stream.status = StreamStatus::Paused;
            save_stream(&env, &stream);
            events::stream_status_changed(&env, stream_id, &StreamStatus::Paused);
        }
    }

    /// Employer resumes a paused stream, restarting token accrual.
    ///
    /// `last_withdraw_time` is reset to the current ledger timestamp so that
    /// the paused interval is excluded from future claimable calculations.
    ///
    /// # Parameters
    /// - `employer` — must match the stream's employer (requires auth)
    /// - `stream_id` — ID of the stream to resume
    ///
    /// # Errors
    /// - Panics if stream not found
    /// - Panics if caller is not the stream's employer
    /// - Panics if stream is not Paused
    pub fn resume_stream(env: Env, employer: Address, stream_id: u64) {
        employer.require_auth();
        let mut stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        assert_eq!(stream.employer, employer, "{}", ERR_NOT_EMPLOYER);
        assert_eq!(
            stream.status,
            StreamStatus::Paused,
            "{}",
            ERR_STREAM_NOT_PAUSED
        );
        let now = env.ledger().timestamp();
        if get_stream_type(&env, stream_id) == StreamType::LinearVest {
            let paused_for = now.saturating_sub(stream.last_withdraw_time);
            stream.start_time = stream
                .start_time
                .checked_add(paused_for)
                .expect(ERR_OVERFLOW);
            stream.stop_time = stream
                .stop_time
                .checked_add(paused_for)
                .expect(ERR_OVERFLOW);
        }
        stream.last_withdraw_time = accrual_start(&env, stream.id, now);
        stream.status = StreamStatus::Active;
        save_stream(&env, &stream);
        // SC-107: clear the cold pause reason on resume.
        save_stream_cold(&env, stream_id, stream.low_balance_threshold, None);
        events::stream_status_changed(&env, stream_id, &StreamStatus::Active);
    }

    /// Employer resumes multiple Paused streams atomically.
    ///
    /// Every stream must exist, belong to `employer`, and be Paused. If any
    /// stream fails validation, the transaction reverts all status changes.
    /// Each stream's accrual clock restarts at the current ledger timestamp.
    ///
    /// # Parameters
    /// - `employer` — must own every stream (requires auth once)
    /// - `stream_ids` — IDs of 1–50 streams to resume
    ///
    /// # Errors
    /// - Panics if `stream_ids` is empty or exceeds 50 entries
    /// - Panics if any stream is not found, does not belong to `employer`, or is not Paused
    pub fn resume_stream_batch(env: Env, employer: Address, stream_ids: Vec<u64>) {
        employer.require_auth();
        assert!(!stream_ids.is_empty(), "stream_ids must not be empty");
        assert!(
            stream_ids.len() <= get_max_batch_size(&env),
            "{}",
            ERR_BATCH_TOO_LARGE
        );

        let now = env.ledger().timestamp();
        for stream_id in stream_ids.iter() {
            let mut stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
            assert_eq!(stream.employer, employer, "{}", ERR_NOT_EMPLOYER);
            assert_eq!(
                stream.status,
                StreamStatus::Paused,
                "{}",
                ERR_STREAM_NOT_PAUSED
            );

            if get_stream_type(&env, stream_id) == StreamType::LinearVest {
                let paused_for = now.saturating_sub(stream.last_withdraw_time);
                stream.start_time = stream
                    .start_time
                    .checked_add(paused_for)
                    .expect(ERR_OVERFLOW);
                stream.stop_time = stream
                    .stop_time
                    .checked_add(paused_for)
                    .expect(ERR_OVERFLOW);
            }
            stream.last_withdraw_time = accrual_start(&env, stream.id, now);
            stream.status = StreamStatus::Active;
            save_stream(&env, &stream);
            events::stream_status_changed(&env, stream_id, &StreamStatus::Active);
        }
    }

    /// Employer updates the `rate_per_second` on an Active or Paused stream.
    ///
    /// Before changing the rate, any tokens accrued since the last withdrawal
    /// are settled by computing the elapsed claimable amount and adding it to
    /// `pending_accrual`. This ensures the employee retains full access to
    /// earnings at the old rate and will accrue at the new rate going forward.
    /// `last_withdraw_time` is then reset to the current timestamp.
    ///
    /// # Parameters
    /// - `employer` — must match the stream's employer (requires auth)
    /// - `stream_id` — ID of the stream to update
    /// - `new_rate` — new `rate_per_second` value (1 – 1,000,000,000)
    ///
    /// # Errors
    /// - Panics if stream not found
    /// - Panics if caller is not the stream's employer
    /// - Panics if stream is not Active or Paused
    /// - E001 if `new_rate` ≤ 0
    /// - E008 if `new_rate` > 1,000,000,000
    pub fn update_rate(env: Env, employer: Address, stream_id: u64, new_rate: i128) {
        employer.require_auth();
        validate_rate(new_rate);

        let mut stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        assert_eq!(stream.employer, employer, "{}", ERR_NOT_EMPLOYER);
        assert!(
            stream.status == StreamStatus::Active || stream.status == StreamStatus::Paused,
            "stream not active or paused"
        );
        assert_payroll_stream(&env, stream_id);

        let now = env.ledger().timestamp();

        // Bank everything claimable at the old rate into pending_accrual so the
        // employee can still claim it after the rate changes. `claimable_amount`
        // already includes the previously banked `pending_accrual`, so it
        // replaces (not adds to) the old value — adding it double-counted
        // earnings on every rate change.
        stream.pending_accrual = stream_claimable_amount(&env, &stream, now);

        // Reset last_withdraw_time so future claimable is measured from now
        // at the new rate only.
        stream.last_withdraw_time = accrual_start(&env, stream.id, now);

        let old_rate = active_rate_at(&env, stream_id, &stream, now);
        stream.rate_per_second = new_rate;
        save_stream(&env, &stream);
        events::rate_updated(&env, stream_id, old_rate, new_rate);
    }

    /// Employer installs a forward schedule of automatic rate changes (SC-79).
    ///
    /// The schedule is a sorted `Vec<(timestamp, rate)>`; at each timestamp the
    /// active rate advances automatically without further employer action.
    /// Timestamps must be strictly increasing and in the future, and each rate
    /// must be within the valid range. Replaces any existing schedule.
    ///
    /// # Parameters
    /// - `employer` — must match the stream's employer (requires auth)
    /// - `stream_id` — ID of the stream
    /// - `schedule` — sorted `(timestamp, rate)` pairs
    ///
    /// # Errors
    /// - E015 if the stream does not exist
    /// - E018 if the caller is not the stream's employer
    /// - E036 if the schedule is empty, unsorted, or contains an invalid rate
    pub fn set_rate_schedule(
        env: Env,
        employer: Address,
        stream_id: u64,
        schedule: Vec<(u64, i128)>,
    ) {
        employer.require_auth();
        let stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        assert_eq!(stream.employer, employer, "{}", ERR_NOT_EMPLOYER);
        assert_payroll_stream(&env, stream_id);
        validate_rate_schedule(&schedule);
        set_rate_schedule(&env, stream_id, &schedule);
        events::rate_schedule_set(&env, stream_id, schedule.len());
    }

    /// Employer updates the hard stop time of an Active stream.
    ///
    /// Set `new_stop_time` to 0 to make the stream indefinite. A nonzero stop
    /// time cannot precede the stream's last withdrawal, which is the current
    /// accrual baseline.
    ///
    /// # Parameters
    /// - `employer` — must match the stream's employer (requires auth)
    /// - `stream_id` — ID of the stream to update
    /// - `new_stop_time` — Unix timestamp in seconds, or 0 for no hard stop
    ///
    /// # Errors
    /// - E015 if the stream does not exist
    /// - E017 if the stream is not Active
    /// - E018 if the caller is not the stream's employer
    /// - E039 if a nonzero `new_stop_time` precedes `last_withdraw_time`
    /// - E030 (`ERR_STOP_TIME_TOO_FAR`) if a nonzero `new_stop_time` is more than
    ///   `MAX_STOP_TIME_OFFSET` (10 years) after the current ledger time; exactly
    ///   at the cap is accepted (SC-111)
    pub fn update_stop_time(env: Env, employer: Address, stream_id: u64, new_stop_time: u64) {
        employer.require_auth();

        let mut stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        assert_eq!(stream.employer, employer, "{}", ERR_NOT_EMPLOYER);
        assert_eq!(
            stream.status,
            StreamStatus::Active,
            "{}",
            ERR_STREAM_NOT_ACTIVE
        );
        assert!(
            new_stop_time == 0 || new_stop_time >= stream.last_withdraw_time,
            "{}",
            ERR_INVALID_STOP_TIME
        );
        // SC-111: cap how far the stop time can be pushed out (10 years from now).
        validate_stop_time_cap(new_stop_time, env.ledger().timestamp());

        let old_stop_time = stream.stop_time;
        stream.stop_time = new_stop_time;
        save_stream(&env, &stream);
        events::stop_time_updated(&env, stream_id, old_stop_time, new_stop_time);
    }

    /// Employer updates the hard stop time of multiple Active streams atomically.
    ///
    /// Applies the same validation as [`update_stop_time`] to each entry. All
    /// updates succeed or all revert; a single invalid entry reverts the whole
    /// batch. Emits a `stop_time_updated` event per changed stream.
    ///
    /// # Parameters
    /// - `employer` — must own every stream (requires auth once)
    /// - `updates` — list of `(stream_id, new_stop_time)` pairs; 1–50 entries
    ///
    /// # Errors
    /// - Panics if `updates` is empty or exceeds the configured batch size
    /// - E015 if any stream does not exist
    /// - E017 if any stream is not Active
    /// - E018 if any stream is not owned by `employer`
    /// - E039 if a nonzero `new_stop_time` precedes `last_withdraw_time`
    /// - E030 (`ERR_STOP_TIME_TOO_FAR`) if a nonzero `new_stop_time` is more than
    ///   `MAX_STOP_TIME_OFFSET` (10 years) after the current ledger time (SC-111)
    pub fn update_stop_time_batch(env: Env, employer: Address, updates: Vec<(u64, u64)>) {
        employer.require_auth();
        assert!(!updates.is_empty(), "{}", ERR_EMPTY_PARAMS);
        assert!(
            updates.len() <= get_max_batch_size(&env),
            "{}",
            ERR_BATCH_TOO_LARGE
        );

        for (stream_id, new_stop_time) in updates.iter() {
            let mut stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
            assert_eq!(stream.employer, employer, "{}", ERR_NOT_EMPLOYER);
            assert_eq!(
                stream.status,
                StreamStatus::Active,
                "{}",
                ERR_STREAM_NOT_ACTIVE
            );
            assert!(
                new_stop_time == 0 || new_stop_time >= stream.last_withdraw_time,
                "{}",
                ERR_INVALID_STOP_TIME
            );
            // SC-111: same 10-year cap as `update_stop_time`.
            validate_stop_time_cap(new_stop_time, env.ledger().timestamp());

            let old_stop_time = stream.stop_time;
            stream.stop_time = new_stop_time;
            save_stream(&env, &stream);
            events::stop_time_updated(&env, stream_id, old_stop_time, new_stop_time);
        }
    }

    /// Employer cancels a stream and reclaims unstreamed funds.    ///
    /// The employee receives all tokens earned up to the cancellation time.
    /// The employer is refunded the remaining deposit. Works on both Active
    /// and Paused streams.
    ///
    /// # Parameters
    /// - `employer` — must match the stream's employer (requires auth)
    /// - `stream_id` — ID of the stream to cancel
    /// - `cancel_reason` — optional advisory reason symbol recorded on-chain for
    ///   auditing and reporting consistency. Callers are encouraged to use one of
    ///   the standard [`CancelReason`] values (`role_ended`, `dispute`, `error`,
    ///   `funding_stopped`, `mutual_agreement`, `other`), but this is **advisory
    ///   only**: no validation is performed and any `Symbol` is accepted and
    ///   recorded verbatim. See `docs/events-schema.md` for the standard set.
    ///
    /// # Errors
    /// - Panics if stream not found
    /// - Panics if caller is not the stream's employer
    /// - Panics if stream is already Cancelled or Exhausted
    pub fn cancel_stream(env: Env, employer: Address, stream_id: u64, cancel_reason: Option<Symbol>) {
        employer.require_auth();
        assert_not_immutable(&env, stream_id);
        let mut stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        assert_eq!(stream.employer, employer, "{}", ERR_NOT_EMPLOYER);
        assert!(
            stream.status == StreamStatus::Active || stream.status == StreamStatus::Paused,
            "{}",
            ERR_STREAM_ALREADY_ENDED
        );

        let now = env.ledger().timestamp();
        if let Some(c) = mark_cliff_reached(&env, stream.id, now) {
            events::cliff_reached(&env, stream.id, c);
        }
        let claimable = stream_claimable_amount(&env, &stream, now);
        let token_client = token::Client::new(&env, &stream.token);

        // SC-112: settle the employee's earned-but-unwithdrawn amount first so
        // that no earned funds can be stranded by the refund computation.
        if claimable > 0 {
            token_client.transfer(
                &env.current_contract_address(),
                &receipt_owner(&env, &stream),
                &claimable,
            );
            stream.withdrawn = stream.withdrawn.checked_add(claimable).expect(ERR_OVERFLOW);
        }

        // SC-112: refund the full remaining deposit. Integer accrual rounding
        // can leave tiny dust in `deposit - withdrawn`; refunding the exact
        // remainder guarantees that `claimable + refund == deposit`, so no
        // funds are permanently locked in the contract due to rounding.
        let refund = utils::cancel_refund(&stream);
        if refund > 0 {
            token_client.transfer(&env.current_contract_address(), &employer, &refund);
        }

        set_stream_ended_at(&env, stream_id, now);
        stream.status = StreamStatus::Cancelled;
        assert_accounting_invariant(&env, &stream, now);
        save_stream(&env, &stream);
        // The reason is advisory: it is recorded on-chain for reporting
        // consistency but never validated or enforced.
        events::stream_cancelled(&env, stream_id, claimable, refund, cancel_reason);
    }

    /// Employer cancels multiple streams atomically in a single transaction.
    ///
    /// Mirrors `create_streams_batch`: all cancellations succeed or all revert.
    /// The employer pays each employee their earned share and is refunded the
    /// remainder for every stream in the batch. Cheaper than N individual
    /// `cancel_stream` calls for N ≥ 2 because Stellar charges one base fee
    /// per transaction.
    ///
    /// # Parameters
    /// - `employer` — employer address; must own every stream in the list (requires auth once)
    /// - `stream_ids` — IDs of 1–50 streams to cancel
    ///
    /// # Errors
    /// - Panics if `stream_ids` is empty
    /// - Panics with E029 if `stream_ids` contains more than 50 entries
    /// - Panics if any stream is not found
    /// - Panics if any stream does not belong to `employer`
    /// - Panics if any stream is already Cancelled or Exhausted
    pub fn cancel_streams_batch(env: Env, employer: Address, stream_ids: Vec<u64>) {
        employer.require_auth();
        assert!(!stream_ids.is_empty(), "stream_ids must not be empty");
        assert!(
            stream_ids.len() <= get_max_batch_size(&env),
            "{}",
            ERR_BATCH_TOO_LARGE
        );

        let now = env.ledger().timestamp();

        for stream_id in stream_ids.iter() {
            assert_not_immutable(&env, stream_id);
            let mut stream = load_stream(&env, stream_id).expect("stream not found");
            assert_eq!(stream.employer, employer, "not the employer");
            assert!(
                stream.status == StreamStatus::Active || stream.status == StreamStatus::Paused,
                "stream already ended"
            );

            let claimable = stream_claimable_amount(&env, &stream, now);
            let token_client = token::Client::new(&env, &stream.token);

            // SC-112: settle the employee's earned-but-unwithdrawn amount first
            // so that no earned funds can be stranded by the refund computation.
            if claimable > 0 {
                token_client.transfer(
                    &env.current_contract_address(),
                    &receipt_owner(&env, &stream),
                    &claimable,
                );
                stream.withdrawn = stream.withdrawn.checked_add(claimable).expect(ERR_OVERFLOW);
            }

            // SC-112: refund the full remaining deposit so integer rounding
            // dust is never locked; `claimable + refund == deposit` exactly.
            let refund = utils::cancel_refund(&stream);
            if refund > 0 {
                token_client.transfer(&env.current_contract_address(), &employer, &refund);
            }

            set_stream_ended_at(&env, stream_id, now);
            stream.status = StreamStatus::Cancelled;
            assert_accounting_invariant(&env, &stream, now);
            save_stream(&env, &stream);
            events::stream_status_changed(&env, stream_id, &StreamStatus::Cancelled);
        }
    }

    /// Archive a closed stream, moving its data from persistent to temporary
    /// (cheaper-rent) storage after a 30-day waiting period. Only Cancelled or
    /// Exhausted streams are eligible; archived streams are still readable via
    /// [`get_stream`].
    ///
    /// # Parameters
    /// - `employer` — must match the stream's employer (requires auth)
    /// - `stream_id` — ID of the stream to archive
    ///
    /// # Errors
    /// - Panics if stream not found
    /// - Panics if caller is not the stream's employer
    /// - E030 if stream is not Cancelled or Exhausted
    /// - E031 if the 30-day waiting period has not elapsed
    pub fn archive_stream(env: Env, employer: Address, stream_id: u64) {
        employer.require_auth();
        let stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        assert_eq!(stream.employer, employer, "{}", ERR_NOT_EMPLOYER);
        assert!(
            stream.status == StreamStatus::Cancelled || stream.status == StreamStatus::Exhausted,
            "{}",
            ERR_STREAM_NOT_ENDED
        );
        let now = env.ledger().timestamp();
        let ended_at = get_stream_ended_at(&env, stream_id).unwrap_or(0);
        assert!(
            ended_at > 0 && now >= ended_at.saturating_add(get_archive_wait_period(&env)),
            "{}",
            ERR_ARCHIVE_TOO_EARLY
        );
        let key = DataKey::Stream(stream_id);
        env.storage().temporary().set(&key, &stream);
        env.storage().persistent().remove(&key);
        events::stream_archived(&env, stream_id);
    }

    /// Employer transfers ownership of a stream to a new employer address.
    ///
    /// Enables employer account rotation or business acquisition without
    /// cancelling and recreating existing streams. The stream's terms
    /// (rate, deposit, employee) are unchanged; only the `employer` field
    /// and the `EmployerStreams` index are updated.
    ///
    /// # Parameters
    /// - `employer` — current employer; must own the stream (requires auth)
    /// - `stream_id` — ID of the stream to transfer
    /// - `new_employer` — address that will become the new employer
    ///
    /// # Errors
    /// - Panics if stream not found
    /// - Panics if `employer` auth fails
    /// - E018 if `employer` does not match the stream's employer
    /// - E020 if stream is Cancelled or Exhausted
    /// - E028 if `new_employer` equals the stream's employee
    pub fn transfer_stream(env: Env, employer: Address, stream_id: u64, new_employer: Address) {
        employer.require_auth();
        let mut stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        assert_eq!(stream.employer, employer, "{}", ERR_NOT_EMPLOYER);
        assert!(
            stream.status == StreamStatus::Active || stream.status == StreamStatus::Paused,
            "{}",
            ERR_STREAM_ALREADY_ENDED
        );
        assert_ne!(
            new_employer, stream.employee,
            "{}",
            ERR_NEW_EMPLOYER_IS_EMPLOYEE
        );

        // Update EmployerStreams index: remove stream_id from old employer, add to new.
        remove_employer_stream(&env, &employer, stream_id);
        index_employer_stream(&env, &new_employer, stream_id);
        // Keep the employer+token composite index consistent (SC-110).
        remove_employer_token_stream(&env, &employer, &stream.token, stream_id);
        index_employer_token_stream(&env, &new_employer, &stream.token, stream_id);

        // Update the stream record.
        stream.employer = new_employer.clone();
        save_stream(&env, &stream);

        events::stream_transferred(&env, stream_id, &employer, &new_employer);
    }

    /// Settle an Active stream whose configured `stop_time` has been reached.
    ///
    /// Callable by anyone. Once `stop_time` has been reached, pays any remaining
    /// claimable tokens to the current receipt holder and transitions the stream
    /// from Active to Exhausted. This lets keepers settle streams without employee
    /// authorization.
    ///
    /// # Parameters
    /// - `stream_id` — ID of the stream to settle
    ///
    /// # Errors
    /// - Panics if stream not found
    /// - Panics if stream is not Active
    /// - Panics if `stop_time` is 0 or has not yet been reached
    pub fn settle_stream(env: Env, stream_id: u64) {
        let mut stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        assert_eq!(stream.status, StreamStatus::Active, "stream not active");

        let now = env.ledger().timestamp();
        assert!(
            stream.stop_time > 0 && now >= stream.stop_time,
            "stop_time not reached"
        );
        if let Some(c) = mark_cliff_reached(&env, stream.id, now) {
            events::cliff_reached(&env, stream.id, c);
        }

        let amount = stream_claimable_amount(&env, &stream, now);
        if amount > 0 {
            assert!(!stream.locked, "{}", ERR_REENTRANT);
            stream.locked = true;
            save_stream(&env, &stream);

            // SC-73: increment `withdrawn` exactly once, before the transfer.
            stream.withdrawn = stream
                .withdrawn
                .checked_add(amount)
                .expect(ERR_OVERFLOW);
            stream.last_withdraw_time = accrual_start(&env, stream.id, now);
            stream.pending_accrual = 0;

            let token_client = token::Client::new(&env, &stream.token);
            token_client.transfer(
                &env.current_contract_address(),
                &receipt_owner(&env, &stream),
                &amount,
            );
        }

        // SC-73: do NOT add `amount` to `withdrawn` again here — it was already
        // accounted for above. Only finalise the stream state.
        set_stream_ended_at(&env, stream_id, now);
        stream.status = StreamStatus::Exhausted;
        stream.locked = false;
        assert_accounting_invariant(&env, &stream, now);
        save_stream(&env, &stream);
        if amount > 0 {
            let owner = receipt_owner(&env, &stream);
            events::withdrawn(&env, stream_id, &owner, amount);
            let remaining = stream.deposit - stream.withdrawn;
            if stream.low_balance_threshold > 0 && remaining < stream.low_balance_threshold {
                events::low_balance(
                    &env,
                    stream_id,
                    &stream.employer,
                    remaining,
                    stream.low_balance_threshold,
                );
            }
        }
        events::stream_status_changed(&env, stream_id, &StreamStatus::Exhausted);
    }

    /// Admin batch-expires streams that have passed their stop_time + grace period
    /// and have no remaining claimable tokens.
    ///
    /// This is a keeper / janitor function for high-volume deployments. Expired
    /// streams occupy persistent storage and show as Active even though they will
    /// never pay out again. Calling this reclaims storage and keeps off-chain
    /// indexes accurate.
    ///
    /// Eligible criteria (ALL must be true):
    /// - `stop_time > 0`
    /// - `now > stop_time + GRACE_PERIOD` (7-day default grace period)
    /// - `claimable == 0` (employee has nothing left to claim)
    /// - stream status is `Active` (Paused streams are skipped — they may still
    ///   have accrued value the employee has not yet claimed)
    ///
    /// Ineligible streams in the batch are **silently skipped** — the call never
    /// reverts due to a single ineligible entry.
    ///
    /// Expired streams are transitioned to `Exhausted` (not `Cancelled`). The
    /// employee earned nothing at the time of expiry so no cancellation split
    /// is performed. A `stream_expired` event is emitted for each stream that
    /// is transitioned.
    ///
    /// # Parameters
    /// - `admin` — must match the stored admin (requires auth)
    /// - `nonce` — current admin nonce; consumed even if every stream is skipped
    /// - `stream_ids` — IDs of streams to evaluate; ineligible ones are skipped
    ///
    /// # Errors
    /// - Panics if `admin` auth fails or does not match the stored admin
    /// - E009 if `nonce` does not match the stored admin nonce
    pub fn expire_streams(env: Env, admin: Address, nonce: u64, stream_ids: Vec<u64>) {
        admin.require_auth();
        let stored_admin = get_admin(&env);
        assert_eq!(admin, stored_admin, "{}", ERR_NOT_ADMIN);
        consume_admin_nonce(&env, nonce);

        let now = env.ledger().timestamp();
        let mut expired: u32 = 0;
        let mut skipped: u32 = 0;

        for stream_id in stream_ids.iter() {
            // Load stream; skip if not found (defensive — IDs are caller-supplied).
            let mut stream = match load_stream(&env, stream_id) {
                Some(s) => s,
                None => {
                    skipped += 1;
                    continue;
                }
            };

            // Eligibility check — skip ineligible streams without reverting.
            // 1. Must have a hard stop_time.
            if stream.stop_time == 0 {
                skipped += 1;
                continue;
            }
            // 2. Grace period must have elapsed.
            if now <= stream.stop_time.saturating_add(get_grace_period(&env)) {
                continue;
            }
            // 3. Must still be Active (Paused streams could have pending accrual).
            if stream.status != StreamStatus::Active {
                skipped += 1;
                continue;
            }
            // 4. No tokens left for the employee to claim.
            if stream_claimable_amount(&env, &stream, now) > 0 {
                skipped += 1;
                continue;
            }

            set_stream_ended_at(&env, stream_id, now);
            stream.status = StreamStatus::Exhausted;
            save_stream(&env, &stream);
            events::stream_expired(&env, stream_id);
            expired += 1;
        }

        events::streams_expired_batch(&env, expired, skipped);
    }

    /// Read the full state of a stream by ID.
    ///
    /// # Parameters
    /// - `stream_id` — ID of the stream to read
    ///
    /// # Returns
    /// The [`Stream`] struct.
    ///
    /// # Errors
    /// - Panics if stream not found
    pub fn get_stream(env: Env, stream_id: u64) -> Stream {
        // SC-107: merge cold fields back into the hot struct for callers.
        load_stream_with_cold(&env, stream_id).expect(ERR_STREAM_NOT_FOUND)
    }

    /// Return a lightweight summary of a stream (SC-56 / #424).
    ///
    /// Cheaper than [`get_stream`] for indexers polling many streams: returns
    /// only the fields needed for dashboards (id, status, claimable, remaining,
    /// rate) instead of the full [`Stream`] struct.
    ///
    /// # Parameters
    /// - `stream_id` — ID of the stream to summarise
    ///
    /// # Returns
    /// A [`StreamSummary`] struct.
    ///
    /// # Errors
    /// - E015 if the stream does not exist
    pub fn stream_summary(env: Env, stream_id: u64) -> StreamSummary {
        let stream = load_stream_any(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        let now = env.ledger().timestamp();
        let claimable = stream_claimable_amount(&env, &stream, now);
        let remaining = stream
            .deposit
            .checked_sub(stream.withdrawn)
            .unwrap_or(0)
            .max(0);
        StreamSummary {
            id: stream.id,
            status: stream.status,
            claimable,
            remaining,
            rate_per_second: stream.rate_per_second,
        }
    }

    /// Return stream IDs whose `stop_time` is at or before `timestamp` (SC-53 / #421).
    ///
    /// Walks the `StreamsByTimestamp` index in ascending order and collects IDs
    /// of streams that have a hard stop time and whose `stop_time <= timestamp`.
    /// Intended for keeper runbooks that need to find streams nearing expiry so
    /// they can call [`settle_stream`] or [`expire_streams`].
    ///
    /// The result is bounded to [`MAX_EXPIRING_RESULTS`] entries. This function
    /// is read-only and never mutates state.
    ///
    /// # Parameters
    /// - `timestamp` — inclusive upper bound on `stop_time` (Unix seconds)
    ///
    /// # Returns
    /// `Vec<u64>` of matching stream IDs, in ascending index order.
    pub fn streams_expiring_before(env: Env, timestamp: u64) -> Vec<u64> {
        let mut out: Vec<u64> = Vec::new(&env);
        for stream_id in get_streams_by_timestamp(&env).iter() {
            if out.len() >= MAX_EXPIRING_RESULTS {
                break;
            }
            if let Some(stream) = load_stream(&env, stream_id) {
                if stream.stop_time > 0 && stream.stop_time <= timestamp {
                    out.push_back(stream_id);
                }
            }
        }
        out
    }

    /// Sum the claimable amount across an employee's Active streams (SC-54 / #422).
    ///
    /// Read-only aggregate for dashboards, avoiding N round-trips. Iteration is
    /// capped at [`MAX_AGGREGATE_ITERATIONS`] streams; the call panics past the
    /// cap to avoid instruction blowups.
    ///
    /// # Parameters
    /// - `employee` — employee address to aggregate
    ///
    /// # Returns
    /// Sum of claimable amounts as `i128`.
    ///
    /// # Errors
    /// - Panics if the employee has more than [`MAX_AGGREGATE_ITERATIONS`] streams
    /// - E004 if the running sum overflows
    pub fn total_claimable_by_employee(env: Env, employee: Address) -> i128 {
        let stream_ids = get_employee_streams(&env, &employee);
        assert!(
            stream_ids.len() <= MAX_AGGREGATE_ITERATIONS,
            "too many streams to aggregate"
        );
        let now = env.ledger().timestamp();
        let mut total: i128 = 0;
        for stream_id in stream_ids.iter() {
            if let Some(stream) = load_stream(&env, stream_id) {
                if stream.status == StreamStatus::Active {
                    total = total
                        .checked_add(stream_claimable_amount(&env, &stream, now))
                        .expect(ERR_OVERFLOW);
                }
            }
        }
        total
    }

    /// Sum the remaining deposit across an employer's Active streams (SC-55 / #423).
    ///
    /// Computes `deposit - withdrawn` for each Active stream owned by `employer`.
    /// Read-only. Iteration is capped at [`MAX_AGGREGATE_ITERATIONS`] streams;
    /// the call panics past the cap to avoid instruction blowups.
    ///
    /// # Parameters
    /// - `employer` — employer address to aggregate
    ///
    /// # Returns
    /// Total remaining locked amount as `i128`.
    ///
    /// # Errors
    /// - Panics if the employer has more than [`MAX_AGGREGATE_ITERATIONS`] streams
    /// - E004 if the running sum overflows
    pub fn total_locked_by_employer(env: Env, employer: Address) -> i128 {
        let stream_ids = get_employer_streams(&env, &employer);
        assert!(
            stream_ids.len() <= MAX_AGGREGATE_ITERATIONS,
            "too many streams to aggregate"
        );
        let mut total: i128 = 0;
        for stream_id in stream_ids.iter() {
            if let Some(stream) = load_stream(&env, stream_id) {
                if stream.status == StreamStatus::Active {
                    let remaining = stream
                        .deposit
                        .checked_sub(stream.withdrawn)
                        .unwrap_or(0)
                        .max(0);
                    total = total.checked_add(remaining).expect(ERR_OVERFLOW);
                }
            }
        }
        total
    }

    /// Read the full state of up to 50 streams in a single call.
    ///
    /// # Parameters
    /// - `stream_ids` — IDs of the streams to read (max 50)
    ///
    /// # Returns
    /// `Vec<Stream>` in the same order as `stream_ids`.
    ///
    /// # Errors
    /// - Panics if `stream_ids` has more than 50 entries
    /// - Panics if any stream is not found
    pub fn get_streams_batch(env: Env, stream_ids: Vec<u64>) -> Vec<Stream> {
        assert!(
            stream_ids.len() <= get_max_batch_size(&env),
            "{}",
            ERR_BATCH_TOO_LARGE
        );
        let mut streams: Vec<Stream> = Vec::new(&env);
        for stream_id in stream_ids.iter() {
            streams.push_back(load_stream_with_cold(&env, stream_id).expect(ERR_STREAM_NOT_FOUND));
        }
        streams
    }

    /// Query only the status of a stream by ID.
    ///
    /// Lighter than [`get_stream`] because it loads the full [`Stream`] struct
    /// from persistent storage but only returns the `status` field. Off-chain
    /// indexers that poll many stream statuses frequently should prefer this
    /// over `get_stream` to reduce resource consumption (SC-06).
    ///
    /// # Parameters
    /// - `stream_id` — ID of the stream to query
    ///
    /// # Returns
    /// The [`StreamStatus`] of the stream.
    ///
    /// # Errors
    /// - Panics with "stream not found" if no stream exists for `stream_id`
    pub fn stream_status(env: Env, stream_id: u64) -> StreamStatus {
        load_stream(&env, stream_id)
            .expect("stream not found")
            .status
    }

    /// Return the stream's type. Existing streams default to `Payroll`.
    pub fn get_stream_type(env: Env, stream_id: u64) -> StreamType {
        load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        get_stream_type(&env, stream_id)
    }

    /// Return the structured metadata map attached to a stream, if any (#467).
    ///
    /// Metadata is a small bounded map (e.g. department, cost center) used for
    /// payroll categorization. Returns `None` when no metadata was set.
    ///
    /// # Errors
    /// - E015 if the stream does not exist
    pub fn get_stream_metadata(env: Env, stream_id: u64) -> Option<Map<Symbol, Symbol>> {
        load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        get_stream_metadata(&env, stream_id)
    }

    /// Replace the structured metadata map of a stream (#467).
    ///
    /// Only the stream's employer may update metadata. The map is bounded in
    /// size and key/value length; see [`validate_metadata`].
    ///
    /// # Parameters
    /// - `employer` — must match the stream's employer (requires auth)
    /// - `stream_id` — ID of the stream to update
    /// - `metadata` — new metadata map (may be empty to clear)
    ///
    /// # Errors
    /// - E015 if the stream does not exist
    /// - E018 if the caller is not the stream's employer
    /// - Panics if the metadata map exceeds the size cap
    pub fn update_stream_metadata(
        env: Env,
        employer: Address,
        stream_id: u64,
        metadata: Map<Symbol, Symbol>,
    ) {
        employer.require_auth();
        let stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        assert_eq!(stream.employer, employer, "{}", ERR_NOT_EMPLOYER);
        validate_metadata(&Some(metadata.clone()));
        set_stream_metadata(&env, stream_id, &metadata);
        events::stream_metadata_updated(&env, stream_id, metadata.len());
    }

    /// Return the tag/category attached to a stream, if any (#607).
    ///
    /// Tags are stored in the stream's metadata map under the `tag` key
    /// (SC-99), so they share the same bounded storage and validation rules.
    /// Returns `None` when no tag was set.
    ///
    /// # Errors
    /// - E015 if the stream does not exist
    pub fn get_stream_tag(env: Env, stream_id: u64) -> Option<Symbol> {
        load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        get_stream_metadata(&env, stream_id)
            .and_then(|m| m.get(Symbol::new(&env, "tag")))
    }

    /// Set or clear the tag/category of a stream (#607).
    ///
    /// The tag is persisted in the stream's metadata map under the `tag` key
    /// (SC-99). Passing `None` removes the tag while preserving any other
    /// metadata entries. Only the stream's employer may update the tag.
    ///
    /// # Parameters
    /// - `employer` — must match the stream's employer (requires auth)
    /// - `stream_id` — ID of the stream to update
    /// - `tag` — new tag symbol, or `None` to clear it
    ///
    /// # Errors
    /// - E015 if the stream does not exist
    /// - E018 if the caller is not the stream's employer
    /// - Panics if the resulting metadata map exceeds the size cap
    pub fn set_stream_tag(
        env: Env,
        employer: Address,
        stream_id: u64,
        tag: Option<Symbol>,
    ) {
        employer.require_auth();
        let stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        assert_eq!(stream.employer, employer, "{}", ERR_NOT_EMPLOYER);
        let key = Symbol::new(&env, "tag");
        let mut metadata = get_stream_metadata(&env, stream_id).unwrap_or_else(|| Map::new(&env));
        match tag {
            Some(value) => {
                metadata.set(key, value);
            }
            None => {
                metadata.remove(key);
            }
        }
        validate_metadata(&Some(metadata.clone()));
        set_stream_metadata(&env, stream_id, &metadata);
        events::stream_metadata_updated(&env, stream_id, metadata.len());
    }

    /// Return linear vest terms, or `None` for a payroll stream.
    pub fn get_linear_vest_schedule(env: Env, stream_id: u64) -> Option<LinearVestSchedule> {
        load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        get_linear_vest_schedule(&env, stream_id)
    }

    /// Return the milestone vesting schedule, or `None` for non-milestone streams (SC-78).
    pub fn get_milestone_schedule(env: Env, stream_id: u64) -> Option<Vec<(u64, u32)>> {
        load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        get_milestone_schedule(&env, stream_id)
    }

    /// Return the forward rate schedule, or `None` if none is configured (SC-79).
    pub fn get_rate_schedule(env: Env, stream_id: u64) -> Option<Vec<(u64, i128)>> {
        load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        get_rate_schedule(&env, stream_id)
    }

    /// Return whether a stream is immutable (non-cancellable, non-pausable) (SC-77).
    pub fn is_immutable(env: Env, stream_id: u64) -> bool {
        load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        get_stream_immutable(&env, stream_id)
    }

    /// Query how many tokens the employee can withdraw right now.
    ///
    /// Returns 0 for Cancelled or Exhausted streams.
    ///
    /// # Parameters
    /// - `stream_id` — ID of the stream to query
    ///
    /// # Returns
    /// Claimable token amount as `i128`.
    ///
    /// # Errors
    /// - Panics if stream not found
    pub fn claimable(env: Env, stream_id: u64) -> i128 {
        let stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        stream_claimable_amount(&env, &stream, env.ledger().timestamp())
    }

    /// Withdraw claimable tokens to an alternate recipient (SC-80).
    ///
    /// The receipt holder authorizes the withdrawal but tokens are transferred
    /// to `to` (e.g. a savings wallet). The holder's claimable balance is
    /// decremented exactly as in [`withdraw`].
    ///
    /// # Parameters
    /// - `employee` — receipt holder (requires auth)
    /// - `stream_id` — ID of the stream to withdraw from
    /// - `to` — recipient of the withdrawn tokens
    ///
    /// # Returns
    /// Amount transferred as `i128`; 0 if nothing was claimable.
    ///
    /// # Errors
    /// - Panics if contract is paused
    /// - E015 if the stream does not exist
    /// - E016 if `employee` does not hold the receipt
    /// - E037 if `to` is invalid
    /// - E003 if a reentrant withdraw is detected
    pub fn withdraw_to(env: Env, employee: Address, stream_id: u64, to: Address) -> i128 {
        employee.require_auth();
        assert!(!get_paused(&env), "{}", ERR_CONTRACT_PAUSED);
        validate_withdraw_to(&employee, &to);
        let mut stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        assert_eq!(
            receipt_owner(&env, &stream),
            employee,
            "{}",
            ERR_NOT_EMPLOYEE
        );
        assert!(
            stream.status == StreamStatus::Active || stream.status == StreamStatus::Exhausted,
            "{}",
            ERR_STREAM_NOT_ACTIVE
        );

        let now = env.ledger().timestamp();
        if let Some(c) = mark_cliff_reached(&env, stream.id, now) {
            events::cliff_reached(&env, stream.id, c);
        }
        let amount = stream_claimable_amount(&env, &stream, now);
        if amount == 0 {
            return 0;
        }

        assert!(!stream.locked, "{}", ERR_REENTRANT);
        stream.locked = true;
        save_stream(&env, &stream);

        stream.withdrawn = stream.withdrawn.checked_add(amount).expect(ERR_OVERFLOW);
        stream.last_withdraw_time = accrual_start(&env, stream.id, now);
        stream.pending_accrual = 0;
        if stream.withdrawn >= stream.deposit {
            set_stream_ended_at(&env, stream_id, now);
            stream.status = StreamStatus::Exhausted;
        }

        let token_client = token::Client::new(&env, &stream.token);
        token_client.transfer(&env.current_contract_address(), &to, &amount);

        stream.locked = false;
        assert_accounting_invariant(&env, &stream, now);
        save_stream(&env, &stream);
        events::withdraw_to(&env, stream_id, &employee, &to, amount);
        amount
    }

    /// Proactively checks whether an Active stream is approaching or has passed
    /// its `stop_time`, emitting an event so off-chain keeper bots can monitor
    /// streams that need attention. This function makes no state changes.
    ///
    /// # Parameters
    /// - `stream_id` — ID of the stream to check
    ///
    /// # Events
    /// - `stream_near_expiry` — if `stop_time > 0`, stream is `Active`, and
    ///   `stop_time - now < 86400` (24 hours)
    /// - `stream_expired_unresolved` — if `stop_time > 0`, stream is `Active`,
    ///   and `now > stop_time`
    ///
    /// # Errors
    /// - Panics if stream not found
    pub fn check_stream_expiry(env: Env, stream_id: u64) {
        let stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        assert_eq!(stream.status, StreamStatus::Active, "stream is not active");
        if stream.stop_time == 0 {
            return;
        }

        let now = env.ledger().timestamp();
        let seconds_remaining = stream.stop_time.saturating_sub(now) as i128;

        if now > stream.stop_time {
            events::stream_expired_unresolved(&env, stream_id, stream.stop_time);
        } else if seconds_remaining < SECONDS_PER_DAY as i128 {
            events::stream_near_expiry(&env, stream_id, seconds_remaining);
        }
    }

    /// Query claimable amounts for up to 50 streams in a single call.
    ///
    /// Missing stream IDs return 0. Results preserve the order of `stream_ids`.
    ///
    /// # Parameters
    /// - `stream_ids` — IDs of the streams to query (max 50)
    ///
    /// # Returns
    /// `Vec<i128>` of claimable amounts in the same order as `stream_ids`.
    ///
    /// # Errors
    /// - Panics if `stream_ids` has more than 50 entries
    /// - E004 if claimable amount arithmetic overflows
    pub fn claimable_batch(env: Env, stream_ids: Vec<u64>) -> Vec<i128> {
        assert!(
            stream_ids.len() <= get_max_batch_size(&env),
            "{}",
            ERR_BATCH_TOO_LARGE
        );
        let now = env.ledger().timestamp();
        let mut amounts: Vec<i128> = Vec::new(&env);
        for stream_id in stream_ids.iter() {
            let amount = load_stream(&env, stream_id)
                .map(|stream| stream_claimable_amount(&env, &stream, now))
                .unwrap_or(0);
            amounts.push_back(amount);
        }
        amounts
    }

    /// Query how many tokens would be claimable at an arbitrary timestamp.
    ///
    /// Useful for off-chain projections without advancing ledger time.
    ///
    /// # Parameters
    /// - `stream_id` — ID of the stream to query
    /// - `timestamp` — hypothetical ledger timestamp (seconds)
    ///
    /// # Returns
    /// Claimable amount at `timestamp` as `i128`.
    ///
    /// # Errors
    /// - Panics if stream not found
    pub fn claimable_at(env: Env, stream_id: u64, timestamp: u64) -> i128 {
        let stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        stream_claimable_amount(&env, &stream, timestamp)
    }

    /// Return the rate that is active for a stream at the current ledger time,
    /// accounting for any forward rate schedule (SC-79).
    pub fn active_rate(env: Env, stream_id: u64) -> i128 {
        let stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        active_rate_at(&env, stream_id, &stream, env.ledger().timestamp())
    }

    /// Check if a stream's remaining deposit is below the low-balance threshold.
    /// Anyone can call this function to emit an on-demand low-balance alert (PROD-21).
    ///
    /// If the stream has a configured `low_balance_threshold` and the remaining
    /// deposit (total deposit minus already withdrawn) falls below that threshold,
    /// emits a `low_bal` event. This allows keeper bots to trigger alerts without
    /// waiting for an employee withdrawal.
    ///
    /// # Parameters
    /// - `stream_id` — ID of the stream to check
    ///
    /// # Returns
    /// `true` if the threshold was breached (remaining < threshold), `false` otherwise.
    /// Returns `false` if no threshold is configured (threshold = 0).
    ///
    /// # Errors
    /// - E015 if stream not found
    pub fn check_low_balance(env: Env, stream_id: u64) -> bool {
        let stream = load_stream_with_cold(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);

        // No threshold configured
        if stream.low_balance_threshold == 0 {
            return false;
        }

        let remaining = stream.deposit - stream.withdrawn;
        let threshold_breached = remaining < stream.low_balance_threshold;

        if threshold_breached {
            events::low_balance_check(
                &env,
                stream_id,
                &stream.employer,
                remaining,
                stream.low_balance_threshold,
            );
        }

        threshold_breached
    }

    /// Estimate when a stream will be exhausted based on its current rate and
    /// remaining deposit. The on-chain complement to `scripts/project-stream.sh`
    /// (SC-40). Returns `None` for streams that will never exhaust (already
    /// terminal, zero rate, or nothing remaining).
    ///
    /// # Parameters
    /// - `stream_id` — ID of the stream to project
    ///
    /// # Returns
    /// `Option<u64>` — estimated ledger timestamp of exhaustion, or `None`
    pub fn estimated_exhaustion_time(env: Env, stream_id: u64) -> Option<u64> {
        let stream = load_stream_with_cold(&env, stream_id)?;
        match stream.status {
            StreamStatus::Cancelled | StreamStatus::Exhausted => return None,
            _ => {}
        }
        let now = env.ledger().timestamp();
        let remaining = stream
            .deposit
            .checked_sub(stream.withdrawn)
            .unwrap_or(0)
            .max(0);
        if remaining <= 0 || stream.rate_per_second <= 0 {
            return None;
        }
        let base = if stream.status == StreamStatus::Paused {
            stream.last_withdraw_time
        } else {
            now
        };
        let seconds: u64 = (remaining / stream.rate_per_second) as u64;
        base.checked_add(seconds)
    }

    /// Return the current holder of the stream's receipt (PROD-01).
    ///
    /// The holder is the only address allowed to [`withdraw`] from the stream.
    ///
    /// # Errors
    /// - E015 if the stream does not exist
    pub fn receipt_owner(env: Env, stream_id: u64) -> Address {
        let stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        receipt_owner(&env, &stream)
    }

    /// Return stream IDs for which `holder` currently holds the withdraw
    /// receipt (SC-88).
    ///
    /// This is distinct from [`stream_ids_by_employee`], which tracks the
    /// *original* employee a stream was created for and does not change when
    /// the receipt is transferred via [`transfer_receipt`]. This query
    /// reflects the live receipt owner instead, so a buyer of a receipt can
    /// discover which streams they now have withdraw rights over.
    ///
    /// Scans every stream ever created (bounded by [`stream_count`]), since
    /// receipt transfers are not separately indexed.
    ///
    /// # Parameters
    /// - `holder` — address to check current receipt ownership for
    ///
    /// # Returns
    /// `Vec<u64>` of stream IDs currently held by `holder`, in ascending ID
    /// order; empty if `holder` holds no receipts.
    pub fn receipts_by_holder(env: Env, holder: Address) -> Vec<u64> {
        let mut out: Vec<u64> = Vec::new(&env);
        let total = Self::stream_count(env.clone());
        let mut id = 1u64;
        while id <= total {
            if let Some(stream) = load_stream(&env, id) {
                if receipt_owner(&env, &stream) == holder {
                    out.push_back(id);
                }
            }
            id += 1;
        }
        out
    }

    /// Transfer a stream's receipt, and with it the right to withdraw future
    /// earnings, from `from` to `to` (PROD-01).
    ///
    /// # Split streams (SC-113)
    ///
    /// On a split stream the receipt holder is the only address authorised to
    /// call [`withdraw`], but the earnings split configured at creation time
    /// (`SplitBeneficiaries`) is **not** changed by a receipt transfer. After
    /// the transfer, the new holder withdraws and the contract still
    /// distributes the withdrawn amount across every beneficiary according to
    /// their basis points. No beneficiary is silently disenfranchised: the
    /// split configuration is immutable through this entrypoint, and the
    /// withdrawal path always honours it.
    ///
    /// # Parameters
    /// - `from` — current receipt holder (requires auth)
    /// - `to` — new receipt holder
    /// - `stream_id` — stream whose receipt is transferred
    ///
    /// # Errors
    /// - E015 if the stream does not exist
    /// - E029 if `from` does not hold the receipt
    pub fn transfer_receipt(env: Env, from: Address, to: Address, stream_id: u64) {
        from.require_auth();
        let stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        assert_eq!(
            receipt_owner(&env, &stream),
            from,
            "{}",
            ERR_NOT_RECEIPT_OWNER
        );
        set_receipt_owner(&env, stream_id, &to);
        index_employee_stream(&env, &to, stream_id);
        events::receipt_transferred(&env, stream_id, &from, &to);
    }

    /// Save reusable stream parameters under `template_id` (PROD-03).
    ///
    /// Overwrites any existing template with the same ID. The `employee` field
    /// of `params` is ignored when creating from the template.
    ///
    /// # Parameters
    /// - `employer` — template owner (requires auth)
    /// - `template_id` — employer-chosen identifier
    /// - `params` — stream parameters to store
    pub fn save_template(env: Env, employer: Address, template_id: u32, params: StreamParams) {
        employer.require_auth();
        save_template(&env, &employer, template_id, &params);
    }

    /// Create a stream for `employee` using a saved template (PROD-03).
    ///
    /// Equivalent to [`create_stream`] with the template's token, deposit,
    /// rate and stop time.
    ///
    /// # Errors
    /// - E028 if no template exists for `(employer, template_id)`
    /// - Same validations as [`create_stream`]
    pub fn create_stream_from_template(
        env: Env,
        employer: Address,
        employee: Address,
        template_id: u32,
    ) -> u64 {
        let t = load_template(&env, &employer, template_id).expect(ERR_TEMPLATE_NOT_FOUND);
        Self::create_stream(
            env,
            employer,
            employee,
            t.token,
            t.deposit,
            t.rate_per_second,
            t.stop_time,
            None,
            t.cliff_time,
            t.metadata,
            false,
            None,
            None,
        )
    }

    /// Delete a saved stream template (PROD-20).
    ///
    /// Templates are per-employer: an employer can only delete their own, and
    /// deleting does not affect streams already created from the template.
    ///
    /// # Parameters
    /// - `employer` — template owner (requires auth)
    /// - `template_id` — identifier passed to [`save_template`]
    ///
    /// # Errors
    /// - E031 if `employer` has no template with this ID
    pub fn delete_template(env: Env, employer: Address, template_id: u32) {
        employer.require_auth();
        assert!(
            delete_template(&env, &employer, template_id),
            "{}",
            ERR_TEMPLATE_NOT_FOUND
        );
    }

    /// Return the template saved by `employer` under `template_id`, if any (PROD-20).
    pub fn get_template(env: Env, employer: Address, template_id: u32) -> Option<StreamParams> {
        load_template(&env, &employer, template_id)
    }

    /// Cliff timestamp of a stream, or `None` if it was created without one (PROD-17).
    pub fn get_cliff_time(env: Env, stream_id: u64) -> Option<u64> {
        get_stream_cliff(&env, stream_id)
    }

    /// Return all templates saved by `employer` as `(template_id, params)` pairs (PROD-03).
    pub fn list_templates(env: Env, employer: Address) -> Vec<(u32, StreamParams)> {
        let mut out = Vec::new(&env);
        for id in get_template_ids(&env, &employer).iter() {
            if let Some(p) = load_template(&env, &employer, id) {
                out.push_back((id, p));
            }
        }
        out
    }

    /// Return the number of templates saved by `employer` (SC-89).
    ///
    /// Avoids loading every template's `StreamParams` just to count them.
    ///
    /// # Parameters
    /// - `employer` — template owner to query
    ///
    /// # Returns
    /// `u32` count; 0 if the employer has no saved templates.
    pub fn template_count(env: Env, employer: Address) -> u32 {
        get_template_ids(&env, &employer).len()
    }

    /// Return a page of templates saved by `employer` as `(template_id, params)`
    /// pairs, ordered by template ID (SC-89).
    ///
    /// Unlike [`list_templates`], which returns every template in one call,
    /// this bounds the amount of work and storage reads per invocation so
    /// employers with many templates do not blow the instruction budget.
    /// `limit` is capped at 50.
    ///
    /// # Parameters
    /// - `employer` — template owner to query
    /// - `start_after` — template ID to start after (exclusive); pass the
    ///   last `template_id` returned by the previous page, or omit to start
    ///   from the beginning
    /// - `limit` — maximum number of templates to return (capped at 50)
    ///
    /// # Returns
    /// `Vec<(u32, StreamParams)>` page of templates in ascending ID order.
    pub fn list_templates_paginated(
        env: Env,
        employer: Address,
        start_after: Option<u32>,
        limit: u32,
    ) -> Vec<(u32, StreamParams)> {
        let capped_limit = limit.min(50);
        let mut out: Vec<(u32, StreamParams)> = Vec::new(&env);
        let threshold = start_after;
        for id in get_template_ids(&env, &employer).iter() {
            if out.len() >= capped_limit {
                break;
            }
            if let Some(after) = threshold {
                if id <= after {
                    continue;
                }
            }
            if let Some(p) = load_template(&env, &employer, id) {
                out.push_back((id, p));
            }
        }
        out
    }

    /// Admin upgrades the contract WASM in-place.
    ///
    /// The new WASM must be uploaded to the network before calling this.
    /// After upgrading, call [`migrate`] to confirm the new WASM is operational.
    ///
    /// # Parameters
    /// - `new_wasm_hash` — 32-byte hash of the uploaded WASM blob
    /// - `nonce` — current admin nonce (replay protection)
    ///
    /// # Errors
    /// - Panics if admin auth fails
    /// - E009 if `nonce` is wrong
    pub fn upgrade(env: Env, new_wasm_hash: BytesN<32>, nonce: u64) {
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .expect(ERR_ADMIN_NOT_SET);
        admin.require_auth();
        consume_admin_nonce(&env, nonce);
        env.deployer().update_current_contract_wasm(new_wasm_hash);
    }

    /// Step 1 of two-step upgrade: propose a WASM upgrade with a 48-hour time-lock.
    ///
    /// Stores the hash and an unlock timestamp of `now + TIMELOCK_DELAY`.
    /// The upgrade cannot be executed until [`execute_upgrade`] is called after
    /// the delay has elapsed, giving users time to exit if the upgrade is
    /// malicious.
    ///
    /// # Parameters
    /// - `new_wasm_hash` — 32-byte hash of the uploaded WASM blob
    /// - `nonce` — current admin nonce (replay protection)
    ///
    /// # Errors
    /// - Panics if admin auth fails
    /// - E009 if `nonce` is wrong
    pub fn propose_upgrade(env: Env, new_wasm_hash: BytesN<32>, nonce: u64) {
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .expect(ERR_ADMIN_NOT_SET);
        admin.require_auth();
        consume_admin_nonce(&env, nonce);
        let unlock_time = env.ledger().timestamp() + TIMELOCK_DELAY;
        let pending = PendingUpgrade {
            wasm_hash: new_wasm_hash.clone(),
            unlock_time,
        };
        set_pending_upgrade(&env, &pending);
        events::upgrade_proposed(&env, &new_wasm_hash, unlock_time);
    }

    /// Step 2 of two-step upgrade: execute the pending upgrade after the time-lock has expired.
    ///
    /// # Parameters
    /// - `nonce` — current admin nonce (replay protection)
    ///
    /// # Errors
    /// - Panics if admin auth fails
    /// - E009 if `nonce` is wrong
    /// - E025 if no pending upgrade exists
    /// - E026 if the time-lock has not yet expired
    pub fn execute_upgrade(env: Env, nonce: u64) {
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .expect(ERR_ADMIN_NOT_SET);
        admin.require_auth();
        consume_admin_nonce(&env, nonce);
        let pending = get_pending_upgrade(&env).expect(ERR_NO_PENDING_UPGRADE);
        assert!(
            env.ledger().timestamp() >= pending.unlock_time,
            "{}",
            ERR_UPGRADE_TIMELOCK_ACTIVE
        );
        clear_pending_upgrade(&env);
        events::upgrade_executed(&env, &pending.wasm_hash);
        env.deployer()
            .update_current_contract_wasm(pending.wasm_hash);
    }

    /// Cancel a pending upgrade before it is executed.
    ///
    /// # Parameters
    /// - `nonce` — current admin nonce (replay protection)
    ///
    /// # Errors
    /// - Panics if admin auth fails
    /// - E009 if `nonce` is wrong
    /// - E025 if no pending upgrade exists
    pub fn cancel_upgrade(env: Env, nonce: u64) {
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .expect(ERR_ADMIN_NOT_SET);
        admin.require_auth();
        consume_admin_nonce(&env, nonce);
        let _ = get_pending_upgrade(&env).expect(ERR_NO_PENDING_UPGRADE);
        clear_pending_upgrade(&env);
        events::upgrade_cancelled(&env);
    }

    /// Return the pending upgrade proposal, if one has been raised.
    ///
    /// Returns `Some((wasm_hash, unlock_time))` when a [`propose_upgrade`] call
    /// is awaiting its timelock, or `None` when no upgrade is in flight.
    /// Read-only; no authentication required.
    ///
    /// Use this during the upgrade runbook to verify the queued hash and
    /// unlock time before calling [`execute_upgrade`].
    ///
    /// # Returns
    /// `Some((BytesN<32>, u64))` — the queued WASM hash and the earliest
    /// timestamp at which `execute_upgrade` will succeed, or `None`.
    pub fn get_pending_upgrade(env: Env) -> Option<(soroban_sdk::BytesN<32>, u64)> {
        get_pending_upgrade(&env).map(|p| (p.wasm_hash, p.unlock_time))
    }

    /// No-op migration hook called by the admin after an upgrade.
    ///
    /// Confirms the new WASM is operational and the admin key is still valid,
    /// then stamps the compile-time [`CONTRACT_VERSION`] and
    /// [`CONTRACT_EVENT_VERSION`] constants into instance storage so that
    /// `version()` and `contract_event_version()` can be queried off-chain.
    ///
    /// It also performs a **version-gated, idempotent, bounded** backfill of
    /// indexes added in later revisions (currently the employer+token composite
    /// index, SC-110) for streams created before those indexes existed (SC-94).
    /// Each call processes at most [`MIGRATE_BATCH_SIZE`] streams and emits a
    /// `migrate_progress` event; once every stream has been backfilled the
    /// stored migrate version is advanced and a `migrate_completed` event is
    /// emitted. Calling `migrate` again after completion is a no-op backfill.
    ///
    /// # Parameters
    /// - `admin` — must match the stored admin (requires auth)
    ///
    /// # Errors
    /// - Panics if `admin` auth fails or does not match stored admin
    pub fn migrate(env: Env, admin: Address) {
        admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .expect("admin not set");
        assert_eq!(admin, stored_admin, "not the admin");
        env.storage()
            .instance()
            .set(&DataKey::Version, &CONTRACT_VERSION);
        set_contract_event_version(&env, CONTRACT_EVENT_VERSION);
        events::contract_event_version_set(&env, CONTRACT_EVENT_VERSION);

        // SC-94: backfill new indexes for legacy streams, bounded per call.
        let total = env
            .storage()
            .instance()
            .get(&DataKey::StreamCount)
            .unwrap_or(0u64);
        let mut cursor = get_migrate_version(&env) as u64;
        if cursor >= total {
            // Already fully migrated — idempotent no-op.
            return;
        }

        let end = cursor.saturating_add(MIGRATE_BATCH_SIZE as u64).min(total);
        while cursor < end {
            let stream_id = cursor + 1;
            if let Some(stream) = load_stream_any(&env, stream_id) {
                index_employer_token_stream(&env, &stream.employer, &stream.token, stream_id);
            }
            cursor += 1;
        }

        set_migrate_version(&env, cursor as u32);
        events::migrate_progress(&env, cursor, total);
        if cursor >= total {
            events::migrate_completed(&env, total);
        }
    }

    /// Return the event schema version stamped by `initialize` / `migrate` (SC-90).
    ///
    /// Indexers use this to detect which event schema the running WASM emits
    /// without resyncing. Returns `0` if the contract has not been initialised.
    pub fn contract_event_version(env: Env) -> u32 {
        get_contract_event_version(&env)
    }

    /// Return the contract version stored by the last `migrate` call.
    ///
    /// Returns `0` if `migrate` has never been called (pre-upgrade state).
    /// After the initial `migrate` call this will return `1`, and subsequent
    /// upgrades should increment [`CONTRACT_VERSION`] so callers can detect
    /// which WASM revision is running.
    ///
    /// # Returns
    /// Version as `u32`.
    pub fn version(env: Env) -> u32 {
        env.storage().instance().get(&DataKey::Version).unwrap_or(0)
    }

    /// Return the total number of streams ever created.
    ///
    /// IDs are assigned sequentially starting at 1, so this also equals the
    /// highest stream ID in existence.
    ///
    /// # Returns
    /// Stream count as `u64`.
    pub fn stream_count(env: Env) -> u64 {
        env.storage()
            .instance()
            .get(&DataKey::StreamCount)
            .unwrap_or(0)
    }

    /// Query the pending admin address set by [`propose_admin`].
    ///
    /// Returns `None` if no two-step admin transfer is in progress.
    /// Off-chain governance tools use this to verify the nominee before
    /// calling [`accept_admin`].
    ///
    /// # Returns
    /// `Some(Address)` of the pending admin, or `None`.
    pub fn get_pending_admin(env: Env) -> Option<Address> {
        storage::get_pending_admin(&env)
    }

    /// Return the current contract admin address.
    ///
    /// Read-only governance query for off-chain tooling. Equivalent to
    /// [`admin`]; panics if the contract has not been initialised.
    ///
    /// # Returns
    /// The admin [`Address`].
    ///
    /// # Errors
    /// - Panics with "admin not set" (E021) if the contract has not been initialised.
    pub fn get_admin(env: Env) -> Address {
        get_admin(&env)
    }

    /// Return the minimum deposit enforced on `create_stream`.
    ///
    /// Read-only query so clients can validate a deposit before submitting a
    /// transaction. Returns 0 if no minimum has been configured.
    ///
    /// # Returns
    /// Minimum deposit as `i128`.
    pub fn get_min_deposit(env: Env) -> i128 {
        get_min_deposit(&env)
    }

    /// Return whether the contract is currently paused.
    ///
    /// Read-only query so clients can check pause state before submission.
    /// Equivalent to [`is_paused`].
    ///
    /// # Returns
    /// `true` if the contract is paused, `false` otherwise.
    pub fn get_paused(env: Env) -> bool {
        get_paused(&env)
    }

    /// Return the current admin nonce.
    ///
    /// Use this to build the `nonce` argument for the next admin transaction
    /// (`pause_contract`, `unpause_contract`, `set_min_deposit`,
    /// `set_protocol_fee`, `upgrade`).
    ///
    /// # Returns
    /// Current nonce as `u64`.
    pub fn admin_nonce(env: Env) -> u64 {
        get_admin_nonce(&env)
    }

    /// Return the configured protocol fee in basis points and its treasury.
    ///
    /// Returns `(0, None)` when no fee has been configured.
    pub fn get_protocol_fee(env: Env) -> (u32, Option<Address>) {
        get_protocol_fee(&env)
    }

    /// Return the employer's stream-creation budget for the current ledger (SC-84).
    ///
    /// Lets employers (and dashboards) discover how many more streams they may
    /// create before hitting the per-ledger rate limit.
    ///
    /// # Parameters
    /// - `employer` — employer address to query
    ///
    /// # Returns
    /// `(used, limit)` — streams already created by `employer` in the current
    /// ledger, and the configured per-ledger maximum.
    pub fn max_creates_per_ledger_query(env: Env, employer: Address) -> (u32, u32) {
        let used = get_employer_create_count(&env, &employer);
        let limit = get_max_creates_per_ledger(&env);
        (used, limit)
    }

    /// Return all stream IDs owned by `employer`.
    ///
    /// # Parameters
    /// - `employer` — employer address to query
    ///
    /// # Returns
    /// `Vec<u64>` of stream IDs; empty if the address has no streams.
    ///
    /// # Deprecated
    /// This query returns an unbounded vector and can exhaust instruction
    /// limits for employers with many streams. Prefer
    /// [`streams_by_employer_paginated`] (SC-49), which returns a bounded page.
    #[deprecated(note = "use streams_by_employer_paginated")]
    pub fn stream_ids_by_employer(env: Env, employer: Address) -> Vec<u64> {
        stream_ids_by_employer(&env, &employer)
    }

    /// Return a page of stream IDs owned by `employer` (SC-49).
    ///
    /// Reads the employer's stream index and returns at most `limit` IDs in
    /// stable creation order, starting strictly after `start_after`. Pass
    /// `None` for `start_after` to fetch the first page, then pass the last ID
    /// of the previous page to fetch the next one.
    ///
    /// `limit` is capped at 50 and the cap is enforced: values above 50 are
    /// clamped rather than rejected, so callers cannot request an unbounded
    /// page. If `start_after` is at or beyond the end of the index, an empty
    /// vector is returned.
    ///
    /// # Parameters
    /// - `employer` — employer address to query
    /// - `start_after` — exclusive cursor: only IDs greater than this are returned
    /// - `limit` — maximum number of IDs to return (capped at 50)
    ///
    /// # Returns
    /// `Vec<u64>` page of stream IDs in creation order.
    pub fn streams_by_employer_paginated(
        env: Env,
        employer: Address,
        start_after: Option<u64>,
        limit: u32,
    ) -> Vec<u64> {
        storage::stream_ids_by_employer_page(&env, &employer, start_after, limit)
    }

    /// Return all stream IDs paying `employee`.
    ///
    /// # Parameters
    /// - `employee` — employee address to query
    ///
    /// # Returns
    /// `Vec<u64>` of stream IDs; empty if the address receives no streams.
    pub fn stream_ids_by_employee(env: Env, employee: Address) -> Vec<u64> {
        stream_ids_by_employee(&env, &employee)
    }

    /// Deprecated alias for [`stream_ids_by_employer`].
    ///
    /// Returns an unbounded vector and can exhaust instruction limits for
    /// large employers. Prefer [`streams_by_employer_paginated`] (SC-49).
    #[deprecated(note = "use streams_by_employer_paginated")]
    pub fn streams_by_employer(env: Env, employer: Address) -> Vec<u64> {
        stream_ids_by_employer(&env, &employer)
    }

    /// Deprecated alias for [`stream_ids_by_employee`].
    #[deprecated(note = "use stream_ids_by_employee")]
    pub fn streams_by_employee(env: Env, employee: Address) -> Vec<u64> {
        Self::stream_ids_by_employee(env, employee)
    }

    /// Return a page of stream IDs paying `employee`.
    ///
    /// `limit` is capped at 50. If `offset` is at or beyond the number of
    /// indexed streams, an empty vector is returned.
    ///
    /// # Parameters
    /// - `employee` — employee address to query
    /// - `offset` — number of stream IDs to skip
    /// - `limit` — maximum number of IDs to return (capped at 50)
    ///
    /// # Returns
    /// `Vec<u64>` page of stream IDs in creation order.
    pub fn streams_by_employee_paginated(
        env: Env,
        employee: Address,
        offset: u32,
        limit: u32,
    ) -> Vec<u64> {
        let stream_ids = stream_ids_by_employee(&env, &employee);
        let mut page: Vec<u64> = Vec::new(&env);
        if offset >= stream_ids.len() {
            return page;
        }

        let end = offset.saturating_add(limit.min(get_max_batch_size(&env)));
        let mut position = 0u32;
        for stream_id in stream_ids.iter() {
            if position >= end {
                break;
            }
            if position >= offset {
                page.push_back(stream_id);
            }
            position += 1;
        }
        page
    }

    /// Return a page of stream IDs paying `employee`, using a cursor (SC-50).
    ///
    /// Mirrors the SC-49 cursor pagination for employers. Stream IDs are
    /// returned in stable ascending creation order. `start_after` is the last
    /// stream ID from the previous page (pass `0` for the first page); only
    /// IDs strictly greater than `start_after` are returned. `limit` is capped
    /// at 50.
    ///
    /// # Parameters
    /// - `employee` — employee address to query
    /// - `start_after` — exclusive cursor; last ID of the previous page (0 = start)
    /// - `limit` — maximum number of IDs to return (capped at 50)
    ///
    /// # Returns
    /// `Vec<u64>` page of stream IDs in ascending order.
    pub fn streams_by_employee_paginated_cursor(
        env: Env,
        employee: Address,
        start_after: u64,
        limit: u32,
    ) -> Vec<u64> {
        let stream_ids = stream_ids_by_employee(&env, &employee);
        let mut page: Vec<u64> = Vec::new(&env);
        let cap = limit.min(50);
        if cap == 0 {
            return page;
        }
        for stream_id in stream_ids.iter() {
            if stream_id <= start_after {
                continue;
            }
            if page.len() >= cap {
                break;
            }
            page.push_back(stream_id);
        }
        page
    }

    /// Return all stream IDs created within the time range [`from_ts`, `to_ts`],
    /// capped at 30 days and sorted in ascending stream-ID order.
    ///
    /// Streams are indexed by day-bucket (UTC day) at creation time. This makes
    /// efficient catch-up queries for dashboards and indexers without scanning
    /// every stream in storage.
    ///
    /// # Parameters
    /// - `from_ts` — inclusive lower bound (Unix timestamp in seconds)
    /// - `to_ts`   — exclusive upper bound (Unix timestamp in seconds)
    ///
    /// # Returns
    /// `Vec<u64>` of unique stream IDs in ascending order; empty if no streams
    /// were created in the effective range.
    pub fn streams_in_time_range(env: Env, from_ts: u64, to_ts: u64) -> Vec<u64> {
        get_streams_in_time_range(&env, from_ts, to_ts)
    }

    /// Deprecated alias for [`streams_in_time_range`].
    #[deprecated(note = "use streams_in_time_range")]
    pub fn streams_in_range(env: Env, from_ts: u64, to_ts: u64) -> Vec<u64> {
        Self::streams_in_time_range(env, from_ts, to_ts)
    }

    /// Return whether the contract is currently paused.
    ///
    /// # Returns
    /// `true` if the contract is paused, `false` otherwise.
    pub fn is_paused(env: Env) -> bool {
        get_paused(&env)
    }

    /// Return whether a stream is currently eligible for [`expire_streams`],
    /// plus the number of seconds until it becomes eligible (SC-101).
    ///
    /// Read-only; intended for keepers to avoid wasted `expire_streams` calls.
    /// A stream is eligible when ALL of the following hold:
    /// - `stop_time > 0`
    /// - `now > stop_time + GRACE_PERIOD`
    /// - stream status is `Active`
    /// - `claimable == 0`
    ///
    /// When not yet eligible, the second tuple element is the number of seconds
    /// remaining until the grace period elapses (`0` if already elapsed but the
    /// stream is ineligible for another reason).
    ///
    /// # Parameters
    /// - `stream_id` — ID of the stream to query
    ///
    /// # Returns
    /// `(eligible, seconds_until_eligible)`.
    ///
    /// # Errors
    /// - Panics if stream not found (E015)
    pub fn is_stream_expirable(env: Env, stream_id: u64) -> (bool, u64) {
        let stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        if stream.stop_time == 0 {
            return (false, 0);
        }
        let now = env.ledger().timestamp();
        let eligible_at = stream.stop_time.saturating_add(GRACE_PERIOD);
        if now <= eligible_at {
            return (false, eligible_at.saturating_sub(now));
        }
        if stream.status != StreamStatus::Active {
            return (false, 0);
        }
        if stream_claimable_amount(&env, &stream, now) > 0 {
            return (false, 0);
        }
        (true, 0)
    }

    /// Return whether a stream has expired and is eligible for cleanup.
    ///
    /// A stream is considered expired when ALL of the following hold:
    /// - `stop_time > 0` (stream has a hard stop)
    /// - `now >= stop_time + GRACE_PERIOD` (grace period has elapsed)
    /// - `claimable == 0` (no tokens remain for the employee to claim)
    ///
    /// Returns `false` for streams with no `stop_time`, streams that still
    /// have remaining claimable tokens, or streams in Paused/Cancelled status
    /// (they may have pending accrual). No auth required.
    ///
    /// # Parameters
    /// - `stream_id` — ID of the stream to query
    ///
    /// # Returns
    /// `true` if the stream is expired and clean, `false` otherwise.
    ///
    /// # Errors
    /// - Panics if stream not found (E015)
    pub fn is_stream_expired(env: Env, stream_id: u64) -> bool {
        let stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);

        // No hard stop means the stream never expires this way.
        if stream.stop_time == 0 {
            return false;
        }

        // Paused and Cancelled streams are excluded: they may have claimable accrual.
        if stream.status == StreamStatus::Paused || stream.status == StreamStatus::Cancelled {
            return false;
        }

        let now = env.ledger().timestamp();

        // Grace period must have elapsed since stop_time.
        if now < stream.stop_time.saturating_add(get_grace_period(&env)) {
            return false;
        }

        // Any remaining claimable amount means the stream is not yet expired.
        let claimable = stream_claimable_amount(&env, &stream, now);
        claimable == 0
    }
    /// Return the maximum number of streams processed per `withdraw_all` call.
    ///
    /// Exposed so off-chain clients can size their withdrawal loops without
    /// hard-coding the limit.
    pub fn max_withdraw_all_batch(_env: Env) -> u32 {
        MAX_WITHDRAW_ALL_BATCH
    }

    /// Return the current contract admin address.
    ///
    /// Off-chain tools use this to discover the admin without decoding raw
    /// ledger state.
    ///
    /// # Returns
    /// The admin [`Address`].
    ///
    /// # Errors
    /// - Panics with "admin not set" (E021) if the contract has not been initialised.
    pub fn admin(env: Env) -> Address {
        get_admin(&env)
    }

    /// Return the number of streams owned by `employer`.
    ///
    /// Equivalent to `stream_ids_by_employer(employer).len()` but avoids loading
    /// the full ID vector — useful for pagination and dashboards.
    ///
    /// # Parameters
    /// - `employer` — employer address to query
    ///
    /// # Returns
    /// `u64` count; 0 if the address has no streams.
    pub fn stream_count_by_employer(env: Env, employer: Address) -> u64 {
        storage::stream_ids_by_employer_len(&env, &employer) as u64
    }

    /// Return the number of streams paying `employee`.
    ///
    /// Equivalent to `stream_ids_by_employee(employee).len()` but avoids loading
    /// the full ID vector — useful for pagination and dashboards.
    ///
    /// # Parameters
    /// - `employee` — employee address to query
    ///
    /// # Returns
    /// `u64` count; 0 if the address has no streams.
    pub fn stream_count_by_employee(env: Env, employee: Address) -> u64 {
        stream_ids_by_employee(&env, &employee).len() as u64
    }

    /// Keeper self-check: verify that the employer/employee index lengths agree
    /// with the global `stream_count` (SC-106).
    ///
    /// Index drift (e.g. a stream indexed twice or never indexed) can leave
    /// `EmployerStreams`/`EmployeeStreams` out of sync with `StreamCount`.
    /// Keepers can call this periodically and alert when `consistent` is false.
    ///
    /// # Returns
    /// `(consistent, stream_count, employer_index_total, employee_index_total)`
    /// where `consistent` is `true` only when both index totals equal
    /// `stream_count`.
    pub fn check_index_consistency(env: Env) -> (bool, u64, u64, u64) {
        let stream_count = storage::stream_count(&env) as u64;
        let mut employer_total: u64 = 0;
        let mut employee_total: u64 = 0;
        for stream_id in 0..stream_count {
            if let Some(stream) = load_stream(&env, stream_id) {
                employer_total = employer_total.saturating_add(
                    storage::stream_ids_by_employer_len(&env, &stream.employer) as u64,
                );
                employee_total = employee_total.saturating_add(
                    stream_ids_by_employee(&env, &stream.employee).len() as u64,
                );
            }
        }
        let consistent = employer_total == stream_count && employee_total == stream_count;
        (consistent, stream_count, employer_total, employee_total)
    }

    /// Return the lifetime total already withdrawn across all of `employee`'s
    /// streams (SC-87).
    ///
    /// Sums `Stream.withdrawn` over the employee's indexed streams, giving an
    /// earnings-to-date figure for dashboards/reporting. Iteration is bounded
    /// by the employee's own stream count (via [`stream_ids_by_employee`]),
    /// not by the total number of streams in the contract.
    ///
    /// # Parameters
    /// - `employee` — employee address to query
    ///
    /// # Returns
    /// `i128` sum of `withdrawn` across the employee's streams; 0 if the
    /// employee has no streams.
    pub fn total_withdrawn_by_employee(env: Env, employee: Address) -> i128 {
        let mut total: i128 = 0;
        for stream_id in stream_ids_by_employee(&env, &employee).iter() {
            if let Some(stream) = load_stream(&env, stream_id) {
                total = total.checked_add(stream.withdrawn).expect(ERR_OVERFLOW);
            }
        }
        total
    }

    /// Return a page of stream IDs funded with `token`.
    ///
    /// `limit` is capped at 50. If `offset` is at or beyond the number of
    /// indexed streams, an empty vector is returned. No authorization is required.
    ///
    /// # Parameters
    /// - `token` — token contract address to query
    /// - `offset` — number of stream IDs to skip
    /// - `limit` — maximum number of IDs to return (capped at 50)
    ///
    /// # Returns
    /// `Vec<u64>` page of stream IDs in creation order.
    pub fn stream_ids_by_token(env: Env, token: Address, offset: u64, limit: u64) -> Vec<u64> {
        let stream_ids = get_token_streams(&env, &token);
        let mut page: Vec<u64> = Vec::new(&env);
        if offset >= stream_ids.len() as u64 {
            return page;
        }

        let end = offset.saturating_add(limit.min(get_max_batch_size(&env) as u64));
        let mut position = 0u64;
        for stream_id in stream_ids.iter() {
            if position >= end {
                break;
            }
            if position >= offset {
                page.push_back(stream_id);
            }
            position += 1;
        }
        page
    }

    /// Return a page of stream IDs funded with `token`, using cursor pagination (SC-51).
    ///
    /// Streams are returned in ascending stream-ID order, consistent with
    /// [`streams_by_employee_paginated`] and [`get_streams_by_status`]. Pass the
    /// last ID of the previous page as `start_after` to fetch the next page;
    /// pass `0` to start from the beginning.
    ///
    /// `limit` is capped at the configured max batch size (default 50).
    ///
    /// # Parameters
    /// - `token` — token contract address to query
    /// - `start_after` — exclusive lower bound on stream ID (0 for the first page)
    /// - `limit` — maximum number of IDs to return (capped at max batch size)
    ///
    /// # Returns
    /// `Vec<u64>` page of stream IDs in ascending order.
    pub fn streams_by_token(env: Env, token: Address, start_after: u64, limit: u64) -> Vec<u64> {
        let limit = limit.min(get_max_batch_size(&env) as u64);
        storage::token_streams_page(&env, &token, start_after, limit)
    }

    /// Return a page of stream IDs with the given `status`, using cursor
    /// pagination (SC-52).
    ///
    /// Streams are returned in ascending stream-ID order, consistent with
    /// [`streams_by_token`] and [`streams_by_employee_paginated`]. Pass the last
    /// ID of the previous page as `start_after` to fetch the next page; pass `0`
    /// to start from the beginning.
    ///
    /// `limit` is capped at the configured max batch size (default 50).
    ///
    /// # Parameters
    /// - `status` — status to filter by
    /// - `start_after` — exclusive lower bound on stream ID (0 for the first page)
    /// - `limit` — maximum number of IDs to return (capped at max batch size)
    ///
    /// # Returns
    /// `Vec<u64>` page of stream IDs in ascending order.
    pub fn get_streams_by_status(
        env: Env,
        status: StreamStatus,
        start_after: u64,
        limit: u64,
    ) -> Vec<u64> {
        let limit = limit.min(get_max_batch_size(&env) as u64);
        storage::streams_by_status_page(&env, &status, start_after, limit)
    }

    /// Return the number of streams funded with `token`.
    ///
    /// Equivalent to the length of the token's stream index, without returning
    /// the full ID list. No authorization is required.
    ///
    /// # Parameters
    /// - `token` — token contract address to query
    ///
    /// # Returns
    /// `u64` count; 0 if the token has no streams.
    pub fn stream_count_by_token(env: Env, token: Address) -> u64 {
        get_token_streams(&env, &token).len() as u64
    }

    /// Compute a health score for a stream (0–100).
    ///
    /// Returns a quick at-a-glance indicator of stream health:
    /// - **0** = Critical (cancelled, exhausted, or nearly depleted)
    /// - **50** = At-risk (approaching low balance threshold or paused)
    /// - **100** = Healthy (active with substantial runway)
    ///
    /// The score factors in:
    /// 1. **Status**: Cancelled/Exhausted streams score 0. Paused streams score ≤ 50.
    /// 2. **Time to exhaustion**: Compares remaining deposit against a 30-day burn rate.
    /// 3. **Low balance proximity**: Distance to the configured `low_balance_threshold`.
    ///
    /// No authorization is required. The function never panics; returns 0 for
    /// cancelled or exhausted streams.
    ///
    /// # Parameters
    /// - `stream_id` — the stream to score
    ///
    /// # Returns
    /// A `u32` in the range [0, 100] representing health. Returns 0 if the stream
    /// is not found (treated as critical).
    pub fn stream_health_score(env: Env, stream_id: u64) -> u32 {
        let stream = match load_stream_with_cold(&env, stream_id) {
            Some(s) => s,
            None => return 0, // Stream not found
        };

        // Cancelled or Exhausted streams are critical
        match stream.status {
            StreamStatus::Cancelled | StreamStatus::Exhausted => return 0,
            StreamStatus::Paused => {
                // Paused streams start at 50 (at-risk) and degrade based on remaining deposit
                let remaining = stream.deposit - stream.withdrawn;
                if remaining <= 0 {
                    return 0;
                }
                // Scale towards 50 based on proximity to low balance threshold
                if stream.low_balance_threshold > 0 && remaining <= stream.low_balance_threshold {
                    return 25;
                }
                return 50;
            }
            StreamStatus::Active => {}
        }

        // For Active streams: compute time to exhaustion vs. 30-day burn
        let remaining = stream.deposit - stream.withdrawn;
        if remaining <= 0 {
            return 0;
        }

        // Calculate 30-day burn rate: rate_per_second * 86400 * 30 seconds
        let thirty_day_burn = match stream.rate_per_second.checked_mul(86400 * 30) {
            Some(burn) => burn,
            None => return 100, // Overflow? Conservative: assume healthy
        };

        // If burn rate is 0 or negative, the stream won't exhaust (infinite runway)
        if thirty_day_burn <= 0 {
            return 100;
        }

        // Runway in hundredths of a 30-day period, in integer math (no floats
        // on-chain): 100 = one period of runway left.
        let runway_centi = match remaining.checked_mul(100) {
            Some(r) => r / thirty_day_burn,
            None => return 100,
        };

        // Score based on runway:
        // - < 0.1 periods (3 days): Score 0–20 (critical)
        // - 0.1–1.0 periods (3–30 days): Score 20–50 (at-risk)
        // - 1.0–10.0 periods (1–10 months): Score 50–90 (warning to healthy)
        // - > 10.0 periods (>10 months): Score 90–100 (very healthy)
        let score: u32 = if runway_centi < 100 {
            // Less than one 30-day period: map [0, 1) to [0, 20)
            (runway_centi * 20 / 100) as u32
        } else if runway_centi < 1_000 {
            // 1–10 periods: map [1, 10) to [50, 90)
            50 + ((runway_centi - 100) * 40 / 900) as u32
        } else {
            // 10+ periods: map [10, 20+) to [90, 100]
            90 + ((runway_centi - 1_000) * 10 / 1_000).min(10) as u32
        };

        // Apply low balance threshold penalty
        if stream.low_balance_threshold > 0 && remaining <= stream.low_balance_threshold * 2 {
            // Halve the score if approaching the low balance threshold
            return (score / 2).max(1);
        }

        score.min(100)
    }

    // -------------------------------------------------------------------------
    // PROD-56: Public stream explorer privacy controls
    // -------------------------------------------------------------------------

    /// Set whether this employer's streams are hidden from the public explorer.
    ///
    /// When `private` is `true` the employer's streams are excluded from public
    /// stream listings; aggregate protocol stats always include all streams for
    /// accuracy. Defaults to `false` (publicly visible).
    ///
    /// # Parameters
    /// - `employer` — employer address (requires auth)
    /// - `private` — `true` to opt out of the public explorer
    pub fn set_explorer_private(env: Env, employer: Address, private: bool) {
        employer.require_auth();
        storage::set_explorer_private(&env, &employer, private);
        events::explorer_privacy_changed(&env, &employer, private);
    }

    /// Return whether this employer has opted out of the public stream explorer.
    pub fn get_explorer_private(env: Env, employer: Address) -> bool {
        storage::get_explorer_private(&env, &employer)
    }

    // -------------------------------------------------------------------------
    // PROD-58: Salary negotiation / rate update requests
    // -------------------------------------------------------------------------

    /// Employee submits a rate-update request to their employer (PROD-58).
    ///
    /// Stores the request on-chain so the employer can accept or reject it.
    /// Does not change the stream's rate — only the employer can do that via
    /// `accept_rate_request`. Emits `rate_request_submitted`.
    ///
    /// # Parameters
    /// - `employee` — must be the stream's employee (requires auth)
    /// - `stream_id` — the stream to request a rate change on
    /// - `requested_rate` — desired new rate per second (must be > 0)
    /// - `message` — optional justification message
    ///
    /// # Errors
    /// - Panics if employee auth fails
    /// - ERR_STREAM_NOT_FOUND if stream does not exist
    /// - ERR_NOT_EMPLOYEE if caller is not the stream's employee
    /// - ERR_STREAM_NOT_ACTIVE if stream is not active
    /// - ERR_ZERO_RATE if requested_rate <= 0
    pub fn request_rate_update(
        env: Env,
        employee: Address,
        stream_id: u64,
        requested_rate: i128,
        message: Option<soroban_sdk::String>,
    ) -> Result<(), Error> {
        employee.require_auth();
        let stream = load_stream(&env, stream_id).ok_or(Error::StreamNotFound)?;
        if stream.employee != employee {
            return Err(Error::NotEmployee);
        }
        if stream.status != StreamStatus::Active {
            return Err(Error::StreamNotActive);
        }
        assert!(requested_rate > 0, "{}", ERR_ZERO_RATE);
        let now = env.ledger().timestamp();
        let request = crate::types::RateRequest {
            stream_id,
            requested_rate,
            requested_at: now,
            message,
        };
        env.storage()
            .persistent()
            .set(&DataKey::PendingRateRequest(stream_id), &request);
        events::rate_request_submitted(&env, stream_id, requested_rate);
        Ok(())
    }

    /// Employer accepts an employee's pending rate-update request (PROD-58).
    ///
    /// Calls `update_rate` with the requested rate and clears the pending request.
    /// Emits `rate_request_accepted`.
    ///
    /// # Parameters
    /// - `employer` — must be the stream's employer (requires auth)
    /// - `stream_id` — stream with a pending request
    ///
    /// # Errors
    /// - Panics if employer auth fails
    /// - ERR_STREAM_NOT_FOUND if stream does not exist
    /// - ERR_NOT_EMPLOYER if caller is not the stream's employer
    /// - Panics with "no pending rate request" if no request exists
    pub fn accept_rate_request(
        env: Env,
        employer: Address,
        stream_id: u64,
    ) -> Result<(), Error> {
        employer.require_auth();
        let mut stream = load_stream(&env, stream_id).ok_or(Error::StreamNotFound)?;
        if stream.employer != employer {
            return Err(Error::NotEmployer);
        }
        let request: crate::types::RateRequest = env
            .storage()
            .persistent()
            .get(&DataKey::PendingRateRequest(stream_id))
            .expect("no pending rate request");
        let old_rate = stream.rate_per_second;
        let new_rate = request.requested_rate;
        validate_rate(new_rate)?;
        let now = env.ledger().timestamp();
        let accrued = stream_claimable_amount(&env, &stream, now);
        stream.pending_accrual = stream
            .pending_accrual
            .checked_add(accrued)
            .expect(ERR_OVERFLOW);
        stream.last_withdraw_time = now;
        stream.rate_per_second = new_rate;
        save_stream(&env, &stream);
        env.storage()
            .persistent()
            .remove(&DataKey::PendingRateRequest(stream_id));
        events::rate_request_accepted(&env, stream_id, old_rate, new_rate);
        events::rate_updated(&env, stream_id, old_rate, new_rate);
        Ok(())
    }

    /// Employer rejects an employee's pending rate-update request (PROD-58).
    ///
    /// Clears the pending request without changing the stream rate.
    /// Emits `rate_request_rejected`.
    ///
    /// # Parameters
    /// - `employer` — must be the stream's employer (requires auth)
    /// - `stream_id` — stream with a pending request
    pub fn reject_rate_request(
        env: Env,
        employer: Address,
        stream_id: u64,
    ) -> Result<(), Error> {
        employer.require_auth();
        let stream = load_stream(&env, stream_id).ok_or(Error::StreamNotFound)?;
        if stream.employer != employer {
            return Err(Error::NotEmployer);
        }
        env.storage()
            .persistent()
            .remove(&DataKey::PendingRateRequest(stream_id));
        events::rate_request_rejected(&env, stream_id);
        Ok(())
    }

    /// Return the pending rate-update request for a stream, if any (PROD-58).
    pub fn get_rate_request(env: Env, stream_id: u64) -> Option<crate::types::RateRequest> {
        env.storage()
            .persistent()
            .get(&DataKey::PendingRateRequest(stream_id))
    }

    // -----------------------------------------------------------------------
    // PROD-60 (#620): Read-only cancel preview — refund policy display
    // -----------------------------------------------------------------------

    /// Return the exact refund and claimable split that would result from
    /// cancelling a stream right now, without mutating any state (PROD-60).
    ///
    /// The employer's UI should call this before presenting the cancel
    /// confirmation so the user can see the exact amounts involved:
    ///
    /// - `claimable_amount` — tokens that would be paid to the employee
    /// - `refund_amount`    — tokens returned to the employer (unstreamed)
    /// - `fee_refund`       — protocol-fee share refunded to the employer for
    ///                        the unstreamed deposit portion (SC-68)
    /// - `total_deposit`    — net deposit currently held in escrow
    ///
    /// This function respects the same protocol-fee refund policy that
    /// `cancel_stream` enforces so there are no surprises on confirmation.
    ///
    /// # Parameters
    /// - `stream_id` — ID of the stream to preview
    ///
    /// # Returns
    /// A [`CancelPreview`] struct with all four amounts.
    ///
    /// # Errors
    /// - E015 if the stream does not exist
    /// - E020 if the stream is already Cancelled or Exhausted (nothing to cancel)
    pub fn preview_cancel(env: Env, stream_id: u64) -> CancelPreview {
        let stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        assert!(
            stream.status == StreamStatus::Active || stream.status == StreamStatus::Paused,
            "{}",
            ERR_STREAM_ALREADY_ENDED
        );

        let now = env.ledger().timestamp();
        let claimable = stream_claimable_amount(&env, &stream, now);

        // The refund is the net deposit remaining after the employee's share.
        let refund = stream
            .deposit
            .saturating_sub(stream.withdrawn)
            .saturating_sub(claimable)
            .max(0);

        // SC-68: compute how much of the upfront protocol fee is refundable for
        // the unstreamed portion of the deposit.
        let fee_paid = storage::get_stream_fee_paid(&env, stream_id).unwrap_or(0);
        let total = stream.deposit;
        let fee_refund = storage::compute_fee_refund(fee_paid, refund, total);

        CancelPreview {
            claimable_amount: claimable,
            refund_amount: refund,
            fee_refund,
            total_deposit: stream.deposit,
        }
    }

    // -----------------------------------------------------------------------
    // PROD-61 (#621): Token-decimal amount formatting
    // -----------------------------------------------------------------------

    /// Format a raw token amount using the token's registered decimal count
    /// (PROD-61, depends on TOK-32).
    ///
    /// The dashboard previously hardcoded 7 decimal places; this entrypoint
    /// reads the actual `decimals()` from the token's SEP-41 metadata and
    /// returns a [`FormattedAmount`] that callers can use consistently across
    /// all views without duplicating the decimal logic client-side.
    ///
    /// A fallback of 7 decimals is used when the token contract does not
    /// expose a `decimals()` function (pre-TOK-32 tokens or non-PayStream
    /// tokens deployed without it).
    ///
    /// # Parameters
    /// - `token_address` — SEP-41 token contract address
    /// - `raw`           — integer amount in the token's smallest unit
    ///
    /// # Returns
    /// A [`FormattedAmount`] containing `raw`, `decimals`, `whole`, and
    /// `fractional`.
    pub fn format_token_amount(env: Env, token_address: Address, raw: i128) -> FormattedAmount {
        // Attempt to read decimals from the token; fall back to 7 if the token
        // does not implement the SEP-41 metadata extension.
        let token_client = token::Client::new(&env, &token_address);
        let decimals: u32 = token_client.try_decimals()
            .ok()
            .and_then(|r| r.ok())
            .unwrap_or(7);

        let scale: i128 = 10i128.pow(decimals);
        let whole = raw / scale;
        let fractional = raw.abs() % scale;

        FormattedAmount {
            raw,
            decimals,
            whole,
            fractional,
        }
    }

    /// Return the decimal count for a given token (PROD-61, TOK-32).
    ///
    /// A convenience wrapper around `format_token_amount` for callers that only
    /// need the decimal count. Falls back to `7` when the token does not expose
    /// a `decimals()` function.
    ///
    /// # Parameters
    /// - `token_address` — SEP-41 token contract address
    ///
    /// # Returns
    /// `u32` decimal count; `7` as fallback.
    pub fn token_decimals(env: Env, token_address: Address) -> u32 {
        let token_client = token::Client::new(&env, &token_address);
        token_client.try_decimals()
            .ok()
            .and_then(|r| r.ok())
            .unwrap_or(7)
    }

    // -----------------------------------------------------------------------
    // PROD-62 (#622): Printable payslip generation
    // -----------------------------------------------------------------------

    /// Generate a payslip record for a stream over a specified time period
    /// (PROD-62).
    ///
    /// Computes the tokens accrued within `[period_start, period_end]` using
    /// the same per-second rate logic as `claimable_amount`. The result is
    /// intended to be exported as a printable/PDF payslip for the employee.
    ///
    /// **Access control:** only the stream's employer or the current receipt
    /// holder may generate a payslip, since payslips expose earnings data.
    ///
    /// # Parameters
    /// - `caller`        — address requesting the payslip (requires auth)
    /// - `stream_id`     — ID of the stream
    /// - `period_start`  — start of the period in Unix seconds (inclusive)
    /// - `period_end`    — end of the period in Unix seconds (inclusive, ≥ period_start)
    ///
    /// # Returns
    /// A [`Payslip`] struct with the computed accrual and stream metadata.
    ///
    /// # Errors
    /// - E015 if the stream does not exist
    /// - E016 / E018 if `caller` is neither the employer nor the receipt holder
    /// - Panics if `period_end < period_start`
    pub fn generate_payslip(
        env: Env,
        caller: Address,
        stream_id: u64,
        period_start: u64,
        period_end: u64,
    ) -> Payslip {
        caller.require_auth();
        assert!(
            period_end >= period_start,
            "period_end must be >= period_start"
        );

        let stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        let owner = receipt_owner(&env, &stream);

        // Access control: only the employer or the receipt holder may request.
        assert!(
            caller == stream.employer || caller == owner,
            "{}",
            ERR_NOT_EMPLOYER
        );

        // Compute accrued tokens over the period using per-second rate logic.
        // We simulate claimable at period_end minus claimable at period_start to
        // isolate the period's earnings from previous history.
        let accrued_at_end = stream_claimable_amount(&env, &stream, period_end);
        let accrued_at_start = stream_claimable_amount(&env, &stream, period_start);
        let accrued = accrued_at_end.saturating_sub(accrued_at_start).max(0);

        let rate = active_rate_at(&env, stream_id, &stream, period_start);

        Payslip {
            stream_id,
            employer: stream.employer,
            employee: owner,
            token: stream.token,
            period_start,
            period_end,
            accrued,
            total_withdrawn: stream.withdrawn,
            rate_per_second: rate,
        }
    }

    // -----------------------------------------------------------------------
    // PROD-63 (#623): One-time bonus alongside a stream
    // -----------------------------------------------------------------------

    /// Pay a one-time bonus to the stream's current receipt holder (PROD-63).
    ///
    /// Transfers `amount` tokens from the employer directly to the receipt
    /// holder in an immediate, non-streaming transfer. This is separate from
    /// the stream's rate-based accrual and does not affect the stream's
    /// deposit or accounting in any way.
    ///
    /// The token used for the bonus must match the stream's configured token so
    /// bonuses and payroll are denominated in the same asset.
    ///
    /// # Parameters
    /// - `employer`  — must match the stream's employer (requires auth)
    /// - `stream_id` — ID of the stream whose receipt holder receives the bonus
    /// - `amount`    — bonus amount in the stream's token (must be > 0)
    ///
    /// # Events
    /// Emits a `bonus_paid` event: topics `("v1", "bonus", stream_id)`,
    /// data `(employer, recipient, amount)`.
    ///
    /// # Errors
    /// - E015 if the stream does not exist
    /// - E018 if `employer` does not match the stream's employer
    /// - E020 if the stream is already Cancelled or Exhausted
    /// - E045 if `amount` is not positive
    pub fn pay_bonus(env: Env, employer: Address, stream_id: u64, amount: i128) {
        employer.require_auth();
        assert!(amount > 0, "{}", ERR_BONUS_AMOUNT_ZERO);

        let stream = load_stream(&env, stream_id).expect(ERR_STREAM_NOT_FOUND);
        assert_eq!(stream.employer, employer, "{}", ERR_NOT_EMPLOYER);
        assert!(
            stream.status == StreamStatus::Active || stream.status == StreamStatus::Paused,
            "{}",
            ERR_STREAM_ALREADY_ENDED
        );

        let recipient = receipt_owner(&env, &stream);
        let token_client = token::Client::new(&env, &stream.token);

        // Transfer bonus directly from employer to the receipt holder.
        token_client.transfer(&employer, &recipient, &amount);

        events::bonus_paid(&env, stream_id, &employer, &recipient, amount);
    }
}
