#!/usr/bin/env bash
# SPDX-License-Identifier: Apache-2.0
#
# import-payroll-csv.sh — import a payroll CSV and create streams in batches
#
# Reads a payroll CSV, validates every row client-side, maps each row to a
# StreamParams entry, chunks the entries into batches of at most MAX_BATCH_SIZE
# (50, the contract limit) and submits each batch with
# `create_streams_batch`.
#
# Usage:
#   ./scripts/import-payroll-csv.sh <payroll.csv> [options]
#
# Options:
#   --contract <id>      stream contract ID (default: $STREAM_CONTRACT_ID)
#   --employer <addr>    employer address (default: $EMPLOYER_ADDRESS)
#   --source <account>   Stellar CLI source account (default: $STELLAR_ACCOUNT)
#   --network <name>     Stellar network (default: $STELLAR_NETWORK or testnet)
#   --batch-size <n>     rows per batch, 1..50 (default: 50)
#   --dry-run            validate and print the batch preview, submit nothing
#   --yes                skip the confirmation prompt
#   -h, --help           show this help
#
# CSV columns (header row required, order-independent):
#   employee,token,deposit,rate_per_second,stop_time[,cliff_time][,max_withdrawable]
#
# Example:
#   ./scripts/import-payroll-csv.sh payroll.csv --contract C... --employer G... --dry-run

set -euo pipefail

MAX_BATCH_SIZE=50

CONTRACT_ID="${STREAM_CONTRACT_ID:-}"
EMPLOYER="${EMPLOYER_ADDRESS:-}"
SOURCE="${STELLAR_ACCOUNT:-}"
NETWORK="${STELLAR_NETWORK:-testnet}"
BATCH_SIZE="$MAX_BATCH_SIZE"
DRY_RUN=0
ASSUME_YES=0
CSV=""

log() { echo "[import-payroll-csv] $*" >&2; }
fail() { echo "[import-payroll-csv] ERROR: $*" >&2; exit 1; }

usage() {
    sed -n '3,30p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --contract)
            [[ $# -ge 2 ]] || fail "--contract needs a value"
            CONTRACT_ID="$2"; shift 2 ;;
        --employer)
            [[ $# -ge 2 ]] || fail "--employer needs a value"
            EMPLOYER="$2"; shift 2 ;;
        --source)
            [[ $# -ge 2 ]] || fail "--source needs a value"
            SOURCE="$2"; shift 2 ;;
        --network)
            [[ $# -ge 2 ]] || fail "--network needs a value"
            NETWORK="$2"; shift 2 ;;
        --batch-size)
            [[ $# -ge 2 ]] || fail "--batch-size needs a value"
            BATCH_SIZE="$2"; shift 2 ;;
        --dry-run)
            DRY_RUN=1; shift ;;
        --yes|-y)
            ASSUME_YES=1; shift ;;
        -h|--help)
            usage; exit 0 ;;
        -*)
            fail "unknown option: $1" ;;
        *)
            [[ -z "$CSV" ]] || fail "unexpected argument: $1"
            CSV="$1"; shift ;;
    esac
done

[[ -n "$CSV" ]] || fail "a payroll CSV path is required"
[[ -f "$CSV" ]] || fail "CSV file not found: $CSV"
[[ "$BATCH_SIZE" =~ ^[0-9]+$ ]] || fail "--batch-size must be a positive number"
[[ "$BATCH_SIZE" -ge 1 ]] || fail "--batch-size must be at least 1"
if [[ "$BATCH_SIZE" -gt "$MAX_BATCH_SIZE" ]]; then
    log "batch size $BATCH_SIZE exceeds MAX_BATCH_SIZE ($MAX_BATCH_SIZE), using $MAX_BATCH_SIZE"
    BATCH_SIZE="$MAX_BATCH_SIZE"
fi

if [[ "$DRY_RUN" -eq 0 ]]; then
    [[ -n "$CONTRACT_ID" ]] || fail "a contract ID is required (--contract or STREAM_CONTRACT_ID)"
    [[ -n "$EMPLOYER" ]] || fail "an employer address is required (--employer or EMPLOYER_ADDRESS)"
    command -v stellar >/dev/null 2>&1 || fail "stellar CLI not found"
fi

# ---------------------------------------------------------------------------
# Parse + validate the CSV client-side, emitting one JSON object per valid row
# and one error line per invalid row. Output is tab-separated:
#   OK<TAB>row<TAB>json
#   ERR<TAB>row<TAB>message
# ---------------------------------------------------------------------------
PARSED=$(python3 - "$CSV" <<'PY'
import csv, json, re, sys

path = sys.argv[1]
ADDR_RE = re.compile(r"^[GC][A-Z2-7]{55}$")
INT_RE = re.compile(r"^-?[0-9]+$")

with open(path, newline="") as fh:
    reader = csv.DictReader(fh)
    if not reader.fieldnames:
        print("ERR\t0\tempty CSV (no header row)")
        sys.exit(0)
    fields = {(f or "").strip().lower() for f in reader.fieldnames}
    required = {"employee", "token", "deposit", "rate_per_second", "stop_time"}
    missing = sorted(required - fields)
    if missing:
        print("ERR\t0\tmissing required column(s): " + ", ".join(missing))
        sys.exit(0)

    for lineno, raw in enumerate(reader, start=2):
        row = {(k or "").strip().lower(): (v or "").strip() for k, v in raw.items()}
        errors = []

        employee = row.get("employee", "")
        token = row.get("token", "")
        if not ADDR_RE.match(employee):
            errors.append(f"invalid employee address '{employee}'")
        if not ADDR_RE.match(token):
            errors.append(f"invalid token address '{token}'")

        def as_int(name, default=None):
            value = row.get(name, "")
            if value == "":
                if default is not None:
                    return default
                errors.append(f"missing {name}")
                return 0
            if not INT_RE.match(value):
                errors.append(f"{name} must be an integer, got '{value}'")
                return 0
            return int(value)

        deposit = as_int("deposit")
        rate = as_int("rate_per_second")
        stop_time = as_int("stop_time")
        cliff_time = as_int("cliff_time", default=0)
        max_withdrawable = as_int("max_withdrawable", default=0)

        if deposit <= 0:
            errors.append("deposit must be > 0")
        if rate <= 0:
            errors.append("rate_per_second must be > 0")
        if stop_time < 0:
            errors.append("stop_time must be >= 0")
        if cliff_time < 0:
            errors.append("cliff_time must be >= 0")
        if cliff_time > 0 and stop_time > 0 and cliff_time > stop_time:
            errors.append("cliff_time must be <= stop_time")
        if max_withdrawable < 0:
            errors.append("max_withdrawable must be >= 0")

        if errors:
            print(f"ERR\t{lineno}\t" + "; ".join(errors))
            continue

        params = {
            "employee": employee,
            "token": token,
            "deposit": str(deposit),
            "rate_per_second": str(rate),
            "stop_time": str(stop_time),
            "cliff_time": str(cliff_time) if cliff_time > 0 else None,
            "max_withdrawable": str(max_withdrawable) if max_withdrawable > 0 else None,
        }
        print(f"OK\t{lineno}\t" + json.dumps(params))
PY
)

# ---------------------------------------------------------------------------
# Dry-run preview: per-row errors, then the batch plan.
# ---------------------------------------------------------------------------
VALID_ROWS=()
ERROR_COUNT=0
while IFS=$'\t' read -r status lineno payload; do
    [[ -n "$status" ]] || continue
    if [[ "$status" == "ERR" ]]; then
        ERROR_COUNT=$((ERROR_COUNT + 1))
        echo "row $lineno: ERROR: $payload" >&2
    else
        VALID_ROWS+=("$payload")
    fi
done <<< "$PARSED"

TOTAL=${#VALID_ROWS[@]}
if [[ "$TOTAL" -eq 0 ]]; then
    fail "no valid rows to import ($ERROR_COUNT row error(s))"
fi

BATCH_COUNT=$(( (TOTAL + BATCH_SIZE - 1) / BATCH_SIZE ))
echo "Valid rows: $TOTAL, invalid rows: $ERROR_COUNT, batches: $BATCH_COUNT (batch size $BATCH_SIZE)"

if [[ "$DRY_RUN" -eq 1 ]]; then
    for ((i = 0; i < TOTAL; i++)); do
        batch=$(( i / BATCH_SIZE + 1 ))
        echo "  batch $batch/$BATCH_COUNT: ${VALID_ROWS[$i]}"
    done
    echo "Dry run complete; nothing submitted."
    exit 0
fi

if [[ "$ASSUME_YES" -eq 0 ]]; then
    read -r -p "Submit $TOTAL stream(s) in $BATCH_COUNT batch(es)? (y/N): " CONFIRM
    [[ "${CONFIRM,,}" == "y" ]] || { echo "Cancelled."; exit 0; }
fi

# ---------------------------------------------------------------------------
# Submit each batch, reporting progress.
# ---------------------------------------------------------------------------
for ((b = 0; b < BATCH_COUNT; b++)); do
    start=$(( b * BATCH_SIZE ))
    end=$(( start + BATCH_SIZE ))
    [[ "$end" -gt "$TOTAL" ]] && end="$TOTAL"

    batch_json=$(python3 - "${VALID_ROWS[@]:$start:$((end - start))}" <<'PY'
import json, sys
print(json.dumps([json.loads(a) for a in sys.argv[1:]]))
PY
)

    echo "Submitting batch $((b + 1))/$BATCH_COUNT (rows $((start + 1))-$end)..."
    stellar contract invoke \
        --id "$CONTRACT_ID" \
        --source "$SOURCE" \
        --network "$NETWORK" \
        -- create_streams_batch --employer "$EMPLOYER" --params "$batch_json"
    echo "Batch $((b + 1))/$BATCH_COUNT done."
done

echo "Imported $TOTAL stream(s) in $BATCH_COUNT batch(es)."
