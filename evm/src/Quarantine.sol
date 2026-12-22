// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.24;

import {IQuarantine} from "./interfaces/IPortage.sol";

/// @title Quarantine
/// @notice Ledger of inbound cross-chain transfers that failed identity or compliance checks.
/// Value stays in the adapter's custody (locked or never minted). Only the adapter writes here,
/// and the adapter only resolves entries on the issuer agent's instruction.
contract Quarantine is IQuarantine {
    address public immutable owner;
    address public adapter;
    uint256 public count;

    mapping(uint256 id => Entry) private _entries;
    mapping(bytes32 guid => bool) private _seen;

    event EntryRecorded(uint256 indexed id, address indexed recipient, uint256 amount);
    event EntryResolved(uint256 indexed id, Status status);

    error NotOwner();
    error NotAdapter();
    error AdapterAlreadySet();
    error UnknownEntry();
    error NotPending();
    error InvalidAmount();
    error DuplicateTransfer();

    constructor(address owner_) {
        owner = owner_;
    }

    /// @notice One-time binding to the adapter.
    function setAdapter(address adapter_) external {
        if (msg.sender != owner) revert NotOwner();
        if (adapter != address(0)) revert AdapterAlreadySet();
        adapter = adapter_;
    }

    function record(
        bytes32 guid,
        uint32 srcEid,
        uint64 nonce,
        address recipient,
        uint256 amount,
        uint8 senderKind,
        bytes32 sender
    ) external returns (uint256 id) {
        if (msg.sender != adapter) revert NotAdapter();
        if (amount == 0) revert InvalidAmount();
        if (_seen[guid]) revert DuplicateTransfer();
        _seen[guid] = true;
        id = count++;
        _entries[id] =
            Entry(guid, srcEid, nonce, recipient, amount, senderKind, sender, Status.Pending);
        emit EntryRecorded(id, recipient, amount);
    }

    function resolve(uint256 id, Status status) external returns (Entry memory e) {
        if (msg.sender != adapter) revert NotAdapter();
        if (status != Status.Released && status != Status.Refunded) revert NotPending();
        e = _entries[id];
        if (e.status == Status.None) revert UnknownEntry();
        if (e.status != Status.Pending) revert NotPending();
        _entries[id].status = status;
        e.status = status;
        emit EntryResolved(id, status);
    }

    function get(uint256 id) external view returns (Entry memory e) {
        e = _entries[id];
        if (e.status == Status.None) revert UnknownEntry();
    }
}
