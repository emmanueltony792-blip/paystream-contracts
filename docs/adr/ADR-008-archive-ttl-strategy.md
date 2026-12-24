# ADR-008: Archive finished streams to temporary storage after 30 days

- **Status:** Accepted

## Context

[ADR-004](ADR-004-persistent-stream-storage.md) stores every stream in **persistent**
storage under `DataKey::Stream(id)` and extends its TTL on each access
(`TTL_THRESHOLD` = 6,307,200 ledgers ≈ 1 year → `TTL_EXTEND_TO` = 12,614,400 ledgers
≈ 2 years). That is right for live streams. A stream that is **Cancelled** or
**Exhausted** will never change again, yet its entries keep paying persistent rent
whenever they are touched, and the per-user indexes keep growing.

Soroban offers two relevant storage classes:

| Class | Rent | Behaviour when the TTL runs out |
|---|---|---|
| Persistent | Higher | Entry is *archived* by the network and can be **restored** by paying rent again; the data is never lost |
| Temporary | Lower | Entry is **permanently deleted**; there is no restore |

We need a policy that stops paying persistent rent for finished streams without
deleting data that employers, employees or auditors may still need.

## Decision

1. **Only finished streams are archived.** `archive_stream(employer, stream_id)`
   accepts streams whose status is `Cancelled` or `Exhausted` (E040 otherwise). Active
   and Paused streams can never be archived.
2. **30-day wait.** The ledger time of the terminal transition is recorded in
   `DataKey::StreamEndedAt(id)`. Archival is rejected with E043
   (`ERR_ARCHIVE_TOO_EARLY`) until `now >= ended_at + ARCHIVE_WAIT_PERIOD`
   (30 days, `30 × SECONDS_PER_DAY`). The window gives the employee time to claim,
   gives the employer time to dispute or reconcile, and gives indexers time to record
   the final state. `StreamEndedAt` is deliberately **not** TTL-extended.
3. **Move, don't copy.** Archival writes the `Stream` to temporary storage, removes
   the persistent entry, and emits the `archived` event. `get_stream` falls back to
   temporary storage, so an archived stream stays readable while its temporary entry lives.
4. **Indexes.** The SC-93 routine (`archive_stream_indexes`) moves the per-user and
   per-token stream-id lists to `*Archive` keys in temporary storage; queries read both
   locations, so callers see no difference ([storage-layout.md](../storage-layout.md)).
5. **Off-chain record is authoritative after archival.** The `created`, `cancelled`,
   `withdraw` and `archived` events plus the indexer's database are the durable
   history. After a temporary entry expires the stream is gone on-chain.
6. **TTL parameters.** Live streams keep ADR-004's `TTL_THRESHOLD` / `TTL_EXTEND_TO`
   (1 → 2 years). Archived entries must be given an explicit TTL so they outlive the
   indexer's polling window (see *Risks*); they are never extended after archival.

## Rent vs. TTL tradeoffs

| Option | Rent | Data safety | Verdict |
|---|---|---|---|
| Keep finished streams persistent and keep extending them | Highest, grows with every stream | Safest | Pays for data nobody reads |
| Stop extending and let the network archive them | None | Restorable, but restoring needs a user transaction and fee; timing is implicit | Unpredictable for indexers |
| **Archive to temporary after 30 days** | Low and bounded | On-chain copy deleted when the TTL ends; events/indexer are the record | **Chosen**: explicit, cheap, predictable |
| Delete immediately when the stream ends | Lowest | Poor | Breaks the claim/dispute window |

A longer temporary TTL costs rent in proportion and adds no guarantee, because the
event log is the durable record. A shorter one risks an indexer outage losing state.

## Risks and mitigations

| Risk | Mitigation |
|---|---|
| **Early archival**: archiving a stream that still has claimable funds, a pending refund, or an open dispute | Contract-enforced preconditions (terminal status, `StreamEndedAt` set, 30-day wait) rather than caller discretion; the employer must authorise; tests cover day 29 (rejected) and day 30 (accepted) and non-terminal streams |
| **Data loss** when a temporary entry expires (no restore possible) | Archival happens only after the funds are settled; the `archived` and earlier lifecycle events carry the history; indexers must persist events before the entry expires and alert on lag; operators should not archive before the indexer has caught up (see [operations-runbook.md](../operations-runbook.md)) |
| **Archived stream vanishes too quickly** if the temporary entry is written without an explicit TTL (the network default for temporary entries is very short) | `archive_stream` must extend the temporary entry's TTL explicitly to a documented value (≥ the indexer alert window, ~30 days is the target). Until that is verified, treat archived on-chain state as best-effort and read history from the indexer |
| **Index drift** between persistent and `*Archive` keys | Index readers merge both; archival of indexes is idempotent ([storage-layout.md](../storage-layout.md)) |
| **Griefing** by archiving at day 30 | Harmless: only the employer can archive, and everything is already settled |
| **Ledger time assumptions** (5 s/ledger) | TTL constants are in ledgers and documented beside the constants; revisit if ledger time changes |

## Consequences

- Rent for finished streams drops from "extended every touch for up to 2 years" to a
  short, bounded temporary lifetime.
- Behaviour at the end of a stream's life is explicit and testable instead of
  depending on implicit network archival.
- Integrators who need history beyond the temporary TTL must index events; on-chain
  state alone is not a long-term record.
- The temporary-entry TTL is a security-relevant parameter and must be reviewed with
  any change to `archive_stream`.
