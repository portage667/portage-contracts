// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.24;

/// @notice Portage transfer message, version 1. Identical layout to the Soroban adapter
/// (stellar/contracts/oft-adapter/src/message.rs).
///
///   0   1  version (= 1)
///   1   1  recipientKind (0 = EVM or raw, 1 = Stellar account, 2 = Stellar contract)
///   2   1  senderKind    (same encoding)
///   3  32  recipient     (EVM addresses are left-padded with zeros)
///  35  16  amount        (uint128, big endian, shared decimals)
///  51  32  sender        (origin sender, used for refunds)
///  83  ..  optional compliance attestation (ignored by version 1)
library PortageMessage {
    uint8 internal constant VERSION = 1;
    uint256 internal constant MIN_LENGTH = 83;

    uint8 internal constant KIND_RAW = 0;
    uint8 internal constant KIND_STELLAR_ACCOUNT = 1;
    uint8 internal constant KIND_STELLAR_CONTRACT = 2;

    error BadMessage();

    struct Message {
        uint8 recipientKind;
        uint8 senderKind;
        bytes32 recipient;
        uint128 amount;
        bytes32 sender;
    }

    function encode(Message memory m) internal pure returns (bytes memory) {
        return abi.encodePacked(
            VERSION, m.recipientKind, m.senderKind, m.recipient, m.amount, m.sender
        );
    }

    function decode(bytes calldata raw) internal pure returns (Message memory m) {
        if (raw.length < MIN_LENGTH || uint8(raw[0]) != VERSION) revert BadMessage();
        m.recipientKind = uint8(raw[1]);
        m.senderKind = uint8(raw[2]);
        m.recipient = bytes32(raw[3:35]);
        m.amount = uint128(bytes16(raw[35:51]));
        m.sender = bytes32(raw[51:83]);
    }

    function toBytes32(address a) internal pure returns (bytes32) {
        return bytes32(uint256(uint160(a)));
    }

    /// @dev Returns the address and whether the 32-byte value is a valid left-padded address.
    function toAddress(bytes32 b) internal pure returns (address a, bool valid) {
        valid = uint256(b) <= type(uint160).max;
        a = address(uint160(uint256(b)));
    }
}
