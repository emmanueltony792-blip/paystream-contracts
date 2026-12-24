// SPDX-License-Identifier: Apache-2.0

//! Property-based test for split basis-point rounding (TEST-41, issue #556).
//!
//! For any split configuration of 2..=20 beneficiaries whose basis points sum
//! to 10_000, the sum of per-beneficiary payouts for a withdrawn delta must
//! equal that delta within 1 unit (integer division rounding dust).
//!
//! Run with:
//!   cargo test --package paystream-stream-fuzz --bin prop_split_basis_rounding

#![allow(dead_code)]

use proptest::prelude::*;

/// Split a withdrawn delta across basis-point shares using floor division.
/// Returns the per-beneficiary payouts.
fn split_payouts(delta: i128, shares: &[u32]) -> Vec<i128> {
    shares
        .iter()
        .map(|bp| delta * (*bp as i128) / 10_000)
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]

    /// Sum of payouts equals the withdrawn delta within 1 unit, for random
    /// split configs including up to 20 beneficiaries. No panics.
    #[test]
    fn prop_split_basis_point_rounding(
        delta in 0i128..=1_000_000_000_000i128,
        raw_shares in prop::collection::vec(1u32..=10_000u32, 2..=20),
    ) {
        // Normalise shares so they sum to exactly 10_000 basis points.
        let total: u64 = raw_shares.iter().map(|s| *s as u64).sum();
        let mut shares: Vec<u32> = raw_shares
            .iter()
            .map(|s| ((*s as u64) * 10_000 / total) as u32)
            .collect();
        let assigned: u64 = shares.iter().map(|s| *s as u64).sum();
        let remainder = (10_000u64 - assigned) as u32;
        if let Some(first) = shares.first_mut() {
            *first += remainder;
        }
        prop_assert_eq!(shares.iter().map(|s| *s as u64).sum::<u64>(), 10_000);

        let payouts = split_payouts(delta, &shares);
        let sum: i128 = payouts.iter().sum();

        // Rounding dust is at most 1 unit per beneficiary, but the invariant
        // required by the issue is that the sum matches the delta within 1.
        prop_assert!(
            (sum - delta).abs() <= 1,
            "sum of payouts {} != delta {} (diff {})",
            sum,
            delta,
            sum - delta
        );
    }
}
