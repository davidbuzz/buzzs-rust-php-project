<?php
interface Meta { public function level(): string; }
final class M implements Meta {
    public function __construct(private string $l) {}
    public function level(): string { return $this->l; }
}
final class Coll {
    private array $items;
    public static function from(Meta ...$m): self { return new self(...$m); }
    private function __construct(Meta ...$items) { $this->items = $items; }
    public function only(string $l): self {
        return new self(...array_filter($this->items, static fn (Meta $m): bool => $m->level() === $l));
    }
    public function count(): int { return count($this->items); }
}
final class Unknown {
    public static function make(): self { return new Unknown; }
    public static function withArg(int $n): self { return new Unknown($n); }
    private function __construct(public int $n = 0) { echo "ctor $n\n"; }
}
class Base {
    protected function __construct(public string $who) {}
    public static function own(): static { return new Base('base'); }
}
class Child extends Base {
    public static function viaParent() { return new Base('child'); }
    public static function viaSelf() { return new self('self'); }
}
class Priv { private function __construct() {} }
class Other { public static function make() { return new Priv(); } }

for ($i = 0; $i < 3; $i++) {
    $c = Coll::from(new M('class'), new M('method'), new M('class'));
    echo $c->count(), $c->only('class')->count(), $c->only('method')->count(), $c->only('x')->count(), "\n";
    try { Coll::from(new M('a'), 'nope'); } catch (TypeError $e) { echo $e->getMessage(), "\n"; }
    echo Unknown::make()->n, ' ', Unknown::withArg($i)->n, "\n";
    echo Base::own()->who, ' ', Child::viaSelf()->who, ' ', Child::viaParent()->who, "\n";
    try { Other::make(); } catch (Error $e) { echo $e->getMessage(), "\n"; }
}
