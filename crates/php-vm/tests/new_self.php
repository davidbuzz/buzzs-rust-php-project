<?php
final class Ident {
    private function __construct(private string $v, private bool $q) {
        if ($v === '') { throw new InvalidArgumentException('empty'); }
    }
    public static function quoted(string $v): self { return new self($v, true); }
    public static function plain(string $v): self { return new self($v, false); }
    public function __toString(): string { return $this->q ? "\"{$this->v}\"" : $this->v; }
}
class Prot {
    protected function __construct(public int $n = 7) {}
    public static function make(int $n): static { return new self($n * 2); }
    public static function dflt(): self { return new self(); }
}
class Pub {
    public array $log = [];
    public function __construct(string ...$parts) { $this->log = $parts; }
    public static function of(string $a, string $b): self { return new self($a, $b); }
}
class NoCtor {
    public $x = 1;
    public static function make(): self { $o = new self; $o->x++; return $o; }
    public static function withArgs(): self { return new self(print("args evaluated\n")); }
}
class Base { private function __construct() { echo "Base ctor\n"; } public static function b() { return new self(); } }
class Child extends Base { public static function c() { return new self(); } }
abstract class Abs { public static function make() { return new self(); } }
trait Factory { public static function create(int $v): self { return new self($v); } }
class UsesTrait { use Factory; private function __construct(public int $v) {} }

$out = [];
for ($i = 0; $i < 30; $i++) {
    $out[] = (string) Ident::quoted("c$i") . ' ' . Ident::plain("p$i");
}
echo implode(',', array_slice($out, 0, 3)), ' ', count($out), "\n";
try { Ident::quoted(''); } catch (InvalidArgumentException $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
for ($i = 0; $i < 3; $i++) {
    var_dump(Prot::make($i)->n, Prot::dflt()->n, Pub::of("a$i", 'b')->log, NoCtor::make()->x);
}
var_dump(NoCtor::withArgs());
var_dump(Base::b() instanceof Base);
for ($i = 0; $i < 2; $i++) {
    try { Child::c(); } catch (Error $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
    try { Abs::make(); } catch (Error $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
}
var_dump(UsesTrait::create(5)->v, UsesTrait::create(6)->v);
$f = function () { return new self(3); };
foreach ([Prot::class, Pub::class] as $scope) {
    try { var_dump(Closure::bind($f, null, $scope)()); } catch (Error $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
}
try { $f(); } catch (Error $e) { echo get_class($e), ': ', $e->getMessage(), "\n"; }
