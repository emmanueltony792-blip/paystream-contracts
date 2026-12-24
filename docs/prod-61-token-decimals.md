# PROD-61: Localize Amount Formatting by Token Decimals

**Issue:** #621  
**Category:** Product  
**Priority:** Medium  
**Effort:** Small  
**Depends on:** TOK-32 (`metadata()` / `decimals()` on the token contract)

---

## Problem

The dashboard previously hardcoded 7 decimal places for all token amounts.
Tokens deployed with different decimal counts (e.g. a stablecoin with 6
decimals, or a micro-payment token with 2) would display incorrect amounts.

---

## Solution

Two new read-only contract entrypoints:

### `token_decimals`

```
token_decimals(token_address: Address) → u32
```

Returns the decimal count from the token's SEP-41 `decimals()` function.
Falls back to `7` when the token does not expose `decimals()` (pre-TOK-32
tokens or non-PayStream tokens).

```bash
stellar contract invoke \
  --id $STREAM_CONTRACT \
  -- token_decimals \
  --token_address $TOKEN
```

### `format_token_amount`

```
format_token_amount(token_address: Address, raw: i128) → FormattedAmount
```

Returns a `FormattedAmount` struct:

```rust
pub struct FormattedAmount {
    pub raw:        i128,  // original integer amount (unchanged)
    pub decimals:   u32,   // decimal places read from token metadata
    pub whole:      i128,  // integer part  (raw / 10^decimals)
    pub fractional: i128,  // remainder      (raw % 10^decimals)
}
```

#### Example (USDC-like token, 6 decimals)

| Input (`raw`) | `decimals` | `whole` | `fractional` |
|--------------|------------|---------|--------------|
| `1_500_000`  | `6`        | `1`     | `500000`     |
| `7_000_000`  | `6`        | `7`     | `0`          |
| `123`        | `6`        | `0`     | `123`        |

Display as: `{whole}.{fractional zero-padded to decimals digits}`  
→ `1.500000`, `7.000000`, `0.000123`

---

## Fallback behaviour

When `decimals()` is not available on the token contract, `7` is used as the
fallback. This matches the previous hardcoded behaviour so existing PST-token
displays remain correct without any dashboard changes.

---

## Dashboard integration

Replace every instance of the hardcoded `/ 10_000_000` (or equivalent) in the
dashboard with a call to `token_decimals` cached per token address. Use
`format_token_amount` for display-ready decomposition.

Amounts should be consistent across:
- Stream list (deposit, withdrawn, claimable)
- Cancel confirmation modal (integrates with PROD-60)
- Payslip view (integrates with PROD-62)
- Withdrawal history

---

## Consistency

All views that display token amounts must call `format_token_amount` (or
`token_decimals`) from the same token address so amounts are consistent
across the UI. Never mix hardcoded and dynamic decimal handling for the
same token.
