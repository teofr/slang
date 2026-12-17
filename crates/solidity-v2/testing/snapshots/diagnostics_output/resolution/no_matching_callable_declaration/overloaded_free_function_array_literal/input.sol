// SPDX-License-Identifier: MIT
pragma solidity *;

function a(uint256) {}
function b(uint256) {}

contract C {
    function run(function(uint256) internal[2] memory fns) internal {}
    function run(function(uint256) internal[3] memory fns) internal {}

    function f() public {
        run([a, b]);
    }
}
