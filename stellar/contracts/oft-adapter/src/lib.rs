#![no_std]
#![allow(clippy::too_many_arguments)] // `send` mirrors the OFT send parameters
//! Portage OFT adapter for Soroban.
//!
//! Moves a SEP-57 regulated token across chains through a LayerZero endpoint and enforces the
//! issuer's identity rules on both sides:
//!
//! * `send` requires the sender to be verified in the identity registry and lets the token's
//!   own compliance hooks run (they reject by panicking, so a failing transfer reverts the send
//!   before any message leaves the chain).
//! * `lz_receive` delivers to the recipient only when the recipient is verified and the token
//!   accepts the transfer. Otherwise the transfer is recorded in the quarantine ledger and no
//!   value is delivered or destroyed.
//!
//! LayerZero on Stellar delivers in pull mode: the executor calls `lz_receive` here, and the adapter
//! calls `clear` on the endpoint, which checks the payload against the hash the DVNs verified. The
//! [`Endpoint`] trait below is the subset of the deployed EndpointV2 the adapter uses (see
//! docs/design.md).

use soroban_sdk::{
    contract, contractclient, contracterror, contractevent, contractimpl, contracttype,
    panic_with_error, token, Address, Bytes, BytesN, Env,
};

pub mod message;

use message::Message;

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    NotConfigured = 1,
    Paused = 2,
    UnknownPeer = 3,
    InvalidAmount = 4,
    SenderNotVerified = 5,
    BadMessage = 6,
    BadRecipient = 7,
    AlreadyProcessed = 8,
    SlippageExceeded = 9,
    NotQuarantined = 10,
}

/// How value is represented while it is away from this chain.
#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum Mode {
    /// Tokens are locked in the adapter on send and released on receive.
    Lock,
    /// Tokens are burned on send and minted on receive. The adapter must be the token's minter.
    BurnMint,
}

/// Inbound packet origin (LayerZero `Origin`).
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Origin {
    pub nonce: u64,
    pub sender: BytesN<32>,
    pub src_eid: u32,
}

/// Outbound packet parameters (LayerZero `MessagingParams`).
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MessagingParams {
    pub dst_eid: u32,
    pub message: Bytes,
    pub options: Bytes,
    pub pay_in_zro: bool,
    pub receiver: BytesN<32>,
}

/// Messaging fee (LayerZero `MessagingFee`). Portage pays in the native token only.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MessagingFee {
    pub native_fee: i128,
    pub zro_fee: i128,
}

/// Send receipt (LayerZero `MessagingReceipt`).
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MessagingReceipt {
    pub fee: MessagingFee,
    pub guid: BytesN<32>,
    pub nonce: u64,
}

/// The functions of LayerZero's Stellar EndpointV2 that the adapter calls.
#[contractclient(name = "EndpointClient")]
pub trait Endpoint {
    fn quote(env: Env, sender: Address, params: MessagingParams) -> MessagingFee;
    /// The fee must already have been transferred to the endpoint in `native_token`.
    fn send(
        env: Env,
        sender: Address,
        params: MessagingParams,
        refund_address: Address,
    ) -> MessagingReceipt;
    /// Consume a verified payload. Panics unless `guid` and `message` match the verified hash.
    fn clear(
        env: Env,
        caller: Address,
        origin: Origin,
        receiver: Address,
        guid: BytesN<32>,
        message: Bytes,
    );
    fn native_token(env: Env) -> Address;
    fn set_delegate(env: Env, oapp: Address, new_delegate: Option<Address>);
}

/// Identity registry as exposed by SEP-57 / OpenZeppelin RWA style registries.
/// `verify_identity` panics when the account is not verified.
#[contractclient(name = "RegistryClient")]
pub trait IdentityRegistry {
    fn verify_identity(env: Env, account: Address);
}

/// SEP-57 supply functions (BurnMint mode only). The adapter passes itself as `operator`, so it
/// must hold the token's mint and burn role.
#[contractclient(name = "SupplyClient")]
pub trait RegulatedSupply {
    fn mint(env: Env, to: Address, amount: i128, operator: Address);
    fn burn(env: Env, user_address: Address, amount: i128, operator: Address);
}

#[contractclient(name = "QuarantineClient")]
pub trait QuarantineLedger {
    fn record(
        env: Env,
        guid: BytesN<32>,
        src_eid: u32,
        nonce: u64,
        recipient: Address,
        amount: i128,
        sender_kind: u32,
        sender: BytesN<32>,
    ) -> u64;
    fn resolve(env: Env, id: u64, status: QStatus) -> QEntry;
}

// Mirrors of the quarantine contract's types (same XDR shape).
#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum QStatus {
    Pending,
    Released,
    Refunded,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QEntry {
    pub id: u64,
    pub guid: BytesN<32>,
    pub src_eid: u32,
    pub nonce: u64,
    pub recipient: Address,
    pub amount: i128,
    pub sender_kind: u32,
    pub sender: BytesN<32>,
    pub status: QStatus,
}

#[contracttype]
#[derive(Clone)]
struct Config {
    admin: Address,
    token: Address,
    registry: Address,
    endpoint: Address,
    quarantine: Address,
    mode: Mode,
}

#[contracttype]
enum Key {
    Config,
    Paused,
    Peer(u32),
    Processed(BytesN<32>),
}

#[contractevent]
pub struct Sent {
    #[topic]
    pub dst_eid: u32,
    #[topic]
    pub from: Address,
    pub recipient: BytesN<32>,
    pub amount: i128,
    pub guid: BytesN<32>,
}

#[contractevent]
pub struct Received {
    #[topic]
    pub src_eid: u32,
    #[topic]
    pub to: Address,
    pub amount: i128,
    pub nonce: u64,
}

#[contractevent]
pub struct Quarantined {
    #[topic]
    pub src_eid: u32,
    #[topic]
    pub to: Address,
    pub amount: i128,
    pub nonce: u64,
    pub id: u64,
}

#[contractevent]
pub struct Released {
    #[topic]
    pub id: u64,
    pub to: Address,
    pub amount: i128,
}

#[contractevent]
pub struct Refunded {
    #[topic]
    pub id: u64,
    pub dst_eid: u32,
    pub amount: i128,
    pub guid: BytesN<32>,
}

#[contract]
pub struct OftAdapter;

#[contractimpl]
impl OftAdapter {
    pub fn __constructor(
        env: &Env,
        admin: Address,
        token: Address,
        registry: Address,
        endpoint: Address,
        quarantine: Address,
        mode: Mode,
    ) {
        env.storage().instance().set(
            &Key::Config,
            &Config {
                admin,
                token,
                registry,
                endpoint,
                quarantine,
                mode,
            },
        );
    }

    // ----- issuer agent controls -----

    /// Register the trusted remote OApp for a chain. Messages from any other sender are rejected.
    pub fn set_peer(env: &Env, eid: u32, peer: BytesN<32>) {
        cfg(env).admin.require_auth();
        env.storage().persistent().set(&Key::Peer(eid), &peer);
    }

    pub fn set_paused(env: &Env, paused: bool) {
        cfg(env).admin.require_auth();
        env.storage().instance().set(&Key::Paused, &paused);
    }

    /// Set the address allowed to configure DVNs, executor and libraries for this adapter on the
    /// LayerZero endpoint. `None` removes the delegate.
    pub fn set_delegate(env: &Env, delegate: Option<Address>) {
        let c = cfg(env);
        c.admin.require_auth();
        EndpointClient::new(env, &c.endpoint)
            .set_delegate(&env.current_contract_address(), &delegate);
    }

    /// Deliver a quarantined transfer after the recipient has been verified. An entry whose
    /// recipient could not be represented on this chain can only be refunded.
    pub fn release_quarantined(env: &Env, id: u64) {
        let c = cfg(env);
        c.admin.require_auth();
        let entry = QuarantineClient::new(env, &c.quarantine).resolve(&id, &QStatus::Released);
        if entry.recipient == env.current_contract_address() {
            panic_with_error!(env, Error::BadRecipient);
        }
        // Delivery must succeed: the agent only releases after the recipient is eligible.
        RegistryClient::new(env, &c.registry).verify_identity(&entry.recipient);
        deliver(env, &c, &entry.recipient, entry.amount);
        Released {
            id,
            to: entry.recipient,
            amount: entry.amount,
        }
        .publish(env);
    }

    /// Return a quarantined transfer to its origin chain. Value is released back to the sender
    /// through a message to the source peer, never burned. `payer` pays the messaging fee.
    pub fn refund_quarantined(env: &Env, id: u64, payer: Address, options: Bytes) {
        let c = cfg(env);
        c.admin.require_auth();
        payer.require_auth();
        let entry = QuarantineClient::new(env, &c.quarantine).resolve(&id, &QStatus::Refunded);
        let me = env.current_contract_address();
        let (me_kind, me_bytes) = address_to_bytes(env, &me);
        let msg = message::encode(
            env,
            &Message {
                recipient_kind: entry.sender_kind as u8,
                sender_kind: me_kind,
                recipient: entry.sender.clone(),
                amount: entry.amount as u128,
                sender: me_bytes,
            },
        );
        let guid = dispatch(env, &c, entry.src_eid, &payer, msg, options);
        Refunded {
            id,
            dst_eid: entry.src_eid,
            amount: entry.amount,
            guid,
        }
        .publish(env);
    }

    // ----- send path -----

    /// Messaging fee for a `send` with the same arguments, in the endpoint's native token.
    pub fn quote_send(
        env: &Env,
        from: Address,
        dst_eid: u32,
        recipient_kind: u32,
        recipient: BytesN<32>,
        amount: i128,
        options: Bytes,
    ) -> MessagingFee {
        let c = cfg(env);
        let msg = transfer_message(env, &from, recipient_kind, &recipient, amount);
        let params = messaging_params(env, dst_eid, msg, options);
        EndpointClient::new(env, &c.endpoint).quote(&env.current_contract_address(), &params)
    }

    /// Send `amount` of the regulated token from `from` to `recipient` on chain `dst_eid`.
    /// `from` also pays the messaging fee; the exact fee is part of what `from` authorizes.
    ///
    /// Reverts when the sender is not verified, when the token's compliance rules reject the
    /// transfer (lock mode) or burn, or when fewer than `min_amount` tokens would arrive.
    pub fn send(
        env: &Env,
        from: Address,
        dst_eid: u32,
        recipient_kind: u32,
        recipient: BytesN<32>,
        amount: i128,
        min_amount: i128,
        options: Bytes,
    ) -> BytesN<32> {
        let c = cfg(env);
        from.require_auth();
        if is_paused(env) {
            panic_with_error!(env, Error::Paused);
        }
        let msg = transfer_message(env, &from, recipient_kind, &recipient, amount);
        if amount < min_amount {
            panic_with_error!(env, Error::SlippageExceeded);
        }
        if RegistryClient::new(env, &c.registry)
            .try_verify_identity(&from)
            .is_err()
        {
            panic_with_error!(env, Error::SenderNotVerified);
        }

        let me = env.current_contract_address();
        match c.mode {
            Mode::Lock => token::Client::new(env, &c.token).transfer(&from, &me, &amount),
            Mode::BurnMint => SupplyClient::new(env, &c.token).burn(&from, &amount, &me),
        }

        let guid = dispatch(env, &c, dst_eid, &from, msg, options);
        Sent {
            dst_eid,
            from,
            recipient,
            amount,
            guid: guid.clone(),
        }
        .publish(env);
        guid
    }

    // ----- receive path -----

    /// Called by a LayerZero executor to deliver a verified inbound message.
    ///
    /// Any executor may call this. Authenticity comes from `clear`: the endpoint panics unless the
    /// DVNs verified exactly this `guid` and `message` for this origin and receiver, and it consumes
    /// the payload. Never reverts because of compliance: an ineligible or unusable recipient is
    /// quarantined so the message is consumed and no value is lost.
    ///
    /// Portage messages carry no native value, so `value` is not collected from the executor.
    pub fn lz_receive(
        env: &Env,
        executor: Address,
        origin: Origin,
        guid: BytesN<32>,
        message: Bytes,
        _extra_data: Bytes,
        _value: i128,
    ) {
        let c = cfg(env);
        executor.require_auth();
        if !is_peer(env, &origin) {
            panic_with_error!(env, Error::UnknownPeer);
        }
        let me = env.current_contract_address();
        EndpointClient::new(env, &c.endpoint).clear(&me, &origin, &me, &guid, &message);

        // The endpoint already consumes each payload once. This marker is defence in depth. It is
        // keyed by GUID because nonces restart when a peer is replaced.
        let Origin { nonce, src_eid, .. } = origin;
        let processed = Key::Processed(guid.clone());
        if env.storage().persistent().has(&processed) {
            panic_with_error!(env, Error::AlreadyProcessed);
        }
        env.storage().persistent().set(&processed, &true);

        let m = message::decode(env, &message);
        if m.amount == 0 || m.amount > i128::MAX as u128 {
            panic_with_error!(env, Error::InvalidAmount);
        }
        let amount = m.amount as i128;
        // A recipient that is not an address on this chain is recorded against the adapter itself:
        // it can never be released, only refunded to the origin sender.
        let recipient =
            address_from_bytes(env, m.recipient_kind, &m.recipient).unwrap_or(me.clone());

        let eligible = recipient != me
            && RegistryClient::new(env, &c.registry)
                .try_verify_identity(&recipient)
                .is_ok();
        if eligible && try_deliver(env, &c, &recipient, amount) {
            Received {
                src_eid,
                to: recipient,
                amount,
                nonce,
            }
            .publish(env);
            return;
        }

        let id = QuarantineClient::new(env, &c.quarantine).record(
            &guid,
            &src_eid,
            &nonce,
            &recipient,
            &amount,
            &(m.sender_kind as u32),
            &m.sender,
        );
        Quarantined {
            src_eid,
            to: recipient,
            amount,
            nonce,
            id,
        }
        .publish(env);
    }

    /// LayerZero hook: the endpoint accepts a first message only on a path to a registered peer.
    pub fn allow_initialize_path(env: &Env, origin: Origin) -> bool {
        is_peer(env, &origin)
    }

    /// LayerZero hook: `0` means unordered delivery.
    pub fn next_nonce(_env: &Env, _src_eid: u32, _sender: BytesN<32>) -> u64 {
        0
    }

    // ----- views -----

    pub fn endpoint(env: &Env) -> Address {
        cfg(env).endpoint
    }

    pub fn peer(env: &Env, eid: u32) -> Option<BytesN<32>> {
        env.storage().persistent().get(&Key::Peer(eid))
    }

    pub fn is_paused(env: &Env) -> bool {
        is_paused(env)
    }

    pub fn token(env: &Env) -> Address {
        cfg(env).token
    }

    pub fn mode(env: &Env) -> Mode {
        cfg(env).mode
    }

    pub fn quarantine(env: &Env) -> Address {
        cfg(env).quarantine
    }
}

fn cfg(env: &Env) -> Config {
    env.storage()
        .instance()
        .get(&Key::Config)
        .unwrap_or_else(|| panic_with_error!(env, Error::NotConfigured))
}

fn is_paused(env: &Env) -> bool {
    env.storage().instance().get(&Key::Paused).unwrap_or(false)
}

fn is_peer(env: &Env, origin: &Origin) -> bool {
    env.storage()
        .persistent()
        .get::<_, BytesN<32>>(&Key::Peer(origin.src_eid))
        .is_some_and(|peer| peer == origin.sender)
}

/// Validate and encode an outbound transfer from `from`.
fn transfer_message(
    env: &Env,
    from: &Address,
    recipient_kind: u32,
    recipient: &BytesN<32>,
    amount: i128,
) -> Bytes {
    if amount <= 0 {
        panic_with_error!(env, Error::InvalidAmount);
    }
    if recipient_kind > message::KIND_CONTRACT as u32 {
        panic_with_error!(env, Error::BadRecipient);
    }
    let (sender_kind, sender) = address_to_bytes(env, from);
    message::encode(
        env,
        &Message {
            recipient_kind: recipient_kind as u8,
            sender_kind,
            recipient: recipient.clone(),
            amount: amount as u128,
            sender,
        },
    )
}

fn messaging_params(env: &Env, dst_eid: u32, message: Bytes, options: Bytes) -> MessagingParams {
    let receiver: BytesN<32> = env
        .storage()
        .persistent()
        .get(&Key::Peer(dst_eid))
        .unwrap_or_else(|| panic_with_error!(env, Error::UnknownPeer));
    MessagingParams {
        dst_eid,
        message,
        options,
        pay_in_zro: false,
        receiver,
    }
}

/// Quote the fee, move it from `payer` to the endpoint, and send. Returns the message GUID.
fn dispatch(
    env: &Env,
    c: &Config,
    dst_eid: u32,
    payer: &Address,
    msg: Bytes,
    options: Bytes,
) -> BytesN<32> {
    let me = env.current_contract_address();
    let params = messaging_params(env, dst_eid, msg, options);
    let endpoint = EndpointClient::new(env, &c.endpoint);
    let fee = endpoint.quote(&me, &params);
    if fee.native_fee > 0 {
        token::Client::new(env, &endpoint.native_token()).transfer(
            payer,
            &c.endpoint,
            &fee.native_fee,
        );
    }
    endpoint.send(&me, &params, payer).guid
}

fn deliver(env: &Env, c: &Config, to: &Address, amount: i128) {
    match c.mode {
        Mode::Lock => {
            token::Client::new(env, &c.token).transfer(&env.current_contract_address(), to, &amount)
        }
        Mode::BurnMint => {
            SupplyClient::new(env, &c.token).mint(to, &amount, &env.current_contract_address())
        }
    }
}

/// Deliver without reverting the surrounding call. Returns false when the token rejected it.
fn try_deliver(env: &Env, c: &Config, to: &Address, amount: i128) -> bool {
    match c.mode {
        Mode::Lock => token::Client::new(env, &c.token)
            .try_transfer(&env.current_contract_address(), to, &amount)
            .is_ok(),
        Mode::BurnMint => SupplyClient::new(env, &c.token)
            .try_mint(to, &amount, &env.current_contract_address())
            .is_ok(),
    }
}

fn address_to_bytes(env: &Env, a: &Address) -> (u8, BytesN<32>) {
    match a.to_payload() {
        Some(soroban_sdk::address_payload::AddressPayload::AccountIdPublicKeyEd25519(k)) => {
            (message::KIND_ACCOUNT, k)
        }
        Some(soroban_sdk::address_payload::AddressPayload::ContractIdHash(h)) => {
            (message::KIND_CONTRACT, h)
        }
        None => panic_with_error!(env, Error::BadRecipient),
    }
}

fn address_from_bytes(env: &Env, kind: u8, raw: &BytesN<32>) -> Option<Address> {
    use soroban_sdk::address_payload::AddressPayload;
    let payload = match kind {
        message::KIND_ACCOUNT => AddressPayload::AccountIdPublicKeyEd25519(raw.clone()),
        message::KIND_CONTRACT => AddressPayload::ContractIdHash(raw.clone()),
        _ => return None,
    };
    Some(Address::from_payload(env, payload))
}
