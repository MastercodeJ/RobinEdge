// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import "forge-std/Test.sol";
import "../src/RobinPumpRouter.sol";
import "../src/interfaces/IERC20.sol";

/// @dev Mock factory for testing.
contract MockFactory {
    mapping(address => MockCurve) public curves;

    struct MockCurve {
        uint256 price;
        uint256 supply;
        uint256 reserve;
        uint256 marketCap;
        bool graduated;
    }

    MockToken public lastToken;

    function setToken(address token, uint256 price, bool graduated) external {
        curves[token] = MockCurve(price, 1e24, 1 ether, price * 1e6, graduated);
    }

    function getBondingCurveInfo(address token)
        external
        view
        returns (uint256, uint256, uint256, uint256, bool)
    {
        MockCurve memory c = curves[token];
        return (c.price, c.supply, c.reserve, c.marketCap, c.graduated);
    }

    function buyTokens(address token) external payable {
        // Mint mock tokens to caller
        MockToken(token).mint(msg.sender, msg.value * 1e6);
    }

    function sellTokens(address token, uint256 amount) external {
        MockToken(token).burn(msg.sender, amount);
        uint256 ethOut = amount / 1e6;
        (bool ok, ) = msg.sender.call{value: ethOut}("");
        require(ok);
    }

    receive() external payable {}
}

contract MockToken {
    string public name = "MockToken";
    string public symbol = "MOCK";
    uint8 public decimals = 18;
    mapping(address => uint256) public balanceOf;
    mapping(address => mapping(address => uint256)) public allowance;

    function mint(address to, uint256 amount) external {
        balanceOf[to] += amount;
    }

    function burn(address from, uint256 amount) external {
        balanceOf[from] -= amount;
    }

    function transfer(address to, uint256 amount) external returns (bool) {
        balanceOf[msg.sender] -= amount;
        balanceOf[to] += amount;
        return true;
    }

    function transferFrom(address from, address to, uint256 amount) external returns (bool) {
        allowance[from][msg.sender] -= amount;
        balanceOf[from] -= amount;
        balanceOf[to] += amount;
        return true;
    }

    function approve(address spender, uint256 amount) external returns (bool) {
        allowance[msg.sender][spender] = amount;
        return true;
    }
}

contract RobinPumpRouterTest is Test {
    RobinPumpRouter public router;
    MockFactory public factory;
    MockToken public token;

    address public owner = address(this);

    function setUp() public {
        factory = new MockFactory();
        router = new RobinPumpRouter(address(factory));
        token = new MockToken();

        // Fund factory so it can pay out on sells
        vm.deal(address(factory), 100 ether);

        // Set up a token on the mock bonding curve
        factory.setToken(address(token), 1e15, false); // price = 0.001 ETH
    }

    function test_owner() public view {
        assertEq(router.owner(), owner);
    }

    function test_snipeBuy() public {
        uint256 deadline = block.number + 10;
        router.snipeBuy{value: 0.1 ether}(address(token), 1e15, deadline);

        // Router should have forwarded tokens to owner
        assertGt(token.balanceOf(owner), 0);
        assertEq(token.balanceOf(address(router)), 0);
    }

    function test_snipeBuy_reverts_graduated() public {
        factory.setToken(address(token), 1e15, true);
        uint256 deadline = block.number + 10;

        vm.expectRevert("Already graduated");
        router.snipeBuy{value: 0.1 ether}(address(token), 1e15, deadline);
    }

    function test_snipeBuy_reverts_price_too_high() public {
        uint256 deadline = block.number + 10;

        vm.expectRevert("Price too high");
        router.snipeBuy{value: 0.1 ether}(address(token), 1e14, deadline); // maxPrice < currentPrice
    }

    function test_snipeBuy_reverts_deadline() public {
        uint256 deadline = block.number - 1; // Already passed

        vm.expectRevert("Deadline passed");
        router.snipeBuy{value: 0.1 ether}(address(token), 1e15, deadline);
    }

    function test_onlyOwner() public {
        address attacker = address(0xBEEF);
        vm.prank(attacker);
        vm.expectRevert("Not owner");
        router.snipeBuy{value: 0.1 ether}(address(token), 1e15, block.number + 10);
    }

    function test_emergencyWithdraw() public {
        // Send ETH to router
        (bool ok, ) = address(router).call{value: 1 ether}("");
        assertTrue(ok);

        uint256 balBefore = owner.balance;
        router.emergencyWithdraw();
        assertEq(owner.balance, balBefore + 1 ether);
    }

    function test_emergencyTokenWithdraw() public {
        // Send tokens to router
        token.mint(address(router), 1000);

        router.emergencyTokenWithdraw(address(token));
        assertEq(token.balanceOf(owner), 1000);
        assertEq(token.balanceOf(address(router)), 0);
    }

    receive() external payable {}
}
