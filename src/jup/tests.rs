use std::path::PathBuf;

use crc32fast::hash as crc32;

use super::disassembler::{Script, decode};
use super::hash;
use super::object::{EXPORT_SIZE, at};
use super::opcode::{Op, Operand, table};
use super::vm::{BO6, BO6_V1, BO7, MW4, MWIII, Vm};
use crate::names::Heard;

const HEADER: usize = 0x60;
const MAGIC: u64 = 0xa0d4353478b;

fn corpus() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/corpus_jup")
}

fn read(file: &str) -> Option<String> {
    std::fs::read_to_string(corpus().join(file)).ok()
}

fn build(source: &str, dev: bool) -> Vec<u8> {
    match super::build_for(&MWIII, source, "custom_scripts/test.gsc", dev, &read, false) {
        Ok(bytes) => bytes,
        Err(e) => panic!("{}:{}: {}", e.pos.line, e.pos.col, e.said),
    }
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

fn op_at(b: &[u8], at: usize) -> Option<Op> {
    b.get(at).and_then(|&c| table().op(c))
}

fn verify(bytes: &[u8], name: &str) -> Script {
    let script = decode(bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(u64::from_le_bytes(bytes[..8].try_into().unwrap()), MAGIC);
    assert_eq!(script.size as usize, bytes.len(), "{name}: size");
    assert_eq!(script.name, hash::path("custom_scripts/test.gsc"));

    assert_eq!(
        script.functions.len(),
        u16::from_le_bytes([bytes[at::EXPORT_COUNT], bytes[at::EXPORT_COUNT + 1]]) as usize
    );

    let (cseg, cseg_size) = script.cseg;
    let mut expected = cseg;
    for f in &script.functions {
        let start = f.export.address as usize;
        assert_eq!(start % 16, 8, "{name}: function at {start:#x}");
        assert!(start >= expected + 8 && start - expected < 24, "{name}: gap before {start:#x}");
        assert!(bytes[expected..start].iter().all(|&c| c == 0));

        let mut again = Vec::new();
        for inst in &f.insts {
            again.push(table().byte(inst.op).unwrap());
            again.extend(&*inst.operand);
        }

        assert_eq!(
            &bytes[start..f.end],
            &again[..],
            "{name}: function at {start:#x} writes back differently"
        );

        assert_eq!(f.export.checksum, crc32(&bytes[start..f.end]) as u64, "{name}: crc of {start:#x}");
        assert_eq!(f.insts.last().map(|i| i.op), Some(Op::End));

        for inst in f.insts.iter().filter(|i| i.op.operand() == Operand::Jump) {
            let target = inst.at as i64 + 3 + i16::from_le_bytes([inst.operand[0], inst.operand[1]]) as i64;
            assert!(
                f.insts.iter().any(|i| i.at as i64 == target),
                "{name}: jump from {:#x} to {target:#x}",
                inst.at
            );
        }

        expected = f.end;
    }

    assert_eq!(expected, cseg + cseg_size, "{name}: code size");

    for &loc in script.strings.keys() {
        assert!(
            matches!(op_at(bytes, loc as usize - 1), Some(Op::GetString | Op::IwGetIString)),
            "{name}: string ref {loc:#x}"
        );
    }

    for &loc in &script.dev_strings {
        assert!(
            matches!(op_at(bytes, loc as usize - 1), Some(Op::GetString | Op::IwGetIString)),
            "{name}: dev string ref {loc:#x}"
        );
    }

    for imp in &script.imports {
        for &loc in &script.refs[imp.refs.clone()] {
            let loc = loc as usize;
            let ok = match (op_at(bytes, loc - 1), op_at(bytes, loc.wrapping_sub(2))) {
                (Some(op), _) if matches!(op.operand(), Operand::Far | Operand::FarParams) => true,
                (_, Some(Op::CallBuiltinFunction | Op::CallBuiltinMethod)) => imp.flags & 0xF == 8 || imp.flags & 0xF == 9,
                _ => false,
            };

            assert!(ok, "{name}: import ref {loc:#x} flags {:#x}", imp.flags);
        }
    }

    for &loc in script.trees.keys() {
        assert_eq!(op_at(bytes, loc as usize - 1), Some(Op::IwGetAnimationTree), "{name}: tree ref");
    }

    for &loc in script.anims.keys() {
        assert_eq!(op_at(bytes, loc as usize - 1), Some(Op::IwGetAnimation), "{name}: anim ref");
    }

    let crc_fn = script
        .functions
        .iter()
        .find(|f| f.export.name == hash::field("$notif_checkum"))
        .expect("crc function");

    assert_eq!(crc_fn.export.flags, 0x15);

    let get = crc_fn.insts.iter().find(|i| i.op == Op::GetString).unwrap();
    let string_table = u32_at(bytes, at::STRING_TABLE) as usize;
    let mut slot = None;
    let mut p = string_table;
    for _ in 0..u16::from_le_bytes([bytes[at::STRING_COUNT], bytes[at::STRING_COUNT + 1]]) {
        let n = bytes[p + 4] as usize;
        let refs: Vec<u32> = (0..n).map(|j| u32_at(bytes, p + 8 + 4 * j)).collect();
        if refs.contains(&(get.at as u32 + 1)) {
            slot = Some(u32_at(bytes, p) as usize);
        }

        p += 8 + 4 * n;
    }

    let slot = slot.expect("the checksum's string");
    let checksum = script.checksum as i32;
    let digits = checksum.to_string();
    assert_eq!(&bytes[slot..slot + digits.len()], digits.as_bytes());

    let mut before = bytes.to_vec();
    before[..HEADER].fill(0);
    before[slot..slot + 22].fill(0);
    before[slot] = b'0';
    let dev_offset = u32_at(bytes, at::DEVBLOCK_STRING_OFFSET) as usize;
    assert_eq!(crc32(&before[..dev_offset]), script.checksum, "{name}: file checksum");

    script
}

#[test]
fn corpus_reads_back_and_writes_again() {
    let mut files: Vec<_> = std::fs::read_dir(corpus())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();

    files.retain(|f| f.ends_with(".gsc"));
    files.sort();
    assert!(files.len() >= 8, "{files:?}");

    for file in files {
        let source = read(&file).unwrap();
        for dev in [true, false] {
            verify(&build(&source, dev), &file);
        }
    }
}

#[test]
fn an_anim_reference_count_past_the_file_is_refused() {
    let whole = build(&read("hashes.gsc").unwrap(), true);
    for (count, table) in [
        (at::ANIMTREE_USE_COUNT, at::ANIMTREE_USE_OFFSET),
        (at::ANIMTREE_COUNT, at::ANIMTREE_OFFSET),
    ] {
        assert_ne!(whole[count], 0);

        let refs = u32_at(&whole, table) as usize;
        let mut bytes = whole.clone();
        bytes[refs..refs + 4].fill(0xff);
        assert!(decode(&bytes).is_err_and(|e| e.starts_with("read past the end")));
    }
}

#[test]
fn windows_line_ends_change_nothing() {
    for file in ["basic.gsc", "hashes.gsc", "prepro.gsc", "dev.gsc"] {
        let source = read(file).unwrap().replace("\r\n", "\n");
        let crlf = source.replace('\n', "\r\n");
        assert_eq!(build(&source, true), build(&crlf, true), "{file}");
    }
}

#[test]
fn a_bare_function_lays_out_as_acts_writes_it() {
    let b = build("main() {}", true);
    assert_eq!(b.len(), 0xFC);
    assert_eq!(u32_at(&b, at::EXPORT_OFFSET), 0x60);
    assert_eq!(u32_at(&b, at::CSEG_OFFSET), 0x60 + 2 * EXPORT_SIZE as u32);
    assert_eq!(u32_at(&b, at::CSEG_SIZE), 0xDA - 0xB0);
    assert_eq!(&b[0xB8..0xC2], &[0x39, 0x69, 0x38, 0xFF, 0xFF, 0xFF, 0xFF, 0x2f, 0x7b, 0x63]);
    assert_eq!(&b[0xD8..0xDA], &[0x39, 0x63]);
    assert_eq!(u32_at(&b, at::STRING_TABLE), 0xF0);
    assert_eq!(&b[0xF0..0xFC], &[0xDA, 0, 0, 0, 1, 0, 0, 0, 0xBB, 0, 0, 0]);

    for off in [
        at::ANIMTREE_USE_OFFSET,
        at::ANIMTREE_OFFSET,
        at::IMPORT_TABLE,
        at::DEVBLOCK_STRING_OFFSET,
        at::SIZE1,
    ] {
        assert_eq!(u32_at(&b, off), 0xFC, "{off:#x}");
    }

    assert_eq!(u32_at(&b, at::INCLUDE_TABLE), 0);
    assert_eq!(&b[0x60..0x68], &hash::field("$notif_checkum").to_le_bytes());
    assert_eq!(u32_at(&b, 0x60 + 32), 0xB8);
    assert_eq!(b[0x60 + 37], 0x15);
    assert_eq!(&b[0x88..0x90], &hash::jup_scr(b"main").to_le_bytes());
    assert_eq!(&b[0x88 + 24..0x88 + 32], &(crc32(&[0x39, 0x63]) as u64).to_le_bytes());
    assert_eq!(u32_at(&b, 0x88 + 32), 0xD8);
    assert_eq!(b[0x88 + 36..0x88 + 40], [0, 0, 0, 0]);
}

fn body(source: &str) -> Vec<u8> {
    let b = build(source, true);
    let script = verify(&b, source);
    let f = script.functions.iter().find(|f| f.export.name == hash::field("f")).expect("f");
    let locals = |op: Op| {
        matches!(
            op,
            Op::CheckClearParams | Op::SafeCreateLocalVariables | Op::IwRegisterMultipleVariables
        )
    };

    let skip = f.insts.iter().take_while(|i| locals(i.op)).count();
    let start = f.insts[skip].at;

    b[start..f.end].to_vec()
}

#[test]
fn opcodes_and_operands_are_acts_8b_ones() {
    assert_eq!(body("f() { x = 5; }"), [0x57, 5, 0xa2, 0, 0x63]);
    assert_eq!(body("f() { x = -300; }"), [0x4b, 0x2c, 0x01, 0xa2, 0, 0x63]);
    assert_eq!(body("f() { x = 1.5; }"), [0x3b, 0, 0, 0xc0, 0x3f, 0xa2, 0, 0x63]);

    let calls = body("f() { g(1); self g(); thread g(); } g(a) {}");
    assert_eq!(
        calls,
        [
            0x69, 0x57, 1, 0x90, 0, 1, 2, 3, 0x76, 0x69, 0x3e, 0x89, 0, 1, 2, 3, 0x76, 0x69, 0x3a, 0, 1, 2, 3, 0, 0x76, 0x63,
        ]
    );

    assert_eq!(
        body("f() { iprintln(1); self iprintln(); }"),
        [0x69, 0x57, 1, 0x92, 1, 0, 1, 0x76, 0x69, 0x3e, 0x4f, 0, 0, 1, 0x76, 0x63]
    );

    assert_eq!(body("f(a) { x = !a; }")[2], 0x1a);
    assert_eq!(body("f(a) { if (a) a = 1; }"), [0x0f, 0, 0x25, 4, 0, 0x57, 1, 0xa2, 0, 0x63]);
}

#[test]
fn imports_name_what_each_call_is() {
    let b = build(
        "f() { g(1); self g(); thread g(); iprintln(1); self iprintln(); x = &g; /# println(); #/ } g(a) {}",
        true,
    );

    let script = verify(&b, "imports");
    let g = hash::field("g");
    let mut flags: Vec<(u64, u8, u8)> = script.imports.iter().map(|i| (i.name, i.flags, i.params)).collect();
    flags.sort();

    let mut want = vec![
        (g, 0x04, 1),
        (g, 0x07, 0),
        (g, 0x02, 0),
        (g, 0x05, 0),
        (hash::field("iprintln"), 0x08, 1),
        (hash::field("iprintln"), 0x09, 0),
        (hash::field("println"), 0x18, 0),
    ];

    want.sort();
    assert_eq!(flags, want);
    assert!(script.imports.iter().all(|i| i.ns == 0));
}

#[test]
fn a_path_is_named_by_a_call_and_a_pointer_alike() {
    let source = "f() { x = &scripts\\util::g; scripts\\util::g(); x = &namespace_12ab\\::g; x = &util::g; }";
    let script = verify(&build(source, true), "paths");
    let mut flags: Vec<(u64, u8)> = script.imports.iter().map(|i| (i.ns, i.flags)).collect();
    flags.sort();

    let path = hash::field("scripts\\util");
    let mut want = vec![(path, 0x24), (path, 0x25), (0x12ab, 0x25), (hash::field("util"), 0x05)];
    want.sort();
    assert_eq!(flags, want);
    assert_eq!(script.includes, [hash::path("scripts\\util.gsc")]);

    for vm in [&BO6, &BO6_V1, &BO7] {
        let e = super::build_for(vm, "f() { x = &scripts\\util::g; }", "x.gsc", true, &read, false).unwrap_err();
        assert_eq!((e.pos.line, e.pos.col), (1, 11));
        assert_eq!(e.said, "a path names no namespace on this vm");
    }
}

fn patched(source: &str, from: Op, code: impl FnOnce(&dyn Fn(Op) -> u8) -> Vec<u8>) -> String {
    patched_for(&BO7, source, from, code)
}

fn patched_for(vm: &'static Vm, source: &str, from: Op, code: impl FnOnce(&dyn Fn(Op) -> u8) -> Vec<u8>) -> String {
    let mut bytes = super::build_for(vm, source, "x.gsc", true, &read, false).unwrap();
    let script = decode(&bytes).unwrap();
    let f = script.functions.iter().find(|f| f.export.name == 0xf).unwrap();
    let start = f.insts.iter().find(|i| i.op == from).unwrap().at;
    let new = code(&|op| vm.table().byte(op).unwrap());
    assert!(start + new.len() <= f.end);

    bytes[start..start + new.len()].copy_from_slice(&new);

    super::decompile::decompile(&bytes, Heard::default()).unwrap()
}

#[test]
fn a_jump_on_defined_is_an_if_not_defined() {
    let source = "function_f(var_a) { var_b = 2; if (var_a) { var_b = 1; } return var_b; }";
    let text = patched(source, Op::JumpOnFalse, |byte| vec![byte(Op::JumpOnDefined)]);
    assert!(
        text.contains("    if ( !isdefined( var_a ) )\n    {\n        var_b = 1;\n    }\n"),
        "{text}"
    );
}

#[test]
fn three_locals_read_at_once_are_three_values() {
    let source = "function_f(var_a, var_b, var_c) { return function_d(var_a, var_b, var_c); }";
    let text = patched(source, Op::EvalLocalVariableCached, |byte| {
        let (three, one) = (byte(Op::T10EvalLocalVariableCachedTriple), byte(Op::EvalLocalVariableCached));

        vec![three, 0, 1, 2, one, 0]
    });

    assert!(text.contains("return function_d( var_c, var_a, var_b, var_c );"), "{text}");
}

#[test]
fn what_follows_a_switch_whose_cases_all_return_is_kept() {
    let source = format!("function_f(var_a) {{ {} }}", "var_a = 1; ".repeat(16));
    let text = patched(&source, Op::GetByte, |byte| {
        let mut code = vec![byte(Op::EvalLocalVariableCached), 0, byte(Op::IwSwitch), 4, 0, 0, 0];
        code.extend([byte(Op::GetByte), 7, byte(Op::Return), byte(Op::IwEndSwitch), 2, 0]);

        for (value, back) in [(5u64, -14i32), (6, -26)] {
            code.extend(value.to_le_bytes());
            code.extend(&back.to_le_bytes()[..3]);
            code.push(1);
        }

        code.extend([byte(Op::GetByte), 9, byte(Op::Return)]);

        code
    });

    let cases = "        case 5:\n        case 6:\n            return 7;\n            break;\n";
    let want = format!("    switch ( var_a )\n    {{\n{cases}    }}\n\n    return 9;\n}}\n");
    assert!(text.contains(&want), "{text}");
}

#[test]
fn a_value_the_file_never_pushes_is_marked_and_compiles() {
    let source = format!("function_f(var_a) {{ {} }}", "var_b = 1; ".repeat(8));
    let text = patched(&source, Op::GetByte, |byte| {
        let (value, set) = (byte(Op::EvalLocalVariableCached), byte(Op::SetLocalVariableCached));
        let mut code = vec![value, 1, byte(Op::JumpOnTrue), 3, 0, byte(Op::Jump), 2, 0, value, 1, set, 0];
        code.extend([value, 1, byte(Op::CastFieldObject), set, 0]);
        code.extend([byte(Op::End); 3]);

        code
    });

    for line in [
        "    var_b = var_a ? var_a : undefined /* no value in the file */;\n",
        "    var_b = undefined /* no value in the file */;\n",
    ] {
        assert!(text.contains(line), "no {line:?} in\n{text}");
    }

    super::build_for(&BO7, &text, "x.gsc", true, &read, false).unwrap();
}

#[test]
fn a_field_read_with_no_object_is_read_from_the_call_before_it() {
    let source = format!("function_f(var_a) {{ {} }}", "var_b = 1; ".repeat(8));
    let text = patched(&source, Op::GetByte, |byte| {
        let mut code = vec![byte(Op::PreScriptCall), byte(Op::EvalLocalVariableCached), 1];
        code.extend([byte(Op::ScriptFunctionCallPointer), byte(Op::EvalFieldVariable)]);
        code.extend(0xabcu64.to_le_bytes());
        code.extend([byte(Op::SetLocalVariableCached), 0, byte(Op::End)]);

        code
    });

    assert!(text.contains("    var_b = [[ var_a ]]().var_abc;\n"), "{text}");
}

#[test]
fn a_local_read_before_it_is_set_starts_undefined() {
    let source = "function_f(var_a) { var_b = 1; }";
    let text = patched(source, Op::GetByte, |byte| {
        vec![byte(Op::EvalLocalVariableCached), 0, byte(Op::Return), byte(Op::End)]
    });

    assert!(text.contains("    var_b = undefined;\n    return var_b;\n"), "{text}");
}

#[test]
fn a_default_reads_only_the_parameters_before_it() {
    let source = "function_f(var_a = 1, var_b = 2) { return var_a; }";
    let kept = patched(source, Op::GetByte, |byte| vec![byte(Op::GetByte), 3]);
    assert!(kept.contains("function function_f( var_a = 3, var_b = 2 )\n"), "{kept}");

    let text = patched(source, Op::GetByte, |byte| vec![byte(Op::EvalLocalVariableCached), 0]);
    let body = "function function_f( var_a, var_b )\n{\n    if ( !isdefined( var_a ) )\n    {\n        var_a = var_b;\n    }\n";
    assert!(text.contains(body), "{text}");

    super::build_for(&BO7, &text, "x.gsc", true, &read, false).unwrap();
}

#[test]
fn a_loop_over_an_array_the_game_clears_after_is_a_foreach() {
    let walk = "__a1 = var_a; __k0 = getfirstarraykey(__a1); while (isdefined(__k0)) { var_b = __a1[__k0]; var_c = var_b; __k0 = getnextarraykey(__a1, __k0); }";
    let source = format!("function_f(var_a) {{ {walk} __k0 = undefined; __a1 = undefined; }}");
    let text = patched_for(&MWIII, &source, Op::GetUndefined, |byte| {
        let (clear, end) = (byte(Op::IwClearFieldVariableRef), byte(Op::End));

        vec![clear, 2, clear, 3, end, end]
    });

    assert!(
        text.contains("    foreach ( var_b in var_a )\n    {\n        var_c = var_b;\n    }\n}\n"),
        "{text}"
    );
}

#[test]
fn a_long_number_kept_without_its_sign_is_negative() {
    let source = "function_f(var_a) { var_b = 4294967296; }";
    let text = patched_for(&MW4, source, Op::GetLongInteger, |byte| {
        let mut code = vec![byte(Op::NegUnsignedLongInteger)];
        code.extend(4_294_967_301u64.to_le_bytes());

        code
    });

    assert!(text.contains("    var_b = -4294967301;\n"), "{text}");
}

#[test]
fn a_waittillmatch_is_its_opcode_and_not_a_call() {
    assert_eq!(
        body("f(a, b) { self waittillmatch(a, b); }"),
        [0x0f, 0, 0x0f, 1, 0x3e, 0x8d, 1, 0xa0, 0x5e, 0x63]
    );
}

#[test]
fn a_call_with_flat_args_is_marked_for_black_ops_7_and_the_mark_is_no_path() {
    let given = "function_f(...) { namespace_c::function_d(flat_args(vararg, varargcount)); }";
    let shared = "function_d(...) {} function_f(...) { function_d(1); function_d(flat_args(vararg, varargcount)); }";
    let build = |vm, source: &str| super::build_for(vm, source, "x.gsc", true, &read, false).unwrap();
    let marks = |vm, source: &str| -> Vec<(u8, usize)> {
        let script = decode(&build(vm, source)).unwrap();

        script.imports.iter().map(|imp| (imp.flags, imp.refs.len())).collect()
    };

    assert_eq!(marks(&BO7, given), [(0x24, 1)]);
    assert_eq!(marks(&BO7, shared), [(0x04, 2)]);
    assert_eq!(marks(&BO6, given), [(0x04, 1)]);

    let bytes = build(&BO7, given);
    let text = super::decompile::decompile(&bytes, Heard::default()).unwrap();
    assert!(
        text.contains("    namespace_c::function_d( flat_args( vararg, varargcount ) );\n"),
        "{text}"
    );
}
