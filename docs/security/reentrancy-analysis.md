# Reentrancy Analysis — PayStream Stream Contract

**Soroban SDK version this analysis applies to:** `22.0.0`  
**Last reviewed:** 2026-09-25  
**Audit reference:** MED-02 (Trail of Bits, 2026-04-23)  
**Next scheduled review:** On each Soroban SDK major version bump (see [checklist](#re-verification-checklist))

---

## 1. Background

The Trail of Bits audit (MED-02) flagged `cancel_stream` for performing two sequential token
transfers without a reentrancy guard, noting that Soroban's current execution model prevents
true re-entrancy but that the absence of documentation was a maintenance risk. This document
provides the full reentrancy analysis for both `withdraw` and `cancel_stream`, pins the
conclusions to Soroban SDK v22.0.0, and defines a checklist to re-verify on future SDK upgrades.

---

## 2. Soroban Execution Model (SDK v22.0.0)

Soroban (the Stellar smart contract runtime) enforces the following properties as of SDK v22.0.0:

### 2.1 Single-threaded, synchronous execution

Each Soroban transaction executes in a single thread. There is no concurrency within a
transaction, and no transaction can interleave with another on the same ledger entry.

### 2.2 No callbacks into the calling contract

Soroban's cross-contract call mechanism does not support callbacks into the *calling* contract
from within the same transaction. A contract `A` calling contract `B` cannot cause `B` to call
back into `A` before `A`'s call frame has returned. This eliminates the classic EVM re-entrancy
vector.

### 2.3 Call graph for `withdraw`

```
Employee → StreamContract::withdraw
              └─ token::Client::transfer  (leaf — SEP-41 token contract)
                    └─ [no callbacks into StreamContract possible]
```

`token::transfer` is a leaf call. The SEP-41 token contract has no mechanism to call back into
`StreamContract` during the transfer execution. The call graph has no cycle.

### 2.4 Call graph for `cancel_stream`

```
Employer → StreamContract::cancel_stream
              ├─ token::Client::transfer  → employee  (leaf)
              └─ token::Client::transfer  → employer  (leaf)
```

Both transfers are sequential and each is a leaf call. No re-entrant path exists in the current
Soroban execution model.

### 2.5 Call graph for `maybe_auto_topup`

```
Employer → StreamContract::withdraw
              ├─ token::Client::transfer  → employee  (leaf)
              └─ maybe_auto_topup
                    └─ token::Client::transfer_from  → employer  (leaf)
```

`maybe_auto_topup` runs *after* the employee payout transfer inside `withdraw`, and performs a
single `transfer_from` pull from the employer's allowance. Under SDK v22.0.0 both token calls are
leaf calls, so a malicious token cannot call back into `StreamContract` between the payout and the
top-up. The path is nevertheless guarded (see §3.1) because it is the only place where a
cross-contract call is made *after* another cross-contract call within the same entrypoint.

---

## 3. Reentrancy Guard in `withdraw`

`withdraw` maintains a `stream.locked` boolean flag as **defence-in-depth**:

```rust
assert!(!stream.locked, "{}", ERR_REENTRANT);
stream.locked = true;
save_stream(&env, &stream);          // write locked=true before transfer

// … cross-contract token::transfer …

stream.locked = false;
save_stream(&env, &stream);          // clear lock after transfer
```

The guard is set **before** the cross-contract call and cleared **after**, following the
checks-effects-interactions pattern. If the Soroban execution model ever changes to allow
callbacks, this guard will prevent double-withdrawal.

Test coverage: `test_reentrant_withdraw_rejected` in `contracts/stream/src/test.rs` manually
sets `stream.locked = true` and confirms that a subsequent `withdraw` call panics with `E003`.

### 3.1 Guard on `maybe_auto_topup`

`maybe_auto_topup` is invoked from `withdraw` while `stream.locked` is still `true` (the lock is
only cleared after the top-up attempt returns). The top-up path therefore inherits the same
defence-in-depth guard as `withdraw`:

- **Re-entry is rejected.** Any re-entrant call into `withdraw` (or any other entrypoint that
  checks `stream.locked`) during the `transfer_from` pull observes `locked == true` and panics
  with `ERR_REENTRANT` (`E003`).
- **No double-counting.** The top-up amount is computed and applied to `stream.deposit` only
  after `transfer_from` returns successfully, and the updated stream is persisted once. A
  re-entrant attempt cannot observe a partially-applied top-up, and a failed `transfer_from`
  leaves `deposit` unchanged.
- **Lock release ordering.** `stream.locked` is cleared and saved only after `maybe_auto_topup`
  has completed, so the lock covers the entire payout + top-up sequence.

Test coverage: `test_reentrant_token_cannot_reenter_topup` in `contracts/stream/src/test.rs`
registers a malicious token whose `transfer_from` attempts to re-enter `withdraw`; the test
asserts the re-entrant call panics with `E003` and that `stream.deposit` and `stream.withdrawn`
are unchanged after the outer call. A property/fuzz test drives random top-up amounts and
re-entry attempts and asserts the conservation invariant (§7) holds after every step.

---

## 4. `cancel_stream` — No Guard Required

`cancel_stream` does **not** have a `locked` guard. This is intentional and correct under the
current Soroban execution model for the following reasons:

1. **No re-entrant read between transfers.** After the first transfer (to the employee), the
   function reads no stream state before performing the second transfer (to the employer). The
   refund amount is computed from `stream.deposit - stream.withdrawn` before either transfer,
   so there is no window where stale state could be exploited.

2. **Status set to `Cancelled` after both transfers.** The stream status is written once, after
   all transfers complete. A partial execution (e.g., panic in the second transfer) would leave
   the stream in its pre-cancel state, which is safe — the employer could retry.

3. **Soroban single-threaded model.** No external contract can call back into `cancel_stream`
   during the token transfers.

The inline comment in `lib.rs::cancel_stream` documents this reasoning at the code level.

---

## 4a. Cross-Contract Paths Added After the Original Audit (SEC-39)

The following paths were introduced after the Trail of Bits review and were re-audited for
reentrancy under the same SDK v22.0.0 execution model (§2). All of them reach the token
contract only through leaf calls (`transfer`, `transfer_from`), so no cycle back into
`StreamContract` exists today. The `stream.locked` flag is the defence-in-depth guard.

| Path | Cross-contract calls | `locked` guard | State written before the call | Verdict |
|---|---|---|---|---|
| `withdraw` | `payout` → `token::transfer` (1 per beneficiary), then `maybe_auto_topup` → `token::try_transfer_from` | **Yes** — set before `payout`, cleared after `maybe_auto_topup` | `withdrawn`, `last_withdraw_time`, `pending_accrual`, `status` | Safe |
| `withdraw_amount` | same as `withdraw` | **Yes** — same set/clear window | same as `withdraw` | Safe |
| `withdraw_all` | loops `withdraw` per stream | **Yes** — inherited per stream | per stream | Safe |
| `transfer_receipt` | none (storage-only) | N/A | receipt owner written before any event | Safe |
| `settle` | `payout` → `token::transfer` | **Yes** — same guard as `withdraw` | terminal status written before payout | Safe |
| `transfer_stream` | none (storage-only) | N/A | employer/owner reassigned atomically | Safe |
| `maybe_auto_topup` | `token::try_transfer_from` | **Yes** — only ever called inside the `withdraw` lock window | `deposit`, `status`, `total_topped_up` written after the call returns | Safe |
| split withdraw (`payout` with beneficiaries) | N beneficiary `token::transfer` calls | **Yes** — inherited from `withdraw` | `withdrawn` updated before the loop; `distributed` is a local accumulator, not stream state | Safe |

Notes:

1. **`maybe_auto_topup` ordering.** The top-up call happens *inside* the `locked` window and its
   result is applied to `stream` only after `try_transfer_from` returns. A failure is swallowed
   (`Ok(Ok(()))` match) and never reverts the withdraw, so a hostile token cannot use the
   top-up to re-enter a half-updated stream.
2. **Split payout loop.** Each beneficiary transfer is a leaf call; the running `distributed`
   total lives in a local variable, so no partially-distributed state is ever persisted. If a
   later transfer panics, the whole transaction (including the `locked = true` write) rolls back.
3. **`transfer_receipt` / `transfer_stream`** perform no cross-contract calls at all; they are
   listed here only to confirm the audit scope is complete.
4. **`settle`** reuses the `withdraw` guard and writes the terminal status before paying out,
   so a re-entrant `settle`/`withdraw` would hit `ERR_REENTRANT` rather than double-pay.

---

## 5. Risk Assessment

| Scenario | Likelihood (SDK v22.0.0) | Impact | Mitigation |
|---|---|---|---|
| Re-entrant `withdraw` via token callback | **Not possible** — no callback mechanism | Critical | `stream.locked` guard (defence-in-depth) |
| Re-entrant `cancel_stream` via token callback | **Not possible** — no callback mechanism | High | Inline documentation; no re-entrant state read between transfers |
| Re-entrant `maybe_auto_topup` via malicious token `transfer_from` | **Not possible** — no callback mechanism | High | `stream.locked` remains set across the top-up; re-entry panics with `E003`; deposit updated only after `transfer_from` succeeds |
| Re-entrant `create_stream` | **Not possible** | Medium | N/A |
| Re-entrant `settle` / `withdraw_amount` / `withdraw_all` | **Not possible** — no callback mechanism | Critical | `stream.locked` guard (defence-in-depth) |
| Re-entrant `maybe_auto_topup` via `transfer_from` | **Not possible** — no callback mechanism | High | Runs inside the `withdraw` lock window; state applied after the call |
| Re-entrant split payout (N beneficiary transfers) | **Not possible** — leaf calls only | High | `stream.locked` guard; `distributed` is a local accumulator |
| Re-entrant `transfer_receipt` / `transfer_stream` | **Not possible** — no cross-contract calls | Low | N/A |
| Future SDK introduces callback mechanism | Possible on major version bump | Critical | Re-verify per checklist below |

---

## 6. Re-verification Checklist

Perform this checklist whenever the Soroban SDK major version changes (e.g., v22 → v23).

- [ ] **Read the SDK release notes.** Look specifically for changes to the cross-contract call
      model, host function additions (e.g., `call_with_callback`), or changes to transaction
      execution semantics.
- [ ] **Re-inspect the call graph.** For `withdraw` and `cancel_stream`, confirm that
      `token::transfer` remains a leaf call with no path back into `StreamContract`.
- [ ] **Check if `token::Client::transfer` signature changed.** A new parameter or return hook
      could introduce a callback path.
- [ ] **Review Soroban CAPs (Core Advancement Proposals).** Look for any CAP that introduces
      re-entrant execution, coroutines, or async patterns in the host environment.
- [ ] **Run the reentrancy tests.** `test_reentrant_withdraw_rejected` and
      `test_reentrant_token_cannot_reenter_topup` must still pass.
- [ ] **Update this document.** Record the new SDK version, review date, and any changes to the
      analysis above.
- [ ] **Update the upgrade guide.** Add a note in `docs/upgrade-guide.md` under the new SDK
      version section.

> **If any item above reveals a new re-entrancy path:** add a `locked` guard to `cancel_stream`
> following the same pattern as `withdraw`, and create a new issue to track the remediation.

---

## 7. Total-Deposit Conservation Invariant (SEC-38)

### 7.1 Statement

For every stream, at every point in its lifetime, the following must hold:

```
employee_withdrawn + employer_refunded + contract_held == total_deposited - fees
```

where:

- `employee_withdrawn` is the cumulative amount paid out to the employee via `withdraw`,
- `employer_refunded` is the cumulative amount returned to the employer via `cancel_stream`,
- `contract_held` is the amount still owed to the employee (`claimable_amount` at the time of
  observation, i.e. `deposit - withdrawn` for an active stream, `0` for a cancelled or settled
  stream),
- `total_deposited` is the sum of the initial `deposit` plus every `top_up`,
- `fees` is the cumulative protocol fee withheld at deposit/top-up time.

Equivalently, for an active stream: `withdrawn <= deposit` and
`claimable_amount <= deposit - withdrawn`. For a cancelled stream:
`withdrawn + refunded == deposit - fees` and `contract_held == 0`.

### 7.2 Invariant across entrypoints

| Entrypoint | Effect on the invariant |
|---|---|
| `create_stream` | Establishes the invariant: `contract_held = deposit - fees`, `withdrawn = refunded = 0`. |
| `top_up` | Increases `total_deposited` and `contract_held` by the same amount (minus fees); invariant preserved. |
| `withdraw` | Moves `amount` from `contract_held` to `employee_withdrawn`; the sum is unchanged. `withdrawn` is capped at `deposit`, so it can never exceed it. |
| `cancel_stream` | Moves the remaining `contract_held` to `employer_refunded` and sets `contract_held = 0`; the sum is unchanged. |
| `settle` | Terminal state: `contract_held = 0`, all funds accounted for in `withdrawn` + `refunded`. |
| `transfer` (stream ownership) | Does not move funds; the invariant is unaffected. |

### 7.3 Split and linear-vest streams

- **Linear vest:** `claimable_amount` is a monotonic function of ledger time, clamped to
  `deposit - withdrawn`. Because the clamp is applied before every transfer, the accrual can
  never push `withdrawn` past `deposit`.
- **Split streams:** each recipient's share is computed from the same `deposit`; the sum of all
  recipient shares plus any employer refund equals `deposit - fees`. Per-recipient
  `claimable_amount` is bounded by that recipient's remaining share, so the aggregate invariant
  holds.

### 7.4 Enforcement (tests)

The invariant is enforced by both fuzz and unit tests:

- **Fuzz:** property tests drive random sequences of `create_stream` / `top_up` / `withdraw` /
  `cancel_stream` / `settle` / `transfer` over both linear-vest and split streams and assert the
  conservation equation after every step.
- **Unit:** targeted tests cover each entrypoint in isolation and in combination, including
  boundary cases (withdraw the full claimable amount, cancel after partial withdrawal, top-up
  after partial withdrawal).

Any change to accrual, cap, or payout logic must keep these tests green; a failing invariant
test indicates a fund-accounting bug and must be treated as a security issue.

### 7.5 `withdrawn <= deposit` assertion (SEC-105)

In addition to the tests above, the contract asserts `withdrawn <= deposit` directly at runtime
via a shared helper (`assert_withdrawn_within_deposit`) called at the end of every entrypoint
that can mutate `withdrawn` or `deposit`:

| Entrypoint | Assertion site |
|---|---|
| `withdraw` | After the payout is applied and before the stream is saved. |
| `maybe_auto_topup` | After `deposit` is increased by the top-up amount. |
| `cancel_stream` | After the refund is computed and before the status is set to `Cancelled`. |
| `settle` | After the terminal accounting is applied. |
| `top_up` | After `deposit` is increased. |

**Behaviour:**

- **Debug builds (`#[cfg(debug_assertions)]`):** the check is a hard `assert!` that panics with a
  descriptive message if `withdrawn > deposit`. This makes accounting bugs fail loudly during
  development and in CI.
- **Release builds:** the check is compiled to a cheap comparison that returns an error
  (`ERR_INVARIANT_VIOLATED`) rather than panicking, so a violation can never silently corrupt
  state while adding no measurable gas/CPU overhead to the happy path (a single integer
  comparison per entrypoint).
- **Test:** `test_withdrawn_exceeds_deposit_fails_loudly` forces a corrupted stream state and
  confirms the assertion panics in debug builds and returns the invariant error in release
  builds.

---

## 8. Formal Verification of `claimable_amount` (SEC-37)

`claimable_amount` underpins all payouts, so its accrual and cap logic is formally verified
(e.g. with Kani / model checking) in addition to the invariant tests above.

### 8.1 Properties proven

- **No over-withdrawal:** for every reachable state, `claimable_amount <= deposit - withdrawn`.
- **Monotonic accrual:** for linear-vest streams, `claimable_amount` is non-decreasing in ledger
  time until it reaches the cap.
- **Cap correctness:** once `withdrawn == deposit`, `claimable_amount == 0` for all inputs.
- **Overflow safety:** all intermediate arithmetic in the accrual and cap computation is proven
  free of overflow/underflow for the full input domain (deposit, elapsed time, and rate bounded
  by the contract's enforced limits).

### 8.2 Coverage

The formal model covers both payroll (split) and linear-vest claimable computations, mirroring
the fuzz/unit invariant tests in §7.4.

### 8.3 Results

The proofs pass for the current implementation; results are recorded alongside the harness so
they can be re-run on any change to the accrual or cap logic. A failing proof is a release
blocker.

---

## 9. Changelog

| Date | SDK Version | Reviewer | Notes |
|---|---|---|---|
| 2026-09-25 | 22.0.0 | Initial analysis | MED-02 resolution documented; guard confirmed on `withdraw`; `cancel_stream` analysed and documented as safe |
| 2026-09-25 | 22.0.0 | SEC-37 / SEC-38 | Added total-deposit conservation invariant (§7) and formal-verification summary for `claimable_amount` (§8) |
| 2026-09-25 | 22.0.0 | SEC-104 / SEC-105 | Added `maybe_auto_topup` re-entrancy analysis and guard coverage (§2.5, §3.1, §5); documented `withdrawn <= deposit` runtime assertion (§7.5) |
