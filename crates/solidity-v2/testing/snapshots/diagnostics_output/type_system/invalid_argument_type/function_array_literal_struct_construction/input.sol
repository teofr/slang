// SPDX-License-Identifier: MIT
pragma solidity *;

contract C {
    struct S {
        function(uint256) internal[2] fns;
    }

    function a(uint256) internal {}
    function b(uint256) internal {}
    function use(S memory s) internal {}

    function f() public {
        use(S({fns: [a, b]}));
    }
}
