# Token issuers

This guide is for the party that issues the regulated token and runs its identity registry.

## What you control

| Control | Soroban | EVM |
|---|---|---|
| Register the trusted remote adapter for a chain | `set_peer(eid, peer)` | `setPeer(eid, peer)` |
| Stop outgoing transfers | `set_paused(true)` | `setPaused(true)` |
| Deliver a quarantined transfer after verification | `release_quarantined(id)` | `release(id)` |
| Return a quarantined transfer to its origin | `refund_quarantined(id, payer, options)` | `refund(id, options)` (pay the fee with `msg.value`) |

Only the admin (Soroban) or owner (EVM) set at deployment may call these. Use a multisig. A
compromised admin can register a malicious peer; see the [threat model](../threat-model.md).

## Before you deploy

1. Decide the mode per chain: Lock if the token already exists there, BurnMint if the adapter may
   mint and burn.
2. In Lock mode, verify the **adapter address** in the identity registry so it can hold tokens.
3. In BurnMint mode, grant the adapter mint and burn rights on the token.
4. Keep the token decimals identical on every chain (version 1 does not convert).
5. Set the endpoint delegate (`set_delegate` / `setDelegate`) and configure at least two independent
   required DVNs on each LayerZero path before registering peers. A peer opens the path.

## Day-to-day operation

* An ineligible receiver shows up as a `Quarantined` event with an entry id. Verify the
  investor in your registry, then call release; or refund to the sender.
* An entry whose recorded recipient is the adapter had a recipient this chain cannot represent. It
  cannot be released; refund it.
* A refund goes to the origin chain as a new message. The origin chain applies its own receive
  checks, so a refund to a sender who lost eligibility is quarantined there.
* Pausing stops sends only. Inbound messages are still processed (listed as a follow-up in the
  [Wave issues](../wave-issues.md)).

## Limits to be aware of

The contracts are unaudited and suitable for testnet and local evaluation today.
