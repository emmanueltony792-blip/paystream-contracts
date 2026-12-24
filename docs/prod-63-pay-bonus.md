# PROD-63: One-Time Bonus Alongside a Stream

**Issue:** #623  
**Category:** Product  
**Priority:** Low  
**Effort:** Medium  
**Dependencies:** None

---

## Overview

Employers sometimes need to pay a one-time bonus (e.g. a signing bonus,
performance award, or holiday payment) to an employee alongside their
regular salary stream. The `pay_bonus` entrypoint enables an immediate,
non-streaming transfer to the stream's current receipt holder without
affecting the stream's rate, deposit, or accounting.

---

## New entrypoint: `pay_bonus`

```
pay_bonus(employer: Address, stream_id: u64, amount: i128)
```

**Requires auth from `employer`.**

Transfers `amount` tokens **directly** from the employer's wallet to the
stream's current receipt holder in a single on-chain transfer.

### Key properties

| Property | Detail |
|----------|--------|
| **Token** | Must use the stream's configured token (same asset) |
| **Recipient** | Current receipt holder (may differ from original employee if the receipt was transferred via PROD-01) |
| **Stream state** | Not modified — deposit, rate, withdrawn are unchanged |
| **Reversible** | No — an on-chain transfer is final |
| **Requires active stream** | Yes — stream must be Active or Paused; rejected if Cancelled or Exhausted (E020) |

### Event

Emits a `bonus_paid` event per payment:

```
topics: ("v1", "bonus", stream_id)
data:   (employer: Address, recipient: Address, amount: i128)
```

Indexers can use this event to build a bonus history log separate from
the streaming withdrawal history.

### Errors

| Code | Condition |
|------|-----------|
| E015 | Stream not found |
| E018 | `employer` does not match the stream's employer |
| E020 | Stream is Cancelled or Exhausted |
| E045 | `amount` is not positive |

---

## Usage example

```bash
stellar contract invoke \
  --id $STREAM_CONTRACT \
  -- pay_bonus \
  --employer $EMPLOYER \
  --stream_id 42 \
  --amount 5000000000  # 500 PST (7 decimals)
```

---

## Design rationale

### Why anchor the bonus to a stream?

Anchoring the bonus to a stream gives:
1. **Auth simplicity** — the employer already has an on-chain relationship
   with the stream contract for the employee; no extra allowance setup needed.
2. **Receipt awareness** — the bonus automatically goes to whoever currently
   holds the receipt (PROD-01), so a transferred receipt still routes correctly.
3. **Auditability** — `stream_id` in the event links the bonus to its payroll
   context for off-chain reporting.

### Why is the token fixed to the stream's token?

Bonuses denominated in the same token as the stream simplify accounting and
reduce the risk of the employer accidentally sending the wrong asset. If a
multi-token bonus is ever needed, a separate `pay_bonus_token` variant can be
added under a new issue.

### No deposit change

The bonus does not top up the stream. It is a direct employer-to-employee
transfer that leaves stream accounting untouched, so it cannot inadvertently
change the stream's runway, low-balance threshold alerts, or claimable amount.

---

## Access control summary

| Caller | Permitted? |
|--------|-----------|
| Stream's employer | ✅ Yes (requires auth) |
| Anyone else | ❌ No (E018) |
