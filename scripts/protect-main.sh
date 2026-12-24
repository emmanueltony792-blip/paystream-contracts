#!/usr/bin/env bash
# Applies branch protection rules to `main` via the GitHub API.
# Requirements: gh CLI authenticated with repo admin rights.
# Usage: ./scripts/protect-main.sh [OWNER/REPO]
#
# This script must stay in sync with scripts/setup-branch-protection.sh and
# scripts/audit-branch-protection.sh. The required status check set below is
# the single source of truth for the merge gate on `main` (see CONTRIBUTING.md).
set -euo pipefail

REPO="${1:-veracindarella/paystream-contracts}"

# Required status checks that must pass before a PR can merge to `main`.
# Keep this list identical to scripts/setup-branch-protection.sh and
# scripts/audit-branch-protection.sh.
REQUIRED_CHECKS=(
  "ci-matrix"
  "clippy"
  "fmt"
  "audit"
  "deny"
  "interface-diff"
  "coverage"
)

# Build the JSON array of required check contexts.
contexts_json=""
for check in "${REQUIRED_CHECKS[@]}"; do
  if [[ -n "${contexts_json}" ]]; then
    contexts_json+=", "
  fi
  contexts_json+="\"${check}\""
done

echo "Applying branch protection to main on ${REPO}..."

gh api \
  --method PUT \
  -H "Accept: application/vnd.github+json" \
  "/repos/${REPO}/branches/main/protection" \
  --input - <<EOF
{
  "required_status_checks": {
    "strict": true,
    "contexts": [${contexts_json}]
  },
  "enforce_admins": true,
  "required_pull_request_reviews": {
    "required_approving_review_count": 1,
    "dismiss_stale_reviews": true,
    "require_code_owner_reviews": false,
    "require_last_push_approval": false
  },
  "restrictions": null,
  "required_linear_history": true,
  "allow_force_pushes": false,
  "allow_deletions": false,
  "block_creations": false,
  "required_conversation_resolution": true,
  "lock_branch": false,
  "allow_fork_syncing": false
}
EOF

# Merge queue is optional: only enable it when the repository supports it.
# The GitHub API rejects merge-queue settings on repos/plans without support,
# so failures here are reported but do not fail the protection update.
if gh api \
  --method PATCH \
  -H "Accept: application/vnd.github+json" \
  "/repos/${REPO}/branches/main/protection/required_status_checks" \
  --input - <<EOF >/dev/null 2>&1
{
  "strict": true,
  "contexts": [${contexts_json}]
}
EOF
then
  echo "Required status checks confirmed."
else
  echo "Warning: could not confirm required status checks (merge queue may be unavailable)." >&2
fi

echo "Branch protection applied successfully."
echo "Required checks: ${REQUIRED_CHECKS[*]}"
echo "Run scripts/audit-branch-protection.sh to verify the applied policy."