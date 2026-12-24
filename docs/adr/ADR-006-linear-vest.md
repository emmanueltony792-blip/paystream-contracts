# ADR-006: Linear Vest Schedules (`create_linear_vest`)

- **Status:** Accepted
- **Date:** 2025-01-01
- **Issue:** #545 (DOC-46)
- **Deciders:** Smart Contract Team
- **Related:** [ADR-002](ADR-002-per-second-accrual.md), [ADR-004](ADR-004-persistent-stream-storage.md), [template](template.md)

## Context

`create_linear_vest` funds a grant that vests linearly over a fixed
`vest_period`, with an optional `cliff`. It reuses the `Stream` record and the
existing withdraw/cancel machinery, but its accrual terms differ from a salary
stream: there is no per-second `rate` (the stored `rate_per_second` is 0), and
the grant is described by `(total_grant, vest_period, cliff)` instead.

Two questions had to be settled:

1. **Where do the vesting terms live?** Adding `total_grant`, `vest_period` and
   `cliff` to `Stream` would change the persisted `Stream` layout.
2. **What does the cliff do to accrual?** A cliff can either delay *accrual* or
   delay *claimability* of already-accrued value.

## Decision

### Separate `LinearVestSchedule` storage

Vesting terms are stored in their own persistent entry,
`DataKey::LinearVestSchedule(id)`, holding:

```rust
pub struct LinearVestSchedule {
    pub total_grant: i128,   // net grant after protocol fee
    pub vest_period: u64,    // total vesting duration in seconds
    pub cliff: Option<u64>,  // optional cliff duration
}
```

The hot `Stream` entry is written with `rate_per_second: 0`,
`deposit: net_grant`, `start_time: now` and `stop_time: now + vest_period`.
`Stream` is left byte-for-byte unchanged, so every previously persisted stream
continues to decode — the same decode-compatibility rule applied to cold fields
in [ADR-004](ADR-004-persistent-stream-storage.md). Readers that need vesting
terms fetch the schedule entry; readers that only need lifecycle state
(`status`, `withdrawn`, `deposit`) read the hot entry alone.

### Cliff accrual semantics

The cliff delays **claimability**, not accrual. Accrual starts at `start_time`
and is linear over `vest_period`:

```
claimable(t) = 0                                     if t < start + cliff
             = total_grant                             if t >= start + vest_period
             = total_grant * (t - start) / vest_period otherwise
```

So at the instant the cliff elapses, the full amount accrued since
`start_time` becomes claimable at once (a step, not a ramp), and vesting
continues linearly to `total_grant` at `start + vest_period`. `cliff` is
validated to be `<= vest_period`; `cliff = None` is equivalent to `cliff = 0`.
Integer division truncates toward zero, so claimable never exceeds the vested
amount.

## Alternatives considered

- **Inline fields on `Stream`.** Simpler reads, but changes the persisted
  struct layout and breaks decode of existing streams (and of the cold-field
  split in ADR-004). Rejected.
- **Cliff delays accrual** (accrual starts at `start + cliff`, vesting over
  `vest_period` from there). This makes the grant finish later than
  `start + vest_period` and contradicts the documented meaning of
  `vest_period`. Rejected.
- **Reuse `rate_per_second`** by storing `total_grant / vest_period`. Loses
  the remainder to rounding and cannot express a cliff. Rejected.

## Consequences

- Existing `Stream` entries remain decodable; no migration is required.
- Every vest read costs one extra persistent lookup, mitigated by the
  `StreamSchedule` cache in `utils.rs`, which reads cliff/schedule once and
  reuses it across repeated `claimable_amount` calls.
- `create_split_vest` shares the same schedule entry and accrual semantics,
  splitting claimable value by basis points.
- The cliff produces a single large claimable step at `start + cliff`; UIs
  should surface the cliff timestamp so recipients are not surprised.
