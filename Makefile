.PHONY: build test integration-test fmt fmt-check lint deny clean deploy-local deploy-testnet deploy-mainnet setup setup-hooks create-stream
.PHONY: build test integration-test fmt fmt-check lint deny clean deploy-local deploy-testnet deploy-mainnet setup setup-hooks stream-status
.PHONY: indexer api migrate stack-up stack-down stack-logs

build:
	stellar contract build

test:
	cargo build -p paystream-stream --target wasm32v1-none --release
	cargo test

coverage:
	cargo llvm-cov --workspace --summary-only

mutation-test:
	cargo mutants -p paystream-stream

integration-test:
	docker run -d --rm --name paystream-sandbox -p 8000:8000 stellar/quickstart:latest --local --enable-soroban-rpc
	./tests/integration/run.sh; status=$$?; docker stop paystream-sandbox >/dev/null; exit $$status

fmt:
	cargo fmt

fmt-check:
	cargo fmt --check

lint:
	cargo clippy --all-targets -- -D warnings

check:
	cargo check --all

deny:
	cargo deny check

clean:
	cargo clean

deploy-local:
	./scripts/deploy-local.sh

deploy-testnet:
	@set -a; . deploy/testnet.env; set +a; ./scripts/deploy-testnet.sh

# Deploy to mainnet via the dedicated, guarded mainnet script.
# Requires deploy/mainnet.env, an admin multi-sig, and a verified WASM hash.
# Usage: make deploy-mainnet [CONTRACT_ID=<ID>] [WASM=<path>]
deploy-mainnet:
	@if [ ! -f deploy/mainnet.env ]; then \
		echo "Missing deploy/mainnet.env. Copy deploy/mainnet.env.example and fill in values."; \
		exit 1; \
	fi
	@set -a; . deploy/mainnet.env; set +a; \
	./scripts/deploy-mainnet.sh $(if $(CONTRACT_ID),--contract-id "$(CONTRACT_ID)",) $(if $(WASM),--wasm "$(WASM)",)
	@$(MAKE) verify-deploy CONTRACT_ID="$${CONTRACT_ID:-$(CONTRACT_ID)}" NETWORK=mainnet $(if $(WASM),WASM="$(WASM)",)

# Verify the deployed WASM hash matches the locally-built artifact.
# Usage: make verify-deploy CONTRACT_ID=<ID> [WASM=target/wasm32v1-none/release/paystream_stream.wasm] [NETWORK=testnet]
verify-deploy:
	@if [ -z "$(CONTRACT_ID)" ]; then \
		echo "Usage: make verify-deploy CONTRACT_ID=<ID> [WASM=<path>] [NETWORK=testnet]"; \
		exit 1; \
	fi
	@wasm="$(if $(WASM),$(WASM),target/wasm32v1-none/release/paystream_stream.wasm)"; \
	if [ ! -f "$$wasm" ]; then \
		echo "Local WASM artifact not found: $$wasm"; \
		exit 1; \
	fi; \
	network="$(if $(NETWORK),$(NETWORK),testnet)"; \
	local_hash=$$(sha256sum "$$wasm" | awk '{print $$1}'); \
	deployed_hash=$$(stellar contract info --id "$(CONTRACT_ID)" --network "$$network" 2>/dev/null | grep -i 'wasm' | grep -oE '[0-9a-fA-F]{64}' | head -n1); \
	if [ -z "$$deployed_hash" ]; then \
		echo "Could not extract deployed WASM hash for $(CONTRACT_ID) on $$network"; \
		exit 1; \
	fi; \
	if [ "$$local_hash" = "$$deployed_hash" ]; then \
		result="✅ MATCH"; \
		status=0; \
	else \
		result="❌ MISMATCH"; \
		status=1; \
	fi; \
	echo "Contract: $(CONTRACT_ID) ($$network)"; \
	echo "Local SHA256:    $$local_hash"; \
	echo "Deployed WASM:   $$deployed_hash"; \
	echo "Result: $$result"; \
	if [ -n "$$GITHUB_STEP_SUMMARY" ]; then \
		{ \
			echo "### Contract checksum verification"; \
			echo ""; \
			echo "| Field | Value |"; \
			echo "| --- | --- |"; \
			echo "| Contract ID | \`$(CONTRACT_ID)\` |"; \
			echo "| Network | $$network |"; \
			echo "| Local SHA256 | \`$$local_hash\` |"; \
			echo "| Deployed WASM | \`$$deployed_hash\` |"; \
			echo "| Result | $$result |"; \
		} >> "$$GITHUB_STEP_SUMMARY"; \
	fi; \
	exit $$status

# Export an employer's streams as CSV for payroll reconciliation.
# Add JSON=1 to emit JSON instead of CSV, NETWORK=local to query another network.
export-streams:
	./scripts/export-streams.sh "$(CONTRACT_ID)" "$(EMPLOYER)" $(if $(NETWORK),--network $(NETWORK),) $(if $(JSON),--json,)

# Apply .github/labels.yml to the repository (add --dry-run to preview).
sync-labels:
	./scripts/sync-labels.sh

setup:
	@echo "Setting up development environment..."
	@echo "Checking for Rust installation..."
	@which rustc > /dev/null 2>&1 || (echo "Installing Rust via rustup..." && curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y)
	@. "$$HOME/.cargo/env" && which rustc > /dev/null 2>&1 && echo "✓ Rust installed" || (echo "✗ Rust installation failed. Please run: source $$HOME/.cargo/env" && exit 1)
	@echo "Adding wasm32-unknown-unknown target..."
	@. "$$HOME/.cargo/env" && rustup target add wasm32-unknown-unknown && echo "✓ wasm32-unknown-unknown target added" || (echo "✗ Failed to add wasm32-unknown-unknown target" && exit 1)
	@echo "Installing Stellar CLI (version 27.0.0)..."
	@. "$$HOME/.cargo/env" && cargo install --locked stellar-cli --version 27.0.0 && echo "✓ Stellar CLI installed" || (echo "✗ Stellar CLI installation failed" && exit 1)
	@echo ""
	@echo "Setup complete! You can now run 'make test' to verify your installation."
	@echo "Note: You may need to run 'source $$HOME/.cargo/env' or restart your terminal for Rust to be available in new shell sessions."

setup-hooks:
	@echo "Installing pre-commit hook..."
	@if [ ! -d .git ]; then \
		echo "✗ Not a git repository (no .git directory found)."; \
		exit 1; \
	fi
	@chmod +x scripts/pre-commit-hook.sh
	@mkdir -p .git/hooks
	@ln -sf ../../scripts/pre-commit-hook.sh .git/hooks/pre-commit
	@echo "✓ Pre-commit hook installed successfully (symlinked to scripts/pre-commit-hook.sh)."
	@echo "The hook will run 'cargo fmt --check' and 'cargo clippy' before each commit."
	@echo "To skip the hook, use: git commit --no-verify"

create-stream:
	./scripts/create-stream-wizard.sh

# Build the backend indexer/API crate.
indexer:
	cargo build -p paystream-indexer --release

# Apply forward-only schema migrations (version table tracked in the DB).
# Usage: make migrate [DATABASE_URL=postgres://...]
migrate:
	@if [ -z "$(DATABASE_URL)" ]; then \
		echo "Usage: make migrate DATABASE_URL=<connection-string>"; \
		exit 1; \
	fi
	DATABASE_URL="$(DATABASE_URL)" cargo run -p paystream-indexer --release -- migrate

# Run the indexer and REST API (serves /v1/*, /healthz, /readyz, /metrics).
# Usage: make api [DATABASE_URL=...] [RPC_URL=...] [PORT=8080]
api:
	@if [ -z "$(DATABASE_URL)" ]; then \
		echo "Usage: make api DATABASE_URL=<connection-string> [RPC_URL=<url>] [PORT=8080]"; \
		exit 1; \
	fi
	DATABASE_URL="$(DATABASE_URL)" \
	$(if $(RPC_URL),RPC_URL="$(RPC_URL)",) \
	$(if $(PORT),PORT="$(PORT)",) \
	cargo run -p paystream-indexer --release -- serve

stream-status:
	@if [ -z "$(CONTRACT_ID)" ] || [ -z "$(EMPLOYER)" ]; then \
		echo "Usage: make stream-status CONTRACT_ID=<ID> EMPLOYER=<ADDRESS> [NETWORK=testnet]"; \
		exit 1; \
	fi
	@./scripts/stream-status.sh "$(CONTRACT_ID)" "$(EMPLOYER)" "$(NETWORK)"

# Start the full local stack (soroban-sandbox, postgres, indexer, api) in the background.
# Usage: make stack-up
stack-up:
	@echo "Starting local stack (soroban-sandbox, postgres, indexer, api)..."
	docker compose up -d --build
	@echo ""
	@echo "✓ Local stack is starting. Services:"
	@echo "  Soroban RPC:  http://localhost:8000/soroban/rpc"
	@echo "  API:          http://localhost:8080/v1"
	@echo "  Health:       http://localhost:8080/healthz"
	@echo "  Metrics:      http://localhost:8080/metrics"
	@echo "  Postgres:     localhost:5432"
	@echo ""
	@echo "Check status with 'docker compose ps' or follow logs with 'make stack-logs'."
	@echo "Stop the stack with 'make stack-down'."

# Stop and remove the local stack containers.
stack-down:
	docker compose down

# Follow logs from all local stack services.
stack-logs:
	docker compose logs -f

# Verify the committed contract interface.json files match the built contracts.
# Fails on drift; regenerate with `make check-interface-token` (or the stream
# equivalent) and commit the updated interface.json.
check-interface:
	./scripts/check-interface.sh

# Regenerate contracts/token/interface.json from the token contract and verify
# it matches the committed copy. Run this after changing any public contract
# signature, then commit the updated interface.json.
check-interface-token:
	./scripts/check-interface.sh token
