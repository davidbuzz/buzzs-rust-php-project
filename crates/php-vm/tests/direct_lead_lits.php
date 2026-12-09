<?php
class P { public $v = 3; function __toString(): string { return "P"; } }
function run($rows) {
    foreach ($rows as $row) {
        echo implode(', ', $row['tags']), "|";
        echo implode('-', $row['mixed']), "|";
        echo str_pad('x', 2, $row['pad']), "|";
        echo str_repeat('ab', $row['n']), "|";
        try {
            echo implode(', ', $row['bad']), "|";
        } catch (TypeError $e) {
            echo get_class($e), ': ', $e->getMessage(), "|";
        }
        echo "\n";
    }
}
$rows = [];
for ($i = 0; $i < 4; $i++) {
    $rows[] = ['tags' => ['a', 'b' . $i], 'mixed' => [1, null, 2.5, true, new P()],
        'pad' => $i % 2 ? '*' : '#', 'n' => $i, 'bad' => $i % 2 ? 'str' : [$i, [$i]]];
}
for ($k = 0; $k < 3; $k++) {
    run($rows);
}
