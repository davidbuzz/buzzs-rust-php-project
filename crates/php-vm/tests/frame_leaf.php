<?php
class Box {
    public $p = 1;
    public int $n = 0;
    public ?array $arr = ['k' => 2];
    public function __construct(public readonly int $ro = 5) {}
    public function get($a) { return $this->p + $a; }
    public function set($v) { $this->p = $v; return $v; }
    public function bump() { $this->n++; return $this->n; }
    public function addTo($v) { $this->n += $v; return $this->n; }
    public function has() { return isset($this->p); }
    public function k() { return $this->arr['k']; }
    public function setN($v) { $this->n = $v; return 1; }
    public function ro($v) { $this->ro = $v; return 1; }
    public function dyn() { return $this->nope; }
}
class Magic extends Box {
    public function __get($name) { return "magic:$name"; }
}
function run() {
    $b = new Box;
    $t = 0;
    for ($i = 0; $i < 6; $i++) {
        $t += $b->get($i) + $b->bump() + $b->addTo(2) + $b->k();
        $b->set($i);
        var_dump($b->has());
    }
    echo $t, ' ', $b->p, ' ', $b->n, "\n";
    $b->set('3');
    echo $b->get(0.5), "\n";
    $b->set(null);
    var_dump($b->has());
    for ($i = 0; $i < 3; $i++) {
        try { $b->setN($i == 1 ? 'x' : $i); echo $b->n, "\n"; } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
        try { $b->ro($i); } catch (Error $e) { echo $e->getMessage(), "\n"; }
    }
    for ($i = 0; $i < 2; $i++) { var_dump($b->dyn()); }
    $m = new Magic;
    for ($i = 0; $i < 3; $i++) { var_dump($m->dyn(), $m->get($i)); }
    $b->arr = null;
    for ($i = 0; $i < 2; $i++) { var_dump($b->k()); }
}
run();
