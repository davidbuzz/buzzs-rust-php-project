<?php
// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
// Runs `artisan route:list` N times in one process (read-only command).
$n = (int) ($argv[1] ?? 1);
chdir('/home/agora/laravel-test/app');
require '/home/agora/laravel-test/app/vendor/autoload.php';
for ($i = 0; $i < $n; $i++) {
    $app = require '/home/agora/laravel-test/app/bootstrap/app.php';
    $kernel = $app->make(Illuminate\Contracts\Console\Kernel::class);
    $out = new Symfony\Component\Console\Output\BufferedOutput();
    $status = $kernel->call('route:list', [], $out);
    $text = $out->fetch();
}
echo $status, " ", strlen($text), " ", md5($text), "\n";
