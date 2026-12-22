# Architecture and tests

```mermaid
flowchart LR
  S[SEP-57 token<br/>Stellar] --> A[Soroban adapter]
  A --> LZ[LayerZero endpoint + DVNs]
  LZ --> B[EVM adapter]
  B -->|eligible| T[ERC-3643 token]
  B -->|not eligible| Q[Quarantine ledger]
```

The detailed send and receive paths, quarantine resolution and the external
interfaces are in [Design notes](../design.md).

## Repository layout

| Path | Content |
|---|---|
| `stellar/contracts/oft-adapter` | adapter and message codec |
| `stellar/contracts/quarantine` | quarantine ledger |
| `stellar/tests` | mock registry, permissioned token and endpoint, plus the integration tests |
| `evm/src` | adapter, quarantine, message library, interfaces |
| `evm/test` | Foundry tests and mocks (cheatcodes declared locally, no library dependency) |
| `examples` | what runs locally versus what needs a live LayerZero path |

## Tests

The Soroban tests register the real adapter and quarantine contracts in a Soroban test
environment and drive them with mock contracts that behave like a permissioned token (receiver
must be verified, frozen holders cannot send, compliance rejects by panicking). They cover send
(lock and burn), receive (deliver, quarantine, token rejection), replay, wrong peer, caller
checks, malformed messages, release, refund and ledger permissions.

The Foundry suite mirrors those cases for the EVM adapter and adds a fuzz test that an
unverified address never receives value.

Both suites assert the same 83-byte golden message.

## Not covered by tests

DVN verification and executor delivery on live networks, and a SEP-57 reference token.
