// SPDX-License-Identifier: MIT
pragma solidity ^0.8.13;

contract Arrays {
    mapping(address => uint[][2]) public rows;
    uint[3][] public matrix;

    function write(uint[][2] calldata data) external {
        rows[msg.sender][0] = data[0];
    }
}
