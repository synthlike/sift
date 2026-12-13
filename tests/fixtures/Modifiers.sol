// SPDX-License-Identifier: MIT
pragma solidity ^0.8.13;

contract Modifiers {
    uint constant public limit = 5;
    address public immutable owner = msg.sender;
    modifier check(uint amount) { require(amount <= limit, "}"); _; }

    function send(address payable recipient, uint amount)
        public virtual check(uint(amount)) returns (address) {
        return recipient;
    }

    function internalOnly() pure internal returns (uint) { return 1; }
}
