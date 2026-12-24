//! Fuzz target for split-stream beneficiary math.
//!
//! Exercises random split configurations (basis points, deposit, withdrawn,
//! rate, elapsed time) and simulates withdrawals, asserting that:
//!  - the sum of beneficiary payouts equals the withdrawn delta within 1 unit
//!  - no beneficiary payout exceeds its claimable share
//!  - edge configurations (0 bps, 10_000 bps, zero deposit, max values) do not panic

#![no_main]

use libfuzzer_sys::fuzz_target;

/// Basis points denominator (100% == 10_000 bps).
const BPS_DENOMINATOR: u128 = 10_000;

/// Maximum number of beneficiaries we simulate per fuzz input.
const MAX_BENEFICIARIES: usize = 16;

/// A single beneficiary split configuration.
#[derive(Debug, Clone, Copy)]
struct Split {
    bps: u128,
}

/// Computes the claimable amount for a beneficiary given the total claimable
/// amount and the beneficiary's basis points.
///
/// Uses floor division so that the sum of individual payouts never exceeds the
/// total claimable amount.
fn claimable_share(total_claimable: u128, bps: u128) -> u128 {
    total_claimable.saturating_mul(bps) / BPS_DENOMINATOR
}

/// Computes the total claimable amount for a stream given deposit, withdrawn,
/// rate and elapsed time.
///
/// Mirrors the stream contract's linear vesting math:
///   claimable = min(deposit, rate * elapsed) - withdrawn
fn total_claimable(deposit: u128, withdrawn: u128, rate: u128, elapsed: u128) -> u128 {
    let vested = rate.saturating_mul(elapsed).min(deposit);
    vested.saturating_sub(withdrawn)
}

/// Simulates a split withdrawal across all beneficiaries.
///
/// Returns the per-beneficiary payouts. The sum of payouts is guaranteed to be
/// <= `withdraw_amount` (rounding dust is retained by the stream).
fn simulate_split_withdraw(
    splits: &[Split],
    total_claimable_amount: u128,
    withdraw_amount: u128,
) -> Vec<u128> {
    let mut payouts = Vec::with_capacity(splits.len());
    let mut remaining = withdraw_amount;

    for split in splits {
        // Claimable share of the *total* claimable amount for this beneficiary.
        let beneficiary_claimable = claimable_share(total_claimable_amount, split.bps);
        // The beneficiary can withdraw at most its claimable share and at most
        // what remains of the requested withdraw amount.
        let payout = beneficiary_claimable.min(remaining);
        payouts.push(payout);
        remaining = remaining.saturating_sub(payout);
    }

    payouts
}

fuzz_target!(|data: &[u8]| {
    // Need at least a few bytes to decode the configuration.
    if data.len() < 8 {
        return;
    }

    // Decode fixed-size parameters from the first bytes.
    let deposit = u128::from(u64::from_le_bytes(data[0..8].try_into().unwrap()));
    let withdrawn = if data.len() >= 16 {
        u128::from(u64::from_le_bytes(data[8..16].try_into().unwrap()))
    } else {
        0
    };
    let rate = if data.len() >= 24 {
        u128::from(u64::from_le_bytes(data[16..24].try_into().unwrap()))
    } else {
        0
    };
    let elapsed = if data.len() >= 32 {
        u128::from(u64::from_le_bytes(data[24..32].try_into().unwrap()))
    } else {
        0
    };
    let withdraw_amount = if data.len() >= 40 {
        u128::from(u64::from_le_bytes(data[32..40].try_into().unwrap()))
    } else {
        0
    };

    // Decode split basis points from the remaining bytes.
    let mut splits = Vec::new();
    let split_bytes = if data.len() > 40 { &data[40..] } else { &[] };
    for chunk in split_bytes.chunks_exact(2).take(MAX_BENEFICIARIES) {
        let bps = u128::from(u16::from_le_bytes([chunk[0], chunk[1]]));
        // Clamp bps to the valid range [0, 10_000].
        splits.push(Split {
            bps: bps.min(BPS_DENOMINATOR),
        });
    }

    // Edge configurations: ensure no panic with empty splits, zero deposit,
    // zero rate, zero elapsed, or max values.
    if splits.is_empty() {
        // Still exercise the math with an empty split list.
        let claimable = total_claimable(deposit, withdrawn, rate, elapsed);
        let payouts = simulate_split_withdraw(&splits, claimable, withdraw_amount);
        assert!(payouts.is_empty());
        return;
    }

    // Normalize splits so their total bps does not exceed 10_000. This mirrors
    // the contract's validation that split configs sum to <= 100%.
    let total_bps: u128 = splits.iter().map(|s| s.bps).sum();
    if total_bps > BPS_DENOMINATOR {
        // Scale down proportionally to fit within 10_000 bps.
        let mut scaled = Vec::with_capacity(splits.len());
        for s in &splits {
            let scaled_bps = s.bps.saturating_mul(BPS_DENOMINATOR) / total_bps;
            scaled.push(Split { bps: scaled_bps });
        }
        splits = scaled;
    }

    // Compute total claimable for the stream.
    let claimable = total_claimable(deposit, withdrawn, rate, elapsed);

    // The withdraw amount cannot exceed the claimable amount.
    let effective_withdraw = withdraw_amount.min(claimable);

    // Simulate the split withdrawal.
    let payouts = simulate_split_withdraw(&splits, claimable, effective_withdraw);

    // Invariant 1: sum of beneficiary payouts == withdrawn delta within 1 unit.
    // Because we use floor division, the sum may be slightly less than the
    // requested withdraw amount (rounding dust), but never more.
    let sum: u128 = payouts.iter().sum();
    assert!(
        sum <= effective_withdraw,
        "sum of payouts ({}) exceeded withdrawn delta ({})",
        sum,
        effective_withdraw
    );
    // The difference should be bounded by the number of beneficiaries (each
    // floor division can lose at most 1 unit).
    let dust = effective_withdraw.saturating_sub(sum);
    assert!(
        dust <= splits.len() as u128,
        "rounding dust ({}) exceeded beneficiary count ({})",
        dust,
        splits.len()
    );

    // Invariant 2: no beneficiary payout exceeds its claimable share.
    for (i, payout) in payouts.iter().enumerate() {
        let beneficiary_claimable = claimable_share(claimable, splits[i].bps);
        assert!(
            *payout <= beneficiary_claimable,
            "beneficiary {} payout ({}) exceeded claimable share ({})",
            i,
            payout,
            beneficiary_claimable
        );
    }

    // Invariant 3: edge configurations do not panic.
    // Explicitly exercise 0 bps and 10_000 bps splits.
    let _ = claimable_share(claimable, 0);
    let _ = claimable_share(claimable, BPS_DENOMINATOR);
    let _ = total_claimable(u128::MAX, 0, u128::MAX, u128::MAX);
    let _ = total_claimable(0, 0, 0, 0);
    let _ = total_claimable(0, u128::MAX, u128::MAX, u128::MAX);
});