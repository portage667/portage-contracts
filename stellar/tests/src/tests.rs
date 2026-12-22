use crate::mocks::*;
use portage_oft_adapter::{message, Error, Mode, OftAdapterClient, Origin};
use portage_quarantine::{QuarantineClient, Status};
use soroban_sdk::{
    testutils::{Address as _, MockAuth, MockAuthInvoke},
    Address, Bytes, BytesN, Env, IntoVal,
};

const ETH_EID: u32 = 40161;

struct Fixture<'a> {
    env: Env,
    adapter: Address,
    adapter_client: OftAdapterClient<'a>,
    quarantine: QuarantineClient<'a>,
    token: MockTokenClient<'a>,
    registry: MockRegistryClient<'a>,
    endpoint: MockEndpointClient<'a>,
    native: MockTokenClient<'a>,
    executor: Address,
    remote_peer: BytesN<32>,
}

fn setup<'a>(mode: Mode) -> Fixture<'a> {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let registry_id = env.register(MockRegistry, ());
    let token_id = env.register(MockToken, (registry_id.clone(),));
    // Stands in for XLM. It shares the registry, so the endpoint is marked as an allowed holder.
    let native_id = env.register(MockToken, (registry_id.clone(),));
    let endpoint_id = env.register(MockEndpoint, (native_id.clone(),));
    let quarantine_id = env.register(portage_quarantine::Quarantine, (admin.clone(),));
    let adapter = env.register(
        portage_oft_adapter::OftAdapter,
        (
            admin,
            token_id.clone(),
            registry_id.clone(),
            endpoint_id.clone(),
            quarantine_id.clone(),
            mode,
        ),
    );
    let quarantine = QuarantineClient::new(&env, &quarantine_id);
    quarantine.set_adapter(&adapter);
    let adapter_client = OftAdapterClient::new(&env, &adapter);
    let remote_peer = BytesN::from_array(&env, &[0xEE; 32]);
    adapter_client.set_peer(&ETH_EID, &remote_peer);
    let registry = MockRegistryClient::new(&env, &registry_id);
    // The adapter itself must be an eligible holder in lock mode.
    registry.set_verified(&adapter, &true);
    registry.set_verified(&endpoint_id, &true);
    Fixture {
        adapter,
        adapter_client,
        quarantine,
        token: MockTokenClient::new(&env, &token_id),
        registry,
        endpoint: MockEndpointClient::new(&env, &endpoint_id),
        native: MockTokenClient::new(&env, &native_id),
        executor: Address::generate(&env),
        remote_peer,
        env,
    }
}

fn verified_holder(f: &Fixture, amount: i128) -> Address {
    let a = Address::generate(&f.env);
    f.registry.set_verified(&a, &true);
    f.token.mint(&a, &amount, &a);
    f.native.mint(&a, &1_000, &a);
    a
}

fn account_bytes(_env: &Env, a: &Address) -> BytesN<32> {
    match a.to_payload().unwrap() {
        soroban_sdk::address_payload::AddressPayload::AccountIdPublicKeyEd25519(k) => k,
        soroban_sdk::address_payload::AddressPayload::ContractIdHash(h) => h,
    }
}

fn inbound(f: &Fixture, recipient: &Address, amount: u128) -> Bytes {
    message::encode(
        &f.env,
        &message::Message {
            recipient_kind: message::KIND_CONTRACT,
            sender_kind: message::KIND_RAW,
            recipient: account_bytes(&f.env, recipient),
            amount,
            sender: BytesN::from_array(&f.env, &[0xAB; 32]),
        },
    )
}

fn deliver(f: &Fixture, nonce: u64, msg: &Bytes) {
    let origin = origin(f, nonce);
    let guid = guid(f, nonce);
    f.endpoint.verify(&origin, &guid, msg);
    receive(f, &origin, &guid, msg).unwrap();
}

fn origin(f: &Fixture, nonce: u64) -> Origin {
    Origin {
        nonce,
        sender: f.remote_peer.clone(),
        src_eid: ETH_EID,
    }
}

fn guid(f: &Fixture, nonce: u64) -> BytesN<32> {
    BytesN::from_array(&f.env, &[nonce as u8; 32])
}

/// Executor call. `Err(None)` means a failure outside the adapter's own error codes.
fn receive(
    f: &Fixture,
    origin: &Origin,
    guid: &BytesN<32>,
    msg: &Bytes,
) -> Result<(), Option<soroban_sdk::Error>> {
    match f
        .adapter_client
        .try_lz_receive(&f.executor, origin, guid, msg, &Bytes::new(&f.env), &0)
    {
        Ok(_) => Ok(()),
        Err(e) => Err(e.ok()),
    }
}

#[test]
fn message_roundtrip() {
    let env = Env::default();
    let m = message::Message {
        recipient_kind: 2,
        sender_kind: 0,
        recipient: BytesN::from_array(&env, &[1; 32]),
        amount: 123_456_789_012_345_678_901_234_567,
        sender: BytesN::from_array(&env, &[2; 32]),
    };
    let raw = message::encode(&env, &m);
    assert_eq!(raw.len(), message::MIN_LEN);
    let d = message::decode(&env, &raw);
    assert_eq!(d.recipient_kind, 2);
    assert_eq!(d.sender_kind, 0);
    assert_eq!(d.recipient, m.recipient);
    assert_eq!(d.amount, m.amount);
    assert_eq!(d.sender, m.sender);
}

/// The same bytes are asserted in the Solidity tests (`test_message_goldenVector`) and in the
/// TypeScript SDK tests, so a layout change in any one implementation fails all three suites.
#[test]
fn message_golden_vector() {
    let env = Env::default();
    let mut sender = [0u8; 32];
    sender[12..].copy_from_slice(&[0x11; 20]);
    let m = message::Message {
        recipient_kind: 1,
        sender_kind: 0,
        recipient: BytesN::from_array(&env, &[0xaa; 32]),
        amount: 1_000_000,
        sender: BytesN::from_array(&env, &sender),
    };
    let mut golden = [0u8; 83];
    golden[..3].copy_from_slice(&[1, 1, 0]);
    golden[3..35].copy_from_slice(&[0xaa; 32]);
    golden[35..51].copy_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x00, 0x0f, 0x42, 0x40]);
    golden[51..83].copy_from_slice(&sender);
    assert_eq!(message::encode(&env, &m), Bytes::from_array(&env, &golden));
}

#[test]
fn send_locks_tokens_and_queues_message() {
    let f = setup(Mode::Lock);
    let alice = verified_holder(&f, 1_000);
    let recipient = BytesN::from_array(&f.env, &[7; 32]);
    f.adapter_client.send(
        &alice,
        &ETH_EID,
        &0,
        &recipient,
        &400,
        &400,
        &Bytes::new(&f.env),
    );
    assert_eq!(f.token.balance(&alice), 600);
    assert_eq!(f.token.balance(&f.adapter), 400);
    // The holder paid exactly the quoted fee.
    assert_eq!(f.native.balance(&alice), 1_000 - FEE);
    assert_eq!(f.native.balance(&f.endpoint.address), FEE);
    assert_eq!(f.endpoint.count(), 1);
    let p = f.endpoint.packet(&0);
    assert_eq!(p.dst_eid, ETH_EID);
    assert_eq!(p.receiver, f.remote_peer);
    let m = message::decode(&f.env, &p.message);
    assert_eq!(m.amount, 400);
    assert_eq!(m.recipient, recipient);
    // `Address::generate` makes contract addresses, so the origin is encoded as a contract.
    assert_eq!(m.sender_kind, message::KIND_CONTRACT);
    assert_eq!(m.sender, account_bytes(&f.env, &alice));
}

fn classic_account(env: &Env, fill: u8) -> Address {
    Address::from_payload(
        env,
        soroban_sdk::address_payload::AddressPayload::AccountIdPublicKeyEd25519(
            BytesN::from_array(env, &[fill; 32]),
        ),
    )
}

#[test]
fn classic_g_accounts_send_and_receive() {
    let f = setup(Mode::Lock);

    // A classic (G...) holder sends: the origin is recorded as an account for refunds.
    let alice = classic_account(&f.env, 0x21);
    f.registry.set_verified(&alice, &true);
    f.token.mint(&alice, &500, &alice);
    f.native.mint(&alice, &1_000, &alice);
    f.adapter_client.send(
        &alice,
        &ETH_EID,
        &0,
        &BytesN::from_array(&f.env, &[7; 32]),
        &200,
        &200,
        &Bytes::new(&f.env),
    );
    let sent = message::decode(&f.env, &f.endpoint.packet(&0).message);
    assert_eq!(sent.sender_kind, message::KIND_ACCOUNT);
    assert_eq!(sent.sender, account_bytes(&f.env, &alice));

    // A classic account receives when the message says recipient kind 1.
    let bob = classic_account(&f.env, 0x22);
    f.registry.set_verified(&bob, &true);
    let msg = message::encode(
        &f.env,
        &message::Message {
            recipient_kind: message::KIND_ACCOUNT,
            sender_kind: message::KIND_RAW,
            recipient: account_bytes(&f.env, &bob),
            amount: 150,
            sender: BytesN::from_array(&f.env, &[0xAB; 32]),
        },
    );
    deliver(&f, 1, &msg);
    assert_eq!(f.token.balance(&bob), 150);
    assert_eq!(f.token.balance(&f.adapter), 50);
}

#[test]
fn send_burns_in_burn_mint_mode() {
    let f = setup(Mode::BurnMint);
    let alice = verified_holder(&f, 1_000);
    f.adapter_client.send(
        &alice,
        &ETH_EID,
        &0,
        &BytesN::from_array(&f.env, &[7; 32]),
        &250,
        &250,
        &Bytes::new(&f.env),
    );
    assert_eq!(f.token.balance(&alice), 750);
    assert_eq!(f.token.total_supply(), 750);
}

#[test]
fn send_rejects_unverified_sender() {
    let f = setup(Mode::Lock);
    let alice = verified_holder(&f, 1_000);
    f.registry.set_verified(&alice, &false);
    let r = f.adapter_client.try_send(
        &alice,
        &ETH_EID,
        &0,
        &BytesN::from_array(&f.env, &[7; 32]),
        &100,
        &100,
        &Bytes::new(&f.env),
    );
    assert_eq!(r.unwrap_err().unwrap(), Error::SenderNotVerified.into());
    assert_eq!(f.endpoint.count(), 0);
    assert_eq!(f.token.balance(&alice), 1_000);
}

#[test]
fn send_reverts_when_token_compliance_rejects() {
    let f = setup(Mode::Lock);
    let alice = verified_holder(&f, 1_000);
    f.token.freeze(&alice);
    let r = f.adapter_client.try_send(
        &alice,
        &ETH_EID,
        &0,
        &BytesN::from_array(&f.env, &[7; 32]),
        &100,
        &100,
        &Bytes::new(&f.env),
    );
    assert!(r.is_err());
    assert_eq!(f.endpoint.count(), 0);
    assert_eq!(f.token.balance(&alice), 1_000);
}

#[test]
fn send_rejects_bad_input_and_pause() {
    let f = setup(Mode::Lock);
    let alice = verified_holder(&f, 1_000);
    let to = BytesN::from_array(&f.env, &[7; 32]);
    let none = Bytes::new(&f.env);
    let r = f
        .adapter_client
        .try_send(&alice, &ETH_EID, &0, &to, &0, &0, &none);
    assert_eq!(r.unwrap_err().unwrap(), Error::InvalidAmount.into());
    let r = f
        .adapter_client
        .try_send(&alice, &ETH_EID, &0, &to, &100, &101, &none);
    assert_eq!(r.unwrap_err().unwrap(), Error::SlippageExceeded.into());
    let r = f
        .adapter_client
        .try_send(&alice, &999, &0, &to, &100, &100, &none);
    assert_eq!(r.unwrap_err().unwrap(), Error::UnknownPeer.into());
    f.adapter_client.set_paused(&true);
    let r = f
        .adapter_client
        .try_send(&alice, &ETH_EID, &0, &to, &100, &100, &none);
    assert_eq!(r.unwrap_err().unwrap(), Error::Paused.into());
    f.adapter_client.set_paused(&false);
    f.adapter_client
        .send(&alice, &ETH_EID, &0, &to, &100, &100, &none);
}

#[test]
fn receive_delivers_to_verified_recipient_lock_mode() {
    let f = setup(Mode::Lock);
    let alice = verified_holder(&f, 1_000);
    f.adapter_client.send(
        &alice,
        &ETH_EID,
        &0,
        &BytesN::from_array(&f.env, &[7; 32]),
        &500,
        &500,
        &Bytes::new(&f.env),
    );
    let bob = Address::generate(&f.env);
    f.registry.set_verified(&bob, &true);
    deliver(&f, 1, &inbound(&f, &bob, 300));
    assert_eq!(f.token.balance(&bob), 300);
    assert_eq!(f.token.balance(&f.adapter), 200);
    assert_eq!(f.quarantine.count(), 0);
}

#[test]
fn receive_mints_in_burn_mint_mode() {
    let f = setup(Mode::BurnMint);
    let bob = Address::generate(&f.env);
    f.registry.set_verified(&bob, &true);
    deliver(&f, 1, &inbound(&f, &bob, 300));
    assert_eq!(f.token.balance(&bob), 300);
    assert_eq!(f.token.total_supply(), 300);
}

#[test]
fn receive_quarantines_unverified_recipient_without_moving_value() {
    let f = setup(Mode::BurnMint);
    let mallory = Address::generate(&f.env);
    deliver(&f, 1, &inbound(&f, &mallory, 300));
    assert_eq!(f.token.balance(&mallory), 0);
    assert_eq!(f.token.total_supply(), 0);
    assert_eq!(f.quarantine.count(), 1);
    let e = f.quarantine.get(&0);
    assert_eq!(e.recipient, mallory);
    assert_eq!(e.amount, 300);
    assert_eq!(e.src_eid, ETH_EID);
    assert_eq!(e.status, Status::Pending);
}

#[test]
fn receive_quarantines_when_token_rejects_delivery_in_lock_mode() {
    let f = setup(Mode::Lock);
    let alice = verified_holder(&f, 1_000);
    f.adapter_client.send(
        &alice,
        &ETH_EID,
        &0,
        &BytesN::from_array(&f.env, &[7; 32]),
        &500,
        &500,
        &Bytes::new(&f.env),
    );
    // Verified in the registry, but the token refuses the transfer (adapter frozen).
    let bob = Address::generate(&f.env);
    f.registry.set_verified(&bob, &true);
    f.token.freeze(&f.adapter);
    deliver(&f, 1, &inbound(&f, &bob, 300));
    assert_eq!(f.token.balance(&bob), 0);
    assert_eq!(f.token.balance(&f.adapter), 500);
    assert_eq!(f.quarantine.count(), 1);
}

#[test]
fn quote_send_returns_the_endpoint_fee() {
    let f = setup(Mode::Lock);
    let alice = Address::generate(&f.env);
    let fee = f.adapter_client.quote_send(
        &alice,
        &ETH_EID,
        &0,
        &BytesN::from_array(&f.env, &[7; 32]),
        &100,
        &Bytes::new(&f.env),
    );
    assert_eq!(fee.native_fee, FEE);
}

#[test]
fn send_reverts_when_the_fee_cannot_be_paid() {
    let f = setup(Mode::Lock);
    let alice = Address::generate(&f.env);
    f.registry.set_verified(&alice, &true);
    f.token.mint(&alice, &500, &alice);
    let r = f.adapter_client.try_send(
        &alice,
        &ETH_EID,
        &0,
        &BytesN::from_array(&f.env, &[7; 32]),
        &100,
        &100,
        &Bytes::new(&f.env),
    );
    assert!(r.is_err());
    assert_eq!(f.token.balance(&alice), 500);
    assert_eq!(f.endpoint.count(), 0);
}

#[test]
fn receive_rejects_replay_wrong_peer_and_unverified_payload() {
    let f = setup(Mode::BurnMint);
    let bob = Address::generate(&f.env);
    f.registry.set_verified(&bob, &true);
    let msg = inbound(&f, &bob, 10);
    deliver(&f, 1, &msg);
    // The endpoint cleared the payload, so a second delivery fails.
    assert!(receive(&f, &origin(&f, 1), &guid(&f, 1), &msg).is_err());
    // Even if an endpoint accepted the same GUID again, the adapter would not.
    f.endpoint.verify(&origin(&f, 1), &guid(&f, 1), &msg);
    assert_eq!(
        receive(&f, &origin(&f, 1), &guid(&f, 1), &msg),
        Err(Some(Error::AlreadyProcessed.into()))
    );

    let mut bad = origin(&f, 2);
    bad.sender = BytesN::from_array(&f.env, &[1; 32]);
    f.endpoint.verify(&bad, &guid(&f, 2), &msg);
    assert_eq!(
        receive(&f, &bad, &guid(&f, 2), &msg),
        Err(Some(Error::UnknownPeer.into()))
    );
    let mut bad = origin(&f, 3);
    bad.src_eid = 777;
    f.endpoint.verify(&bad, &guid(&f, 3), &msg);
    assert_eq!(
        receive(&f, &bad, &guid(&f, 3), &msg),
        Err(Some(Error::UnknownPeer.into()))
    );

    // A payload the DVNs did not verify is refused, as is one altered after verification.
    assert!(receive(&f, &origin(&f, 4), &guid(&f, 4), &msg).is_err());
    f.endpoint.verify(&origin(&f, 5), &guid(&f, 5), &msg);
    let altered = inbound(&f, &bob, 1_000_000);
    assert!(receive(&f, &origin(&f, 5), &guid(&f, 5), &altered).is_err());
    // Nothing was minted twice.
    assert_eq!(f.token.balance(&bob), 10);
    assert_eq!(f.token.total_supply(), 10);

    // Drop mocked auth: the executor must authorize the call.
    f.env.mock_auths(&[]);
    assert!(receive(&f, &origin(&f, 5), &guid(&f, 5), &msg).is_err());
}

#[test]
fn receive_needs_only_the_executors_authorization() {
    let f = setup(Mode::BurnMint);
    let bob = Address::generate(&f.env);
    f.registry.set_verified(&bob, &true);
    let msg = inbound(&f, &bob, 10);
    let (origin, guid) = (origin(&f, 1), guid(&f, 1));
    f.endpoint.verify(&origin, &guid, &msg);
    let none = Bytes::new(&f.env);
    f.env.mock_auths(&[MockAuth {
        address: &f.executor,
        invoke: &MockAuthInvoke {
            contract: &f.adapter,
            fn_name: "lz_receive",
            args: (&f.executor, &origin, &guid, &msg, &none, 0i128).into_val(&f.env),
            sub_invokes: &[],
        },
    }]);
    receive(&f, &origin, &guid, &msg).unwrap();
    assert_eq!(f.token.balance(&bob), 10);
}

#[test]
fn receive_accepts_restarted_nonces_after_a_peer_is_replaced() {
    let f = setup(Mode::BurnMint);
    let bob = Address::generate(&f.env);
    let msg = inbound(&f, &bob, 10);
    deliver(&f, 1, &msg);
    let new_peer = BytesN::from_array(&f.env, &[0xDD; 32]);
    f.adapter_client.set_peer(&ETH_EID, &new_peer);
    let mut o = origin(&f, 1);
    o.sender = new_peer;
    let g = BytesN::from_array(&f.env, &[0x99; 32]);
    f.endpoint.verify(&o, &g, &msg);
    receive(&f, &o, &g, &msg).unwrap();
    assert_eq!(f.quarantine.count(), 2);
    assert_eq!(f.quarantine.get(&1).guid, g);
}

#[test]
fn path_hooks_follow_the_registered_peer() {
    let f = setup(Mode::Lock);
    let good = origin(&f, 1);
    assert!(f.adapter_client.allow_initialize_path(&good));
    let mut wrong_eid = good.clone();
    wrong_eid.src_eid = 777;
    assert!(!f.adapter_client.allow_initialize_path(&wrong_eid));
    let mut wrong_sender = good.clone();
    wrong_sender.sender = BytesN::from_array(&f.env, &[1; 32]);
    assert!(!f.adapter_client.allow_initialize_path(&wrong_sender));
    assert_eq!(f.adapter_client.next_nonce(&ETH_EID, &f.remote_peer), 0);
}

#[test]
fn only_the_admin_sets_the_endpoint_delegate() {
    let f = setup(Mode::Lock);
    let delegate = Address::generate(&f.env);
    f.adapter_client.set_delegate(&Some(delegate.clone()));
    assert_eq!(f.endpoint.delegate(&f.adapter), Some(delegate));
    f.env.mock_auths(&[]);
    assert!(f.adapter_client.try_set_delegate(&None).is_err());
}

#[test]
fn receive_rejects_malformed_messages() {
    let f = setup(Mode::BurnMint);
    let short = Bytes::from_array(&f.env, &[1u8; 10]);
    f.endpoint.verify(&origin(&f, 1), &guid(&f, 1), &short);
    assert_eq!(
        receive(&f, &origin(&f, 1), &guid(&f, 1), &short),
        Err(Some(Error::BadMessage.into()))
    );
    let bob = Address::generate(&f.env);
    let zero = inbound(&f, &bob, 0);
    f.endpoint.verify(&origin(&f, 2), &guid(&f, 2), &zero);
    assert_eq!(
        receive(&f, &origin(&f, 2), &guid(&f, 2), &zero),
        Err(Some(Error::InvalidAmount.into()))
    );
}

#[test]
fn unusable_recipient_is_quarantined_and_can_only_be_refunded() {
    let f = setup(Mode::Lock);
    // An EVM style recipient sent to Stellar by mistake, then the adapter's own address.
    let mut msg = inbound(&f, &f.adapter, 300);
    msg.set(1, message::KIND_RAW);
    deliver(&f, 1, &msg);
    deliver(&f, 2, &inbound(&f, &f.adapter, 200));
    assert_eq!(f.quarantine.count(), 2);
    for id in 0..2 {
        assert_eq!(f.quarantine.get(&id).recipient, f.adapter);
        // The adapter is verified in lock mode, so release must refuse it explicitly.
        let r = f.adapter_client.try_release_quarantined(&id);
        assert_eq!(r.unwrap_err().unwrap(), Error::BadRecipient.into());
    }
    let payer = verified_holder(&f, 1);
    f.adapter_client
        .refund_quarantined(&0, &payer, &Bytes::new(&f.env));
    let m = message::decode(&f.env, &f.endpoint.packet(&0).message);
    assert_eq!(m.amount, 300);
    assert_eq!(m.recipient, BytesN::from_array(&f.env, &[0xAB; 32]));
}

#[test]
fn issuer_releases_quarantined_transfer_after_verification() {
    let f = setup(Mode::BurnMint);
    let carol = Address::generate(&f.env);
    deliver(&f, 1, &inbound(&f, &carol, 300));
    // Still unverified: release must fail and leave the entry pending.
    assert!(f.adapter_client.try_release_quarantined(&0).is_err());
    assert_eq!(f.quarantine.get(&0).status, Status::Pending);

    f.registry.set_verified(&carol, &true);
    f.adapter_client.release_quarantined(&0);
    assert_eq!(f.token.balance(&carol), 300);
    assert_eq!(f.quarantine.get(&0).status, Status::Released);
    // Cannot release twice.
    assert!(f.adapter_client.try_release_quarantined(&0).is_err());
    assert_eq!(f.token.total_supply(), 300);
}

#[test]
fn issuer_refunds_quarantined_transfer_to_origin_chain() {
    let f = setup(Mode::BurnMint);
    let carol = Address::generate(&f.env);
    deliver(&f, 1, &inbound(&f, &carol, 300));
    let payer = verified_holder(&f, 1);
    f.adapter_client
        .refund_quarantined(&0, &payer, &Bytes::new(&f.env));
    assert_eq!(f.quarantine.get(&0).status, Status::Refunded);
    assert_eq!(f.endpoint.count(), 1);
    let p = f.endpoint.packet(&0);
    assert_eq!(p.dst_eid, ETH_EID);
    assert_eq!(p.receiver, f.remote_peer);
    let m = message::decode(&f.env, &p.message);
    assert_eq!(m.amount, 300);
    assert_eq!(m.recipient, BytesN::from_array(&f.env, &[0xAB; 32]));
    assert_eq!(m.recipient_kind, message::KIND_RAW);
    // A refunded entry cannot be released.
    assert!(f.adapter_client.try_release_quarantined(&0).is_err());
    // Only the payer's own token exists: the refund minted nothing here.
    assert_eq!(f.token.total_supply(), 1);
}

#[test]
fn quarantine_ledger_is_only_writable_by_the_adapter() {
    let f = setup(Mode::BurnMint);
    f.env.mock_auths(&[]);
    let who = Address::generate(&f.env);
    let zero = BytesN::from_array(&f.env, &[0; 32]);
    let r = f.quarantine.try_record(&zero, &1, &1, &who, &10, &0, &zero);
    assert!(r.is_err());
    assert!(f.quarantine.try_resolve(&0, &Status::Released).is_err());
}

#[test]
fn quarantine_pending_listing() {
    let f = setup(Mode::BurnMint);
    let a = Address::generate(&f.env);
    let b = Address::generate(&f.env);
    deliver(&f, 1, &inbound(&f, &a, 1));
    deliver(&f, 2, &inbound(&f, &b, 2));
    f.registry.set_verified(&a, &true);
    f.adapter_client.release_quarantined(&0);
    let pending = f.quarantine.pending(&0, &10);
    assert_eq!(pending.len(), 1);
    assert_eq!(pending.get(0).unwrap(), 1);
}
