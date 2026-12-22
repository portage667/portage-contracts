# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- GitBook-ready documentation under `docs/` (`SUMMARY.md`, `.gitbook.yaml`).
- Golden message vector shared with the SDK in the Rust and Solidity tests.
- `scripts/create-issues.sh` to turn `docs/wave-issues.md` into GitHub issues.
- `.gitattributes` enforcing LF line endings.
- Stellar: `quote_send`, `set_delegate`, `allow_initialize_path`, `next_nonce`.
- EVM: `allowInitializePath`, `nextNonce`, `setDelegate`.
- Quarantine entries record the LayerZero GUID.

### Changed

- Stellar: the adapter uses the interface of LayerZero's deployed EndpointV2. `send` quotes and pays
  the fee, and `lz_receive` is called by an executor and clears the payload on the endpoint.
- Stellar: burn/mint mode calls the SEP-57 v0.4 `mint` and `burn` functions with the adapter as
  operator.
- Replay markers are keyed by GUID, so messages still arrive after a peer is replaced.
- A recipient that is not an address on the destination is quarantined and refundable instead of
  leaving the message undeliverable.
- EVM: `send` rejects amounts above the Soroban `i128` maximum.
- The Wave backlog moved to `docs/wave-issues.md` with acceptance criteria per issue.
- CI builds with `--locked`.

## [0.1.0] - 2026-12-08

### Added

- Soroban OFT adapter with identity pre-check on `send` and quarantine on `lz_receive`.
- Soroban quarantine ledger with issuer release and refund flows.
- EVM `PortageAdapter` and `Quarantine` for ERC-3643-style test tokens (Foundry).
- Shared version-1 Portage wire format (Stellar + EVM).
- Design notes, threat model, Wave issue backlog, and end-to-end example docs.
