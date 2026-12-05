<?php
// `$x = $str[$i]` loops: the trace's handler row for a string's offset
// (a byte copied into the variable), the variable switching between a
// string and an array mid-loop, offsets out of range (the row declines,
// the interpreter warns), and an old object or array the store releases.
function f($n, $s) {
    $x = [1]; $acc = "";
    for ($i = 0; $i < $n; ++$i) {
        $x = $s[$i % 5];
        $acc .= $x;
        if ($i == 2000) { $s = [10, 20, "a", 2.5, null]; }
        if ($i == 3000) { $s = "wxyzv"; }
        if ($i == 3990) { $s = "ab"; }
    }
    var_dump($x, $i, strlen($acc), md5($acc));
}
f(2500, "hello");
f(4000, "hello");
class D { function __destruct() { echo "dtor\n"; } }
function g($n) { $s = "abc"; $x = new D; for ($i = 0; $i < $n; ++$i) { $x = $s[1]; } var_dump($x); }
g(3000);
function h($n) { $s = "abc"; $x = [new D]; $c = 0; for ($i = 0; $i < $n; ++$i) { $x = $s[$i % 3 - 3]; $c += strlen($x); } var_dump($x, $c); }
h(3000);
function k($n) { $s = "abcdef"; $x = 0; for ($i = 0; $i < $n; ++$i) { $x = $s[-1]; $y = $s[$i % 6]; } var_dump($x, $y); }
k(3000);
