# PayStream Bug Bounty: Scope, Rewards and Payout

This page is the detailed description of PayStream's vulnerability reward programme. The reporting channels, response SLA and disclosure rules live in [SECURITY.md](../SECURITY.md); this page defines **what is in scope, what each severity earns, the rules, and how payouts work**. If the two ever disagree, `SECURITY.md` wins for reporting and SLA, this page wins for scope and payout.

> This programme is for **security vulnerabilities**. Contributions such as features, fixes and documentation are rewarded through the separate [contributor bounty program](bounties.md).

## How to report

Use one of the channels in [SECURITY.md](../SECURITY.md#reporting-a-vulnerability). The preferred channel is a **GitHub private security advisory**. Never open a public issue or pull request for a vulnerability. Include the affected contract and function, a reproducible proof of concept, and your impact assessment.

## Scope

### In scope

| Target | Path | Versions covered |
|---|---|---|
| Stream contract | `contracts/stream` | Current `main` and every tagged release in the supported range of [SECURITY.md](../SECURITY.md#supported-versions) |
| Token contract | `contracts/token` | Same as above |
| Deployment scripts | `scripts/` | Current `main` |
| Release artifacts | WASM files published on GitHub releases, with their `checksums.sha256` and [SLSA provenance](slsa-provenance.md) | Any tagged release |

Vulnerability classes of interest:

- Theft, loss or permanent locking of deposited funds, including refund and cancel paths
- Authentication or authorisation bypass (`require_auth`, employer / employee / delegate / admin checks)
- Accrual, claimable-amount, fee, rate-schedule or milestone errors that over- or under-pay, including overflow/underflow
- Reentrancy and cross-contract call issues
- Admin nonce replay, broken two-step admin or employer transfer, upgrade timelock bypass
- Pause, immutability or token-allowlist bypass
- Denial of service that permanently blocks withdrawals, cancellations or reclaims
- Storage / TTL / archival bugs that lose funds or live stream state (see [ADR-008](adr/ADR-008-archive-ttl-strategy.md))
- Release integrity: artifacts whose provenance or signature verifies but whose contents are not from the tagged source

### Out of scope

- Third-party code and infrastructure: Soroban SDK, the Stellar network and its validators, wallets, RPC providers (report upstream)
- Issues already listed in [audits/remediation.md](../audits/remediation.md) or previously reported
- Theoretical issues without a practical exploit path; best-practice or style suggestions; gas/resource optimisation
- Attacks that require a compromised admin key, physical access, or social engineering / phishing
- Spam or denial of service through ordinary transaction volume, or against infrastructure
- Testnet-only behaviour that does not affect the contract logic deployed to mainnet
- The dashboard, indexer and other off-chain services: report them through the same channels, but they are not eligible for the rewards below unless they lead to loss of funds
- Contract versions outside the supported range in [SECURITY.md](../SECURITY.md#supported-versions)

## Severity and rewards

Severity is assessed by the PayStream maintainers using the same scale as the [response SLA](../SECURITY.md#response-sla). Examples:

| Severity | Typical impact | Reward |
|---|---|---|
| **Critical** | Direct theft or permanent loss of user funds; takeover of admin or upgrade authority; unauthorised minting | Monetary reward, amount **to be announced (TBD)**, plus the High-tier recognition. The amount and payout terms are published before the first Critical report is triaged |
| **High** | Partial fund loss; authorisation bypass on a state-changing function; withdrawal denial of service for many streams | Public acknowledgement, project swag, Hall of Fame listing, mention in release notes |
| **Medium** | Degraded functionality without loss of funds; accounting errors with bounded impact | Hall of Fame listing and mention in release notes |
| **Low** | Minor deviations, hardening opportunities | Hall of Fame listing and mention in release notes |

These tiers are the same ones summarised in [SECURITY.md](../SECURITY.md#responsible-disclosure-rewards). Within a tier, how a report is treated depends on impact, likelihood and report quality; a clear proof of concept and a suggested fix help. Reports that turn out not to be vulnerabilities are not penalised but are not eligible for a tier.

## Rules

- Test on a local network or testnet with your own accounts and funds. Do not attack mainnet deployments, other users' funds, or project infrastructure.
- Do not access, modify or exfiltrate data or funds that are not yours. Stop and report as soon as the issue is demonstrated.
- Keep the vulnerability confidential until the fix is deployed and the coordinated disclosure date is agreed. Early public disclosure, or exploiting the issue against funds, users or the protocol, forfeits the reward.
- Only the first reporter of an issue is eligible. Duplicates are credited in the Hall of Fame unless the reporter asks otherwise.
- Maintainers, auditors and people paid for work on the in-scope code are not eligible.
- You are responsible for any taxes and for being legally permitted to receive a reward.
- Good-faith research that follows these rules will not be pursued legally by the project.

## Payout process

1. **Acknowledge:** within 48 hours of receipt.
2. **Triage:** severity assigned and communicated within 5 days.
3. **Fix:** developed and released within the SLA in [SECURITY.md](../SECURITY.md#response-sla); Critical reports get a status update every 7 days until deployed.
4. **Confirm the tier:** once the fix is deployed and verified, the reporter is told the final severity and reward.
5. **Pay or recognise:** recognition-based rewards (acknowledgement, swag, Hall of Fame) are delivered at public disclosure. Monetary rewards (Critical, once the amount is announced) are paid after the reporter supplies payout details and any required identity / tax information.
6. **Disclose and credit:** after the fix, disclosure is coordinated with the reporter; credit is given by name or handle unless the reporter prefers to stay anonymous, and the finding is added to the [Hall of Fame](../SECURITY.md#hall-of-fame).
