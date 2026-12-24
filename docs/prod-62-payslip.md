# PROD-62: Printable Payslip Generation

**Issue:** #622  
**Category:** Product  
**Priority:** Low  
**Effort:** Medium  
**Depends on:** BE-13 (indexer data)

---

## Overview

Employees need a printable/exportable payslip per withdrawal period. The
contract exposes a read-only `generate_payslip` entrypoint that computes
accurate token accrual over a caller-specified period using the same
per-second rate logic as `claimable_amount`.

---

## New entrypoint: `generate_payslip`

```
generate_payslip(
    caller: Address,
    stream_id: u64,
    period_start: u64,  // Unix seconds, inclusive
    period_end: u64,    // Unix seconds, inclusive (≥ period_start)
) → Payslip
```

**Requires auth from `caller`.**

Returns a `Payslip` struct:

```rust
pub struct Payslip {
    pub stream_id:       u64,
    pub employer:        Address,  // payer
    pub employee:        Address,  // current receipt holder (payee)
    pub token:           Address,  // token contract address
    pub period_start:    u64,      // period start (Unix seconds)
    pub period_end:      u64,      // period end   (Unix seconds)
    pub accrued:         i128,     // tokens accrued during [period_start, period_end]
    pub total_withdrawn: i128,     // cumulative withdrawn as of period_end
    pub rate_per_second: i128,     // rate active at period_start
}
```

### Access control

Only the stream's **employer** or the current **receipt holder** may request a
payslip, since it exposes earnings data. Any other caller gets E018.

### Accrual calculation

```
accrued = claimable_at(period_end) − claimable_at(period_start)
```

This isolates the period's earnings from prior history. The result is
clamped to `≥ 0` to handle edge cases where `period_start` precedes the
stream's accrual start.

### Errors

- E015 — stream not found
- E016 / E018 — caller is neither the employer nor the receipt holder
- Panics if `period_end < period_start`

---

## Usage example

```bash
# Payslip for December 2025
stellar contract invoke \
  --id $STREAM_CONTRACT \
  -- generate_payslip \
  --caller $EMPLOYER \
  --stream_id 42 \
  --period_start 1764547200 \
  --period_end 1767225599
```

---

## PDF/printable export

The UI renders the returned `Payslip` struct into a printable HTML template
(or PDF via browser print / headless renderer). Recommended fields to include
on the printed slip:

- Employer name / address
- Employee name / address (or receipt holder)
- Token symbol and decimals (via `token_decimals` — PROD-61)
- Period: `period_start` → `period_end` (formatted as human dates)
- Accrued amount (formatted with token decimals)
- Cumulative total withdrawn
- Rate per second (optional — for auditors)
- Stream ID (for support reference)

---

## Accuracy notes

- For streams with a **forward rate schedule** (SC-79), `rate_per_second`
  returns the rate at `period_start`. The `accrued` computation uses
  `stream_claimable_amount` which already accounts for schedule transitions.
- For **paused** streams, time during which the stream was paused contributes
  `0` to accrual, so the payslip naturally reflects only active streaming time.
- For **milestone** and **linear vest** streams, accrual uses the respective
  schedule logic — the payslip is correct for all stream types.
