# Portage contracts

Portage moves a regulated token between Stellar and EVM chains over LayerZero and applies the
issuer's identity rules on both sides. This repository holds the contracts:

* a Soroban OFT-style adapter and a quarantine ledger for a SEP-57 token,
* a Solidity adapter and quarantine ledger for an ERC-3643 token (Foundry),
* one shared, versioned wire format used by both sides and by
  [`@portage667/portage-sdk`](https://github.com/portage667/portage-sdk).

## What works today

| Capability | Status |
|---|---|
| Send with identity check on the sender (Stellar and EVM) | Implemented |
| LayerZero EndpointV2 and receiver interfaces (Stellar and EVM) | Implemented; Stellar send exercised on testnet |
| Lock or burn on send, release or mint on receive | Implemented, both modes |
| Receive with identity check on the recipient | Implemented |
| Quarantine of an ineligible recipient, nothing burned | Implemented |
| Issuer release and refund of a quarantined transfer | Implemented |
| Pause of sends, peer registration, replay protection | Implemented |
| Soroban unit and integration tests (`cargo test`) | 25 tests, including the golden vector |
| Foundry tests (`forge test`) | 25 tests, including a fuzz test and the golden vector |

## What it does not do yet

* A transfer delivered between a Portage adapter on Stellar testnet and one on Sepolia has not been
  run yet; it is the first of the [Wave issues](wave-issues.md).
* Amounts are not converted between token decimals.
* The contracts are unaudited. Use testnet and local networks only.

## Where to start

| You are | Read |
|---|---|
| Deciding whether Portage fits your token | [Concepts](concepts.md), then [Token issuers](guides/issuers.md) |
| Deploying the contracts | [Integrators and deployers](guides/integrators.md) |
| Reviewing the code | [Reviewers and auditors](guides/reviewers.md), [Threat model](threat-model.md) |
| Contributing | [Setup](developer/setup.md), [Wave issues](wave-issues.md) |
