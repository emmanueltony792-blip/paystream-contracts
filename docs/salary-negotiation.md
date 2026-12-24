# Salary Negotiation / Rate Update Requests (PROD-58)

PayStream supports an on-chain salary negotiation flow that lets employees request
a rate change without giving them unilateral power to alter the stream. The employer
retains full control: they can accept or reject any pending request.

## Flow overview

```
Employee                    Contract                    Employer
   |                           |                           |
   |-- request_rate_update --> |                           |
   |   (stream_id,             | -- rate_req event ------> |
   |    requested_rate,        |   (off-chain indexer      |
   |    optional message)      |    notifies employer)     |
   |                           |                           |
   |                           | <-- accept_rate_request --|
   |                           |   OR reject_rate_request  |
   |                           |                           |
   |   rate_acc / rate_rej     |                           |
   |   event emitted           |                           |
```

## On-chain data type

```rust
pub struct RateRequest {
    pub stream_id: u64,
    pub requested_rate: i128,
    pub requested_at: u64,
    pub message: Option<soroban_sdk::String>,
}
```

Stored under `DataKey::PendingRateRequest(stream_id)`. Only one pending request per
stream is allowed; submitting a new request overwrites the previous one.

## Entrypoints

### `request_rate_update`

```
request_rate_update(employee, stream_id, requested_rate, message) -> Result<(), Error>
```

- `employee` — must be the stream's current employee (requires auth)
- `stream_id` — the stream to request a rate change on
- `requested_rate` — desired rate per second (must be > 0 and within the valid range)
- `message` — optional justification (e.g. "Completed Q4 targets — requesting 15% raise")

Preconditions:
- Stream must exist and be Active.
- Caller must be the stream's `employee` field.
- `requested_rate` must pass the same validation as `create_stream`.

Emits: `rate_req` event (`["v1", "rate_req", stream_id]`, data: `requested_rate`).

### `accept_rate_request`

```
accept_rate_request(employer, stream_id) -> Result<(), Error>
```

- `employer` — must be the stream's employer (requires auth)
- `stream_id` — stream with a pending request

Preconditions:
- A pending `RateRequest` must exist for `stream_id`.

Effects:
1. Banks the accrued tokens at the old rate into `pending_accrual`.
2. Resets `last_withdraw_time` to now.
3. Updates `rate_per_second` to `requested_rate`.
4. Removes the `PendingRateRequest` entry.

Emits:
- `rate_acc` event (`["v1", "rate_acc", stream_id]`, data: `[old_rate, new_rate]`)
- `rate_upd` event (the standard rate-change event for indexers)

### `reject_rate_request`

```
reject_rate_request(employer, stream_id) -> Result<(), Error>
```

- `employer` — must be the stream's employer (requires auth)
- `stream_id` — stream with a pending request

Effects:
- Removes the `PendingRateRequest` entry.
- Stream rate is unchanged.

Emits: `rate_rej` event (`["v1", "rate_rej", stream_id]`, data: `()`).

### `get_rate_request`

```
get_rate_request(stream_id) -> Option<RateRequest>
```

Returns the current pending rate request for `stream_id`, or `None` if none exists.
Read-only; no authentication required.

## History of requests and changes

All rate changes — whether accepted via `accept_rate_request` or applied directly by
the employer via `update_rate` — emit a `rate_upd` event. Accepted negotiations also
emit `rate_acc` immediately before `rate_upd`, so the full audit trail is:

| Action | Events emitted |
|--------|----------------|
| Employee requests a rate change | `rate_req` |
| Employer accepts the request | `rate_acc` + `rate_upd` |
| Employer rejects the request | `rate_rej` |
| Employer directly changes rate (no negotiation) | `rate_upd` only |

Indexers can reconstruct the full history by replaying these events in ledger order.

## UI guidance

### Employee dashboard

- Show a **"Request rate change"** button on Active streams in the employee tab.
- Pre-fill the current rate; let the employee enter a new rate and optional message.
- After submission, show the pending request in a status banner: "Rate change request
  pending employer review (requested: X.XX/s)".
- When `rate_rej` is received, show a dismissible notice: "Your rate change request was
  declined by your employer."
- When `rate_acc` is received, update the displayed rate and show a success notice.

### Employer dashboard

- Show a **"Pending requests"** badge on streams with a `PendingRateRequest`.
- In the stream detail panel, show the requested rate, submission timestamp, and any
  employee message.
- Provide **Accept** and **Reject** buttons. Accept calls `accept_rate_request`; Reject
  calls `reject_rate_request`.

## Security notes

- Only the stream's current `employee` field can submit a request; receipt holders who
  acquired the receipt via `transfer_receipt` cannot submit rate requests (they are not
  the original employee).
- The employer has sole authority to accept or reject; there is no on-chain timeout that
  auto-accepts a request.
- One pending request per stream: submitting a second request overwrites the first. The
  `rate_req` event for the new request is emitted and the old one is silently superseded.
  Employers should check the pending request before acting on the event.
