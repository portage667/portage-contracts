# Setup and environment

## Toolchain

| Tool | Version used | Needed for |
|---|---|---|
| Rust stable + `wasm32v1-none` | 1.84 or later | Soroban crates |
| `soroban-sdk` | 30.0.0 (pinned in `stellar/Cargo.toml`) | contracts and tests |
| Stellar CLI | 30.x (CI uses `stellar/stellar-cli@v30.0.1`) | building Wasm |
| Foundry | current stable | EVM tests |
| Solidity | 0.8.28 (`evm/foundry.toml`) | EVM contracts |

`soroban-sdk` 30 needs Stellar CLI 30 to build Wasm. If an older CLI is installed, the
`STELLAR_CLI_VERSION=30.0.0` environment variable makes the SDK build accept it:

```sh
cd stellar
STELLAR_CLI_VERSION=30.0.0 cargo build --release --target wasm32v1-none --locked
```

## Commands CI runs

```sh
cd stellar
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
stellar contract build

cd ../evm
forge test -vv
```

## Environment variables

`.env.example` lists names only. Nothing in this repository reads them at build or test time; they
are the names used by the deployment steps in `examples/TESTNET.md`.

| Name | Purpose |
|---|---|
| `STELLAR_RPC_URL` | Stellar RPC endpoint (testnet by default in the example) |
| `STELLAR_NETWORK_PASSPHRASE` | network passphrase for the CLI |
| `STELLAR_SECRET_ENV` | name of the variable holding a funded testnet secret |
| `EVM_RPC_URL` | Sepolia JSON-RPC endpoint |
| `EVM_PRIVATE_KEY_ENV` | name of the variable holding a Sepolia key used only for tests |

Never commit real values. Use throwaway testnet keys.
