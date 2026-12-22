# Integrators and deployers

## Constructor arguments

| Argument | Soroban `OftAdapter.__constructor` | EVM `PortageAdapter` constructor |
|---|---|---|
| admin / owner | `admin: Address` | `owner_` |
| token | SEP-41 / SEP-57 token contract | `IRegulatedToken` |
| identity registry | contract exposing `verify_identity(account)` (panics when unverified) | `IIdentityRegistry.isVerified(address)` |
| endpoint | LayerZero Stellar EndpointV2 | `ILayerZeroEndpointV2` |
| quarantine | quarantine contract | `IQuarantine` |
| mode | `Mode::Lock` or `Mode::BurnMint` | `Mode.Lock` or `Mode.BurnMint` |

The quarantine contract takes its admin / owner at construction and is bound to the adapter once
with `set_adapter` / `setAdapter`. The binding cannot be changed afterwards.

## Order of operations

1. Deploy the quarantine contract.
2. Deploy the adapter with the quarantine address.
3. Call `set_adapter` / `setAdapter` on the quarantine.
4. Verify the adapter in the identity registry (Lock) or grant mint and burn rights (BurnMint).
5. Set the delegate (`set_delegate` / `setDelegate`) and configure DVNs on the LayerZero endpoint of
   each chain.
6. Register peers in both directions: `set_peer` / `setPeer` with the remote adapter as 32 bytes.
   A peer opens the path, so do this last.

The [SDK](https://github.com/portage667/portage-sdk) generates the checklist
(`planDeploy`), the peer calls (`planWirePeers`) and the ULN config (`buildUlnConfig`).

## Building

```sh
# Soroban Wasm (soroban-sdk 30 needs stellar-cli 30)
cd stellar
stellar contract build

# EVM
cd ../evm
forge build
```

See [Setup and environment](../developer/setup.md) for toolchain versions.

## Sending

`send` takes the destination eid, a recipient kind (0 raw/EVM, 1 Stellar account, 2 Stellar
contract), the recipient as 32 bytes, the amount, a minimum amount and LayerZero options. The
sender must be verified and pays the messaging fee: `msg.value` on EVM, a transfer of the endpoint's
native token on Stellar. Read it first with `quoteSend` / `quote_send`. The
token's own compliance hooks run during the transfer.

On Soroban SEP-57 v0.4 has no `can_transfer` view; compliance runs in hooks that reject by
panicking. Pre-check a send by simulating the transfer through RPC `simulateTransaction`.

## Verified on testnet

On 2026-12-22 the Stellar adapter, deployed on testnet in Lock mode, set its delegate, reported a path
to its peer as initializable, quoted a fee and [sent a message](https://stellar.expert/explorer/testnet/tx/ac2687428c0b118e59173753b1d32c27859611af61b0d674595c453d75505ed5)
through LayerZero's EndpointV2 towards eid 40161. A two-way transfer with a deployed EVM adapter is
the first of the [Wave issues](../wave-issues.md).
