# Wave issues

Open tasks, each sized for one contributor in a one-week Wave sprint.
Points: Trivial 100, Medium 150, High 200.

Every task starts from the same setup and must keep CI green:

```sh
cd stellar
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked

cd ../evm
forge test -vv
```

`scripts/create-issues.sh` turns each `## ` section of this page into a GitHub
issue, so keep the layout: a commit-style title, the `Complexity` and `Type`
lines, then `### Summary`, `### Acceptance Criteria` and `### Tech Stack`.

---

## test(e2e): testnet transfer from Stellar to Sepolia and back

- Complexity: High
- Type: test

### Summary

Both adapters implement LayerZero's endpoint and receiver interfaces and are tested against mock
endpoints. Run the full path on testnets: deploy the adapters with test tokens on Stellar testnet
(eid 40600) and Sepolia (eid 40161), configure DVNs, register peers, and send in both directions,
including one transfer to an unverified recipient that is quarantined and then refunded. Turn the
steps into scripts another contributor can repeat with throwaway keys.

Affected files: new `scripts/testnet/`, `examples/TESTNET.md`, `docs/design.md`.

Test command: the new scripts, plus `cd stellar && cargo test --workspace --locked` and
`cd evm && forge test -vv`

### Acceptance Criteria

- [ ] Scripts read RPC URLs and keys from the variables in `.env.example` and print no secret.
- [ ] A delivered transfer in each direction, with both transaction hashes and the GUID in the PR.
- [ ] A quarantined transfer that is refunded to the origin sender, with hashes in the PR.
- [ ] `examples/TESTNET.md` lists the execution options and fees that worked.
- [ ] Any interface difference found is fixed in the adapter and covered by a mock-based test.

### Tech Stack

Rust (Soroban), Solidity, Foundry, Stellar CLI 30, LayerZero V2.

## feat(contracts): enforced execution options per destination

- Complexity: Medium
- Type: feature

### Summary

Senders pass LayerZero execution options themselves. If they ask for too little gas, the executor
cannot deliver until someone retries by hand. Let the admin store minimum options per destination
eid on both adapters and combine them with the caller's options, as LayerZero's `OAppOptionsType3`
does.

Affected files: `stellar/contracts/oft-adapter/src/lib.rs`, `stellar/tests/src/tests.rs`,
`evm/src/PortageAdapter.sol`, `evm/test/PortageAdapter.t.sol`, `docs/reference/`.

Test command: `cd stellar && cargo test --workspace --locked` and `cd evm && forge test -vv`

### Acceptance Criteria

- [ ] Only the admin or owner sets enforced options, and only type 3 options are accepted.
- [ ] `quote_send` / `quoteSend`, `send` and refunds all use the combined options.
- [ ] A send with empty caller options uses the enforced options.
- [ ] Tests cover combine, override by eid, and an unauthorized caller, on both chains.

### Tech Stack

Rust (Soroban), Solidity, Foundry.

## feat(contracts): rate limit per peer on both adapters

- Complexity: High
- Type: feature

### Summary

A compromised or buggy peer can currently move or mint an unlimited amount. Add a per-eid limit
over a rolling window, configured by the issuer agent, enforced on `send` and on receive in both
adapters. Decide what an over-limit inbound message does: it must be quarantined, not lost and
not reverted.

Affected files: `stellar/contracts/oft-adapter/src/lib.rs`, `evm/src/PortageAdapter.sol`, tests
on both sides, `docs/threat-model.md`.

Test command: `cd stellar && cargo test --workspace --locked` and `cd evm && forge test -vv`

### Acceptance Criteria

- [ ] The admin or owner sets and reads a limit and window per eid.
- [ ] `send` over the limit reverts; the window resets after its length.
- [ ] An inbound transfer over the limit is quarantined with a test showing no value is lost.
- [ ] Both chains share the same semantics and the same documented defaults (no limit until set).
- [ ] `docs/threat-model.md` moves rate limits out of "Known gaps".

### Tech Stack

Rust (Soroban), Solidity, Foundry.

## feat(stellar): extend the TTL of persistent entries

- Complexity: Medium
- Type: feature

### Summary

Peers, processed GUIDs and quarantine entries are persistent storage and can be archived.
Extend their TTL on read and write with documented thresholds so a long-lived quarantine entry is
not archived while waiting for the issuer.

Affected files: `stellar/contracts/oft-adapter/src/lib.rs`,
`stellar/contracts/quarantine/src/lib.rs`, `stellar/tests/src/tests.rs`.

Test command: `cd stellar && cargo test --workspace --locked`

### Acceptance Criteria

- [ ] `extend_ttl` is called for peers, processed GUIDs and quarantine entries, with named
      constants for threshold and extension.
- [ ] Tests advance the ledger sequence and assert live-until values.
- [ ] Instance storage TTL is extended on state-changing calls.
- [ ] `docs/threat-model.md` removes the TTL item from "Known gaps".

### Tech Stack

Rust, `soroban-sdk` 30 test utilities (`env.ledger()`, `storage().persistent().get_ttl`).

## feat(contracts): pause inbound messages and two-step ownership transfer

- Complexity: Medium
- Type: feature

### Summary

Pausing stops sends only, and the admin or owner cannot be rotated. Add an inbound pause that
quarantines new deliveries instead of reverting them, and a two-step ownership transfer (propose,
accept) on both chains and on both quarantine contracts.

Affected files: `stellar/contracts/oft-adapter/src/lib.rs`,
`stellar/contracts/quarantine/src/lib.rs`, `evm/src/PortageAdapter.sol`, `evm/src/Quarantine.sol`,
tests on both sides.

Test command: `cd stellar && cargo test --workspace --locked` and `cd evm && forge test -vv`

### Acceptance Criteria

- [ ] With inbound paused, `lz_receive` / `lzReceive` records a quarantine entry and emits an event.
- [ ] Ownership moves only after the proposed address accepts; the old owner loses access.
- [ ] Both chains have tests for pause, resume, propose, accept and an unauthorized caller.
- [ ] README and `docs/guides/issuers.md` describe the new controls.

### Tech Stack

Rust (Soroban), Solidity, Foundry.

## feat(contracts): convert amounts through shared decimals

- Complexity: Medium
- Type: feature

### Summary

Version 1 carries the amount unchanged, so every peer must use the same decimals. Soroban tokens
commonly use 7 decimals and EVM tokens 6 or 18. Add a configured local decimals value and a
shared decimals value, convert on send and receive, and reject sends whose dust would be lost.

Affected files: `stellar/contracts/oft-adapter/src/lib.rs`,
`stellar/contracts/oft-adapter/src/message.rs`, `evm/src/PortageAdapter.sol`,
`evm/src/PortageMessage.sol`, `docs/reference/message-format.md`, the SDK golden vector.

Test command: `cd stellar && cargo test --workspace --locked` and `cd evm && forge test -vv`

### Acceptance Criteria

- [ ] A 7-decimal Soroban token and an 18-decimal EVM token transfer the same economic amount.
- [ ] Amounts that do not convert exactly are rejected on send (no silent rounding).
- [ ] The golden message vector is updated in Rust, Solidity and the SDK in the same PR.
- [ ] `docs/concepts.md` shows a worked conversion.

### Tech Stack

Rust (Soroban), Solidity, Foundry.

## test(evm): invariant tests for value conservation

- Complexity: Medium
- Type: test

### Summary

Unit tests cover single paths. Add a Foundry invariant suite with a handler that mixes inbound
deliveries (to verified and unverified recipients), release and refund, and assert that the
adapter's locked balance always covers the sum of pending quarantine amounts.

Affected files: `evm/test/` (new `Invariants.t.sol` and a handler), `evm/test/utils/Test.sol`
(declare the invariant cheatcodes it needs).

Test command: `cd evm && forge test -vv`

### Acceptance Criteria

- [ ] The handler covers deliver, release, refund and verification changes.
- [ ] Invariant: `token.balanceOf(adapter) >= sum(pending quarantine amounts)` in Lock mode.
- [ ] Invariant: no unverified address holds value that arrived through `lzReceive`.
- [ ] The suite runs in the existing CI job.

### Tech Stack

Solidity, Foundry invariant testing.

## test(stellar): run the adapter against a SEP-57 reference token

- Complexity: Medium
- Type: test

### Summary

The tests use mocks that mimic SEP-57 behaviour. Add integration tests against a real SEP-57
implementation (OpenZeppelin Stellar Contracts RWA token and identity registry), in both Lock and
BurnMint mode, with the adapter holding the operator role.

Affected files: `stellar/tests/` (new test module and dev-dependencies),
`stellar/contracts/oft-adapter/src/lib.rs` if a signature differs, `docs/design.md`.

Test command: `cd stellar && cargo test --workspace --locked`

### Acceptance Criteria

- [ ] Send, receive, quarantine, release and refund tests pass against the real token and registry.
- [ ] Any signature mismatch and its fix are documented in `docs/design.md`.
- [ ] Dependency versions are pinned and `Cargo.lock` is updated.

### Tech Stack

Rust, `soroban-sdk` 30 testutils, OpenZeppelin Stellar Contracts.

## docs(stellar): measure resource costs of send and lz_receive

- Complexity: Trivial
- Type: docs

### Summary

Integrators need fee estimates. Register the compiled Wasm in a test (native registration skips
VM costs), print `env.cost_estimate().resources()` for `send` and `lz_receive` in lock and
burn/mint modes, and add a table with the command that produced it.

Affected files: `stellar/tests/src/` (new cost test), `README.md`.

Test command: `cd stellar && cargo test --workspace --locked -- --nocapture`

### Acceptance Criteria

- [ ] The test builds from the release Wasm and asserts the numbers are non-zero.
- [ ] The README table lists instructions, read bytes and write bytes per call.
- [ ] The README states the soroban-sdk version the numbers were measured with.

### Tech Stack

Rust, `soroban-sdk` 30 `cost_estimate`.
