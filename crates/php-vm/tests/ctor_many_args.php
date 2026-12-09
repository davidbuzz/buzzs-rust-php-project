<?php
final class Status {
    public function __construct(
        public int $runs, public int $collected, public int $threshold, public int $roots,
        public ?float $app, public ?float $coll, public ?float $dtor, public ?float $free,
        public ?bool $running, public ?bool $protected, public ?bool $full, public ?int $buffer,
    ) {}
}
class Loose {
    public array $got;
    public function __construct($a, $b, $c, $d, $e, $f, $g, $h = 'H', $i = 'I') {
        $this->got = func_get_args();
        echo func_num_args(), ' ', $h, $i, "\n";
    }
}
class Thrower {
    public function __construct($a, $b, $c, $d, $e, $f, $g, $h) {
        if ($h > 1) { throw new RuntimeException("h=$h"); }
    }
}
function status(array $s): Status {
    return new Status($s['runs'], $s['collected'], $s['threshold'], $s['roots'], $s['app'], $s['coll'],
        $s['dtor'], $s['free'], $s['running'], $s['protected'], $s['full'], $s['buffer']);
}
$s = ['runs' => 1, 'collected' => 2, 'threshold' => 10001, 'roots' => 4, 'app' => 0.5, 'coll' => 0.25,
      'dtor' => null, 'free' => 0.0, 'running' => false, 'protected' => true, 'full' => null, 'buffer' => 16];
for ($i = 0; $i < 4; $i++) {
    $s['runs'] = $i;
    $st = status($s);
    echo $st->runs, ' ', $st->threshold, ' ', var_export($st->dtor, true), ' ', $st->buffer, "\n";
}
// Coercions in non-strict mode, then a value a typed parameter rejects.
$s['app'] = 3;
$s['buffer'] = '32';
var_dump(status($s)->app, status($s)->buffer);
for ($i = 0; $i < 3; $i++) {
    $s['roots'] = $i == 1 ? 'many' : $i;
    try { echo status($s)->roots, "\n"; } catch (TypeError $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
}
for ($i = 0; $i < 3; $i++) {
    $l = new Loose(1, 2, 3, 4, 5, 6, 7);
    $m = new Loose(1, 2, 3, 4, 5, 6, 7, 8);
    $n = new Loose(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11);
    echo count($l->got), count($m->got), count($n->got), ' ', implode(',', $n->got), "\n";
}
for ($h = 0; $h < 4; $h++) {
    try { new Thrower(1, 2, 3, 4, 5, 6, 7, $h); echo "ok $h\n"; } catch (RuntimeException $e) { echo $e->getMessage(), "\n"; }
}
try { new Thrower(1, 2, 3, 4, 5, 6, 7); } catch (ArgumentCountError $e) { echo $e->getMessage(), "\n"; }
