use std::path::PathBuf;

use super::disassembler::{Script, decode};
use super::hash::{self, crc32};
use super::object::{EXPORT_SIZE, at};
use super::vm::MWIII;

const HEADER: usize = 0x60;
const MAGIC: u64 = 0xa0d4353478b;
use super::opcode::{Op, Operand, table};

fn corpus() -> PathBuf
{
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/corpus_jup")
}

fn read(file: &str) -> Option<String>
{
    std::fs::read_to_string(corpus().join(file)).ok()
}

fn build(source: &str, dev: bool) -> Vec<u8>
{
    match super::build_for(&MWIII, source, "custom_scripts/test.gsc", dev, &read, false)
    {
        Ok(bytes) => bytes,
        Err(e) => panic!("{}:{}: {}", e.pos.line, e.pos.col, e.said),
    }
}

fn u32_at(b: &[u8], at: usize) -> u32
{
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

fn op_at(b: &[u8], at: usize) -> Option<Op>
{
    b.get(at).and_then(|&c| table().op(c))
}

fn verify(bytes: &[u8], name: &str) -> Script
{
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
    for f in &script.functions
    {
        let start = f.export.address as usize;
        assert_eq!(start % 16, 8, "{name}: function at {start:#x}");
        assert!(start >= expected + 8 && start - expected < 24, "{name}: gap before {start:#x}");
        assert!(bytes[expected..start].iter().all(|&c| c == 0));
        let mut again = Vec::new();
        for inst in &f.insts
        {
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
        for inst in f.insts.iter().filter(|i| i.op.operand() == Operand::Jump)
        {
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

    for &loc in script.strings.keys()
    {
        assert!(
            matches!(op_at(bytes, loc as usize - 1), Some(Op::GetString | Op::IwGetIString)),
            "{name}: string ref {loc:#x}"
        );
    }
    for &loc in &script.dev_strings
    {
        assert!(
            matches!(op_at(bytes, loc as usize - 1), Some(Op::GetString | Op::IwGetIString)),
            "{name}: dev string ref {loc:#x}"
        );
    }
    for imp in &script.imports
    {
        for &loc in &imp.refs
        {
            let loc = loc as usize;
            let ok = match (op_at(bytes, loc - 1), op_at(bytes, loc.wrapping_sub(2)))
            {
                (Some(op), _) if matches!(op.operand(), Operand::Far | Operand::FarParams) => true,
                (_, Some(Op::CallBuiltinFunction | Op::CallBuiltinMethod)) => imp.flags & 0xF == 8 || imp.flags & 0xF == 9,
                _ => false,
            };
            assert!(ok, "{name}: import ref {loc:#x} flags {:#x}", imp.flags);
        }
    }
    for &loc in script.trees.keys()
    {
        assert_eq!(op_at(bytes, loc as usize - 1), Some(Op::IwGetAnimationTree), "{name}: tree ref");
    }
    for &loc in script.anims.keys()
    {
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
    for _ in 0..u16::from_le_bytes([bytes[at::STRING_COUNT], bytes[at::STRING_COUNT + 1]])
    {
        let n = bytes[p + 4] as usize;
        let refs: Vec<u32> = (0..n).map(|j| u32_at(bytes, p + 8 + 4 * j)).collect();
        if refs.contains(&(get.at as u32 + 1))
        {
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
fn corpus_reads_back_and_writes_again()
{
    let mut files: Vec<_> = std::fs::read_dir(corpus())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    files.retain(|f| f.ends_with(".gsc"));
    files.sort();
    assert!(files.len() >= 8, "{files:?}");
    for file in files
    {
        let source = read(&file).unwrap();
        for dev in [true, false]
        {
            verify(&build(&source, dev), &file);
        }
    }
}

#[test]
fn an_anim_reference_count_past_the_file_is_refused()
{
    let whole = build(&read("hashes.gsc").unwrap(), true);
    for (count, table) in [
        (at::ANIMTREE_USE_COUNT, at::ANIMTREE_USE_OFFSET),
        (at::ANIMTREE_COUNT, at::ANIMTREE_OFFSET),
    ]
    {
        assert_ne!(whole[count], 0);
        let refs = u32_at(&whole, table) as usize;
        let mut bytes = whole.clone();
        bytes[refs..refs + 4].fill(0xff);
        assert!(decode(&bytes).is_err_and(|e| e.starts_with("read past the end")));
    }
}

#[test]
fn windows_line_ends_change_nothing()
{
    for file in ["basic.gsc", "hashes.gsc", "prepro.gsc", "dev.gsc"]
    {
        let source = read(file).unwrap().replace("\r\n", "\n");
        let crlf = source.replace('\n', "\r\n");
        assert_eq!(build(&source, true), build(&crlf, true), "{file}");
    }
}

#[test]
fn a_bare_function_lays_out_as_acts_writes_it()
{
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
    ]
    {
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

fn body(source: &str) -> Vec<u8>
{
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
fn opcodes_and_operands_are_acts_8b_ones()
{
    assert_eq!(body("f() { x = 5; }"), [0x57, 5, 0xa2, 0, 0x63]);
    assert_eq!(body("f() { x = -300; }"), [0x4b, 0x2c, 0x01, 0xa2, 0, 0x63]);
    assert_eq!(body("f() { x = 1.5; }"), [0x3b, 0, 0, 0xc0, 0x3f, 0xa2, 0, 0x63]);
    let calls = body("f() { g(1); self g(); thread g(); } g(a) {}");
    assert_eq!(
        calls,
        [
            0x69, 0x57, 1, 0x90, 0, 1, 2, 3, 0x76, 0x69, 0x3e, 0x89, 0, 1, 2, 3, 0x76, 0x69, 0x3a, 0, 0, 1, 2, 3, 0x76, 0x63,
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
fn imports_name_what_each_call_is()
{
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
