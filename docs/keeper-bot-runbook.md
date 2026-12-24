# Keeper-Bot Operations Runbook

Operational guide for running a keeper bot against the PayStream stream contract.
Keepers advance stream lifecycle state without requiring employee action. Function
details are in the [API reference](api-reference.md); admin procedures are in the
[operations runbook](operations-runbook.md).

## Environment

```bash
export NETWORK=testnet                   # or mainnet
export STREAM_ID=<STREAM_CONTRACT_ID>    # deployed stream contract ID
export ADMIN=<ADMIN_IDENTITY>            # stellar keys identity for the admin signer
export ADMIN_ADDRESS=$(stellar keys address "$ADMIN")
```

## 1. Keeper functions at a glance

| Function | Auth | Purpose | Trigger condition |
| --- | --- | --- | --- |
| `settle_stream(stream_id)` | none | Pays remaining claimable tokens to the receipt holder and moves `Active` → `Exhausted` | `status == Active`, `stop_time > 0`, `now >= stop_time` |
| `expire_streams(admin, nonce, stream_ids)` | admin + nonce | Batch-transitions expired streams to `Exhausted`; ineligible entries are skipped | `status == Active`, `stop_time > 0`, `now > stop_time + GRACE_PERIOD`, `claimable == 0` |
| `archive_stream(employer, stream_id)` | employer | Moves a finished stream from persistent to temporary storage | `status` is `Cancelled` or `Exhausted`, and `now >= ended_at + archive_wait_period` |

`GRACE_PERIOD` defaults to 7 days (`604_800` seconds). The archive wait period is
read via `get_archive_wait_period` (default 30 days).

## 2. Scheduling

Run the keeper on a fixed cadence (e.g. every 5–15 minutes) and keep each pass
idempotent — every function is safe to re-invoke.

1. **Discover candidates** with the SC-53 index query:

   ```bash
   stellar contract invoke --id "$STREAM_ID" --network "$NETWORK" -- \
     streams_expiring_before --timestamp "$(date +%s)"
   ```

   This returns up to `MAX_EXPIRING_RESULTS` stream IDs whose `stop_time` is at or
   before the given timestamp, in ascending index order. Page forward by advancing
   the timestamp if the result is saturated.

2. **Settle** each candidate whose `stop_time` has been reached:

   ```bash
   stellar contract invoke --id "$STREAM_ID" --source "$ADMIN" --network "$NETWORK" -- \
     settle_stream --stream_id <ID>
   ```

   `settle_stream` is permissionless; the `--source` only pays fees.

3. **Expire** streams past the grace period. Filter candidates with the SC-101
   eligibility query before batching:

   ```bash
   stellar contract invoke --id "$STREAM_ID" --network "$NETWORK" -- \
     is_stream_expirable --stream_id <ID>
   ```

   `is_stream_expirable` returns `(eligible, seconds_until_eligible)`. Only include
   IDs where `eligible == true`; use `seconds_until_eligible` to schedule the next
   check. Then submit the batch (read the admin nonce immediately before the call —
   see the [operations runbook](operations-runbook.md)):

   ```bash
   stellar contract invoke --id "$STREAM_ID" --source "$ADMIN" --network "$NETWORK" -- \
     expire_streams --admin "$ADMIN_ADDRESS" --nonce <NONCE> --stream_ids '[<ID>, ...]'
   ```

4. **Archive** finished streams once the wait period has elapsed. `archive_stream`
   requires the stream's **employer** signature, so the keeper must hold (or
   coordinate with) the employer key:

   ```bash
   stellar contract invoke --id "$STREAM_ID" --source "$EMPLOYER" --network "$NETWORK" -- \
     archive_stream --employer "$EMPLOYER_ADDRESS" --stream_id <ID>
   ```

## 3. Eligibility queries

- **SC-53 — `streams_expiring_before(timestamp)`**: read-only index scan returning
  stream IDs with `stop_time <= timestamp`. Use it to build the work queue for
  `settle_stream` and `expire_streams`. Bounded by `MAX_EXPIRING_RESULTS`.
- **SC-101 — `is_stream_expirable(stream_id)`**: read-only predicate returning
  `(eligible, seconds_until_eligible)` for `expire_streams`. A stream is eligible
  only when `stop_time > 0`, `now > stop_time + GRACE_PERIOD`, `status == Active`,
  and `claimable == 0`. `is_stream_expired(stream_id)` is the boolean-only variant.

Always gate `expire_streams` batches on SC-101 to avoid wasted nonce consumption:
the admin nonce is consumed even when every stream in the batch is skipped.

## 4. Failure handling

| Symptom | Cause | Action |
| --- | --- | --- |
| `E009` nonce mismatch | Stale or reused admin nonce | Re-read the nonce and retry the call once |
| `E015` stream not found | Stream ID no longer exists / wrong network | Drop the ID from the queue and log it |
| `E040` stream not ended | `archive_stream` on an `Active`/`Paused` stream | Skip; re-check after the stream settles or is cancelled |
| `E043` archive too early | Archive wait period not elapsed | Re-queue for `ended_at + archive_wait_period` |
| `E031`/reentrancy guard | Stream locked by an in-flight call | Retry on the next pass |
| `stop_time not reached` | `settle_stream` called before `stop_time` | Re-queue for `stop_time` |
| RPC timeout / submission failure | Network or node issue | Retry with backoff; keepers are idempotent |

General rules:

- **Never reuse a nonce.** Read it immediately before each `expire_streams` call.
- **Treat ineligible entries as skips, not errors.** `expire_streams` silently
  skips ineligible streams and never reverts for a single bad entry.
- **Bound batches.** Keep `stream_ids` within the contract's batch limit and split
  large queues across passes.
- **Alert on repeated failures.** Page an operator if the same stream fails more
  than N consecutive passes, or if the keeper has not completed a pass within its
  expected interval.

## 5. Observability

Track these signals per pass:

- **Queue depth** — number of IDs returned by `streams_expiring_before`.
- **Settled / expired / archived counts** — successful transitions per pass.
- **Skipped count** — ineligible entries returned by `expire_streams`.
- **Eligibility lag** — `seconds_until_eligible` from SC-101 for queued streams.
- **Error rate by code** — grouped by the error codes in the table above.
- **Pass duration and last-success timestamp** — alert if a pass does not complete
  within the expected interval.

Emit a structured log line per stream transition and per failure, including the
stream ID, function, ledger timestamp, and outcome.
