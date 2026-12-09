<?php
enum E { case A; }
class K { function m($a, ...$r) { return new Exception("x"); } }
function f($s, $i, $fl, $b, $n, $arr, $o, $e, $neg) { return (new K)->m($s, "\xff\xfe\x01\t\n\\Ã©", 1.5, 2.0, -0.0, INF, 1e30); }
$x = f("a very long string over fifteen", 42, 3.25, true, null, [1], new stdClass, E::A, -77);
echo $x->getTraceAsString(), "\n";
function g(...$a) { debug_print_backtrace(); }
g(x: 1, y: "two");
ini_set('zend.exception_string_param_max_len', 3);
echo (new K)->m("abcdef")->getTraceAsString(), "\n";
echo $x, "\n";
function fé($a) { return new Exception("x"); }
$l = fé("é");
echo $l->getTraceAsString(), "\n";
