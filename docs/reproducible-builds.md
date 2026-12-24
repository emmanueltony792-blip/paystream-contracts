# Reproducible Build (WASM)

This document defines how to reproduce PayStream contract WASM artifacts and verify them against published/release hashes.

## Pinned environment

Use the same toolchain and flags as CI/release:

- Rust toolchain: `stable` with `rustfmt`, `clippy`, `wasm32-unknown-unknown` (`rust-toolchain.toml`)
- Stellar CLI: `27.0.0` (`STELLAR_CLI_VERSION` in CI/release workflows, `Makefile setup`)
- Build command: `stellar contract build` (workspace release WASM for Soroban target)
- OS baseline used by CI: `ubuntu-latest` GitHub Actions runner

Notes:
- `cargo build --release --target wasm32-unknown-unknown` can produce artifacts, but the canonical release/checksum path is `stellar contract build`.
- Always build from a clean checkout at the release tag/commit.

## Clean reproduction steps

```bash
git clone https://github.com/veracindarella/paystream-contracts.git
cd paystream-contracts
git checkout <RELEASE_TAG_OR_COMMIT>

# Install pinned tools (or use Docker below)
make setup
# ensure Stellar CLI is 27.0.0
stellar --version

# Build release WASM
stellar contract build

# Generate checksums
cd target/wasm32-unknown-unknown/release
sha256sum *.wasm | tee checksums.sha256
```

Expected artifacts:
- `target/wasm32-unknown-unknown/release/paystream_stream.wasm`
- `target/wasm32-unknown-unknown/release/paystream_token.wasm` (and other built contract WASMs)
- `checksums.sha256`

## Docker / clean-container option

For a cleaner environment (no local Rust/Stellar install):

```bash
docker compose run --rm build stellar contract build
docker run --rm -v "$PWD":/work -w /work/target/wasm32-unknown-unknown/release alpine:3.20 \
  sh -c "apk add --no-cache coreutils >/dev/null && sha256sum *.wasm"
```

(If using the provided dev image, install Stellar CLI 27.0.0 inside it before building; the canonical CI path is the GitHub Actions workflow.)

## Verify against published release

1. Download `*.wasm` and `checksums.sha256` from the GitHub Release.
2. Verify checksums:

```bash
cd <download-dir>
sha256sum -c checksums.sha256
```

3. Compare your locally built hash:

```bash
sha256sum target/wasm32-unknown-unknown/release/paystream_stream.wasm
```

The hash must match the release checksum for the same tag/commit.

## Verify a deployed contract matches local WASM

```bash
make verify-deploy CONTRACT_ID=<CONTRACT_ID> WASM=target/wasm32-unknown-unknown/release/paystream_stream.wasm NETWORK=testnet
```

This compares local SHA256 to the deployed on-chain WASM hash.

## Troubleshooting mismatches

- Confirm exact git tag/commit.
- Confirm `stellar --version` is 27.0.0 and Rust is the pinned channel.
- Ensure clean build (`cargo clean` or fresh checkout).
- Ensure you compared the same contract WASM and network artifact.
- If mismatch persists, stop deployment and report with both hashes + build metadata.
