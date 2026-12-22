# Contributing

Thanks for helping keep regulated tokens portable without breaking compliance.

## Setup

```sh
# Stellar
cd stellar
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# EVM
cd ../evm
forge test
```

Rust stable with the `wasm32v1-none` target and Foundry are required. Building Wasm needs
Stellar CLI 30+ (with an older CLI, set `STELLAR_CLI_VERSION=30.0.0` for `cargo build`).

## Workflow

1. Pick a task from `docs/wave-issues.md` (or an open GitHub issue) and comment that you are on it.
2. Branch from `main`. Prefer Conventional Commits (`feat:`, `fix:`, `docs:`, `test:`, `chore:`, `ci:`).
3. Add or update tests for both chains when behavior is shared (message format, quarantine rules).
4. Open a pull request that says `Closes #<issue>`.

## Rules

- No secrets in code, tests, fixtures or logs. Testnet and local networks only.
- Failed compliance must quarantine; never burn value on a failed receive check.
- Keep `docs/threat-model.md` in sync when you change trust boundaries.
