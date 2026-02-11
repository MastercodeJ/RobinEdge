// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

import "forge-std/Script.sol";
import "../src/RobinPumpRouter.sol";

contract DeployScript is Script {
    function run() external {
        uint256 deployerKey = vm.envUint("PRIVATE_KEY");
        address factory = vm.envAddress("ROBINPUMP_FACTORY");

        vm.startBroadcast(deployerKey);
        RobinPumpRouter router = new RobinPumpRouter(factory);
        vm.stopBroadcast();

        console.log("RobinPumpRouter deployed at:", address(router));
        console.log("Owner:", router.owner());
        console.log("Factory:", router.robinPumpFactory());
    }
}
