# Stellar contracts

## `OftAdapter` (`portage-oft-adapter`)

| Function | Caller | Effect |
|---|---|---|
| `__constructor(admin, token, registry, endpoint, quarantine, mode)` | deployer | store configuration |
| `set_peer(eid, peer: BytesN<32>)` | admin | register the trusted remote adapter |
| `set_paused(paused)` | admin | pause or resume sends |
| `set_delegate(delegate: Option<Address>)` | admin | who may configure DVNs and libraries for the adapter on the endpoint |
| `quote_send(from, dst_eid, recipient_kind, recipient, amount, options) -> MessagingFee` | anyone | fee in the endpoint's native token |
| `send(from, dst_eid, recipient_kind, recipient, amount, min_amount, options) -> BytesN<32>` | holder | verify sender, lock or burn, pay the messaging fee, dispatch; returns the GUID |
| `lz_receive(executor, origin, guid, message, extra_data, value)` | executor | clear the payload on the endpoint, then deliver or quarantine |
| `allow_initialize_path(origin)`, `next_nonce(src_eid, sender)` | endpoint | LayerZero path hooks; `0` means unordered |
| `release_quarantined(id)` | admin | verify recipient, deliver, mark `Released` |
| `refund_quarantined(id, payer, options)` | admin and payer | mark `Refunded`, message the origin chain |
| `peer(eid)`, `is_paused()`, `token()`, `mode()`, `quarantine()`, `endpoint()` | anyone | views |

Events: `Sent`, `Received`, `Quarantined`, `Released`, `Refunded`.

Errors (`Error`): `NotConfigured 1`, `Paused 2`, `UnknownPeer 3`, `InvalidAmount 4`,
`SenderNotVerified 5`, `BadMessage 6`, `BadRecipient 7`, `AlreadyProcessed 8`,
`SlippageExceeded 9`, `NotQuarantined 10`.

External interfaces the adapter calls are listed in [Design notes](../design.md#external-interfaces).

## `Quarantine` (`portage-quarantine`)

| Function | Caller | Effect |
|---|---|---|
| `__constructor(admin)` | deployer | |
| `set_adapter(adapter)` | admin, once | bind the adapter |
| `record(guid, src_eid, nonce, recipient, amount, sender_kind, sender) -> id` | adapter | create a `Pending` entry |
| `resolve(id, status) -> Entry` | adapter | `Released` or `Refunded`, only from `Pending` |
| `get(id)`, `count()`, `pending(start, limit)` | anyone | views |

Errors: `AlreadyInitialized 1`, `NotInitialized 2`, `UnknownEntry 3`, `NotPending 4`,
`InvalidAmount 5`, `DuplicateTransfer 6`.
