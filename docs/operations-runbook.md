# Operations Runbook — Contract Admin

Step-by-step procedures for day-to-day administration of the PayStream stream contract. Function details are in the [API reference](api-reference.md).

## Environment

Set these once per shell session:

```bash
export NETWORK=testnet                   # or mainnet
export STREAM_ID=<STREAM_CONTRACT_ID>    # deployed stream contract ID
export ADMIN=<ADMIN_IDENTITY>            # stellar keys identity for the current admin
export ADMIN_ADDRESS=$(stellar keys address "$ADMIN")
```

> Every admin call consumes the current admin nonce. **Always read the nonce immediately before each admin call** and never reuse a value — a stale nonce fails with E009.

## 0. Deployment environments (testnet vs mainnet)

PayStream uses GitHub Environments to scope deployment secrets and approvals:

| Environment | Secrets/vars scope | Approval gate | Used by |
|---|---|---|---|
| `testnet` | `TESTNET_ADMIN_SECRET`, optional `TESTNET_DRY_RUN` repo variable | No required reviewer by default (can be enabled) | `release.yml` job `deploy-testnet` |
| `mainnet` | `MAINNET_ADMIN_SECRET` (and any mainnet RPC/passphrase vars if configured as environment vars) | **Required reviewer approval before deploy** | `release.yml` job `deploy-mainnet` |

Configure in GitHub: **Settings -> Environments -> New environment** for `testnet` and `mainnet`. Move deploy secrets into the matching environment (not repository-wide) so a testnet run cannot read mainnet credentials and vice versa. For `mainnet`, enable **Required reviewers** (and optionally a wait timer / deployment branch rule) so the manual deploy pauses for approval.

## 0.1 Testnet deploy (release tag)

Testnet deploy runs from `release.yml` on version tags after the release build. It uses the `testnet` environment. When `TESTNET_ADMIN_SECRET` is set and `TESTNET_DRY_RUN` is not `true`, the workflow deploys, verifies the deployed WASM hash, and opens a PR updating `docs/testnet.md` (it does not push directly to `main`).

After the PR is opened, run/confirm the `verify-deploy` check for the new contract IDs before merging the docs PR.

## 0.2 Mainnet deployment

Mainnet deploys are **never automatic**. The release workflow only runs a dry-run check against the mainnet RPC on tag push; the real deploy is a separate manual `workflow_dispatch` gated by the `mainnet` environment.

### 0.2.1 Automatic dry-run (on tag push)

The `mainnet-dry-run` job runs after `release` and executes `stellar contract deploy --dry-run` against the mainnet RPC. It fails the workflow if the dry-run returns a non-zero exit code, catching misconfigured environment variables before any real deploy.

### 0.2.2 Manual mainnet deploy

Trigger the manual deploy from the Actions tab (Release workflow, `workflow_dispatch`) with `deploy_mainnet=true` (or via `gh`):

```bash
gh workflow run release.yml --ref <TAG> -f deploy_mainnet=true
```

Before dispatching/approving, confirm:

- [ ] The `mainnet-dry-run` job passed on the target tag
- [ ] `MAINNET_ADMIN_SECRET` is set in the `mainnet` GitHub Environment (not repo-wide)
- [ ] The WASM hash matches the audited build and the pinned value in `deploy/expected-hashes.txt` (see [WASM hash pinning](#wasm-hash-pinning))
- [ ] A maintainer approves the `mainnet` environment deployment gate

Then deploy and verify:

```bash
export NETWORK=mainnet
export STREAM_ID=<STREAM_CONTRACT_ID>

stellar contract invoke --id "$STREAM_ID" --source "$ADMIN" --network "$NETWORK" -- version
```

## Keeper bot operations

Keeper bots drive the three permissionless/administrative lifecycle calls
`settle_stream`, `expire_streams`, and `archive_stream`. See the
[keeper-bot runbook](keeper-bot-runbook.md) for scheduling, eligibility
queries (SC-53, SC-101), and failure handling.

## 0.3 WASM hash pinning

Testnet (and any scripted) deploys must never ship an unverified build artefact. `scripts/deploy-testnet.sh` computes the SHA256 of each built WASM before deploying and compares it against the pinned hashes in `deploy/expected-hashes.txt`. If any hash is missing or does not match, the script aborts with a clear error and nothing is deployed.

### 0.3.1 Compute the hashes

Build the contracts, then hash the release artefacts:

```bash
cargo build --release --target wasm32v1-none

sha256sum \
  target/wasm32v1-none/release/paystream_stream.wasm \
  target/wasm32v1-none/release/paystream_factory.wasm
```

### 0.3.2 Update `deploy/expected-hashes.txt`

`deploy/expected-hashes.txt` is the source of truth for the hashes the deploy script will accept. It is updated **as part of every release**, before the tag is pushed:

1. Build from a clean checkout of the release commit.
2. Run the `sha256sum` command above.
3. Replace the corresponding lines in `deploy/expected-hashes.txt` (one `<sha256>  <wasm-file>` entry per contract).
4. Commit the updated file and include it in the release PR.
5. Re-run `scripts/deploy-testnet.sh` in dry-run mode to confirm the check passes.

> Never edit `deploy/expected-hashes.txt` to match an artefact you did not build yourself. If the hash does not match, treat it as a potential supply-chain incident and investigate the build environment.

### 0.3.3 How the deploy script verifies

`scripts/deploy-testnet.sh` performs the following before any `stellar contract deploy` / `upload` call:

1. Locates the built WASM artefacts in `target/wasm32v1-none/release/`.
2. Computes the SHA256 of each artefact.
3. Looks up the expected hash in `deploy/expected-hashes.txt`.
4. Aborts with a non-zero exit code and an error naming the mismatched file if the hash is missing or differs.

If you need to deploy a new build, update `deploy/expected-hashes.txt` first (section 0.3.2) — do not bypass the check.

## 1. Check admin nonce

```bash
stellar contract invoke --id "$STREAM_ID" --source "$ADMIN" --network "$NETWORK" \
  -- admin_nonce
```

Store it for the next call:

```bash
export NONCE=$(stellar contract invoke --id "$STREAM_ID" --source "$ADMIN" --network "$NETWORK" -- admin_nonce)
```

## 2. Pause / unpause the contract

Pausing blocks state-changing user operations (`create_stream`, `withdraw`, …) with E013. Read-only queries still work.

```bash
# Check current state
stellar contract invoke --id "$STREAM_ID" --source "$ADMIN" --network "$NETWORK" -- is_paused

# Pause
stellar contract invoke --id "$STREAM_ID" --source "$ADMIN" --network "$NETWORK" \
  -- pause_contract --nonce "$NONCE"

# Unpause (re-read the nonce first — it was incremented by pause_contract)
export NONCE=$(stellar contract invoke --id "$STREAM_ID" --source "$ADMIN" --network "$NETWORK" -- admin_nonce)
stellar contract invoke --id "$STREAM_ID" --source "$ADMIN" --network "$NETWORK" \
  -- unpause_contract --nonce "$NONCE"
```

## 3. Set minimum deposit

```bash
export MIN_DEPOSIT=<AMOUNT>   # in token base units
stellar contract invoke --id "$STREAM_ID" --source "$ADMIN" --network "$NETWORK" \
  -- set_min_deposit --admin "$ADMIN_ADDRESS" --nonce "$NONCE" --amount "$MIN_DEPOSIT"
```

Applies only to streams created afterwards; existing streams are unaffected.

## 3. Expire stale streams

Use admin batch expiry when streams have crossed `stop_time + GRACE_PERIOD` and the employee has already exhausted any remaining claimable balance. The admin nonce is consumed even if no streams are eligible.

### 3.1 Keeper pre-check with `is_stream_expirable`

Before building a batch, query `is_stream_expirable` for each candidate. It is read-only (no nonce, no auth) and returns a tuple of `(eligible: bool, seconds_until_eligible: u64)`. When `eligible` is `true`, `seconds_until_eligible` is `0`; otherwise it is the number of seconds remaining until the stream crosses `stop_time + GRACE_PERIOD`. This lets keepers skip streams that would be silently ignored and avoid wasted admin calls.

```bash
# Read-only: no nonce required
stellar contract invoke --id "$STREAM_ID" --source "$ADMIN" --network "$NETWORK" \
  -- is_stream_expirable --stream_id 1
# => [true, 0]        stream is eligible now
# => [false, 3600]    eligible in 3600 seconds
```

Keeper loop:

1. For each tracked stream, call `is_stream_expirable`.
2. Collect IDs where `eligible == true` into a batch.
3. If the batch is empty, do nothing — no nonce is consumed.
4. Otherwise re-read the nonce and run `expire_streams` (below).
5. For ineligible streams, schedule the next check at `now + seconds_until_eligible`.

### 3.2 Batch expiry

```bash
# Re-read the nonce before the admin batch
export NONCE=$(stellar contract invoke --id "$STREAM_ID" --source "$ADMIN" --network "$NETWORK" -- admin_nonce)

stellar contract invoke --id "$STREAM_ID" --source "$ADMIN" --network "$NETWORK" \
  -- expire_streams --admin "$ADMIN_ADDRESS" --nonce "$NONCE" --stream_ids '[1,2,3]'
```

Eligible streams are transitioned to `Exhausted`; ineligible IDs are silently skipped. This keeps off-chain indexes accurate without reverting the whole batch.

## 3b. Keeper: find and settle streams nearing expiry

Keepers use the read-only `streams_expiring_before(timestamp)` query to discover streams whose `stop_time` is at or before the given timestamp. It reads from the `StreamsByTimestamp` index, does not mutate state, and returns a **bounded** result set — if more streams are eligible than the cap, only the first batch is returned, so re-run the query after processing to pick up the rest.

```bash
# Unix timestamp (seconds) — e.g. now + 1 hour to catch streams expiring soon
export CUTOFF=$(($(date +%s) + 3600))

stellar contract invoke --id "$STREAM_ID" --source "$KEEPER" --network "$NETWORK" \
  -- streams_expiring_before --timestamp "$CUTOFF"
```

Feed the returned IDs into the appropriate call:

```bash
# Settle a single stream (permissionless once stop_time has passed)
stellar contract invoke --id "$STREAM_ID" --source "$KEEPER" --network "$NETWORK" \
  -- settle_stream --stream_id <STREAM_ID>

# Or batch-expire streams past stop_time + GRACE_PERIOD (admin only — see section 3)
stellar contract invoke --id "$STREAM_ID" --source "$ADMIN" --network "$NETWORK" \
  -- expire_streams --admin "$ADMIN_ADDRESS" --nonce "$NONCE" --stream_ids '[<IDS>]'
```

## 3c. Keeper: index consistency check (`check_index_consistency`)

After bugs that mutate the `EmployerStreams` / `EmployeeStreams` indexes without updating `StreamCount` (or vice versa), the indexes can drift from the stream count. The read-only `check_index_consistency` query compares the length of each index against `stream_count` and reports any drift. It takes no nonce and requires no auth, so keepers can run it on a schedule.

```bash
stellar contract invoke --id "$STREAM_ID" --source "$KEEPER" --network "$NETWORK" \
  -- check_index_consistency
```

The result is a tuple of `(consistent: bool, stream_count: u32, employer_index_len: u32, employee_index_len: u32)`:

- `consistent == true` — both index lengths equal `stream_count`; nothing to do.
- `consistent == false` — at least one index length differs from `stream_count`. Compare the reported lengths to determine which index drifted:
  - `employer_index_len != stream_count` — the employer index is out of sync.
  - `employee_index_len != stream_count` — the employee index is out of sync.

### 3c.1 Scheduling as a periodic keeper check

Run the query on a fixed interval (e.g. every 5 minutes) alongside the other keeper loops, and alert when `consistent` is `false`:

```bash
# Example cron entry (every 5 minutes)
*/5 * * * * /path/to/keeper/check_index_consistency.sh >> /var/log/keeper-consistency.log 2>&1
```

A minimal check script that exits non-zero on drift (so cron/monitoring can alert):

```bash
#!/usr/bin/env bash
set -euo pipefail
result=$(stellar contract invoke --id "$STREAM_ID" --source "$KEEPER" --network "$NETWORK" \
  -- check_index_consistency)
echo "$(date -u +%FT%TZ) $result"
# result is printed as e.g. [true, 42, 42, 42]; fail if the first element is not true
case "$result" in
  \[true,*) exit 0 ;;
  *) echo "INDEX DRIFT DETECTED: $result" >&2; exit 1 ;;
esac
```

### 3c.2 Responding to drift

Drift is a state-consistency incident, not something a keeper can repair by calling a mutating function. When the check reports `consistent == false`:

1. Record the reported `stream_count`, `employer_index_len`, and `employee_index_len` from the log.
2. Pause the contract (section 2) to stop further state changes while investigating.
3. Escalate to the contract admin with the drift report; recovery requires an upgrade or migration (section 5).

## 4. Admin transfer
=======

Two-step handover. The nonce passed to `propose_admin` must also be passed to `accept_admin`.

```bash
export NEW_ADMIN=<NEW_ADMIN_IDENTITY>
export NEW_ADMIN_ADDRESS=$(stellar keys address "$NEW_ADMIN")

# Step 1 — current admin proposes (note the nonce used)
stellar contract invoke --id "$STREAM_ID" --source "$ADMIN" --network "$NETWORK" \
  -- propose_admin --new_admin "$NEW_ADMIN_ADDRESS" --nonce "$NONCE"

# Verify the proposal
stellar contract invoke --id "$STREAM_ID" --source "$ADMIN" --network "$NETWORK" -- get_pending_admin

# Step 2 — new admin accepts with the SAME nonce used in step 1
stellar contract invoke --id "$STREAM_ID" --source "$NEW_ADMIN" --network "$NETWORK" \
  -- accept_admin --new_admin "$NEW_ADMIN_ADDRESS" --nonce "$NONCE"
```

After acceptance, update `ADMIN` / `ADMIN_ADDRESS` to the new identity.

## 5. Contract upgrade

Upgrades use a 48-hour timelock (`TIMELOCK_DELAY = 172800` seconds). See the [upgrade guide](upgrade-guide.md) for building and verifying the WASM.

### 5.1 Upgrade CI workflow (propose / verify / execute)

The `upgrade-contract.yml` workflow automates the build-and-hash step and gates the on-chain calls behind manual `workflow_dispatch` inputs. It never executes an upgrade automatically.

1. **Build & hash** (automatic on dispatch): builds the release WASM (`cargo build --release --target wasm32v1-none`), computes its SHA-256, and uploads the WASM plus `wasm-hash.txt` as workflow artifacts.
2. **Propose** (`action=propose`): uploads the WASM and calls `propose_upgrade`, recording the WASM hash, contract ID, network, and timestamp in the upgrade audit log artifact.
3. **Verify** (`action=verify`): reads the pending upgrade on-chain and checks the recorded hash matches the audited build.
4. **Execute** (`action=execute`): refuses to run until the 48-hour timelock has elapsed since the recorded proposal timestamp, then re-reads the nonce and calls `execute_upgrade`.

```bash
# Propose (starts the timelock and records the hash)
gh workflow run upgrade-contract.yml \
  -f action=propose -f network="$NETWORK" -f contract_id="$STREAM_ID"

# Verify the pending upgrade matches the audited hash
gh workflow run upgrade-contract.yml \
  -f action=verify -f network="$NETWORK" -f contract_id="$STREAM_ID"

# Execute once the timelock has elapsed
gh workflow run upgrade-contract.yml \
  -f action=execute -f network="$NETWORK" -f contract_id="$STREAM_ID"
```

Each run appends an entry to the `upgrade-audit-log` artifact (JSON lines: `timestamp`, `network`, `contract_id`, `wasm_hash`, `action`, `actor`). Download it for the audit trail:

```bash
gh run download <RUN_ID> -n upgrade-audit-log
```

### 5.2 Manual upgrade procedure

Use this if the workflow is unavailable:

```bash
# Upload the new WASM and capture its hash
export WASM_HASH=$(stellar contract upload --source "$ADMIN" --network "$NETWORK" \
  --wasm target/wasm32v1-none/release/paystream_stream.wasm)

# Step 1 — propose (starts the timelock)
stellar contract invoke --id "$STREAM_ID" --source "$ADMIN" --network "$NETWORK" \
  -- propose_upgrade --new_wasm_hash "$WASM_HASH" --nonce "$NONCE"

# Step 2 — after 48 hours, re-read the nonce and execute
export NONCE=$(stellar contract invoke --id "$STREAM_ID" --source "$ADMIN" --network "$NETWORK" -- admin_nonce)
stellar contract invoke --id "$STREAM_ID" --source "$ADMIN" --network "$NETWORK" \
  -- execute_upgrade --nonce "$NONCE"

# Abort a pending upgrade instead
stellar contract invoke --id "$STREAM_ID" --source "$ADMIN" --network "$NETWORK" \
  -- cancel_upgrade --nonce "$NONCE"

# Confirm
stellar contract invoke --id "$STREAM_ID" --source "$ADMIN" --network "$NETWORK" -- version
```

Record the hash used in the audit log (append a JSON line to `upgrade-audit-log.jsonl`) so manual and CI upgrades share one trail.

## 5b. Release SBOM (CycloneDX)

Every release produces a CycloneDX SBOM generated from `Cargo.lock`, so consumers can audit the dependency tree of the shipped WASM.

### 5b.1 Where to find it

- **Release assets**: the GitHub release for the tag includes `sbom.cdx.json` (CycloneDX JSON) alongside the WASM and its hash.
- **Workflow artifacts**: the `release` workflow uploads the same file as the `sbom` artifact, downloadable with:

  ```bash
  gh run download <RUN_ID> -n sbom
  ```

### 5b.2 Verifying and consuming the SBOM

```bash
# Confirm it is valid CycloneDX JSON and list components
jq '.bomFormat, .specVersion, (.components | length)' sbom.cdx.json

# List every dependency with its version
jq -r '.components[] | "\(.name)@\(.version)"' sbom.cdx.json

# Check whether a specific crate/version is present (e.g. after a CVE advisory)
jq -e '.components[] | select(.name == "some-crate" and .version == "1.2.3")' sbom.cdx.json
```

Feed `sbom.cdx.json` into any CycloneDX-compatible scanner (for example `grype sbom:sbom.cdx.json` or `trivy sbom sbom.cdx.json`) to check for known vulnerabilities.

### 5b.3 Regenerating locally

Either tool produces an equivalent SBOM from `Cargo.lock`:

```bash
# Option A — cargo-cyclonedx
cargo install cargo-cyclonedx --locked
cargo cyclonedx --format json --all
# writes <crate>.cdx.json next to each Cargo.toml

# Option B — syft
syft dir:. -o cyclonedx-json=sbom.cdx.json
```

Compare the local output against the released `sbom.cdx.json` to confirm the release was built from the expected dependency set.

## 6. Indexer event ingestion (idempotency & replay protection)

The indexer must never double-count events when a ledger is reprocessed or the process restarts. Ingestion is idempotent and resumable.

### 6.1 Persistence schema

```sql
-- One row per on-chain event. The unique key makes ingestion idempotent.
CREATE TABLE events (
    id               BIGSERIAL PRIMARY KEY,
    contract_id      TEXT    NOT NULL,
    ledger_sequence  BIGINT  NOT NULL,
    event_index      INTEGER NOT NULL,   -- position within the ledger
    payload          JSONB   NOT NULL,
    ingested_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (contract_id, ledger_sequence, event_index)
);

-- Monotonic high-water-mark, one row per contract.
CREATE TABLE ingestion_state (
    contract_id           TEXT   PRIMARY KEY,
    last_processed_ledger BIGINT NOT NULL
);
```

Writes use `INSERT ... ON CONFLICT DO NOTHING`, so replaying a ledger is a no-op for events already stored:

```sql
INSERT INTO events (contract_id, ledger_sequence, event_index, payload)
VALUES ($1, $2, $3, $4)
ON CONFLICT (contract_id, ledger_sequence, event_index) DO NOTHING;
```

### 6.2 High-water-mark semantics

- `ingestion_state.last_processed_ledger` is the highest ledger that has been **fully** ingested for the contract.
- It is advanced **monotonically only** — the update never moves it backwards:

  ```sql
  INSERT INTO ingestion_state (contract_id, last_processed_ledger)
  VALUES ($1, $2)
  ON CONFLICT (contract_id) DO UPDATE
    SET last_processed_ledger = GREATEST(ingestion_state.last_processed_ledger, EXCLUDED.last_processed_ledger);
  ```

- The event insert and the high-water-mark update for a ledger run in the **same transaction**, so the mark never claims a ledger whose events were not persisted.

### 6.3 Dedupe buffer (out-of-order delivery)

Before any DB write, events pass through an in-memory buffer keyed by `contract_id:ledger_sequence:event_index` (bounded LRU set). This absorbs duplicate and out-of-order delivery within a batch window. The DB unique constraint remains the source of truth; the buffer is only a fast pre-filter and may be safely dropped on restart.

### 6.4 Restart / resume behavior

On startup the indexer reads the persisted high-water-mark:

- If a row exists for the contract, ingestion resumes at `last_processed_ledger + 1`.
- If no row exists (first run), ingestion starts at the configured start ledger.

Because reprocessing is idempotent, resuming from `last_processed_ledger` (rather than `+ 1`) is also safe; the overlap is deduplicated by the unique constraint.

```bash
# Inspect progress
psql "$DATABASE_URL" -c "SELECT * FROM ingestion_state;"

# Verify no duplicates exist for a ledger
psql "$DATABASE_URL" -c \
  "SELECT ledger_sequence, event_index, count(*) FROM events
   GROUP BY 1,2 HAVING count(*) > 1;"
```

### 6.5 Ingestion tests

The indexer test suite covers:

- **Reprocess same ledger** — ingesting a ledger twice inserts each event once.
- **Restart mid-stream** — a fresh process resumes from the persisted high-water-mark with no loss.
- **Out-of-order delivery** — events delivered out of order are stored once and the high-water-mark advances monotonically.

## 7. Testnet uptime monitoring

A scheduled synthetic check probes the deployed testnet contract every 15 minutes and alerts the ops monitoring channel on RPC or contract errors.

- **Workflow:** `.github/workflows/testnet-uptime.yml` (cron `*/15 * * * *`, plus manual `workflow_dispatch`).
- **Probe script:** `scripts/testnet-uptime-check.sh` — calls the read-only `version` entrypoint with a bounded timeout and fails on a non-zero exit, a timeout, or non-numeric output.
- **Alerting:** failures POST a JSON payload to `ALERT_WEBHOOK_URL` (Slack/Discord-compatible) and are always echoed to stderr. The workflow run itself also fails, so GitHub's Actions failure notification fires.

Required configuration:

| Name | Kind | Purpose |
|---|---|---|
| `TESTNET_STREAM_ID` | repo variable | Deployed testnet stream contract ID |
| `OPS_ALERT_WEBHOOK_URL` | repo secret | Monitoring channel webhook URL |
| `OPS_ALERT_CHANNEL` | repo variable (optional) | Channel label in the alert payload (default `ops`) |

Run the probe manually:

```bash
export STREAM_ID=<TESTNET_STREAM_CONTRACT_ID>
export ALERT_WEBHOOK_URL=<MONITORING_WEBHOOK_URL>   # optional
./scripts/testnet-uptime-check.sh
```

Exit codes: `0` healthy, `1` RPC/contract error (alert emitted), `2` missing `STREAM_ID`.

## 7. Branch protection audit and remediation

The `branch-protection-audit` CI job runs `scripts/audit-branch-protection.sh` on every pull request and push to `main`. It is a **read-only** check: it never mutates repository settings. It fails the workflow when `main` protection drifts from the policy (missing required status checks, missing review requirements, or protection disabled).

### 7.1 Run the audit locally

```bash
# Requires an authenticated gh CLI with repo read access
export REPO=owner/repo
export BRANCH=main

bash scripts/audit-branch-protection.sh
```

The script prints a drift report and exits non-zero if any policy rule is violated.

### 7.2 Interpreting the drift report

Each line of the report is one policy assertion:

| Output | Meaning | Action |
|---|---|---|
| `OK required check: <name>` | The check is required on `main` | None |
| `DRIFT missing required check: <name>` | The check is not in the required list | Add it (see 7.3) |
| `DRIFT branch not protected` | No protection rule exists for `main` | Apply the full policy (see 7.3) |
| `DRIFT required reviews < n` | Fewer approving reviews required than policy | Raise the review count |
| `DRIFT force pushes allowed` | Force pushes are permitted on `main` | Disable force pushes |
| `DRIFT deletions allowed` | Branch deletion is permitted | Disable deletions |

A non-zero exit code always means at least one `DRIFT` line was reported.

### 7.3 Remediation

Re-apply the canonical policy with the setup script (idempotent — safe to re-run):

```bash
bash scripts/setup-branch-protection.sh
```

If only the `main` branch needs to be re-protected (for example after the branch was recreated), use:

```bash
bash scripts/protect-main.sh
```

After remediation, re-run the audit locally to confirm the report is clean, then re-run the `branch-protection-audit` job (or push an empty commit / re-trigger the workflow) so the check goes green. Do **not** hand-edit protection rules in the GitHub UI — the scripts are the source of truth and the audit compares against them.

## 8. Container image scanning (Trivy)

The `trivy-image-scan` workflow builds the Docker **runtime stage** image and scans it with [Trivy](https://github.com/aquasecurity/trivy). It runs on every pull request, on push to `main`, and on a weekly schedule (Mondays 03:00 UTC) to catch newly disclosed CVEs in unchanged images.

### 8.1 What the scan enforces

- The scan targets the final runtime stage only (not the builder stage).
- The job **fails** on any `CRITICAL` or `HIGH` vulnerability with a fix available.
- Results are uploaded as SARIF to the repository's **Security → Code scanning** tab.

### 8.2 Reviewing findings

1. Open **Security → Code scanning alerts** and filter by tool `Trivy`.
2. Each alert lists the package, installed version, fixed version, and CVE ID.
3. Prefer fixing: bump the base image tag or the affected dependency and let the workflow re-run.

### 8.3 Waiving a finding

Waive only when no fix exists or the vulnerable path is not reachable at runtime. Add an entry to `.trivyignore` with the CVE ID, an expiry date, and a justification comment:

```text
# CVE-2024-00000 — no upstream fix yet; not reachable (no TLS server in runtime image). Expires 2025-01-31.
CVE-2024-00000 exp:2025-01-31
```

Open a tracking issue for every waiver and remove the entry once a fixed image is available. Expired waivers are treated as failures by the scan.

## Common errors and recovery

| Error | Cause | Recovery |
|---|---|---|
| `E009: invalid admin nonce` | Stale or reused nonce (another admin call landed first) | Re-run [Check admin nonce](#1-check-admin-nonce) and retry with the fresh value |
| `E010: no pending admin set` | `accept_admin` called without a proposal | Current admin runs `propose_admin` first |
| `E011: not the pending admin` | `accept_admin` signed by a different address | Sign with the proposed `NEW_ADMIN` identity, or re-propose the correct address |
| `E024: invalid pending admin nonce` | `accept_admin` nonce differs from the one used in `propose_admin` | Use the exact nonce from step 1 of the admin transfer |
| `E012: caller is not the contract admin` | Wrong `--source` / `--admin` | Use the current admin identity; check with `get_pending_admin` whether a transfer is in progress |
| `E013: contract is paused` | User operation attempted while paused | Run `unpause_contract` once the incident is resolved |
| `E021: admin has not been initialised` | Contract not initialized | Call `initialize --admin "$ADMIN_ADDRESS"` |
| Timelock not elapsed on `execute_upgrade` | Called before 48 hours passed | Wait until the timelock expires, then retry with a fresh nonce |
| No pending upgrade on `execute_upgrade` / `cancel_upgrade` | Proposal never submitted or already executed/cancelled | Run `propose_upgrade` again if an upgrade is still needed |
| Auth / signature failure | Missing or wrong signing key | Verify with `stellar keys address "$ADMIN"` and that the account is funded |
