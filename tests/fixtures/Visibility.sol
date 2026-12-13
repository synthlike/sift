// SPDX-License-Identifier: MIT
pragma solidity ^0.8.13;

contract Visibility {
    uint public count;
    uint private hidden;
    uint implicitInternal;
    mapping(address => uint) public balances;

    function transfer(address to, uint amount) external {
        balances[to] += amount;
        increment();
    }

    function increment() internal { count++; }
    function reset() public { count = 0; }
}
