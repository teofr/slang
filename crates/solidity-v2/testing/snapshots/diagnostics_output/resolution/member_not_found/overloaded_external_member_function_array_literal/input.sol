// SPDX-License-Identifier: MIT
pragma solidity *;

contract C {
    function a(uint256) external {}

    function ext(function(uint256) external[2] memory fns) external {}
    function ext(function(uint256) external[3] memory fns) external {}

    function f() public {
        this.ext([this.a, this.a]);
    }
}
