# ADR-006: Public Stream Explorer with Privacy Controls

- **Status:** Accepted
- **Date:** 2024-12-22
- **Issue:** #616 (PROD-56)
- **Deciders:** Smart Contract Team
- **Related:** docs/dashboard-data-model.md, docs/events-schema.md

## Context

PayStream contracts emit aggregate data (total streams, locked deposits,
withdrawn amounts, active stream count) that is useful for transparency and
protocol health monitoring. Potential integrators, researchers, and the broader
Stellar community benefit from a public read-only view of protocol activity
without exposing any individual stream's private salary details.

At the same time, employers — particularly larger organisations — may have
legitimate confidentiality requirements. A hospital, law firm, or government
contractor may be prohibited by contract or regulation from disclosing that it
has a payroll relationship with a specific counterparty.

The challenge is providing useful protocol-level transparency while respecting
per-employer privacy preferences.

## Decision

Implement a two-layer public explorer:

1. **Aggregate stats endpoint** (`emit_platform_stats`) already emits
   protocol-wide totals (total streams, total locked, total withdrawn, active
   streams) as a versioned event. The explorer reads this event and the
   corresponding on-chain view functions. No per-stream data is surfaced.

2. **Per-employer opt-out flag** (`DataKey::ExplorerPrivate(Address)`): an
   employer may call `set_explorer_private(employer, nonce, private: bool)` to
   exclude their streams from the public stream list. The flag defaults to
   `false` (opt-in public). When `true`, the employer's streams are omitted from
   any paginated public listing but aggregate totals always include all streams
   for protocol accuracy.

3. **Caching and CDN**: the explorer frontend reads aggregate stats from a
   cached backend (TTL 60 s) backed by an indexer that ingests `p_stats` events.
   Per-stream reads are served from the same indexer with privacy filtering
   applied server-side. No CDN caching is applied to per-employer queries.

4. **Decision record**: this ADR is the authoritative decision record (satisfies
   the "Decision recorded" acceptance criterion).

## Alternatives Considered

### 1. No opt-out (fully public)

Publish all stream metadata publicly. Simple to implement, maximises
transparency.

- **Pros:** No complexity, full transparency.
- **Cons:** Violates the privacy requirements of employers bound by
  confidentiality obligations. Prevents adoption in regulated industries.
  **Rejected.**

### 2. Opt-in public (invert the default)

Employer streams are private by default; employers must actively opt in to
appear in the public explorer.

- **Pros:** More conservative privacy default.
- **Cons:** Reduces explorer utility at launch (most streams would be hidden);
  the protocol benefits from transparency as a trust signal. The opt-out model
  balances these concerns. **Rejected** as the default; kept as the behaviour
  behind the `private` flag.

### 3. Aggregate-only explorer (no per-stream listing)

Publish only protocol-wide totals; never list individual employer streams.

- **Pros:** Simplest privacy model; no opt-out mechanism needed.
- **Cons:** Reduces explorer utility for transparency use cases. Aggregate-only
  is the minimum; a per-employer opt-out listing adds value without exposing
  private data. **Retained as the aggregate layer** but augmented with the
  opt-out listing.

## Consequences

- **Positive:** Employers with confidentiality obligations can exclude their
  streams from the public listing without losing functionality. Protocol-level
  transparency is preserved through always-accurate aggregate stats.
- **Positive:** The design satisfies the dependency on BE-01 (aggregate stats
  event already implemented via `emit_platform_stats` / `p_stats`).
- **Negative:** The `ExplorerPrivate` flag adds one persistent storage key per
  opted-out employer. Cost is negligible given the small expected number of
  opted-out employers.
- **Negative:** Indexers must respect the privacy flag server-side; a naive
  indexer that publishes all streams ignores the flag. This is documented in the
  integration guide.

## Privacy Controls Implementation

The on-chain component is minimal by design: a single boolean flag per employer.
The enforcement is off-chain (indexer and API layer).

```
set_explorer_private(employer: Address, nonce: u64, private: bool)
get_explorer_private(employer: Address) -> bool
```

Aggregate stats (always public, unaffected by the flag):

```
emit_platform_stats() -> (total_streams, total_deposit_locked, total_withdrawn, active_streams)
```

A `ExplorerPrivacyChanged` event (`["v1", "exp_priv", employer]`, data: `bool`)
is emitted when the flag changes so the indexer can update its privacy filter
without a full re-scan.

## Follow-ups

- Implement `set_explorer_private` / `get_explorer_private` entrypoints in
  the stream contract (depends on this ADR).
- Update the indexer to respect the `ExplorerPrivate` flag on the public
  stream listing endpoint.
- Implement the public explorer frontend (separate FE issue).
- Document the privacy model in `docs/integration-guide.md`.
