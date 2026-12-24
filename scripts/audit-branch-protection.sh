#!/usr/bin/env bash
#
# audit-branch-protection.sh
#
# Read-only audit of the `main` branch protection configuration against the
# expected policy documented in CONTRIBUTING.md.
#
# This script NEVER mutates repository state. It only performs GET requests
# against the GitHub REST API and reports drift.
#
# Exit codes:
#   0  - live configuration matches the expected policy
#   1  - drift detected (missing checks, mismatched flags, etc.)
#   2  - usage / environment / API error (could not complete the audit)
#
# Usage:
#   scripts/audit-branch-protection.sh [--repo OWNER/REPO] [--branch BRANCH]
#
# Environment:
#   GH_TOKEN / GITHUB_TOKEN  - token with read access to branch protection
#                              (classic: repo scope; fine-grained: Administration: read)
#   REPO                     - optional OWNER/REPO override (defaults to current repo)
#   BRANCH                   - optional branch override (defaults to "main")
#
# Remediation:
#   See "Branch Protection Remediation" in CONTRIBUTING.md, or run
#   scripts/setup-branch-protection.sh (requires admin access) to re-apply policy.

set -uo pipefail

BRANCH="${BRANCH:-main}"
REPO="${REPO:-}"

# ---------------------------------------------------------------------------
# Expected policy (keep in sync with CONTRIBUTING.md and setup-branch-protection.sh)
# ---------------------------------------------------------------------------

# Full set of required status checks documented in CONTRIBUTING.md.
EXPECTED_REQUIRED_CHECKS=(
  "lint"
  "typecheck"
  "test"
  "build"
  "audit-branch-protection"
)

# Boolean / scalar policy expectations.
EXPECT_STRICT="true"
EXPECT_ENFORCE_ADMINS="true"
EXPECT_REQUIRED_APPROVING_REVIEW_COUNT=1
EXPECT_DISMISS_STALE_REVIEWS="true"
EXPECT_REQUIRE_CODE_OWNER_REVIEWS="false"
EXPECT_REQUIRE_CONVERSATION_RESOLUTION="true"
EXPECT_ALLOW_FORCE_PUSHES="false"
EXPECT_ALLOW_DELETIONS="false"
EXPECT_REQUIRE_LINEAR_HISTORY="false"
EXPECT_REQUIRE_SIGNED_COMMITS="false"

# Merge queue expectations.
EXPECT_MERGE_QUEUE_ENABLED="true"
EXPECT_MERGE_QUEUE_METHOD="SQUASH"

# ---------------------------------------------------------------------------
# Argument parsing
# ---------------------------------------------------------------------------

while [[ $# -gt 0 ]]; do
  case "$1" in
    --repo)
      REPO="${2:-}"
      shift 2
      ;;
    --branch)
      BRANCH="${2:-}"
      shift 2
      ;;
    -h|--help)
      sed -n '2,40p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "Unknown argument: $1" >&2
      exit 2
      ;;
  esac
done

# ---------------------------------------------------------------------------
# Preconditions
# ---------------------------------------------------------------------------

if ! command -v gh >/dev/null 2>&1; then
  echo "ERROR: 'gh' CLI is required but not installed." >&2
  exit 2
fi

if ! command -v jq >/dev/null 2>&1; then
  echo "ERROR: 'jq' is required but not installed." >&2
  exit 2
fi

if [[ -z "${GH_TOKEN:-}" && -z "${GITHUB_TOKEN:-}" ]]; then
  echo "ERROR: GH_TOKEN or GITHUB_TOKEN must be set (read access to branch protection)." >&2
  exit 2
fi

if [[ -z "$REPO" ]]; then
  REPO="$(gh repo view --json nameWithOwner -q .nameWithOwner 2>/dev/null || true)"
fi

if [[ -z "$REPO" || "$REPO" != */* ]]; then
  echo "ERROR: Could not determine repository. Pass --repo OWNER/REPO or set REPO." >&2
  exit 2
fi

# ---------------------------------------------------------------------------
# Fetch live configuration (read-only GET)
# ---------------------------------------------------------------------------

echo "Auditing branch protection for ${REPO}@${BRANCH} (read-only)..."

API_PATH="/repos/${REPO}/branches/${BRANCH}/protection"

if ! LIVE_JSON="$(gh api -H "Accept: application/vnd.github+json" "$API_PATH" 2>/tmp/audit-bp-err.$$)"; then
  ERR_MSG="$(cat /tmp/audit-bp-err.$$ 2>/dev/null || true)"
  rm -f /tmp/audit-bp-err.$$
  echo "ERROR: Failed to read branch protection for ${REPO}@${BRANCH}." >&2
  echo "$ERR_MSG" >&2
  echo "" >&2
  echo "This usually means one of:" >&2
  echo "  - Branch protection is not enabled on '${BRANCH}' (404)." >&2
  echo "  - The token lacks read access to branch protection (403)." >&2
  echo "    Use a token with 'Administration: read' (fine-grained) or 'repo' (classic)." >&2
  echo "" >&2
  echo "Remediation: see CONTRIBUTING.md > Branch Protection Remediation." >&2
  exit 1
fi
rm -f /tmp/audit-bp-err.$$

# ---------------------------------------------------------------------------
# Drift collection
# ---------------------------------------------------------------------------

DRIFT_COUNT=0
MISSING_CHECKS=()

report_drift() {
  # $1 = description
  DRIFT_COUNT=$((DRIFT_COUNT + 1))
  echo "  [DRIFT] $1"
}

report_ok() {
  echo "  [ OK  ] $1"
}

echo ""
echo "== Required status checks =="

# Extract the set of required check contexts from the live config.
# GitHub returns required_status_checks.contexts (array of strings) and/or
# required_status_checks.checks (array of {context, app_id}).
LIVE_CHECKS="$(
  jq -r '
    (.required_status_checks // {})
    | (
        ((.contexts // []) | map(select(type == "string")))
        + ((.checks // []) | map(.context // empty))
      )
    | unique
    | .[]
  ' <<<"$LIVE_JSON" 2>/dev/null || true
)"

for expected in "${EXPECTED_REQUIRED_CHECKS[@]}"; do
  if grep -Fxq "$expected" <<<"$LIVE_CHECKS"; then
    report_ok "required check present: ${expected}"
  else
    MISSING_CHECKS+=("$expected")
    report_drift "required check MISSING: ${expected}"
  fi
done

# Report any extra checks that are configured but not in the expected policy
# (informational only; not counted as drift).
while IFS= read -r live; do
  [[ -z "$live" ]] && continue
  found=0
  for expected in "${EXPECTED_REQUIRED_CHECKS[@]}"; do
    if [[ "$live" == "$expected" ]]; then
      found=1
      break
    fi
  done
  if [[ "$found" -eq 0 ]]; then
    echo "  [INFO ] extra required check configured (not in policy): ${live}"
  fi
done <<<"$LIVE_CHECKS"

echo ""
echo "== Required status checks settings =="

LIVE_STRICT="$(jq -r '.required_status_checks.strict // false' <<<"$LIVE_JSON" 2>/dev/null || echo "false")"
if [[ "$LIVE_STRICT" == "$EXPECT_STRICT" ]]; then
  report_ok "strict (require branches up to date) = ${LIVE_STRICT}"
else
  report_drift "strict expected ${EXPECT_STRICT}, got ${LIVE_STRICT}"
fi

echo ""
echo "== Pull request review settings =="

LIVE_ENFORCE_ADMINS="$(jq -r '.enforce_admins.enabled // false' <<<"$LIVE_JSON" 2>/dev/null || echo "false")"
if [[ "$LIVE_ENFORCE_ADMINS" == "$EXPECT_ENFORCE_ADMINS" ]]; then
  report_ok "enforce_admins = ${LIVE_ENFORCE_ADMINS}"
else
  report_drift "enforce_admins expected ${EXPECT_ENFORCE_ADMINS}, got ${LIVE_ENFORCE_ADMINS}"
fi

LIVE_APPROVING="$(jq -r '.required_pull_request_reviews.required_approving_review_count // 0' <<<"$LIVE_JSON" 2>/dev/null || echo "0")"
if [[ "$LIVE_APPROVING" == "$EXPECT_REQUIRED_APPROVING_REVIEW_COUNT" ]]; then
  report_ok "required_approving_review_count = ${LIVE_APPROVING}"
else
  report_drift "required_approving_review_count expected ${EXPECT_REQUIRED_APPROVING_REVIEW_COUNT}, got ${LIVE_APPROVING}"
fi

LIVE_DISMISS_STALE="$(jq -r '.required_pull_request_reviews.dismiss_stale_reviews // false' <<<"$LIVE_JSON" 2>/dev/null || echo "false")"
if [[ "$LIVE_DISMISS_STALE" == "$EXPECT_DISMISS_STALE_REVIEWS" ]]; then
  report_ok "dismiss_stale_reviews = ${LIVE_DISMISS_STALE}"
else
  report_drift "dismiss_stale_reviews expected ${EXPECT_DISMISS_STALE_REVIEWS}, got ${LIVE_DISMISS_STALE}"
fi

LIVE_CODE_OWNERS="$(jq -r '.required_pull_request_reviews.require_code_owner_reviews // false' <<<"$LIVE_JSON" 2>/dev/null || echo "false")"
if [[ "$LIVE_CODE_OWNERS" == "$EXPECT_REQUIRE_CODE_OWNER_REVIEWS" ]]; then
  report_ok "require_code_owner_reviews = ${LIVE_CODE_OWNERS}"
else
  report_drift "require_code_owner_reviews expected ${EXPECT_REQUIRE_CODE_OWNER_REVIEWS}, got ${LIVE_CODE_OWNERS}"
fi

LIVE_CONVERSATION="$(jq -r '.required_conversation_resolution.enabled // false' <<<"$LIVE_JSON" 2>/dev/null || echo "false")"
if [[ "$LIVE_CONVERSATION" == "$EXPECT_REQUIRE_CONVERSATION_RESOLUTION" ]]; then
  report_ok "required_conversation_resolution = ${LIVE_CONVERSATION}"
else
  report_drift "required_conversation_resolution expected ${EXPECT_REQUIRE_CONVERSATION_RESOLUTION}, got ${LIVE_CONVERSATION}"
fi

echo ""
echo "== Push / deletion restrictions =="

LIVE_FORCE_PUSHES="$(jq -r '.allow_force_pushes.enabled // false' <<<"$LIVE_JSON" 2>/dev/null || echo "false")"
if [[ "$LIVE_FORCE_PUSHES" == "$EXPECT_ALLOW_FORCE_PUSHES" ]]; then
  report_ok "allow_force_pushes = ${LIVE_FORCE_PUSHES}"
else
  report_drift "allow_force_pushes expected ${EXPECT_ALLOW_FORCE_PUSHES}, got ${LIVE_FORCE_PUSHES}"
fi

LIVE_DELETIONS="$(jq -r '.allow_deletions.enabled // false' <<<"$LIVE_JSON" 2>/dev/null || echo "false")"
if [[ "$LIVE_DELETIONS" == "$EXPECT_ALLOW_DELETIONS" ]]; then
  report_ok "allow_deletions = ${LIVE_DELETIONS}"
else
  report_drift "allow_deletions expected ${EXPECT_ALLOW_DELETIONS}, got ${LIVE_DELETIONS}"
fi

LIVE_LINEAR="$(jq -r '.required_linear_history.enabled // false' <<<"$LIVE_JSON" 2>/dev/null || echo "false")"
if [[ "$LIVE_LINEAR" == "$EXPECT_REQUIRE_LINEAR_HISTORY" ]]; then
  report_ok "required_linear_history = ${LIVE_LINEAR}"
else
  report_drift "required_linear_history expected ${EXPECT_REQUIRE_LINEAR_HISTORY}, got ${LIVE_LINEAR}"
fi

LIVE_SIGNED="$(jq -r '.required_signatures.enabled // false' <<<"$LIVE_JSON" 2>/dev/null || echo "false")"
if [[ "$LIVE_SIGNED" == "$EXPECT_REQUIRE_SIGNED_COMMITS" ]]; then
  report_ok "required_signatures = ${LIVE_SIGNED}"
else
  report_drift "required_signatures expected ${EXPECT_REQUIRE_SIGNED_COMMITS}, got ${LIVE_SIGNED}"
fi

echo ""
echo "== Merge queue settings =="

# Merge queue is exposed under .merge_queue (may be absent on older API versions).
LIVE_MQ_ENABLED="$(jq -r 'if (.merge_queue // null) == null then "false" else "true" end' <<<"$LIVE_JSON" 2>/dev/null || echo "false")"
if [[ "$LIVE_MQ_ENABLED" == "$EXPECT_MERGE_QUEUE_ENABLED" ]]; then
  report_ok "merge_queue enabled = ${LIVE_MQ_ENABLED}"
else
  report_drift "merge_queue enabled expected ${EXPECT_MERGE_QUEUE_ENABLED}, got ${LIVE_MQ_ENABLED}"
fi

if [[ "$LIVE_MQ_ENABLED" == "true" ]]; then
  LIVE_MQ_METHOD="$(jq -r '.merge_queue.merge_method // "MERGE"' <<<"$LIVE_JSON" 2>/dev/null || echo "MERGE")"
  if [[ "$LIVE_MQ_METHOD" == "$EXPECT_MERGE_QUEUE_METHOD" ]]; then
    report_ok "merge_queue merge_method = ${LIVE_MQ_METHOD}"
  else
    report_drift "merge_queue merge_method expected ${EXPECT_MERGE_QUEUE_METHOD}, got ${LIVE_MQ_METHOD}"
  fi
fi

# ---------------------------------------------------------------------------
# Summary
# ---------------------------------------------------------------------------

echo ""
echo "============================================================"
if [[ "$DRIFT_COUNT" -eq 0 ]]; then
  echo "RESULT: PASS - branch protection matches policy."
  echo "============================================================"
  exit 0
fi

echo "RESULT: FAIL - ${DRIFT_COUNT} drift item(s) detected."
if [[ "${#MISSING_CHECKS[@]}" -gt 0 ]]; then
  echo "Missing required status checks: ${MISSING_CHECKS[*]}"
fi
echo "============================================================"
echo ""
echo "Remediation:"
echo "  1. Review the drift items above."
echo "  2. Re-apply the expected policy with admin access:"
echo "       scripts/setup-branch-protection.sh --repo ${REPO} --branch ${BRANCH}"
echo "  3. Or update the policy expectations in this script and CONTRIBUTING.md"
echo "     if the intended policy has legitimately changed."
echo "  See CONTRIBUTING.md > Branch Protection Remediation for details."
echo ""
exit 1