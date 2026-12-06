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
