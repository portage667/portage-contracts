// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.24;

import {
    ILayerZeroEndpointV2,
    ILayerZeroReceiver,
    IIdentityRegistry,
    IRegulatedToken,
    IQuarantine,
    MessagingParams,
    MessagingFee,
    MessagingReceipt,
    Origin
} from "./interfaces/IPortage.sol";
import {PortageMessage} from "./PortageMessage.sol";

/// @title PortageAdapter
/// @notice LayerZero V2 OFT-style adapter for an ERC-3643 token. It mirrors the Soroban adapter:
/// the sender must be verified before a send, and an inbound transfer to an ineligible
/// recipient is quarantined instead of being delivered or burned.
///
/// This contract implements LayerZero's receiver interface (`allowInitializePath`, `nextNonce`,
/// `lzReceive`) and calls the endpoint directly, so it has no external dependencies.
contract PortageAdapter is ILayerZeroReceiver {
    using PortageMessage for PortageMessage.Message;

    enum Mode {
        Lock,
        BurnMint
    }

    address public immutable owner;
    IRegulatedToken public immutable token;
    IIdentityRegistry public immutable registry;
    ILayerZeroEndpointV2 public immutable endpoint;
    IQuarantine public immutable quarantine;
    Mode public immutable mode;

    bool public paused;
    mapping(uint32 eid => bytes32 peer) public peers;
    /// @dev Keyed by GUID, not nonce: nonces restart when a peer is replaced.
    mapping(bytes32 guid => bool) public processed;

    uint256 private _locked = 1;

    event PeerSet(uint32 indexed eid, bytes32 peer);
    event Paused(bool paused);
    event Sent(uint32 indexed dstEid, address indexed from, bytes32 recipient, uint256 amount, bytes32 guid);
    event Received(uint32 indexed srcEid, address indexed to, uint256 amount, uint64 nonce);
    event Quarantined(uint32 indexed srcEid, address indexed to, uint256 amount, uint64 nonce, uint256 id);
    event Released(uint256 indexed id, address indexed to, uint256 amount);
    event Refunded(uint256 indexed id, uint32 dstEid, uint256 amount, bytes32 guid);

    error NotOwner();
    error NotEndpoint();
    error Reentrancy();
    error PausedError();
    error UnknownPeer();
    error InvalidAmount();
    error SlippageExceeded();
    error SenderNotVerified();
    error BadRecipient();
    error AlreadyProcessed();
    error TransferFailed();

    modifier onlyOwner() {
        if (msg.sender != owner) revert NotOwner();
        _;
    }

    modifier nonReentrant() {
        if (_locked != 1) revert Reentrancy();
        _locked = 2;
        _;
        _locked = 1;
    }

    constructor(
        address owner_,
        IRegulatedToken token_,
        IIdentityRegistry registry_,
        ILayerZeroEndpointV2 endpoint_,
        IQuarantine quarantine_,
        Mode mode_
    ) {
        owner = owner_;
        token = token_;
        registry = registry_;
        endpoint = endpoint_;
        quarantine = quarantine_;
        mode = mode_;
    }

    // ----- issuer agent controls -----

    function setPeer(uint32 eid, bytes32 peer) external onlyOwner {
        peers[eid] = peer;
        emit PeerSet(eid, peer);
    }

    function setPaused(bool paused_) external onlyOwner {
        paused = paused_;
        emit Paused(paused_);
    }

    /// @notice Set the address allowed to configure DVNs, executor and libraries for this adapter on
    /// the LayerZero endpoint. The zero address removes the delegate.
    function setDelegate(address delegate) external onlyOwner {
        endpoint.setDelegate(delegate);
    }

    /// @notice Deliver a quarantined transfer after the recipient has been verified. An entry whose
    /// recipient could not be represented on this chain can only be refunded.
    function release(uint256 id) external onlyOwner nonReentrant {
        IQuarantine.Entry memory e = quarantine.resolve(id, IQuarantine.Status.Released);
        if (e.recipient == address(this) || !registry.isVerified(e.recipient)) revert BadRecipient();
        _deliver(e.recipient, e.amount);
        emit Released(id, e.recipient, e.amount);
    }

    /// @notice Return a quarantined transfer to its origin chain. Pay the messaging fee with
    /// msg.value. Value is released on the origin chain, never burned.
    function refund(uint256 id, bytes calldata options)
        external
        payable
        onlyOwner
        nonReentrant
    {
        IQuarantine.Entry memory e = quarantine.resolve(id, IQuarantine.Status.Refunded);
        bytes memory message = PortageMessage.encode(
            PortageMessage.Message({
                recipientKind: e.senderKind,
                senderKind: PortageMessage.KIND_RAW,
                recipient: e.sender,
                amount: uint128(e.amount),
                sender: PortageMessage.toBytes32(address(this))
            })
        );
        MessagingReceipt memory r = _dispatch(e.srcEid, message, options, msg.value, msg.sender);
        emit Refunded(id, e.srcEid, e.amount, r.guid);
    }

    // ----- send path -----

    /// @notice Quote the native messaging fee for a send.
    function quoteSend(uint32 dstEid, bytes32 recipient, uint8 recipientKind, uint256 amount, bytes calldata options)
        external
        view
        returns (MessagingFee memory)
    {
        bytes memory message = _encode(recipientKind, recipient, amount);
        return endpoint.quote(
            MessagingParams(dstEid, _peer(dstEid), message, options, false), address(this)
        );
    }

    /// @notice Send `amount` to `recipient` on `dstEid`. Pay the messaging fee with msg.value.
    /// Reverts if the sender is not verified, or if the token rejects the transfer or burn.
    function send(
        uint32 dstEid,
        uint8 recipientKind,
        bytes32 recipient,
        uint256 amount,
        uint256 minAmount,
        bytes calldata options,
        address refundAddress
    ) external payable nonReentrant returns (bytes32 guid) {
        if (paused) revert PausedError();
        // Soroban amounts are i128: a larger value could never be delivered there.
        if (amount == 0 || amount > uint128(type(int128).max)) revert InvalidAmount();
        if (amount < minAmount) revert SlippageExceeded();
        if (recipientKind > 2) revert BadRecipient();
        if (!registry.isVerified(msg.sender)) revert SenderNotVerified();

        if (mode == Mode.Lock) {
            if (!token.transferFrom(msg.sender, address(this), amount)) revert TransferFailed();
        } else {
            token.burn(msg.sender, amount);
        }

        bytes memory message = _encode(recipientKind, recipient, amount);
        MessagingReceipt memory r = _dispatch(dstEid, message, options, msg.value, refundAddress);
        guid = r.guid;
        emit Sent(dstEid, msg.sender, recipient, amount, guid);
    }

    // ----- receive path -----

    /// @notice The endpoint accepts a first message only on a path to a registered peer.
    function allowInitializePath(Origin calldata origin) external view returns (bool) {
        return _isPeer(origin);
    }

    /// @notice Zero means unordered delivery.
    function nextNonce(uint32, bytes32) external pure returns (uint64) {
        return 0;
    }

    /// @notice Called by the LayerZero endpoint. Does not revert on compliance failure: an
    /// ineligible or unusable recipient is quarantined so the message is consumed and value is
    /// preserved.
    function lzReceive(
        Origin calldata origin,
        bytes32 guid,
        bytes calldata message,
        address, /* executor */
        bytes calldata /* extraData */
    ) external payable {
        if (msg.sender != address(endpoint)) revert NotEndpoint();
        if (!_isPeer(origin)) revert UnknownPeer();
        if (processed[guid]) revert AlreadyProcessed();
        processed[guid] = true;

        PortageMessage.Message memory m = PortageMessage.decode(message);
        if (m.amount == 0) revert InvalidAmount();
        (address to, bool valid) = PortageMessage.toAddress(m.recipient);
        // A recipient that is not an address on this chain is recorded against the adapter itself:
        // it can never be released, only refunded to the origin sender.
        if (!valid || to == address(0) || m.recipientKind != PortageMessage.KIND_RAW) {
            to = address(this);
        }

        if (to != address(this) && registry.isVerified(to) && _tryDeliver(to, m.amount)) {
            emit Received(origin.srcEid, to, m.amount, origin.nonce);
            return;
        }
        uint256 id = quarantine.record(
            guid, origin.srcEid, origin.nonce, to, m.amount, m.senderKind, m.sender
        );
        emit Quarantined(origin.srcEid, to, m.amount, origin.nonce, id);
    }

    // ----- internals -----

    function _isPeer(Origin calldata origin) internal view returns (bool) {
        bytes32 peer = peers[origin.srcEid];
        return peer != bytes32(0) && peer == origin.sender;
    }

    function _peer(uint32 eid) internal view returns (bytes32 p) {
        p = peers[eid];
        if (p == bytes32(0)) revert UnknownPeer();
    }

    function _encode(uint8 recipientKind, bytes32 recipient, uint256 amount)
        internal
        view
        returns (bytes memory)
    {
        return PortageMessage.encode(
            PortageMessage.Message({
                recipientKind: recipientKind,
                senderKind: PortageMessage.KIND_RAW,
                recipient: recipient,
                amount: uint128(amount),
                sender: PortageMessage.toBytes32(msg.sender)
            })
        );
    }

    function _dispatch(
        uint32 dstEid,
        bytes memory message,
        bytes calldata options,
        uint256 fee,
        address refundAddress
    ) internal returns (MessagingReceipt memory) {
        return endpoint.send{value: fee}(
            MessagingParams(dstEid, _peer(dstEid), message, options, false), refundAddress
        );
    }

    function _deliver(address to, uint256 amount) internal {
        if (mode == Mode.Lock) {
            if (!token.transfer(to, amount)) revert TransferFailed();
        } else {
            token.mint(to, amount);
        }
    }

    function _tryDeliver(address to, uint256 amount) internal returns (bool ok) {
        if (mode == Mode.Lock) {
            try token.transfer(to, amount) returns (bool success) {
                ok = success;
            } catch {
                ok = false;
            }
        } else {
            try token.mint(to, amount) {
                ok = true;
            } catch {
                ok = false;
            }
        }
    }
}
