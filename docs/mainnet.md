# PayStream Mainnet Prototype

This document tracks the mainnet prototype effort (PROD-34 / issue #323). All
development and testing to date has been on Stellar Testnet. This prototype
deploys PayStream to Stellar Mainnet with a small real-money stream to validate
end-to-end operation with real XLM, confirm fee levels, and surface any
testnet-vs-mainnet differences in the Soroban host.

> **Status:** Prototype in progress. Contract IDs are placeholders until the
> mainnet deployment is complete.

---

## 0. Mainnet deployment runbook (OPS-28)

This runbook is the authoritative, step-by-step procedure for deploying
PayStream to Stellar Mainnet. Mainnet deployments are **never** performed by
reusing the testnet script or a local `make deploy-mainnet` invocation — they
run exclusively through the manually-triggered, approval-gated
`.github/workflows/deploy-mainnet.yml` workflow.

> **Related documents**
> - [Launch checklist](launch-checklist.md) — go/no-go sign-off items
> - [Admin multisig setup](security/admin-multisig.md) — SEC-22
> - [Networks guide](networks.md) — network switching
> - [Security policy](SECURITY.md#mainnet-readiness) — mainnet readiness

### 0.1 Roles and responsibilities

| Role | Responsibility |
|------|----------------|
| Release manager | Prepares `mainnet.env`, triggers the workflow, coordinates approvals |
| Approver A (required reviewer) | Independently verifies WASM hash + multisig, approves the deployment |
| Approver B (required reviewer) | Second independent approval (workflow requires both) |
| On-call engineer | Runs post-deploy verification, monitors, executes rollback if needed |

### 0.2 Prerequisites (must all be true before triggering)

1. **`mainnet.env` is prepared and committed to the secure environment store.**
   The file must define, at minimum:
   - `NETWORK=mainnet`
   - `SOROBAN_RPC_URL=https://soroban-mainnet.stellar.org`
   - `NETWORK_PASSPHRASE=Public Global Stellar Network ; September 2015`
   - `ADMIN_ADDRESS=<mainnet admin multisig address>`
   - `DEPLOYER_SECRET` (injected from CI secrets — never committed)
   - `TOKEN_WASM_HASH=<sha256 of audited paystream_token.wasm>`
   - `STREAM_WASM_HASH=<sha256 of audited paystream_stream.wasm>`
   The workflow refuses to start if `mainnet.env` is missing or any required
   key is empty.

2. **Admin multi-sig is configured (SEC-22).** The `ADMIN_ADDRESS` must be a
   2-of-3 (or stronger) multisig account per
   [docs/security/admin-multisig.md](security/admin-multisig.md). A
   single-signature admin is a hard blocker.

3. **Audited WASM hashes are recorded.** Build the contracts from the tagged
   release commit and record the SHA-256 of each `.wasm` artifact in
   `mainnet.env`. The workflow recomputes the hashes of the built artifacts and
   aborts on any mismatch with `TOKEN_WASM_HASH` / `STREAM_WASM_HASH`.

4. **Security findings closed.** SEC-22, SEC-30 and LOW-02 in the checklist
   below are checked off (or explicitly accepted as risk by the approvers).

5. **Deployer account funded** with sufficient real XLM for deploy +
   initialisation fees (see [section 4](#4-measured-transaction-fees)).

6. **Launch checklist signed off** in
   [docs/launch-checklist.md](launch-checklist.md).

### 0.3 Triggering the manual workflow and obtaining approval

1. Go to **Actions → Deploy Mainnet → Run workflow** on the release commit
   (or run `gh workflow run deploy-mainnet.yml --ref <release-tag>`).
2. Fill in the `workflow_dispatch` inputs:
   - `release_tag` — the git tag being deployed
   - `confirm` — type `DEPLOY-MAINNET` to confirm intent
   - `dry_run` — leave `false` for a real deployment
3. The workflow pauses at the `mainnet-approval` environment gate. GitHub
   notifies the required reviewers configured on the `mainnet` environment.
4. **Approver A** verifies:
   - the commit/tag matches the audited release,
   - `mainnet.env` values (admin address, RPC URL, passphrase, WASM hashes),
   - the admin address is the multisig account.
5. **Approver B** performs the same independent check and approves.
6. Only after **both** approvals does the deployment job start. If either
   reviewer rejects, the run is cancelled and nothing is deployed.

### 0.4 Pre-deploy verification (automated in the workflow)

Before any contract is deployed, the workflow runs a `pre-deploy` job that
fails the run unless all of the following pass:

- `mainnet.env` exists and contains every required key (non-empty).
- `NETWORK_PASSPHRASE` matches the mainnet passphrase exactly.
- `ADMIN_ADDRESS` is a valid Stellar account and is a multisig account
  (thresholds / signers checked via Horizon).
- Built `paystream_token.wasm` and `paystream_stream.wasm` SHA-256 hashes match
  `TOKEN_WASM_HASH` and `STREAM_WASM_HASH`.
- Deployer account balance covers the estimated deployment fees.

Expected log excerpt:

```
[pre-deploy] mainnet.env ................ OK
[pre-deploy] passphrase ................ OK
[pre-deploy] admin multisig ............ OK (2-of-3)
[pre-deploy] token wasm hash ........... OK (<hash>)
[pre-deploy] stream wasm hash .......... OK (<hash>)
[pre-deploy] deployer balance .......... OK
```

### 0.5 Deployment steps (automated in the workflow)

Once approved and pre-deploy checks pass, the `deploy` job:

1. Builds the contracts in release mode (`stellar contract build`).
2. Deploys `paystream_token.wasm` to mainnet and captures `TOKEN_CONTRACT_ID`.
3. Deploys `paystream_stream.wasm` to mainnet and captures `STREAM_CONTRACT_ID`.
4. Initialises both contracts with `ADMIN_ADDRESS`.
5. Writes the resulting contract IDs to the workflow summary and to the
   deployment record (see [section 5](#5-contract-ids-mainnet)).

Expected log excerpt:

```
[deploy] token contract id ............. C...
[deploy] stream contract id ............ C...
[deploy] initialize token .............. OK
[deploy] initialize stream ............. OK
```

### 0.6 Post-deploy verification (`verify-deploy`, enforced)

The workflow **always** runs the `verify-deploy` job after deployment, and the
run is marked failed if verification does not pass. A deployment is not
considered complete until `verify-deploy` is green.

`verify-deploy` checks, against mainnet:

- Both contract IDs exist on-chain and are owned by the expected network.
- `initialize` state is set and the admin matches `ADMIN_ADDRESS`.
- A read-only smoke call (e.g. `get_admin` / config getters) returns the
  expected values.
- Contract WASM hashes on-chain match the audited hashes.

Expected output:

```
[verify-deploy] token contract .......... FOUND
[verify-deploy] stream contract ......... FOUND
[verify-deploy] admin matches multisig .. OK
[verify-deploy] on-chain wasm hash ...... OK
[verify-deploy] smoke call .............. OK
[verify-deploy] RESULT: PASS
```

If `verify-deploy` reports `FAIL`, treat the deployment as failed and follow
the rollback guidance in section 0.7.

### 0.7 Rollback and abort guidance

- **Abort before deploy:** reject the approval gate, or cancel the run. No
  on-chain state is changed.
- **Failure during pre-deploy:** fix `mainnet.env` / hashes / multisig and
  re-trigger. Nothing was deployed.
- **Failure during deploy or `verify-deploy`:** do **not** publish the contract
  IDs. Record the failed run, notify the approvers and on-call engineer, and:
  - If a contract was deployed but not initialised, it can be left unused; do
    not initialise it with the production admin.
  - If a contract was initialised incorrectly, pause downstream configuration
    (dashboard/indexer env vars) and open an incident. Soroban contracts are
    immutable, so remediation is a new deployment with a new contract ID —
    never attempt to "patch" a deployed contract.
- **Post-launch issue:** revert dashboard/indexer environment variables to the
  previous known-good values and follow the incident process. Contract-level
  rollback means deploying a corrected contract and migrating configuration.

---

## 1. Mainnet deployment prerequisites checklist

The following security findings / checks must be completed (or acknowledged as
accepted risk) before mainnet deployment:

| ID | Finding / check | Status | Notes |
|----|-----------------|--------|-------|
| SEC-22 | Admin multisig setup (2-of-3 or stronger) for the mainnet admin | ☐ | See [docs/security/admin-multisig.md](security/admin-multisig.md). Mainnet admin must not be a single-signature account. |
| SEC-30 | Re-initialization guard on `initialize` (LOW-02 fix) | ☐ | `initialize` panics if already initialised; verify guard is in place before mainnet deploy. |
| LOW-02 | Re-initialization guard must be resolved before mainnet | ☐ | Referenced in [SECURITY.md](SECURITY.md#mainnet-readiness). |

Additional pre-flight items:

- [ ] Rust toolchain + `wasm32-unknown-unknown` target installed
- [ ] Stellar CLI configured for mainnet (`stellar network add mainnet ...`)
- [ ] Mainnet deployer account funded with real XLM
- [ ] Contract WASMs built in release mode (`stellar contract build`)
- [ ] Mainnet RPC endpoint configured (e.g. https://soroban-mainnet.stellar.org)

---

## 2. Test stream on mainnet

A small real-money stream is created on mainnet to validate end-to-end
operation:

- **Amount:** 1 XLM (10,000,000 stroops)
- **Duration:** 1 hour
- **Rate:** ~2.78 stroops/second
- **Token:** native XLM (Stellar Asset Contract)
- **Roles:** employer funds, employee withdraws

### Steps

1. Deploy the token and stream contracts to mainnet:
   ```bash
   stellar contract deploy \
     --wasm target/wasm32-unknown-unknown/release/paystream_token.wasm \
     --source <deployer> --network mainnet
   stellar contract deploy \
     --wasm target/wasm32-unknown-unknown/release/paystream_stream.wasm \
     --source <deployer> --network mainnet
   ```

2. Initialise both contracts with the mainnet admin (multisig) address.

3. Create the stream:
   ```bash
   stellar contract invoke --id <STREAM_ID> --source <employer> --network mainnet \
     -- create_stream \
       --employer <EMPLOYER> \
       --employee <EMPLOYEE> \
       --token_address <NATIVE_XLM_SAC_ID> \
       --deposit 10000000 \
       --rate_per_second 3 \
       --stop_time <now + 3600>
   ```

4. After the stream runs (or is stopped), the employee calls `withdraw` to claim
   earned tokens.

---

## 3. Withdrawal executed and verified on-chain

After the test stream is created and has accrued:

- Employee calls `withdraw --employee <EMPLOYEE> --stream_id <STREAM_ID>` on mainnet.
- Transaction hash and result are recorded below.
- The employee's XLM balance is verified to have increased by the claimable amount.

| Field | Value |
|-------|-------|
| Stream ID | `<pending>` |
| Employer | `<pending>` |
| Employee | `<pending>` |
| Withdrawal tx hash | `<pending>` |
| Amount withdrawn | `<pending>` stroops |
| Block explorer link | `<pending>` |

---

## 4. Measured transaction fees

Actual mainnet transaction fees are measured during the prototype and documented
here. See [benchmarks/](benchmarks/) for the fee data.

| Operation | Fee (stroops) | Ledger | Tx hash |
|-----------|---------------|--------|---------|
| Contract deploy (token) | `<pending>` | `<pending>` | `<pending>` |
| Contract deploy (stream) | `<pending>` | `<pending>` | `<pending>` |
| initialize × 2 | `<pending>` | `<pending>` | `<pending>` |
| create_stream | `<pending>` | `<pending>` | `<pending>` |
| withdraw | `<pending>` | `<pending>` | `<pending>` |

Update [benchmarks/baseline.json](benchmarks/baseline.json) with measured CPU
instruction counts and fee observations.

---

## 5. Contract IDs (mainnet)

Contract IDs are published here once deployed to mainnet. These are
placeholders until the launch.

| Contract | Mainnet ID | Deployed at |
|----------|------------|-------------|
| PayStream Token | `<pending>` | `<pending>` |
| PayStream Stream | `<pending>` | `<pending>` |

Deep links to [Stellar Expert](https://stellar.expert) for each contract are
added in [docs/api-reference.md](api-reference.md) once the IDs are known.

### Network configuration

The dashboard and indexer select the network via environment variables — no
code changes are required to switch between testnet and mainnet. See
[docs/networks.md](networks.md) for the full switching guide.

| Setting | Mainnet value |
|---------|---------------|
| Network passphrase | `Public Global Stellar Network ; September 2015` |
| Soroban RPC URL | `https://soroban-mainnet.stellar.org` |
| Token contract ID | `<pending>` (set `NEXT_PUBLIC_TOKEN_CONTRACT_ID` / `TOKEN_CONTRACT_ID`) |
| Stream contract ID | `<pending>` (set `NEXT_PUBLIC_STREAM_CONTRACT_ID` / `STREAM_CONTRACT_ID`) |

To run the stack against mainnet:

```bash
# Dashboard
NEXT_PUBLIC_NETWORK=mainnet \
NEXT_PUBLIC_SOROBAN_RPC_URL=https://soroban-mainnet.stellar.org \
NEXT_PUBLIC_TOKEN_CONTRACT_ID=<mainnet token id> \
NEXT_PUBLIC_STREAM_CONTRACT_ID=<mainnet stream id> \
npm run dev

# Indexer / API
NETWORK=mainnet \
SOROBAN_RPC_URL=https://soroban-mainnet.stellar.org \
TOKEN_CONTRACT_ID=<mainnet token id> \
STREAM_CONTRACT_ID=<mainnet stream id> \
npm run start
```

On startup the indexer and API validate the configured passphrase against the
selected network and refuse to start on a mismatch. Contract IDs are also
validated against the network (format and expected network) and startup fails
if they do not match.

---

## 6. Testnet vs. mainnet differences observed

Any differences between the Soroban host on testnet and mainnet surfaced during
the prototype are recorded here:

- `<pending>`

---

## Next steps

- Complete the prerequisites checklist above.
- Deploy to mainnet and publish the contract IDs.
- Run the 1 XLM / 1 hour test stream.
- Execute and verify the withdrawal.
- Measure and document fees in benchmarks/.
