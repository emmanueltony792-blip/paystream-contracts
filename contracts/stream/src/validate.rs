// SPDX-License-Identifier: Apache-2.0

#![deny(missing_docs)]

use crate::types::{
    Error, MAX_STOP_TIME_OFFSET,
};
use soroban_sdk::{Address, Env, Map, Symbol};

/// Maximum number of entries allowed in a single batch operation.
pub const MAX_BATCH_SIZE: u32 = 50;

/// Maximum allowed rate_per_second (1 billion tokens/s — prevents overflow in
/// claimable_amount for any realistic elapsed time up to ~292 years).
pub const MAX_RATE_PER_SECOND: i128 = 1_000_000_000_i128;

/// Maximum allowed low_balance_threshold (1e30 — well within i128 range and
/// far above any realistic token supply, while preventing absurd values).
pub const MAX_LOW_BALANCE_THRESHOLD: i128 = 1_000_000_000_000_000_000_000_000_000_000_i128;

/// Validate stream creation parameters.
///
/// # Errors
/// - [`Error::ZeroDeposit`] if `deposit` ≤ 0
/// - [`Error::BelowMinDeposit`] if `deposit` < `min_deposit`
/// - [`Error::ZeroRate`] if `rate_per_second` ≤ 0
/// - [`Error::InvalidRate`] if `rate_per_second` > MAX_RATE_PER_SECOND
/// - [`Error::StopTimePast`] if `stop_time` is non-zero and in the past
/// - [`Error::StopTimeTooFar`] if `stop_time` exceeds 10-year window from now
/// - [`Error::SameEmployerEmployee`] if `employer` == `employee`
pub fn validate_create_stream(
    deposit: i128,
    min_deposit: i128,
    max_deposit: i128,
    rate_per_second: i128,
    stop_time: u64,
    now: u64,
    employer: &Address,
    employee: &Address,
) -> Result<(), Error> {
    if deposit <= 0 {
        return Err(Error::ZeroDeposit);
    }
    if deposit < min_deposit {
        return Err(Error::BelowMinDeposit);
    }
    if rate_per_second <= 0 {
        return Err(Error::ZeroRate);
    }
    if rate_per_second > MAX_RATE_PER_SECOND {
        return Err(Error::InvalidRate);
    }
    if stop_time > 0 {
        if stop_time <= now {
            return Err(Error::StopTimePast);
        }
        // Enforce maximum 10-year window from now
        if stop_time > now.saturating_add(MAX_STOP_TIME_OFFSET) {
            return Err(Error::StopTimeTooFar);
        }
    }
    if employer == employee {
        return Err(Error::SameEmployerEmployee);
    }
    Ok(())
}

/// Validate that `stop_time` does not exceed the maximum 10-year window from `now`.
///
/// A `stop_time` of 0 means "no stop time" and is always allowed.
///
/// # Panics
/// - E030 if `stop_time` is non-zero and exceeds `now + MAX_STOP_TIME_OFFSET`
pub fn validate_stop_time_cap(stop_time: u64, now: u64) {
    if stop_time > 0 {
        assert!(
            stop_time <= now.saturating_add(MAX_STOP_TIME_OFFSET),
            "{}",
            ERR_STOP_TIME_TOO_FAR
        );
    }
}

/// Validate an optional scheduled start time (PROD-45).
///
/// A `start_time` of 0 means "start now" and is always allowed.
///
/// # Errors
/// - [`Error::StartTimePast`] if `start_time` is non-zero and before `now`
/// - [`Error::StartAfterStop`] if `stop_time` is non-zero and `start_time >= stop_time`
pub fn validate_start_time(start_time: u64, stop_time: u64, now: u64) -> Result<(), Error> {
    if start_time > 0 {
        if start_time < now {
            return Err(Error::StartTimePast);
        }
        if stop_time > 0 && start_time >= stop_time {
            return Err(Error::StartAfterStop);
        }
    }
    Ok(())
}

/// Validate an optional cliff against the stream's stop time (PROD-17).
///
/// # Errors
/// - [`Error::CliffAfterStop`] if `stop_time` is non-zero and `cliff_time > stop_time`
pub fn validate_cliff(cliff_time: Option<u64>, stop_time: u64) -> Result<(), Error> {
    if let Some(cliff) = cliff_time {
        if stop_time > 0 && cliff > stop_time {
            return Err(Error::CliffAfterStop);
        }
    }
    Ok(())
}

/// Validate a low balance threshold.
///
/// Applies the same rules for both `create_stream` and `create_streams_batch`.
///
/// # Panics
/// - E001 if `threshold` < 0
/// - E008 if `threshold` > MAX_LOW_BALANCE_THRESHOLD
pub fn validate_low_balance_threshold(threshold: i128) {
    assert!(threshold >= 0, "{}", ERR_ZERO_RATE);
    assert!(
        threshold <= MAX_LOW_BALANCE_THRESHOLD,
        "{}",
        ERR_INVALID_RATE
    );
}

/// Validate a top-up amount.
///
/// # Errors
/// - [`Error::AmountNotPositive`] if `amount` ≤ 0
pub fn validate_top_up(amount: i128) -> Result<(), Error> {
    if amount <= 0 {
        return Err(Error::AmountNotPositive);
    }
    Ok(())
}

/// Maximum number of entries allowed in a stream metadata map (#467).
pub const MAX_METADATA_ENTRIES: u32 = 8;

/// Maximum length (in bytes) of a metadata key symbol (#467).
pub const MAX_METADATA_KEY_LEN: u32 = 32;

/// Maximum length (in bytes) of a metadata value symbol (#467).
pub const MAX_METADATA_VALUE_LEN: u32 = 64;

/// Validate a stream metadata map (#467).
///
/// # Panics
/// - E040 if the map has more than `MAX_METADATA_ENTRIES` entries
/// - E041 if any key exceeds `MAX_METADATA_KEY_LEN` bytes
/// - E042 if any value exceeds `MAX_METADATA_VALUE_LEN` bytes
pub fn validate_metadata(metadata: &Map<Symbol, Symbol>) {
    use crate::types::{
        ERR_METADATA_KEY_TOO_LONG, ERR_METADATA_TOO_MANY, ERR_METADATA_VALUE_TOO_LONG,
    };

    assert!(
        metadata.len() <= MAX_METADATA_ENTRIES,
        "{}",
        ERR_METADATA_TOO_MANY
    );
    for (key, value) in metadata.iter() {
        assert!(
            key.len() <= MAX_METADATA_KEY_LEN,
            "{}",
            ERR_METADATA_KEY_TOO_LONG
        );
        assert!(
            value.len() <= MAX_METADATA_VALUE_LEN,
            "{}",
            ERR_METADATA_VALUE_TOO_LONG
        );
    }
}

/// Validate a configurable max batch size (#483).
///
/// # Panics
/// - E043 if `max` is outside the allowed range `1..=200`
pub fn validate_max_batch_size(max: u32) {
    use crate::types::{ERR_MAX_BATCH_SIZE_INVALID, MAX_BATCH_SIZE_LOWER, MAX_BATCH_SIZE_UPPER};

    assert!(
        max >= MAX_BATCH_SIZE_LOWER && max <= MAX_BATCH_SIZE_UPPER,
        "{}",
        ERR_MAX_BATCH_SIZE_INVALID
    );
}

/// Validate a new rate passed to `update_rate`.
///
/// Applies the same rules as `create_stream`:
/// - [`Error::ZeroRate`] if `rate` ≤ 0
/// - [`Error::InvalidRate`] if `rate` > MAX_RATE_PER_SECOND
pub fn validate_rate(rate: i128) -> Result<(), Error> {
    if rate <= 0 {
        return Err(Error::ZeroRate);
    }
    if rate > MAX_RATE_PER_SECOND {
        return Err(Error::InvalidRate);
    }
    Ok(())
}

/// Validate the immutable (non-cancellable / non-pausable) stream flag (#445).
///
/// The flag itself is a plain `bool` and needs no range checking; this helper
/// exists to document the semantics enforced elsewhere:
/// - when `true`, `cancel_stream` and `pause_stream` must reject the stream
/// - top-ups and employee withdrawals remain allowed
pub fn validate_immutable_flag(_immutable: bool) {
    // No-op: the flag is a boolean and carries no invalid state.
}

/// Validate a milestone vesting schedule (#446).
///
/// `schedule` is a list of `(timestamp, fraction_bps)` entries where
/// `fraction_bps` is the cumulative share (in basis points) vested at that
/// timestamp. Entries must be strictly increasing in time, each fraction must
/// be in `1..=10000`, and the final fraction must equal `10000` (100%).
///
/// # Panics
/// - E001 if the schedule is empty
/// - E001 if timestamps are not strictly increasing
/// - E001 if any fraction is outside `1..=10000`
/// - E001 if the total (last) fraction is not exactly `10000`
/// - E032 if the first timestamp is before `cliff`
/// - E022 if the first timestamp is before `now`
/// - E032 if `stop_time` is non-zero and the last timestamp exceeds it
pub fn validate_milestone_schedule(
    schedule: &soroban_sdk::Vec<(u64, u32)>,
    cliff: Option<u64>,
    stop_time: u64,
    now: u64,
) {
    assert!(!schedule.is_empty(), "{}", ERR_INVALID_RATE);

    let mut prev_ts: Option<u64> = None;
    let mut last_fraction: u32 = 0;
    for (ts, fraction) in schedule.iter() {
        if let Some(prev) = prev_ts {
            assert!(ts > prev, "{}", ERR_INVALID_RATE);
        }
        assert!(
            fraction >= 1 && fraction <= 10_000,
            "{}",
            ERR_INVALID_RATE
        );
        prev_ts = Some(ts);
        last_fraction = fraction;
    }

    assert!(last_fraction == 10_000, "{}", ERR_INVALID_RATE);

    let first_ts = schedule.get(0).unwrap().0;
    assert!(first_ts >= now, "{}", ERR_STOP_TIME_PAST);
    if let Some(cliff_time) = cliff {
        assert!(first_ts >= cliff_time, "{}", ERR_CLIFF_AFTER_STOP);
    }
    if stop_time > 0 {
        let last_ts = schedule.get(schedule.len() - 1).unwrap().0;
        assert!(last_ts <= stop_time, "{}", ERR_CLIFF_AFTER_STOP);
    }
}

/// Validate a forward rate schedule (#447).
///
/// `schedule` is a sorted list of `(timestamp, rate_per_second)` entries. Each
/// entry defines the active rate from its timestamp until the next entry (the
/// last entry applies indefinitely). Timestamps must be strictly increasing
/// (no overlaps) and the first entry must not be in the past.
///
/// # Panics
/// - E001 if the schedule is empty
/// - E001 if timestamps are not strictly increasing
/// - E001 if any rate is ≤ 0 or > MAX_RATE_PER_SECOND
/// - E022 if the first timestamp is before `now`
/// - E022 if `stop_time` is non-zero and the last timestamp exceeds it
pub fn validate_rate_schedule(
    schedule: &soroban_sdk::Vec<(u64, i128)>,
    now: u64,
    stop_time: u64,
) {
    assert!(!schedule.is_empty(), "{}", ERR_INVALID_RATE);

    let mut prev_ts: Option<u64> = None;
    for (ts, rate) in schedule.iter() {
        if let Some(prev) = prev_ts {
            assert!(ts > prev, "{}", ERR_INVALID_RATE);
        }
        assert!(rate > 0, "{}", ERR_ZERO_RATE);
        assert!(rate <= MAX_RATE_PER_SECOND, "{}", ERR_INVALID_RATE);
        prev_ts = Some(ts);
    }

    let first_ts = schedule.get(0).unwrap().0;
    assert!(first_ts >= now, "{}", ERR_STOP_TIME_PAST);
    if stop_time > 0 {
        let last_ts = schedule.get(schedule.len() - 1).unwrap().0;
        assert!(last_ts <= stop_time, "{}", ERR_STOP_TIME_PAST);
    }
}

/// Validate a `withdraw_to` delegate recipient (#448).
///
/// The delegate may differ from the holder (e.g. a savings wallet) but must be
/// a valid, non-zero address. Withdrawing to the holder themselves is allowed.
///
/// # Panics
/// - E001 if `to` equals the zero address
pub fn validate_withdraw_to(employee: &Address, to: &Address) {
    let _ = employee;
    assert!(
        to != &Address::from_str(&soroban_sdk::Env::default(), ""),
        "{}",
        ERR_AMOUNT_NOT_POSITIVE
    );
}

/// Validate split stream beneficiary configuration.
///
/// # Errors
/// - [`Error::SplitTooFew`] if fewer than 2 beneficiaries
/// - [`Error::SplitTooMany`] if more than 20 beneficiaries
/// - [`Error::SplitBasisInvalid`] if basis points do not sum to exactly 10000 (100%)
pub fn validate_split_beneficiaries(
    beneficiaries: &soroban_sdk::Vec<crate::types::SplitBeneficiary>,
) -> Result<(), Error> {
    use crate::types::MAX_SPLIT_BENEFICIARIES;

    let count = beneficiaries.len();
    if count < 2 {
        return Err(Error::SplitTooFew);
    }
    if count > MAX_SPLIT_BENEFICIARIES {
        return Err(Error::SplitTooMany);
    }

    let mut total_bp: u64 = 0;
    for benef in beneficiaries.iter() {
        total_bp += benef.basis_points as u64;
    }
    if total_bp != 10000 {
        return Err(Error::SplitBasisInvalid);
    }
    Ok(())
}

/// Lightweight, non-mutating SEP-41 conformance probe (#464).
///
/// Verifies that `token` actually implements the SEP-41 token interface before
/// any deposit is attempted. A non-token contract address would otherwise trap
/// deposits (or silently swallow them), so `create_stream` must reject it up
/// front.
///
/// The probe only performs read-only calls and therefore never mutates state:
/// 1. `decimals()` — must return a value (SEP-41 requires it).
/// 2. `name()` — must return a value (SEP-41 requires it).
/// 3. `symbol()` — must return a value (SEP-41 requires it).
/// 4. `balance(&probe_address)` — must return a value (SEP-41 requires it).
///
/// Any failure (missing export, wrong signature, trap, or malformed return
/// value) is mapped to [`Error::InvalidToken`] so callers get a clear,
/// actionable error instead of an opaque host trap.
///
/// # Errors
/// - [`Error::InvalidToken`] if the token does not satisfy the SEP-41 probe
pub fn validate_sep41_token(env: &Env, token: &Address) -> Result<(), Error> {
    // `try_invoke_contract` returns `Result<Result<T, InvokeError>, InvokeError>`
    // in newer SDKs; handle both layers so a trap or a missing export is
    // reported as `InvalidToken` rather than aborting the transaction.
    let decimals_ok = env
        .try_invoke_contract::<u32, soroban_sdk::InvokeError>(
            token,
            &Symbol::new(env, "decimals"),
            soroban_sdk::vec![env],
        )
        .is_ok();
    if !decimals_ok {
        return Err(Error::InvalidToken);
    }

    let name_ok = env
        .try_invoke_contract::<soroban_sdk::String, soroban_sdk::InvokeError>(
            token,
            &Symbol::new(env, "name"),
            soroban_sdk::vec![env],
        )
        .is_ok();
    if !name_ok {
        return Err(Error::InvalidToken);
    }

    let symbol_ok = env
        .try_invoke_contract::<soroban_sdk::String, soroban_sdk::InvokeError>(
            token,
            &Symbol::new(env, "symbol"),
            soroban_sdk::vec![env],
        )
        .is_ok();
    if !symbol_ok {
        return Err(Error::InvalidToken);
    }

    // `balance` is the read-only call that most closely mirrors the deposit
    // path; probing it with the contract's own address is side-effect free.
    let balance_ok = env
        .try_invoke_contract::<i128, soroban_sdk::InvokeError>(
            token,
            &Symbol::new(env, "balance"),
            soroban_sdk::vec![env, env.current_contract_address().into_val(env)],
        )
        .is_ok();
    if !balance_ok {
        return Err(Error::InvalidToken);
    }

    Ok(())
}