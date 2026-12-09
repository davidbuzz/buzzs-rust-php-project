<?php
class P {
    public $html = 'abc<p>';
    public $n = null;
    public function scan() {
        $out = '';
        for ($i = 0; $i < 6; $i++) { $c = $this->html[$i]; $out .= $c; }
        echo $out, "\n";
        $j = -1; var_dump($this->html[$j]);
        $j = -6; var_dump($this->html[$j]);
        $j = 6; var_dump($this->html[$j] ?? 'none');
        $k = '2'; var_dump($this->html[$k]);
        $k = 1; $v = $this->html[$k]; var_dump($v);
        $j = 7; var_dump(@$this->html[$j]);
        $j = -7; var_dump(@$this->html[$j]);
        $o = new P; $o->html = "\0x"; $j = 0; var_dump($o->html[$j]);
    }
}
(new P)->scan();
