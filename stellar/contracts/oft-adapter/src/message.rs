//! Wire format of a Portage transfer message (version 1).
//!
//! ```text
//! offset  size  field
//! 0       1     version (= 1)
//! 1       1     recipient_kind  (0 = EVM or raw, 1 = Stellar account, 2 = Stellar contract)
//! 2       1     sender_kind     (same encoding)
//! 3       32    recipient       (EVM addresses are left-padded with zeros)
//! 35      16    amount          (u128, big endian, in shared decimals)
//! 51      32    sender          (origin sender, used for refunds)
//! 83      ..    optional compliance attestation (ignored by version 1 receivers)
//! ```
//!
//! The EVM adapter in `evm/src/PortageMessage.sol` and the TypeScript SDK use the same layout.

use soroban_sdk::{panic_with_error, Bytes, BytesN, Env};

use crate::Error;

pub const VERSION: u8 = 1;
pub const MIN_LEN: u32 = 83;

pub const KIND_RAW: u8 = 0;
pub const KIND_ACCOUNT: u8 = 1;
pub const KIND_CONTRACT: u8 = 2;

pub struct Message {
    pub recipient_kind: u8,
    pub sender_kind: u8,
    pub recipient: BytesN<32>,
    pub amount: u128,
    pub sender: BytesN<32>,
}

pub fn encode(env: &Env, m: &Message) -> Bytes {
    let mut out = Bytes::new(env);
    out.push_back(VERSION);
    out.push_back(m.recipient_kind);
    out.push_back(m.sender_kind);
    out.extend_from_array(&m.recipient.to_array());
    out.extend_from_array(&m.amount.to_be_bytes());
    out.extend_from_array(&m.sender.to_array());
    out
}

pub fn decode(env: &Env, raw: &Bytes) -> Message {
    if raw.len() < MIN_LEN || raw.get_unchecked(0) != VERSION {
        panic_with_error!(env, Error::BadMessage);
    }
    let mut recipient = [0u8; 32];
    raw.slice(3..35).copy_into_slice(&mut recipient);
    let mut amount = [0u8; 16];
    raw.slice(35..51).copy_into_slice(&mut amount);
    let mut sender = [0u8; 32];
    raw.slice(51..83).copy_into_slice(&mut sender);
    Message {
        recipient_kind: raw.get_unchecked(1),
        sender_kind: raw.get_unchecked(2),
        recipient: BytesN::from_array(env, &recipient),
        amount: u128::from_be_bytes(amount),
        sender: BytesN::from_array(env, &sender),
    }
}
