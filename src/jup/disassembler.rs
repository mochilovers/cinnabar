use std::fmt::{self, Write as _};
use std::ops::Range;
use std::rc::Rc;

use crc32fast::hash as crc32;

use crate::acts::node::Names;
use crate::bytes::Reader;
use crate::encoding::{encrypted, write_encstr};
use crate::names::Heard;
use crate::{Assembly, Compiled, FxMap, Instruction, Routine};

use super::object::{EXPORT_SIZE, IMPORT_SIZE, at, export_at, moved};
use super::opcode::{self, Op, Operand};
use super::vm::{self, Layout, Vm};

pub type Shared = Rc<[u8]>;

pub type Refs = Range<usize>;

pub struct Export {
    pub name: u64,
    pub ns: u64,
    pub file_ns: u64,
    pub checksum: u64,
    pub address: u32,
    pub params: u8,
    pub flags: u8,
}

impl Export {
    pub fn autoexec(&self) -> bool {
        self.flags & 1 != 0
    }
}

pub struct Import {
    pub name: u64,
    pub ns: u64,
    pub params: u8,
    pub flags: u8,
    pub refs: Refs,
}

impl Import {
    pub fn builtin(&self) -> bool {
        self.flags & 0x8 != 0
    }
}

pub enum OperandBytes {
    Inline([u8; 16], u8),
    Heap(Vec<u8>),
}

impl std::ops::Deref for OperandBytes {
    type Target = [u8];

    #[inline]
    fn deref(&self) -> &[u8] {
        match self {
            OperandBytes::Inline(buf, len) => &buf[..*len as usize],
            OperandBytes::Heap(v) => v.as_slice(),
        }
    }
}

impl OperandBytes {
    #[inline]
    fn from_slice(s: &[u8]) -> Self {
        if s.len() <= 16 {
            let mut buf = [0u8; 16];
            buf[..s.len()].copy_from_slice(s);

            OperandBytes::Inline(buf, s.len() as u8)
        } else {
            OperandBytes::Heap(s.to_vec())
        }
    }
}

pub struct Inst {
    pub at: usize,
    pub op: Op,
    pub operand: OperandBytes,
}

pub struct Function {
    pub export: Export,
    pub insts: Vec<Inst>,
    pub end: usize,
}

pub struct Script {
    pub vm: &'static Vm,
    pub name: u64,
    pub checksum: u32,
    pub size: u32,
    pub includes: Vec<u64>,
    pub functions: Vec<Function>,
    pub strings: FxMap<u32, Shared>,
    pub dev_strings: Vec<u32>,
    pub imports: Vec<Import>,
    pub trees: FxMap<u32, Shared>,
    pub anims: FxMap<u32, (Shared, Shared)>,
    pub cseg: (usize, usize),
    pub pool_end: usize,
    pub tables: Tables,
    pub refs: Vec<u32>,
}

const IMPORT_FULL_NAMESPACE: u8 = 0x20;

impl Script {
    pub fn by_path(&self, import: &Import) -> bool {
        self.vm.layout == Layout::Jup && import.flags & IMPORT_FULL_NAMESPACE != 0
    }
}

pub fn owners(script: &Script) -> impl Fn(u32) -> Option<usize> + '_ {
    let mut furthest = 0usize;
    let ends: Vec<usize> = script
        .functions
        .iter()
        .map(|f| {
            furthest = furthest.max(f.end.max(f.export.address as usize + 1));

            furthest
        })
        .collect();

    move |at: u32| {
        let first = ends.partition_point(|&end| end <= at as usize);
        let f = script.functions.get(first)?;

        (f.export.address <= at).then_some(first)
    }
}

#[derive(Default)]
pub struct Tables {
    pub strings: Vec<(Shared, Refs)>,
    pub dev: Vec<Refs>,
    pub trees: Vec<(Shared, Refs)>,
    pub anims: Vec<(Shared, Shared, Refs)>,
    pub names: Vec<(u32, Shared)>,
}

fn operand_len(vm: &Vm, r: Reader, op: Op, at: usize) -> Result<usize, String> {
    let flag = usize::from(vm.param_flags && op == Op::SafeCreateLocalVariables);

    Ok(match vm.operand(op) {
        Operand::None => 0,
        Operand::U8 => 1,
        Operand::U16 | Operand::Jump => 2,
        Operand::U32 | Operand::F32 | Operand::Far => 4,
        Operand::U64 => 8,
        Operand::Vector => 12,
        Operand::FarParams => 5,
        Operand::Builtin => 3,
        Operand::Params => 1,
        Operand::Bytes(n) => n as usize,
        Operand::Hashes => 1 + (8 + flag) * r.u8(at + 1)? as usize,
        Operand::Switch => 4,
        Operand::Cases => 2 + opcode::CASE * r.count(at + 1)?,
    })
}

pub fn decode(bytes: &[u8]) -> Result<Script, String> {
    let r = Reader { bytes };
    let vm = vm::of_bytes(bytes)
        .ok_or("not an mwiii, black ops 6, black ops 7 or mw4 script (magic 0xa0d4353478a, 0xa0d4353478b, 0xa0d43534714, 0xa0d4353471a, 0xa0d4353471b, 0xa0d4353471c)")?;

    if bytes.len() < vm.header() {
        return Err(format!("a {} header is {:#x} bytes", vm.name, vm.header()));
    }

    let (string_count_at, checksum_at, string_table_at) = moved(vm.layout);
    let (crc_at, address_at, params_at, flags_at) = export_at(vm.layout);

    let inc_count = r.count(at::INCLUDES_COUNT)?;
    let mut includes = Vec::with_capacity(inc_count);
    let inc_table = r.off(at::INCLUDE_TABLE)?;
    for i in 0..inc_count {
        includes.push(r.u64(inc_table + 8 * i)?);
    }

    let exp_count = r.count(at::EXPORT_COUNT)?;
    let mut exports = Vec::with_capacity(exp_count);
    let exp_table = r.off(at::EXPORT_OFFSET)?;
    for i in 0..exp_count {
        let e = exp_table + EXPORT_SIZE * i;
        exports.push(Export {
            name: r.u64(e)?,
            ns: r.u64(e + 8)?,
            file_ns: r.u64(e + 16)?,
            checksum: match vm.layout {
                Layout::Jup => r.u64(e + crc_at)?,
                Layout::T10 | Layout::T9 => r.u32(e + crc_at)? as u64,
            },
            address: r.u32(e + address_at)?,
            params: r.u8(e + params_at)?,
            flags: r.u8(e + flags_at)?,
        });
    }

    let mut tables = Tables::default();
    let mut refs = Vec::new();
    let str_count = r.count(string_count_at)?;
    let mut strings = FxMap::with_capacity_and_hasher(str_count * 2, Default::default());
    tables.strings.reserve(str_count);

    let mut at_ = r.off(string_table_at)?;
    for _ in 0..str_count {
        let text: Shared = r.cstr(r.off(at_)?)?.into();
        let n = r.u8(at_ + 4)? as usize;
        let from = refs.len();
        for j in 0..n {
            let loc = r.u32(at_ + 8 + 4 * j)?;
            refs.push(loc);
            strings.insert(loc, text.clone());
        }

        tables.strings.push((text, from..refs.len()));
        at_ += 8 + 4 * n;
    }

    let names_from = at_;
    let mut dev_strings = Vec::new();
    let mut at_ = r.off(at::DEVBLOCK_STRING_OFFSET)?;
    for _ in 0..r.count(at::DEVBLOCK_STRING_COUNT)? {
        let n = r.u8(at_ + 4)? as usize;
        let from = refs.len();
        for j in 0..n {
            let loc = r.u32(at_ + 8 + 4 * j)?;
            dev_strings.push(loc);
            refs.push(loc);
        }

        tables.dev.push(from..refs.len());
        at_ += 8 + 4 * n;
    }

    let mut trees = FxMap::default();
    let mut at_ = r.off(at::ANIMTREE_USE_OFFSET)?;
    let names_to = at_;
    for _ in 0..r.count(at::ANIMTREE_USE_COUNT)? {
        let n = r.u32(at_)? as usize;
        let name: Shared = r.cstr(r.off(at_ + 4)?)?.into();
        let from = refs.len();
        refs.extend(r.u32s(at_ + 8, n)?);

        for &loc in &refs[from..] {
            trees.insert(loc, name.clone());
        }

        tables.trees.push((name, from..refs.len()));
        at_ += 8 + 4 * n;
    }

    let mut anims = FxMap::default();
    let mut at_ = r.off(at::ANIMTREE_OFFSET)?;
    for _ in 0..r.count(at::ANIMTREE_COUNT)? {
        let n = r.u32(at_)? as usize;
        let tree: Shared = r.cstr(r.off(at_ + 4)?)?.into();
        let anim: Shared = r.cstr(r.off(at_ + 8)?)?.into();
        let from = refs.len();
        refs.extend(r.u32s(at_ + 12, n)?);

        for &loc in &refs[from..] {
            anims.insert(loc, (tree.clone(), anim.clone()));
        }

        tables.anims.push((tree, anim, from..refs.len()));
        at_ += 12 + 4 * n;
    }

    let mut p = names_from;
    while p < names_to && p < bytes.len() {
        let text = r.cstr(p)?;
        tables.names.push((p as u32, text.into()));
        p += text.len() + 1;
    }

    let imp_count = r.count(at::IMPORTS_COUNT)?;
    let mut imports = Vec::with_capacity(imp_count);
    let mut at_ = r.off(at::IMPORT_TABLE)?;
    for _ in 0..imp_count {
        let n = r.count(at_ + 16)?;
        let from = refs.len();
        for j in 0..n {
            refs.push(r.u32(at_ + IMPORT_SIZE + 4 * j)?);
        }

        imports.push(Import {
            name: r.u64(at_)?,
            ns: r.u64(at_ + 8)?,
            params: r.u8(at_ + 18)?,
            flags: r.u8(at_ + 19)?,
            refs: from..refs.len(),
        });

        at_ += IMPORT_SIZE + 4 * n;
    }

    let cseg = (r.off(at::CSEG_OFFSET)?, r.off(at::CSEG_SIZE)?);
    let cseg_end = cseg.0 + cseg.1;
    let mut order: Vec<usize> = (0..exports.len()).collect();
    order.sort_by_key(|&i| exports[i].address);

    let starts: Vec<usize> = order.iter().map(|&i| exports[i].address as usize).collect();
    let mut functions = Vec::with_capacity(exports.len());
    let mut exports: Vec<Option<Export>> = exports.into_iter().map(Some).collect();
    let table = vm.table();
    for (n, &i) in order.iter().enumerate() {
        let start = starts[n];
        let region = starts.get(n + 1).copied().unwrap_or(cseg_end);
        let checksum = exports[i].as_ref().map_or(0, |e| e.checksum as u32);
        let held = region.min(bytes.len()).saturating_sub(start);
        let mut insts = Vec::with_capacity((held / 3).max(4));
        let mut p = start;
        while p < region {
            let b = r.u8(p)?;
            let op = table.op(b).ok_or_else(|| format!("unknown opcode {b:#04x} at {p:#x}"))?;
            let len = operand_len(vm, r, op, p)?;
            let operand = OperandBytes::from_slice(r.take(p + 1, len)?);
            insts.push(Inst { at: p, op, operand });
            p += 1 + len;

            if op == Op::End && ends_here(bytes, start, p, region, checksum) {
                break;
            }
        }

        let export = exports[i].take().ok_or("an export read twice")?;
        functions.push(Function { export, insts, end: p });
    }

    Ok(Script {
        vm,
        name: r.u64(at::NAME)?,
        checksum: r.u32(checksum_at)?,
        size: r.u32(at::SIZE1)?,
        includes,
        functions,
        strings,
        dev_strings,
        imports,
        trees,
        anims,
        cseg,
        pool_end: inc_table.min(exp_table),
        tables,
        refs,
    })
}

fn ends_here(bytes: &[u8], start: usize, end: usize, next: usize, checksum: u32) -> bool {
    let Some(rest) = bytes.get(end..next) else { return false };

    rest.iter().all(|&c| c == 0) || (rest.len() < 24 && bytes.get(start..end).is_some_and(|code| crc32(code) == checksum))
}

fn shown(text: &[u8]) -> impl fmt::Display {
    fmt::from_fn(|f| match encrypted(text) {
        true => write_encstr(f, text),
        false => write!(f, "{}", String::from_utf8_lossy(text).escape_debug()),
    })
}

fn linked(script: &Script) -> FxMap<u32, &Import> {
    let mut imports: FxMap<u32, &Import> = FxMap::default();
    for imp in &script.imports {
        for &at in &script.refs[imp.refs.clone()] {
            imports.insert(at, imp);
        }
    }

    imports
}

fn operands(script: &Script, inst: &Inst, imports: &FxMap<u32, &Import>, names: &Names, mut put: impl FnMut(fmt::Arguments)) {
    let o = &inst.operand;
    let u32_at = |i: usize| u32::from_le_bytes(o[i..i + 4].try_into().unwrap_or_default());
    let data = (inst.at + 1) as u32;
    let operand = script.vm.operand(inst.op);
    let import = |put: &mut dyn FnMut(fmt::Arguments), imp: &Import| {
        put(format_args!(
            "{}::{}",
            names.shown("namespace", imp.ns),
            names.shown("function", imp.name)
        ));

        put(format_args!("flags {:#04x}", imp.flags));
        put(format_args!("takes {}", imp.params));
    };

    match operand {
        Operand::None => {}
        Operand::U8 => put(format_args!("{}", o[0])),
        Operand::U16 => match imports.get(&data) {
            Some(imp) => import(&mut put, imp),
            None => put(format_args!("{}", u16::from_le_bytes([o[0], o[1]]))),
        },
        Operand::Jump => {
            let delta = i16::from_le_bytes([o[0], o[1]]) as i64;
            put(format_args!("{:06x}", inst.at as i64 + 3 + delta));
        }
        Operand::U32 => match (script.strings.get(&data), script.dev_strings.contains(&data)) {
            (Some(text), _) => put(format_args!("\"{}\"", shown(text))),
            (None, true) => put(format_args!("<dev string>")),
            (None, false) => put(format_args!("{:#x}", u32_at(0))),
        },
        Operand::F32 => put(format_args!("{}", f32::from_le_bytes([o[0], o[1], o[2], o[3]]))),
        Operand::U64 => match script.anims.get(&data) {
            Some((tree, anim)) => put(format_args!("%{}::{}", shown(tree), shown(anim))),
            None => put(format_args!("{:#x}", u64::from_le_bytes(o[..8].try_into().unwrap_or_default()))),
        },
        Operand::Vector => {
            let v: [f32; 3] = std::array::from_fn(|i| f32::from_le_bytes(o[4 * i..4 * i + 4].try_into().unwrap_or_default()));
            put(format_args!("({}, {}, {})", v[0], v[1], v[2]));
        }
        Operand::Far | Operand::FarParams | Operand::Builtin => {
            let link = match operand {
                Operand::Builtin => data + 1,
                _ => data,
            };

            match operand {
                Operand::Far => {}
                Operand::FarParams => put(format_args!("params {}", o[4])),
                _ => put(format_args!("params {}", o[0])),
            }

            match imports.get(&link) {
                Some(imp) => import(&mut put, imp),
                None => put(format_args!("<unlinked>")),
            }
        }
        Operand::Switch => {
            let delta = i32::from_le_bytes(o[..4].try_into().unwrap_or_default()) as i64;
            put(format_args!("table {:06x}", inst.at as i64 + 5 + delta));
        }
        Operand::Cases => put(format_args!("{} cases", u16::from_le_bytes([o[0], o[1]]))),
        Operand::Bytes(_) => o.iter().for_each(|b| put(format_args!("{b:02x}"))),
        Operand::Params => put(format_args!("params {}", o[0])),
        Operand::Hashes => {
            let flagged = script.vm.param_flags && inst.op == Op::SafeCreateLocalVariables;
            for c in o[1..].chunks(8 + usize::from(flagged)) {
                let name = names.shown("var", u64::from_le_bytes(c[..8].try_into().unwrap_or_default()));
                match c.get(8) {
                    Some(&flags) if flags != 0 => put(format_args!("{name}:{flags:#x}")),
                    _ => put(format_args!("{name}")),
                }
            }

            if o.len() == 1 {
                put(format_args!(""));
            }
        }
    }

    if inst.op == Op::IwGetAnimationTree
        && let Some(tree) = script.trees.get(&data)
    {
        put(format_args!("#animtree {}", shown(tree)));
    }
}

pub fn listing(bytes: &[u8], known: Heard) -> String {
    let script = match decode(bytes) {
        Ok(s) => s,
        Err(e) => return format!("// couldn't read the script: {e}\n"),
    };

    let names = Names::of(script.vm.ir, known);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// {} {}, checksum {:#010x}, {} bytes, code at {:#x} for {:#x}",
        script.vm.name,
        names.shown("script", script.name),
        script.checksum,
        script.size,
        script.cseg.0,
        script.cseg.1
    );

    for inc in &script.includes {
        let _ = writeln!(out, "#using {};", names.shown("script", *inc));
    }

    let imports = linked(&script);
    for f in &script.functions {
        let e = &f.export;
        let name = names.shown("function", e.name);
        let _ = writeln!(
            out,
            "\nsub:{name} {} file_{:x} params {} flags {:#04x} crc {:#010x} size {:#x}",
            names.shown("namespace", e.ns),
            e.file_ns,
            e.params,
            e.flags,
            e.checksum,
            f.end - e.address as usize
        );

        for inst in &f.insts {
            let _ = write!(out, "    {:06x} {}", inst.at, inst.op.name());
            operands(&script, inst, &imports, &names, |operand| {
                let _ = write!(out, " {operand}");
            });

            out.push('\n');
        }

        let _ = writeln!(out, "end:{name}");
    }

    out
}

pub fn assembly(compiled: &Compiled, known: Heard) -> Result<Assembly, String> {
    let script = decode(&compiled.bytecode)?;
    let names = Names::of(script.vm.ir, known);
    let imports = linked(&script);
    let places = crate::assembly::places(&compiled.devmap, 0);
    let mut text = String::new();
    let mut instruction = |inst: &Inst| {
        let (line, col) = places.get(&(inst.at as u32)).copied().unwrap_or_default();
        let mut shown = Vec::new();
        operands(&script, inst, &imports, &names, |operand| {
            text.clear();
            let _ = text.write_fmt(operand);
            shown.push(text.as_str().to_string());
        });

        Instruction {
            offset: inst.at as u32,
            size: 1 + inst.operand.len() as u32,
            opcode: compiled.bytecode[inst.at] as u16,
            name: inst.op.name(),
            line,
            col,
            operands: shown,
        }
    };

    let mut routines: Vec<Routine> = script
        .functions
        .iter()
        .map(|f| Routine {
            name: names.shown("function", f.export.name).to_string(),
            offset: f.export.address,
            size: f.end as u32 - f.export.address,
            instructions: f.insts.iter().map(&mut instruction).collect(),
        })
        .collect();

    routines.sort_by_key(|r| r.offset);

    Ok(Assembly { routines })
}
