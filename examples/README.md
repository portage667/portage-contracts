# Portage contracts examples

## Stellar testnet ↔ EVM testnet (honest scope)

### Local / CI (no LayerZero)

These are covered by automated tests today:

1. **Stellar** (`cd stellar && cargo test`): mock identity registry, SEP-41-like token, and LayerZero
   endpoint. Covers send pre-check, receive delivery, quarantine, release, and refund message
   dispatch.
2. **EVM** (`cd evm && forge test`): ERC-3643-style mocks for the same paths on `PortageAdapter`.

Both sides share the version-1 wire format documented in `docs/design.md`.

### Needs LayerZero on testnets

A full Stellar testnet ↔ Sepolia transfer additionally requires:

| Piece | Status in MVP |
|---|---|
| LayerZero V2 endpoint on Stellar | Adapter calls the EndpointV2 functions and exposes the OApp receiver functions (`docs/design.md`) |
| LayerZero V2 endpoint on EVM | Adapter implements `ILayerZeroReceiver` and `setDelegate` |
| DVN set + executor | Set a delegate, then configure via endpoint `setConfig`; SDK `buildUlnConfig` helps encode ULN config |
| Funded issuer + investor keys | Use env vars only (see `.env.example`) |

Suggested manual sequence once endpoints are wired:

```text
1. Deploy quarantine + adapter on Stellar testnet (stellar contract deploy)
2. Deploy quarantine + adapter on Sepolia (forge script)
3. set_adapter / setAdapter; verify adapter in registries; set peers both ways
4. Configure ≥2 required DVNs
5. Investor send on source; track GUID with portage-sdk getMessageStatus
6. If recipient ineligible → quarantine → issuer release or refund
```

Use [`portage-sdk/examples/stellar-to-sepolia.ts`](https://github.com/portage667/portage-sdk/blob/main/examples/stellar-to-sepolia.ts)
for the off-chain checklist without submitting cross-chain messages.
