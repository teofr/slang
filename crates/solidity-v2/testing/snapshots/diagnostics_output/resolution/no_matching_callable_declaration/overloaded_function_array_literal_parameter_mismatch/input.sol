// SPDX-License-Identifier: MIT
pragma solidity *;

contract C {
    function run(function(uint256) internal[2] memory fns) internal {}
    function run(function(uint256) internal[3] memory fns) internal {}

    function a(uint128) internal {}
    function b(uint128) internal {}

    function f() public {
        run([a, b]);
    }
}
