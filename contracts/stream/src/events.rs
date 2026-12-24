// SPDX-License-Identifier: Apache-2.0

use crate::types::StreamStatus;
use soroban_sdk::{symbol_short, Address, Env};

pub fn contract_initialized(env: &Env, admin: &Address) {
    env.events()
        .publish((symbol_short!("v1"), symbol_short!("init")), admin.clone());
}

pub fn stream_created(env: &Env, id: u64, employer: &Address, employee: &Address, rate: i128) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("created"), id),
        (employer.clone(), employee.clone(), rate),
    );
}

pub fn withdrawn(env: &Env, id: u64, employee: &Address, amount: i128) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("withdraw"), id),
        (employee.clone(), amount),
    );
}

/// Emitted when a stream receipt changes hands (PROD-01).
pub fn receipt_transferred(env: &Env, id: u64, from: &Address, to: &Address) {
    env.events()
        .publish((symbol_short!("receipt"), id), (from.clone(), to.clone()));
}

pub fn stream_status_changed(env: &Env, id: u64, status: &StreamStatus) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("status"), id),
        status.clone(),
    );
}

/// Emitted when a stream is cancelled, recording the exact cash-flow split.
///
/// - `claimable_amount` — tokens paid to the employee at cancellation time
/// - `refund_amount`    — tokens returned to the employer (unstreamed portion)
/// - `fee_refund`       — protocol fee refunded to the employer for the
///                        unstreamed portion of the deposit (SC-68)
/// - `cancel_reason`   — optional employer-supplied reason symbol
pub fn stream_cancelled(
    env: &Env,
    id: u64,
    claimable_amount: i128,
    refund_amount: i128,
    fee_refund: i128,
    cancel_reason: Option<soroban_sdk::Symbol>,
) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("cancelled"), id),
        (claimable_amount, refund_amount, fee_refund, cancel_reason),
    );
}

/// Emitted by `archive_stream` when a closed stream is moved to temporary storage.
pub fn stream_archived(env: &Env, stream_id: u64) {
    env.events()
        .publish((symbol_short!("archived"), stream_id), ());
}

pub fn topped_up(env: &Env, id: u64, employer: &Address, amount: i128) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("topup"), id),
        (employer.clone(), amount),
    );
}

pub fn contract_paused(env: &Env, paused: bool) {
    env.events()
        .publish((symbol_short!("v1"), symbol_short!("paused")), paused);
}

/// Emitted when `update_rate` changes the stream's `rate_per_second`.
pub fn rate_updated(env: &Env, stream_id: u64, old_rate: i128, new_rate: i128) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("rate_upd"), stream_id),
        (old_rate, new_rate),
    );
}

/// Emitted when `update_stop_time` changes a stream's hard stop time.
pub fn stop_time_updated(env: &Env, stream_id: u64, old_stop_time: u64, new_stop_time: u64) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("stop_upd"), stream_id),
        (old_stop_time, new_stop_time),
    );
}

/// Emitted by `expire_streams` when an eligible stream is transitioned to Exhausted.
pub fn stream_expired(env: &Env, stream_id: u64) {
    env.events()
        .publish((symbol_short!("expired"), stream_id), ());
}

/// Emitted once per `expire_streams` call with a summary of the batch.
///
/// - `expired` — number of streams transitioned to Exhausted
/// - `skipped` — number of ineligible streams left untouched
pub fn streams_expired_batch(env: &Env, expired: u32, skipped: u32) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("exp_batch")),
        (expired, skipped),
    );
}

/// Emitted by `check_stream_expiry` when an Active stream's `stop_time` is
/// approaching (within 24 hours / 86400 seconds). No state is changed.
pub fn stream_near_expiry(env: &Env, stream_id: u64, seconds_remaining: i128) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("near_exp")),
        (stream_id, seconds_remaining),
    );
}

/// Emitted by `check_stream_expiry` when an Active stream has passed its
/// `stop_time` and remains unresolved (not yet settled or cancelled). No
/// state is changed.
pub fn stream_expired_unresolved(env: &Env, stream_id: u64, stop_time: u64) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("exp_unres")),
        (stream_id, stop_time),
    );
}

pub fn upgrade_proposed(env: &Env, wasm_hash: &soroban_sdk::BytesN<32>, unlock_time: u64) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("upg_prop")),
        (wasm_hash.clone(), unlock_time),
    );
}

pub fn upgrade_executed(env: &Env, wasm_hash: &soroban_sdk::BytesN<32>) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("upg_exec")),
        wasm_hash.clone(),
    );
}

pub fn upgrade_cancelled(env: &Env) {
    env.events()
        .publish((symbol_short!("v1"), symbol_short!("upg_cncl")), ());
}

pub fn stream_transferred(
    env: &Env,
    stream_id: u64,
    old_employer: &Address,
    new_employer: &Address,
) {
    env.events().publish(
        (symbol_short!("xfr_strm"), stream_id),
        (old_employer.clone(), new_employer.clone()),
    );
}

pub fn auto_topup_set(env: &Env, stream_id: u64, enabled: bool) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("at_set"), stream_id),
        enabled,
    );
}

pub fn auto_topped_up(env: &Env, stream_id: u64, amount: i128, total_topped_up: i128) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("at_up"), stream_id),
        (amount, total_topped_up),
    );
}

/// Emitted by `transfer_stream` when the stream's auto-topup configuration is
/// re-keyed to the new employer (SC-75). Topics:
/// `("v1", "at_xfr", stream_id)`; data: `(old_employer, new_employer)`.
pub fn auto_topup_transferred(
    env: &Env,
    stream_id: u64,
    old_employer: &Address,
    new_employer: &Address,
) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("at_xfr"), stream_id),
        (old_employer.clone(), new_employer.clone()),
    );
}

/// Emitted by `transfer_stream` when the stream's auto-topup configuration is
/// cleared instead of re-keyed (SC-75). Topics:
/// `("v1", "at_clr", stream_id)`; data: the previous employer.
pub fn auto_topup_cleared(env: &Env, stream_id: u64, old_employer: &Address) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("at_clr"), stream_id),
        old_employer.clone(),
    );
}

/// Emitted by `withdraw` when remaining stream deposit falls below the low balance threshold.
pub fn low_balance(env: &Env, id: u64, employer: &Address, remaining: i128, threshold: i128) {
    env.events().publish(
        (symbol_short!("low_bal"), id),
        (employer.clone(), remaining, threshold),
    );
}

/// Emitted when `set_low_balance_threshold` updates the stream's alert threshold.
///
/// Also emitted once per stream by `set_low_balance_threshold_batch`, so
/// indexers observe one event per change regardless of entrypoint used.
///
/// Topics: `("v1", "thresh_up", stream_id)`; data: `(old_threshold, new_threshold)`.
pub fn threshold_updated(env: &Env, stream_id: u64, old_threshold: i128, new_threshold: i128) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("thresh_up"), stream_id),
        (old_threshold, new_threshold),
    );
}

/// Emitted by `check_low_balance` when the remaining deposit is below the threshold.
/// On-demand alert mechanism for keeper bots.
pub fn low_balance_check(env: &Env, id: u64, employer: &Address, remaining: i128, threshold: i128) {
    env.events().publish(
        (symbol_short!("low_bal"), id),
        (employer.clone(), remaining, threshold),
    );
}

/// Emitted by `create_split_stream` when creating a multi-beneficiary stream (PROD-22).
pub fn split_stream_created(env: &Env, id: u64, employer: &Address, rate: i128) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("split"), id),
        (employer.clone(), rate),
    );
}

/// Emitted by `create_split_vest` when creating a multi-beneficiary linear
/// vest grant (SC-114). Mirrors `split_stream_created` but with a distinct
/// topic so indexers can discriminate vest splits from payroll splits.
pub fn split_vest_created(env: &Env, id: u64, employer: &Address, rate: i128) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("splt_vst"), id),
        (employer.clone(), rate),
    );
}

/// Emitted by `update_stream_metadata` when a stream's bounded metadata map
/// is replaced (SC-99). Data carries the number of entries stored so
/// off-chain indexers can track categorization without re-reading state.
pub fn metadata_updated(env: &Env, id: u64, entry_count: u32) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("meta_upd"), id),
        entry_count,
    );
}

/// Emitted by `emit_platform_stats` to provide periodic analytics checkpoints (PROD-23).
/// Enables efficient indexing of aggregated metrics without full ledger scans.
pub fn platform_stats(
    env: &Env,
    timestamp: u64,
    total_streams: u64,
    total_deposit_locked: i128,
    total_withdrawn: i128,
    active_streams: u64,
) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("p_stats")),
        (
            timestamp,
            total_streams,
            total_deposit_locked,
            total_withdrawn,
            active_streams,
        ),
    );
}

/// Emitted once, the first time a stream is touched after its cliff (PROD-17).
///
/// Topics: `("v1", "cliff", stream_id)`; data: the cliff ti

/// Emitted by `withdraw_all` after each chunked call (SC-58).
///
/// `withdraw_all` processes at most `WITHDRAW_ALL_MAX_STREAMS` streams per
/// invocation to stay within the instruction budget. This event lets
/// off-chain clients drive the chunking loop:
///
/// - `processed` — number of streams withdrawn in this call
/// - `remaining` — number of streams still pending (0 means the sweep is done)
/// - `total_withdrawn` — tokens withdrawn across this call's streams
///
/// Topics: `("v1", "wd_all")`; data: `(processed, remaining, total_withdrawn)`.
pub fn withdraw_all_chunked(
    env: &Env,
    processed: u32,
    remaining: u32,
    total_withdrawn: i128,
) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("wd_all")),
        (processed, remaining, total_withdrawn),
    );
}

// Restored from a97bb5d (dropped by a merge).
/// Emitted when the admin changes the per-ledger stream creation cap (SEC-24).
pub fn max_creates_per_ledger_updated(env: &Env, max: u32) {
    env.events()
        .publish((symbol_short!("v1"), symbol_short!("rl_upd"),), max);
}

/// Emitted by `withdraw_to` when the receipt holder directs a withdrawal to a
/// delegate recipient (SC-80). Topics: `("v1", "wd_to", id)`; data:
/// `(employee, to, amount)`.
pub fn withdraw_to(env: &Env, id: u64, employee: &Address, to: &Address, amount: i128) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("wd_to"), id),
        (employee.clone(), to.clone(), amount),
    );
}

/// Emitted when a stream's forward rate schedule is created or replaced
/// (SC-79). Data carries the number of `(timestamp, rate)` entries stored.
pub fn rate_schedule_set(env: &Env, id: u64, entry_count: u32) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("rate_sch"), id),
        entry_count,
    );
}

/// Emitted when a milestone vesting schedule is created or replaced (SC-78).
/// Data carries the number of `(timestamp, fraction)` milestones stored.
pub fn milestone_schedule_set(env: &Env, id: u64, milestone_count: u32) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("ms_sch"), id),
        milestone_count,
    );
}

/// Emitted when a stream is created with the immutable flag set (SC-77),
/// making it non-cancellable and non-pausable by the employer.
pub fn stream_immutable(env: &Env, id: u64) {
    env.events()
        .publish((symbol_short!("v1"), symbol_short!("immut"), id), ());
}

/// Emitted when an employer changes their public explorer privacy setting (PROD-56).
pub fn explorer_privacy_changed(env: &Env, employer: &Address, private: bool) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("exp_priv"), employer.clone()),
        private,
    );
}

/// Emitted when an employer proposes a new stream pending second-approver sign-off (PROD-57).
pub fn stream_proposed(env: &Env, nonce: u64, employer: &Address, employee: &Address) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("strm_prop"), nonce),
        (employer.clone(), employee.clone()),
    );
}

/// Emitted when a second approver approves and submits a pending stream proposal (PROD-57).
pub fn stream_approved(env: &Env, stream_id: u64, approver: &Address, nonce: u64) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("strm_appr"), stream_id),
        (approver.clone(), nonce),
    );
}

/// Emitted when an employer registers or changes their stream approver (PROD-57).
pub fn stream_approver_changed(env: &Env, employer: &Address, new_approver: &Address) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("appr_chg"), employer.clone()),
        new_approver.clone(),
    );
}

/// Emitted when an employee submits a rate-update request (PROD-58).
pub fn rate_request_submitted(env: &Env, stream_id: u64, requested_rate: i128) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("rate_req"), stream_id),
        requested_rate,
    );
}

/// Emitted when an employer accepts an employee's rate-update request (PROD-58).
pub fn rate_request_accepted(env: &Env, stream_id: u64, old_rate: i128, new_rate: i128) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("rate_acc"), stream_id),
        (old_rate, new_rate),
    );
}

/// Emitted when an employee's rate-update request is rejected by the employer (PROD-58).
pub fn rate_request_rejected(env: &Env, stream_id: u64) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("rate_rej"), stream_id),
        (),
    );
}

/// Emitted when a stream is paused with an explicit reason (PROD-59).
///
/// The employee dashboard and notification service subscribe to this event
/// to display the reason to the affected employee. When no reason is set,
/// this event is not emitted (use the standard `status` event instead).
pub fn stream_paused_with_reason(env: &Env, stream_id: u64, reason: &soroban_sdk::String) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("pause_rsn"), stream_id),
        reason.clone(),
    );
}

/// Emitted by `pay_bonus` when the employer sends a one-time bonus to the
/// stream's current receipt holder outside of the streaming rate (PROD-63).
///
/// Topics: `("v1", "bonus", stream_id)`; data: `(employer, recipient, amount)`.
pub fn bonus_paid(env: &Env, stream_id: u64, employer: &Address, recipient: &Address, amount: i128) {
    env.events().publish(
        (symbol_short!("v1"), symbol_short!("bonus"), stream_id),
        (employer.clone(), recipient.clone(), amount),
    );
}
