# Message format (version 1)

| Offset | Size | Field |
|---|---|---|
| 0 | 1 | version, `1` |
| 1 | 1 | recipient kind: `0` EVM/raw, `1` Stellar account (G), `2` Stellar contract (C) |
| 2 | 1 | sender kind, same encoding |
| 3 | 32 | recipient (EVM addresses are left-padded with zeros) |
| 35 | 16 | amount, unsigned big endian |
| 51 | 32 | origin sender, used for refunds |
| 83 | any | reserved for a compliance attestation, ignored by version 1 |

Implementations: `stellar/contracts/oft-adapter/src/message.rs`, `evm/src/PortageMessage.sol`,
`src/message.ts` in the SDK. This is not the LayerZero OFT wire format: Portage peers talk to
Portage peers.

A Stellar address payload is the 32-byte ed25519 key (kind 1) or contract id hash (kind 2).
Muxed and `W` addresses are not representable in version 1.
