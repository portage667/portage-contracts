# portage-contracts

LayerZero-style OFT adapters that move **SEP-57** (Stellar) and **ERC-3643** (EVM) regulated tokens
across chains while enforcing identity checks on both sides. Ineligible recipients are
**quarantined**, never burned.

[![CI](https://github.com/portage667/portage-contracts/actions/workflows/ci.yml/badge.svg)](https://github.com/portage667/portage-contracts/actions/workflows/ci.yml)

> **Not audited. Testnet and local networks only.**

## Why it matters for Stellar

LayerZero V2 is live on Stellar (USDT0 and the SCF Integration Track). Regulated RWAs already exist
as SEP-57 / ERC-3643 tokens on several chains. A plain OFT moves balances without checking whether
the receiver is an eligible investor. Portage adds compliance pre-checks on send and quarantine on
receive so issuers can keep one fund token usable on Stellar and EVM under the same identity rules.

## What is here

| Path | Purpose |
|---|---|
| `stellar/contracts/oft-adapter` | Soroban adapter: `send` + `lz_receive` with registry checks |
| `stellar/contracts/quarantine` | Quarantine ledger (records only; value stays in the adapter) |
| `stellar/tests` | Integration tests against mock token / registry / endpoint |
| `evm/src/PortageAdapter.sol` | Foundry EVM adapter (ERC-3643-style test token mocks) |
| `evm/src/Quarantine.sol` | EVM quarantine ledger |
| `docs/` | GitBook-ready docs: concepts, guides, reference, developer guide (`docs/SUMMARY.md`) |
| `docs/design.md` | Message format and path semantics |
| `docs/threat-model.md` | Trust assumptions (DVNs, issuer, endpoint) |
| `docs/wave-issues.md` | Starter Wave backlog |
| `examples/` | End-to-end Stellar ↔ EVM notes (local vs LayerZero) |

## Install

Rust stable with `wasm32v1-none`, [Stellar CLI](https://developers.stellar.org/docs/tools/cli) 30+,
and [Foundry](https://book.getfoundry.sh/) for the EVM side.

```sh
git clone https://github.com/portage667/portage-contracts
cd portage-contracts
rustup target add wasm32v1-none
```

## 5-minute quick start

```sh
# Stellar unit + integration tests (Soroban testutils, mock endpoint)
cd stellar && cargo test --workspace

# EVM Foundry tests (local Vm cheatcodes, no forge-std dependency)
cd ../evm && forge test

# Build Wasm (requires stellar CLI 30+; with an older CLI set STELLAR_CLI_VERSION=30.0.0)
cd ../stellar && stellar contract build
```

The tested workflow: a verified holder locks or burns on send; an executor delivers a
payload verified by the mock endpoint to `lz_receive`; an eligible recipient gets the tokens; an ineligible one creates a quarantine entry
that the issuer can later release or refund.

## API sketch

### Stellar `OftAdapter`

| Function | Who | Effect |
|---|---|---|
| `send(from, dst_eid, recipient_kind, recipient, amount, min_amount, options)` | holder | Pre-check identity, lock/burn, dispatch message |
| `quote_send(from, dst_eid, recipient_kind, recipient, amount, options)` | anyone | Messaging fee |
| `lz_receive(executor, origin, guid, message, extra_data, value)` | executor | Clear the verified payload, then deliver or quarantine |
| `set_peer` / `set_paused` / `set_delegate` | admin | Peer wiring / pause sends / endpoint delegate |
| `release_quarantined` / `refund_quarantined` | admin | Resolve quarantine |

### EVM `PortageAdapter`

Mirrors the same surface (`send`, `lzReceive`, `setPeer`, `setDelegate`, `release`, `refund`) for an ERC-3643-style
token. See NatSpec in `evm/src/PortageAdapter.sol`.

## Configuration

| Parameter | Meaning |
|---|---|
| Mode | `Lock` (custody in adapter) or `BurnMint` (adapter is minter) |
| Peers | Trusted remote OApp per LayerZero endpoint id |
| Registry | SEP-57 / ERC-3643 identity registry |
| Endpoint | LayerZero V2 endpoint of the chain |

Keys and RPC URLs come from the environment; see `.env.example`.

## Examples

See [examples/README.md](examples/README.md) for what runs with mocks locally versus what needs a
live LayerZero path on Stellar testnet ↔ Sepolia. Pair with the
[`@portage667/portage-sdk`](https://github.com/portage667/portage-sdk) helpers for wiring and
pre-checks.

## Compatibility

| Component | Version |
|---|---|
| `soroban-sdk` | 30.0.0 |
| Solidity | 0.8.24+ (Foundry `solc` 0.8.28) |
| Standards | SEP-57, SEP-41, ERC-3643 (subset), LayerZero V2 endpoint and receiver interfaces |

## Security

Cross-chain messaging is high risk. Read [docs/threat-model.md](docs/threat-model.md) before any
deployment. Failed compliance must quarantine, never destroy value. Report vulnerabilities via
GitHub Security Advisories ([SECURITY.md](SECURITY.md)).

## Current limitations

* On Stellar testnet the adapter has sent a message through LayerZero's EndpointV2
  ([transaction](https://stellar.expert/explorer/testnet/tx/ac2687428c0b118e59173753b1d32c27859611af61b0d674595c453d75505ed5)).
  Delivery between two deployed Portage adapters is the first item in
  [docs/wave-issues.md](docs/wave-issues.md).
* Tests use mock contracts for the token, registry and endpoint. A SEP-57 reference token is not
  yet part of the test suite.
* Amounts are not converted between decimals: all peers must use the same decimals.
* No rate limits; pause stops sends only; no ownership transfer; no TTL extension on Soroban
  persistent entries.

## Related projects

[LayerZero](https://docs.layerzero.network/) provides the OFT standard and the endpoints Portage
plugs into; [USDT0 on Stellar](https://developers.stellar.org/docs/tokens/usdt0-layerzero) uses
that standard for an unrestricted token. On EVM, LayerZero's
[stablecoin OFT extensions](https://docs.layerzero.network/v2/developers/evm/stablecoin-oft/extensions)
add an address allowlist and can redirect credits to an escrow. Portage reads the SEP-57 or ERC-3643
identity registry the token already uses, on Stellar and EVM, and can refund a quarantined transfer
to its origin chain.

## Documentation

The `docs/` folder is published as a GitBook site (`.gitbook.yaml`, `docs/SUMMARY.md`).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) and the open tasks in
[docs/wave-issues.md](docs/wave-issues.md). Changes are listed in [CHANGELOG.md](CHANGELOG.md).

## Maintainer

[@portage667](https://github.com/portage667)

## Contributors

[![Contributors](https://contrib.rocks/image?repo=portage667/portage-contracts)](https://github.com/portage667/portage-contracts/graphs/contributors)

## License

[Apache-2.0](LICENSE)
