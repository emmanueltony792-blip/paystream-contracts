# Frequently Asked Questions

Answers for integrators building on the PayStream stream contract. See the [API reference](api-reference.md) for full function details.

## Stream lifecycle

**1. What happens if the employee doesn't withdraw for a year?**
Nothing is lost. Tokens keep accruing at `rate_per_second` until the deposit is fully earned (or `stop_time` is reached). The employee can withdraw the full accrued amount at any time, capped at `deposit - withdrawn`. See [`claimable`](api-reference.md#claimable) and [`withdraw`](api-reference.md#withdraw).

**2. Can an employer cancel before any time passes?**
Yes. `cancel_stream` works on any stream that is not already Cancelled or Exhausted. If no time has elapsed the employee receives 0 and the employer is refunded the full deposit. See [`cancel_stream`](api-reference.md#cancel_stream).

**3. What is the minimum stream duration?**
There is no minimum duration. The only constraints are that `stop_time` (when non-zero) must be in the future, `rate_per_second` must be between 1 and 1,000,000,000, and `deposit` must meet the admin-configured minimum. Effective duration is `deposit / rate_per_second` seconds, or until `stop_time`. See [`create_stream`](api-reference.md#create_stream).

**4. What happens to accrued tokens when a stream is paused?**
`resume_stream` resets `last_withdraw_time` to the resume timestamp, so the paused interval is excluded from accrual and any unwithdrawn pre-pause balance is not carried over. Employees should withdraw before a pause. See [`resume_stream`](api-reference.md#resume_stream) and the [claimable worked examples](api-reference.md#worked-examples).

**5. Can the rate be changed mid-stream?**
Yes. `update_rate` works on Active or Paused streams. Elapsed time is settled at the old rate and new accrual uses the new rate. See [`update_rate`](api-reference.md#update_rate).

**6. Can I add funds to a running stream?**
Yes, with `top_up`. Cancelled and Exhausted streams cannot be topped up (E005 / E006).

## Token requirements

**7. Which tokens are supported?**
Any SEP-41 compliant token contract, passed as `token_address` to [`create_stream`](api-reference.md#create_stream).

**8. Why did `create_stream` fail on the token transfer?**
The employer must hold at least `deposit` tokens and, where required by the token, have approved the stream contract to pull them. See the token [`approve`](api-reference.md#approve) function.

## Admin operations

**9. What does pausing the contract do?**
`pause_contract` blocks state-changing user operations such as `create_stream` and `withdraw` (E013) until `unpause_contract` is called. Read-only queries keep working. See [`pause_contract`](api-reference.md#pause_contract).

**10. What is the admin nonce and why did my call fail with E009?**
Every admin call takes the current nonce for replay protection and increments it on success. Read it with [`admin_nonce`](api-reference.md#admin_nonce) immediately before each admin call. Step-by-step commands are in the [operations runbook](operations-runbook.md).

**11. How is admin ownership transferred?**
In two steps: the current admin calls `propose_admin` with the current nonce, then the new admin calls `accept_admin` with that same nonce. See [`propose_admin`](api-reference.md#propose_admin) and [`accept_admin`](api-reference.md#accept_admin).

## Upgrade process

**12. How is the contract upgraded?**
The admin proposes a new WASM hash with `propose_upgrade`; after a 48-hour timelock it is applied with `execute_upgrade`. Stream state is preserved. See [`upgrade`](api-reference.md#upgrade) and the [upgrade guide](upgrade-guide.md).

## Fees, rate limits, batches and receipts

**20. Are there protocol fees?**
Yes, optionally. The admin configures a fee in basis points plus a treasury address with `set_protocol_fee`; read the current setting with `get_protocol_fee`. The fee is deducted from the deposit at creation time, so the stream holds the net amount (`deposit - fee`) and the fee is forwarded to the treasury. Fees default to zero (disabled). Changing the fee only affects streams created afterwards. See [`set_protocol_fee`](api-reference.md#set_protocol_fee).

**21. Why did `create_stream` fail with a rate-limit error?**
Stream creation is rate limited per employer per ledger: the contract keeps a temporary counter keyed by `(employer, ledger sequence)` and rejects the call once the configured limit is reached. The counter resets on the next ledger, so retry in a later ledger or split the work across transactions. See [rate-limit design](rate-limit-design.md).

**22. Are batch calls atomic?**
Yes. `batch_create` and `batch_cancel` run inside a single contract invocation: if any item in the batch fails validation or auth, the whole call reverts and no stream is created, cancelled or refunded. Size batches within the contract's maximum batch size and expect all-or-nothing semantics when handling errors. See [`batch_create`](api-reference.md#batch_create) and [`batch_cancel`](api-reference.md#batch_cancel).

**23. Can a stream receipt be transferred?**
Yes. The receipt is a separate ownership record: the current receipt owner authorises `transfer_receipt`, after which the new owner is the only address allowed to withdraw or cancel that stream. Query the owner with `receipt_owner`. Transferring a receipt does not move any tokens by itself. See [`transfer_receipt`](api-reference.md#transfer_receipt).

**24. Do upgrades change stream state or the event schema?**
No. Upgrades replace only the WASM; all stream, receipt and admin storage is preserved, and `migrate` backfills any new fields in bounded batches (`MIGRATE_BATCH_SIZE`). Indexers should read `contract_event_version` to detect event-schema changes. See [FAQ 12](#upgrade-process) and the [upgrade guide](upgrade-guide.md).

## Error codes

**13. Where can I find the meaning of an error code like `E017`?**
All error codes are listed in [Error Codes](api-reference.md#error-codes). Panics carry the code as a message prefix, e.g. `E017: stream is not active`.

**14. Why does `withdraw` fail with E017?**
Withdrawals are only allowed on Active (or Exhausted) streams. Paused and Cancelled streams reject withdrawals.

## Operational questions

**15. A stream passed its `stop_time`. What should operators do?**
Accrual stops at `stop_time`, but the stream stays `Active` until the employee withdraws the remainder. Call [`check_stream_expiry`](api-reference.md#check_stream_expiry) to emit monitoring events. Once the 7-day grace period has passed and `claimable` is 0, the admin can mark the stream `Exhausted` with [`expire_streams`](api-reference.md#expire_streams). Streams that still have a claimable balance are skipped, so expiry never takes earned funds. Commands: [runbook § Expire stale streams](operations-runbook.md#3-expire-stale-streams).

**16. How do we rotate the admin key?**
Use the two-step transfer: `propose_admin` from the current key, then `accept_admin` from the new key, each with the current nonce. Check `admin_nonce` before each call. If the old key may be compromised, pause the contract first, rotate, then unpause from the new key. See [runbook § Admin transfer](operations-runbook.md#4-admin-transfer) and [FAQ 11](#admin-operations).

**17. The contract is paused. How do we recover?**
Pausing changes no stream state. Accrual is time-based, so employees are not shortchanged: what they earn while the contract is paused becomes withdrawable after `unpause_contract`. Find the cause, confirm the fix, then unpause with the current nonce. See [runbook § Pause / unpause](operations-runbook.md#2-pause--unpause-the-contract).

**18. An upgrade failed or went wrong. How do we recover?**
If `execute_upgrade` reverts, the old WASM keeps running and no state changes. Fix the cause (wrong nonce, timelock not elapsed, wrong hash) and try again. If a bad WASM was installed, propose and execute a corrected or previous WASM hash through the same timelocked flow; pause the contract in the meantime if users are at risk. Stream storage is kept across upgrades. See [upgrade guide](upgrade-guide.md) and [runbook § Contract upgrade](operations-runbook.md#5-contract-upgrade).

**19. Does changing `min_deposit` affect existing streams?**
No. [`set_min_deposit`](api-reference.md#set_min_deposit) is only checked when a stream is created. Existing streams, top-ups and withdrawals are unaffected. See [runbook § Set minimum deposit](operations-runbook.md#3-set-minimum-deposit).
