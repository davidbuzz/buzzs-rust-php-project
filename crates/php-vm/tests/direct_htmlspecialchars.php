<?php
function esc($s) { return htmlspecialchars($s); }
function esc_f($s, $f) { return htmlspecialchars($s, $f); }
$cases = ['', 'plain text 12', 'User <12> & "co"', "it's", '&amp; &lt;', "<>&\"'", 'tab	and
newline', "caf\xc3\xa9 <b>", "bad \xff byte", "\x00nul<", str_repeat('a<', 40)];
for ($i = 0; $i < 3; $i++) {
    foreach ($cases as $c) {
        echo '[', esc($c), "]\n";
        echo '[', esc_f($c, ENT_QUOTES | ENT_HTML5), "]\n";
        echo '[', esc_f($c, ENT_NOQUOTES), "]\n";
        echo '[', htmlspecialchars($c, ENT_QUOTES | ENT_SUBSTITUTE, null, false), "]\n";
    }
}
@ini_set('default_charset', 'no-such-charset');
echo '[', esc('a<b'), "]\n";
echo '[', esc('a<b'), "]\n";
ini_set('default_charset', 'ISO-8859-1');
echo '[', esc("x\xe9<"), "]\n";
echo '[', esc('x&y'), "]\n";
