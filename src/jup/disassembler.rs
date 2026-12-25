use std::fmt::Write as _;

use crate::FxMap;

use super::hash::crc32;
use super::object::{EXPORT_SIZE, IMPORT_SIZE, at, export_at, moved};
use super::opcode::{self, Op, Operand};
use super::vm::{self, Layout, Vm};

pub struct Export
{
    pub name: u64,
    pub ns: u64,
    pub file_ns: u64,
    pub checksum: u64,
    pub address: u32,
    pub params: u8,
    pub flags: u8,
}

pub struct Import
{
    pub name: u64,
    pub ns: u64,
    pub params: u8,
    pub flags: u8,
    pub refs: Vec<u32>,
}

pub enum OperandBytes
{
    Inline([u8; 16], u8),
    Heap(Vec<u8>),
}

impl std::ops::Deref for OperandBytes
{
    type Target = [u8];
    #[inline]
    fn deref(&self) -> &[u8]
    {
        match self
        {
            OperandBytes::Inline(buf, len) => &buf[..*len as usize],
            OperandBytes::Heap(v) => v.as_slice(),
        }
    }
}

impl OperandBytes
{
    #[inline]
    fn from_slice(s: &[u8]) -> Self
    {
        if s.len() <= 16
        {
            let mut buf = [0u8; 16];
            buf[..s.len()].copy_from_slice(s);
            OperandBytes::Inline(buf, s.len() as u8)
        }
        else
        {
            OperandBytes::Heap(s.to_vec())
        }
    }
}

pub struct Inst
{
    pub at: usize,
    pub op: Op,
    pub operand: OperandBytes,
}

pub struct Function
{
    pub export: Export,
    pub insts: Vec<Inst>,
    pub end: usize,
}

pub struct Script
{
    pub vm: &'static Vm,
    pub name: u64,
    pub checksum: u32,
    pub size: u32,
    pub includes: Vec<u64>,
    pub functions: Vec<Function>,
    pub strings: FxMap<u32, Vec<u8>>,
    pub dev_strings: Vec<u32>,
    pub imports: Vec<Import>,
    pub trees: FxMap<u32, Vec<u8>>,
    pub anims: FxMap<u32, (Vec<u8>, Vec<u8>)>,
    pub cseg: (usize, usize),
    pub tables: Tables,
}

#[derive(Default)]
pub struct Tables
{
    pub strings: Vec<(Vec<u8>, Vec<u32>)>,
    pub dev: Vec<Vec<u32>>,
    pub trees: Vec<(Vec<u8>, Vec<u32>)>,
    pub anims: Vec<(Vec<u8>, Vec<u8>, Vec<u32>)>,
    pub names: Vec<(u32, Vec<u8>)>,
}

struct Reader<'a>
{
    bytes: &'a [u8],
}

impl Reader<'_>
{
    fn u8(&self, at: usize) -> Result<u8, String>
    {
        self.bytes.get(at).copied().ok_or_else(|| format!("read past the end at {at:#x}"))
    }

    fn u16(&self, at: usize) -> Result<u16, String>
    {
        Ok(u16::from_le_bytes(self.take(at, 2)?.try_into().unwrap_or_default()))
    }

    fn u32(&self, at: usize) -> Result<u32, String>
    {
        Ok(u32::from_le_bytes(self.take(at, 4)?.try_into().unwrap_or_default()))
    }

    fn u64(&self, at: usize) -> Result<u64, String>
    {
        Ok(u64::from_le_bytes(self.take(at, 8)?.try_into().unwrap_or_default()))
    }

    fn take(&self, at: usize, n: usize) -> Result<&[u8], String>
    {
        self.bytes
            .get(at..at.saturating_add(n))
            .ok_or_else(|| format!("read past the end at {at:#x}"))
    }

    fn u32s(&self, at: usize, count: usize) -> Result<Vec<u32>, String>
    {
        let bytes = self.take(at, count.saturating_mul(4))?;
        Ok(bytes
            .chunks_exact(4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap_or_default()))
            .collect())
    }

    fn cstr(&self, at: usize) -> Result<Vec<u8>, String>
    {
        let rest = self.bytes.get(at..).ok_or_else(|| format!("string past the end at {at:#x}"))?;
        let end = rest
            .iter()
            .position(|&c| c == 0)
            .ok_or_else(|| format!("unterminated string at {at:#x}"))?;
        Ok(rest[..end].to_vec())
    }
}

fn operand_len(vm: &Vm, r: &Reader, op: Op, at: usize) -> Result<usize, String>
{
    let flag = usize::from(vm.param_flags && op == Op::SafeCreateLocalVariables);
    Ok(match vm.operand(op)
    {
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
        Operand::Cases => 2 + opcode::CASE * r.u16(at + 1)? as usize,
    })
}

pub fn decode(bytes: &[u8]) -> Result<Script, String>
{
    let r = Reader { bytes };
    let vm =
        vm::of_bytes(bytes).ok_or("not an mwiii, black ops 6 or black ops 7 script (magic 0xa0d4353478b, 0xa0d43534714, 0xa0d4353471a)")?;
    if bytes.len() < vm.header()
    {
        return Err(format!("a {} header is {:#x} bytes", vm.name, vm.header()));
    }
    let (string_count_at, checksum_at, string_table_at) = moved(vm.layout);
    let (crc_at, address_at, params_at, flags_at) = export_at(vm.layout);
    let count16 = |off: usize| r.u16(off).map(|v| v as usize);
    let off32 = |off: usize| r.u32(off).map(|v| v as usize);

    let inc_count = count16(at::INCLUDES_COUNT)?;
    let mut includes = Vec::with_capacity(inc_count);
    let inc_table = off32(at::INCLUDE_TABLE)?;
    for i in 0..inc_count
    {
        includes.push(r.u64(inc_table + 8 * i)?);
    }

    let exp_count = count16(at::EXPORT_COUNT)?;
    let mut exports = Vec::with_capacity(exp_count);
    let exp_table = off32(at::EXPORT_OFFSET)?;
    for i in 0..exp_count
    {
        let e = exp_table + EXPORT_SIZE * i;
        exports.push(Export {
            name: r.u64(e)?,
            ns: r.u64(e + 8)?,
            file_ns: r.u64(e + 16)?,
            checksum: match vm.layout
            {
                Layout::Jup => r.u64(e + crc_at)?,
                Layout::T10 => r.u32(e + crc_at)? as u64,
            },
            address: r.u32(e + address_at)?,
            params: r.u8(e + params_at)?,
            flags: r.u8(e + flags_at)?,
        });
    }

    let mut tables = Tables::default();
    let str_count = count16(string_count_at)?;
    let mut strings = FxMap::with_capacity_and_hasher(str_count * 2, Default::default());
    tables.strings.reserve(str_count);
    let mut at_ = off32(string_table_at)?;
    for _ in 0..str_count
    {
        let text = r.cstr(off32_at(&r, at_)?)?;
        let n = r.u8(at_ + 4)? as usize;
        let mut refs = Vec::with_capacity(n);
        for j in 0..n
        {
            let loc = r.u32(at_ + 8 + 4 * j)?;
            refs.push(loc);
            strings.insert(loc, text.clone());
        }
        tables.strings.push((text, refs));
        at_ += 8 + 4 * n;
    }
    let names_from = at_;
    let mut dev_strings = Vec::new();
    let mut at_ = off32(at::DEVBLOCK_STRING_OFFSET)?;
    for _ in 0..count16(at::DEVBLOCK_STRING_COUNT)?
    {
        let n = r.u8(at_ + 4)? as usize;
        let mut refs = Vec::with_capacity(n);
        for j in 0..n
        {
            let loc = r.u32(at_ + 8 + 4 * j)?;
            dev_strings.push(loc);
            refs.push(loc);
        }
        tables.dev.push(refs);
        at_ += 8 + 4 * n;
    }

    let mut trees = FxMap::default();
    let mut at_ = off32(at::ANIMTREE_USE_OFFSET)?;
    let names_to = at_;
    for _ in 0..count16(at::ANIMTREE_USE_COUNT)?
    {
        let n = r.u32(at_)? as usize;
        let name = r.cstr(off32_at(&r, at_ + 4)?)?;
        let refs = r.u32s(at_ + 8, n)?;
        for &loc in &refs
        {
            trees.insert(loc, name.clone());
        }
        tables.trees.push((name, refs));
        at_ += 8 + 4 * n;
    }
    let mut anims = FxMap::default();
    let mut at_ = off32(at::ANIMTREE_OFFSET)?;
    for _ in 0..count16(at::ANIMTREE_COUNT)?
    {
        let n = r.u32(at_)? as usize;
        let tree = r.cstr(off32_at(&r, at_ + 4)?)?;
        let anim = r.cstr(off32_at(&r, at_ + 8)?)?;
        let refs = r.u32s(at_ + 12, n)?;
        for &loc in &refs
        {
            anims.insert(loc, (tree.clone(), anim.clone()));
        }
        tables.anims.push((tree, anim, refs));
        at_ += 12 + 4 * n;
    }
    let mut p = names_from;
    while p < names_to && p < bytes.len()
    {
        let text = r.cstr(p)?;
        let len = text.len();
        tables.names.push((p as u32, text));
        p += len + 1;
    }

    let imp_count = count16(at::IMPORTS_COUNT)?;
    let mut imports = Vec::with_capacity(imp_count);
    let mut at_ = off32(at::IMPORT_TABLE)?;
    for _ in 0..imp_count
    {
        let n = r.u16(at_ + 16)? as usize;
        let mut refs = Vec::with_capacity(n);
        for j in 0..n
        {
            refs.push(r.u32(at_ + IMPORT_SIZE + 4 * j)?);
        }
        imports.push(Import {
            name: r.u64(at_)?,
            ns: r.u64(at_ + 8)?,
            params: r.u8(at_ + 18)?,
            flags: r.u8(at_ + 19)?,
            refs,
        });
        at_ += IMPORT_SIZE + 4 * n;
    }

    let cseg = (off32(at::CSEG_OFFSET)?, off32(at::CSEG_SIZE)?);
    let cseg_end = cseg.0 + cseg.1;
    let mut order: Vec<usize> = (0..exports.len()).collect();
    order.sort_by_key(|&i| exports[i].address);
    let starts: Vec<usize> = order.iter().map(|&i| exports[i].address as usize).collect();
    let mut functions = Vec::with_capacity(exports.len());
    let mut exports: Vec<Option<Export>> = exports.into_iter().map(Some).collect();
    let table = vm.table();
    for (n, &i) in order.iter().enumerate()
    {
        let start = starts[n];
        let region = starts.get(n + 1).copied().unwrap_or(cseg_end);
        let checksum = exports[i].as_ref().map_or(0, |e| e.checksum as u32);
        let held = region.min(bytes.len()).saturating_sub(start);
        let mut insts = Vec::with_capacity((held / 3).max(4));
        let mut p = start;
        while p < region
        {
            let b = r.u8(p)?;
            let op = table.op(b).ok_or_else(|| format!("unknown opcode {b:#04x} at {p:#x}"))?;
            let len = operand_len(vm, &r, op, p)?;
            let operand = OperandBytes::from_slice(r.take(p + 1, len)?);
            insts.push(Inst { at: p, op, operand });
            p += 1 + len;
            if op == Op::End && ends_here(bytes, start, p, region, checksum)
            {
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
        tables,
    })
}

fn ends_here(bytes: &[u8], start: usize, end: usize, next: usize, checksum: u32) -> bool
{
    let Some(rest) = bytes.get(end..next) else { return false };
    rest.iter().all(|&c| c == 0) || (rest.len() < 24 && bytes.get(start..end).is_some_and(|code| crc32(code) == checksum))
}

fn off32_at(r: &Reader, at: usize) -> Result<usize, String>
{
    r.u32(at).map(|v| v as usize)
}

fn shown(text: &[u8]) -> String
{
    String::from_utf8_lossy(text).escape_debug().to_string()
}

pub fn listing(bytes: &[u8]) -> String
{
    let script = match decode(bytes)
    {
        Ok(s) => s,
        Err(e) => return format!("// couldn't read the script: {e}\n"),
    };
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// {} script_{:x}, checksum {:#010x}, {} bytes, code at {:#x} for {:#x}",
        script.vm.name, script.name, script.checksum, script.size, script.cseg.0, script.cseg.1
    );
    for inc in &script.includes
    {
        let _ = writeln!(out, "#using script_{inc:x};");
    }
    let mut imports: FxMap<u32, &Import> = FxMap::default();
    for imp in &script.imports
    {
        for &at in &imp.refs
        {
            imports.insert(at, imp);
        }
    }
    for f in &script.functions
    {
        let e = &f.export;
        let _ = writeln!(
            out,
            "\nsub:function_{:x} namespace_{:x} file_{:x} params {} flags {:#04x} crc {:#010x} size {:#x}",
            e.name,
            e.ns,
            e.file_ns,
            e.params,
            e.flags,
            e.checksum,
            f.end - e.address as usize
        );
        for inst in &f.insts
        {
            let mut line = format!("    {:06x} {}", inst.at, inst.op.name());
            let o = &inst.operand;
            let u32_at = |i: usize| u32::from_le_bytes(o[i..i + 4].try_into().unwrap_or_default());
            let data = (inst.at + 1) as u32;
            let operand = script.vm.operand(inst.op);
            match operand
            {
                Operand::None => {}
                Operand::U8 =>
                {
                    let _ = write!(line, " {}", o[0]);
                }
                Operand::U16 => match imports.get(&data)
                {
                    Some(imp) =>
                    {
                        let _ = write!(
                            line,
                            " namespace_{:x}::function_{:x} flags {:#04x} takes {}",
                            imp.ns, imp.name, imp.flags, imp.params
                        );
                    }
                    None =>
                    {
                        let _ = write!(line, " {}", u16::from_le_bytes([o[0], o[1]]));
                    }
                },
                Operand::Jump =>
                {
                    let delta = i16::from_le_bytes([o[0], o[1]]) as i64;
                    let _ = write!(line, " {:06x}", inst.at as i64 + 3 + delta);
                }
                Operand::U32 => match (script.strings.get(&data), script.dev_strings.contains(&data))
                {
                    (Some(text), _) =>
                    {
                        let _ = write!(line, " \"{}\"", shown(text));
                    }
                    (None, true) => line.push_str(" <dev string>"),
                    (None, false) =>
                    {
                        let _ = write!(line, " {:#x}", u32_at(0));
                    }
                },
                Operand::F32 =>
                {
                    let _ = write!(line, " {}", f32::from_le_bytes([o[0], o[1], o[2], o[3]]));
                }
                Operand::U64 => match script.anims.get(&data)
                {
                    Some((tree, anim)) =>
                    {
                        let _ = write!(line, " %{}::{}", shown(tree), shown(anim));
                    }
                    None =>
                    {
                        let _ = write!(line, " {:#x}", u64::from_le_bytes(o[..8].try_into().unwrap_or_default()));
                    }
                },
                Operand::Vector =>
                {
                    let v: Vec<f32> = (0..3)
                        .map(|i| f32::from_le_bytes(o[4 * i..4 * i + 4].try_into().unwrap_or_default()))
                        .collect();
                    let _ = write!(line, " ({}, {}, {})", v[0], v[1], v[2]);
                }
                Operand::Far | Operand::FarParams | Operand::Builtin =>
                {
                    let link = match operand
                    {
                        Operand::Builtin => data + 1,
                        _ => data,
                    };
                    if !matches!(operand, Operand::Far)
                    {
                        let _ = write!(line, " params {}", o[0]);
                    }
                    match imports.get(&link)
                    {
                        Some(imp) =>
                        {
                            let _ = write!(
                                line,
                                " namespace_{:x}::function_{:x} flags {:#04x} takes {}",
                                imp.ns, imp.name, imp.flags, imp.params
                            );
                        }
                        None => line.push_str(" <unlinked>"),
                    }
                }
                Operand::Switch =>
                {
                    let delta = i32::from_le_bytes(o[..4].try_into().unwrap_or_default()) as i64;
                    let _ = write!(line, " table {:06x}", inst.at as i64 + 5 + delta);
                }
                Operand::Cases =>
                {
                    let _ = write!(line, " {} cases", u16::from_le_bytes([o[0], o[1]]));
                }
                Operand::Bytes(_) =>
                {
                    let bytes: Vec<String> = o.iter().map(|b| format!("{b:02x}")).collect();
                    let _ = write!(line, " {}", bytes.join(" "));
                }
                Operand::Params =>
                {
                    let _ = write!(line, " params {}", o[0]);
                }
                Operand::Hashes =>
                {
                    let flagged = script.vm.param_flags && inst.op == Op::SafeCreateLocalVariables;
                    let names: Vec<String> = o[1..]
                        .chunks(8 + usize::from(flagged))
                        .map(|c| {
                            let name = u64::from_le_bytes(c[..8].try_into().unwrap_or_default());
                            match c.get(8)
                            {
                                Some(&flags) if flags != 0 => format!("var_{name:x}:{flags:#x}"),
                                _ => format!("var_{name:x}"),
                            }
                        })
                        .collect();
                    let _ = write!(line, " {}", names.join(" "));
                }
            }
            if inst.op == Op::IwGetAnimationTree
                && let Some(tree) = script.trees.get(&data)
            {
                let _ = write!(line, " #animtree {}", shown(tree));
            }
            out.push_str(&line);
            out.push('\n');
        }
        let _ = writeln!(out, "end:function_{:x}", e.name);
    }
    out
}
