# EVM contracts

## `PortageAdapter`

| Function | Caller | Effect |
|---|---|---|
| `constructor(owner, token, registry, endpoint, quarantine, mode)` | deployer | immutable configuration |
| `setPeer(eid, peer)` / `setPaused(paused)` | owner | peer wiring, pause sends |
| `setDelegate(delegate)` | owner | who may configure DVNs and libraries for the adapter on the endpoint |
| `quoteSend(dstEid, recipient, recipientKind, amount, options)` | anyone | native messaging fee from the endpoint |
| `send(dstEid, recipientKind, recipient, amount, minAmount, options, refundAddress)` payable | holder | verify sender, transferFrom or burn, dispatch |
| `lzReceive(origin, guid, message, executor, extraData)` payable | endpoint | deliver, or quarantine |
| `release(id)` / `refund(id, options)` payable | owner | resolve a quarantine entry |

Errors: `NotOwner`, `NotEndpoint`, `Reentrancy`, `PausedError`, `UnknownPeer`, `InvalidAmount`,
`SlippageExceeded`, `SenderNotVerified`, `BadRecipient`, `AlreadyProcessed`, `TransferFailed`.

The adapter implements LayerZero's `ILayerZeroReceiver`: `allowInitializePath` is true only for the
registered peer, and `nextNonce` returns 0 (unordered delivery). Amounts above `type(int128).max`
are rejected because Soroban cannot represent them.

## `Quarantine`

`setAdapter` (owner, once), `record`, `resolve` (adapter only), `get`, `count`. Errors: `NotOwner`,
`NotAdapter`, `AdapterAlreadySet`, `UnknownEntry`, `NotPending`, `InvalidAmount`,
`DuplicateTransfer`.
