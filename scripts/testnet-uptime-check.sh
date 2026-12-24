#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0

# testnet-uptime-check.sh: Synthetic uptime probe for the deployed testnet
# stream contract. Calls the read-only `version` entrypoint and alerts on
# RPC or contract errors.
#
# Usage:
#   ./scripts/testnet-uptime-check.sh
#
# Environment Variables:
#   STREAM_ID            - deployed stream contract ID (required)
#   NETWORK              - Stellar network (default: testnet)
#   SOROBAN_RPC_URL      - override RPC endpoint; uses network default if unset
#   ALERT_WEBHOOK_URL    - monitoring channel webhook (Slack/Discord-compatible);
#                          when unset the alert is only printed to stderr
#   ALERT_CHANNEL        - label included in the alert payload (default: ops)
#   CHECK_TIMEOUT_SECS   - per-probe timeout in seconds (default: 30)
#
# Exit codes:
#   0 - probe succeeded
#   1 - RPC or contract error (alert emitted)
#   2 - misconfiguration (missing STREAM_ID)

set -euo pipefail

NETWORK="${NETWORK:-testnet}"
ALERT_CHANNEL="${ALERT_CHANNEL:-ops}"
CHECK_TIMEOUT_SECS="${CHECK_TIMEOUT_SECS:-30}"

case "${NETWORK}" in
    testnet)
        RPC_URL="${SOROBAN_RPC_URL:-https://soroban-testnet.stellar.org}"
        ;;
    mainnet)
        RPC_URL="${SOROBAN_RPC_URL:-https://soroban-mainnet.stellar.org}"
        ;;
    local)
        RPC_URL="${SOROBAN_RPC_URL:-http://127.0.0.1:8000}"
        ;;
    *)
        RPC_URL="${SOROBAN_RPC_URL:-https://soroban-${NETWORK}.stellar.org}"
        ;;
esac

# Emit an alert to the monitoring channel (and always to stderr).
# Usage: alert <severity> <message>
alert() {
    local severity="$1"
    local message="$2"
    local payload
    payload=$(printf '{"channel":"%s","severity":"%s","network":"%s","contract":"%s","message":"%s"}' \
        "$ALERT_CHANNEL" "$severity" "$NETWORK" "${STREAM_ID:-unknown}" "$message")

    echo "[ALERT][${severity}] ${message}" >&2

    if [[ -n "${ALERT_WEBHOOK_URL:-}" ]]; then
        if ! curl -fsS -m 10 -X POST \
            -H 'Content-Type: application/json' \
            -d "$payload" \
            "$ALERT_WEBHOOK_URL" >/dev/null; then
            echo "[ALERT] failed to deliver alert to monitoring channel" >&2
        fi
    fi
}

if [[ -z "${STREAM_ID:-}" ]]; then
    echo "Usage: STREAM_ID=<CONTRACT_ID> $0" >&2
    echo "STREAM_ID is required." >&2
    exit 2
fi

# Probe the read-only `version` entrypoint with a bounded timeout.
set +e
OUTPUT=$(timeout "${CHECK_TIMEOUT_SECS}" stellar contract invoke \
    --id "$STREAM_ID" \
    --network "$NETWORK" \
    --rpc-url "$RPC_URL" \
    -- version 2>&1)
STATUS=$?
set -e

if [[ $STATUS -ne 0 ]]; then
    if [[ $STATUS -eq 124 ]]; then
        alert "critical" "testnet uptime probe timed out after ${CHECK_TIMEOUT_SECS}s (RPC: ${RPC_URL})"
    else
        alert "critical" "testnet uptime probe failed (exit ${STATUS}): $(echo "$OUTPUT" | tr '\n' ' ' | cut -c1-300)"
    fi
    exit 1
fi

# A successful invoke must return a numeric contract version.
if ! echo "$OUTPUT" | grep -Eq '^[0-9]+$'; then
    alert "critical" "testnet uptime probe returned unexpected output: $(echo "$OUTPUT" | tr '\n' ' ' | cut -c1-300)"
    exit 1
fi

echo "OK: ${NETWORK} contract ${STREAM_ID} responded with version ${OUTPUT}"
exit 0
