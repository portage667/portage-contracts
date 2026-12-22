#![no_std]
#![allow(clippy::too_many_arguments)] // `record` takes the fields of an entry
//! Quarantine ledger for Portage.
//!
//! When an inbound cross-chain transfer fails the recipient identity or compliance check,
//! the OFT adapter does not deliver value to the recipient and never burns it. Instead it
//! records the transfer here. Only the issuer agent (through the adapter) can then release
//! the transfer after the recipient is verified, or refund it to the origin chain.
//!
//! Value itself stays in the adapter's custody (locked tokens, or tokens that were never
//! minted). This contract is a ledger, because a quarantine contract cannot hold a regulated
//! token: it is not a verified investor.

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, panic_with_error, Address,
    BytesN, Env, Vec,
};

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    UnknownEntry = 3,
    NotPending = 4,
    InvalidAmount = 5,
    DuplicateTransfer = 6,
}

/// Lifecycle of a quarantined transfer.
#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum Status {
    Pending,
    Released,
    Refunded,
}

/// A transfer that failed compliance on arrival.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub id: u64,
    /// LayerZero GUID of the inbound message.
    pub guid: BytesN<32>,
    /// LayerZero endpoint id of the source chain.
    pub src_eid: u32,
    /// LayerZero nonce of the inbound message.
    pub nonce: u64,
    pub recipient: Address,
    pub amount: i128,
    /// Address kind of the origin sender (0 = EVM or raw, 1 = Stellar account, 2 = Stellar contract).
    pub sender_kind: u32,
    /// Origin sender as a 32-byte value, used for refunds.
    pub sender: BytesN<32>,
    pub status: Status,
}

#[contracttype]
enum Key {
    Admin,
    Adapter,
    Count,
    Entry(u64),
    Seen(BytesN<32>),
}

#[contractevent]
pub struct EntryRecorded {
    #[topic]
    pub id: u64,
    pub recipient: Address,
    pub amount: i128,
}

#[contractevent]
pub struct EntryResolved {
    #[topic]
    pub id: u64,
    pub status: Status,
}

#[contract]
pub struct Quarantine;

#[contractimpl]
impl Quarantine {
    pub fn __constructor(env: &Env, admin: Address) {
        env.storage().instance().set(&Key::Admin, &admin);
    }

    /// One-time binding to the OFT adapter that may record and resolve entries.
    pub fn set_adapter(env: &Env, adapter: Address) {
        admin(env).require_auth();
        if env.storage().instance().has(&Key::Adapter) {
            panic_with_error!(env, Error::AlreadyInitialized);
        }
        env.storage().instance().set(&Key::Adapter, &adapter);
    }

    pub fn adapter(env: &Env) -> Address {
        adapter(env)
    }

    /// Record a failed inbound transfer. Only the adapter can call this.
    pub fn record(
        env: &Env,
        guid: BytesN<32>,
        src_eid: u32,
        nonce: u64,
        recipient: Address,
        amount: i128,
        sender_kind: u32,
        sender: BytesN<32>,
    ) -> u64 {
        adapter(env).require_auth();
        if amount <= 0 {
            panic_with_error!(env, Error::InvalidAmount);
        }
        let seen = Key::Seen(guid.clone());
        if env.storage().persistent().has(&seen) {
            panic_with_error!(env, Error::DuplicateTransfer);
        }
        env.storage().persistent().set(&seen, &true);

        let id: u64 = env.storage().instance().get(&Key::Count).unwrap_or(0);
        let entry = Entry {
            id,
            guid,
            src_eid,
            nonce,
            recipient: recipient.clone(),
            amount,
            sender_kind,
            sender,
            status: Status::Pending,
        };
        env.storage().persistent().set(&Key::Entry(id), &entry);
        env.storage().instance().set(&Key::Count, &(id + 1));
        EntryRecorded {
            id,
            recipient,
            amount,
        }
        .publish(env);
        id
    }

    /// Mark a pending entry as released or refunded. Only the adapter can call this, and the
    /// adapter only does so for the issuer agent.
    pub fn resolve(env: &Env, id: u64, status: Status) -> Entry {
        adapter(env).require_auth();
        if status == Status::Pending {
            panic_with_error!(env, Error::NotPending);
        }
        let mut entry = Self::get(env, id);
        if entry.status != Status::Pending {
            panic_with_error!(env, Error::NotPending);
        }
        entry.status = status;
        env.storage().persistent().set(&Key::Entry(id), &entry);
        EntryResolved { id, status }.publish(env);
        entry
    }

    pub fn get(env: &Env, id: u64) -> Entry {
        env.storage()
            .persistent()
            .get(&Key::Entry(id))
            .unwrap_or_else(|| panic_with_error!(env, Error::UnknownEntry))
    }

    /// Number of entries ever recorded. Ids run from 0 to count - 1.
    pub fn count(env: &Env) -> u64 {
        env.storage().instance().get(&Key::Count).unwrap_or(0)
    }

    /// Ids of pending entries, scanning from `start` and returning at most `limit` ids.
    pub fn pending(env: &Env, start: u64, limit: u32) -> Vec<u64> {
        let mut out = Vec::new(env);
        let count = Self::count(env);
        let mut id = start;
        while id < count && out.len() < limit {
            if Self::get(env, id).status == Status::Pending {
                out.push_back(id);
            }
            id += 1;
        }
        out
    }
}

fn admin(env: &Env) -> Address {
    env.storage()
        .instance()
        .get(&Key::Admin)
        .unwrap_or_else(|| panic_with_error!(env, Error::NotInitialized))
}

fn adapter(env: &Env) -> Address {
    env.storage()
        .instance()
        .get(&Key::Adapter)
        .unwrap_or_else(|| panic_with_error!(env, Error::NotInitialized))
}
