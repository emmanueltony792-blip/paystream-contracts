# Rollback Runbook: Failed Contract Upgrade

Use this runbook when a stream/token contract upgrade (see [upgrade-runbook.md](upgrade-runbook.md)) causes incorrect behavior after `execute_upgrade`.

## When to roll back

Trigger rollback if any post-upgrade check fails or a production incident is confirmed:

- `version` does not match the intended release version.
- `pending_upgrade` is non-empty after execute/migration.
- Smoke tests fail (`get_stream`, `claimable`, `stream_count`, `is_paused`, or token reads/transfers as applicable).
- Indexer/clients show abnormal state transitions, stuck withdrawals, or unexpected errors after upgrade.
- Security issue confirmed in new WASM.

## Detection (post-upgrade checks)

Run immediately after `execute_upgrade` + `migrate` (and before announcing completion):

```bash
export NET=testnet CONTRACT=stream
export ID=<CONTRACT_ID> ADMIN=<admin-identity>

stellar contract invoke --id $ID --network $NET -- version
stellar contract invoke --id $ID --network $NET -- pending_upgrade
stellar contract invoke --id $ID --source $ADMIN --network $NET -- admin_nonce
stellar contract invoke --id $ID --network $NET -- is_paused
stellar contract invoke --id $ID --network $NET -- stream_count
stellar contract invoke --id $ID --network $NET -- get_stream --stream_id <KNOWN_STREAM_ID>
stellar contract invoke --id $ID --network $NET -- claimable --stream_id <KNOWN_STREAM_ID>
```

Rollback decision:

- **Before execute** (bad proposal / wrong hash / new vuln found): cancel proposal.
- **After execute** (bad WASM live): pause if harmful, then redeploy previous known-good WASM via timelocked upgrade.

## Communication templates

### Internal incident start (Slack/ops channel)

```text
[INCIDENT][PayStream][SEV-?] Upgrade rollback evaluation started
Contract: <stream|token> <contract_id> (<testnet|mainnet>)
Release: <tag/commit>  New WASM: <hash>
Symptoms: <what failed>
Impact: <who/what affected>
Actions: <paused? yes/no> <rollback proposed? yes/no>
Next update: <timestamp UTC>
Owner: <name>
```

### User/status update

```text
PayStream upgrade issue detected on <network>.
We have <paused the contract / started rollback / completed rollback>.
Funds remain on-chain; <withdrawals/creates> may be temporarily unavailable while mitigation is applied.
Next update: <timestamp UTC>.
```

### Resolution

```text
[RESOLVED][PayStream] Rollback completed
Contract: <contract_id> (<network>)
Restored WASM: <previous_hash>  Version: <version>
Verification: version/pending_upgrade/nonce/smoke tests passed.
Postmortem: <link/issue>
```

## Remediation (rollback)

### A. Cancel before execution

```bash
stellar contract invoke --id $ID --source $ADMIN --network $NET -- cancel_upgrade --nonce $(stellar contract invoke --id $ID --source $ADMIN --network $NET -- admin_nonce)
stellar contract invoke --id $ID --network $NET -- pending_upgrade
```

Expected: no pending upgrade.

### B. Roll back after execution (timelocked)

1. **Pause** (if active harm):
   ```bash
   NONCE=$(stellar contract invoke --id $ID --source $ADMIN --network $NET -- admin_nonce)
   stellar contract invoke --id $ID --source $ADMIN --network $NET -- pause --admin <ADMIN_ADDRESS> --nonce $NONCE
   ```
2. **Propose previous known-good WASM** (must already be uploaded/known):
   ```bash
   export ROLLBACK_HASH=<PREVIOUS_WASM_HASH>
   NONCE=$(stellar contract invoke --id $ID --source $ADMIN --network $NET -- admin_nonce)
   stellar contract invoke --id $ID --source $ADMIN --network $NET -- \
     propose_upgrade --new_wasm_hash $ROLLBACK_HASH --nonce $NONCE
   ```
3. **Wait for timelock** (48h / TIMELOCK_DELAY). Communicate ETA.
4. **Execute + migrate**:
   ```bash
   NONCE=$(stellar contract invoke --id $ID --source $ADMIN --network $NET -- admin_nonce)
   stellar contract invoke --id $ID --source $ADMIN --network $NET -- execute_upgrade --nonce $NONCE
   stellar contract invoke --id $ID --source $ADMIN --network $NET -- migrate --admin <ADMIN_ADDRESS>
   ```
5. **Verify** (must pass before unpause/announce):
   - `version` == previous release version
   - `pending_upgrade` empty
   - admin nonce advanced as expected
   - smoke tests pass (and testnet create/withdraw/cancel cycle before mainnet closeout)
6. **Unpause** when safe:
   ```bash
   NONCE=$(stellar contract invoke --id $ID --source $ADMIN --network $NET -- admin_nonce)
   stellar contract invoke --id $ID --source $ADMIN --network $NET -- unpause --admin <ADMIN_ADDRESS> --nonce $NONCE
   ```

## Sandbox rehearsal checklist

Test on local/sandbox before relying on this runbook:

- [ ] Deploy v1, create state (stream/token activity).
- [ ] Upload/propose/execute v2, confirm version changed.
- [ ] Simulate failure and run detection checks.
- [ ] Pause, propose previous v1 hash, wait/advance time past timelock, execute+migrate.
- [ ] Verify state preserved and smoke tests pass.
- [ ] Record timings, tx hashes, and any command deltas.
