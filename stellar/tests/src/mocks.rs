//! Mock contracts standing in for the pieces Portage talks to: a permissioned token, an identity
//! registry and a LayerZero endpoint. They mimic the behaviour that matters (compliance checks
//! reject by panicking, as in SEP-57 hooks).

use portage_oft_adapter::{MessagingFee, MessagingParams, MessagingReceipt, Origin};
use soroban_sdk::{contract, contractimpl, contracttype, token, Address, Bytes, BytesN, Env, Map};

#[contract]
pub struct MockRegistry;

#[contractimpl]
impl MockRegistry {
    pub fn set_verified(env: Env, account: Address, verified: bool) {
        let mut m: Map<Address, bool> = env
            .storage()
            .instance()
            .get(&0u32)
            .unwrap_or(Map::new(&env));
        m.set(account, verified);
        env.storage().instance().set(&0u32, &m);
    }

    pub fn verify_identity(env: Env, account: Address) {
        let m: Map<Address, bool> = env
            .storage()
            .instance()
            .get(&0u32)
            .unwrap_or(Map::new(&env));
        if !m.get(account).unwrap_or(false) {
            panic!("identity not verified");
        }
    }
}

#[contracttype]
enum TokenKey {
    Registry,
    Balance(Address),
    Frozen(Address),
    Supply,
}

/// Permissioned token: every receiving address must be verified, frozen holders cannot send.
#[contract]
pub struct MockToken;

#[contractimpl]
impl MockToken {
    pub fn __constructor(env: Env, registry: Address) {
        env.storage().instance().set(&TokenKey::Registry, &registry);
    }

    pub fn freeze(env: Env, account: Address) {
        env.storage()
            .persistent()
            .set(&TokenKey::Frozen(account), &true);
    }

    pub fn balance(env: Env, id: Address) -> i128 {
        env.storage()
            .persistent()
            .get(&TokenKey::Balance(id))
            .unwrap_or(0)
    }

    pub fn total_supply(env: Env) -> i128 {
        env.storage().instance().get(&TokenKey::Supply).unwrap_or(0)
    }

    /// SEP-57 signature: only an operator the token trusts may mint. The mock trusts any operator
    /// that authorizes the call.
    pub fn mint(env: Env, to: Address, amount: i128, operator: Address) {
        operator.require_auth();
        Self::check_recipient(&env, &to);
        Self::credit(&env, &to, amount);
        let s = Self::total_supply(env.clone());
        env.storage()
            .instance()
            .set(&TokenKey::Supply, &(s + amount));
    }

    pub fn transfer(env: Env, from: Address, to: Address, amount: i128) {
        from.require_auth();
        Self::check_recipient(&env, &to);
        Self::debit(&env, &from, amount);
        Self::credit(&env, &to, amount);
    }

    pub fn burn(env: Env, user_address: Address, amount: i128, operator: Address) {
        operator.require_auth();
        Self::debit(&env, &user_address, amount);
        let s = Self::total_supply(env.clone());
        env.storage()
            .instance()
            .set(&TokenKey::Supply, &(s - amount));
    }

    fn check_recipient(env: &Env, to: &Address) {
        let registry: Address = env.storage().instance().get(&TokenKey::Registry).unwrap();
        MockRegistryClient::new(env, &registry).verify_identity(to);
    }

    fn debit(env: &Env, from: &Address, amount: i128) {
        if env
            .storage()
            .persistent()
            .has(&TokenKey::Frozen(from.clone()))
        {
            panic!("frozen");
        }
        let b = Self::balance(env.clone(), from.clone());
        if b < amount {
            panic!("insufficient balance");
        }
        env.storage()
            .persistent()
            .set(&TokenKey::Balance(from.clone()), &(b - amount));
    }

    fn credit(env: &Env, to: &Address, amount: i128) {
        let b = Self::balance(env.clone(), to.clone());
        env.storage()
            .persistent()
            .set(&TokenKey::Balance(to.clone()), &(b + amount));
    }
}

#[contracttype]
#[derive(Clone)]
pub struct Packet {
    pub oapp: Address,
    pub dst_eid: u32,
    pub receiver: BytesN<32>,
    pub message: Bytes,
}

#[contracttype]
enum EndpointKey {
    Packet(u32),
    Count,
    NativeToken,
    Verified(BytesN<32>, u64),
    Delegate(Address),
}

/// Native fee charged by the mock endpoint for every message.
pub const FEE: i128 = 25;

/// Mirrors the LayerZero Stellar EndpointV2 calls the adapter depends on: the fee must arrive before
/// `send`, and `clear` accepts a payload once and only if it was verified.
#[contract]
pub struct MockEndpoint;

#[contractimpl]
impl MockEndpoint {
    pub fn __constructor(env: Env, native_token: Address) {
        env.storage()
            .instance()
            .set(&EndpointKey::NativeToken, &native_token);
    }

    pub fn native_token(env: Env) -> Address {
        env.storage()
            .instance()
            .get(&EndpointKey::NativeToken)
            .unwrap()
    }

    pub fn quote(_env: Env, _sender: Address, params: MessagingParams) -> MessagingFee {
        assert!(!params.pay_in_zro);
        MessagingFee {
            native_fee: FEE,
            zro_fee: 0,
        }
    }

    pub fn send(
        env: Env,
        sender: Address,
        params: MessagingParams,
        _refund_address: Address,
    ) -> MessagingReceipt {
        sender.require_auth();
        let n = Self::count(env.clone());
        let paid = token::Client::new(&env, &Self::native_token(env.clone()))
            .balance(&env.current_contract_address());
        assert!(paid >= FEE * (n as i128 + 1), "fee not paid");
        env.storage().persistent().set(
            &EndpointKey::Packet(n),
            &Packet {
                oapp: sender,
                dst_eid: params.dst_eid,
                receiver: params.receiver,
                message: params.message,
            },
        );
        env.storage().instance().set(&EndpointKey::Count, &(n + 1));
        MessagingReceipt {
            fee: MessagingFee {
                native_fee: FEE,
                zro_fee: 0,
            },
            guid: BytesN::from_array(&env, &[n as u8 + 1; 32]),
            nonce: n as u64 + 1,
        }
    }

    /// Stand-in for DVN verification: store the hash of `guid || message` for an origin.
    pub fn verify(env: Env, origin: Origin, guid: BytesN<32>, message: Bytes) {
        env.storage().persistent().set(
            &EndpointKey::Verified(origin.sender, origin.nonce),
            &Self::hash(&env, &guid, &message),
        );
    }

    pub fn clear(
        env: Env,
        caller: Address,
        origin: Origin,
        receiver: Address,
        guid: BytesN<32>,
        message: Bytes,
    ) {
        caller.require_auth();
        assert!(caller == receiver);
        let key = EndpointKey::Verified(origin.sender, origin.nonce);
        let stored: Option<BytesN<32>> = env.storage().persistent().get(&key);
        if stored != Some(Self::hash(&env, &guid, &message)) {
            panic!("payload hash not found");
        }
        env.storage().persistent().remove(&key);
    }

    pub fn set_delegate(env: Env, oapp: Address, new_delegate: Option<Address>) {
        oapp.require_auth();
        env.storage()
            .persistent()
            .set(&EndpointKey::Delegate(oapp), &new_delegate);
    }

    pub fn delegate(env: Env, oapp: Address) -> Option<Address> {
        env.storage()
            .persistent()
            .get(&EndpointKey::Delegate(oapp))
            .unwrap_or(None)
    }

    pub fn count(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&EndpointKey::Count)
            .unwrap_or(0)
    }

    pub fn packet(env: Env, n: u32) -> Packet {
        env.storage()
            .persistent()
            .get(&EndpointKey::Packet(n))
            .unwrap()
    }

    fn hash(env: &Env, guid: &BytesN<32>, message: &Bytes) -> BytesN<32> {
        let mut payload = Bytes::from_array(env, &guid.to_array());
        payload.append(message);
        env.crypto().keccak256(&payload).to_bytes()
    }
}
