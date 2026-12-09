<?php
// Arguments of an internal function, some of them calls: evaluated in
// order, a variable sent as it was before a later argument's call changed it.
function g($v) { echo "g($v)\n"; return [$v]; }
function bump() { global $x; $x = 'changed'; return ['b']; }
function thrower() { throw new Exception('boom'); }
function &refret() { static $s = ['r']; return $s; }
class O { public $p = ['p']; function m() { echo "m\n"; return ['m']; } static function s() { echo "s\n"; return ['s']; } }

$x = 'orig';
var_dump(array_merge([$x], bump()));
$x = 'orig';
var_dump(array_merge(g($x), bump(), [$x]));
$x = 'orig';
var_dump(implode(',', [$x, ...bump()]));
var_dump(array_merge(g(1), g(2), g(3)));
$o = new O;
var_dump(array_merge($o->p, $o->m(), O::s(), (new ArrayObject([1]))->getArrayCopy()));
var_dump(str_repeat('ab', count(g(4)) + 1));
var_dump(max(1, ...g(5)));
var_dump(array_merge(refret(), refret()));
// Undefined variable before a call: the warning comes first.
var_dump(array_merge((array) $undef1, g('after')));
var_dump(array_merge($undef2 ?? [], g('after2')));
var_dump(max(1, $undef3, count(g('after3'))));
// By-reference parameters keep their notices.
$arr = [3, 1, 2];
var_dump(end($arr), array_push($arr, ...g(9)));
var_dump(@end(g(7)));
// Named arguments after the calls.
var_dump(array_slice(g(8), 0, preserve_keys: true));
var_dump(str_pad(implode('', g('x')), 5, pad_type: STR_PAD_LEFT, pad_string: '-'));
// A throwing argument: the earlier ones ran, nothing after.
try {
    var_dump(array_merge(g('t1'), thrower(), g('t2')));
} catch (Exception $e) {
    echo $e->getMessage(), "\n";
}
// The arguments of an array element and a property, read before the call.
$a = ['k' => ['v']];
function seta() { global $a; $a['k'] = ['w']; return []; }
var_dump(array_merge($a['k'], seta()));
// A TypeError raised by the internal function itself.
try {
    var_dump(strlen(g('z')));
} catch (TypeError $e) {
    echo $e->getMessage(), "\n";
}
function inner() {
    $loc = 'L';
    $f = function () use (&$loc) { $loc = 'M'; return ['c']; };
    var_dump(array_merge([$loc], $f(), [$loc]));
    var_dump(sprintf('%s-%s', $loc, implode('', $f())));
    $loc = 'L';
    var_dump(sprintf('%s-%s-%s', $loc, implode('', $f()), $loc));
}
inner();
// User functions as the outer call.
function u2($a, $b) { echo "u2\n"; return [$a, $b]; }
function ur(&$a, $b) { $a = 'set'; return $b; }
function uneeds3($a, $b, $c) { return $a; }
#[\Deprecated("old")]
function udep($a) { return $a; }
$x = 'orig';
var_dump(u2($x, bump()));
$x = 'orig';
var_dump(u2(g($x), $x));
$v = 'v';
var_dump(ur($v, g('r')), $v);
var_dump(udep(g('d')));
try {
    var_dump(uneeds3(g('a1'), g('a2')));
} catch (ArgumentCountError $e) {
    echo get_class($e), ': ', $e->getMessage() === '' ? '' : 'thrown', "\n";
}
try {
    var_dump(undefined_function(g('never')));
} catch (Error $e) {
    echo $e->getMessage(), "\n";
}
if (true) {
    function later($a, $b) { return $a . $b; }
}
var_dump(later(g('l1'), 'l2'));
class Dt { function __construct(public $n) {} function __destruct() { echo "dtor {$this->n}\n"; } }
function mkd($n) { return new Dt($n); }
try {
    var_dump(u2(mkd(1), thrower()));
} catch (Exception $e) {
    echo "caught\n";
}
try {
    var_dump(max(mkd(2), mkd(3), thrower(), mkd(4)));
} catch (Exception $e) {
    echo "caught\n";
}
var_dump(u2(later(g('n1'), g('n2')), u2(g('n3'), 'n4')));
// Closures and array literals among the arguments.
$x = 'orig';
var_dump(u2(bump(), (fn() => $x)()));
$x = 'orig';
$c = u2($x, fn() => $x);
$x = 'later';
var_dump($c[1]());
var_dump(array_all(g([1, 2]), function ($v) use ($undef4) { return $v > 0; }));
var_dump(implode(',', [g('i1')[0], 'i2']), in_array('b', ['a', 'b']));
$x = 'orig';
var_dump(array_merge([$x], [bump(), $x]));
var_dump(u2(['k' => g('arr')], static fn($a) => $a)[1]('ok'));
