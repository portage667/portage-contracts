# Threat model

Status: first draft for the 0.1 MVP. The contracts are **unaudited** and for testnet only.

## Assets

- Locked tokens in the adapter, or mint authority in burn/mint mode.
- The investor eligibility rules of the issuer.

## Trust assumptions

| Party | Trusted for | Impact if compromised |
|---|---|---|
| Issuer agent (adapter owner) | peers, pause, quarantine resolution | Can register a malicious peer and drain or mint without limit. Use a multisig. |
| LayerZero endpoint | authentic delivery | Can forge inbound messages. |
| DVN set | verifying source events | A colluding required set can forge messages. Configure at least two independent DVNs. |
| Executor | liveness only | Can delay delivery. |
| Identity registry and token | eligibility | A wrong registry lets ineligible holders receive value. |
| Remote adapter | burning or locking before sending | A bug there mints unbacked value here. |

## Threats and handling

| Threat | Handling |
|---|---|
| Forged inbound message | EVM: only the configured endpoint may call. Stellar: the endpoint must hold a verified hash of the same GUID and message |
| Message from an unregistered contract | Peer must match per source chain |
| Replay | The endpoint consumes each payload once; the adapter also stores the GUID as processed |
| Ineligible recipient | Quarantine, never delivery, never burn |
| Token rejects delivery | Caught, then quarantine |
| Recipient that is not an address on the destination | Quarantine that can only be refunded |
| Fee changes between simulation and execution (Stellar) | The holder authorizes the exact fee transfer, so a different fee fails authorization |
| Double resolution of an entry | Only `Pending` entries can be resolved |
| Reentrancy (EVM) | Guard on send, release and refund; processed flag set before external calls in receive |

## Ordering

Delivery is unordered. Version 1 messages are independent transfers, so ordering does not affect
balances.

## Known gaps

- No rate limits: a forged or buggy peer is not capped. This is the highest priority follow-up.
- Pause stops sends only. Inbound messages are still processed while paused.
- No ownership transfer or role separation.
- No TTL extension for persistent entries on Stellar. Archived processed-GUID entries must be
  restored before use; they are not deleted.
- Out of gas inside the EVM `try` delivery can push an eligible transfer into quarantine. The issuer
  can release it, so no value is lost.
- No invariant testing, no audit.
