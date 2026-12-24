#!/usr/bin/env bash
# OPS-18 / TOK-34 / OPS-47: Contract ABI/interface diff check.
#
# Generates a JSON interface spec from the compiled contract WASM using
# `stellar contract bindings` and diffs it against the committed baseline at
# contracts/<contract>/interface.json. Fails with a clear diff when the public
# interface (function signatures or event schemas) has changed.
#
# Supported contracts: stream (default), token.
#
# Usage:
#   scripts/check-interface.sh                       # verify stream interface + bindings
#   scripts/check-interface.sh --update              # regenerate the stream baseline
#   scripts/check-interface.sh --check-bindings      # verify stream SDK bindings only
#   scripts/check-interface.sh --contract token      # verify token interface
#   scripts/check-interface.sh --contract token --update
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

CONTRACT="stream"
UPDATE=0
CHECK_BINDINGS_ONLY=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --update)
      UPDATE=1
      shift
      ;;
    --check-bindings)
      CHECK_BINDINGS_ONLY=1
      shift
      ;;
    --contract)
      if [[ $# -lt 2 ]]; then
        echo "error: --contract requires a value (stream|token)" >&2
        exit 1
      fi
      CONTRACT="$2"
      shift 2
      ;;
    --contract=*)
      CONTRACT="${1#--contract=}"
      shift
      ;;
    *)
      echo "error: unknown argument '$1'" >&2
      echo "usage: scripts/check-interface.sh [--contract stream|token] [--update] [--check-bindings]" >&2
      exit 1
      ;;
  esac
done

case "${CONTRACT}" in
  stream)
    CONTRACT_DIR="${ROOT_DIR}/contracts/stream"
    WASM="${CONTRACT_DIR}/target/wasm32-unknown-unknown/release/stream_contract.wasm"
    BINDINGS_DIR="${CONTRACT_DIR}/bindings"
    HAS_BINDINGS=1
    ;;
  token)
    CONTRACT_DIR="${ROOT_DIR}/contracts/token"
    WASM="${CONTRACT_DIR}/target/wasm32-unknown-unknown/release/token_contract.wasm"
    BINDINGS_DIR=""
    HAS_BINDINGS=0
    ;;
  *)
    echo "error: unsupported contract '${CONTRACT}' (expected 'stream' or 'token')" >&2
    exit 1
    ;;
esac

BASELINE="${CONTRACT_DIR}/interface.json"
BASELINE_REL="contracts/${CONTRACT}/interface.json"
BINDINGS_REL="contracts/${CONTRACT}/bindings"
UPDATE_CMD="scripts/check-interface.sh --contract ${CONTRACT} --update"

if ! command -v stellar >/dev/null 2>&1; then
  echo "error: 'stellar' CLI not found; install the Stellar CLI to run the interface check" >&2
  exit 1
fi

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "${TMP_DIR}"' EXIT

check_bindings() {
  local contract="$1"
  local baseline="$2"
  local bindings_dir="$3"
  local out_dir="${TMP_DIR}/${contract}-bindings"

  if [[ ! -d "${bindings_dir}" ]]; then
    echo "note: no committed bindings for ${contract} at ${bindings_dir}; skipping bindings drift check"
    return 0
  fi

  mkdir -p "${out_dir}"
  stellar contract bindings typescript \
    --output-dir "${out_dir}/bindings" \
    --overwrite \
    < "${baseline}" >/dev/null

  if diff -ru "${bindings_dir}" "${out_dir}/bindings" >"${out_dir}/bindings-diff.txt"; then
    echo "SDK bindings match committed ${contract} interface.json."
    return 0
  fi

  echo "" >&2
  echo "========================================================================" >&2
  echo " SDK BINDINGS DRIFT DETECTED (${contract})" >&2
  echo "========================================================================" >&2
  echo "The committed SDK bindings at ${bindings_dir} do not match ${baseline}." >&2
  echo "" >&2
  cat "${out_dir}/bindings-diff.txt" >&2
  echo "" >&2
  echo "Regenerate bindings from the committed interface.json and commit the result." >&2
  exit 1
}

if [[ "${CHECK_BINDINGS_ONLY}" -eq 1 ]]; then
  if [[ "${HAS_BINDINGS}" -ne 1 ]]; then
    echo "error: contract '${CONTRACT}' has no committed SDK bindings to check" >&2
    exit 1
  fi
  if [[ ! -f "${BASELINE}" ]]; then
    echo "error: interface baseline not found at ${BASELINE}" >&2
    echo "       run '${UPDATE_CMD}' to create it" >&2
    exit 1
  fi
  check_bindings "${CONTRACT}" "${BASELINE}" "${BINDINGS_DIR}"
  exit 0
fi

if [[ ! -f "${WASM}" ]]; then
  echo "error: compiled WASM not found at ${WASM}" >&2
  echo "       build the contract first (e.g. 'cargo build --target wasm32-unknown-unknown --release' in ${CONTRACT_DIR})" >&2
  exit 1
fi

GENERATED="${TMP_DIR}/${CONTRACT}.interface.json"
stellar contract bindings json --wasm "${WASM}" --output "${GENERATED}" >/dev/null

if [[ "${UPDATE}" -eq 1 ]]; then
  cp "${GENERATED}" "${BASELINE}"
  echo "Updated interface baseline: ${BASELINE}"
  exit 0
fi

if [[ ! -f "${BASELINE}" ]]; then
  echo "error: interface baseline not found at ${BASELINE}" >&2
  echo "       run '${UPDATE_CMD}' to create it" >&2
  exit 1
fi

if diff -u "${BASELINE}" "${GENERATED}" >"${TMP_DIR}/diff.txt"; then
  echo "Contract interface matches committed baseline (${CONTRACT})."
  if [[ "${HAS_BINDINGS}" -eq 1 ]]; then
    check_bindings "${CONTRACT}" "${BASELINE}" "${BINDINGS_DIR}"
  fi
  exit 0
fi

echo "" >&2
echo "========================================================================" >&2
echo " CONTRACT INTERFACE CHANGED" >&2
echo "========================================================================" >&2
echo "The public interface of the ${CONTRACT} contract differs from the committed" >&2
echo "baseline at ${BASELINE_REL}. This is a breaking change" >&2
echo "for clients unless intentional." >&2
echo "" >&2
echo "Diff (committed baseline vs. generated):" >&2
echo "------------------------------------------------------------------------" >&2
cat "${TMP_DIR}/diff.txt" >&2
echo "------------------------------------------------------------------------" >&2
echo "" >&2
echo "If this change is intentional, update the baseline and commit it:" >&2
echo "    ${UPDATE_CMD}" >&2
echo "    git add ${BASELINE_REL}" >&2
echo "" >&2
exit 1
