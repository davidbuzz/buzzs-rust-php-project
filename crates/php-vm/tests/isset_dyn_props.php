<?php
class A {
    public $pub = 1; protected $pro = 2; private $pri = 3; public $nul = null; public $zero = 0;
    public function inner() {
        foreach (['pub', 'pro', 'pri', 'nul', 'zero', 'nope'] as $n) {
            var_dump(isset($this->$n), empty($this->$n));
        }
    }
}
class M {
    private $hidden = 'h';
    public function __isset($n) { echo "__isset($n)\n"; return $n === 'magic' || $n === 'hidden'; }
    public function __get($n) { echo "__get($n)\n"; return $n === 'hidden' ? '' : 'v'; }
}
function outside() {
    $a = new A;
    foreach (['pub', 'pro', 'pri', 'nul', 'zero', 'nope'] as $n) {
        var_dump(isset($a->$n), empty($a->$n));
    }
    $a->inner();
    $m = new M;
    foreach (['magic', 'hidden', 'other'] as $n) {
        var_dump(isset($m->$n));
        var_dump(empty($m->$n));
    }
    $s = new stdClass; $s->dyn = 'x'; $s->{'12'} = 'n';
    $n = 'dyn'; var_dump(isset($s->$n));
    $n = '12'; var_dump(isset($s->$n));
    $n = 'gone'; var_dump(isset($s->$n));
    $r = &$s; $n = 'dyn'; var_dump(isset($r->$n));
    $p = 'd'; var_dump(isset($s->{$p . 'yn'}), empty($s->{$p . 'yn'}));
    var_dump(isset($s->$undefined));
    $i = 5; var_dump(isset($s->$i));
}
outside();
