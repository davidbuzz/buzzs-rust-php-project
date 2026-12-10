<?php
function f() {
    $k = 'x'; $a = ['x' => 'old', 'y' => 1];
    $a[$k] = $a;                 // array into itself (separation)
    $b = [1, 2]; $k2 = 'b';
    $a[$k2] = $b; $b[] = 3;      // copy-on-write isolation
    $o = new stdClass; $o->n = 1; $k3 = 'o';
    $a[$k3] = $o; $o->n = 2;     // object handle shared
    $k4 = 'arr'; $a[$k4] = [$k, 'z'];   // temporary array
    $k5 = '7'; $a[$k5] = $o;     // numeric string key
    $a[$k] = 'str';              // non-plain old element (array) replaced
    var_dump($a, $b);
    $r = [1]; $ref = &$r; $k6 = 'r'; $a[$k6] = $ref; $ref[] = 9; var_dump($a['r']);
}
f();
