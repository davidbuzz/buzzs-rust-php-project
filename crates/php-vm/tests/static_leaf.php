<?php
class P {
    public static function add($a, $b) { return $a + $b; }
    public static function div($a, $b) { return $a % $b; }
    public static function undef($a) { if ($a > 5) { return $missing; } return $a * 2; }
    public static function pick($a, $b) { if ($a < $b) { return $b; } return $a; }
}
class Ch extends P {}
function run() {
    $t = 0;
    for ($i = 0; $i < 10; $i++) {
        $t += P::add($i, 2) + Ch::add($i, 1) + P::pick($i, 4) + Ch::pick(3, $i);
        $t += P::undef($i) ?? 100;
    }
    echo $t, "\n";
    for ($i = 2; $i >= 0; $i--) {
        try {
            echo Ch::div(7, $i), "\n";
        } catch (DivisionByZeroError $e) {
            echo get_class($e), ': ', $e->getMessage(), "\n", $e->getTraceAsString(), "\n";
        }
    }
    $s = 'x';
    for ($i = 0; $i < 3; $i++) { $s = P::pick($s, 'w'); }
    var_dump($s, P::add(1.5, 2), Ch::add('3', 4));
}
run();
