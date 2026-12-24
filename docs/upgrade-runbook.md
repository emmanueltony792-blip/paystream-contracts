# Upgrade Runbook: Contract WASM Upgrades

Operational runbook for the time-locked `propose_upgrade` → `execute_upgrade` flow of the **stream** and **token** contracts. For Soroban SDK version bumps, see [upgrade-guide.md](upgrade-guide.md) and [soroban-sdk-upgrade.md](soroban-sdk-upgrade.md). For failed-upgrade detection, communication, and rollback, see [rollback-runbook.md](rollback-runbook.md).

**Key constants**

| Constant | Value | Ledgers (≈5 s each) |
|---|---|---|
| `TIMELOCK_DELAY` | 172 800 s (48 h) | ≈ 34 560 |

Every admin call consumes the current admin nonce. Read it with `admin_nonce` before each step. A wrong nonce fails with E009.

The runbook applies to both contracts. Pick the target with `CONTRACT` and the matching WASM artifact:

| `CONTRACT` | `ID` | WASM artifact |
|---|---|---|
| `stream` | `<STREAM_CONTRACT_ID>` | `paystream_stream.wasm` |
| `token` | `<TOKEN_CONTRACT_ID>` | `paystream_token.wasm` |

```bash
export NET=testnet CONTRACT=stream
export ID=<STREAM_CONTRACT_ID> ADMIN=<admin-identity>
export WASM=target/wasm32v1-none/release/paystream_stream.wasm
# For the token contract instead:
#   export CONTRACT=token ID=<TOKEN_CONTRACT_ID> WASM=target/wasm32v1-none/release/paystream_token.wasm

nonce() { stellar contract invoke --id $ID --source $ADMIN --network $NET -- admin_nonce; }
```

> All commands below were validated on a sandbox (local `stellar network container` + testnet) before being added here. Re-run them on testnet before mainnet.

## CI-driven upgrade workflow

The manual commands in this runbook remain the fallback. The preferred path is the **Contract Upgrade** GitHub Actions workflow (`.github/workflows/contract-upgrade.yml`), which builds, hashes, and records the release WASM and drives the timelock steps.

| Job | Trigger | What it does |
|---|---|---|
| `build` | push to `main`, tag, or manual dispatch | Runs `cargo test`, builds `paystream_stream.wasm` and `paystream_token.wasm`, computes their SHA-256 hashes, and uploads them as the `upgrade-wasm` artifact |
| `propose` | manual dispatch (`action=propose`) | Uploads the WASM, calls `propose_upgrade`, and records the WASM hash, upload hash, nonce, and `unlock_time` in the release artifact |
| `verify` | manual dispatch (`action=verify`) | Reads `pending_upgrade` and `version` and checks the pending hash matches the recorded release hash |
| `execute` | manual dispatch (`action=execute`) | Refuses to run until the recorded `unlock_time` has elapsed, then calls `execute_upgrade` and `migrate` |

1. **Build and hash in CI.** The `build` job produces the WASM and a `wasm-hashes.txt` file in the `upgrade-wasm` artifact. Download it and confirm the hash matches your local build before proposing:
   ```bash
   gh run download --name upgrade-wasm --dir ./upgrade-artifact
   cat ./upgrade-artifact/wasm-hashes.txt
   ```
2. **Propose (manual).** Dispatch the workflow with `action=propose`, the target `contract` (`stream` or `token`), and the `network`. The job uploads the WASM, proposes the upgrade, and writes `upgrade-record.json` (contract, network, wasm hash, upload hash, nonce, `unlock_time`, commit SHA) to the `upgrade-record` artifact. Keep this artifact with the release notes — it is the audit record for the proposal.
3. **Verify (manual).** Dispatch with `action=verify`. The job compares `pending_upgrade` on-chain against the hash in `upgrade-record.json` and fails on any mismatch.
4. **Execute (manual).** Dispatch with `action=execute`. The job reads `unlock_time` from `upgrade-record.json` and exits with an error if the current ledger timestamp is earlier than `unlock_time` (the contract would also reject it with E026). On success it runs `execute_upgrade` and `migrate`, then appends the executed hash to the audit log.
5. **Audit log.** Every propose and execute run appends a line to `docs/upgrade-audit-log.md` (contract, network, wasm hash, commit SHA, nonce, `unlock_time`, execution time, actor). Commit that file in the same PR as the release notes so the history of upgrade hashes is reviewable in git.

If the workflow is unavailable, use the manual steps below; record the same fields in `docs/upgrade-audit-log.md` by hand.

## Reproducible build prerequisite

Before proposing/uploading a release WASM, confirm the artifact is reproducible from a clean checkout. Use [reproducible-builds.md](reproducible-builds.md) for pinned toolchain/CLI versions, build flags, checksums, and verification.

## Normal upgrade

| # | Step | Duration |
|---|---|---|
| 1 | Build and upload new WASM | ~5 min (1–2 ledgers to upload) |
| 2 | `propose_upgrade` | 1 ledger |
| 3 | Wait for the timelock | 48 h (≈34 560 ledgers) |
| 4 | Pre-upgrade state snapshot (read-only) | ~1 min |
| 5 | `execute_upgrade` | 1 ledger |
| 6 | `migrate` + verify `version` | 1–2 ledgers |
| 7 | Post-upgrade snapshot + hash comparison | ~1 min |
| 8 | Smoke tests | ~15 min |

1. **Build and upload.** Bump `CONTRACT_VERSION` first.
   ```bash
   cargo test && stellar contract build
   HASH=$(stellar contract upload --wasm $WASM --source $ADMIN --network $NET)
   echo "uploaded $CONTRACT wasm: $HASH"
   ```
   Record `HASH` and the git commit in the release notes and in `docs/upgrade-audit-log.md`.
2. **Propose.** Record the nonce you use and the `unlock_time` from the `upgrade_proposed` event.
   ```bash
   export PROPOSE_NONCE=$(nonce)
   stellar contract invoke --id $ID --source $ADMIN --network $NET -- \
     propose_upgrade --new_wasm_hash $HASH --nonce $PROPOSE_NONCE
   ```
   Announce the upgrade, the hash, and the unlock time to integrators.
3. **Wait** until ledger timestamp ≥ `unlock_time`. Calling `execute_upgrade` earlier fails with E026.
   You can confirm the queued hash and unlock time at any point with:
   ```bash
   stellar contract invoke --id $ID --network $NET -- get_pending_upgrade
   ```
   The query returns `Some((wasm_hash, unlock_time))` while a proposal is pending, or `None` if none exists.
4. **Pre-upgrade state snapshot (read-only).** Immediately before executing, capture a hash of all stream state so a post-upgrade mismatch can be detected. The snapshot is read-only (simulated `get_stream` / `stream_count` reads) and has **no on-chain cost** — no transaction is submitted and no fees are consumed.
   ```bash
   scripts/export-streams.sh --contract-id $ID --network $NET > pre-upgrade-streams.json
   export PRE_UPGRADE_HASH=$(sha256sum pre-upgrade-streams.json | awk '{print $1}')
   echo "pre-upgrade state hash: $PRE_UPGRADE_HASH"
   ```
   Record `PRE_UPGRADE_HASH` in the release notes alongside `HASH` and the git commit. Keep `pre-upgrade-streams.json` for the duration of the upgrade window.
5. **Execute.**
   ```bash
   stellar contract invoke --id $ID --source $ADMIN --network $NET -- execute_upgrade --nonce $(nonce)
   ```
   Confirm the `upgrade_executed` event carries the expected hash.
6. **Migrate and verify.**
   ```bash
   stellar contract invoke --id $ID --source $ADMIN --network $NET -- migrate --admin <ADMIN_ADDRESS>
   ```
   Then run the verify-deploy step below.
7. **Post-upgrade snapshot and comparison.** Re-run the same read-only snapshot and compare its hash with `PRE_UPGRADE_HASH`. A mismatch means state changed or was lost during the upgrade — stop, do not unpause, and follow the rollback procedure.
   ```bash
   scripts/export-streams.sh --contract-id $ID --network $NET > post-upgrade-streams.json
   export POST_UPGRADE_HASH=$(sha256sum post-upgrade-streams.json | awk '{print $1}')
   echo "post-upgrade state hash: $POST_UPGRADE_HASH"
   [ "$PRE_UPGRADE_HASH" = "$POST_UPGRADE_HASH" ] && echo "state hash MATCH" || echo "state hash MISMATCH"
   # On mismatch, show what differs:
   diff pre-upgrade-streams.json post-upgrade-streams.json
   ```
   A match is expected when `migrate` is a no-op for the existing data; if the new version intentionally migrates storage, diff the two files and confirm every difference is an expected migration change before continuing.
8. **Smoke tests** (testnet first, then mainnet): `get_stream` on an existing stream, `claimable`, `stream_count`, `is_paused`. Then on testnet run a full create → withdraw → cancel cycle.

## Verify deploy

Run after `migrate` and again after any rollback. All three checks must pass before unpausing or announcing completion. The post-upgrade snapshot comparison in step 7 of the normal upgrade flow is a fourth check: `POST_UPGRADE_HASH` must equal `PRE_UPGRADE_HASH` (or every diff must be an expected migration change).

```bash
# 1. Version must equal the new CONTRACT_VERSION in the release notes.
stellar contract invoke --id $ID --network $NET -- version

# 2. No upgrade may remain pending (empty/None after execute).
stellar contract invoke --id $ID --network $NET -- pending_upgrade

# 3. Admin nonce advanced by the number of admin calls made.
nonce
```

Smoke tests (stream contract):

```bash
stellar contract invoke --id $ID --network $NET -- stream_count
stellar contract invoke --id $ID --network $NET -- is_paused
stellar contract invoke --id $ID --network $NET -- get_stream --stream_id <EXISTING_STREAM_ID>
stellar contract invoke --id $ID --network $NET -- claimable --stream_id <EXISTING_STREAM_ID>
```

Smoke tests (token contract): `name`, `symbol`, `decimals`, `total_supply`, and a `balance` read for a known holder. On testnet, run a full create → withdraw → cancel cycle (stream) and a transfer round-trip (token) before promoting to mainnet.

## Rollback

> Full rollback procedure, decision tree, and incident comms: see [rollback-runbook.md](rollback-runbook.md) (**OPS-51**). This section is the short form for the upgrade flow only.

- **Before execution:** cancel. This clears `PendingUpgrade` and emits `upgrade_cancelled`.
  ```bash
  stellar contract invoke --id $ID --source $ADMIN --network $NET -- cancel_upgrade --nonce $(nonce)
  ```
  Confirm with `pending_upgrade` (must be empty) and re-check `nonce`.
- **After execution:** there is no instant revert. Propose the **previous WASM hash** (it is still uploaded on-chain) and follow the normal flow, including the 48 h timelock. Pause the contract while you wait if the new version is harmful. Storage is preserved across upgrades. If the new version wrote incompatible storage, the rollback WASM must be able to read it.
  ```bash
  export ROLLBACK_HASH=<PREVIOUS_WASM_HASH>
  stellar contract invoke --id $ID --source $ADMIN --network $NET -- \
    propose_upgrade --new_wasm_hash $ROLLBACK_HASH --nonce $(nonce)
  # after the timelock:
  stellar contract invoke --id $ID --source $ADMIN --network $NET -- execute_upgrade --nonce $(nonce)
  stellar contract invoke --id $ID --source $ADMIN --network $NET -- migrate --admin <ADMIN_ADDRESS>
  ```
  Then re-run the verify-deploy step and the post-upgrade snapshot comparison (step 7) against the snapshot taken before the original upgrade.

## Emergency upgrade

The timelock cannot be bypassed. To limit damage:

1. **Pause first:** `pause_contract --nonce $(nonce)`. This blocks state-changing entry points within 1 ledger.
2. Upload the fixed WASM and `propose_upgrade` right away.
3. Communicate the incident and the unlock time.
4. After 48 h: pre-upgrade snapshot → `execute_upgrade` → `migrate` → verify `version` → post-upgrade snapshot comparison → smoke tests.
5. `unpause_contract --nonce $(nonce)` once verified.

See also: [operations-runbook.md](operations-runbook.md), [security/key-rotation.md](security/key-rotation.md), [upgrade-audit-log.md](upgrade-audit-log.md), OPS-51 (rollback runbook).
