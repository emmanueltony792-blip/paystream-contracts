# PayStream Roadmap

This roadmap sets expectations for contributors, integrators, and partners.
Timelines are given in quarters and are targets, not commitments. It is
updated on every release — see [CHANGELOG.md](../CHANGELOG.md) for what has
shipped.

| Milestone | Theme | Target |
|---|---|---|
| v0.1.x | Testnet (current) | Now |
| v0.2 | Mainnet readiness | Q4 2026 |
| v0.3 | Advanced features | Q1 2027 |
| v1.0 | Mainnet launch | Q2 2027 |

---

## v0.1.x — Testnet (current)

Core per-second salary streaming deployed on Stellar testnet.

- Stream lifecycle: create, withdraw, top up, pause/resume, cancel, settle
- Batch create/cancel, `withdraw_all`, employer/employee indexes
- Admin controls: two-step admin transfer, contract pause, minimum deposit, upgrade/migrate

## v0.2 — Mainnet readiness

Security and correctness work required before real funds are streamed.

- **SC-01** — Guard `initialize` against re-initialization (merged in #126)
- **SEC-01** — Complete an external security audit and resolve all findings
- **SEC-02** — Address audit follow-ups and publish the report under `audits/`
- Stable error codes and event schema documented in [api-reference.md](api-reference.md)
- **OPS-28** — Operations readiness (runbooks, monitoring, incident response)
- Go-live gate: [mainnet-launch-checklist.md](mainnet-launch-checklist.md)

## v0.3 — Advanced features

Features that make continuous payroll practical without manual intervention.

- **Vesting** — cliff and linear vesting schedules on streams
- **Auto top-up** — PROD-13 (#122): employer-authorized recurring top-ups
- **Notional / compounding interest** — SC-98 (#466): researched and **out of scope for v0.3**; streams stay linear. Yield-bearing streams would require an external oracle/price feed, adding a trust and liveness dependency the contract does not otherwise have. Decision recorded in [ADR-005](adr/005-notional-interest.md); revisit for v1.0+ if a follow-up design issue is opened.
- **Public stream explorer (PROD-56)** — Opt-in public aggregate stats with per-employer opt-out privacy flag (`set_explorer_private` / `get_explorer_private`). Caching/CDN design documented in [ADR-006](adr/ADR-006-public-stream-explorer.md).
- **Employer approval workflow (PROD-57)** — Propose → approve two-step stream creation for organisations requiring a second signatory (`propose_stream` → `approve_stream`). Auditable on-chain trail via `strm_prop` / `strm_appr` events. Documented in [ADR-007](adr/ADR-007-employer-approval-workflow.md).
- **Salary negotiation / rate update requests (PROD-58)** — Employee submits a rate-update request on-chain (`request_rate_update`); employer accepts or rejects it (`accept_rate_request` / `reject_rate_request`). Full history via `rate_req` / `rate_acc` / `rate_rej` events. Documented in [docs/salary-negotiation.md](salary-negotiation.md).
- **Pause reason surfacing (PROD-59)** — `pause_stream` now accepts an optional reason stored in cold data and emitted via the `pause_rsn` event. Employee dashboard shows the reason in the Paused row; notification service includes it in alerts. Documented in [docs/pause-reason-notifications.md](pause-reason-notifications.md).
- Improved query endpoints for indexers and dashboards

## v1.0 — Mainnet launch

- All v0.2 and v0.3 issues closed
- Mainnet deployment with verified WASM hash and published contract IDs
- Integrator guide and SDK examples
- Upgrade and incident-response runbooks finalised

---

## Contributing to the roadmap

Pick an issue from the milestone you care about, or propose a new item in
[GitHub Discussions → Ideas](https://github.com/veracindarella/paystream-contracts/discussions).
See [CONTRIBUTING.md](../CONTRIBUTING.md) to get started.
