// buzzs-rust-php-project - Copyright (c) 2025-2026 David Buzz <davidbuzz@gmail.com>
// SPDX-License-Identifier: BSD-3-Clause
//! The flags of an attribute class (`#[Attribute(...)]`) are read off the
//! declaration when it is made of `Attribute::TARGET_*`, `IS_REPEATABLE`
//! and integers joined by `|`, and evaluated otherwise (a constant, `self::`,
//! another operator, another class's constant of the same name): the target
//! and repetition checks of `ReflectionAttribute::newInstance()` and its
//! errors are the same either way, also on a second call. Expected output
//! from `/usr/bin/php8.5 -n`.

use std::path::PathBuf;
use std::process::Command;

#[test]
fn attribute_flags_read_or_evaluated() {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("attribute_flags_plain.php");
    std::fs::write(&path, SCRIPT).expect("write script");
    let out = Command::new(env!("CARGO_BIN_EXE_php"))
        .arg("-n")
        .arg(&path)
        .output()
        .expect("spawn php");
    let _ = std::fs::remove_file(&path);
    assert_eq!(String::from_utf8_lossy(&out.stdout), EXPECTED);
}

const SCRIPT: &str = r###"<?php
namespace N {
    const MINE = \Attribute::TARGET_METHOD;
    #[\Attribute] class All {}
    #[\Attribute(\Attribute::TARGET_METHOD)] class M {}
    #[\Attribute(\Attribute::TARGET_CLASS | \Attribute::IS_REPEATABLE)] class CR {}
    #[\Attribute(\Attribute::TARGET_CLASS | \Attribute::TARGET_METHOD | \Attribute::TARGET_PROPERTY)] class CMP {}
    #[\Attribute(1)] class One {}
    #[\Attribute(4 | 128)] class Lit {}
    #[\Attribute(MINE)] class ViaConst {}
    #[\Attribute(self::F)] class ViaSelf { const F = \Attribute::TARGET_METHOD | \Attribute::IS_REPEATABLE; }
    #[\Attribute(\Attribute::TARGET_ALL | 512)] class Bad {}
    #[\Attribute("x")] class Str {}
    #[\Attribute(\Attribute::NOPE)] class Undef {}
    #[\Attribute(\Attribute::TARGET_METHOD & 4)] class AndOp {}
    #[\Attribute(Other::TARGET_METHOD)] class OtherC {}
    class Other { const TARGET_METHOD = 1; }
    class Plain {}

    #[All, M, CR, CR, CMP, One, Lit, ViaConst, ViaSelf, Bad, Str, Undef, AndOp, OtherC, Plain]
    class OnClass {}
    class Host {
        #[All, M, M, CR, CMP, One, Lit, ViaConst, ViaSelf, ViaSelf, AndOp, OtherC]
        function f() {}
        #[CMP, M]
        public $p;
    }
    function show(array $attrs) {
        foreach ($attrs as $a) {
            for ($i = 0; $i < 2; $i++) {
                try {
                    echo $a->getName(), ' rep=', var_export($a->isRepeated(), true), ' -> ';
                    echo get_class($a->newInstance()), "\n";
                } catch (\Throwable $e) {
                    echo get_class($e), ': ', $e->getMessage(), "\n";
                }
            }
        }
    }
    show((new \ReflectionClass(OnClass::class))->getAttributes());
    show((new \ReflectionMethod(Host::class, 'f'))->getAttributes());
    show((new \ReflectionProperty(Host::class, 'p'))->getAttributes());
}
"###;

const EXPECTED: &str = r###"N\All rep=false -> N\All
N\All rep=false -> N\All
N\M rep=false -> Error: Attribute "N\M" cannot target class (allowed targets: method)
N\M rep=false -> Error: Attribute "N\M" cannot target class (allowed targets: method)
N\CR rep=true -> N\CR
N\CR rep=true -> N\CR
N\CR rep=true -> N\CR
N\CR rep=true -> N\CR
N\CMP rep=false -> N\CMP
N\CMP rep=false -> N\CMP
N\One rep=false -> N\One
N\One rep=false -> N\One
N\Lit rep=false -> Error: Attribute "N\Lit" cannot target class (allowed targets: method)
N\Lit rep=false -> Error: Attribute "N\Lit" cannot target class (allowed targets: method)
N\ViaConst rep=false -> Error: Attribute "N\ViaConst" cannot target class (allowed targets: method)
N\ViaConst rep=false -> Error: Attribute "N\ViaConst" cannot target class (allowed targets: method)
N\ViaSelf rep=false -> Error: Attribute "N\ViaSelf" cannot target class (allowed targets: method)
N\ViaSelf rep=false -> Error: Attribute "N\ViaSelf" cannot target class (allowed targets: method)
N\Bad rep=false -> Error: Invalid attribute flags specified
N\Bad rep=false -> Error: Invalid attribute flags specified
N\Str rep=false -> Error: Attribute::__construct(): Argument #1 ($flags) must be of type int, string given
N\Str rep=false -> Error: Attribute::__construct(): Argument #1 ($flags) must be of type int, string given
N\Undef rep=false -> Error: Undefined constant Attribute::NOPE
N\Undef rep=false -> Error: Undefined constant Attribute::NOPE
N\AndOp rep=false -> Error: Attribute "N\AndOp" cannot target class (allowed targets: method)
N\AndOp rep=false -> Error: Attribute "N\AndOp" cannot target class (allowed targets: method)
N\OtherC rep=false -> N\OtherC
N\OtherC rep=false -> N\OtherC
N\Plain rep=false -> Error: Attempting to use non-attribute class "N\Plain" as attribute
N\Plain rep=false -> Error: Attempting to use non-attribute class "N\Plain" as attribute
N\All rep=false -> N\All
N\All rep=false -> N\All
N\M rep=true -> Error: Attribute "N\M" must not be repeated
N\M rep=true -> Error: Attribute "N\M" must not be repeated
N\M rep=true -> Error: Attribute "N\M" must not be repeated
N\M rep=true -> Error: Attribute "N\M" must not be repeated
N\CR rep=false -> Error: Attribute "N\CR" cannot target method (allowed targets: class)
N\CR rep=false -> Error: Attribute "N\CR" cannot target method (allowed targets: class)
N\CMP rep=false -> N\CMP
N\CMP rep=false -> N\CMP
N\One rep=false -> Error: Attribute "N\One" cannot target method (allowed targets: class)
N\One rep=false -> Error: Attribute "N\One" cannot target method (allowed targets: class)
N\Lit rep=false -> N\Lit
N\Lit rep=false -> N\Lit
N\ViaConst rep=false -> N\ViaConst
N\ViaConst rep=false -> N\ViaConst
N\ViaSelf rep=true -> N\ViaSelf
N\ViaSelf rep=true -> N\ViaSelf
N\ViaSelf rep=true -> N\ViaSelf
N\ViaSelf rep=true -> N\ViaSelf
N\AndOp rep=false -> N\AndOp
N\AndOp rep=false -> N\AndOp
N\OtherC rep=false -> Error: Attribute "N\OtherC" cannot target method (allowed targets: class)
N\OtherC rep=false -> Error: Attribute "N\OtherC" cannot target method (allowed targets: class)
N\CMP rep=false -> N\CMP
N\CMP rep=false -> N\CMP
N\M rep=false -> Error: Attribute "N\M" cannot target property (allowed targets: method)
N\M rep=false -> Error: Attribute "N\M" cannot target property (allowed targets: method)
"###;
