# Concepts and worked numbers

## The problem

A plain LayerZero OFT moves balances between chains without asking whether the receiver may hold
the token. A regulated token (SEP-57 on Stellar, ERC-3643 on EVM) may only be held by verified
investors. If the receiver is not verified on the destination chain, the token's own rules reject
the transfer, and a naive bridge either reverts forever or strands value.

Portage keeps value safe in that case: the adapter **quarantines** the transfer instead of
delivering or burning it, and the issuer decides what happens next.

## Pieces

| Piece | Role |
|---|---|
| Adapter | Entry point on each chain: `send` out, `lz_receive` / `lzReceive` in |
| Identity registry | The issuer's list of verified investors (`verify_identity` on Soroban, `isVerified` on EVM) |
| Regulated token | SEP-57 or ERC-3643 token whose own hooks may also reject a transfer |
| Quarantine ledger | Records of inbound transfers that failed; holds records, not tokens |
| Peer | The trusted remote adapter per LayerZero endpoint id (eid) |
| Issuer agent | The adapter admin or owner: sets peers, pauses sends, resolves quarantine |

## Lock mode and burn/mint mode

| | Lock | BurnMint |
|---|---|---|
| Send | tokens move from the holder into the adapter | tokens are burned |
| Receive | tokens move from the adapter to the recipient | tokens are minted |
| Needs | adapter is a verified holder | adapter may mint (and burn) |

## Worked example: a 300-token transfer that is quarantined

Lock mode on the destination. The adapter already holds 500 tokens locked by earlier sends.

1. A holder on the source chain sends 300 to `mallory`, who is not verified here.
2. The destination adapter checks the registry. `mallory` fails.
3. The adapter records a quarantine entry `id 0`, status `Pending`, amount 300.
4. Balances: adapter 500, `mallory` 0. Nothing moved, nothing burned.

Then the issuer chooses:

| Choice | Effect | Balances afterwards |
|---|---|---|
| Release (after `mallory` is verified) | entry becomes `Released`, adapter transfers 300 | adapter 200, `mallory` 300 |
| Refund | entry becomes `Refunded`, adapter sends a 300 message back to the origin sender | adapter 500 until the origin chain releases the matching 300 |

Resolving an entry twice is rejected: only `Pending` entries can be resolved. These numbers are
the ones asserted in `evm/test/PortageAdapter.t.sol` and `stellar/tests/src/tests.rs`.

## Worked example: the 83-byte message

A transfer of 1,000,000 base units to Stellar account recipient `0xaa..aa` from the EVM holder
`0x1111...1111`:

| Offset | Size | Field | Value |
|---|---|---|---|
| 0 | 1 | version | `01` |
| 1 | 1 | recipient kind | `01` (Stellar account) |
| 2 | 1 | sender kind | `00` (EVM or raw) |
| 3 | 32 | recipient | `aa` repeated 32 times |
| 35 | 16 | amount, big endian | `000000000000000000000000000f4240` (1,000,000 = 0xF4240) |
| 51 | 32 | origin sender | 12 zero bytes then `11` repeated 20 times |

Total 83 bytes. The Rust test `message_golden_vector`, the Solidity test
`test_message_goldenVector` and the SDK test "matches the golden vector" all assert these bytes.

## Amounts and decimals

Version 1 carries the amount unchanged. Every peer must use the same token decimals. A Soroban
token commonly uses 7 decimals while many EVM tokens use 6 or 18; converting to a shared decimal
count is a [Wave issue](wave-issues.md).

## Failure handling

| Event | Result |
|---|---|
| Sender not verified | `send` reverts before anything moves |
| Token hook rejects the send | `send` reverts (Soroban hooks reject by panicking) |
| Recipient not verified, or token rejects delivery | quarantine, message consumed |
| Recipient that is not an address on this chain | quarantine that can only be refunded |
| Malformed message or zero amount | receive reverts |
| Same message GUID twice | second delivery reverts |
| Message from an unregistered sender | reverts |
