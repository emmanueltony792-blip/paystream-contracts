# Contributing to PayStream

Thank you for contributing to PayStream — a Soroban smart contract system for real-time salary streaming on Stellar. This guide covers everything you need to go from zero to a merged PR.

---

## Table of Contents

- [Development Setup](#development-setup)
  - [macOS](#macos)
  - [Linux](#linux)
  - [Windows](#windows)
  - [Docker (any OS)](#docker-any-os)
- [Updating Stellar CLI Version](#updating-stellar-cli-version)
- [Project Structure](#project-structure)
- [Coding Standards](#coding-standards)
- [Commit Conventions](#commit-conventions)
- [Bounty Program & Finding Issues](#bounty-program--finding-issues)
  - [Finding your first issue](#finding-your-first-issue)
- [Claiming a Bounty](#claiming-a-bounty)
- [Questions & Discussions](#questions--discussions)
- [Pull Request Process](#pull-request-process)
- [Git Hooks](#git-hooks)
  - [Pre-commit hook](#pre-commit-hook)
  - [Pre-push secret scanning hook (optional)](#pre-push-secret-scanning-hook-optional)
- [Secret Scanning (gitleaks)](#secret-scanning-gitleaks)
- [Required Status Checks & Merge Gate](#required-status-checks--merge-gate)
- [Changelog](#changelog)
- [SDK Bindings](#sdk-bindings)
  - [Regenerating bindings](#regenerating-bindings)
  - [Drift check in CI](#drift-check-in-ci)
- [Testing Requirements](#testing-requirements)
  - [Updating Snapshots](#updating-snapshots)
- [Writing Fuzz Targets](#writing-fuzz-targets)
- [Code Review Expectations](#code-review-expectations)
- [Release Process](#release-process)
- [Glossary](#glossary)
- [License](#license)

---

## Development Setup

### Prerequisites (all platforms)

| Tool | Version | Purpose |
|---|---|---|
| Rust | stable (see `rust-toolchain.toml`) | Contract compilation |
| `wasm32-unknown-unknown` target | bundled via toolchain file | WASM output |
| Stellar CLI | 27.0.0 | Build, deploy, invoke |
| Docker + Compose | any recent | Optional — zero-install alternative |

The `rust-toolchain.toml` at the repo root pins the exact Rust channel and installs `rustfmt` and `clippy` automatically when you run any `cargo` command.

> **Quick setup**: Run `make setup` to automatically install Rust, add the wasm32 target, and install Stellar CLI at the pinned version. This works on macOS and Linux (including WSL on Windows).

---

### macOS

```bash
# 1. Clone the repository
git clone https://github.com/veracindarella/paystream-contracts.git
cd paystream-contracts

# 2. Run automated setup (installs Rust, wasm32 target, and Stellar CLI)
make setup

# 3. Verify
make test
```

> **Manual setup**: If you prefer to install dependencies manually, follow the steps below. Homebrew users can also install Rust via `brew install rust`, but `rustup` is preferred because it respects `rust-toolchain.toml`.

```bash
# Manual: Install Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"

# Manual: Install Stellar CLI
cargo install --locked stellar-cli --version 27.0.0

# rust-toolchain.toml handles the target and components automatically
```

---

### Linux

```bash
# 1. Install build dependencies (Debian/Ubuntu)
sudo apt-get update && sudo apt-get install -y build-essential pkg-config libssl-dev

# 2. Clone the repository
git clone https://github.com/veracindarella/paystream-contracts.git
cd paystream-contracts

# 3. Run automated setup (installs Rust, wasm32 target, and Stellar CLI)
make setup

# 4. Verify
make test
```

For Fedora/RHEL replace step 1 with:
```bash
sudo dnf install gcc openssl-devel
```

> **Manual setup**: If you prefer to install dependencies manually:

```bash
# Manual: Install Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"

# Manual: Install Stellar CLI
cargo install --locked stellar-cli --version 27.0.0
```

---

### Windows

Native Windows development is supported via WSL 2. Running inside WSL gives you a full Linux environment and avoids shell-script compatibility issues.

```powershell
# 1. Enable WSL 2 (run in PowerShell as Administrator)
wsl --install
# Restart when prompted, then open a WSL terminal

# Inside WSL:
# 2. Install build dependencies
sudo apt-get update && sudo apt-get install -y build-essential pkg-config libssl-dev

# 3. Clone the repository
git clone https://github.com/veracindarella/paystream-contracts.git
cd paystream-contracts

# 4. Run automated setup (installs Rust, wasm32 target, and Stellar CLI)
make setup

# 5. Verify
make test
```

> If you prefer not to use WSL, the [Docker path](#docker-any-os) below works natively on Windows with Docker Desktop.

> **Manual setup**: If you prefer to install dependencies manually inside WSL:

```bash
# Manual: Install Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"

# Manual: Install Stellar CLI
cargo install --locked stellar-cli --version 27.0.0
```

---

### Docker (any OS)

No local Rust or Stellar CLI installation required. Docker Compose mounts the repo and caches the Cargo registry between runs.

```bash
# Run the full test suite
docker compose run --rm test

# Build WASM artifacts only
docker compose run --rm build stellar contract build
```

The `cargo-cache` volume persists across runs so subsequent builds are fast. WASM output lands in `target/wasm32-unknown-unknown/release/` on your host machine via the bind mount.

---

### Repository Setup

After cloning the repository and setting up your development environment, you may need to configure branch protection rules for the repository. This is typically done by repository maintainers.

```bash
# Configure branch protection for main and develop branches
# Requires: gh CLI authenticated with repo admin rights
./scripts/setup-branch-protection.sh [OWNER/REPO]
```

The script applies protection rules to both `main` and `develop` branches, including:
- Required status checks (the full gate list in [Required Status Checks & Merge Gate](#required-status-checks--merge-gate))
- Pull request reviews (1 approving review required)
- Merge queue enabled on `main`
- No force pushes or deletions
- Idempotent: can be run multiple times safely

---

## Updating Stellar CLI Version

The Stellar CLI version is pinned in multiple places to ensure reproducible builds:

- **CI workflows**: `.github/workflows/ci.yml`, `.github/workflows/release.yml`, `.github/workflows/integration.yml`, and `.github/workflows/benchmark.yml` (env variable `STELLAR_CLI_VERSION`)
- **Development setup**: `CONTRIBUTING.md` (Prerequisites table and manual setup instructions)
- **Makefile**: `make setup` target

### How to update

When a new Stellar CLI version is released:

1. Check the [stellar-cli releases](https://github.com/stellar/stellar-cli/releases) for the latest version
2. Update the version in all locations:
   - Update `STELLAR_CLI_VERSION` in all CI workflow files:
     - `.github/workflows/ci.yml`
     - `.github/workflows/release.yml`
     - `.github/workflows/integration.yml`
     - `.github/workflows/benchmark.yml`
   - Update the version in the Prerequisites table in `CONTRIBUTING.md`
   - Update the version in all manual setup commands in `CONTRIBUTING.md`
   - Update the version in the `make setup` target in `Makefile`
3. Run CI to verify the new version works correctly
4. Create a PR with the changes (type: `chore`)

### Automation

The project uses Dependabot for dependency updates (see `.github/dependabot.yml`). Dependabot tracks Cargo crate dependencies and GitHub Actions, but does not support tracking Cargo binary installations like `stellar-cli`. Therefore, Stellar CLI version updates must be done manually following the process above.

---

## Project Structure

```
.
├── contracts
│   ├── stream/         # Core salary streaming and escrow contract
│   │   └── src/
│   │       ├── lib.rs      # Public entrypoints (create, withdraw, cancel, …)
│   │       ├── storage.rs  # Persistence helpers and claimable calculation
│   │       ├── events.rs   # On-chain event publishing
│   │       ├── types.rs    # Domain models, storage keys, error constants
│   │       └── test.rs     # Contract tests
│   └── token/          # SEP-41 fungible token used in tests
├── scripts/            # Build, deploy, and init shell scripts
├── Cargo.toml          # Workspace manifest
├── Makefile            # Common dev tasks
├── rust-toolchain.toml # Pinned Rust toolchain
└── docker-compose.yml  # Zero-install build/test environment
```

---

## Coding Standards

### General

- All code must compile without warnings: `cargo clippy --all-targets -- -D warnings`
- Formatting is enforced: `cargo fmt --check` must pass
- `#![no_std]` — the standard library is not available in contract code; use `soroban_sdk` primitives
- No floating-point arithmetic — all token amounts use `i128`
- All arithmetic on amounts must use checked or saturating operations (`checked_add`, `checked_mul`, `saturating_sub`). Silent wrapping is a bug

### Contract-specific rules

- Every state-changing function must emit an event via `events.rs` — this includes `initialize`, which must emit a `contract_initialized` event so off-chain indexers can determine when and by whom the contract was initialised
- Authorization must be checked with `address.require_auth()` before any state mutation
- Reentrancy guards (`stream.locked`) must be set before any cross-contract call and released after
- New storage keys belong in the `DataKey` enum in `types.rs`
- New error codes follow the `E###` convention defined in `types.rs` and must be documented in the error table there

### Error codes

| Code | Constant | Meaning |
|---|---|---|
| E001 | `ERR_ZERO_RATE` | `rate_per_second` must be > 0 |
| E002 | `ERR_ZERO_DEPOSIT` | `deposit` must be > 0 |
| E003 | `ERR_REENTRANT` | Reentrant withdraw detected |
| E004 | `ERR_OVERFLOW` | Arithmetic overflow in claimable calculation |
| E005 | `ERR_STREAM_CANCELLED` | Cannot top up a cancelled stream |
| E006 | `ERR_STREAM_EXHAUSTED` | Cannot top up an exhausted stream |

When adding a new error, assign the next available code, add the constant to `types.rs`, and document it in the table above.

> **Keep docs in sync:** the [Error Codes table in `docs/api-reference.md`](docs/api-reference.md#error-codes) must match `contracts/stream/src/types.rs`. Whenever you add, change, or start raising an error from a new function, update its Code, Constant, Meaning, Triggered By, and Recommended Fix columns in the same PR.

### Documentation

- Every public Rust item must have a doc comment (`///`): modules, types, enum variants, fields, constants, and functions.
- Public functions must document their parameters, return values, and panic/error conditions. Keep API docs in `docs/api-reference.md` in sync with contract entry points.
- The stream contract enforces this standard with `#![deny(missing_docs)]`; CI runs a rustdoc check and fails when public items lack documentation.
- Non-obvious logic must have inline comments — especially around reentrancy, overflow handling, and status transitions

---

## Commit Conventions

Follow [Conventional Commits](https://www.conventionalcommits.org/). Every commit message must have the form:

```
<type>(<optional scope>): <short description>

[optional body]

[optional footer(s)]
```

**Allowed types:**

| Type | When to use |
|---|---|
| `feat` | New contract function or observable behaviour |
| `fix` | Bug fix |
| `test` | Adding or updating tests only |
| `docs` | Documentation changes only |
| `refactor` | Code change that neither fixes a bug nor adds a feature |
| `chore` | Build scripts, CI config, dependency bumps |
| `perf` | Performance improvement |

**Examples:**

```
feat(stream): add top-up function to stream contract

fix(storage): cap claimable at remaining deposit to prevent over-withdrawal

test(stream): add stop_time boundary test for claimable calculation

docs: expand CONTRIBUTING with OS-specific setup instructions

chore: bump soroban-sdk to 22.0.0
```

**Rules:**
- Subject line ≤ 72 characters, imperative mood ("add", not "added" or "adds")
- No period at the end of the subject line
- Reference issues in the footer: `Closes #15` or `Fixes #3`
- Breaking changes must include `BREAKING CHANGE:` in the footer

---

## Bounty Program & Finding Issues

Looking for tasks to contribute to?

- **Bounty Program**: PayStream hosts open bounties with defined criteria for merged PRs. See [docs/bounties.md](docs/bounties.md) for active bounty categories, rules, and claiming instructions.
- **Bounty Workflow**: Follow the canonical claim-to-payout flow in [docs/bounty-workflow.md](docs/bounty-workflow.md).
- **Good First Issues**: If you are new to the codebase, check out issues tagged with [`good-first-issue`](https://github.com/veracindarella/paystream-contracts/issues?q=is%3Aissue+is%3Aopen+label%3Agood-first-issue).
- **Roadmap**: See [docs/roadmap.md](docs/roadmap.md) for upcoming milestones and the issues each one depends on.

### Finding your first issue

1. Browse issues labelled [`good-first-issue`](https://github.com/veracindarella/paystream-contracts/issues?q=is%3Aissue+is%3Aopen+label%3Agood-first-issue). These are self-contained, have clear acceptance criteria, and need no deep Soroban expertise.
2. Comment on the issue to say you're picking it up, so work isn't duplicated.
3. Stuck? Ping a maintainer in [GitHub Discussions](https://github.com/veracindarella/paystream-contracts/discussions) — every good first issue has a mentor available.
4. Keep the PR small and reference the issue with `Closes #<number>`.

New to Rust, Soroban or open source? Start with the step-by-step [First Contribution Guide](docs/first-contribution.md). Coming from Ethereum/EVM? Read the [Stellar Primer](docs/stellar-primer.md) first.

> **Adding a `DataKey`?** Update the table in [docs/storage-layout.md](docs/storage-layout.md) in the same PR. **Making a significant design decision?** Add an ADR under [docs/adr/](docs/adr/README.md).

---

## Claiming a Bounty

PayStream bounties are paid out only after a PR is merged into `main`. Follow these steps to claim a bounty:

### Step 1: Comment on the issue
Leave a comment on the issue saying you plan to work on it. This signals intent and prevents duplicated effort. See [docs/bounties.md](docs/bounties.md) for the active bounty table and open tasks.

### Step 2: Get assignment confirmation
Wait for a maintainer to confirm your assignment on the issue. Work on one active issue at a time. If someone else has already been assigned, pick a different issue.

### Step 3: Implement
Create a feature branch from `main` and implement the change following the [Coding Standards](#coding-standards). Add unit tests for any new contract function and update affected documentation.

### Step 4: Open a PR referencing the issue
Open a pull request against `veracindarella/paystream-contracts:main`. Reference the issue in the PR description using `Closes #<number>`. Keep the PR focused on a single concern.

### Step 5: Wait for merge
Address review feedback promptly. Once the PR is approved and merged, the bounty acceptance criteria are fulfilled.

### FAQ

**What if someone else starts the same issue?**
Only one contributor is assigned per issue. Comment first and wait for assignment confirmation before writing code. If another contributor is already assigned, their work takes precedence — choose a different issue to avoid duplicate effort.

**What counts as completion?**
A bounty is complete when the PR is merged into `main` and all acceptance criteria are met: tests pass, lint and formatting are clean, and documentation (including `docs/bounties.md`) reflects the change. Simply opening a PR is not enough — the merge is the trigger for fulfillment.

For bounty categories, effort tiers, and the full bounty table, see [docs/bounties.md](docs/bounties.md).

---

## Questions & Discussions

- **Q&A** → [GitHub Discussions: Q&A](https://github.com/veracindarella/paystream-contracts/discussions/categories/q-a) — integrator questions and troubleshooting
- **Ideas** → [GitHub Discussions: Ideas](https://github.com/veracindarella/paystream-contracts/discussions/categories/ideas) — feature ideas and product suggestions
- **Integrations** → [GitHub Discussions: Integrations](https://github.com/veracindarella/paystream-contracts/discussions/categories/integrations) — third-party integrations and client libraries
- **Show and Tell** → [GitHub Discussions: Show and Tell](https://github.com/veracindarella/paystream-contracts/discussions/categories/show-and-tell) — share what you've built with PayStream
- **Announcements** → [GitHub Discussions: Announcements](https://github.com/veracindarella/paystream-contracts/discussions/categories/announcements) — releases and project updates (read-only for members)
- **Bugs and concrete feature requests** → [GitHub Issues](https://github.com/veracindarella/paystream-contracts/issues).
- **Security vulnerabilities** → follow [SECURITY.md](SECURITY.md); never open a public issue.

---

## Pull Request Process

### Before opening a PR

Run the full local check suite and make sure everything passes:

```bash
make fmt-check   # formatting
make lint        # clippy -D warnings
make test        # cargo test
```

### Pre-commit hooks (recommended)

To avoid CI failures due to formatting or linting issues, install the repo-managed pre-commit hook. `make setup-hooks` copies [`scripts/pre-commit-hook.sh`](scripts/pre-commit-hook.sh) into `.git/hooks/pre-commit` and marks it executable:

```bash
make setup-hooks
```

The hook runs `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` before each commit. Fix issues with `cargo fmt` / `cargo clippy`, then retry the commit.

CI does not depend on local hooks; it enforces the same checks in GitHub Actions. To bypass the hook temporarily (for example, a local WIP commit), use:

```bash
git commit --no-verify
```

### Branch naming

Branch from `main` using the pattern `<type>/<short-description>`:

```
feat/batch-stream-creation
fix/claimable-overflow
docs/contributing-setup
```

### PR checklist

When you open a PR, the description template will include this checklist. All items must be checked before requesting review:

- [ ] `make test` passes locally
- [ ] `make lint` passes (no clippy warnings)
- [ ] `make fmt-check` passes (no formatting diff)
- [ ] New contract functions have tests in `test.rs`
- [ ] Events are emitted for all state-changing operations
- [ ] New error codes are added to `types.rs` and documented
- [ ] Doc comments added or updated for changed public functions
- [ ] README updated if public behaviour or the function table changed
- [ ] No new `unwrap()` calls without a comment explaining why it is safe
- [ ] PR title follows Conventional Commits so release-please can generate the changelog entry (see [Changelog](#changelog))
- [ ] All required status checks are green (see [Required Status Checks & Merge Gate](#required-status-checks--merge-gate))

### PR size

Keep PRs focused. A PR that touches a single concern is easier to review and faster to merge. If a feature requires both a contract change and a documentation update, they can live in the same PR — but unrelated changes should be separate.

### Merging

PRs are merged by a maintainer after at least one approving review and a passing CI run. Maintainers may squash commits to keep the history clean; if you want your individual commits preserved, say so in the PR description.

Merging to `main` is gated by branch protection: every check listed in [Required Status Checks & Merge Gate](#required-status-checks--merge-gate) must be green, and the branch must be up to date with `main` (or merged through the merge queue).

---

## Required Status Checks & Merge Gate

`main` is protected. A PR **cannot be merged** until all of the following required status checks pass. They are configured in branch protection and enforced by GitHub — a red or missing check blocks the merge button, and a maintainer cannot bypass it without an explicit admin override.

| Required check | Workflow / source | What it verifies |
|---|---|---|
| **Build & Test (CI matrix)** | `.github/workflows/ci.yml` | `cargo build` and `cargo test` across the supported Rust toolchain matrix, including the `wasm32-unknown-unknown` target |
| **Clippy** | `.github/workflows/ci.yml` | `cargo clippy --all-targets -- -D warnings` — no warnings allowed |
| **Format** | `.github/workflows/ci.yml` | `cargo fmt --check` — no formatting diff |
| **Cargo Audit** | `.github/workflows/audit.yml` | `cargo audit` — no known vulnerabilities in the dependency tree |
| **Cargo Deny** | `.github/workflows/deny.yml` | `cargo deny check` — license, advisory, ban and source policy (`deny.toml`) |
| **Interface Diff** | `.github/workflows/ci.yml` | `scripts/check-interface.sh --check` — committed SDK bindings match `contracts/stream/interface.json` |
| **Coverage** | `.github/workflows/coverage.yml` + `codecov.yml` | `codecov/project` (≥90% line coverage) and `codecov/patch` (≥80% on changed lines), plus the per-flag `codecov/project/stream` and `codecov/project/token` checks |

> **Note:** the exact check names shown in the GitHub UI are the job names from the workflow files. If a workflow is renamed, update the required-check list in branch protection in the same PR (see [Branch protection audit & remediation](#branch-protection-audit--remediation)).

### Branch protection enforces the gate

Branch protection on `main` is configured to:

- Require **all** of the checks in the table above to pass before merging (strict mode: the branch must be up to date with `main`).
- Require at least **1 approving review** and dismiss stale approvals when new commits are pushed.
- Require conversation resolution before merging.
- Disallow force pushes and branch deletion.
- Require linear history (squash or rebase merges only).

Because the checks are *required*, a PR with a failing, pending, or skipped check stays blocked. Do not ask a maintainer to merge around a red check — fix the failure instead.

### Merge queue

`main` uses GitHub's **merge queue** so that PRs are tested against the latest `main` before landing:

- When a PR is approved and all required checks are green, add it to the queue (maintainers, or auto-merge if enabled).
- The queue creates a temporary `gh-readonly-queue/main/...` branch that combines the queued PRs with current `main` and re-runs the required checks on that combined result.
- If the combined run fails, the offending PR is removed from the queue and the rest continue; the author is notified and must rebase/fix.
- On success, the PR is merged automatically with a squash commit.

This prevents "semantic conflicts" where two individually green PRs break `main` once combined. Contributors do not need to do anything special — just keep the PR rebased on `main` and respond to queue failures promptly.

### Branch protection audit & remediation

The protection rules are applied by a script so they can be audited and reproduced:

```bash
# Requires: gh CLI authenticated with repo admin rights
./scripts/setup-branch-protection.sh [OWNER/REPO]
```

- The script is **idempotent** — run it any time to re-apply or audit the current rules; it prints the resulting protection configuration.
- Run it after adding, renaming, or removing a workflow job so the required-check list stays in sync with CI.
- If a required check is stuck as "Expected — Waiting for status to be reported", the usual cause is a renamed job or a workflow that no longer runs on `pull_request`; re-run the script and confirm the job name matches.
- Maintainers should audit the protection settings whenever a workflow file changes; contributors can flag a mismatch in the PR description.

---

## Git Hooks

Hooks are a local convenience that catch problems before they reach CI. **CI never depends on local hooks** — every check the hooks run is also executed independently in CI, so contributors who skip or don't install hooks are still gated by the same rules on their PR.

### Pre-commit hook

`scripts/pre-commit-hook.sh` runs the fast local checks before each commit:

- `cargo fmt --check` — fails if formatting differs from `rustfmt`
- `cargo clippy` — fails on any clippy warning

Install it with:

```bash
make setup-hooks
```

This target symlinks `scripts/pre-commit-hook.sh` into `.git/hooks/pre-commit` (replacing any existing hook at that path). Re-run it after pulling changes to the hook script.

To bypass the hook temporarily (e.g. for a work-in-progress commit), use:

```bash
git commit --no-verify
```

Bypassed commits are still checked by CI when you open or update a PR.

### Pre-push secret scanning hook (optional)

An optional pre-push hook runs gitleaks over the commits you are about to push, so credentials are caught before they leave your machine. Enable it with:

```bash
make setup-secret-scan-hook
```

This symlinks `scripts/pre-push-secret-scan-hook.sh` into `.git/hooks/pre-push`. To skip it for a single push, use `git push --no-verify`.

---

## Secret Scanning (gitleaks)

The repository uses [gitleaks](https://github.com/gitleaks/gitleaks) to detect accidentally committed credentials (API keys, tokens, private keys, and similar secrets).

### In CI

The `Secret Scan` workflow (`.github/workflows/secret-scan.yml`) runs gitleaks:

- on every pull request, and
- on a schedule (nightly), to catch secrets introduced by history rewrites or newly published leak databases.

**Any finding fails the workflow and blocks the PR.** If gitleaks reports a finding, remove the secret from your branch, rotate the credential immediately (assume it is compromised), and — if it is already in history — coordinate with a maintainer on history rewriting. Never add a real secret to `.gitleaks.toml` allowlists; only false-positive patterns belong there.

### Running locally

Install gitleaks (see the [gitleaks releases](https://github.com/gitleaks/gitleaks/releases)), then:

```bash
# Scan the full repository history
gitleaks detect --redact

# Scan only staged changes before committing
gitleaks protect --staged --redact
```

`--redact` masks any detected secret in the output so it is not echoed to your terminal or logs.

### Pre-push hook

To run the scan automatically before every push, enable the optional hook described in [Pre-push secret scanning hook](#pre-push-secret-scanning-hook-optional):

```bash
make setup-secret-scan-hook
```

---

## Changelog

[CHANGELOG.md](CHANGELOG.md) follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and is **generated automatically** by [release-please](https://github.com/googleapis/release-please) from conventional commit PR titles.

### Who and when

- **You do not normally edit `CHANGELOG.md` by hand.** release-please opens (and keeps updating) a release PR that accumulates entries from merged PR titles, bumps versions, and updates `CHANGELOG.md` when a release is cut.
- Entries are derived from your **PR title**, so the title must follow [Conventional Commits](#commit-conventions) (e.g. `feat(stream): add top-up function`). `feat` → Added, `fix` → Fixed, `perf`/`refactor` → Changed, and `BREAKING CHANGE:` in the PR body → a breaking-change note.
- Internal-only changes (tests, CI, docs, typo fixes) are filtered out of the changelog automatically by the release-please configuration.
- **Manual entries are only for exceptional cases** — for example, a security fix that must not be described publicly before disclosure, or a change whose user-facing impact cannot be expressed by the PR title. In that case add the entry under `## [Unreleased]` in the matching section and note why in the PR description.

### Format (for manual entries only)

Add entries under `## [Unreleased]`, in the matching section (create it if absent):

| Section | Use for |
|---|---|
| `### Added` | New functions, events, error codes, or features |
| `### Changed` | Changes to existing behavior or interfaces |
| `### Fixed` | Bug fixes |
| `### Security` | Vulnerability fixes or hardening |
| `### Removed` | Removed functions or features |

Prefix each entry with the issue ID when there is one:

```markdown
### Fixed

- SEC-04: `initialize` now rejects a second call on an already-initialised token.
```

### Releases

Releases are cut by merging the release-please PR. release-please bumps the version (Semantic Versioning), updates `CHANGELOG.md`, and creates the matching `vX.Y.Z` tag and GitHub release. Maintainers do not rename `[Unreleased]` or tag releases by hand.

---

## SDK Bindings

The public contract interface is committed as a machine-readable spec at [`contracts/stream/interface.json`](contracts/stream/interface.json). SDK bindings (TypeScript, Rust, and other client stubs) are **generated** from that spec — never edit generated binding files by hand.

### Regenerating bindings

After any change to the contract's public interface (entry points, argument types, return types, or events), regenerate the bindings and commit the result in the same PR:

```bash
make bindings        # regenerate SDK bindings from contracts/stream/interface.json
```

The underlying script is `scripts/check-interface.sh`, which can also be invoked directly:

```bash
./scripts/check-interface.sh --generate   # regenerate bindings
./scripts/check-interface.sh --check      # verify committed bindings match the spec
```

Review the diff before committing. A binding change means the client-facing API changed — update `docs/api-reference.md` and add a `CHANGELOG.md` entry in the same PR.

### Drift check in CI

CI runs `scripts/check-interface.sh --check`, which regenerates the bindings from `contracts/stream/interface.json` and diffs them against the committed files. **If the committed bindings drift from the spec, the build fails.** To fix a failing drift check:

1. Run `make bindings` locally.
2. Commit the regenerated binding files.
3. Push — CI will re-run the check.

If `interface.json` itself is out of date relative to the contract source, update the spec first (see `scripts/check-interface.sh` for the extraction step), then regenerate the bindings.

---

## Testing Requirements

### Where tests live

Each contract has a `test.rs` module gated with `#[cfg(test)]`. Tests use the Soroban SDK test utilities (`Env::default()`, `mock_all_auths()`, ledger time manipulation) — no external network required.

### What must be tested

- Every new public contract function needs at least one happy-path test
- Every new error condition (`assert!`, `panic!`) needs a `#[should_panic(expected = "...")]` test that matches the exact error code (e.g. `"E001"`)
- Edge cases that are explicitly called out in comments (overflow, boundary timestamps, status transitions) must have dedicated tests
- Reentrancy guards must be tested by manually setting `stream.locked = true` via `env.as_contract(...)` before calling `withdraw`

### Test structure conventions

```rust
#[test]
fn test_<what_is_being_tested>() {
    // Arrange
    let (env, client) = setup();
    // ... set up actors and state

    // Act
    // ... call the function under test

    // Assert
    assert_eq!(...);
}
```

Use the shared `setup()` and `setup_token()` helpers defined at the top of `test.rs` rather than duplicating boilerplate.

### Running tests

```bash
make test          # run all tests
cargo test <name>  # run a single test by name
```

### Coverage

Coverage is measured with [`cargo-llvm-cov`](https://github.com/taiki-e/cargo-llvm-cov) (compatible with Soroban/`no_std` crates) and reported by the `Coverage` workflow (`.github/workflows/coverage.yml`), which uploads `lcov.info` as a CI artifact and to Codecov.

```bash
cargo install cargo-llvm-cov
make coverage      # print a per-file coverage summary
```

Target baseline: **>90% line coverage** for `contracts/stream` and `contracts/token`. New code should not lower coverage.

#### Codecov coverage gates (enforced in CI)

A `codecov.yml` file at the repository root configures two enforced coverage gates. Both are reported as **required status checks** on every PR, and CI fails if either one regresses:

| Gate | Scope | Threshold | Behaviour on regression |
|---|---|---|---|
| `project` | Whole repository | **90% line coverage floor** | Fails the PR — coverage may not drop below the floor |
| `patch` | New and changed lines | **80% patch coverage** | Fails the PR — new code must be tested |

The project gate uses a `target: 90%` with `threshold: 0%`, so any drop below the floor fails the check. The patch gate uses `target: 80%` with a small tolerance for generated or hard-to-test lines.

##### Per-flag targets

Coverage is uploaded with separate flags so each contract is gated independently:

| Flag | Paths | Project target |
|---|---|---|
| `stream` | `contracts/stream/` | 90% |
| `token` | `contracts/token/` | 90% |

Each flag produces its own status check (`codecov/project/stream`, `codecov/project/token`, and the combined `codecov/project`). A regression in either contract fails its flag check, which fails the PR. This keeps a well-covered contract from masking a drop in another.

##### What this means for contributors

- Every PR must keep the **overall project coverage at or above 90%** and have at least **80% of its new and changed lines** covered by tests.
- Codecov posts the status checks automatically once the `Coverage` workflow finishes. Wait for them to turn green before requesting review.
- If your PR intentionally adds code that cannot be unit-tested (e.g., event-emission helpers, dead-code stubs, or wasm-only paths), document the gap in the PR description so reviewers can verify the `codecov.yml` ignore list or approve the exception.

##### Verifying coverage locally before pushing

Run the same measurement the CI workflow uses, then check the summary against the floors above:

```bash
cargo install cargo-llvm-cov   # one-time install
make coverage                  # per-file summary for the whole workspace
```

To check a single contract against its flag target:

```bash
cargo llvm-cov --package paystream-stream --summary-only
cargo llvm-cov --package paystream-token  --summary-only
```

If a file you touched shows a lower percentage than before, add tests before opening the PR — the `patch` gate will otherwise fail on the changed lines.

### Mutation testing

[`cargo-mutants`](https://mutants.rs) checks that tests actually assert on behaviour, not just execute code.

```bash
cargo install cargo-mutants
make mutation-test # runs cargo mutants on the stream contract
```

Each surviving mutant must either be killed by a new test or documented as acceptable (e.g. equivalent mutations, or event/log-only code) in the PR that introduces it.

### Snapshot files

Test snapshots in `test_snapshots/` are generated automatically by the SDK. Commit them alongside the test that produces them. If a snapshot changes unexpectedly, investigate before updating it — an unexpected snapshot diff often indicates a behaviour regression.

#### Updating event snapshots

Event payload snapshots live in `contracts/stream/test_snapshots/events/` and are generated by the tests in `mod events` inside `test.rs`. They capture the exact topic and data layout of every event emitted by the contract.

To regenerate all event snapshots after an intentional schema change:

```bash
SOROBAN_TEST_SNAPSHOTS=update cargo test --package paystream-stream events::
```

To regenerate a single snapshot (e.g. after changing `stream_created`):

```bash
SOROBAN_TEST_SNAPSHOTS=update cargo test --package paystream-stream events::test_event_stream_created
```

Always review the diff of regenerated snapshot files before committing. A snapshot change means the on-chain event schema changed — indexers and off-chain consumers must be updated in the same PR.

### Updating Snapshots

PayStream uses the Soroban SDK's built-in snapshot testing (not `insta`), so the project equivalent of `INSTA_UPDATE=unseen cargo test` is the `SOROBAN_TEST_SNAPSHOTS` variable. Snapshot JSON files live in:

- [`contracts/stream/test_snapshots/`](contracts/stream/test_snapshots/)
- [`contracts/token/test_snapshots/`](contracts/token/test_snapshots/)

Regenerate snapshots for the whole workspace or one package:

```bash
SOROBAN_TEST_SNAPSHOTS=update cargo test
SOROBAN_TEST_SNAPSHOTS=update cargo test --package paystream-stream
```

Then review with `git diff -- '*/test_snapshots/*'` before committing.

**Expected (intentional) changes** — update the snapshot and commit it in the same PR:
- You changed an event topic/payload, storage layout, error code, or return value on purpose.
- You added a new test (new snapshot file) or renamed one.
- You bumped `soroban-sdk`, which can change snapshot metadata.

**Unexpected changes (likely a regression)** — do not regenerate; fix the code:
- The diff touches tests or contracts unrelated to your change.
- Balances, amounts, ledger entries, or event data changed when you only refactored.
- Snapshot files were deleted without the corresponding test being removed.

If in doubt, mention the snapshot diff in your PR description so reviewers can confirm it is intentional.

---

## Writing Fuzz Targets

Fuzz targets live in the `paystream-stream-fuzz` package at `contracts/stream/fuzz/` (listed in the root `Cargo.toml` workspace `members`). They use
[proptest](https://docs.rs/proptest) to generate randomized inputs and assert invariants.

### Structure

```
contracts/stream/fuzz/
├── Cargo.toml              # package manifest; one [[bin]] entry per target
└── src/
    ├── fuzz_claimable.rs
    ├── fuzz_create_stream.rs
    └── fuzz_withdraw.rs
```

Each target is a binary with an empty `main()` and a `proptest!` block of `#[test]` properties. The package depends on
`paystream-stream` with the `testutils` feature so targets can call internal storage helpers and use `Env::default()`.

### Adding a new target

1. Create `contracts/stream/fuzz/src/fuzz_<name>.rs`:

   ```rust
   // SPDX-License-Identifier: Apache-2.0

   use proptest::prelude::*;

   proptest! {
       #![proptest_config(ProptestConfig::with_cases(1_000_000))]

       #[test]
       fn prop_example(a in 0i128..1_000_000, b in 0i128..1_000_000) {
           // Replace with a real contract invariant
           prop_assert!(a.checked_add(b).is_some());
       }
   }

   fn main() {}
   ```

2. Register it in `contracts/stream/fuzz/Cargo.toml`:

   ```toml
   [[bin]]
   name = "fuzz_<name>"
   path = "src/fuzz_<name>.rs"
   ```

### Running locally

```bash
cargo test --package paystream-stream-fuzz --bin fuzz_<name>
# Fewer cases for a quick check:
PROPTEST_CASES=1000 cargo test --package paystream-stream-fuzz --bin fuzz_<name>
```

### Updating CI

Add a step to `.github/workflows/fuzz.yml`:

```yaml
      - name: Run proptest fuzz (1 000 000 iterations) — <name>
        run: cargo test --package paystream-stream-fuzz --bin fuzz_<name>
```

### References

- [proptest book](https://proptest-rs.github.io/proptest/)
- [cargo-fuzz / Rust Fuzz Book](https://rust-fuzz.github.io/book/cargo-fuzz.html)

---

## Code Review Expectations

### For authors

- Respond to review comments within two business days
- If you disagree with a suggestion, explain your reasoning — don't just dismiss it
- Mark conversations as resolved only after addressing them (or reaching agreement to leave them as-is)
- Keep the PR up to date with `main`; rebase rather than merge to keep history linear

### For reviewers

- Review within two business days of being assigned
- Distinguish between blocking issues and non-blocking suggestions — prefix non-blocking comments with `nit:` or `suggestion:`
- Focus on correctness, security, and maintainability; style issues are handled by `clippy` and `rustfmt` automatically
- When reviewing contract code, pay particular attention to:
  - Authorization checks (`require_auth` present and in the right place)
  - Arithmetic overflow paths
  - Status transition correctness (`Active → Paused → Active`, `Active → Cancelled`, etc.)
  - Event emission for every state change
  - Reentrancy safety around cross-contract token transfers

### Security-sensitive changes

Any change to `withdraw`, `cancel_stream`, token transfer logic, or the reentrancy guard requires sign-off from a maintainer with contract security experience before merge. Tag such PRs with the `security` label.

---

## Release Process

Releases follow a formal checklist to ensure all requirements are met before deploying to production. Use the [Release Checklist issue template](.github/ISSUE_TEMPLATE/release.md) to track release progress.

### Creating a Release

1. Open a new issue using the "Release Checklist" template
2. Replace `{VERSION}` with the actual version number (e.g., v1.2.3)
3. Complete all items in the pre-release checklist:
   - SC-01 (Reentrancy Guard) verification
   - All tests pass (unit, integration, linting, formatting, deny)
   - Audit status (if applicable)
   - Testnet deployment verification
4. Complete all release steps:
   - Merge the release-please PR (it updates `CHANGELOG.md`, bumps the version, and creates the `vX.Y.Z` tag and GitHub release)
   - Verify the generated changelog and version bump
   - Deploy to mainnet (if applicable)

### Release Checklist Items

The release template includes checks for:
- **SC-01 Verification**: Reentrancy guard analysis and documentation
- **Testing**: Unit tests, integration tests, linting, formatting, deny checks
- **Audit Status**: External audit completion and findings addressed
- **Testnet Deployment**: Contract deployed and verified on testnet
- **Documentation**: CHANGELOG update, version bump, API docs
- **Git Operations**: Tag creation and push
- **GitHub Release**: Release creation with notes and deployment hashes
- **Post-Release**: Mainnet deployment, announcements

See the [Release Checklist template](.github/ISSUE_TEMPLATE/release.md) for the complete checklist.

---

## Glossary

See [docs/glossary.md](docs/glossary.md) for the full glossary of Soroban and PayStream terms.

| Term | Meaning |
|---|---|
| Stream | A salary stream from employer to employee |
| Deposit | Funds locked by employer at stream creation |
| Rate | Tokens released per second to the employee (`rate_per_second`) |
| Claimable | Tokens earned but not yet withdrawn |
| Stop time | Optional hard end timestamp; `0` means indefinite |
| Exhausted | Stream status when the full deposit has been withdrawn |
| SEP-41 | Stellar token interface standard (equivalent to ERC-20) |
| SAC | Stellar Asset Contract — a SEP-41 wrapper for native Stellar assets |

---

## License

Apache 2.0 — contributions are licensed under the same terms as the project.
