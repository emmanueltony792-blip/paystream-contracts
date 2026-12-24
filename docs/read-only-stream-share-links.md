# Read-Only Stream Share Link (PROD-55)

**Issue:** #615  
**Status:** Product/API spec

## Problem

Employees and employers often need to share a stream's status with a third party (support, auditor, accountant) without exposing wallet controls. This spec defines a read-only share link that renders a snapshot of public stream state and never enables signing or mutations.

## Goals

- Share a URL that shows stream state (status, employee/employer, token, deposit/withdrawn/claimable, rate, times) read-only.
- Work without requiring the viewer to connect a wallet.
- Allow revocation/expiry so a shared link can be disabled later.
- Clearly label data freshness and source (network + contract).

## URL format

```text
/share/{network}/{contract_id}/{stream_id}?v=1&sig=<base64url>
```

- `network`: `testnet` or `mainnet` (must match dashboard config).
- `contract_id`: stream contract address (`C...`).
- `stream_id`: u64 stream ID.
- `v`: payload schema version (currently 1).
- `sig`: HMAC-SHA256 signature over canonical payload below (base64url, no padding).

Canonical payload:

```text
v=1|network=<network>|contract=<contract_id>|stream_id=<stream_id>|expires_at=<unix_seconds|0>|nonce=<random_hex>
```

- `expires_at=0` means no expiration (only allowed for links with an explicit revocation key stored server-side).
- `nonce` prevents link guessing/replay if a link is revoked without changing other fields.

## What is shown

- Stream ID, status, employer/employee addresses (short + copy full), token address (short + copy full).
- Deposit, withdrawn, claimable, remaining (base units + optional configured decimal display).
- Rate per second, start/stop/last-withdraw times, low-balance threshold.
- Contract/network context and `last_refreshed_at`.
- If status/history is available from indexer: last 10 events (read-only).

Explicitly **not shown**: signing UI, withdraw/cancel/top-up/pause buttons, private notes, email/phone, webhook secrets.

## Freshness / data source

- Page performs a read-only simulated `get_stream` + `claimable` call using a public source account configured by the dashboard/indexer (no viewer wallet).
- If the public RPC source is unavailable, show the last indexed snapshot with a stale banner and timestamp.
- Never present cached values as live; label `Live` vs `Snapshot @ <timestamp>`.

## Link management (optional management plane)

When links are issued from the employer/employee dashboard, store:

| Field | Purpose |
|---|---|
| `id` / `nonce` | Unique link identifier |
| `stream_id`, `network`, `contract_id` | Target |
| `created_by` | Issuer address (for audit) |
| `expires_at` | Expiry (0 = no expiry) |
| `revoked_at` | Nullable revocation |
| `signature` | HMAC used in URL |

Endpoints (if backend enabled):

| Method | Path | Purpose |
|---|---|---|
| `POST` | `/v1/share-links` | Create signed share link |
| `GET` | `/v1/share-links` | List links created by caller |
| `POST` | `/v1/share-links/{id}/revoke` | Revoke link |

A deployment may generate links client-side with a server-held signing key only when it can enforce expiry/revocation; otherwise use the management plane.

## Security rules

- Signature is mandatory; unsigned links are rejected with a clear "invalid/expired link" state.
- Validate `network`, `contract_id`, and `stream_id` from the URL against deployment config before any read.
- Read-only mode is structural: the share page uses a separate component tree that contains no wallet SDK import or transaction buttons.
- Short addresses are for display only; full addresses copied to clipboard are public on-chain identifiers.
- Respect expiry/revocation on every page load (not just link creation).
- Do not index share pages (`robots: noindex`) unless explicitly configured for public transparency.

## UX states

- `Loading` ? skeleton stream card.
- `Live` ? values from RPC simulation with `refreshed at` time.
- `Snapshot` ? values from indexer with stale banner.
- `Invalid/Expired/Revoked` ? no stream data, generic message, CTA to requester.

## Acceptance mapping

- Read-only share link format + validation: yes.
- No wallet/signing UI and explicit data-source labeling: yes.
- Expiry/revocation and invalid states defined: yes.
