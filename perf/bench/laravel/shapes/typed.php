<?php
// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
class A { public $v = 1;
  function leaf(string $x) { return $x; }
  function m(string $x): string { return $this->leaf($x); } }
function run($o, $n, $s) { for ($i = 0; $i < $n; $i++) { $o->m($s); } }
$o = new A; $s = "abc";
run($o, (int)$argv[1], $s);
