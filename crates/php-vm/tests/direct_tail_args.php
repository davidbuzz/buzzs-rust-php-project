<?php
// Direct builtin calls whose literal or variable arguments around one
// computed argument are taken at its Send (implode(", ", $a),
// number_format($x, 2)), and calls that decline (TypeError, ValueError):
// the generic path then sends every argument once. Expected output from
// /usr/bin/php8.5.
function f($rows) {
    $sep = '|'; $n = 2; $out = [];
    foreach ($rows as $r) {
        $out[] = implode(', ', $r['tags']);
        $out[] = number_format($r['price'], 2);
        $out[] = number_format($r['price'], $n, ',', '.');
        $out[] = str_pad($r['name'], 12, '-', STR_PAD_LEFT);
        $out[] = implode($sep, $r['tags']);
        $out[] = substr($r['name'], 1, $n);
        $out[] = str_repeat($r['name'], $n);
        try { $out[] = str_repeat($r['name'], $r['bad']); } catch (\Throwable $e) { $out[] = get_class($e) . ': ' . $e->getMessage(); }
        try { $out[] = implode(', ', $r['name']); } catch (\Throwable $e) { $out[] = get_class($e) . ': ' . $e->getMessage(); }
        try { $out[] = number_format($r['str'], 1); } catch (\Throwable $e) { $out[] = $e->getMessage(); }
    }
    return $out;
}
$rows = [];
for ($i = 0; $i < 50; $i++) {
    $rows[] = ['tags' => ['a', "b$i"], 'price' => $i * 1.5, 'name' => "n$i", 'bad' => $i % 7 == 3 ? -1 : 1, 'str' => $i % 9 == 4 ? "x$i" : "$i.25"];
}
$o = f($rows);
echo count($o), "\n", md5(implode("\n", $o)), "\n";
echo implode("\n", array_slice($o, 30, 40)), "\n";
