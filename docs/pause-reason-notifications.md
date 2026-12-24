# Pause Reason Notifications (PROD-59)

When an employer pauses a stream with an explicit reason, PayStream surfaces that reason
to the affected employee via the `pause_rsn` event and the stream's cold data. This
document describes the notification service's subscription model and the graceful
handling of empty/None reasons.

## On-chain design

The `Stream` struct carries `pause_reason: Option<soroban_sdk::String>` in its cold data
(`StreamColdData`). When `pause_stream` is called:

1. The reason (if provided) is persisted to cold storage under `DataKey::StreamCold(id)`.
2. The standard `status` event (`["v1", "status", stream_id]`, data: `Paused`) is always emitted.
3. When a reason is set, an additional `pause_rsn` event is emitted:
   - **Topic**: `["v1", "pause_rsn", <stream_id>]`
   - **Data**: `reason` (String)

When no reason is provided, only the `status` event is emitted — the `pause_rsn` event
is not emitted at all.

## Notification service subscription

The notification service already subscribes to the `status` event for stream lifecycle
changes. It should additionally subscribe to `pause_rsn` to enrich the pause
notification with the employer-supplied reason.

### Event matching

```
topic[0] == "v1"  AND  topic[1] == "pause_rsn"
```

Stream ID is `topic[2]`.

### Notification content

| Scenario | Notification text |
|----------|-------------------|
| `pause_rsn` event received with reason | "Your stream #{stream_id} has been paused.\n\nReason: {reason}" |
| `status == Paused` event received, no `pause_rsn` | "Your stream #{stream_id} has been paused." |

The service must handle both cases:

1. **With reason** — the `pause_rsn` event arrives immediately after the `status` event in
   the same transaction. The notification service should merge these into one notification
   that includes the reason.

2. **Without reason** — only the `status` event arrives. The service delivers a generic
   pause notification without any reason text.

### Deduplication

Pause events are deduplicated by `(tx_hash, event_index)` before delivery, so a replayed
ledger never produces a duplicate notification. The deduplication key includes both the
`status` event and the `pause_rsn` event when both are present.

### Resumption

When the stream is resumed (`status == Active` event), the `pause_reason` in cold storage
is cleared. The notification service should send a resume notification: "Your stream
#{stream_id} has been resumed and is now active."

## Dashboard integration

In the employee tab's stream table, a **Pause reason** column is visible for all streams.
When the stream is Paused and `pause_reason` is set, the column shows the reason text.
When the stream is not Paused, or `pause_reason` is null/empty, the column shows "—".

The reason is loaded from the `Stream` cold data returned by `get_stream`. No additional
RPC call is required.

## Empty / None handling

- **On-chain**: `pause_reason: Option<soroban_sdk::String>` — `None` means no reason was
  provided. The contract never stores an empty string as a reason; callers that wish to
  provide no reason should pass `None`.
- **Off-chain indexer**: treat `pause_reason: null` and `pause_reason: ""` as "no reason
  provided". Do not display either to the employee; use the generic message instead.
- **Dashboard**: render "—" in the Pause reason column when `pause_reason` is null,
  undefined, or the empty string.
- **Notification service**: omit the reason paragraph entirely from the notification text
  when `pause_reason` is null/empty. Never send "Reason: " with a blank value.

## Security / privacy notes

- Pause reasons are stored in persistent cold storage and are publicly readable via
  `get_stream`. Employers should not include confidential information (e.g. legal
  dispute details, PII) in the reason field.
- The reason is emitted in a contract event that is permanently recorded on the Stellar
  ledger and cannot be deleted.
