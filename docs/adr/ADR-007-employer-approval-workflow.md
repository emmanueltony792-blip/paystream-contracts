# ADR-007: Employer Approval Workflow for Streams

- **Status:** Accepted
- **Date:** 2024-12-22
- **Issue:** #617 (PROD-57)
- **Deciders:** Smart Contract Team
- **Related:** docs/security/admin-multisig.md, docs/adr/ADR-006-public-stream-explorer.md
- **Dependencies:** SEC-51 (multi-sig admin keys)

## Context

Large employers — such as enterprises, DAOs, or multi-department organisations —
need a second approver before a stream is funded. The current contract accepts a
single employer signature (`employer.require_auth()`) to create or top up a
stream. This is insufficient for organisations that require a finance controller
or second signatory to approve any outgoing payment commitment.

The requirement is for a two-step flow:

1. **Propose** (off-chain, by the initiating HR/payroll operator): construct and
   store a pending stream creation proposal.
2. **Approve** (on-chain, by a second designated approver): sign and submit the
   pending proposal to the contract.

The approval trail must be auditable and the workflow must compose with batch
creates.

## Decision

Implement a two-step stream creation workflow with an on-chain pending proposal
store:

### Step 1 — Propose (`propose_stream`)

The initiating employer calls `propose_stream(employer, params, nonce)`:

- Validates all stream parameters (same rules as `create_stream`).
- Does **not** transfer tokens.
- Stores a `PendingStreamProposal` under `DataKey::PendingStreamProposal(nonce)`.
- Emits a `stream_proposed` event so the designated approver is notified.
- The proposal expires after `PROPOSAL_TTL_SECONDS` (default: 7 days).

### Step 2 — Approve and Submit (`approve_stream`)

The designated second approver calls `approve_stream(approver, nonce)`:

- `approver` must match the employer's registered `stream_approver`
  (`DataKey::StreamApprover(employer)`).
- Loads and validates the pending proposal.
- Executes the equivalent of `create_stream`, pulling tokens and creating the
  stream.
- Removes the proposal and emits `stream_approved`.

### Approver Registration

An employer registers their second approver once via
`set_stream_approver(employer, approver)`. Changing the approver emits
`stream_approver_changed`.

Employers without a registered approver bypass the two-step flow: a direct
`create_stream` call is accepted (preserving backward compatibility for smaller
employers).

### Batch Compatibility

`propose_streams_batch(employer, params, nonce)` and
`approve_streams_batch(approver, nonce)` mirror the single-stream entrypoints.
Approval is all-or-nothing: either every stream in the batch is funded or none
are (preserving the existing batch guarantee).

### Audit Trail

Every proposal, approval, and rejection is emitted as a versioned event
(`stream_proposed`, `stream_approved`, `stream_proposal_expired`) and can be
replayed from chain history. The proposal nonce ties the propose and approve
transactions together in any chain explorer.

## Alternatives Considered

### 1. Pure off-chain two-step (no on-chain pending state)

Both signers construct and sign a single transaction off-chain
(multi-sig wallet) and submit it in one step.

- **Pros:** No on-chain storage for proposals; simpler contract.
- **Cons:** Requires a compatible multi-sig wallet on Stellar; usability is poor
  for non-technical approvers; no on-chain audit trail of the proposal phase.
  **Rejected** for large employer use cases where the approver may use a standard
  wallet.

### 2. Admin-only approval gate

Only the contract admin can approve stream proposals.

- **Pros:** Simple; reuses the existing admin role.
- **Cons:** Centralises approval at the protocol level rather than per-employer;
  not scalable as employer count grows. **Rejected.**

### 3. On-chain pending proposal (chosen)

Store the proposal on-chain until the approver confirms.

- **Pros:** Approver only needs a standard Stellar wallet; full on-chain audit
  trail from proposal to approval; composes cleanly with batch creates.
- **Cons:** One persistent storage entry per pending proposal; proposal entries
  must be garbage-collected after expiry. Acceptable trade-off.

## Consequences

- **Positive:** Large employers can enforce a two-signer policy using standard
  wallets; no multi-sig wallet infrastructure required.
- **Positive:** Full auditable trail: proposal nonce, proposer address, approver
  address, and timestamps are all on-chain.
- **Positive:** Backward-compatible: employers without a registered approver
  continue to use the direct `create_stream` flow.
- **Positive:** Composes with batch creates through dedicated batch entrypoints.
- **Negative:** One on-chain storage entry per pending proposal; proposals that
  expire must be explicitly archived. The `expire_stream_proposal` keeper
  entrypoint handles cleanup.
- **Negative:** Adds two new entrypoints and two new storage keys per employer
  (approver registration + per-proposal pending state). Complexity is bounded
  by the number of active proposals.

## New Storage Keys

| Key | Type | Description |
|-----|------|-------------|
| `StreamApprover(Address)` | `Address` | Registered second approver for an employer |
| `PendingStreamProposal(u64)` | `PendingStreamProposal` | Pending proposal keyed by nonce |

## New Events

| Event | Topic | Data | Description |
|-------|-------|------|-------------|
| `stream_proposed` | `["v1", "strm_prop", nonce]` | `(employer, employee, token, deposit, rate, stop_time)` | Proposal created |
| `stream_approved` | `["v1", "strm_appr", stream_id]` | `(approver, nonce)` | Proposal approved and stream created |
| `stream_proposal_expired` | `["v1", "prop_exp", nonce]` | `(employer)` | Proposal expired unexecuted |
| `stream_approver_changed` | `["v1", "appr_chg", employer]` | `(old_approver, new_approver)` | Approver registration changed |

## Follow-ups

- Implement `propose_stream`, `approve_stream`, `set_stream_approver`, and
  `expire_stream_proposal` entrypoints (tracked in the issue backlog).
- Add batch variants `propose_streams_batch` / `approve_streams_batch`.
- Update `docs/api-reference.md` and `docs/integration-guide.md`.
- Add integration tests and event schema entries for the new events.
- Reference SEC-51 multi-sig design for the approver key-management guidance.
