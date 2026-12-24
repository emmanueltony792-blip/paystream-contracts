#!/usr/bin/env bash
set -euo pipefail
NETWORK="testnet"
SOURCE="${STELLAR_SOURCE_ACCOUNT:-default}"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
HASH_FILE="${EXPECTED_HASHES_FILE:-$REPO_ROOT/deploy/expected-hashes.txt}"
WASM_DIR="$REPO_ROOT/target/wasm32-unknown-unknown/release"

if [[ ! -f "$HASH_FILE" ]]; then
  echo "ERROR: Expected hashes file not found: $HASH_FILE" >&2
  echo "Create it with '<artifact-name> <sha256>' entries before deploying." >&2
  exit 1
fi

# Look up the expected SHA256 for an artifact name in the hashes file.
expected_hash_for() {
  local artifact="$1"
  local hash
  hash="$(awk -v name="$artifact" '
    /^[[:space:]]*#/ { next }
    NF == 0 { next }
    $1 == name { print $2; exit }
  ' "$HASH_FILE")"
  if [[ -z "$hash" ]]; then
    echo "ERROR: No expected hash entry for '$artifact' in $HASH_FILE" >&2
    exit 1
  fi
  printf '%s' "$hash"
}

# Compute the SHA256 of a WASM file and verify it against the pinned hash.
verify_wasm_hash() {
  local artifact="$1"
  local wasm_path="$2"

  if [[ ! -f "$wasm_path" ]]; then
    echo "ERROR: WASM artifact not found: $wasm_path" >&2
    exit 1
  fi

  local expected actual
  expected="$(expected_hash_for "$artifact")"
  actual="$(sha256sum "$wasm_path" | awk '{print $1}')"

  if [[ "$actual" != "$expected" ]]; then
    echo "ERROR: SHA256 mismatch for $artifact" >&2
    echo "  File:     $wasm_path" >&2
    echo "  Expected: $expected" >&2
    echo "  Actual:   $actual" >&2
    echo "Aborting deployment. If this build is legitimate, update $HASH_FILE as part of the release process." >&2
    exit 1
  fi

  echo "Verified $artifact SHA256: $actual"
}

echo "Deploying PayStream contracts to Stellar testnet..."

TOKEN_WASM="$WASM_DIR/paystream_token.wasm"
STREAM_WASM="$WASM_DIR/paystream_stream.wasm"

verify_wasm_hash "paystream_token.wasm" "$TOKEN_WASM"
verify_wasm_hash "paystream_stream.wasm" "$STREAM_WASM"

TOKEN_ID=$(stellar contract deploy \
  --wasm "$TOKEN_WASM" \
  --source "$SOURCE" --network "$NETWORK")
echo "Token:  $TOKEN_ID"

STREAM_ID=$(stellar contract deploy \
  --wasm "$STREAM_WASM" \
  --source "$SOURCE" --network "$NETWORK")
echo "Stream: $STREAM_ID"

echo ""
echo "Save these for init-testnet.sh:"
echo "TOKEN_CONTRACT_ID=$TOKEN_ID"
echo "STREAM_CONTRACT_ID=$STREAM_ID"