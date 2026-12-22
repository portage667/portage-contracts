// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.24;

/// @notice LayerZero V2 endpoint types (subset, same layout as LayerZero's ILayerZeroEndpointV2).
struct MessagingParams {
    uint32 dstEid;
    bytes32 receiver;
    bytes message;
    bytes options;
    bool payInLzToken;
}

struct MessagingFee {
    uint256 nativeFee;
    uint256 lzTokenFee;
}

struct MessagingReceipt {
    bytes32 guid;
    uint64 nonce;
    MessagingFee fee;
}

struct Origin {
    uint32 srcEid;
    bytes32 sender;
    uint64 nonce;
}

interface ILayerZeroEndpointV2 {
    function quote(MessagingParams calldata params, address sender)
        external
        view
        returns (MessagingFee memory);

    function send(MessagingParams calldata params, address refundAddress)
        external
        payable
        returns (MessagingReceipt memory);

    function setDelegate(address delegate) external;
}

/// @notice What a LayerZero V2 endpoint and executor call on a receiving application.
interface ILayerZeroReceiver {
    function allowInitializePath(Origin calldata origin) external view returns (bool);

    function nextNonce(uint32 srcEid, bytes32 sender) external view returns (uint64);

    function lzReceive(
        Origin calldata origin,
        bytes32 guid,
        bytes calldata message,
        address executor,
        bytes calldata extraData
    ) external payable;
}

/// @notice ERC-3643 identity registry (subset).
interface IIdentityRegistry {
    function isVerified(address user) external view returns (bool);
}

/// @notice ERC-3643 token (subset). `mint` and `burn` are restricted to token agents.
interface IRegulatedToken {
    function transfer(address to, uint256 amount) external returns (bool);
    function transferFrom(address from, address to, uint256 amount) external returns (bool);
    function mint(address to, uint256 amount) external;
    function burn(address from, uint256 amount) external;
}

interface IQuarantine {
    enum Status {
        None,
        Pending,
        Released,
        Refunded
    }

    struct Entry {
        bytes32 guid;
        uint32 srcEid;
        uint64 nonce;
        address recipient;
        uint256 amount;
        uint8 senderKind;
        bytes32 sender;
        Status status;
    }

    function record(
        bytes32 guid,
        uint32 srcEid,
        uint64 nonce,
        address recipient,
        uint256 amount,
        uint8 senderKind,
        bytes32 sender
    ) external returns (uint256 id);

    function resolve(uint256 id, Status status) external returns (Entry memory);
}
