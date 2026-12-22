# Portage design

## Goal

Move a regulated token (SEP-57 on Stellar, ERC-3643 on EVM) between chains over LayerZero V2
without ever delivering it to a holder the issuer has not approved, and without ever destroying
value because a compliance check failed.

## Components

| Component | Stellar | EVM |
|---|---|---|
| Adapter | `stellar/contracts/oft-adapter` | `evm/src/PortageAdapter.sol` |
| Quarantine ledger | `stellar/contracts/quarantine` | `evm/src/Quarantine.sol` |
| Message codec | `message.rs` | `PortageMessage.sol` |

## Message format (version 1)

| Offset | Size | Field |
|---|---|---|
| 0 | 1 | version, `1` |
| 1 | 1 | recipient kind: `0` EVM/raw, `1` Stellar account (G), `2` Stellar contract (C) |
| 2 | 1 | sender kind, same encoding |
| 3 | 32 | recipient |
| 35 | 16 | amount, unsigned big endian |
| 51 | 32 | origin sender, used for refunds |
| 83 | any | reserved for a compliance attestation, ignored by version 1 |

This is **not** the LayerZero OFT wire format. Portage peers only talk to Portage peers.

## Send path

1. The sender authorizes the call.
2. The adapter rejects when paused, when the amount is invalid or below `min_amount`, or when the
   sender is not verified in the identity registry.
3. Lock mode transfers the tokens into the adapter; burn/mint mode burns them. The token's own
   compliance hooks run here. They reject by panicking, which reverts the whole send.
4. The adapter hands the message to the endpoint for the registered peer.

## Receive path

1. EVM (push): only the endpoint may call `lzReceive`. Stellar (pull): an executor calls `lz_receive`
   on the adapter and the adapter calls `clear` on the endpoint, which panics unless the DVNs verified
   exactly this GUID and message. Soroban forbids reentrancy, so LayerZero uses pull delivery there.
2. The source peer must match and the GUID must be new.
3. If the recipient is verified **and** the token accepts the delivery, the recipient gets the value.
4. Otherwise a quarantine entry is recorded. The message counts as consumed.

Messages with a wrong version, a wrong length or a zero amount revert. A Portage peer never produces
them, and they carry no value that could be returned.

A recipient that cannot be an address on this chain (for example an EVM address sent to Stellar), or
that is the adapter itself, is quarantined with the adapter as the recorded recipient. Such an entry
cannot be released, only refunded to the origin sender.

## Quarantine resolution

Only the issuer agent can resolve an entry, through the adapter:

- **Release**: the recipient must now be verified; value is delivered.
- **Refund**: a new message goes back to the source chain with the origin sender as recipient.
  The origin chain applies its own receive checks, so a refund to a sender who lost eligibility is
  quarantined there.

The quarantine contract holds records, not tokens. A regulated token may only be held by verified
accounts, so value stays in the adapter (lock mode) or is simply not minted yet (burn/mint mode).

## Integration requirements

- Lock mode: the adapter address must be a verified holder in the identity registry.
- Burn/mint mode: the adapter needs mint and burn rights, usually the operator (SEP-57) or agent
  (ERC-3643) role.
- All peers must use the same token decimals. Version 1 does not convert shared decimals.

## External interfaces

- **Stellar LayerZero endpoint.** The adapter declares the subset of EndpointV2 it calls (`quote`,
  `send`, `clear`, `native_token`, `set_delegate`). Names, argument order and struct fields were
  checked on 2026-12-22 against the contract spec of the deployed testnet endpoint
  `CALTBA5S6GRJEHAXFP45LGGLKWWAF7HTZCPNUBUJF2HWWRRLQNV35AIV`. The messaging fee is transferred to
  the endpoint in its native token before `send`.
- **Stellar receiver.** `lz_receive(executor, origin, guid, message, extra_data, value)`,
  `allow_initialize_path(origin)` and `next_nonce(src_eid, sender)` match LayerZero's Stellar OApp.
  Portage messages carry no native value, so `value` is not collected from the executor.
- **EVM LayerZero endpoint.** The structs and functions follow `ILayerZeroEndpointV2` and
  `ILayerZeroReceiver` from the LayerZero V2 repository.
- **Identity registry.** SEP-57 `verify_identity(account)`, which panics for unverified accounts, and
  ERC-3643 `isVerified(address)`.
- **Mint and burn.** SEP-57 v0.4 `mint(to, amount, operator)` and `burn(user_address, amount,
  operator)`, with the adapter as operator. ERC-3643 `mint(to, amount)` and `burn(from, amount)`.

## Storage and TTL

Peers, processed nonces and quarantine entries are persistent storage. Version 1 does not extend
TTLs; see the backlog.
