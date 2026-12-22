// SPDX-License-Identifier: Apache-2.0
pragma solidity ^0.8.24;

import {Test} from "./utils/Test.sol";
import {PortageAdapter} from "../src/PortageAdapter.sol";
import {Quarantine} from "../src/Quarantine.sol";
import {PortageMessage} from "../src/PortageMessage.sol";
import {IQuarantine, Origin, ILayerZeroEndpointV2, IIdentityRegistry, IRegulatedToken} from "../src/interfaces/IPortage.sol";
import {MockRegistry, MockToken, MockEndpoint} from "./mocks/Mocks.sol";

abstract contract Base is Test {
    uint32 constant STELLAR_EID = 40600;
    bytes32 constant PEER = bytes32(uint256(0xBEEF));

    address issuer = makeAddr("issuer");
    address alice = makeAddr("alice");
    address bob = makeAddr("bob");
    address mallory = makeAddr("mallory");

    MockRegistry registry;
    MockToken token;
    MockEndpoint endpoint;
    Quarantine quarantine;
    PortageAdapter adapter;

    function _mode() internal pure virtual returns (PortageAdapter.Mode);

    function setUp() public {
        registry = new MockRegistry();
        token = new MockToken(registry);
        endpoint = new MockEndpoint();
        quarantine = new Quarantine(issuer);
        adapter = new PortageAdapter(
            issuer,
            token,
            IIdentityRegistry(address(registry)),
            ILayerZeroEndpointV2(address(endpoint)),
            IQuarantine(address(quarantine)),
            _mode()
        );
        vm.startPrank(issuer);
        quarantine.setAdapter(address(adapter));
        adapter.setPeer(STELLAR_EID, PEER);
        vm.stopPrank();
        registry.setVerified(address(adapter), true);
        registry.setVerified(alice, true);
        registry.setVerified(bob, true);
        vm.deal(alice, 10 ether);
        vm.deal(issuer, 10 ether);
    }

    function _inbound(address to, uint128 amount) internal pure returns (bytes memory) {
        return PortageMessage.encode(
            PortageMessage.Message({
                recipientKind: PortageMessage.KIND_RAW,
                senderKind: PortageMessage.KIND_STELLAR_ACCOUNT,
                recipient: PortageMessage.toBytes32(to),
                amount: amount,
                sender: bytes32(uint256(0x57E11A))
            })
        );
    }

    function _deliver(uint64 nonce, bytes memory message) internal {
        endpoint.deliver(address(adapter), STELLAR_EID, PEER, nonce, message);
    }
}

contract PortageAdapterLockTest is Base {
    function _mode() internal pure override returns (PortageAdapter.Mode) {
        return PortageAdapter.Mode.Lock;
    }

    function _fund(address who, uint256 amount) internal {
        registry.setVerified(who, true);
        token.mint(who, amount);
    }

    function test_send_locksTokensAndQueuesMessage() public {
        _fund(alice, 1_000);
        vm.startPrank(alice);
        token.approve(address(adapter), 400);
        bytes32 guid = adapter.send{value: 0.01 ether}(
            STELLAR_EID, 1, bytes32(uint256(0x1234)), 400, 400, "", alice
        );
        vm.stopPrank();

        assertEq(token.balanceOf(alice), 600);
        assertEq(token.balanceOf(address(adapter)), 400);
        assertEq(endpoint.sentCount(), 1);
        assertEq(guid, bytes32(uint256(1)));
        PortageMessage.Message memory m = this.decode(endpoint.sentMessage(0));
        assertEq(m.amount, 400);
        assertEq(m.recipient, bytes32(uint256(0x1234)));
        assertEq(m.recipientKind, 1);
        assertEq(m.sender, PortageMessage.toBytes32(alice));
    }

    function decode(bytes calldata raw) external pure returns (PortageMessage.Message memory) {
        return PortageMessage.decode(raw);
    }

    function test_send_revertsForUnverifiedSender() public {
        _fund(alice, 1_000);
        registry.setVerified(alice, false);
        vm.prank(alice);
        vm.expectRevert(PortageAdapter.SenderNotVerified.selector);
        adapter.send{value: 0.01 ether}(STELLAR_EID, 1, bytes32(uint256(1)), 10, 10, "", alice);
        assertEq(endpoint.sentCount(), 0);
    }

    function test_send_revertsWhenTokenRejects() public {
        _fund(alice, 1_000);
        token.freeze(alice);
        vm.startPrank(alice);
        token.approve(address(adapter), 10);
        vm.expectRevert(bytes("frozen"));
        adapter.send{value: 0.01 ether}(STELLAR_EID, 1, bytes32(uint256(1)), 10, 10, "", alice);
        vm.stopPrank();
        assertEq(endpoint.sentCount(), 0);
    }

    function test_send_validatesInputAndPause() public {
        _fund(alice, 1_000);
        vm.startPrank(alice);
        token.approve(address(adapter), 1_000);
        vm.expectRevert(PortageAdapter.InvalidAmount.selector);
        adapter.send{value: 0.01 ether}(STELLAR_EID, 1, bytes32(uint256(1)), 0, 0, "", alice);
        vm.expectRevert(PortageAdapter.SlippageExceeded.selector);
        adapter.send{value: 0.01 ether}(STELLAR_EID, 1, bytes32(uint256(1)), 10, 11, "", alice);
        vm.expectRevert(PortageAdapter.UnknownPeer.selector);
        adapter.send{value: 0.01 ether}(999, 1, bytes32(uint256(1)), 10, 10, "", alice);
        vm.expectRevert(PortageAdapter.BadRecipient.selector);
        adapter.send{value: 0.01 ether}(STELLAR_EID, 3, bytes32(uint256(1)), 10, 10, "", alice);
        vm.stopPrank();

        vm.prank(issuer);
        adapter.setPaused(true);
        vm.prank(alice);
        vm.expectRevert(PortageAdapter.PausedError.selector);
        adapter.send{value: 0.01 ether}(STELLAR_EID, 1, bytes32(uint256(1)), 10, 10, "", alice);
    }

    function test_lzReceive_deliversToVerifiedRecipient() public {
        _fund(address(adapter), 500);
        _deliver(1, _inbound(bob, 300));
        assertEq(token.balanceOf(bob), 300);
        assertEq(token.balanceOf(address(adapter)), 200);
        assertEq(quarantine.count(), 0);
    }

    function test_lzReceive_quarantinesUnverifiedRecipient() public {
        _fund(address(adapter), 500);
        _deliver(1, _inbound(mallory, 300));
        assertEq(token.balanceOf(mallory), 0);
        assertEq(token.balanceOf(address(adapter)), 500);
        assertEq(quarantine.count(), 1);
        IQuarantine.Entry memory e = quarantine.get(0);
        assertEq(e.recipient, mallory);
        assertEq(e.amount, 300);
        assertEq(uint8(e.status), uint8(IQuarantine.Status.Pending));
    }

    function test_lzReceive_quarantinesWhenTokenRejectsTransfer() public {
        _fund(address(adapter), 500);
        token.freeze(address(adapter));
        _deliver(1, _inbound(bob, 300));
        assertEq(token.balanceOf(bob), 0);
        assertEq(quarantine.count(), 1);
    }

    function test_lzReceive_rejectsReplayWrongPeerAndForeignCaller() public {
        _fund(address(adapter), 500);
        bytes memory msg1 = _inbound(bob, 10);
        _deliver(1, msg1);

        vm.expectRevert(PortageAdapter.AlreadyProcessed.selector);
        _deliver(1, msg1);

        Origin memory wrongSender = Origin(STELLAR_EID, bytes32(uint256(1)), 2);
        vm.expectRevert(PortageAdapter.UnknownPeer.selector);
        endpoint.deliverUnchecked(address(adapter), wrongSender, bytes32(uint256(2)), msg1);

        Origin memory wrongEid = Origin(777, PEER, 3);
        vm.expectRevert(PortageAdapter.UnknownPeer.selector);
        endpoint.deliverUnchecked(address(adapter), wrongEid, bytes32(uint256(3)), msg1);

        vm.prank(mallory);
        vm.expectRevert(PortageAdapter.NotEndpoint.selector);
        adapter.lzReceive(Origin(STELLAR_EID, PEER, 4), bytes32(0), msg1, address(0), "");
        assertEq(token.balanceOf(bob), 10);
    }

    function test_lzReceive_rejectsMalformedMessages() public {
        bytes memory shortMsg = hex"0102";
        vm.expectRevert(PortageMessage.BadMessage.selector);
        _deliver(1, shortMsg);

        vm.expectRevert(PortageAdapter.InvalidAmount.selector);
        _deliver(2, _inbound(bob, 0));

        assertEq(quarantine.count(), 0);
    }

    /// Value with a recipient this chain cannot represent must stay recoverable: it is quarantined
    /// against the adapter, cannot be released, and can be refunded.
    function test_lzReceive_quarantinesUnusableRecipients() public {
        _fund(address(adapter), 500);
        bytes32 origin = bytes32(uint256(0x57E11A));
        // Not a left-padded address, the zero address, a Stellar kind, and the adapter itself.
        _deliver(1, PortageMessage.encode(PortageMessage.Message(0, 1, bytes32(type(uint256).max), 5, origin)));
        _deliver(2, PortageMessage.encode(PortageMessage.Message(0, 1, bytes32(0), 5, origin)));
        _deliver(3, PortageMessage.encode(PortageMessage.Message(1, 1, PortageMessage.toBytes32(bob), 5, origin)));
        _deliver(4, _inbound(address(adapter), 5));
        assertEq(quarantine.count(), 4);
        assertEq(token.balanceOf(address(adapter)), 500);

        for (uint256 id = 0; id < 4; id++) {
            assertEq(quarantine.get(id).recipient, address(adapter));
            vm.prank(issuer);
            vm.expectRevert(PortageAdapter.BadRecipient.selector);
            adapter.release(id);
        }
        vm.prank(issuer);
        adapter.refund{value: 0.01 ether}(0, "");
        PortageMessage.Message memory m = this.decode(endpoint.sentMessage(0));
        assertEq(m.amount, 5);
        assertEq(m.recipient, origin);
    }

    function test_pathHooks_followTheRegisteredPeer() public {
        assertEq(adapter.allowInitializePath(Origin(STELLAR_EID, PEER, 1)) ? 1 : 0, 1);
        assertEq(adapter.allowInitializePath(Origin(STELLAR_EID, bytes32(uint256(1)), 1)) ? 1 : 0, 0);
        assertEq(adapter.allowInitializePath(Origin(777, PEER, 1)) ? 1 : 0, 0);
        // An unset peer never matches a zero sender.
        assertEq(adapter.allowInitializePath(Origin(777, bytes32(0), 1)) ? 1 : 0, 0);
        assertEq(adapter.nextNonce(STELLAR_EID, PEER), 0);

        bytes memory message = _inbound(bob, 1);
        vm.expectRevert(MockEndpoint.PathNotInitializable.selector);
        endpoint.deliver(address(adapter), 777, PEER, 1, message);
    }

    function test_setDelegate_onlyOwner() public {
        vm.prank(mallory);
        vm.expectRevert(PortageAdapter.NotOwner.selector);
        adapter.setDelegate(mallory);
        vm.prank(issuer);
        adapter.setDelegate(issuer);
        assertEq(endpoint.delegates(address(adapter)), issuer);
    }

    function test_send_rejectsAmountsSorobanCannotRepresent() public {
        uint256 tooLarge = uint256(uint128(type(int128).max)) + 1;
        vm.prank(alice);
        vm.expectRevert(PortageAdapter.InvalidAmount.selector);
        adapter.send{value: 0.01 ether}(STELLAR_EID, 1, bytes32(uint256(1)), tooLarge, 0, "", alice);
    }

    function test_issuer_releasesAfterVerification() public {
        _fund(address(adapter), 500);
        _deliver(1, _inbound(mallory, 300));

        vm.prank(issuer);
        vm.expectRevert(PortageAdapter.BadRecipient.selector);
        adapter.release(0);

        registry.setVerified(mallory, true);
        vm.prank(issuer);
        adapter.release(0);
        assertEq(token.balanceOf(mallory), 300);
        assertEq(uint8(quarantine.get(0).status), uint8(IQuarantine.Status.Released));

        vm.prank(issuer);
        vm.expectRevert(Quarantine.NotPending.selector);
        adapter.release(0);
    }

    function test_issuer_refundsToOriginChain() public {
        _fund(address(adapter), 500);
        _deliver(1, _inbound(mallory, 300));
        vm.prank(issuer);
        adapter.refund{value: 0.01 ether}(0, "");
        assertEq(uint8(quarantine.get(0).status), uint8(IQuarantine.Status.Refunded));
        assertEq(endpoint.sentCount(), 1);
        PortageMessage.Message memory m = this.decode(endpoint.sentMessage(0));
        assertEq(m.amount, 300);
        assertEq(m.recipient, bytes32(uint256(0x57E11A)));
        assertEq(m.recipientKind, PortageMessage.KIND_STELLAR_ACCOUNT);
        // Value stays locked in the adapter until the origin chain releases it.
        assertEq(token.balanceOf(address(adapter)), 500);
    }

    function test_onlyIssuerResolves() public {
        _fund(address(adapter), 500);
        _deliver(1, _inbound(mallory, 300));
        vm.prank(mallory);
        vm.expectRevert(PortageAdapter.NotOwner.selector);
        adapter.release(0);
        vm.prank(mallory);
        vm.expectRevert(Quarantine.NotAdapter.selector);
        quarantine.resolve(0, IQuarantine.Status.Released);
    }

    function test_quoteSend() public view {
        assertEq(adapter.quoteSend(STELLAR_EID, bytes32(uint256(1)), 1, 10, "").nativeFee, 0.01 ether);
    }
}

contract PortageAdapterBurnMintTest is Base {
    function _mode() internal pure override returns (PortageAdapter.Mode) {
        return PortageAdapter.Mode.BurnMint;
    }

    function test_send_burns() public {
        token.mint(alice, 1_000);
        vm.prank(alice);
        adapter.send{value: 0.01 ether}(STELLAR_EID, 1, bytes32(uint256(1)), 250, 250, "", alice);
        assertEq(token.balanceOf(alice), 750);
        assertEq(token.totalSupply(), 750);
    }

    function test_receive_mintsToVerified() public {
        _deliver(1, _inbound(bob, 300));
        assertEq(token.balanceOf(bob), 300);
        assertEq(token.totalSupply(), 300);
    }

    function test_receive_neverMintsForUnverified() public {
        _deliver(1, _inbound(mallory, 300));
        assertEq(token.totalSupply(), 0);
        assertEq(quarantine.count(), 1);
    }

    function test_quarantine_isOneShotPerMessage() public {
        _deliver(1, _inbound(mallory, 300));
        bytes32 guid = quarantine.get(0).guid;
        vm.prank(address(adapter));
        vm.expectRevert(Quarantine.DuplicateTransfer.selector);
        quarantine.record(guid, STELLAR_EID, 1, mallory, 1, 0, bytes32(0));
    }

    /// Nonces restart when a peer is replaced; the new peer's first message must still arrive.
    function test_receive_acceptsRestartedNoncesAfterPeerChange() public {
        _deliver(1, _inbound(mallory, 10));
        bytes32 newPeer = bytes32(uint256(0xCAFE));
        vm.prank(issuer);
        adapter.setPeer(STELLAR_EID, newPeer);
        endpoint.deliver(address(adapter), STELLAR_EID, newPeer, 1, _inbound(mallory, 20));
        assertEq(quarantine.count(), 2);
        assertEq(quarantine.get(1).amount, 20);
    }

    function testFuzz_unverifiedNeverReceivesValue(address to, uint128 amount) public {
        vm.assume(amount > 0 && to != address(0));
        vm.assume(!registry.isVerified(to));
        _deliver(1, _inbound(to, amount));
        assertEq(token.balanceOf(to), 0);
        assertEq(token.totalSupply(), 0);
        assertEq(quarantine.count(), 1);
    }
}

/// @dev The same bytes are asserted in the Rust tests (`message_golden_vector`) and in the
/// TypeScript SDK tests, so a layout change in any one implementation fails all three suites.
contract PortageMessageTest is Test {
    function test_message_goldenVector() public pure {
        bytes memory golden = hex"010100"
            hex"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
            hex"000000000000000000000000000f4240"
            hex"0000000000000000000000001111111111111111111111111111111111111111";
        bytes memory encoded = PortageMessage.encode(
            PortageMessage.Message({
                recipientKind: PortageMessage.KIND_STELLAR_ACCOUNT,
                senderKind: PortageMessage.KIND_RAW,
                recipient: bytes32(hex"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
                amount: 1_000_000,
                sender: PortageMessage.toBytes32(address(0x1111111111111111111111111111111111111111))
            })
        );
        assertEq(keccak256(encoded), keccak256(golden));
        assertEq(encoded.length, 83);
    }

    function test_toAddress_rejectsValuesAboveTwentyBytes() public pure {
        (, bool ok) = PortageMessage.toAddress(bytes32(uint256(type(uint160).max) + 1));
        assertEq(ok ? 1 : 0, 0);
        (address a, bool ok2) = PortageMessage.toAddress(bytes32(uint256(0xBEEF)));
        assertEq(ok2 ? 1 : 0, 1);
        assertEq(a, address(uint160(0xBEEF)));
    }
}
