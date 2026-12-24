# Compliance / Tax Reporting Export (PROD-54)

**Issue:** #614  
**Status:** Product/API spec  
**Scope:** Employer export of payroll stream activity for accounting/tax workflows (CSV + printable report)

## Problem

Employers need auditable records of streamed compensation and refunds. Contract storage is current-state only; history is available from events and must be indexed. This spec defines a consistent export shape and UI so "export taxes/compliance data" behaves the same across reference dashboard, indexer/API implementations, and back-office tooling.

## Export types

| Export | Time range | Data source | Primary use |
|---|---|---|---|
| `payments.csv` | From/to ledger timestamp or ISO date | Indexed `created`, `withdraw`, `cancelled` events + one-time `get_stream` on `created` for token/employee | Payroll/accounting ledger |
| `contributions.csv` | From/to | Indexed `created` + `topup` events | Funding/deposit reconciliation |
| `refunds.csv` | From/to | Indexed `cancelled` (`refund_amount`) | Returned escrow reconciliation |
| `summary.pdf` | Period | Aggregated from the above records | Printable compliance summary |

> Amounts are `i128` base units serialized as **strings** in CSV/JSON. Token metadata/decimals are not guaranteed; decimals are an optional user setting and never modify the raw amount columns.

## `payments.csv` schema

```csv
event_id,timestamp,stream_id,employee,token,event_type,gross_amount_base_units,claimable_amount_base_units,refund_amount_base_units,status,ledger,tx_hash
0001234567890-2-0,2026-12-21T00:00:00Z,42,GEMP...,GTOK...,withdraw,1500000,1500000,0,settled,123456,abc...
```

Rules:
- One row per employee-relevant payment event: `withdraw` and the employee side of `cancelled` (`claimable_amount`).
- `refund_amount` is included for `cancelled` so accounting can separate employee payout vs employer refund.
- Rows include canonical `event_id` for audit traceability and dedupe.
- Timestamps are UTC; ledger timestamp is used (no client clock).

## `contributions.csv` schema

```csv
event_id,timestamp,stream_id,employer,employee,token,event_type,amount_base_units,ledger,tx_hash
...
```

- `created` amount is resolved from the `deposit` field via a one-time `get_stream` read at ingest (event does not carry deposit).
- `topup` uses event `amount`.

## `refunds.csv` schema

```csv
event_id,timestamp,stream_id,employer,token,refund_amount_base_units,ledger,tx_hash
...
```

## Summary report content (printable)

- Employer address, network, contract ID, report period (UTC), generated-at.
- Per-token totals: deposited, withdrawn to employees, refunded, net streamed.
- Counts by event type and by stream status changes.
- Notes/limitations: on-chain amounts are base units; timezone=UTC; history requires indexer completeness; no legal/tax advice.

## Employer UI

Add a **Reports / Export** panel to the employer dashboard:

- Date range selector (start/end) with max range configurable (default 1 year).
- Export format selector: `CSV` (payments/contributions/refunds) or `Printable summary (PDF)`.
- Optional token filter (defaults to all tokens for employer).
- Preview table (first 50 rows) before export.
- Audit banner: `Generated from on-chain events; verify with your tax advisor.`

## Export API (v1)

| Method | Path | Purpose |
|---|---|---|
| `GET` | `/v1/reports/payments.csv?employer=...&from=...&to=...&token=...` | Stream CSV response |
| `GET` | `/v1/reports/contributions.csv?...` | Stream CSV response |
| `GET` | `/v1/reports/refunds.csv?...` | Stream CSV response |
| `GET` | `/v1/reports/summary.pdf?...` | Printable PDF report |
| `GET` | `/v1/reports/preview?...&limit=50` | JSON preview rows + totals |

- Require authenticated employer identity; never allow arbitrary employer export.
- Include `Content-Disposition: attachment; filename=paystream-<type>-<from>-<to>.csv`.
- Add stable sort (`timestamp`, `event_id`) for reproducible exports.
- Include `X-PayStream-Indexer-Cursor` response header to report history completeness.

## Acceptance mapping

- CSV/printable export defined: yes.
- Tax/compliance data completeness documented (events, base units, UTC): yes.
- Security/auth boundaries and UI flow specified: yes.
