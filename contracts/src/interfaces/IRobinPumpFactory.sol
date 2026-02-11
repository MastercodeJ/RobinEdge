// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

/// @title IRobinPumpFactory
/// @notice Reverse-engineered interface for the RobinPump.fun factory contract.
/// @dev Update event signatures and function selectors after inspecting the actual
///      deployed contract on Basescan/Etherscan.
interface IRobinPumpFactory {
    // ──────────────────────────────────────────────
    // Events
    // ──────────────────────────────────────────────

    event TokenCreated(
        address indexed token,
        address indexed creator,
        string name,
        string symbol,
        string uri,
        uint256 timestamp
    );

    event TokenTraded(
        address indexed token,
        address indexed trader,
        bool isBuy,
        uint256 ethAmount,
        uint256 tokenAmount,
        uint256 newPrice,
        uint256 timestamp
    );

    event TokenGraduated(
        address indexed token,
        address indexed pair,
        uint256 ethLiquidity,
        uint256 tokenLiquidity,
        uint256 timestamp
    );

    // ──────────────────────────────────────────────
    // Mutative
    // ──────────────────────────────────────────────

    function createToken(
        string memory name,
        string memory symbol,
        string memory uri
    ) external payable returns (address);

    function buyTokens(address token) external payable;

    function sellTokens(address token, uint256 amount) external;

    // ──────────────────────────────────────────────
    // View
    // ──────────────────────────────────────────────

    function getBondingCurveInfo(address token)
        external
        view
        returns (
            uint256 currentPrice,
            uint256 totalSupply,
            uint256 reserveETH,
            uint256 marketCap,
            bool graduated
        );

    function getGraduationThreshold() external view returns (uint256);
}
