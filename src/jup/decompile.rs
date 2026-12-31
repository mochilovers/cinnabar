use std::collections::HashMap;
use std::sync::OnceLock;

use crate::encoding::encrypted;
use crate::names::Heard;
use crate::{FxMap, FxSet};

use crate::acts::asm::Temps;
use crate::acts::ir::{self, Arg, Call, CaseValue, Inst, Local, Name, TEXT, Text};
use crate::acts::node::Names;
use crate::acts::write::{self, Plan};

use super::compiler::op_func;
use super::disassembler::{self, Script, Shared, owners};
use super::object::CHECKSUM_EXPORT;
use super::opcode::{self, CASE_ASSET, CASE_DEFAULT, CASE_DVAR, CASE_HASH, CASE_TAG, CASE_TEXT, Op, Operand};
use super::search::{Found, search};
use super::vm::{Layout, RAW_VTABLE, Vm};
use super::{hash, names};

pub fn cached_temps(vm: &Vm) -> &'static Temps {
    static JUP_TEMPS: OnceLock<Temps> = OnceLock::new();
    static T10_TEMPS: OnceLock<Temps> = OnceLock::new();
    static T9_TEMPS: OnceLock<Temps> = OnceLock::new();

    match vm.layout {
        Layout::Jup => JUP_TEMPS.get_or_init(|| temps(vm)),
        Layout::T10 => T10_TEMPS.get_or_init(|| temps(vm)),
        Layout::T9 => T9_TEMPS.get_or_init(|| temps(vm)),
    }
}

pub fn temps(vm: &Vm) -> Temps {
    let mut datatypes: Vec<&str> = vm.datatypes.to_vec();
    datatypes.dedup();

    Temps {
        acts: true,
        tmp: vm.field("$$tmp"),
        rnd: (0..256).map(|n| vm.field(&format!("$$v{n:x}"))).collect(),
        each_keys: (0..512).map(|n| vm.field(&format!("__k{}", 2 * n))).collect(),
        getfirstarraykey: vm.field("getfirstarraykey"),
        getnextarraykey: vm.field("getnextarraykey"),
        getarraykeys: vm.field("getarraykeys"),
        dev_calls: vm.dev_calls.to_vec(),
        datatypes: datatypes.iter().map(|d| (vm.field(&format!("is{d}")), *d)).collect(),
        known: known(vm),
    }
}

pub fn known(vm: &Vm) -> Vec<(u64, &'static str)> {
    let globals = vm.globals.iter().filter(|_| vm.aligned()).map(|global| global.1);
    let varargs = ["vararg", "varargcount"].into_iter().filter(|_| vm.vararg);

    globals.chain(varargs).map(|name| (vm.field(name), name)).collect()
}

fn qualified(script: &Script) -> Vec<bool> {
    let mut held: FxSet<(u64, u64)> = FxSet::with_capacity_and_hasher(script.functions.len(), Default::default());
    for f in &script.functions {
        held.insert((f.export.ns, f.export.name));
    }

    let owner = owners(script);
    let op_at = |addr: usize| -> Option<Op> {
        let fi = owner(addr as u32)?;
        let f = &script.functions[fi];
        let idx = f.insts.binary_search_by_key(&addr, |i| i.at).ok()?;

        Some(f.insts[idx].op)
    };

    let mut seen: FxMap<(u64, u64, u8, u8, Option<Op>), usize> = FxMap::with_capacity_and_hasher(script.imports.len(), Default::default());

    script
        .imports
        .iter()
        .map(|imp| {
            if imp.builtin() || script.by_path(imp) {
                return false;
            }

            let getter = imp.flags & 0xF == 0x5;
            let op = script.refs[imp.refs.clone()]
                .first()
                .and_then(|r| op_at((*r as usize).wrapping_sub(1)));

            let key = (imp.ns, imp.name, imp.flags, if getter { 0 } else { imp.params }, op);
            let twin = *seen.entry(key).and_modify(|n| *n += 1).or_insert(0) > 0;

            twin || !held.contains(&(imp.ns, imp.name))
        })
        .collect()
}

fn prefixes(script: &Script, known: Heard) -> Vec<&'static str> {
    let named: FxSet<u64> = script.functions.iter().map(|f| f.export.name).collect();

    let each = script.imports.iter().map(|imp| {
        let method = imp.flags & 0xF == 0xB;
        let calls = matches!(imp.flags & 0xF, 0x8 | 0x9);
        if !imp.builtin() || calls && !named.contains(&imp.name) && op_func(script.vm, imp.name).is_none() {
            return "";
        }

        match calls || names::is_method(script.vm, known, imp.name).unwrap_or(false) == method {
            true => "builtin::",
            false if method => "builtin method::",
            false => "builtin function::",
        }
    });

    each.collect()
}

fn kept(bytes: &Shared) -> Text {
    match encrypted(bytes) {
        true => Text::Encrypted(bytes.clone()),
        false => Text::Plain(bytes.clone()),
    }
}

fn text_of(script: &Script, at: u32, dev_text: &[Vec<u8>]) -> Text {
    match script.strings.get(&at) {
        Some(t) => kept(t),
        None => {
            let entry = script.tables.dev.iter().position(|refs| script.refs[refs.clone()].contains(&at));

            Text::Dev(
                entry
                    .and_then(|e| dev_text.get(e))
                    .map_or_else(|| (*b"<dev string>").into(), |text| text.as_slice().into()),
            )
        }
    }
}

type CaseTexts = FxMap<u64, Shared>;

fn case_texts(bytes: &[u8], script: &Script) -> CaseTexts {
    let mut insts = script.functions.iter().flat_map(|f| &f.insts);
    if !insts.any(|inst| inst.op == Op::IwEndSwitch) {
        return CaseTexts::default();
    }

    let pool = bytes.get(script.vm.header()..script.pool_end).unwrap_or_default();
    let unlisted = pool.split(|&b| b == 0).chain([&[][..]]).map(Shared::from);

    script
        .strings
        .values()
        .cloned()
        .chain(unlisted)
        .filter(|text| text.is_ascii())
        .map(|text| (hash::text(&text), text))
        .collect()
}

fn switch(texts: &CaseTexts, f: &disassembler::Function, at: usize, o: &[u8]) -> Result<Arg, String> {
    let delta = i32::from_le_bytes(o[..4].try_into().unwrap_or_default()) as i64;
    let table = (at as i64 + 5 + delta) as usize;
    let end_switch = f
        .insts
        .iter()
        .find(|i| i.op == Op::IwEndSwitch && i.at + 1 == table)
        .ok_or_else(|| format!("no switch table for the switch at {at:#x}"))?;

    let t = &end_switch.operand;
    let count = u16::from_le_bytes([t[0], t[1]]) as usize;
    let mut cases = Vec::with_capacity(count);
    for k in 0..count {
        let c = &t[2 + opcode::CASE * k..2 + opcode::CASE * (k + 1)];
        let value = u64::from_le_bytes(c[..8].try_into().unwrap_or_default());
        let jump = i32::from_le_bytes([c[8], c[9], c[10], 0]) << 8 >> 8;
        let entry = table + 2 + opcode::CASE * k;
        let target = (entry as i64 + 8 + jump as i64) as usize;
        let case = match c[11] {
            CASE_DEFAULT => CaseValue::Default,
            CASE_TEXT => match texts.get(&value) {
                Some(text) => CaseValue::Str(kept(text)),
                None => CaseValue::Hash(value, TEXT),
            },
            CASE_HASH => CaseValue::Hash(value, "#"),
            CASE_TAG => CaseValue::Hash(value as u32 as u64, "t"),
            CASE_ASSET => CaseValue::Hash(value, "%"),
            CASE_DVAR => CaseValue::Hash(value, "@"),
            _ => CaseValue::Int(value as i64),
        };

        cases.push((case, target));
    }

    Ok(Arg::Switch(cases, table + 2 + opcode::CASE * count))
}

#[derive(Clone, Copy)]
enum Params {
    None,
    Byte(u8),
    Import,
}

fn insts(
    script: &Script,
    f: &disassembler::Function,
    imports: &FxMap<u32, usize>,
    quals: &[bool],
    prefixes: &[&'static str],
    dev_text: &[Vec<u8>],
    texts: &CaseTexts,
) -> Result<Vec<Inst>, String> {
    let mut out = Vec::with_capacity(f.insts.len());
    for inst in &f.insts {
        let o = &inst.operand;
        let data = (inst.at + 1) as u32;
        let u16_at = |i: usize| u16::from_le_bytes([o[i], o[i + 1]]);
        let u32_at = |i: usize| u32::from_le_bytes(o[i..i + 4].try_into().unwrap_or_default());
        let u64_at = |i: usize| u64::from_le_bytes(o[i..i + 8].try_into().unwrap_or_default());
        let f32_at = |i: usize| f32::from_le_bytes(o[i..i + 4].try_into().unwrap_or_default());
        let call = |link: u32, params: Params| -> Result<Arg, String> {
            let i = *imports
                .get(&link)
                .ok_or_else(|| format!("no import for the call at {:#x}", inst.at))?;

            let imp = &script.imports[i];

            Ok(Arg::Call(Call {
                name: imp.name,
                ns: imp.ns,
                params: match params {
                    Params::Byte(n) => Some(n),
                    Params::Import => Some(imp.params),
                    Params::None => None,
                },
                path: script.by_path(imp),
                qualified: quals[i],
                prefix: prefixes[i],
            }))
        };

        let arg = match (inst.op, script.vm.operand(inst.op)) {
            (Op::DevOpcode, _) => Arg::Int(script.vm.table().byte(inst.op).map_or(0, i64::from)),
            (_, Operand::None) => Arg::None,
            (Op::GetByte, _) => Arg::Int(o[0] as i64),
            (Op::GetNegByte, _) => Arg::Int(-(o[0] as i64)),
            (Op::IwGetAnimationTree, _) => match script.trees.get(&data) {
                Some(t) => Arg::AnimTree(kept(t)),
                None => return Err(format!("an anim tree with no name at {:#x}", inst.at)),
            },
            (_, Operand::U8) => Arg::Var(o[0]),
            (Op::GetUnsignedShort, _) => Arg::Int(u16_at(0) as i64),
            (Op::GetNegUnsignedShort, _) => Arg::Int(-(u16_at(0) as i64)),
            (Op::GetUnsignedInteger, _) => Arg::Int(u32_at(0) as i64),
            (Op::GetNegUnsignedInteger, _) => Arg::Int(-(u32_at(0) as i64)),
            (Op::GetString | Op::IwGetIString, _) => Arg::Str(text_of(script, data, dev_text)),
            (Op::IwGetTagHash, _) => Arg::Hash(u32_at(0) as u64),
            (Op::GetFloat, _) => Arg::Float(f32_at(0)),
            (Op::GetLongInteger, _) => Arg::Int(u64_at(0) as i64),
            (Op::NegUnsignedLongInteger, _) => Arg::Int((u64_at(0) as i64).wrapping_neg()),
            (Op::IwGetAnimation, _) => match script.anims.get(&data) {
                Some((tree, anim)) => Arg::Anim(kept(tree), kept(anim)),
                None => return Err(format!("an anim with no name at {:#x}", inst.at)),
            },
            (_, Operand::U64) => Arg::Hash(u64_at(0)),
            (_, Operand::Jump) => Arg::Jump((inst.at as i64 + 3 + i16::from_le_bytes([o[0], o[1]]) as i64) as usize),
            (_, Operand::Vector) => Arg::Vector([f32_at(0), f32_at(4), f32_at(8)]),
            (_, Operand::Far) => call(data, Params::None)?,
            (_, Operand::FarParams) => call(data, Params::Import)?,
            (_, Operand::Builtin) => call(data + 1, Params::Byte(o[0]))?,
            (_, Operand::Params) => Arg::Count(o[0]),
            (_, Operand::Hashes) => {
                let flagged = script.vm.param_flags && inst.op == Op::SafeCreateLocalVariables;
                let locals = o[1..].chunks(8 + usize::from(flagged)).map(|c| Local {
                    name: u64::from_le_bytes(c[..8].try_into().unwrap_or_default()),
                    flags: c.get(8).copied().unwrap_or(0),
                });

                Arg::Locals(locals.collect())
            }
            (Op::CallBuiltinFunction | Op::CallBuiltinMethod | Op::IwGetBuiltinFunction | Op::IwGetBuiltinMethod, Operand::U16) => {
                call(data, Params::None)?
            }
            (Op::T9EvalLocalVariableCachedDouble, _) => Arg::Vars(o[0], o[1]),
            (Op::T10EvalLocalVariableCachedTriple, _) => Arg::Vars3(o[0], o[1], o[2]),
            (Op::T10GetVector2 | Op::T10GetVector4, _) => Arg::Floats((0..o.len()).step_by(4).map(f32_at).collect()),
            (_, Operand::Switch) => switch(texts, f, inst.at, o)?,
            (_, Operand::Cases) => Arg::Jump(inst.at + 1 + o.len()),
            (_, Operand::Bytes(_)) => return Err(format!("{} at {:#x} doesn't decompile yet", inst.op.name(), inst.at)),
            (_, Operand::U16 | Operand::U32 | Operand::F32) => Arg::None,
        };

        out.push(Inst {
            at: inst.at,
            op: inst.op,
            arg,
        });
    }

    Ok(out)
}

fn to_ir(script: &Script, dev_text: &[Vec<u8>], texts: &CaseTexts, known: Heard) -> Result<ir::Script, String> {
    let total_refs: usize = script.imports.iter().map(|i| i.refs.len()).sum();
    let mut imports: FxMap<u32, usize> = FxMap::with_capacity_and_hasher(total_refs, Default::default());
    for (i, imp) in script.imports.iter().enumerate() {
        for &at in &script.refs[imp.refs.clone()] {
            imports.insert(at, i);
        }
    }

    let quals = qualified(script);
    let prefixes = prefixes(script, known);
    let mut functions = Vec::with_capacity(script.functions.len());
    for f in &script.functions {
        let e = &f.export;
        functions.push(ir::Function {
            name: e.name,
            ns: e.ns,
            file_ns: e.file_ns,
            checksum: e.checksum,
            address: e.address as usize,
            params: e.params,
            flags: script.vm.export_flags_back(e.flags),
            raw_flags: e.flags,
            vtable: e.flags == RAW_VTABLE,
            insts: insts(script, f, &imports, &quals, &prefixes, dev_text, texts)?,
            end: f.end,
        });
    }

    Ok(ir::Script {
        vm: script.vm.ir,
        magic: script.vm.magic,
        name: Name::Hash(script.name),
        size: script.size as usize,
        checksum: script.checksum,
        includes: script.includes.iter().map(|h| Name::Hash(*h)).collect(),
        functions,
    })
}

pub fn includes(vm: ir::Vm, includes: &[u64], known: Heard) -> Option<Vec<(String, Option<String>)>> {
    let names = Names::of(vm, known);
    let plain: Vec<String> = includes.iter().map(|h| names.tmp("script", *h)).collect();
    if plain.is_sorted() {
        return None;
    }

    let paths: Vec<Option<String>> = includes.iter().map(|h| names.path(*h)).collect();
    let n = plain.len();
    let written = |from: usize| -> Vec<String> {
        let each = includes.iter().enumerate();

        each.map(|(i, h)| match i < from {
            true => format!("script_{}{h:x}", "0".repeat(n - i)),
            false => plain[i].clone(),
        })
        .collect()
    };

    let breaks = |i: &usize| paths[i - 1].is_none() || plain.get(*i).is_some_and(|next| plain[i - 1] > *next);
    let from = (1..=n).rev().find(breaks).unwrap_or(n);
    let list = Some(written(from)).filter(|list| list.is_sorted()).unwrap_or_else(|| written(n));
    let said = |(text, path): (String, Option<String>)| {
        let path = path.filter(|path| *path != text);

        (text, path)
    };

    Some(list.into_iter().zip(paths).map(said).collect())
}

// Backend::decompile
pub fn decompile(bytes: &[u8], known: Heard) -> Result<String, String> {
    let script = disassembler::decode(bytes)?;
    let crc_name = script.vm.field(CHECKSUM_EXPORT);
    let user = || (0..script.functions.len()).filter(|&i| script.functions[i].export.name != crc_name);
    let auto = |&i: &usize| script.functions[i].export.autoexec();
    let Found { order, dev_text } = search(&script, crc_name, user().collect());
    let ir = to_ir(&script, &dev_text, &case_texts(bytes, &script), known)?;
    let autoexec: HashMap<usize, i64> = match order.iter().copied().filter(auto).eq(user().filter(auto)) {
        true => HashMap::new(),
        false => user().filter(auto).enumerate().map(|(n, i)| (i, n as i64)).collect(),
    };

    let plan = Plan {
        order,
        autoexec,
        includes: includes(script.vm.ir, &script.includes, known),
    };

    write::script(&ir, cached_temps(script.vm), &plan, known)
}
