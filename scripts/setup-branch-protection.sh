#!/usr/bin/env bash
# Applies branch protection rules to `main` and `develop` via the GitHub API.
# Requirements: gh CLI authenticated with repo admin rights.
# Usage: ./scripts/setup-branch-protection.sh [OWNER/REPO]
#
# Required status checks (must match scripts/audit-branch-protection.sh and CONTRIBUTING.md):
# - "Build & Test": CI matrix build/test job
# - "Clippy": cargo clippy lint gate
# - "Fmt": cargo fmt --check gate
# - "Cargo Audit": cargo audit dependency vulnerability scan
# - "Cargo Deny": cargo deny license/advisory/ban check
# - "Interface Diff": contract interface diff check
# - "Coverage": test coverage gate
#
# Protection rules:
# - Strict status checks: required contexts must pass on the target branch
# - PR reviews: requires 1 approving review, dismisses stale reviews
# - No force pushes or deletions allowed
# - Admin enforcement: disabled (admins can bypass)
# - Merge queue: enabled on main (optional, controlled by ENABLE_MERGE_QUEUE)
set -euo pipefail

REPO="${1:-veracindarella/paystream-contracts}"
ENABLE_MERGE_QUEUE="${ENABLE_MERGE_QUEUE:-true}"

# Required status check contexts enforced on main.
# Keep in sync with scripts/audit-branch-protection.sh and CONTRIBUTING.md.
REQUIRED_CHECKS='["Build & Test","Clippy","Fmt","Cargo Audit","Cargo Deny","Interface Diff","Coverage"]'

# Branch protection configuration
# Required status checks: full CI gate set (see REQUIRED_CHECKS above)
PROTECTION_CONFIG=$(cat <<EOF
{
  "required_status_checks": {
    "strict": true,
    "contexts": ${REQUIRED_CHECKS}
  },
  "enforce_admins": false,
  "required_pull_request_reviews": {
    "required_approving_review_count": 1,
    "dismiss_stale_reviews": true
  },
  "restrictions": null,
  "allow_force_pushes": false,
  "allow_deletions": false
}
EOF
)

# Merge queue configuration for main (optional).
# Applied via the merge-queue branch protection endpoint when enabled.
MERGE_QUEUE_CONFIG='{
  "merge_queue_enforcement_level": "ALLGREEN",
  "merge_method": "SQUASH",
  "max_entries_to_build": 5,
  "max_entries_to_merge": 5,
  "min_entries_to_merge": 1,
  "min_entries_to_merge_wait_minutes": 5
}'

# Function to apply protection to a single branch
# Idempotent: checks if protection already exists before applying
apply_protection() {
  local branch=$1
  echo "Checking branch protection for ${branch} on ${REPO}..."

  # Check if protection already exists
  if gh api --silent "/repos/${REPO}/branches/${branch}/protection" 2>/dev/null; then
    echo "Branch ${branch} already has protection rules. Updating..."
  else
    echo "No existing protection on ${branch}. Applying new rules..."
  fi

  # Apply/update protection
  gh api \
    --method PUT \
    -H "Accept: application/vnd.github+json" \
    "/repos/${REPO}/branches/${branch}/protection" \
    --input - <<< "$PROTECTION_CONFIG"

  echo "Branch protection applied successfully to ${branch}."
}

# Enable the merge queue on a branch (idempotent: PUT replaces existing config)
enable_merge_queue() {
  local branch=$1
  echo "Enabling merge queue for ${branch} on ${REPO}..."

  gh api \
    --method PUT \
    -H "Accept: application/vnd.github+json" \
    "/repos/${REPO}/branches/${branch}/protection/required_merge_queue" \
    --input - <<< "$MERGE_QUEUE_CONFIG"

  echo "Merge queue enabled successfully for ${branch}."
}

# Apply protection to both main and develop branches
apply_protection "main"
apply_protection "develop"

# Optionally enable the merge queue on main
if [[ "${ENABLE_MERGE_QUEUE}" == "true" ]]; then
  enable_merge_queue "main"
else
  echo "Merge queue disabled (ENABLE_MERGE_QUEUE=${ENABLE_MERGE_QUEUE}); skipping."
fi

echo "All branch protection rules configured successfully."
