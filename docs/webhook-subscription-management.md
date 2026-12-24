# Webhook Subscription Management (PROD-53)

**Issue:** #613  
**Status:** Product/UI spec (reference dashboard + API contract)

Companion to [webhook-relay-design.md](webhook-relay-design.md), which defines relay delivery/security. This document defines the employer-facing subscription management surface (UI + management API) so webhook registration can be implemented consistently.

## Goals

- Let an employer register HTTPS webhook endpoints for their own streams/events.
- Let an employer manage secret rotation, event filters, delivery health, and dead-letter replay.
- Keep the UX safe by default (HTTPS-only, masked secrets, explicit test/replay actions).

## Employer UI (reference dashboard)

Add a **Webhooks** section in the Employer area (`examples/dashboard`) with:

1. **Subscription list** (table/cards)
   - Columns: name, URL (host + masked path), status (`active`/`disabled`), event types, created, last delivery, failure count.
   - Row actions: `Edit`, `Rotate secret`, `Send test`, `Disable/Enable`, `Delete`.
2. **Create/Edit subscription drawer/modal**
   - Fields: `name`, `endpoint_url` (https), `event_types[]` (multi-select), optional `stream_ids[]` filter (empty = all employer streams), `enabled`.
   - Validation: HTTPS required; at least one event type; stream IDs must belong to connected employer.
   - On create, show the **signing secret once** with copy + "I saved this" confirmation.
3. **Delivery health panel** (per subscription)
   - Recent attempts (time, event type/id, status code, latency, error excerpt).
   - Dead letters list with `Replay` action and replay result.
4. **Empty/error states**
   - No subscriptions: CTA to add endpoint.
   - Disabled by failures: show reason (`410`, repeated failures) and recovery steps (fix endpoint, rotate secret, re-enable).

### Event type options (UI labels map to payload types)

- `stream.created`, `stream.withdrawn`, `stream.topped_up`, `stream.status_changed`, `stream.cancelled`, `stream.rate_updated`, `stream.low_balance`, `contract.paused`, `contract.unpaused`.

## Management API (v1)

All endpoints require authenticated employer identity (wallet signature/session) and authorize access to the employer's own subscriptions only.

| Method | Path | Purpose |
|---|---|---|
| `POST` | `/v1/webhooks/subscriptions` | Create subscription; returns secret once |
| `GET` | `/v1/webhooks/subscriptions` | List subscriptions for employer |
| `GET` | `/v1/webhooks/subscriptions/{id}` | Get subscription + health summary |
| `PATCH` | `/v1/webhooks/subscriptions/{id}` | Update name/url/events/stream filter/enabled |
| `POST` | `/v1/webhooks/subscriptions/{id}/rotate-secret` | Rotate signing secret; returns new secret once |
| `POST` | `/v1/webhooks/subscriptions/{id}/test` | Enqueue signed test event |
| `GET` | `/v1/webhooks/subscriptions/{id}/deliveries` | List recent delivery attempts |
| `GET` | `/v1/webhooks/subscriptions/{id}/dead-letters` | List dead letters |
| `POST` | `/v1/webhooks/subscriptions/{id}/dead-letters/{dlq_id}/replay` | Replay dead letter |
| `DELETE` | `/v1/webhooks/subscriptions/{id}` | Delete/retire subscription |

### Create request/response (example)

```json
{
  "name": "Payroll backend",
  "endpoint_url": "https://payroll.example.com/paystream/webhooks",
  "event_types": ["stream.withdrawn", "stream.low_balance", "stream.cancelled"],
  "stream_ids": [42],
  "enabled": true
}
```

```json
{
  "id": "whsub_123",
  "status": "active",
  "secret": "whsec_...shown_once...",
  "created_at": "2026-12-21T00:00:00Z"
}
```

## Data model (management plane)

- `webhook_subscriptions`: `id`, `employer`, `name`, `endpoint_url`, `secret_hash`, `event_types[]`, `stream_ids[]?`, `status`, `failure_count`, `last_delivery_at`, `created_at`, `updated_at`.
- `webhook_delivery_attempts` / `webhook_dead_letters`: as defined in relay design (delivery observability + replay).

## Security / UX rules

- HTTPS-only endpoints; reject private-network/localhost targets in production config.
- Secrets are write-once/read-never after creation; only rotation creates a new secret.
- Sign deliveries with HMAC (`Idempotency-Key` = event id) per relay design.
- Never display raw secrets after initial reveal; mask URLs/tokens in logs.
- All mutating actions require explicit user confirmation (delete/disable/rotate).

## Acceptance mapping

- Subscription registration + management UI/API defined: yes.
- Event filtering, secret lifecycle, test/delivery/dead-letter visibility: yes.
- Security constraints aligned with relay design: yes.
