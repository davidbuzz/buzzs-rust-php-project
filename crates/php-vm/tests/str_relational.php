<?php
function cls(string $s): string {
    $out = '';
    $n = strlen($s);
    for ($i = 0; $i < $n; $i++) {
        $c = $s[$i];
        if ($c >= 'a' && $c <= 'z') {
            $out .= 'l';
        } elseif ($c >= '0' && $c <= '9') {
            $out .= 'd';
        } elseif ('A' <= $c && 'Z' >= $c) {
            $out .= 'u';
        } else {
            $out .= '.';
        }
    }
    return $out;
}
echo cls("SELECT a_1, B FROM t9 WHERE x <= 'z'"), "\n";
$pairs = [
    ['abc', 'abd'], ['abd', 'abc'], ['abc', 'abc'], ['abc', 'ab'], ['', 'a'], ['', ''],
    ['10', '9'], ['9', '10'], ['10', '10.0'], [' 10', '9'], ['10 ', '9'], ['1e1', '9'],
    ['0x1A', '9'], ['abc', '10'], ['-1', '0'], ['1.5', '1.25'], ['9223372036854775807', '9223372036854775808'],
    ['9223372036854775808', '9223372036854775809'], ['INF', 'NAN'], ['1e1000', '1e1001'], ["\xff", 'a'], ['a', "a\0"],
];
foreach ($pairs as $k => [$x, $y]) {
    $lt = $x < $y; $le = $x <= $y; $gt = $x > $y; $ge = $x >= $y;
    $t = strtoupper($x) . '';
    $u = strtoupper($y) . '';
    $tl = $t < $u;
    echo $k, ": ";
    var_dump([$lt, $le, $gt, $ge, $tl, $x <=> $y]);
    if ($x < $y) { echo "lt\n"; }
    if ($x >= $y) { echo "ge\n"; }
}
