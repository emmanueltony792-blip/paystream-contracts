# Mainnet Launch Checklist

Single source of truth for the PayStream mainnet go-live. Every item must be
checked, have a named owner, and meet its completion criteria before the
launch is announced. Related: [mainnet.md](mainnet.md),
[operations-runbook.md](operations-runbook.md),
[security/admin-multisig.md](security/admin-multisig.md).

**Sign-off:** this checklist must be reviewed and approved by the roles
defined in [Sign-off roles](#sign-off-roles) before launch (see
[Approvals](#approvals)).

**Scope:** v0.2 mainnet readiness. Every item below maps to a tracking issue
in the v0.2 milestone; an item is only checked when its issue is closed and
its completion criteria are met.

## 1. Security

- [ ] **Audit completion (SEC-36: v0.2 external audit)**
  - Issue: SEC-36 (v0.2 external audit tracking issue)
  - Owner: Security Lead
  - Completion criteria: independent external audit of both contracts
    (stream and token) scoped and completed for v0.2 mainnet readiness;
    final audit report published under `audits/`; every finding tracked as
    an issue labeled with its severity; all Critical/High remediation
    issues closed and re-verified by the auditor; Medium/Low findings fixed
    or documented as accepted risk; report linked from `SECURITY.md`.
- [ ] **Audit follow-ups and report publication (SEC-02)**
  - Issue: SEC-02
  - Owner: Security Lead
  - Completion criteria: all audit follow-up issues closed; report and
    remediation status published under `audits/` (see
    [remediation.md](../audits/remediation.md)); stable error codes and
    event schema documented in [api-reference.md](api-reference.md).
- [ ] **LOW-02 resolution (re-initialization guard)**
  - Issue: SC-01 (merged in #126)
  - Owner: Contract Lead
  - Completion criteria: `initialize` panics with `already initialized` on a
    second call; covered by a passing test; fix included in the release WASM.
- [ ] **Multisig admin setup (SEC-01)**
  - Issue: SEC-01
  - Owner: Security Lead
  - Completion criteria: mainnet admin is a multisig account (2-of-3 or
    stronger) configured per [admin-multisig.md](security/admin-multisig.md);
    signer keys held by distinct people on separate devices; `admin()`
    returns the multisig address after `propose_admin` / `accept_admin`;
    token contract admin signer set and threshold configured via
    `set_admin_signers`.

## 2. Build and verification

- [ ] **WASM hash verification**
  - Issue: release tracking issue for the v0.2 tag
  - Owner: Release Manager
  - Completion criteria: release WASMs built reproducibly from the tagged
    commit; SHA-256 hashes independently reproduced by a second team member;
    on-chain installed WASM hash matches the published hash.

## 3. Testing

- [ ] **Testnet smoke test**
  - Issue: release tracking issue for the v0.2 tag
  - Owner: QA Lead
  - Completion criteria: the exact release WASM deployed to testnet;
    initialize, create_stream, withdraw, top_up, pause/resume, cancel, and
    upgrade flows executed successfully; results recorded in the release PR.

## 4. Operations

- [ ] **Operations readiness (OPS-28)**
  - Issue: OPS-28
  - Owner: Operations Lead
  - Completion criteria: [operations-runbook.md](operations-runbook.md) and
    [upgrade-runbook.md](upgrade-runbook.md) reviewed against the deployed
    contracts; monitoring/alerting, incident response, key rotation
    ([key-rotation.md](security/key-rotation.md)), and emergency drain
    ([emergency-drain.md](security/emergency-drain.md)) procedures confirmed
    with the on-call rotation named; OPS-28 closed.

## 5. Deployment and publication

- [ ] **Contract ID publication**
  - Issue: release tracking issue for the v0.2 tag
  - Owner: Release Manager
  - Completion criteria: mainnet stream and token contract IDs published in
    `README.md`, [mainnet.md](mainnet.md), and the release notes, with
    Stellar Expert links; IDs cross-checked by a second team member.
- [ ] **DNS / contact updates**
  - Issue: release tracking issue for the v0.2 tag
  - Owner: Operations Lead
  - Completion criteria: website/DNS records point to mainnet frontends;
    `stellar.toml` (if used) updated; security contact in `SECURITY.md` and
    support channels verified reachable.

## Sign-off roles

| Role | Accountable for | Sign-off required |
|---|---|---|
| Security Lead | SEC-36, SEC-02, SEC-01 multisig setup | Yes |
| Contract Lead | SC-01 / LOW-02, contract correctness | Yes |
| Operations Lead | OPS-28, DNS/contact updates | Yes |
| Release Manager | WASM hash verification, contract ID publication | Yes |
| QA Lead | Testnet smoke test | Yes |

Launch requires approval from every role marked "Sign-off required"; the
Security Lead and Release Manager approvals are mandatory and may not be
delegated.

## Approvals

| Reviewer | Role | Date | Approved |
|---|---|---|---|
| ______ | Security Lead | ______ | ☐ |
| ______ | Contract Lead | ______ | ☐ |
| ______ | Operations Lead | ______ | ☐ |
| ______ | Release Manager | ______ | ☐ |
| ______ | QA Lead | ______ | ☐ |
