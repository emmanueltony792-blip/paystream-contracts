# CI and Quality Gates

This repository enforces automated checks for contract safety and release confidence.

## Required checks

- **CI / Build & Test**: formatting, clippy (`-D warnings`), docs, unit tests, WASM build.
- **CI / Contract interfaces and SDK bindings**: regenerates contract interface specs from built WASM and fails on ABI drift. Run `scripts/check-interface.sh --update` after intentional interface changes and commit updated baselines.
- **Coverage**: `cargo llvm-cov` enforces the workspace line-coverage floor (`COVERAGE_FLOOR`, currently 80%) and uploads `lcov.info` to Codecov. Codecov also enforces project/patch gates (`codecov.yml`).
- **Benchmark / Gas regression check**: compares measured CPU instructions against `benchmarks/baseline.json` with a 10% tolerance. Regressions fail PRs.

## Interface baselines

- `contracts/stream/interface.json` is the committed stream ABI baseline.
- `scripts/check-interface.sh` also checks `contracts/token/interface.json` when present, so both contracts are covered by the same ABI drift gate.
- For intentional changes, regenerate baselines from release WASM and commit them with the interface-changing PR.

## Fuzzing

- `fuzz.yml` runs on PRs, pushes, weekly schedule, and manual dispatch.
- PR runs use a smaller case count for fast feedback; scheduled/manual runs use deeper budgets.
- Proptest regression/corpus directories are cached and uploaded as artifacts.
- Non-PR failures open/update a GitHub issue labeled `fuzz-failure`.

## Benchmark baselines

- PR/push benchmark runs compare against `benchmarks/baseline.json` and fail on >10% regression.
- On successful `main` runs, the workflow opens a review PR when measurements improve materially (>=5%) so baselines stay current without auto-merging.