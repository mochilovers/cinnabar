use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use crate::{FxMap, FxSet};

use crate::acts::asm::Temps;
use crate::acts::ir::{self, Arg, Call, CaseValue, Inst, Local, Name, Text};
use crate::acts::write::{self, Plan};

use super::compiler::u64_hash;
use super::disassembler::{self, Script};
use super::hash;
use super::opcode::{self, Op, Operand};
use super::order::{Chain, Ordered, Quick, width};
use super::vm::{Layout, Vm};

pub fn cached_temps(vm: &Vm) -> &'static Temps
{
    static JUP_TEMPS: OnceLock<Temps> = OnceLock::new();
    static T10_TEMPS: OnceLock<Temps> = OnceLock::new();
    match vm.layout
    {
        Layout::Jup => JUP_TEMPS.get_or_init(|| temps(vm)),
        Layout::T10 => T10_TEMPS.get_or_init(|| temps(vm)),
    }
}

pub fn temps(vm: &Vm) -> Temps
{
    let mut datatypes: Vec<&str> = vm.datatypes.to_vec();
    datatypes.dedup();
    Temps {
        tmp: vm.field("$$tmp"),
        rnd: (0..256).map(|n| vm.field(&format!("$$v{n:x}"))).collect(),
        getfirstarraykey: vm.field("getfirstarraykey"),
        getnextarraykey: vm.field("getnextarraykey"),
        getarraykeys: vm.field("getarraykeys"),
        dev_calls: vm.dev_calls.iter().map(|n| vm.field(n) & hash::MASK60).collect(),
        datatypes: datatypes.iter().map(|d| (vm.field(&format!("is{d}")), *d)).collect(),
        known: match vm.vararg
        {
            true => ["vararg", "varargcount"].iter().map(|n| (vm.field(n), *n)).collect(),
            false => Vec::new(),
        },
    }
}

const IMPORT_FULL_NAMESPACE: u8 = 0x20;

fn qualified(script: &Script) -> Vec<bool>
{
    let mut held: FxSet<(u64, u64)> = FxSet::with_capacity_and_hasher(script.functions.len(), Default::default());
    for f in &script.functions
    {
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
            let kind = imp.flags & 0xF;
            let builtin = matches!(kind, 0x8 | 0x9);
            if builtin || imp.flags & IMPORT_FULL_NAMESPACE != 0
            {
                return false;
            }
            let getter = kind == 0x5;
            let op = imp.refs.first().and_then(|r| op_at((*r as usize).wrapping_sub(1)));
            let key = (imp.ns, imp.name, imp.flags, if getter { 0 } else { imp.params }, op);
            let twin = *seen.entry(key).and_modify(|n| *n += 1).or_insert(0) > 0;
            twin || !held.contains(&(imp.ns, imp.name))
        })
        .collect()
}

fn text_of(script: &Script, at: u32, dev_text: &[Vec<u8>]) -> Text
{
    match script.strings.get(&at)
    {
        Some(t) => Text::Plain(t.clone()),
        None =>
        {
            let entry = script.tables.dev.iter().position(|refs| refs.contains(&at));
            Text::Dev(
                entry
                    .and_then(|e| dev_text.get(e).cloned())
                    .unwrap_or_else(|| b"<dev string>".to_vec()),
            )
        }
    }
}

fn owners(script: &Script) -> impl Fn(u32) -> Option<usize> + '_
{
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

fn default_case(value: u64) -> bool
{
    matches!(value, 0 | 0xdefd_efde_fdef_def0 | 0xddef_deff_deff_deff) || value as u32 == 0x00de_fdef
}

fn switch(f: &disassembler::Function, at: usize, o: &[u8]) -> Result<Arg, String>
{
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
    for k in 0..count
    {
        let c = &t[2 + opcode::CASE * k..2 + opcode::CASE * (k + 1)];
        let value = u64::from_le_bytes(c[..8].try_into().unwrap_or_default());
        let jump = i32::from_le_bytes([c[8], c[9], c[10], 0]) << 8 >> 8;
        let entry = table + 2 + opcode::CASE * k;
        let target = (entry as i64 + 8 + jump as i64) as usize;
        let case = match c[11]
        {
            _ if k + 1 == count && default_case(value) => CaseValue::Default,
            2 | 4 => CaseValue::Hash(value, "#"),
            5 => CaseValue::Hash(value as u32 as u64, "t"),
            6 => CaseValue::Hash(value, "%"),
            7 => CaseValue::Hash(value, "@"),
            _ => CaseValue::Int(value as i64),
        };
        cases.push((case, target));
    }
    Ok(Arg::Switch(cases, table + 2 + opcode::CASE * count))
}

#[derive(Clone, Copy)]
enum Params
{
    None,
    Byte(u8),
    Import,
}

fn insts(
    script: &Script,
    f: &disassembler::Function,
    imports: &FxMap<u32, usize>,
    quals: &[bool],
    dev_text: &[Vec<u8>],
) -> Result<Vec<Inst>, String>
{
    let mut out = Vec::with_capacity(f.insts.len());
    for inst in &f.insts
    {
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
                params: match params
                {
                    Params::Byte(n) => Some(n),
                    Params::Import => Some(imp.params),
                    Params::None => None,
                },
                path: imp.flags & IMPORT_FULL_NAMESPACE != 0,
                qualified: quals[i],
            }))
        };
        let arg = match (inst.op, script.vm.operand(inst.op))
        {
            (_, Operand::None) => Arg::None,
            (Op::GetByte, _) => Arg::Int(o[0] as i64),
            (Op::GetNegByte, _) => Arg::Int(-(o[0] as i64)),
            (Op::IwGetAnimationTree, _) => match script.trees.get(&data)
            {
                Some(t) => Arg::AnimTree(Text::Plain(t.clone())),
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
            (Op::IwGetAnimation, _) => match script.anims.get(&data)
            {
                Some((tree, anim)) => Arg::Anim(Text::Plain(tree.clone()), Text::Plain(anim.clone())),
                None => return Err(format!("an anim with no name at {:#x}", inst.at)),
            },
            (_, Operand::U64) => Arg::Hash(u64_at(0)),
            (_, Operand::Jump) => Arg::Jump((inst.at as i64 + 3 + i16::from_le_bytes([o[0], o[1]]) as i64) as usize),
            (_, Operand::Vector) => Arg::Vector([f32_at(0), f32_at(4), f32_at(8)]),
            (_, Operand::Far) => call(data, Params::None)?,
            (_, Operand::FarParams) => call(data, Params::Import)?,
            (_, Operand::Builtin) => call(data + 1, Params::Byte(o[0]))?,
            (_, Operand::Params) => Arg::Count(o[0]),
            (_, Operand::Hashes) =>
            {
                let flagged = script.vm.param_flags && inst.op == Op::SafeCreateLocalVariables;
                let locals = o[1..].chunks(8 + usize::from(flagged)).map(|c| Local {
                    name: u64::from_le_bytes(c[..8].try_into().unwrap_or_default()),
                    flags: c.get(8).copied().unwrap_or(0),
                });
                Arg::Locals(locals.collect())
            }
            (Op::CallBuiltinFunction | Op::CallBuiltinMethod | Op::IwGetBuiltinFunction | Op::IwGetBuiltinMethod, Operand::U16) =>
            {
                call(data, Params::None)?
            }
            (Op::T9EvalLocalVariableCachedDouble, _) => Arg::Vars(o[0], o[1]),
            (_, Operand::Switch) => switch(f, inst.at, o)?,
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

pub fn to_ir(script: &Script, dev_text: &[Vec<u8>]) -> Result<ir::Script, String>
{
    let total_refs: usize = script.imports.iter().map(|i| i.refs.len()).sum();
    let mut imports: FxMap<u32, usize> = FxMap::with_capacity_and_hasher(total_refs, Default::default());
    for (i, imp) in script.imports.iter().enumerate()
    {
        for &at in &imp.refs
        {
            imports.insert(at, i);
        }
    }
    let quals = qualified(script);
    let mut functions = Vec::with_capacity(script.functions.len());
    for f in &script.functions
    {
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
            vtable: e.flags == 0x15,
            insts: insts(script, f, &imports, &quals, dev_text)?,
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

fn includes(script: &Script) -> Option<Vec<String>>
{
    let plain: Vec<String> = script.includes.iter().map(|h| format!("script_{h:x}")).collect();
    let mut sorted = plain.clone();
    sorted.sort();
    if sorted == plain
    {
        return None;
    }
    let n = plain.len();
    Some(
        script
            .includes
            .iter()
            .enumerate()
            .map(|(i, h)| format!("script_{}{h:x}", "0".repeat(n - i)))
            .collect(),
    )
}

#[derive(Clone, Copy, Debug)]
enum Use
{
    Str(usize),
    Dev(usize),
    Tree(usize),
    Anim(usize),
    Import(usize),
}

struct Model<'a>
{
    script: &'a Script,
    uses: Vec<Vec<(u32, Use)>>,
    dev_text: Vec<Vec<u8>>,
    dev_keys: Vec<(u32, u64)>,
    crc_name: u64,
    crc_ref: Option<u32>,
    crc_string: Option<usize>,
    prepared: Prepared,
}

#[derive(PartialEq, Debug, Default)]
struct Walk
{
    exports: Vec<u64>,
    strings: Vec<(usize, Vec<u32>)>,
    dev: Vec<Vec<u32>>,
    names: Vec<u32>,
    trees: Vec<(u32, Vec<u32>)>,
    anims: Vec<(u32, u32, Vec<u32>)>,
    imports: Vec<(usize, Vec<u32>)>,
}

const WORK: usize = 2_000_000;

const PATIENCE: usize = 30_000;

#[cfg(test)]
type StringUse = (Vec<u32>, Option<usize>, bool);
#[cfg(test)]
type ImportUses = Vec<(usize, Vec<u32>)>;

impl<'a> Model<'a>
{
    fn cost(&self) -> usize
    {
        1 + self.uses.len() + self.uses.iter().map(Vec::len).sum::<usize>()
    }

    fn new(script: &'a Script) -> Model<'a>
    {
        let t = &script.tables;
        let crc_name = script.vm.field("$notif_checkum");
        let mut uses: Vec<Vec<(u32, Use)>> = vec![Vec::new(); script.functions.len()];
        let owner = owners(script);
        let mut crc_ref = None;
        let mut crc_string = None;
        let crc_fn = script.functions.iter().position(|f| f.export.name == crc_name);
        let mut put = |at: u32, u: Use, crc_ref: &mut Option<u32>| match owner(at)
        {
            Some(f) if Some(f) == crc_fn => *crc_ref = Some(at),
            Some(f) => uses[f].push((at, u)),
            None => {}
        };
        for (i, (_, refs)) in t.strings.iter().enumerate()
        {
            for &at in refs
            {
                let before = crc_ref;
                put(at, Use::Str(i), &mut crc_ref);
                if crc_ref != before
                {
                    crc_string = Some(i);
                }
            }
        }
        for (i, refs) in t.dev.iter().enumerate()
        {
            for &at in refs
            {
                put(at, Use::Dev(i), &mut crc_ref);
            }
        }
        for (i, (_, refs)) in t.trees.iter().enumerate()
        {
            for &at in refs
            {
                put(at, Use::Tree(i), &mut crc_ref);
            }
        }
        for (i, (_, _, refs)) in t.anims.iter().enumerate()
        {
            for &at in refs
            {
                put(at, Use::Anim(i), &mut crc_ref);
            }
        }
        for (i, imp) in script.imports.iter().enumerate()
        {
            for &at in &imp.refs
            {
                put(at, Use::Import(i), &mut crc_ref);
            }
        }
        for u in &mut uses
        {
            u.sort_by_key(|(at, _)| *at);
        }
        let dev_text = (0..t.dev.len()).map(|i| format!("<dev string:{i}>").into_bytes()).collect();
        let prepared = Prepared::new(script, crc_name);
        let mut model = Model {
            script,
            uses,
            dev_text,
            dev_keys: Vec::new(),
            crc_name,
            crc_ref,
            crc_string,
            prepared,
        };
        model.dev_keys = model.keys_of_dev();
        model
    }

    fn fittable(&self) -> bool
    {
        let (script, p) = (self.script, &self.prepared);
        if !script.functions.iter().any(|f| f.export.name == self.crc_name)
        {
            return false;
        }
        let names: HashSet<u64> = script.functions.iter().map(|f| f.export.name).collect();
        if names.len() == script.functions.len()
        {
            let autos = p.autoexec.iter().take_while(|a| **a).count();
            if p.autoexec[autos..].iter().any(|a| *a) || !together(p.export_hash[autos..].iter().copied(), names.len())
            {
                return false;
            }
        }
        let t = &script.tables;
        let texts: HashSet<&[u8]> = t.strings.iter().map(|(text, _)| text.as_slice()).collect();
        if texts.len() == t.strings.len()
        {
            if p.crc_key.is_some() != self.crc_string.is_some()
            {
                return false;
            }
            let crc = p.crc_key.zip(self.crc_string);
            if let Some(((id, _), crc)) = crc
            {
                let key = p.texts[id as usize].as_slice();
                if t.strings
                    .iter()
                    .enumerate()
                    .any(|(i, (text, _))| i != crc && text.as_slice() == key)
                {
                    return true;
                }
            }
            let mut keys: HashSet<u32> = p.crc_key.iter().map(|(id, _)| *id).collect();
            for (_, u) in self.uses.iter().flatten()
            {
                match u
                {
                    Use::Str(i) => _ = keys.insert(p.string[*i].0),
                    Use::Dev(i) => _ = keys.insert(self.dev_keys[*i].0),
                    _ => {}
                }
            }
            let hashes = (0..t.strings.len()).map(|i| match crc
            {
                Some(((_, hash), at)) if at == i => hash,
                _ => p.string[i].1,
            });
            if !together(hashes, keys.len())
            {
                return false;
            }
        }
        true
    }

    fn keys_of_dev(&self) -> Vec<(u32, u64)>
    {
        let p = &self.prepared;
        self.dev_text
            .iter()
            .enumerate()
            .map(|(i, text)| (p.ids.get(text).copied().unwrap_or((p.texts.len() + i) as u32), hash::std_hash(text)))
            .collect()
    }

    fn target(&self) -> Walk
    {
        let t = &self.script.tables;
        let mut walk = Walk {
            exports: self.script.functions.iter().map(|f| f.export.name).collect(),
            ..Walk::default()
        };
        for (i, (_, refs)) in t.strings.iter().enumerate()
        {
            push_merged(&mut walk.strings, i, refs);
        }
        walk.dev = t.dev.clone();
        let id = |text: &Vec<u8>| {
            self.prepared
                .ids
                .get(text)
                .copied()
                .unwrap_or(u32::MAX - (hash::std_hash(text) as u32 >> 1))
        };
        walk.names = t.names.iter().map(|(_, n)| id(n)).collect();
        for (name, refs) in &t.trees
        {
            match walk.trees.last_mut()
            {
                Some((n, r)) if *n == id(name) => r.extend(refs),
                _ => walk.trees.push((id(name), refs.clone())),
            }
        }
        for (tree, anim, refs) in &t.anims
        {
            match walk.anims.last_mut()
            {
                Some((tr, an, r)) if *tr == id(tree) && *an == id(anim) => r.extend(refs),
                _ => walk.anims.push((id(tree), id(anim), refs.clone())),
            }
        }
        for (i, imp) in self.script.imports.iter().enumerate()
        {
            walk.imports.push((i, imp.refs.clone()));
        }
        walk
    }

    #[cfg(test)]
    fn walk(&self, order: &[usize], first_trees: &[Option<usize>]) -> Walk
    {
        let p = &self.prepared;
        let dev = &self.dev_keys;
        let mut exports: Ordered<u64, ()> = Ordered::new();
        let mut strings: Ordered<u32, StringUse> = Ordered::new();
        let mut trees: Ordered<u32, Tree> = Ordered::new();
        let mut imports: Ordered<(u64, u64), ImportUses> = Ordered::new();
        let mut current_tree: Option<usize> = None;
        for &f in order
        {
            exports.entry(self.script.functions[f].export.name, p.export_hash[f], || ());
            if let Some(tree) = first_trees[f]
                && current_tree != Some(tree)
            {
                let (id, hash) = p.tree.get(tree).copied().unwrap_or(p.empty);
                trees.entry(id, hash, Tree::default);
                current_tree = Some(tree);
            }
            for &(at, u) in &self.uses[f]
            {
                match u
                {
                    Use::Str(i) =>
                    {
                        let (id, hash) = p.string[i];
                        let (s, _) = strings.entry(id, hash, || (Vec::new(), None, false));
                        let entry = strings.at_mut(s);
                        entry.0.push(at);
                        entry.1 = Some(i);
                    }
                    Use::Dev(i) =>
                    {
                        let (id, hash) = dev[i];
                        let (s, _) = strings.entry(id, hash, || (Vec::new(), None, true));
                        let entry = strings.at_mut(s);
                        entry.0.push(at);
                        entry.1 = None;
                    }
                    Use::Tree(i) =>
                    {
                        let (id, hash) = p.tree[i];
                        let (s, _) = trees.entry(id, hash, Tree::default);
                        trees.at_mut(s).refs.push(at);
                    }
                    Use::Anim(i) =>
                    {
                        let ((tree, tree_hash), (anim, anim_hash)) = p.anim[i];
                        let (s, _) = trees.entry(tree, tree_hash, Tree::default);
                        let anims = &mut trees.at_mut(s).anims;
                        let (a, _) = anims.entry(anim, anim_hash, Vec::new);
                        anims.at_mut(a).push(at);
                    }
                    Use::Import(i) =>
                    {
                        let (key, hash) = p.import[i];
                        let (k, _) = imports.entry(key, hash, Vec::new);
                        let list = imports.at_mut(k);
                        match list.iter_mut().find(|(e, _)| *e == i)
                        {
                            Some((_, refs)) => refs.push(at),
                            None => list.push((i, vec![at])),
                        }
                    }
                }
            }
        }
        exports.entry(self.crc_name, p.crc_hash, || ());
        if let Some((id, hash)) = p.crc_key
        {
            let (s, made) = strings.entry(id, hash, || (Vec::new(), self.crc_string, false));
            let entry = strings.at_mut(s);
            if made || entry.2
            {
                entry.2 = false;
                entry.1 = self.crc_string;
            }
            entry.0.extend(self.crc_ref);
        }
        let mut walk = Walk::default();
        let walked: Vec<u64> = exports.order().into_iter().map(|i| *exports.key(i)).collect();
        walk.exports = p.autos.iter().copied().filter(|n| exports.contains(n)).collect();
        walk.exports
            .extend(walked.iter().filter(|n| p.by_name.get(n).is_none_or(|&i| !p.autoexec[i])));
        for i in strings.order()
        {
            let (refs, entry, dev) = strings.at_mut(i);
            match (*dev, *entry)
            {
                (false, Some(e)) => push_merged(&mut walk.strings, e, refs),
                (false, None) => push_merged(&mut walk.strings, usize::MAX, refs),
                (true, _) => walk.dev.push(std::mem::take(refs)),
            }
        }
        let tree_order = trees.order();
        for &ti in &tree_order
        {
            walk.names.push(*trees.key(ti));
            let tree = trees.at(ti);
            for a in tree.anims.order()
            {
                walk.names.push(*tree.anims.key(a));
            }
            if !tree.refs.is_empty()
            {
                walk.trees.push((*trees.key(ti), tree.refs.clone()));
            }
        }
        for &ti in &tree_order
        {
            let name = *trees.key(ti);
            let anims = &mut trees.at_mut(ti).anims;
            for a in anims.order()
            {
                let refs = std::mem::take(anims.at_mut(a));
                walk.anims.push((name, *anims.key(a), refs));
            }
        }
        for k in imports.order()
        {
            for (e, refs) in imports.at_mut(k).drain(..)
            {
                walk.imports.push((e, refs));
            }
        }
        walk
    }
}

#[cfg(test)]
#[derive(Default)]
struct Tree
{
    refs: Vec<u32>,
    anims: Ordered<u32, Vec<u32>>,
}

struct Prepared
{
    texts: Vec<Vec<u8>>,
    ids: HashMap<Vec<u8>, u32>,
    string: Vec<(u32, u64)>,
    tree: Vec<(u32, u64)>,
    anim: Vec<((u32, u64), (u32, u64))>,
    import: Vec<((u64, u64), u64)>,
    empty: (u32, u64),
    crc_key: Option<(u32, u64)>,
    export_hash: Vec<u64>,
    crc_hash: u64,
    autoexec: Vec<bool>,
    autos: Vec<u64>,
    by_name: HashMap<u64, usize>,
}

impl Prepared
{
    fn new(script: &Script, crc_name: u64) -> Prepared
    {
        let t = &script.tables;
        let mut texts: Vec<Vec<u8>> = Vec::new();
        let mut ids: HashMap<Vec<u8>, u32> = HashMap::new();
        let mut id = |text: &[u8]| -> (u32, u64) {
            let n = *ids.entry(text.to_vec()).or_insert_with(|| {
                texts.push(text.to_vec());
                (texts.len() - 1) as u32
            });
            (n, hash::std_hash(text))
        };
        let string = t.strings.iter().map(|(text, _)| id(text)).collect();
        let tree = t.trees.iter().map(|(name, _)| id(name)).collect();
        let anim = t.anims.iter().map(|(tree, anim, _)| (id(tree), id(anim))).collect();
        let empty = id(b"");
        let crc_key = (!script.vm.checksum_hashed).then(|| id((script.vm.default_checksum as i32).to_string().as_bytes()));
        let import = script
            .imports
            .iter()
            .map(|imp| ((imp.ns, imp.name), super::compiler::located_hash((imp.ns, imp.name))))
            .collect();
        let autoexec: Vec<bool> = script
            .functions
            .iter()
            .map(|f| f.export.flags & 1 != 0 || f.export.flags == 0x15)
            .collect();
        Prepared {
            texts,
            ids,
            string,
            tree,
            anim,
            import,
            empty,
            crc_key,
            export_hash: script.functions.iter().map(|f| u64_hash(f.export.name)).collect(),
            crc_hash: u64_hash(crc_name),
            autos: script
                .functions
                .iter()
                .zip(&autoexec)
                .filter(|(_, a)| **a)
                .map(|(f, _)| f.export.name)
                .collect(),
            autoexec,
            by_name: script.functions.iter().enumerate().map(|(i, f)| (f.export.name, i)).collect(),
        }
    }
}

fn together(hashes: impl IntoIterator<Item = u64>, keys: usize) -> bool
{
    let w = width(keys);
    let mask = w as u64 - 1;
    let mut done = vec![false; w];
    let mut last: Option<usize> = None;
    for bucket in hashes.into_iter().map(|hash| (hash & mask) as usize)
    {
        if last != Some(bucket)
        {
            if let Some(prev) = last
            {
                done[prev] = true;
            }
            last = Some(bucket);
            if done[bucket]
            {
                return false;
            }
        }
    }
    true
}

fn inversions_below(v: &[usize], met: &mut Vec<usize>, limit: usize) -> usize
{
    met.clear();
    met.resize(v.len() + 1, 0);
    let mut wrong = 0;
    for (j, &place) in v.iter().enumerate()
    {
        let (mut at, mut before) = (place + 1, 0);
        while at > 0
        {
            before += met[at];
            at &= at - 1;
        }
        wrong += j - before;
        if wrong >= limit
        {
            return wrong;
        }
        let mut at = place + 1;
        while at < met.len()
        {
            met[at] += 1;
            at += at & at.wrapping_neg();
        }
    }
    wrong
}

fn push_merged(out: &mut Vec<(usize, Vec<u32>)>, entry: usize, refs: &[u32])
{
    match out.last_mut()
    {
        Some((e, r)) if *e == entry => r.extend(refs),
        _ => out.push((entry, refs.to_vec())),
    }
}

type Quickly = std::hash::BuildHasherDefault<Quick>;

struct Places<T>
{
    entries: Vec<T>,
    first: HashMap<T, usize, Quickly>,
}

impl<T: Eq + std::hash::Hash + Clone> Places<T>
{
    fn of(entries: Vec<T>) -> Self
    {
        let mut first: HashMap<T, usize, Quickly> = HashMap::with_capacity_and_hasher(entries.len(), Quickly::default());
        for (i, e) in entries.iter().enumerate()
        {
            first.entry(e.clone()).or_insert(i);
        }
        Places { entries, first }
    }

    #[cfg(test)]
    #[inline]
    fn off(&self, x: &[T], place: &mut Vec<usize>, met: &mut Vec<usize>) -> usize
    {
        self.off_below(x, place, met, usize::MAX)
    }

    fn off_below(&self, x: &[T], place: &mut Vec<usize>, met: &mut Vec<usize>, limit: usize) -> usize
    {
        let y = &self.entries;
        if x.is_empty() && y.is_empty()
        {
            return 0;
        }
        place.clear();
        let mut prev = 0usize;
        let mut sorted = true;
        let mut found = true;
        for e in x
        {
            if let Some(&i) = self.first.get(e)
            {
                if i < prev
                {
                    sorted = false;
                }
                prev = i;
                place.push(i);
            }
            else
            {
                found = false;
                break;
            }
        }
        match found && x.len() == y.len()
        {
            true if sorted => 0,
            true => inversions_below(place, met, limit),
            false => (x.iter().zip(y).filter(|(p, q)| p != q).count() + x.len().abs_diff(y.len())) * 64,
        }
    }
}

#[cfg(test)]
struct Target
{
    exports: Places<u64>,
    strings: Places<(usize, Vec<u32>)>,
    dev: Places<Vec<u32>>,
    names: Places<u32>,
    trees: Places<(u32, Vec<u32>)>,
    anims: Places<(u32, u32, Vec<u32>)>,
    imports: Places<(usize, Vec<u32>)>,
}

#[cfg(test)]
impl Target
{
    fn of(w: Walk) -> Self
    {
        Target {
            exports: Places::of(w.exports),
            strings: Places::of(w.strings),
            dev: Places::of(w.dev),
            names: Places::of(w.names),
            trees: Places::of(w.trees),
            anims: Places::of(w.anims),
            imports: Places::of(w.imports),
        }
    }

    fn from(&self, a: &Walk) -> usize
    {
        let (mut place, mut met) = (Vec::new(), Vec::new());
        self.exports.off(&a.exports, &mut place, &mut met)
            + self.strings.off(&a.strings, &mut place, &mut met)
            + self.dev.off(&a.dev, &mut place, &mut met)
            + self.names.off(&a.names, &mut place, &mut met)
            + self.trees.off(&a.trees, &mut place, &mut met)
            + self.anims.off(&a.anims, &mut place, &mut met)
            + self.imports.off(&a.imports, &mut place, &mut met)
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
struct Run
{
    a: u64,
    b: u64,
    len: u32,
}

const RUN_A: u64 = 0x9e37_79b9_7f4a_7c15;
const RUN_B: u64 = 0x0b4f_2d6e_1a39_c587;
const P61: u64 = (1 << 61) - 1;

fn mul61(x: u64, y: u64) -> u64
{
    let full = x as u128 * y as u128;
    add61((full as u64) & P61, (full >> 61) as u64)
}

fn add61(x: u64, y: u64) -> u64
{
    let sum = x + y;
    match sum >= P61
    {
        true => sum - P61,
        false => sum,
    }
}

fn pow61(mut base: u64, mut exp: u32) -> u64
{
    let mut out = 1;
    while exp > 0
    {
        if exp & 1 == 1
        {
            out = mul61(out, base);
        }
        base = mul61(base, base);
        exp >>= 1;
    }
    out
}

impl Run
{
    fn of(refs: &[u32]) -> Run
    {
        let mut run = Run::default();
        for &at in refs
        {
            run.push(at);
        }
        run
    }

    fn push(&mut self, at: u32)
    {
        self.a = self.a.wrapping_mul(RUN_A).wrapping_add(at as u64 + 1);
        self.b = add61(mul61(self.b, RUN_B), at as u64 + 1);
        self.len += 1;
    }

    #[inline]
    fn join(self, more: Run) -> Run
    {
        if self.len == 0
        {
            return more;
        }
        if more.len == 0
        {
            return self;
        }
        Run {
            a: self.a.wrapping_mul(RUN_A.wrapping_pow(more.len)).wrapping_add(more.a),
            b: add61(mul61(self.b, pow61(RUN_B, more.len)), more.b),
            len: self.len + more.len,
        }
    }

    #[inline]
    fn join_precomp(self, more: Run, pow_a: u64, pow_b: u64) -> Run
    {
        if self.len == 0
        {
            return more;
        }
        Run {
            a: self.a.wrapping_mul(pow_a).wrapping_add(more.a),
            b: add61(mul61(self.b, pow_b), more.b),
            len: self.len + more.len,
        }
    }
}

#[derive(Clone, Copy)]
struct Word
{
    run: Run,
    entry: Option<usize>,
    dev: bool,
}

#[derive(Clone, Copy)]
struct FnImport
{
    key: usize,
    hash: u64,
    entry: usize,
    run: Run,
    pow_a: u64,
    pow_b: u64,
}

#[derive(Clone, Copy)]
struct FnStr
{
    id: u32,
    hash: u64,
    entry: usize,
    run: Run,
    pow_a: u64,
    pow_b: u64,
}

#[derive(Clone, Copy)]
enum FnTreeUse
{
    Tree(usize, Run, u64, u64),
    Anim(usize, Run, u64, u64),
}

struct Measure
{
    exports: Places<u64>,
    strings: Places<(usize, Run)>,
    dev: Places<Run>,
    names: Places<u32>,
    trees: Places<(u32, Run)>,
    anims: Places<(u32, u32, Run)>,
    imports: Places<(usize, Run)>,
    name_key: Vec<usize>,
    crc_name_key: usize,
    key_names: Vec<u64>,
    export_pos: Vec<usize>,
    string_target: Option<Vec<(Run, usize)>>,
    import_target: Option<Vec<(Run, usize)>>,
    fn_imports: Vec<Vec<FnImport>>,
    fn_strings: Vec<Vec<FnStr>>,
    fn_trees: Vec<Vec<FnTreeUse>>,
    has_trees: bool,
    auto_keys: Vec<usize>,
    walked: Vec<bool>,
    export_chain: Chain,
    export_at: Vec<usize>,
    export_keys: Vec<usize>,
    string_chain: Chain,
    string_at: Vec<usize>,
    string_ids: Vec<u32>,
    texts: Vec<Word>,
    tree_chain: Chain,
    tree_at: Vec<usize>,
    tree_keys: Vec<u32>,
    tree_runs: Vec<Run>,
    tree_anims: Vec<Ordered<u32, Run>>,
    import_chain: Chain,
    import_at: Vec<usize>,
    import_keys: Vec<usize>,
    import_ends: Vec<(usize, usize)>,
    import_uses: Vec<(usize, Run, usize)>,
    x_exports: Vec<u64>,
    x_strings: Vec<(usize, Run)>,
    x_dev: Vec<Run>,
    x_names: Vec<u32>,
    x_trees: Vec<(u32, Run)>,
    x_anims: Vec<(u32, u32, Run)>,
    x_imports: Vec<(usize, Run)>,
    place: Vec<usize>,
    met: Vec<usize>,
}

const GONE: usize = usize::MAX;

fn build_run_target(entries: &[(usize, Run)], max_entry: usize) -> Option<Vec<(Run, usize)>>
{
    let mut target = vec![(Run::default(), GONE); max_entry];
    for (pos, &(entry, run)) in entries.iter().enumerate()
    {
        if entry >= max_entry || target[entry].1 != GONE
        {
            return None;
        }
        target[entry] = (run, pos);
    }
    Some(target)
}

impl Measure
{
    fn new(model: &Model) -> Measure
    {
        let (script, p) = (model.script, &model.prepared);
        let file = model.target();
        let runs = |table: &[(usize, Vec<u32>)]| table.iter().map(|(e, refs)| (*e, Run::of(refs))).collect();
        let mut keys: FxMap<u64, usize> = FxMap::default();
        let mut key_names = Vec::new();
        let mut key = |name: u64| {
            *keys.entry(name).or_insert_with(|| {
                key_names.push(name);
                key_names.len() - 1
            })
        };
        let name_key: Vec<usize> = script.functions.iter().map(|f| key(f.export.name)).collect();
        let crc_name_key = key(model.crc_name);
        let auto_keys = p.autos.iter().map(|&name| key(name)).collect();
        let walked = key_names
            .iter()
            .map(|name| p.by_name.get(name).is_none_or(|&i| !p.autoexec[i]))
            .collect();
        let mut imports: FxMap<(u64, u64), usize> = FxMap::default();
        let import_key: Vec<usize> = p
            .import
            .iter()
            .map(|(k, _)| {
                let n = imports.len();
                *imports.entry(*k).or_insert(n)
            })
            .collect();
        let exports_places = Places::of(file.exports);
        let export_pos: Vec<usize> = key_names
            .iter()
            .map(|name| exports_places.first.get(name).copied().unwrap_or(GONE))
            .collect();
        let string_runs: Vec<(usize, Run)> = runs(&file.strings);
        let import_runs: Vec<(usize, Run)> = runs(&file.imports);
        let string_target = build_run_target(&string_runs, script.tables.strings.len());
        let import_target = build_run_target(&import_runs, script.imports.len());

        let mut fn_imports = Vec::with_capacity(model.uses.len());
        let mut fn_strings = Vec::with_capacity(model.uses.len());
        let mut fn_trees = Vec::with_capacity(model.uses.len());
        let mut has_trees = !script.tables.trees.is_empty() || !script.tables.anims.is_empty() || !script.tables.names.is_empty();
        let no_dev = model.dev_text.is_empty();
        let mut imp_slot: FxMap<usize, usize> = FxMap::default();
        let mut str_slot: FxMap<u32, usize> = FxMap::default();
        let mut tree_slot: FxMap<(bool, usize), usize> = FxMap::default();
        for uses in &model.uses
        {
            imp_slot.clear();
            str_slot.clear();
            tree_slot.clear();
            let mut fi: Vec<FnImport> = Vec::new();
            let mut fs: Vec<FnStr> = Vec::new();
            let mut ft: Vec<FnTreeUse> = Vec::new();
            for &(at, u) in uses
            {
                match u
                {
                    Use::Import(i) =>
                    {
                        if let Some(&slot) = imp_slot.get(&i)
                        {
                            fi[slot].run.push(at);
                        }
                        else
                        {
                            let slot = fi.len();
                            imp_slot.insert(i, slot);
                            let mut run = Run::default();
                            run.push(at);
                            fi.push(FnImport {
                                key: import_key[i],
                                hash: p.import[i].1,
                                entry: i,
                                run,
                                pow_a: 0,
                                pow_b: 0,
                            });
                        }
                    }
                    Use::Str(i) if no_dev =>
                    {
                        let (id, hash) = p.string[i];
                        if let Some(&slot) = str_slot.get(&id)
                        {
                            fs[slot].run.push(at);
                            fs[slot].entry = i;
                        }
                        else
                        {
                            let slot = fs.len();
                            str_slot.insert(id, slot);
                            let mut run = Run::default();
                            run.push(at);
                            fs.push(FnStr {
                                id,
                                hash,
                                entry: i,
                                run,
                                pow_a: 0,
                                pow_b: 0,
                            });
                        }
                    }
                    Use::Tree(i) =>
                    {
                        has_trees = true;
                        if let Some(&slot) = tree_slot.get(&(false, i))
                        {
                            if let FnTreeUse::Tree(_, ref mut run, _, _) = ft[slot]
                            {
                                run.push(at);
                            }
                        }
                        else
                        {
                            let slot = ft.len();
                            tree_slot.insert((false, i), slot);
                            let mut run = Run::default();
                            run.push(at);
                            ft.push(FnTreeUse::Tree(i, run, 0, 0));
                        }
                    }
                    Use::Anim(i) =>
                    {
                        has_trees = true;
                        if let Some(&slot) = tree_slot.get(&(true, i))
                        {
                            if let FnTreeUse::Anim(_, ref mut run, _, _) = ft[slot]
                            {
                                run.push(at);
                            }
                        }
                        else
                        {
                            let slot = ft.len();
                            tree_slot.insert((true, i), slot);
                            let mut run = Run::default();
                            run.push(at);
                            ft.push(FnTreeUse::Anim(i, run, 0, 0));
                        }
                    }
                    _ => {}
                }
            }
            for item in &mut fi
            {
                item.pow_a = RUN_A.wrapping_pow(item.run.len);
                item.pow_b = pow61(RUN_B, item.run.len);
            }
            for item in &mut fs
            {
                item.pow_a = RUN_A.wrapping_pow(item.run.len);
                item.pow_b = pow61(RUN_B, item.run.len);
            }
            for item in &mut ft
            {
                match item
                {
                    FnTreeUse::Tree(_, run, pa, pb) | FnTreeUse::Anim(_, run, pa, pb) =>
                    {
                        *pa = RUN_A.wrapping_pow(run.len);
                        *pb = pow61(RUN_B, run.len);
                    }
                }
            }
            fn_imports.push(fi);
            fn_strings.push(fs);
            fn_trees.push(ft);
        }

        Measure {
            exports: exports_places,
            strings: Places::of(string_runs),
            dev: Places::of(file.dev.iter().map(|refs| Run::of(refs)).collect()),
            names: Places::of(file.names),
            trees: Places::of(file.trees.iter().map(|(n, refs)| (*n, Run::of(refs))).collect()),
            anims: Places::of(file.anims.iter().map(|(t, a, refs)| (*t, *a, Run::of(refs))).collect()),
            imports: Places::of(import_runs),
            export_at: vec![GONE; key_names.len()],
            name_key,
            crc_name_key,
            key_names,
            export_pos,
            string_target,
            import_target,
            fn_imports,
            fn_strings,
            fn_trees,
            has_trees,
            auto_keys,
            walked,
            import_at: vec![GONE; imports.len()],
            export_chain: Chain::new(),
            export_keys: Vec::new(),
            string_chain: Chain::new(),
            string_at: vec![GONE; p.texts.len() + model.dev_text.len() + 1],
            string_ids: Vec::new(),
            texts: Vec::new(),
            tree_chain: Chain::new(),
            tree_at: vec![GONE; p.texts.len() + 1],
            tree_keys: Vec::new(),
            tree_runs: Vec::new(),
            tree_anims: Vec::new(),
            import_chain: Chain::new(),
            import_keys: Vec::new(),
            import_ends: Vec::new(),
            import_uses: Vec::new(),
            x_exports: Vec::new(),
            x_strings: Vec::new(),
            x_dev: Vec::new(),
            x_names: Vec::new(),
            x_trees: Vec::new(),
            x_anims: Vec::new(),
            x_imports: Vec::new(),
            place: Vec::new(),
            met: Vec::new(),
        }
    }

    fn far(&mut self, model: &Model, order: &[usize], first_trees: &[Option<usize>]) -> usize
    {
        self.far_below(model, order, first_trees, usize::MAX)
    }

    fn far_below(&mut self, model: &Model, order: &[usize], first_trees: &[Option<usize>], limit: usize) -> usize
    {
        let mut total = self.walk_exports_off(model, order, limit);
        if total >= limit
        {
            return total;
        }
        total += self.walk_imports_off(order, limit - total);
        if total >= limit
        {
            return total;
        }
        total += self.walk_strings_off(model, order, limit - total);
        if total >= limit || !self.has_trees
        {
            return total;
        }
        total + self.walk_trees_off(model, order, first_trees, limit - total)
    }

    fn export(&mut self, key: usize, hash: u64)
    {
        if self.export_at[key] == GONE
        {
            self.export_at[key] = self.export_chain.push(hash);
            self.export_keys.push(key);
        }
    }

    fn walk_exports_off(&mut self, model: &Model, order: &[usize], limit: usize) -> usize
    {
        let p = &model.prepared;
        for &k in &self.export_keys
        {
            self.export_at[k] = GONE;
        }
        self.export_chain.clear();
        self.export_keys.clear();
        for &f in order
        {
            self.export(self.name_key[f], p.export_hash[f]);
        }
        self.export(self.crc_name_key, p.crc_hash);

        let y_len = self.exports.entries.len();
        self.place.clear();
        let mut prev = 0usize;
        let mut sorted = true;
        let mut all_found = true;
        for &k in &self.auto_keys
        {
            if self.export_at[k] != GONE
            {
                let pos = self.export_pos[k];
                if pos == GONE
                {
                    all_found = false;
                    break;
                }
                if pos < prev
                {
                    sorted = false;
                }
                prev = pos;
                self.place.push(pos);
            }
        }
        if all_found
        {
            for at in self.export_chain.each()
            {
                let k = self.export_keys[at];
                if self.walked[k]
                {
                    let pos = self.export_pos[k];
                    if pos == GONE
                    {
                        all_found = false;
                        break;
                    }
                    if pos < prev
                    {
                        sorted = false;
                    }
                    prev = pos;
                    self.place.push(pos);
                }
            }
        }
        if all_found && self.place.len() == y_len
        {
            return match sorted
            {
                true => 0,
                false => inversions_below(&self.place, &mut self.met, limit),
            };
        }
        self.x_exports.clear();
        for &k in &self.auto_keys
        {
            if self.export_at[k] != GONE
            {
                self.x_exports.push(self.key_names[k]);
            }
        }
        for at in self.export_chain.each()
        {
            let k = self.export_keys[at];
            if self.walked[k]
            {
                self.x_exports.push(self.key_names[k]);
            }
        }
        self.exports.off_below(&self.x_exports, &mut self.place, &mut self.met, limit)
    }

    fn walk_imports_off(&mut self, order: &[usize], limit: usize) -> usize
    {
        for &k in &self.import_keys
        {
            self.import_at[k] = GONE;
        }
        self.import_chain.clear();
        self.import_keys.clear();
        self.import_ends.clear();
        self.import_uses.clear();
        for &f in order
        {
            for item in &self.fn_imports[f]
            {
                let k = match self.import_at[item.key]
                {
                    GONE =>
                    {
                        let at = self.import_chain.push(item.hash);
                        self.import_at[item.key] = at;
                        self.import_keys.push(item.key);
                        self.import_ends.push((GONE, GONE));
                        at
                    }
                    at => at,
                };
                let (first, last) = self.import_ends[k];
                let mut at = first;
                let mut merged = false;
                while at != GONE
                {
                    let (e, run, next) = &mut self.import_uses[at];
                    if *e == item.entry
                    {
                        *run = run.join_precomp(item.run, item.pow_a, item.pow_b);
                        merged = true;
                        break;
                    }
                    at = *next;
                }
                if !merged
                {
                    let made = self.import_uses.len();
                    self.import_uses.push((item.entry, item.run, GONE));
                    match last
                    {
                        GONE => self.import_ends[k] = (made, made),
                        _ =>
                        {
                            self.import_uses[last].2 = made;
                            self.import_ends[k] = (first, made);
                        }
                    }
                }
            }
        }
        if let Some(target) = &self.import_target
        {
            let y_len = self.imports.entries.len();
            self.place.clear();
            let mut prev = 0usize;
            let mut sorted = true;
            let mut all_match = true;
            'outer: for k in self.import_chain.each()
            {
                let mut at = self.import_ends[k].0;
                while at != GONE
                {
                    let (e, run, next) = self.import_uses[at];
                    if let Some(&(expected, pos)) = target.get(e)
                        && pos != GONE
                        && expected == run
                    {
                        if pos < prev
                        {
                            sorted = false;
                        }
                        prev = pos;
                        self.place.push(pos);
                    }
                    else
                    {
                        all_match = false;
                        break 'outer;
                    }
                    at = next;
                }
            }
            if all_match && self.place.len() == y_len
            {
                return match sorted
                {
                    true => 0,
                    false => inversions_below(&self.place, &mut self.met, limit),
                };
            }
        }
        self.x_imports.clear();
        for k in self.import_chain.each()
        {
            let mut at = self.import_ends[k].0;
            while at != GONE
            {
                let (e, run, next) = self.import_uses[at];
                self.x_imports.push((e, run));
                at = next;
            }
        }
        self.imports.off_below(&self.x_imports, &mut self.place, &mut self.met, limit)
    }

    fn text(&mut self, id: u32, hash: u64, made: Word) -> (usize, bool)
    {
        match self.string_at[id as usize]
        {
            GONE =>
            {
                let at = self.string_chain.push(hash);
                self.string_at[id as usize] = at;
                self.string_ids.push(id);
                self.texts.push(made);
                (at, true)
            }
            at => (at, false),
        }
    }

    fn walk_strings_off(&mut self, model: &Model, order: &[usize], limit: usize) -> usize
    {
        let p = &model.prepared;
        for &id in &self.string_ids
        {
            self.string_at[id as usize] = GONE;
        }
        self.string_chain.clear();
        self.string_ids.clear();
        self.texts.clear();
        if model.dev_text.is_empty()
        {
            for &f in order
            {
                for item in &self.fn_strings[f]
                {
                    match self.string_at[item.id as usize]
                    {
                        GONE =>
                        {
                            let at = self.string_chain.push(item.hash);
                            self.string_at[item.id as usize] = at;
                            self.string_ids.push(item.id);
                            self.texts.push(Word {
                                run: item.run,
                                entry: Some(item.entry),
                                dev: false,
                            });
                        }
                        at =>
                        {
                            let w = &mut self.texts[at];
                            w.run = w.run.join_precomp(item.run, item.pow_a, item.pow_b);
                            w.entry = Some(item.entry);
                        }
                    }
                }
            }
        }
        else
        {
            for &f in order
            {
                for &(at, u) in &model.uses[f]
                {
                    match u
                    {
                        Use::Str(i) =>
                        {
                            let (id, hash) = p.string[i];
                            let (s, _) = self.text(
                                id,
                                hash,
                                Word {
                                    run: Run::default(),
                                    entry: None,
                                    dev: false,
                                },
                            );
                            self.texts[s].run.push(at);
                            self.texts[s].entry = Some(i);
                        }
                        Use::Dev(i) =>
                        {
                            let (id, hash) = model.dev_keys[i];
                            let (s, _) = self.text(
                                id,
                                hash,
                                Word {
                                    run: Run::default(),
                                    entry: None,
                                    dev: true,
                                },
                            );
                            self.texts[s].run.push(at);
                            self.texts[s].entry = None;
                        }
                        _ => {}
                    }
                }
            }
        }
        if let Some((id, hash)) = p.crc_key
        {
            let (s, made) = self.text(
                id,
                hash,
                Word {
                    run: Run::default(),
                    entry: model.crc_string,
                    dev: false,
                },
            );
            let text = &mut self.texts[s];
            if made || text.dev
            {
                text.dev = false;
                text.entry = model.crc_string;
            }
            if let Some(at) = model.crc_ref
            {
                text.run.push(at);
            }
        }

        if model.dev_text.is_empty()
            && self.dev.entries.is_empty()
            && let Some(target) = &self.string_target
        {
            let y_len = self.strings.entries.len();
            self.place.clear();
            let mut prev = 0usize;
            let mut last_e = GONE;
            let mut sorted = true;
            let mut all_match = true;
            for at in self.string_chain.each()
            {
                let text = self.texts[at];
                let Some(e) = text.entry
                else
                {
                    all_match = false;
                    break;
                };
                if e == last_e
                {
                    all_match = false;
                    break;
                }
                last_e = e;
                if let Some(&(expected, pos)) = target.get(e)
                    && pos != GONE
                    && expected == text.run
                {
                    if pos < prev
                    {
                        sorted = false;
                    }
                    prev = pos;
                    self.place.push(pos);
                }
                else
                {
                    all_match = false;
                    break;
                }
            }
            if all_match && self.place.len() == y_len
            {
                return match sorted
                {
                    true => 0,
                    false => inversions_below(&self.place, &mut self.met, limit),
                };
            }
        }

        self.x_strings.clear();
        self.x_dev.clear();
        for at in self.string_chain.each()
        {
            let text = self.texts[at];
            match (text.dev, text.entry)
            {
                (true, _) => self.x_dev.push(text.run),
                (false, entry) =>
                {
                    let entry = entry.unwrap_or(usize::MAX);
                    match self.x_strings.last_mut()
                    {
                        Some((e, run)) if *e == entry => *run = run.join(text.run),
                        _ => self.x_strings.push((entry, text.run)),
                    }
                }
            }
        }

        let str_d = self.strings.off_below(&self.x_strings, &mut self.place, &mut self.met, limit);
        if str_d >= limit
        {
            return str_d;
        }
        str_d + self.dev.off_below(&self.x_dev, &mut self.place, &mut self.met, limit - str_d)
    }

    fn tree(&mut self, id: u32, hash: u64) -> usize
    {
        match self.tree_at[id as usize]
        {
            GONE =>
            {
                let at = self.tree_chain.push(hash);
                self.tree_at[id as usize] = at;
                self.tree_keys.push(id);
                self.tree_runs.push(Run::default());
                match self.tree_anims.get_mut(at)
                {
                    Some(anims) => anims.clear(),
                    None => self.tree_anims.push(Ordered::new()),
                }
                at
            }
            at => at,
        }
    }

    fn walk_trees_off(&mut self, model: &Model, order: &[usize], first_trees: &[Option<usize>], limit: usize) -> usize
    {
        let p = &model.prepared;
        for &id in &self.tree_keys
        {
            self.tree_at[id as usize] = GONE;
        }
        self.tree_chain.clear();
        self.tree_keys.clear();
        self.tree_runs.clear();
        let mut current_tree: Option<usize> = None;
        for &f in order
        {
            if let Some(tree) = first_trees[f]
                && current_tree != Some(tree)
            {
                let (id, hash) = p.tree.get(tree).copied().unwrap_or(p.empty);
                self.tree(id, hash);
                current_tree = Some(tree);
            }
            for idx in 0..self.fn_trees[f].len()
            {
                match self.fn_trees[f][idx]
                {
                    FnTreeUse::Tree(i, run, pa, pb) =>
                    {
                        let (id, hash) = p.tree[i];
                        let t = self.tree(id, hash);
                        self.tree_runs[t] = self.tree_runs[t].join_precomp(run, pa, pb);
                    }
                    FnTreeUse::Anim(i, run, pa, pb) =>
                    {
                        let ((tree, tree_hash), (anim, anim_hash)) = p.anim[i];
                        let t = self.tree(tree, tree_hash);
                        let anims = &mut self.tree_anims[t];
                        let (a, _) = anims.entry(anim, anim_hash, Run::default);
                        let cur = anims.at_mut(a);
                        *cur = cur.join_precomp(run, pa, pb);
                    }
                }
            }
        }
        self.x_names.clear();
        self.x_trees.clear();
        self.x_anims.clear();
        for at in self.tree_chain.each()
        {
            let (name, anims) = (self.tree_keys[at], &self.tree_anims[at]);
            self.x_names.push(name);
            self.x_names.extend(anims.each().map(|a| *anims.key(a)));
            if self.tree_runs[at].len > 0
            {
                self.x_trees.push((name, self.tree_runs[at]));
            }
        }
        for at in self.tree_chain.each()
        {
            let (name, anims) = (self.tree_keys[at], &self.tree_anims[at]);
            self.x_anims.extend(anims.each().map(|a| (name, *anims.key(a), *anims.at(a))));
        }
        let mut d = self.names.off_below(&self.x_names, &mut self.place, &mut self.met, limit);
        if d >= limit
        {
            return d;
        }
        d += self.trees.off_below(&self.x_trees, &mut self.place, &mut self.met, limit - d);
        if d >= limit
        {
            return d;
        }
        d + self.anims.off_below(&self.x_anims, &mut self.place, &mut self.met, limit - d)
    }
}

fn order(model: &Model, user: &[usize], first_trees: &[Option<usize>], walks: &mut usize) -> Vec<usize>
{
    let mut measure = Measure::new(model);
    let mut best = user.to_vec();
    let mut best_far = measure.far(model, &best, first_trees);
    let mut current = best.clone();
    let mut next = best.clone();
    let mut far = best_far;
    let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
    let start = (50 * user.len() * user.len()).clamp(200, 40_000).min(*walks);
    let mut budget = start;
    let patience = (PATIENCE / model.cost()).max(1);
    let mut nearer = 0usize;
    let waited = |budget: usize, nearer: usize| start - budget - nearer >= patience.max(nearer / 10);
    let n = user.len();
    let moves = || (1..n).flat_map(|gap| (0..n - gap).flat_map(move |a| [(a, a + gap), (a + gap, a)]));
    while best_far > 0 && budget > 0 && n > 1 && !waited(budget, nearer)
    {
        let mut moved = false;
        for (from, to) in moves()
        {
            if budget == 0 || waited(budget, nearer)
            {
                break;
            }
            budget -= 1;
            next.clone_from(&current);
            let f = next.remove(from);
            next.insert(to, f);
            let d = measure.far_below(model, &next, first_trees, far);
            if d < far
            {
                std::mem::swap(&mut current, &mut next);
                far = d;
                moved = true;
                break;
            }
        }
        if far < best_far
        {
            best.clone_from(&current);
            best_far = far;
            nearer = start - budget;
        }
        if !moved
        {
            budget = budget.saturating_sub(1);
            current.clone_from(&best);
            for _ in 0..1 + current.len() / 3
            {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                let n = current.len().max(1);
                let (a, b) = ((state % n as u64) as usize, ((state >> 32) % n as u64) as usize);
                current.swap(a, b);
            }
            far = measure.far(model, &current, first_trees);
        }
    }
    *walks -= start - budget;
    best
}

fn first_trees(script: &Script, model: &Model) -> Vec<Option<usize>>
{
    let t = &script.tables;
    model
        .uses
        .iter()
        .map(|uses| {
            uses.iter().find_map(|(_, u)| match u
            {
                Use::Tree(i) => Some(*i),
                Use::Anim(i) => t.trees.iter().position(|(n, _)| *n == t.anims[*i].0).or(Some(usize::MAX)),
                _ => None,
            })
        })
        .map(|t| t.filter(|&i| i != usize::MAX))
        .collect()
}

fn stand_ins(model: &mut Model, order: &[usize], trees: &[Option<usize>], walks: &mut usize)
{
    let mut measure = Measure::new(model);
    let t = &model.script.tables;
    let keys = t.strings.len() + t.dev.len() + 1;
    let buckets = match keys
    {
        0..=8 => 8,
        9..=64 => 64,
        65..=512 => 512,
        n => n.next_power_of_two(),
    };
    let taken: HashSet<&[u8]> = t.strings.iter().map(|(t, _)| t.as_slice()).collect();
    let mut choices: Vec<Vec<(usize, u64)>> = Vec::new();
    for i in 0..model.dev_text.len()
    {
        let mut by_bucket: Vec<Option<(usize, u64)>> = vec![None; buckets];
        let prefix = hash::std_hash(format!("<dev string:{i}").as_bytes());
        let mut left = buckets;
        let mut k = 0usize;
        while left > 0 && k < (buckets * 64).min(1 << 16)
        {
            let hash = stand_in_hash(prefix, k);
            let b = (hash as usize) & (buckets - 1);
            if by_bucket[b].is_none() && !taken.contains(stand_in(i, k).as_slice())
            {
                by_bucket[b] = Some((k, hash));
                left -= 1;
            }
            k += 1;
        }
        choices.push(by_bucket.into_iter().flatten().collect());
    }
    let n = choices.len();
    let key = |model: &Model, i: usize, c: usize| {
        let (k, hash) = choices[i][c];
        let p = &model.prepared;
        (p.ids.get(&stand_in(i, k)).copied().unwrap_or((p.texts.len() + i) as u32), hash)
    };
    let set = |model: &mut Model, pick: &[usize]| {
        for (i, &c) in pick.iter().enumerate()
        {
            model.dev_text[i] = stand_in(i, choices[i][c].0);
        }
        model.dev_keys = model.keys_of_dev();
    };
    let mut pick: Vec<usize> = vec![0; n];
    set(model, &pick);
    let mut best = measure.far(model, order, trees);
    let combos = choices
        .iter()
        .map(|c| c.len())
        .try_fold(1usize, |acc, c| acc.checked_mul(c))
        .unwrap_or(usize::MAX);
    if combos <= (1 << 15).min(*walks)
    {
        *walks -= combos;
        let mut current = vec![0usize; n];
        'every: loop
        {
            for (i, &c) in current.iter().enumerate()
            {
                model.dev_keys[i] = key(model, i, c);
            }
            let d = measure.far(model, order, trees);
            if d < best
            {
                best = d;
                pick.clone_from(&current);
                if d == 0
                {
                    break;
                }
            }
            for i in 0..n
            {
                current[i] += 1;
                if current[i] < choices[i].len()
                {
                    continue 'every;
                }
                current[i] = 0;
            }
            break;
        }
        set(model, &pick);
        return;
    }
    for _ in 0..4
    {
        for i in 0..n
        {
            if best == 0 || *walks == 0
            {
                set(model, &pick);
                return;
            }
            for c in 0..choices[i].len().min(*walks)
            {
                *walks -= 1;
                model.dev_keys[i] = key(model, i, c);
                let d = measure.far(model, order, trees);
                if d <= best && c != pick[i]
                {
                    best = d;
                    pick[i] = c;
                }
            }
            model.dev_keys[i] = key(model, i, pick[i]);
        }
    }
    set(model, &pick);
}

fn stand_in(i: usize, k: usize) -> Vec<u8>
{
    match k
    {
        0 => format!("<dev string:{i}>").into_bytes(),
        _ => format!("<dev string:{i}:{k}>").into_bytes(),
    }
}

fn stand_in_hash(prefix: u64, k: usize) -> u64
{
    if k == 0
    {
        return hash::std_hash_on(prefix, b">");
    }
    let mut text = [0u8; 24];
    let mut at = text.len() - 1;
    text[at] = b'>';
    let mut rest = k;
    while rest > 0
    {
        at -= 1;
        text[at] = b'0' + (rest % 10) as u8;
        rest /= 10;
    }
    at -= 1;
    text[at] = b':';
    hash::std_hash_on(prefix, &text[at..])
}

fn exports_fittable(script: &Script, crc_name: u64) -> bool
{
    let n = script.functions.len();
    let mut names: FxSet<u64> = FxSet::with_capacity_and_hasher(n, Default::default());
    let mut has_crc = false;
    for f in &script.functions
    {
        if f.export.name == crc_name
        {
            has_crc = true;
        }
        names.insert(f.export.name);
    }
    if !has_crc
    {
        return false;
    }
    if names.len() != n
    {
        return true;
    }
    let is_auto = |f: &disassembler::Function| f.export.flags & 1 != 0 || f.export.flags == 0x15;
    let autos = script.functions.iter().take_while(|f| is_auto(f)).count();
    if script.functions[autos..].iter().any(is_auto)
    {
        return false;
    }
    together(script.functions[autos..].iter().map(|f| u64_hash(f.export.name)), n)
}

// Backend::decompile
pub fn decompile(bytes: &[u8]) -> Result<String, String>
{
    let script = disassembler::decode(bytes)?;
    let crc_name = script.vm.field("$notif_checkum");
    if !exports_fittable(&script, crc_name)
    {
        let dev_text: Vec<Vec<u8>> = (0..script.tables.dev.len())
            .map(|i| format!("<dev string:{i}>").into_bytes())
            .collect();
        let ir = to_ir(&script, &dev_text)?;
        let order: Vec<usize> = (0..script.functions.len())
            .filter(|&i| script.functions[i].export.name != crc_name)
            .collect();
        let plan = Plan {
            order,
            autoexec: HashMap::new(),
            includes: includes(&script),
        };
        return write::script(&ir, cached_temps(script.vm), &plan);
    }
    let mut model = Model::new(&script);
    let user: Vec<usize> = (0..script.functions.len())
        .filter(|&i| script.functions[i].export.name != model.crc_name)
        .collect();
    let trees = first_trees(&script, &model);
    let mut walks = WORK / model.cost();
    let fittable = model.fittable();
    let mut order = match fittable
    {
        true => order(&model, &user, &trees, &mut walks),
        false => user.clone(),
    };
    if fittable && !model.dev_text.is_empty() && Measure::new(&model).far(&model, &order, &trees) > 0
    {
        stand_ins(&mut model, &order, &trees, &mut walks);
        order = self::order(&model, &order, &trees, &mut walks);
    }
    let ir = to_ir(&script, &model.dev_text)?;
    let autos: Vec<usize> = user
        .iter()
        .copied()
        .filter(|&i| script.functions[i].export.flags & 1 != 0)
        .collect();
    let written: Vec<usize> = order.iter().copied().filter(|i| autos.contains(i)).collect();
    let autoexec: HashMap<usize, i64> = match written == autos
    {
        true => HashMap::new(),
        false => autos.iter().enumerate().map(|(n, &i)| (i, n as i64)).collect(),
    };
    let plan = Plan {
        order,
        autoexec,
        includes: includes(&script),
    };
    write::script(&ir, cached_temps(script.vm), &plan)
}

#[cfg(test)]
mod tests
{
    use super::*;
    use crate::{Build, Game, compile_build};

    fn shuffle(order: &mut [usize], state: &mut u64)
    {
        for i in (1..order.len()).rev()
        {
            *state ^= *state << 13;
            *state ^= *state >> 7;
            *state ^= *state << 17;
            order.swap(i, (*state % (i as u64 + 1)) as usize);
        }
    }

    #[test]
    fn a_stand_in_hashes_on_from_all_before_its_number()
    {
        for i in [0usize, 7, 123]
        {
            let prefix = hash::std_hash(format!("<dev string:{i}").as_bytes());
            for k in (0..3000).chain([65_535])
            {
                assert_eq!(stand_in_hash(prefix, k), hash::std_hash(&stand_in(i, k)), "{i} {k}");
            }
        }
    }

    #[test]
    fn a_joined_run_is_the_run_of_both()
    {
        let (a, b) = ([7u32, 1, 900, 3], [5u32, 5, 2]);
        let both: Vec<u32> = a.iter().chain(&b).copied().collect();
        assert_eq!(Run::of(&a).join(Run::of(&b)), Run::of(&both));
        assert_eq!(Run::default().join(Run::of(&b)), Run::of(&b));
        assert_ne!(Run::of(&[1, 2]), Run::of(&[2, 1]));
    }

    #[test]
    fn the_measure_is_the_whole_walk_measured()
    {
        let (mut state, mut checked) = (0x2545_f491_4f6c_dd1du64, 0);
        for (folder, game) in [
            ("corpus_jup", Game::Jup),
            ("corpus_bo6", Game::Bo6),
            ("corpus_bo6", Game::Bo6V1),
            ("corpus_bo6", Game::Bo7),
        ]
        {
            let corpus = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join(folder);
            let read = |file: &str| std::fs::read_to_string(corpus.join(file)).ok();
            let mut files: Vec<String> = std::fs::read_dir(&corpus)
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .filter(|f| f.ends_with(".gsc"))
                .collect();
            files.sort();
            for (file, build) in files.iter().flat_map(|file| [(file, Build::Dev), (file, Build::Prod)])
            {
                let source = read(file).unwrap();
                let Ok(compiled) = compile_build(&source, &format!("custom_scripts/{file}"), game, build, &read)
                else
                {
                    continue;
                };
                let script = disassembler::decode(&compiled.bytecode).unwrap();
                let mut model = Model::new(&script);
                let trees = first_trees(&script, &model);
                let target = Target::of(model.target());
                let mut measure = Measure::new(&model);
                let mut order: Vec<usize> = (0..script.functions.len())
                    .filter(|&i| script.functions[i].export.name != model.crc_name)
                    .collect();
                for round in 0..16
                {
                    if round == 8 && !script.tables.strings.is_empty()
                    {
                        for (i, text) in model.dev_text.iter_mut().enumerate()
                        {
                            *text = script.tables.strings[i % script.tables.strings.len()].0.clone();
                        }
                        model.dev_keys = model.keys_of_dev();
                    }
                    assert_eq!(
                        measure.far(&model, &order, &trees),
                        target.from(&model.walk(&order, &trees)),
                        "{file} round {round}"
                    );
                    shuffle(&mut order, &mut state);
                    checked += 1;
                }
            }
        }
        assert!(checked > 100, "{checked} walks checked");
    }
}
