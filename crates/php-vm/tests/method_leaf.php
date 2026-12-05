<?php
class A {
    public function add($a, $b) { return $a + $b; }
    public function div($a, $b) { return $a % $b; }
    public function undef($a) { if ($a > 7) { return $missing; } return $a; }
    private function twice($a) { return $a * 2; }
    protected function inc($a) { return $a + 1; }
    public function viaThis($n) {
        $t = 0;
        for ($i = 0; $i < $n; $i++) { $t += $this->twice($i) + $this->inc($i) + $this->add($i, 1); }
        return $t;
    }
}
class B extends A {
    public function add($a, $b) { return $a - $b; }
}
class C extends A {}
function run() {
    $objs = [new A, new A, new B, new C, new A];
    $t = 0;
    foreach ($objs as $o) {
        for ($i = 0; $i < 4; $i++) { $t += $o->add($i, 10); }
    }
    echo $t, "\n";
    $a = new A;
    $c = new C;
    echo $a->viaThis(5), ' ', $c->viaThis(5), ' ', (new B)->viaThis(5), "\n";
    for ($i = 0; $i < 10; $i++) { $t += $a->undef($i) ?? 50; }
    echo $t, "\n";
    for ($i = 2; $i >= 0; $i--) {
        try {
            echo $c->div(9, $i), "\n";
        } catch (DivisionByZeroError $e) {
            echo get_class($e), ': ', $e->getMessage(), "\n", $e->getTraceAsString(), "\n";
        }
    }
    $s = 'q';
    for ($i = 0; $i < 3; $i++) { $s = $a->add($s === 'q' ? 1 : $s, 2.5); }
    var_dump($s);
    $o = $a;
    for ($i = 0; $i < 4; $i++) {
        $o = $i % 2 ? new B : $a;
        echo $o->add(5, 3), get_class($o), ' ';
    }
    echo "\n";
}
run();
