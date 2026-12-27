use super::*;
use crate::acts::opcode::Op;
use crate::jup::hash;

struct Asm {
    bytes: Vec<u8>,
    map: &'static Map,
    op16: bool,
}

impl Asm {
    fn align(&mut self, n: usize) {
        while !self.bytes.len().is_multiple_of(n) {
            self.bytes.push(0);
        }
    }

    fn op(&mut self, op: Op) -> usize {
        let value = self.map.value(op).unwrap_or_else(|| panic!("{op:?} has no value in this map"));

        self.raw(value)
    }

    fn raw(&mut self, value: u16) -> usize {
        match self.op16 {
            true => {
                self.align(2);
                let at = self.bytes.len();
                self.bytes.extend(value.to_le_bytes());

                at
            }
            false => {
                let at = self.bytes.len();
                self.bytes.push(value as u8);

                at
            }
        }
    }

    fn u8(&mut self, v: u8) {
        self.bytes.push(v);
    }

    fn put(&mut self, v: &[u8]) -> usize {
        self.align(v.len().min(8));
        let at = self.bytes.len();
        self.bytes.extend(v);

        at
    }

    fn put32(&mut self, at: usize, v: u32) {
        self.bytes[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }

    fn put16(&mut self, at: usize, v: u16) {
        self.bytes[at..at + 2].copy_from_slice(&v.to_le_bytes());
    }

    fn put64(&mut self, at: usize, v: u64) {
        self.bytes[at..at + 8].copy_from_slice(&v.to_le_bytes());
    }

    fn cstr(&mut self, s: &[u8]) -> usize {
        let at = self.bytes.len();
        self.bytes.extend(s);
        self.bytes.push(0);

        at
    }
}

const FUNC: u32 = 0x1234_5678;
const NS: u32 = 0x0abc_def0;
const CALLED: u32 = 0x5566_7788;
const OTHER_NS: u32 = 0x0102_0304;
const PARAM: u32 = 0x1111_2222;
const LOCAL: u32 = 0x3333_4444;
const FIELD: u32 = 0x7777_8888;
const GLOBAL: u32 = 0x9999_aaaa;
const HASH: u64 = 0xdead_beef_cafe_f00d;
const ARRAY: u32 = 0x5555_0001;
const KEY: u32 = 0x5555_0002;
const VALUE: u32 = 0x5555_0003;
const NEXT: u32 = 0x5555_0004;
const ITERATOR: u32 = 0x5555_0005;
const SECRET: &[u8] = b"\x85\x13\xa7\x42\x99";

struct Places {
    string: usize,
    case: usize,
    global: usize,
    call: usize,
    getter: usize,
    tree: Option<usize>,
    anim: Option<usize>,
}

#[derive(Clone, Copy, PartialEq)]
enum Walk {
    Pushed,
    Cached,
    Iterator,
}

fn walk(map: &Map) -> Walk {
    match (map.value(Op::T9IteratorKey), map.value(Op::NextArrayKey)) {
        (Some(_), _) => Walk::Iterator,
        (None, Some(_)) => Walk::Pushed,
        (None, None) => Walk::Cached,
    }
}

fn body(a: &mut Asm, t7: bool, wide: bool) -> Places {
    let mut names = vec![PARAM, LOCAL];
    if t7 {
        names.extend([LOCAL + 1, LOCAL + 2]);
    }

    names.extend([ARRAY, KEY, VALUE, NEXT, ITERATOR]);
    a.op(Op::SafeCreateLocalVariables);
    a.u8(names.len() as u8);

    for name in &names {
        a.put(&name.to_le_bytes());
        a.u8(0);
    }

    let local = |name: u32| (names.len() - 1 - names.iter().position(|&n| n == name).unwrap()) as u8;
    a.op(Op::GetString);
    let string = a.put(&0u32.to_le_bytes());
    a.op(Op::EvalLocalVariableRefCached);
    a.u8(local(LOCAL));
    a.op(Op::SetVariableField);
    a.op(Op::PreScriptCall);
    a.op(Op::EvalLocalVariableCached);
    a.u8(local(PARAM));
    let call = a.raw(0);
    a.u8(0);
    a.put(&0u64.to_le_bytes());
    a.op(Op::DecTop);

    if a.map.value(Op::PixBeginEvent).is_some() {
        a.op(Op::PixBeginEvent);
        a.put(&0xdead_beef_cafe_f00du64.to_le_bytes());
        a.op(Op::PixEndEvent);
    }

    if a.map.value(Op::T7ProfileStart).is_some() {
        a.op(Op::T7ProfileStart);
        a.put(&0xdead_beef_cafe_f00du64.to_le_bytes());
        a.op(Op::DecTop);
    }

    let global = match (t7, a.map.value(Op::EvalFieldVariable).is_some()) {
        (true, _) => {
            a.op(Op::IwGetLevel);
            a.op(Op::CastFieldObject);
            a.op(Op::EvalFieldVariable);
            a.put(&FIELD.to_le_bytes());

            0
        }
        (false, true) => {
            a.op(Op::GetGlobalObject);
            let at = a.put(&0u16.to_le_bytes());
            a.op(Op::EvalFieldVariable);
            a.put(&FIELD.to_le_bytes());

            at
        }
        (false, false) => {
            a.op(Op::EvalGlobalObjectFieldVariable);
            let at = a.put(&0u16.to_le_bytes());
            a.put(&FIELD.to_le_bytes());

            at
        }
    };

    a.op(Op::EvalLocalVariableRefCached);
    a.u8(local(LOCAL));
    a.op(Op::SetVariableField);
    a.op(Op::EvalLocalVariableCached);
    a.u8(local(PARAM));
    a.op(Op::JumpOnFalse);

    let delta = a.put(&0u16.to_le_bytes());
    match (t7, a.map.value(Op::GetHash).is_some()) {
        (true, _) => {
            a.op(Op::GetInteger);
            a.put(&1000i32.to_le_bytes());
        }
        (false, true) => {
            a.op(Op::GetHash);
            a.put(&HASH.to_le_bytes());
        }
        (false, false) => {
            a.op(Op::GetHash32);
            a.put(&(HASH as u32).to_le_bytes());
        }
    }

    a.op(Op::EvalLocalVariableRefCached);
    a.u8(local(LOCAL));
    a.op(Op::SetVariableField);
    let after = a.bytes.len() - usize::from(a.op16);
    a.put16(delta, (after - (delta + 2)) as u16);
    let getter = a.op(Op::GetResolveFunction);
    a.put(&0u64.to_le_bytes());
    a.op(Op::EvalLocalVariableRefCached);
    a.u8(local(LOCAL));
    a.op(Op::SetVariableField);

    let (mut tree, mut anim) = (None, None);
    if t7 {
        a.op(Op::GetInteger);
        tree = Some(a.put(&0i32.to_le_bytes()));
        a.op(Op::EvalLocalVariableRefCached);
        a.u8(local(LOCAL + 1));
        a.op(Op::SetVariableField);
        a.op(Op::IwGetAnimation);
        anim = Some(a.put(&0u64.to_le_bytes()));
        a.op(Op::EvalLocalVariableRefCached);
        a.u8(local(LOCAL + 2));
        a.op(Op::SetVariableField);
    }

    a.op(Op::EvalLocalVariableCached);
    a.u8(local(PARAM));
    a.op(Op::Switch);

    let table_delta = a.put(&0i32.to_le_bytes());
    let mut starts = Vec::new();
    let mut breaks = Vec::new();
    for v in [0.25f32, 0.5, 0.75] {
        starts.push(a.op(Op::GetFloat));
        a.put(&v.to_le_bytes());
        a.op(Op::EvalLocalVariableRefCached);
        a.u8(local(LOCAL));
        a.op(Op::SetVariableField);

        if v < 0.75 {
            a.op(Op::Jump);
            breaks.push(a.put(&0u16.to_le_bytes()));
        }
    }

    a.op(Op::EndSwitch);
    let table = a.put(&(if wide { 0x8000_0003u32 } else { 3 }).to_le_bytes());
    a.put32(table_delta, (table - (table_delta + 4)) as u32);

    let mut case = 0;
    for (n, start) in starts.into_iter().enumerate() {
        let value = if n == 0 { 1u64 } else { 0 };
        let (at, delta_at, size) = match wide {
            true => (a.put(&value.to_le_bytes()), a.put(&0u64.to_le_bytes()), 8),
            false => (a.put(&(value as u32).to_le_bytes()), a.put(&0u32.to_le_bytes()), 4),
        };

        if n == 1 {
            case = at;
        }

        let delta = start as i64 - (delta_at + size) as i64;
        match wide {
            true => a.put64(delta_at, delta as u64),
            false => a.put32(delta_at, delta as u32),
        }
    }

    let end = a.bytes.len();
    for b in breaks {
        a.put16(b, (end - (b + 2)) as u16);
    }

    let shape = walk(a.map);
    let at = |a: &mut Asm, op: Op, name: u32| {
        a.op(op);
        a.u8(local(name));
    };

    let set = |a: &mut Asm, name: u32| {
        a.op(Op::EvalLocalVariableRefCached);
        a.u8(local(name));
        a.op(Op::SetVariableField);
    };

    let key = if shape == Walk::Iterator { ITERATOR } else { KEY };
    at(a, Op::EvalLocalVariableCached, PARAM);
    set(a, ARRAY);

    match shape {
        Walk::Cached => at(a, Op::FirstArrayKeyCached, ARRAY),
        _ => {
            at(a, Op::EvalLocalVariableCached, ARRAY);
            a.op(Op::FirstArrayKey);
        }
    }

    set(a, key);
    let cond = a.op(Op::EvalLocalVariableCached);
    a.u8(local(key));
    a.op(Op::IsDefined);
    a.op(Op::JumpOnFalse);

    let past = a.put(&0u16.to_le_bytes());
    match shape {
        Walk::Iterator => {
            for (op, name) in [(Op::T9IteratorKey, KEY), (Op::T9IteratorVal, VALUE)] {
                at(a, Op::EvalLocalVariableCached, ITERATOR);
                a.op(op);
                set(a, name);
            }

            at(a, Op::EvalLocalVariableCached, ITERATOR);
            match a.map.value(Op::T9IteratorNext) {
                Some(_) => {
                    a.op(Op::T9IteratorNext);
                }
                None => {
                    at(a, Op::EvalLocalVariableCached, ARRAY);
                    a.op(Op::NextArrayKey);
                }
            }

            set(a, NEXT);
        }
        _ => {
            at(a, Op::EvalLocalVariableCached, KEY);
            at(a, Op::EvalLocalVariableCached, ARRAY);
            a.op(Op::EvalArray);
            set(a, VALUE);
            at(a, Op::EvalLocalVariableCached, KEY);
            at(a, Op::EvalLocalVariableCached, ARRAY);

            match shape {
                Walk::Cached => at(a, Op::SetNextArrayKeyCached, NEXT),
                _ => {
                    a.op(Op::NextArrayKey);
                    set(a, NEXT);
                }
            }
        }
    }

    at(a, Op::EvalLocalVariableCached, VALUE);
    set(a, LOCAL);
    at(a, Op::EvalLocalVariableCached, NEXT);
    set(a, key);
    a.op(Op::Jump);
    let back = a.put(&0u16.to_le_bytes());
    a.put16(back, (cond as i64 - (back + 2) as i64) as u16);
    let after = a.bytes.len();
    a.put16(past, (after - (past + 2)) as u16);
    returning_switch(a, local(PARAM), wide);
    a.op(Op::GetFloat);
    a.put(&1.5f32.to_le_bytes());
    a.op(Op::Wait);
    a.op(Op::End);

    Places {
        string,
        case,
        global,
        call,
        getter,
        tree,
        anim,
    }
}

fn returning_switch(a: &mut Asm, on: u8, wide: bool) {
    a.op(Op::EvalLocalVariableCached);
    a.u8(on);
    a.op(Op::Switch);

    let table_delta = a.put(&0i32.to_le_bytes());
    let start = a.op(Op::GetFloat);
    a.put(&2.5f32.to_le_bytes());
    a.op(Op::Return);
    a.op(Op::EndSwitch);
    let table = a.put(&1u32.to_le_bytes());
    a.put32(table_delta, (table - (table_delta + 4)) as u32);

    match wide {
        true => {
            a.put(&1u64.to_le_bytes());
            let at = a.put(&0u64.to_le_bytes());
            a.put64(at, (start as i64 - (at + 8) as i64) as u64);
        }
        false => {
            a.put(&1u32.to_le_bytes());
            let at = a.put(&0u32.to_le_bytes());
            a.put32(at, (start as i64 - (at + 4) as i64) as u32);
        }
    }
}

type Fields<'a> = (&'a [(usize, usize)], &'a [(usize, u16)]);

pub(crate) fn t8_or_t9(rev: u8) -> Vec<u8> {
    t8_or_t9_with(rev, SECRET)
}

fn t8_or_t9_with(rev: u8, secret: &[u8]) -> Vec<u8> {
    let t9 = rev == 0x38;
    let header = match rev {
        0x31 => 0x50,
        0x37 | 0x38 => 0x58,
        _ => 0x60,
    };

    let mut a = Asm {
        bytes: vec![0u8; header],
        map: map(rev).unwrap(),
        op16: true,
    };

    a.bytes[..8].copy_from_slice(&[0x80, b'G', b'S', b'C', b'\r', b'\n', 0, rev]);
    let (include, name) = match rev {
        0x31 => {
            let name = a.cstr(b"scripts/core_common/fixture.gsc");
            let used = a.cstr(b"scripts/core_common/util_shared");

            (a.put(&(used as u32).to_le_bytes()), name)
        }
        _ => (a.put(&0xfeed_face_0bad_c0deu64.to_le_bytes()), 0),
    };

    let secret = a.cstr(secret);
    a.align(8);
    let cseg = a.bytes.len();
    let p = body(&mut a, false, rev >= 0x34);
    let cseg_size = a.bytes.len() - cseg;
    a.align(4);

    let exports = a.bytes.len();
    for v in [0x0c0f_fee0, cseg as u32, FUNC, NS, NS] {
        a.bytes.extend(v.to_le_bytes());
    }

    a.bytes.extend([1, if t9 { 0x01 } else { 0x02 }, 0, 0]);
    let imports = a.bytes.len();
    let (function, getter) = match t9 {
        true => (0x04, 0x05),
        false => (0x02, 0x01),
    };

    for (name, ns, at, params, flags) in [(CALLED, OTHER_NS, p.call, 1u8, function), (CALLED, NS, p.getter, 0, getter)] {
        a.bytes.extend(name.to_le_bytes());
        a.bytes.extend(ns.to_le_bytes());
        a.bytes.extend(1u16.to_le_bytes());
        a.bytes.extend([params, flags]);
        a.bytes.extend((at as u32).to_le_bytes());
    }

    let strings = a.bytes.len();
    a.bytes.extend((secret as u32).to_le_bytes());
    a.bytes.extend([2, 0, 0, 0]);
    a.bytes.extend((p.string as u32).to_le_bytes());
    a.bytes.extend((p.case as u32).to_le_bytes());
    let globals = a.bytes.len();
    a.bytes.extend(GLOBAL.to_le_bytes());
    a.bytes.extend(1u32.to_le_bytes());
    a.bytes.extend((p.global as u32).to_le_bytes());
    let size = a.bytes.len();
    a.put32(8, 0x0bad_f00d);

    match rev {
        0x31 => a.put32(0x38, name as u32),
        _ => a.put64(0x10, 0x5c41_9e7a_1234_5678),
    }

    let (places, counts): Fields = match rev {
        0x31 => (
            &[
                (0x0C, include),
                (0x14, cseg),
                (0x18, strings),
                (0x1C, size),
                (0x20, exports),
                (0x24, imports),
                (0x2C, globals),
                (0x30, size),
                (0x34, cseg_size),
            ],
            &[(0x3C, 1), (0x3E, 1), (0x40, 2), (0x44, 1)],
        ),
        0x37 => (
            &[
                (0x18, include),
                (0x20, cseg),
                (0x24, strings),
                (0x2C, size),
                (0x30, exports),
                (0x34, imports),
                (0x40, globals),
                (0x44, size),
                (0x4C, cseg_size),
            ],
            &[(0x1C, 1), (0x1E, 1), (0x28, 2), (0x38, 1), (0x50, 1)],
        ),
        0x38 => (
            &[
                (0x28, size),
                (0x2C, cseg),
                (0x30, strings),
                (0x34, include),
                (0x38, exports),
                (0x3C, imports),
                (0x44, globals),
                (0x48, size),
                (0x50, cseg_size),
            ],
            &[(0x18, 1), (0x1A, 1), (0x1C, 2), (0x20, 1), (0x24, 1)],
        ),
        _ => (
            &[
                (0x18, include),
                (0x20, cseg),
                (0x24, strings),
                (0x2C, size),
                (0x30, exports),
                (0x38, imports),
                (0x44, globals),
                (0x48, size),
                (0x54, cseg_size),
            ],
            &[(0x1C, 1), (0x1E, 1), (0x28, 2), (0x3C, 1), (0x58, 1)],
        ),
    };

    for &(at, v) in places {
        a.put32(at, v as u32);
    }

    for &(at, n) in counts {
        a.put16(at, n);
    }

    if rev == 0x31 {
        a.bytes[0x4A] = 1;
    }

    a.bytes
}

pub(crate) fn t7(rev: u8) -> Vec<u8> {
    let mut a = Asm {
        bytes: vec![0u8; 0x48],
        map: map(rev).unwrap(),
        op16: rev != 0x1b,
    };

    a.bytes[..8].copy_from_slice(&[0x80, b'G', b'S', b'C', b'\r', b'\n', 0, rev]);

    let name = a.cstr(b"scripts/shared/fixture.gsc");
    let used = a.cstr(b"scripts/shared/util_shared");
    let text = a.cstr(b"plain words");
    let tree = a.cstr(b"generic");
    let anim = a.cstr(b"pb_stand_idle");

    a.align(4);
    let include = a.bytes.len();
    a.bytes.extend((used as u32).to_le_bytes());

    a.align(8);
    let cseg = a.bytes.len();
    let p = body(&mut a, true, false);
    let cseg_size = a.bytes.len() - cseg;
    a.align(4);

    let exports = a.bytes.len();
    for v in [0x0c0f_fee0, cseg as u32, FUNC, NS] {
        a.bytes.extend(v.to_le_bytes());
    }

    a.bytes.extend([1, 0x02, 0, 0]);

    let imports = a.bytes.len();
    for (name, ns, at, params, flags) in [(CALLED, OTHER_NS, p.call, 1u8, 0x02), (CALLED, NS, p.getter, 0, 0x01)] {
        a.bytes.extend(name.to_le_bytes());
        a.bytes.extend(ns.to_le_bytes());
        a.bytes.extend(1u16.to_le_bytes());
        a.bytes.extend([params, flags]);
        a.bytes.extend((at as u32).to_le_bytes());
    }

    let strings = a.bytes.len();
    a.bytes.extend((text as u32).to_le_bytes());
    a.bytes.extend([2, 0, 0, 0]);
    a.bytes.extend((p.string as u32).to_le_bytes());
    a.bytes.extend((p.case as u32).to_le_bytes());

    let trees = a.bytes.len();
    a.bytes.extend((tree as u32).to_le_bytes());
    a.bytes.extend(1u16.to_le_bytes());
    a.bytes.extend(1u16.to_le_bytes());
    a.bytes.extend((p.tree.unwrap() as u32).to_le_bytes());
    a.bytes.extend((anim as u64).to_le_bytes());
    a.bytes.extend((p.anim.unwrap() as u64).to_le_bytes());

    a.put32(0x08, 0x0bad_f00d);
    a.put32(0x0C, include as u32);
    a.put32(0x10, trees as u32);
    a.put32(0x14, cseg as u32);
    a.put32(0x18, strings as u32);
    a.put32(0x1C, a.bytes.len() as u32);
    a.put32(0x20, exports as u32);
    a.put32(0x24, imports as u32);
    a.put32(0x30, cseg_size as u32);
    a.put32(0x34, name as u32);
    a.put16(0x38, 1);
    a.put16(0x3A, 1);
    a.put16(0x3C, 2);
    a.bytes[0x44] = 1;
    a.bytes[0x45] = 1;

    a.bytes
}

const FOREACH: &str = "    foreach ( var_55550003 in var_11112222 )\n    {\n        var_33334444 = var_55550003;\n    }\n";

const AFTER_A_SWITCH: &str =
    "    switch ( var_11112222 )\n    {\n        case 1:\n            return 2.5;\n            break;\n    }\n\n    wait 1.5;\n}\n";

fn switch_written(string: &str) -> String {
    format!(
        "    switch ( var_11112222 )\n    {{\n        case 1:\n            var_33334444 = 0.25;\n            break;\n        case {string}:\n            var_33334444 = 0.5;\n            break;\n        default:\n            var_33334444 = 0.75;\n            break;\n    }}\n"
    )
}

#[test]
fn black_ops_4_reads_to_a_listing_and_a_decompile() {
    for rev in [0x31, 0x34, 0x35, 0x36] {
        if map(rev).unwrap().value(Op::GetGlobalObject).is_none() {
            assert!(rev == 0x35);

            continue;
        }

        let bytes = t8_or_t9(rev);
        let (include, hash, using, value) = match rev {
            0x31 => (
                "#using scripts/core_common/util_shared;",
                "GetHash32 0xcafef00d",
                "#using scripts\\core_common\\util_shared;",
                "var_33334444 = #\"hash_cafef00d\";",
            ),
            _ => (
                "#using script_feedface0badc0de;",
                "GetHash 0xdeadbeefcafef00d",
                "#using script_feedface0badc0de;",
                "var_33334444 = #\"hash_deadbeefcafef00d\";",
            ),
        };

        let listing = listing(&bytes).unwrap();
        for want in [
            include,
            "sub:function_12345678 namespace_abcdef0",
            "SafeCreateLocalVariables var_11112222 var_33334444",
            "GetString \"_encstr_8513A74299\"",
            "ScriptFunctionCall params 1 namespace_1020304::function_55667788",
            "GetGlobalObject 0x9999aaaa",
            hash,
            "GetResolveFunction namespace_abcdef0::function_55667788",
            "GetFloat 1.5",
            "Switch 3 cases",
        ] {
            assert!(listing.contains(want), "{rev:#x}: no {want:?} in\n{listing}");
        }

        let text = decompile(&bytes).unwrap();
        assert!(text.contains(&switch_written("\"_encstr_8513A74299\"")), "{rev:#x}: {text}");
        assert!(text.contains(FOREACH), "{rev:#x}: {text}");
        assert!(text.contains(AFTER_A_SWITCH), "{rev:#x}: {text}");

        for want in [
            using,
            "function autoexec function_12345678( var_11112222 )",
            "var_33334444 = \"_encstr_8513A74299\";",
            "namespace_1020304::function_55667788( var_11112222 );",
            "var_33334444 = var_9999aaaa.var_77778888;",
            "if ( var_11112222 )",
            value,
            "var_33334444 = &function_55667788;",
            "wait 1.5;",
        ] {
            assert!(text.contains(want), "{rev:#x}: no {want:?} in\n{text}");
        }
    }

    let named = listing(&t8_or_t9(0x31)).unwrap();
    assert!(named.starts_with("// t8 31 scripts/core_common/fixture.gsc"), "{named}");
}

#[test]
fn cold_war_reads_both_its_vms_with_their_own_flags() {
    for rev in [0x37, 0x38] {
        let bytes = t8_or_t9(rev);
        let listing = listing(&bytes).unwrap();
        for want in [
            "ScriptFunctionCall params 1 namespace_1020304::function_55667788",
            "EvalGlobalObjectFieldVariable var_9999aaaa.var_77778888",
            "GetHash 0xdeadbeefcafef00d",
        ] {
            assert!(listing.contains(want), "{rev:#x}: no {want:?} in\n{listing}");
        }

        let text = decompile(&bytes).unwrap();
        assert!(text.contains(&switch_written("\"_encstr_8513A74299\"")), "{rev:#x}: {text}");
        assert!(text.contains(FOREACH), "{rev:#x}: {text}");
        assert!(text.contains(AFTER_A_SWITCH), "{rev:#x}: {text}");

        for want in [
            &format!("vm: t9 {rev:x} (pc)"),
            "pixbeginevent( #\"hash_deadbeefcafef00d\" );\n    pixendevent();",
            "function autoexec function_12345678( var_11112222 )",
            "namespace_1020304::function_55667788( var_11112222 );",
            "var_33334444 = var_9999aaaa.var_77778888;",
            "var_33334444 = &function_55667788;",
            "\"_encstr_8513A74299\"",
        ] {
            assert!(text.contains(want), "{rev:#x}: no {want:?} in\n{text}");
        }
    }
}

#[test]
fn a_string_acts_wrote_for_cold_war_is_read_past_its_header() {
    for rev in [0x37, 0x38] {
        let text = decompile(&t8_or_t9_with(rev, b"\x8b\x0c\0plain words")).unwrap();
        assert!(text.contains("var_33334444 = \"plain words\";"), "{rev:#x}: {text}");

        let text = decompile(&t8_or_t9_with(rev, b"\x8b\x0d\0plain words")).unwrap();
        assert!(text.contains("\"_encstr_8B0D\""), "{rev:#x}: {text}");
    }

    let text = decompile(&t8_or_t9_with(0x36, b"\x8b\x0c\0plain words")).unwrap();
    assert!(text.contains("\"_encstr_8B0C\""), "{text}");
}

#[test]
fn black_ops_3_reads_names_strings_and_anims() {
    for rev in [0x1a, 0x1b, 0x1c] {
        let bytes = t7(rev);
        let listing = listing(&bytes).unwrap();
        for want in [
            "scripts/shared/fixture.gsc",
            "#using scripts/shared/util_shared;",
            "GetString \"plain words\"",
            "#animtree \"generic\"",
            "IW_GetAnimation %\"generic\"::\"pb_stand_idle\"",
        ] {
            assert!(listing.contains(want), "{rev:#x}: no {want:?} in\n{listing}");
        }

        let text = decompile(&bytes).unwrap();
        assert!(text.contains(&switch_written("\"plain words\"")), "{rev:#x}: {text}");
        assert!(text.contains(FOREACH), "{rev:#x}: {text}");
        assert!(text.contains(AFTER_A_SWITCH), "{rev:#x}: {text}");

        for want in [
            "#using scripts\\shared\\util_shared;",
            "#using_animtree( \"generic\" );",
            "function autoexec function_12345678( var_11112222 )",
            "\"plain words\"",
            "= #animtree;",
            "= %pb_stand_idle;",
            "level.var_77778888",
            "if ( var_11112222 )",
        ] {
            assert!(text.contains(want), "{rev:#x}: no {want:?} in\n{text}");
        }

        let profiled = text.contains("    profilestart( #\"hash_deadbeefcafef00d\" );\n");
        assert_eq!(profiled, rev == 0x1c, "{rev:#x}: {text}");
    }
}

fn renamed(bytes: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    assert_eq!(from.len(), to.len());

    let mut out = bytes.to_vec();
    let mut i = 0;
    while i + from.len() <= out.len() {
        if out[i..].starts_with(from) {
            out[i..i + to.len()].copy_from_slice(to);
            i += to.len();
        } else {
            i += 1;
        }
    }

    assert_ne!(out, bytes);

    out
}

#[test]
fn learned_names_stand_where_the_hashes_did() {
    let mut known = Known::new();
    known.learn([
        "scripts/core_common/callbacks_shared.gsc",
        "level_flags",
        "mymod_start",
        "Callback",
        "player",
        "count",
        "self",
        "if",
    ]);

    known.learn(["game_ended"]);
    for (rev, made) in [0x1a, 0x1b, 0x1c]
        .map(|rev| (rev, t7(rev)))
        .into_iter()
        .chain([0x31, 0x34, 0x36, 0x37, 0x38].map(|rev| (rev, t8_or_t9(rev))))
    {
        let word: fn(&[u8]) -> u64 = match rev < 0x20 {
            true => hash::t7,
            false => hash::t89_scr,
        };

        let mut bytes = made;
        for (from, to) in [
            (FUNC, "mymod_start"),
            (CALLED, "callback"),
            (OTHER_NS, "level_flags"),
            (PARAM, "player"),
            (LOCAL, "if"),
            (FIELD, "count"),
        ] {
            bytes = renamed(&bytes, &from.to_le_bytes(), &(word(to.as_bytes()) as u32).to_le_bytes());
        }

        let mut wants = vec![
            "function autoexec mymod_start( player )".to_string(),
            "level_flags::Callback( player );".to_string(),
            "= &Callback;".to_string(),
            format!("var_{:x} = ", word(b"if")),
            "if ( player )".to_string(),
        ];

        if rev > 0x31 {
            let long = |text: &str| hash::hash64(text.as_bytes()).to_le_bytes();
            bytes = renamed(&bytes, &HASH.to_le_bytes(), &long("game_ended"));

            bytes = renamed(
                &bytes,
                &0xfeed_face_0bad_c0deu64.to_le_bytes(),
                &long("scripts/core_common/callbacks_shared.gsc"),
            );

            wants.push("= #\"game_ended\";".to_string());
            wants.push("#using scripts\\core_common\\callbacks_shared;".to_string());
        }

        let text = decompile_known(&bytes, None, &known).unwrap();
        let listing = listing_known(&bytes, None, &known).unwrap();
        for want in wants {
            assert!(text.contains(&want), "{rev:#x}: no {want:?} in\n{text}");
        }

        for want in [
            "sub:mymod_start namespace_abcdef0",
            "params 1 level_flags::Callback",
            " player",
            "end:mymod_start",
        ] {
            assert!(listing.contains(want), "{rev:#x}: no {want:?} in\n{listing}");
        }

        assert!(!decompile(&bytes).unwrap().contains("mymod_start"));
        assert_eq!(decompile_known(&bytes, None, &Known::new()), decompile(&bytes));
    }
}

#[test]
fn the_object_the_c_tests_read_is_the_one_built_here() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/capi/tests/black_ops.gscc");
    let name = hash::t89_scr(b"mymod_start") as u32;
    let bytes = renamed(&t8_or_t9(0x38), &FUNC.to_le_bytes(), &name.to_le_bytes());
    if std::env::var_os("CINNABAR_BLESS_CAPI").is_some() {
        std::fs::write(path, &bytes).unwrap();
    }

    assert_eq!(std::fs::read(path).unwrap(), bytes);
}

#[test]
fn what_is_not_an_object_or_is_cut_short_fails_in_words() {
    assert!(read(b"not a script at all", None).is_err());

    let mut other = t8_or_t9(0x36);
    other[7] = 0x40;
    assert!(read(&other, None).unwrap_err().contains("is not supported"));

    let bytes = t8_or_t9(0x36);
    for cut in (0..bytes.len()).step_by(5) {
        let _ = listing(&bytes[..cut]);
        let _ = decompile(&bytes[..cut]);
    }

    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    for bytes in [
        t7(0x1a),
        t7(0x1b),
        t7(0x1c),
        t8_or_t9(0x31),
        t8_or_t9(0x34),
        t8_or_t9(0x36),
        t8_or_t9(0x37),
        t8_or_t9(0x38),
    ] {
        for at in 8..bytes.len() {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;

            for value in [seed as u8, 0xff, 0x80] {
                let mut changed = bytes.clone();
                changed[at] = value;
                let _ = listing(&changed);
                let _ = decompile(&changed);
            }
        }
    }
}

fn gdb_file(rev: u8, checksum: u32, lines: &[usize], names: &[&[u8]]) -> (Vec<u8>, u32) {
    let mut b = vec![0u8; 0x28];
    b[..8].copy_from_slice(&[0x80, b'G', b'D', b'B', b'\r', b'\n', 0, rev]);
    let dev = b.len();
    b.extend(b"dev words\0");

    while !b.len().is_multiple_of(8) {
        b.push(0);
    }

    let lines_at = b.len();
    for &o in lines {
        b.extend((o as u32).to_le_bytes());
        b.extend(0u32.to_le_bytes());
    }

    let names_at = b.len();
    for name in names {
        b.extend(*name);
        b.push(0);
    }

    for (field, v) in [
        (0x0C, checksum as usize),
        (0x10, lines_at),
        (0x14, lines.len()),
        (0x18, dev),
        (0x1C, 1),
        (0x20, names_at),
        (0x24, names.len()),
    ] {
        b[field..field + 4].copy_from_slice(&(v as u32).to_le_bytes());
    }

    (b, dev as u32)
}

fn as_dev_string(bytes: &mut [u8], [table, count, dev_table, dev_count]: [usize; 4], at: u32) {
    let strings = u32::from_le_bytes(bytes[table..table + 4].try_into().unwrap());
    bytes[dev_table..dev_table + 4].copy_from_slice(&strings.to_le_bytes());
    bytes[dev_count..dev_count + 2].copy_from_slice(&1u16.to_le_bytes());
    bytes[count..count + 2].copy_from_slice(&0u16.to_le_bytes());
    let s = strings as usize;
    bytes[s..s + 4].copy_from_slice(&at.to_le_bytes());
}

#[test]
fn a_debug_file_gives_each_function_its_lines_and_dev_strings_their_text() {
    for (rev, version, fields) in [(0x1b, 0x12, [0x18, 0x38, 0x1C, 0x42]), (0x31, 0x21, [0x18, 0x3C, 0x1C, 0x48])] {
        let mut bytes = match rev {
            0x1b => t7(rev),
            _ => t8_or_t9(rev),
        };

        let (start, end) = {
            let f = &read(&bytes, None).unwrap().functions[0];

            (f.address, f.end)
        };

        let (debug, at) = gdb_file(
            version,
            0x0bad_f00d,
            &[0x10, start, start + 2, end - 1, end + 4],
            &[b"fixture_name"],
        );

        as_dev_string(&mut bytes, fields, at);
        assert_eq!(
            lines(&bytes, &debug).unwrap(),
            vec![gdb::Lines {
                name: FUNC as u64,
                ns: NS as u64,
                first: 2,
                last: 4
            }]
        );

        let text = decompile_with(&bytes, Some(&debug)).unwrap();
        assert!(text.contains("var_33334444 = \"dev words\";"), "{rev:#x}: {text}");

        let bare = decompile(&bytes).unwrap();
        assert!(
            bare.contains(&format!("var_33334444 = \"<dev string:x{at:x}>\";")),
            "{rev:#x}: {bare}"
        );

        let listing = listing_with(&bytes, Some(&debug)).unwrap();
        for want in [
            &format!("// debug {version:#04x}, version 0, lines 5, names 1"),
            "// name \"fixture_name\"",
            " lines 2-4\n",
            "GetString \"dev words\"",
        ] {
            assert!(listing.contains(want), "{rev:#x}: no {want:?} in\n{listing}");
        }

        let (other, _) = gdb_file(version, 0x1234_5678, &[start], &[]);
        assert!(lines(&bytes, &other).unwrap_err().contains("another build"));
        assert!(lines(&bytes, &bytes).unwrap_err().contains("not a script debug file"));

        for cut in 0..debug.len() {
            let _ = gdb::read(&debug[..cut]);
        }
    }
}
