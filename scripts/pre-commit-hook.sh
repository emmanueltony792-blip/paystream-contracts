#!/bin/bash
# Git hooks for PayStream contracts
#
# Modes:
#   pre-commit (default): runs cargo fmt --check, cargo clippy, and (if installed)
#                          gitleaks secret scanning on staged changes.
#   pre-push (--pre-push or invoked as .git/hooks/pre-push): runs gitleaks secret
#                          scanning on the repository before pushing.
#
# Skip the hook with:
#   git commit --no-verify   (pre-commit)
#   git push --no-verify     (pre-push)

set -e

MODE="pre-commit"

# Detect pre-push mode via explicit argument or hook filename.
case "$1" in
    --pre-push)
        MODE="pre-push"
        ;;
    --pre-commit)
        MODE="pre-commit"
        ;;
esac

if [ "$MODE" != "pre-push" ]; then
    case "$(basename "$0")" in
        pre-push)
            MODE="pre-push"
            ;;
    esac
fi

run_gitleaks() {
    local gitleaks_args=("$@")

    if ! command -v gitleaks >/dev/null 2>&1; then
        echo "⚠️  gitleaks is not installed; skipping secret scan."
        echo "   Install it from https://github.com/gitleaks/gitleaks to enable secret scanning."
        return 0
    fi

    echo "Running gitleaks secret scan..."
    if ! gitleaks "${gitleaks_args[@]}"; then
        echo "❌ Secret scan failed: potential credentials detected."
        echo "   Remove the secrets from your changes and rotate any exposed credentials."
        return 1
    fi
    echo "✓ Secret scan passed."
    return 0
}

if [ "$MODE" = "pre-push" ]; then
    echo "Running pre-push checks..."

    # Scan the repository history/working tree for secrets before pushing.
    if ! run_gitleaks detect --redact --no-banner; then
        echo "Push aborted due to secret scan findings."
        echo "Skip this hook with: git push --no-verify"
        exit 1
    fi

    echo "All pre-push checks passed!"
    exit 0
fi

echo "Running pre-commit checks..."

# Check formatting
echo "Checking code formatting with cargo fmt..."
if ! cargo fmt --check; then
    echo "❌ Code formatting check failed."
    echo "Run 'cargo fmt' to fix formatting issues."
    exit 1
fi
echo "✓ Code formatting check passed."

# Run clippy
echo "Running clippy lints..."
if ! cargo clippy --all-targets -- -D warnings; then
    echo "❌ Clippy check failed."
    echo "Fix the warnings above before committing."
    exit 1
fi
echo "✓ Clippy check passed."

# Scan staged changes for secrets (if gitleaks is available)
if ! run_gitleaks protect --staged --redact --no-banner; then
    echo "Commit aborted due to secret scan findings."
    echo "Skip this hook with: git commit --no-verify"
    exit 1
fi

echo "All pre-commit checks passed!"
</｜｜DSML｜｜ parameter>
</｜｜DSML｜｜ invoke>
</｜｜DSML｜｜ calls>