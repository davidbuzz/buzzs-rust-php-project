<?php
// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
class A { public $v = 1;
  function leaf( $x) { return $x; }
  function m( $x) { return $this->leaf($x); } }
function run($o, $n, $s) { for ($i = 0; $i < $n; $i++) { $o->m(function () { return 1; }); } }
$o = new A; $s = "abc";
run($o, (int)$argv[1], $s);
