<?php
$words = ['Select', 'from', "caf\xc3\xa9", '', 'ÄBC', 'x_Y-z', 12, 3.5, true, null];
foreach (['strtoupper', 'strtolower', 'trim', 'ltrim', 'rtrim', 'strlen', 'ord'] as $f) {
    echo $f, ":\n";
    var_dump(array_map($f, ['  Ab  ', "\tq\n", 'Zz', '']));
}
var_dump(array_map('strtoupper', $words));
var_dump(array_map('abs', [-3, 4, -2.5, PHP_INT_MIN, '-7']));
var_dump(array_map('chr', [65, 256, 321, 0]));
var_dump(array_map('dechex', [255, -1, 0]));
var_dump(array_map('sqrt', [4, 2.25, -1]));
var_dump(array_filter(['a', '', ' ', '0', 'b'], 'trim'));
$up = 'strtoupper';
echo implode(',', array_map($up, explode('.', 'db.schema.Table'))), "\n";
var_dump(call_user_func('strtolower', 'MiXeD'));
var_dump(call_user_func_array('trim', ['  pad  ']));
try {
    var_dump(array_map('strtoupper', [[1]]));
} catch (TypeError $e) {
    echo $e->getMessage(), "\n";
}
