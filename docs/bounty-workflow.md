# Bounty Claim Workflow

Canonical end-to-end workflow for claiming a PayStream Stellar Wave bounty. See also [bounties.md](bounties.md) and [../CONTRIBUTING.md](../CONTRIBUTING.md).

## Workflow (end to end)

1. **Pick an issue**
   - Browse open issues labeled `Stellar Wave` (beginners: `good-first-issue` + `small`).
   - Read acceptance criteria, dependencies, and touched files.

2. **Claim / get assigned**
   - Comment on the issue with: what you will do, scope boundaries, ETA, and any blockers.
   - Wait for maintainer confirmation/assignment. Do not start coding an already-claimed issue.

3. **Set up and branch**
   - Fork, sync `main`, create a branch (`feat/<issue-id>-short-name`).
   - Install hooks/tools as needed (`make setup-hooks`, `make setup`).

4. **Implement**
   - Only satisfy the issue acceptance criteria; avoid unrelated refactors.
   - Add/update tests and docs required by the issue/bounty rules.

5. **Verify locally** (when applicable)
   - `make fmt-check && make lint && make test`
   - Run issue-specific checks (docs/scripts/workflows) and include results in PR.

6. **Open PR**
   - PR against `main` with `Closes #<issue>`.
   - Fill PR template: summary, verification, risk/rollback, checklist.
   - Keep PR focused; screenshots/logs for non-code changes.

7. **Review and merge**
   - Respond to feedback promptly; keep commits/changes scoped.
   - Maintainer merges when CI passes and acceptance criteria are met.

8. **Payout / fulfillment**
   - Bounty is fulfilled only after merge into `main` and acceptance criteria are satisfied.
   - Follow the payout instructions in the issue/bounty thread (see [bounties.md](bounties.md)).

## Examples

### Good claim

> "Claiming #553. Plan: add `docs/bounty-workflow.md` with end-to-end claim->PR->merge->payout flow, add good/bad claim examples, and link it from README + CONTRIBUTING. ETA: 24h. No blockers."

Why good: clear scope, deliverables, ETA, issue reference.

### Good PR description snippet

> Closes #553. Added canonical bounty workflow doc and linked from README/CONTRIBUTING. Verification: checked markdown links/sections locally; no code changes.

### Bad claims / PRs

- "Please assign me" (no plan/ETA/scope).
- Starting work before assignment on an already-claimed issue.
- Claiming multiple issues at once without maintainer approval.
- PR includes unrelated refactors or unrelated issue changes.
- PR missing `Closes #...`, missing tests/docs required by acceptance criteria.
- Asking for payout before merge or before checks pass.

## Rules of thumb

- One active bounty issue per contributor unless maintainers approve otherwise.
- Keep communication in the issue thread.
- If blocked, comment early with the blocker and a proposed next step.
