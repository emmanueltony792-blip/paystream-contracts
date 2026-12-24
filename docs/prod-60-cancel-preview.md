# PROD-60: Cancel Confirmation — Refund Policy & Estimated Refund Display

**Issue:** #620  
**Category:** Product  
**Priority:** Low  
**Effort:** Small  
**Depends on:** SC-68 (protocol-fee refund on cancel)

---

## Overview

Before an employer submits a `cancel_stream` transaction, the UI must show
the exact token split so the cancellation is never a surprise:

| Amount | Recipient | Description |
|--------|-----------|-------------|
| `claimable_amount` | Employee (receipt holder) | Tokens earned up to cancellation time |
| `refund_amount` | Employer | Unstreamed deposit returned |
| `fee_refund` | Employer | Protocol-fee share refunded for unstreamed portion (SC-68) |

---

## New entrypoint: `preview_cancel`

```
preview_cancel(stream_id: u64) → CancelPreview
```

**Read-only** — no auth required, no state mutation.

Returns a `CancelPreview` struct:

```rust
pub struct CancelPreview {
    pub claimable_amount: i128,  // employee's share at this instant
    pub refund_amount:    i128,  // employer's refund (deposit − withdrawn − claimable)
    pub fee_refund:       i128,  // protocol-fee portion refunded to employer
    pub total_deposit:    i128,  // net deposit currently held in escrow
}
```

### Invariant

```
claimable_amount + refund_amount == total_deposit - already_withdrawn
```

The fee refund is computed proportionally: if a protocol fee was paid upfront
for the full deposit, the employer gets back `fee_paid × (refund / total_deposit)`
for the unstreamed fraction — matching the formula in `cancel_stream` / SC-68.

### Errors

- E015 — stream not found
- E020 — stream is already Cancelled or Exhausted (nothing to preview)

---

## Usage example

```bash
stellar contract invoke \
  --id $STREAM_CONTRACT \
  -- preview_cancel \
  --stream_id 42
```

The dashboard should call this in a simulation before surfacing the
cancel confirmation modal. No transaction is submitted; the user sees
the split, then confirms (triggering the real `cancel_stream` call) or cancels.

---

## Protocol-fee policy (SC-68)

When a protocol fee was enabled at stream-creation time:

1. The employer paid `fee = deposit × fee_bps / 10000` upfront to the treasury.
2. The net deposit locked was `deposit − fee`.
3. At cancellation, the employer is refunded `fee × (refund / net_deposit)` —
   the pro-rata unstreamed portion — so the treasury only retains the fee for
   tokens that actually streamed.

`preview_cancel` reads the recorded fee via `get_stream_fee_paid` and passes it
through `compute_fee_refund` in `storage.rs` — the same path `cancel_stream`
uses, ensuring the preview always matches the actual cancellation.
