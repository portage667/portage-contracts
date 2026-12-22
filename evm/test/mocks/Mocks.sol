// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.24;

import {
    ILayerZeroEndpointV2,
    ILayerZeroReceiver,
    IIdentityRegistry,
    IRegulatedToken,
    MessagingParams,
    MessagingFee,
    MessagingReceipt,
    Origin
} from "../../src/interfaces/IPortage.sol";

contract MockRegistry is IIdentityRegistry {
    mapping(address => bool) public verified;

    function setVerified(address a, bool v) external {
        verified[a] = v;
    }

    function isVerified(address a) external view returns (bool) {
        return verified[a];
    }
}

/// @dev ERC-3643 style token: receivers must be verified, frozen holders cannot send, and
/// mint/burn are open for the test adapter (stands in for the agent role).
contract MockToken is IRegulatedToken {
    MockRegistry public registry;
    mapping(address => uint256) public balanceOf;
    mapping(address => mapping(address => uint256)) public allowance;
    mapping(address => bool) public frozen;
    uint256 public totalSupply;

    constructor(MockRegistry r) {
        registry = r;
    }

    function freeze(address a) external {
        frozen[a] = true;
    }

    function approve(address spender, uint256 amount) external {
        allowance[msg.sender][spender] = amount;
    }

    function mint(address to, uint256 amount) external {
        require(registry.isVerified(to), "recipient not verified");
        balanceOf[to] += amount;
        totalSupply += amount;
    }

    function burn(address from, uint256 amount) external {
        require(!frozen[from], "frozen");
        balanceOf[from] -= amount;
        totalSupply -= amount;
    }

    function transfer(address to, uint256 amount) external returns (bool) {
        _move(msg.sender, to, amount);
        return true;
    }

    function transferFrom(address from, address to, uint256 amount) external returns (bool) {
        allowance[from][msg.sender] -= amount;
        _move(from, to, amount);
        return true;
    }

    function _move(address from, address to, uint256 amount) internal {
        require(!frozen[from], "frozen");
        require(registry.isVerified(to), "recipient not verified");
        balanceOf[from] -= amount;
        balanceOf[to] += amount;
    }
}

contract MockEndpoint is ILayerZeroEndpointV2 {
    struct Sent {
        address sender;
        uint32 dstEid;
        bytes32 receiver;
        bytes message;
        uint256 value;
    }

    Sent[] public sent;
    uint256 public fee = 0.01 ether;
    mapping(address oapp => address) public delegates;

    error PathNotInitializable();

    function setDelegate(address delegate) external {
        delegates[msg.sender] = delegate;
    }

    function quote(MessagingParams calldata, address) external view returns (MessagingFee memory) {
        return MessagingFee(fee, 0);
    }

    function send(MessagingParams calldata p, address) external payable returns (MessagingReceipt memory r) {
        require(msg.value >= fee, "fee too low");
        sent.push(Sent(msg.sender, p.dstEid, p.receiver, p.message, msg.value));
        r.guid = bytes32(sent.length);
        r.nonce = uint64(sent.length);
    }

    function sentCount() external view returns (uint256) {
        return sent.length;
    }

    function sentMessage(uint256 i) external view returns (bytes memory) {
        return sent[i].message;
    }

    /// @dev Like the real endpoint, a path must be allowed by the receiver before a message on it
    /// can be verified and delivered.
    function deliver(address oapp, uint32 srcEid, bytes32 sender, uint64 nonce, bytes calldata message)
        external
    {
        Origin memory origin = Origin(srcEid, sender, nonce);
        if (!ILayerZeroReceiver(oapp).allowInitializePath(origin)) revert PathNotInitializable();
        ILayerZeroReceiver(oapp).lzReceive(origin, guidOf(srcEid, sender, nonce), message, msg.sender, "");
    }

    /// @dev Skips the path check, to test the adapter's own peer check.
    function deliverUnchecked(address oapp, Origin calldata origin, bytes32 guid, bytes calldata message)
        external
    {
        ILayerZeroReceiver(oapp).lzReceive(origin, guid, message, msg.sender, "");
    }

    function guidOf(uint32 srcEid, bytes32 sender, uint64 nonce) public pure returns (bytes32) {
        return keccak256(abi.encodePacked(nonce, srcEid, sender));
    }
}
