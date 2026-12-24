## Summary

<!-- What does this PR change and why? -->

## Related Issue

Closes #

## Change Type

- [ ] Contract
- [ ] Tests
- [ ] Docs
- [ ] CI/DevOps
- [ ] Other

## How to Verify

<!-- Commands run, expected result, or screenshots/logs for non-code changes. -->

## Risk / Rollback

<!-- What could break? How to revert safely? -->

## Checklist

- [ ] `make test` passes locally
- [ ] `make lint` passes (no clippy warnings)
- [ ] `make fmt-check` passes (no formatting diff)
- [ ] New contract functions have tests in `test.rs`
- [ ] Events are emitted for all state-changing operations
- [ ] New error codes are added to `types.rs` and documented
- [ ] Doc comments added or updated for changed public functions
- [ ] README updated if public behaviour or the function table changed
- [ ] No new `unwrap()` calls without a comment explaining why it is safe
- [ ] `CHANGELOG.md` updated under `[Unreleased]` if this PR changes observable behavior (see [CONTRIBUTING.md](../CONTRIBUTING.md#changelog))
