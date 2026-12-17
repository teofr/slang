// SPDX-License-Identifier: MIT
pragma solidity *;

contract C {
    function run(function(uint256) internal[2] memory fns) internal {}

    function a(uint256) internal {}
    function b(uint256) internal {}

    function f(bool c) public {
        function(uint256) internal[2] memory arr;
        run(c ? [a, b] : arr);
        run(c ? arr : [a, b]);
    }
}
