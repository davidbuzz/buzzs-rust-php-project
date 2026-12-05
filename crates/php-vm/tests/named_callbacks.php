<?php
function f($x) { return $x * 2; }
function g($x, $k = 'd') { static $n = 0; $n++; return "$k:$x:$n:" . count(func_get_args()); }
function r(&$x) { $x .= '!'; }
function bt($x) { return count(debug_backtrace()) . ':' . (debug_backtrace()[1]['function'] ?? '-'); }
function th($x) { if ($x == 2) throw new RuntimeException("t$x"); return $x; }
function gen($x) { yield $x; }
function typed(int $x): int { return $x; }
class P { function m($x) { return static::class . $x; } static function s($x) { return static::class . $x; } private function priv($x) { return $x; }
  function viaThis($a) { return array_map([$this, 'priv'], $a); } }
class Q extends P {}
$a = [1, 2, 3];
foreach (['f', 'g', 'F', '\f', 'bt', 'gen', 'typed', 'strtoupper', 'abs', 'STRREV', 'nope', ''] as $cb) {
    try { var_dump(array_map($cb, $a)); } catch (Throwable $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
    try { var_dump(array_filter($a, $cb)); } catch (Throwable $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
}
$b = ['x', 'y']; array_walk($b, 'r'); var_dump($b);
try { var_dump(array_map('r', $b)); } catch (Throwable $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
try { var_dump(array_map('th', $a)); } catch (Throwable $e) { echo get_class($e), ': ', $e->getMessage(), ' ', $e->getLine(), "\n"; }
$q = new Q;
var_dump(array_map([$q, 'm'], $a), array_map('Q::s', $a), array_map([new Q, 'viaThis'], [[1]]));
try { var_dump(array_map([$q, 'priv'], $a)); } catch (Throwable $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
var_dump(array_map('typed', ['5', 6]));
try { var_dump(array_map('typed', ['x'])); } catch (Throwable $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
usort($a, 'strcmp'); var_dump($a, call_user_func('f', 4), call_user_func_array('g', [5, 'k']), array_reduce($a, 'max', 0));
function e($x) { echo "e$x "; } array_map('e', $a); echo "\n";
$GLOBALS['cnt'] = 0; function inc($x) { $GLOBALS['cnt']++; return $x; } array_map('inc', range(1, 50)); var_dump($cnt);
class R extends P { protected function pro($x) { return "pro$x"; } function __call($n, $a) { return "call:$n:" . $a[0]; }
  public static function st($x) { return "st" . static::class . $x; } function __invoke($x) { return "inv$x"; }
  function inside($a) { return [array_map([$this, 'pro'], $a), array_map([$this, 'priv'], $a)]; } }
$r = new R;
foreach (['M', 'm', 'pro', 'priv', 'missing', 'parent::m', 'P::m', 'st', 'ST', '__invoke', ''] as $m) {
    try { var_dump(array_map([$r, $m], [1, 2])); } catch (Throwable $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
}
try { var_dump($r->inside([7])); } catch (Throwable $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
var_dump(array_map($r, [3]), array_filter([1, 0, 2], [$r, 'm']), array_map(['R', 'st'], [4]));
$cl = function ($x) { return $x; };
try { var_dump(array_map([$cl, '__invoke'], [5]), array_map([$cl, 'call'], [5])); } catch (Throwable $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
