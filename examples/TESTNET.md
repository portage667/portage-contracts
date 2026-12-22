# Testnet: Stellar ↔ Sepolia

End-to-end outline for Portage MVP. **Testnet only.** Confirm LayerZero endpoint addresses against
current LayerZero docs before broadcasting.

## Endpoint IDs

| Chain | EID | Docs |
|---|---|---|
| Stellar testnet | `40600` | https://docs.layerzero.network/v2/deployments/chains/stellar-testnet |
| Sepolia | `40161` | LayerZero V2 deployments |

## 1. Deploy Stellar

```sh
cd stellar
stellar contract build --manifest-path contracts/quarantine/Cargo.toml
stellar contract build --manifest-path contracts/oft-adapter/Cargo.toml

# Deploy quarantine, then adapter (pass token, registry, endpoint, quarantine, mode).
# Bind quarantine.set_adapter to the adapter id.
# Register the adapter as a verified holder if using Lock mode.
```

Use a SEP-57 (or mock) identity registry and regulated token you control on testnet.

## 2. Deploy EVM (Sepolia)

```sh
cd evm
forge build
# forge create Quarantine --constructor-args $ISSUER
# forge create PortageAdapter --constructor-args $ISSUER $TOKEN $REGISTRY $ENDPOINT $QUARANTINE $MODE
# quarantine.setAdapter(adapter)
# adapter.setPeer(40600, bytes32(stellarAdapterPayload))
```

## 3. Wire peers

Use `@portage667/portage-sdk`:

```ts
import { EID, planWirePeers, stellarContractAsPeer } from "@portage667/portage-sdk";
console.log(planWirePeers({
  localChain: "evm",
  localAdapter: "0x...",
  remotePeer: stellarContractAsPeer("C..."),
  dstEid: EID.stellarTestnet,
}));
```

Configure at least two independent DVNs for anything beyond a personal smoke test
(`docs/threat-model.md`).

## 4. Send and track

```sh
cd ../portage-sdk   # sibling clone
cp examples/testnet.config.json examples/my.config.json
# fill addresses, then:
npx tsx examples/stellar-to-sepolia.ts
```

Pre-check the sender (registry + optional simulation), invoke `send` on the source adapter,
then poll LayerZero Scan with the message GUID (`getMessageStatus` / `waitForDelivery`).

## 5. Quarantine

If the destination recipient is not verified, the receive path records a quarantine entry and
does not mint/transfer. The issuer later calls `release_quarantined` / `release` after
verification, or `refund_quarantined` / `refund` to return value to the origin chain.
