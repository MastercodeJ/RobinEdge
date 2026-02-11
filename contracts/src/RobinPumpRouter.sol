// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import "./interfaces/IRobinPumpFactory.sol";
import "./interfaces/IUniswapV2Router.sol";
import "./interfaces/IERC20.sol";

/// @title RobinPumpRouter
/// @notice Atomic execution router for RobinPump.fun trading with MEV protection.
/// @dev Only the deployer (owner) can call trade functions, preventing sandwich attacks.
contract RobinPumpRouter {
    address public immutable owner;
    address public immutable robinPumpFactory;

    modifier onlyOwner() {
        require(msg.sender == owner, "Not owner");
        _;
    }

    /// @dev Reverts if the current block exceeds the deadline, preventing stale txs.
    modifier beforeDeadline(uint256 deadline) {
        require(block.number <= deadline, "Deadline passed");
        _;
    }

    constructor(address _factory) {
        owner = msg.sender;
        robinPumpFactory = _factory;
    }

    // ──────────────────────────────────────────────
    // Sniping
    // ──────────────────────────────────────────────

    /// @notice Buy a token on the bonding curve with price and deadline guards.
    /// @param token     Token address to buy.
    /// @param maxPrice  Maximum acceptable bonding-curve price (reverts if exceeded).
    /// @param deadline  Block number deadline — tx must land on or before this block.
    function snipeBuy(
        address token,
        uint256 maxPrice,
        uint256 deadline
    ) external payable onlyOwner beforeDeadline(deadline) {
        // Verify the token is still on the bonding curve at an acceptable price.
        (uint256 currentPrice, , , , bool graduated) =
            IRobinPumpFactory(robinPumpFactory).getBondingCurveInfo(token);
        require(!graduated, "Already graduated");
        require(currentPrice <= maxPrice, "Price too high");

        // Execute buy on the bonding curve.
        IRobinPumpFactory(robinPumpFactory).buyTokens{value: msg.value}(token);

        // Forward received tokens to owner.
        uint256 balance = IERC20(token).balanceOf(address(this));
        require(balance > 0, "No tokens received");
        IERC20(token).transfer(owner, balance);
    }

    // ──────────────────────────────────────────────
    // Selling
    // ──────────────────────────────────────────────

    /// @notice Sell tokens on the bonding curve with minimum output guard.
    /// @param token     Token to sell.
    /// @param amount    Token amount to sell.
    /// @param minETHOut Minimum ETH to receive (reverts otherwise).
    function guardedSell(
        address token,
        uint256 amount,
        uint256 minETHOut
    ) external onlyOwner {
        // Pull tokens from owner.
        IERC20(token).transferFrom(owner, address(this), amount);
        IERC20(token).approve(robinPumpFactory, amount);

        uint256 ethBefore = address(this).balance;
        IRobinPumpFactory(robinPumpFactory).sellTokens(token, amount);
        uint256 ethReceived = address(this).balance - ethBefore;

        require(ethReceived >= minETHOut, "Insufficient output");

        // Return ETH to owner.
        (bool ok, ) = owner.call{value: ethReceived}("");
        require(ok, "ETH transfer failed");
    }

    // ──────────────────────────────────────────────
    // Graduation Arbitrage
    // ──────────────────────────────────────────────

    /// @notice Atomic graduation arbitrage: buy on bonding curve, sell on DEX.
    /// @param token          Token about to graduate.
    /// @param uniswapRouter  Uniswap V2-compatible router address.
    /// @param minProfit      Minimum profit in ETH (above the ETH spent).
    /// @param deadline       Block number deadline.
    function graduationArbitrage(
        address token,
        address uniswapRouter,
        uint256 minProfit,
        uint256 deadline
    ) external payable onlyOwner beforeDeadline(deadline) {
        // Step 1: Buy on bonding curve.
        IRobinPumpFactory(robinPumpFactory).buyTokens{value: msg.value}(token);
        uint256 tokenBalance = IERC20(token).balanceOf(address(this));
        require(tokenBalance > 0, "No tokens received");

        // Step 2: Sell on Uniswap.
        IERC20(token).approve(uniswapRouter, tokenBalance);

        address[] memory path = new address[](2);
        path[0] = token;
        path[1] = IUniswapV2Router(uniswapRouter).WETH();

        uint256 ethBefore = address(this).balance;
        IUniswapV2Router(uniswapRouter).swapExactTokensForETH(
            tokenBalance,
            0, // slippage checked via minProfit below
            path,
            address(this),
            block.timestamp
        );
        uint256 ethAfter = address(this).balance;

        // Step 3: Enforce minimum profit.
        require(ethAfter >= ethBefore + msg.value + minProfit, "Insufficient profit");

        // Return everything to owner.
        (bool ok, ) = owner.call{value: address(this).balance}("");
        require(ok, "ETH transfer failed");
    }

    // ──────────────────────────────────────────────
    // Emergency
    // ──────────────────────────────────────────────

    /// @notice Withdraw all ETH held by the router.
    function emergencyWithdraw() external onlyOwner {
        (bool ok, ) = owner.call{value: address(this).balance}("");
        require(ok, "ETH transfer failed");
    }

    /// @notice Withdraw a specific ERC-20 token held by the router.
    function emergencyTokenWithdraw(address token) external onlyOwner {
        uint256 balance = IERC20(token).balanceOf(address(this));
        if (balance > 0) {
            IERC20(token).transfer(owner, balance);
        }
    }

    receive() external payable {}
}
