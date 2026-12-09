<?php
$ga = 1; $gb = [1, 2]; $go = new stdClass; $go->p = 'x';
function g() { global $ga; return $ga; }
function garr() { global $gb; return $gb; }
function gobj() { global $go; return $go; }
function gint(): int { global $ga; return $ga; }
function gstr(): string { global $ga; return $ga; }
function gunused() { global $gb; return $gb; }
function st() { static $n = 0; $n++; return $n; }
function rp(&$x) { $x .= '!'; return $x; }
function gnull(): ?array { global $missing; return $missing; }
for ($i = 0; $i < 3; $i++) {
    var_dump(g(), st());
    $a = garr(); $a[] = 3; var_dump(count($gb), $a);
    $o = gobj(); $o->p .= 'y';
    var_dump(gint(), gstr());
    gunused();
    $s = 'a'; var_dump(rp($s), $s);
    var_dump(gnull());
}
var_dump($go);
try { function gbad(): int { global $gb; return $gb; } gbad(); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
