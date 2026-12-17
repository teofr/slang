// SPDX-License-Identifier: MIT
pragma solidity *;

contract C {
    function run(uint256 x, function(uint256) internal[3] memory fns) internal {}
    function run(uint256 x, function(uint256) internal[2] memory fns) internal {}
    function run(uint256 x, function(uint256) internal[] memory fns) internal {}

    function a(uint256) internal {}
    function b(uint256) internal {}
    function c(uint256) internal {}

    function f() public {
        run(1, [a, b, c]);
    }
}
