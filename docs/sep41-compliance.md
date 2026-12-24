# SEP-41 compliance — `paystream-token` (TOK-20)

Checklist of the PayStream token contract (`contracts/token`) against the
[SEP-41 Token Interface](https://github.com/stellar/stellar-protocol/blob/master/ecosystem/sep-0041.md),
including the CAP-67 revision (Protocol 23) that makes the `transfer`
recipient a `MuxedAddress`.

**Spec version checked:** SEP-41 as published in `stellar-protocol` `master`
with the CAP-67 muxed-address amendment (`transfer(from: Address, to:
MuxedAddress, amount: i128)`), against soroban-sdk 28.0.0.

**Status legend:** ✅ implemented · ⚠️ partial / intentional deviation · ⏳ deferred

---

## Interface functions

| SEP-41 function | Status | Notes |
|---|---|---|
| `allowance(from, spender) -> i128` | ✅ | Returns 0 once `expiration_ledger` has passed. Previously returned `(i128, u32)`, which **broke every SEP-41 caller** (e.g. `soroban_sdk::token::Client`) at decode time. The tuple is still available as the non-standard `allowance_with_expiration`. |
| `approve(from, spender, amount, expiration_ledger)` | ✅ | Requires `from` auth. Rejects negative `amount`; rejects `expiration_ledger < current ledger` when `amount > 0`. Extends the temporary allowance entry's TTL to its expiration ledger. Emits `approve`. |
| `increase_allowance(from, spender, delta, expiration_ledger)` | ➕ | Non-standard convenience method (TOK-27). Requires `from` auth. Computes the new allowance as `current + delta` relative to the live allowance (an expired allowance counts as 0), so concurrent approvals do not clobber each other. `delta` must be non-negative; the sum is checked and fails on `i128` overflow. `expiration_ledger` is validated exactly like `approve` (must not be in the past when the resulting allowance is `> 0`) and the temporary entry's TTL is extended to it. Emits `approve` with the resulting amount. |
| `decrease_allowance(from, spender, delta, expiration_ledger)` | ➕ | Non-standard convenience method (TOK-27). Requires `from` auth. Computes the new allowance as `current - delta`, saturating at 0 (an expired allowance counts as 0, so the result is 0 and the spender is effectively revoked). `delta` must be non-negative. `expiration_ledger` is validated like `approve`; when the resulting allowance is 0 the entry is cleared and no future expiration is required. Emits `approve` with the resulting amount. |
| `allowances(owner, start, limit) -> Vec<AllowanceEntry>` | ➕ | Non-standard read-only enumeration query (TOK-28). Returns `(spender, amount, expiration_ledger)` triples for `owner`, sorted by spender, paginated by `start` (offset) and `limit` (capped at a contract maximum). Entries whose `expiration_ledger` has passed are filtered out, so only active allowances are returned. Requires no auth and writes no storage. |
| `balance(id) -> i128` | ✅ | 0 for unknown addresses. |
| `transfer(from, to: MuxedAddress, amount)` | ⚠️ | Requires `from` auth. Per CAP-67, `to` is a `MuxedAddress`: balances are keyed by the **underlying address** returned by `MuxedAddress::address()`, so a muxed recipient shares the balance of its base account. The muxed id is surfaced **only** in the `transfer` event data as `to_muxed_id` (see *Events*). **Deviation:** `amount == 0` is rejected (`"amount must be positive"`) where SEP-41 only forbids negative amounts — see *Deviations*. |
| `transfer_from(spender, from, to, amount)` | ⚠️ | Requires `spender` auth; checks expiry, allowance and balance; decrements the allowance; emits `transfer`. Same zero-amount deviation. **Fixed:** negative amounts were previously accepted and moved tokens *to* `from` while increasing the allowance. |
| `burn(from, amount)` | ⚠️ | Requires `from` auth; reduces balance and total supply; emits `burn`. Same zero-amount deviation. |
| `burn_from(spender, from, amount)` | ⚠️ | Allowance-checked burn; emits `burn`. Same zero-amount deviation. |
| `decimals() -> u32` | ✅ | Defaults to 7 (as the SAC) until set once by the admin via `set_metadata`. |
| `name() -> String` | ✅ | Default `"PayStream Token"`; set-once via `set_metadata`. |
| `symbol() -> String` | ✅ | Default `"PST"`; set-once via `set_metadata`. |
| `metadata() -> TokenMetadata` | ➕ | Non-standard convenience query (TOK-32): returns `{name, symbol, decimal}` in a single call instead of three round-trips. Read-only and backed by the same write-once storage as `decimals`/`name`/`symbol`, so results are cache-friendly and stable once `set_metadata` has been called. |
| `max_supply() -> i128` | ➕ | Non-standard read-only query (TOK-21): returns the configured supply cap, or `0` when the token is uncapped. Backed by the same storage that `mint` checks, so clients can display the cap without a write path. |

## Events

All token events use the SEP-41 reference topic layout: a single short-symbol
event name as topic 0, followed by the indexed `Address` participants as
`Symbol`-free `Address` topics, and the amount (plus any auxiliary fields) in
the data payload. Every entrypoint emits the same shape, so an indexer can
decode all of them with one generic rule and no per-entrypoint special-casing.

| SEP-41 event | Topics | Data | Status |
|---|---|---|---|
| `transfer` | `["transfer", from: Address, to: Address]` | `amount: i128`, or `{amount: i128, to_muxed_id: u64}` when `to` is muxed | ✅ (emitted by `transfer` and `transfer_from`) |
| `approve` | `["approve", from: Address, spender: Address]` | `[amount: i128, expiration_ledger: u32]` | ✅ (emitted by `approve`, `increase_allowance` and `decrease_allowance`) |
| `burn` | `["burn", from: Address]` | `amount: i128` | ✅ (emitted by `burn` and `burn_from`) |
| `mint` (admin interface, not required by SEP-41) | `["mint", to: Address]` | `amount: i128` | ✅ |

### CAP-67 muxed addresses

`transfer` accepts a `MuxedAddress` for `to` (CAP-67, Protocol 23). The
handling is:

- **Balances key on the underlying address.** The contract stores and updates
  balances under `to.address()` — the base `Address` of the muxed address — so
  a muxed recipient and its base account are the same balance holder. Muxed
  ids never appear in storage keys.
- **Muxed id is event-only.** When `to` is muxed, the `transfer` event's `to`
  topic is the underlying `Address` and the event data is
  `{amount: i128, to_muxed_id: u64}`; for a non-muxed `to` the data is the
  bare `amount: i128`. The muxed id is not persisted anywhere else.

Topic 0 is always the bare event name (`transfer`, `approve`, `burn`,
`mint`) — never a tuple or a composite symbol — and the participant addresses
follow in the same order as the corresponding function's parameters. The
`approve` event is shared by `approve`, `increase_allowance` and
`decrease_allowance`, so relative allowance changes are observable through the
same topic as an overwrite approval.

Before this change the token emitted **no events at all**, so wallets and
indexers following SEP-41 could not observe PayStream token movements.

## Admin / non-SEP-41 functions

These are PayStream extensions and are outside SEP-41: `initialize`, `mint`
(with replay-protection nonce), `admin_nonce`, `set_metadata`,
`set_max_supply` (admin-gated, nonce-protected setter for the `max_supply`
cap; rejects a cap below the current `total_supply`, and `0` means uncapped),
`burn_from_batch` (all-or-nothing batch burn against per-entry allowances
with a single nonce), `allowance_with_expiration`, `increase_allowance`,
`decrease_allowance`, `allowances`, `upgrade`, `migrate`, `propose_admin`,
`accept_admin`, `total_supply`, `max_supply`.

## Deviations and deferred items

| Item | Status | Rationale |
|---|---|---|
| Zero-amount `transfer` / `transfer_from` / `burn` / `burn_from` rejected | ⚠️ deferred | SEP-41 permits `amount == 0` (only negatives must fail). The stream contract never sends 0-amount transfers (it guards every call with `> 0`), and rejecting 0 has caught integration bugs. Relaxing it changes existing error behaviour, so it is left for a maintainer decision. To be fully strict-compliant, change the `amount > 0` checks to `amount >= 0` and treat 0 as a no-op that still emits the event. |
| Clawback / `set_authorized` / `authorized` | ⏳ out of scope | Part of the Stellar Asset Contract admin interface, not SEP-41. Not planned for PayStream token. |
| Events via `#[contractevent]` | ⏳ deferred | soroban-sdk 28 deprecates `Events::publish`; the topic layout above is produced with `publish` so it matches SEP-41 exactly. Migrating to `#[contractevent]` types is a follow-up refactor with no wire change. |

Follow-up issues for the deferred rows should be filed by a maintainer before
mainnet (this PR does not open issues on the upstream tracker).

## How compliance is verified

- `contracts/token/src/test.rs` → `mod sep41`: metadata defaults and
  set-once, expired allowance → 0, negative approve / `transfer_from`
  rejected, the exact topics/data of `transfer`, muxed `transfer`, `approve`,
  `burn` and `mint` events, `test_transfer_to_muxed_recipient` (a transfer to
  a muxed recipient credits the underlying address and emits `to_muxed_id`),
  and a round-trip through
  `soroban_sdk::token::TokenClient` (the generic SEP-41 client) to prove the
  ABI decodes under the standard interface.
- Event snapshot tests (`contracts/token/src/test_snapshots/`) are regenerated
  from the standardized topic layout, so any drift in topic ordering or data
  shape fails CI.
- `increase_allowance` / `decrease_allowance` tests cover relative updates,
  `i128` overflow on increase, saturation at 0 on decrease, expired-allowance
  handling, past `expiration_ledger` rejection, auth requirements, and the
  emitted `approve` event.
- `allowances` tests cover pagination bounds, read-only behaviour, and
  filtering of expired allowances.
- `max_supply()` (TOK-21) is covered by a snapshot test asserting the default
  `0` (uncapped) value and the value after `set_max_supply`; `set_max_supply`
  and `burn_from_batch` have boundary, replay-protection and expiry tests.
- `contracts/token/fuzz` (TOK-19) fuzzes transfer, allowance and mint/burn
  invariants.
