# Reviewers and auditors

## Scope

| Path | Lines of interest |
|---|---|
| `stellar/contracts/oft-adapter/src/lib.rs` | `send`, `lz_receive`, `release_quarantined`, `refund_quarantined` |
| `stellar/contracts/oft-adapter/src/message.rs` | wire codec |
| `stellar/contracts/quarantine/src/lib.rs` | ledger, one-shot adapter binding |
| `evm/src/PortageAdapter.sol` | `send`, `lzReceive`, `release`, `refund` |
| `evm/src/Quarantine.sol`, `evm/src/PortageMessage.sol` | ledger, codec |

## Invariants the tests check

* An unverified recipient never receives value on receive (lock and burn/mint).
* A failed compliance check never burns value: it records a quarantine entry.
* A message GUID is consumed once.
* Only a payload verified by the endpoint is accepted; only the registered peer is accepted per eid.
* Only the adapter writes the quarantine ledger; only `Pending` entries can be resolved.
* The wire format is byte-identical on Rust, Solidity and TypeScript (golden vector).

## Known gaps

Listed in the [threat model](../threat-model.md): no rate limits, pause covers sends only, no
ownership transfer, no TTL extension for persistent entries on Soroban. CI runs the Soroban
and Foundry suites.
