use crc32fast::hash as crc32;

use crate::FxMap;
use crate::acts::ir::AUTOEXEC;
use crate::encoding::string_bytes;
use crate::fault::Pos;

use super::compiler::*;
use super::lexer::Said;
use super::opcode::{CASE, Op};
use super::vm::{Layout, Vm};
use super::{hash, names};

pub const EXPORT_SIZE: usize = 40;
pub const IMPORT_SIZE: usize = 24;
const CRC_LEN_PADDING: usize = 21;
pub const CHECKSUM_EXPORT: &str = "$notif_checkum";

pub mod at {
    pub const NAME: usize = 0x08;
    pub const ANIMTREE_USE_COUNT: usize = 0x12;
    pub const ANIMTREE_COUNT: usize = 0x14;
    pub const DEVBLOCK_STRING_COUNT: usize = 0x16;
    pub const EXPORT_COUNT: usize = 0x18;
    pub const IMPORTS_COUNT: usize = 0x1E;
    pub const INCLUDES_COUNT: usize = 0x20;
    pub const STRING_COUNT: usize = 0x24;
    pub const CHECKSUM: usize = 0x28;
    pub const ANIMTREE_USE_OFFSET: usize = 0x2C;
    pub const ANIMTREE_OFFSET: usize = 0x30;
    pub const CSEG_OFFSET: usize = 0x34;
    pub const CSEG_SIZE: usize = 0x38;
    pub const DEVBLOCK_STRING_OFFSET: usize = 0x3C;
    pub const EXPORT_OFFSET: usize = 0x40;
    pub const SIZE1: usize = 0x48;
    pub const IMPORT_TABLE: usize = 0x4C;
    pub const INCLUDE_TABLE: usize = 0x50;
    pub const SIZE2: usize = 0x54;
    pub const STRING_TABLE: usize = 0x58;
}

pub mod at_t10 {
    pub const STRING_COUNT: usize = 0x22;
    pub const CHECKSUM: usize = 0x24;
    pub const STRING_TABLE: usize = 0x54;
}

pub fn moved(layout: Layout) -> (usize, usize, usize) {
    match layout {
        Layout::Jup => (at::STRING_COUNT, at::CHECKSUM, at::STRING_TABLE),
        Layout::T10 | Layout::T9 => (at_t10::STRING_COUNT, at_t10::CHECKSUM, at_t10::STRING_TABLE),
    }
}

pub fn export_at(layout: Layout) -> (usize, usize, usize, usize) {
    match layout {
        Layout::Jup => (24, 32, 36, 37),
        Layout::T10 | Layout::T9 => (24, 28, 32, 33),
    }
}

pub(super) fn put16(data: &mut [u8], at: usize, v: u16) {
    data[at..at + 2].copy_from_slice(&v.to_le_bytes());
}

pub(super) fn put32(data: &mut [u8], at: usize, v: u32) {
    data[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

pub(super) fn put64(data: &mut [u8], at: usize, v: u64) {
    data[at..at + 8].copy_from_slice(&v.to_le_bytes());
}

// MW23BGSCOBJHandler::MapFlagsImportToInt
pub fn import_flags(vm: &Vm, flags: u8) -> u8 {
    let mut out = match flags & 0xF {
        FUNC_METHOD => 0x5,
        FUNCTION => 0x4,
        METHOD => 0x7,
        METHOD_CHILDTHREAD | FUNCTION_CHILDTHREAD => 0x1,
        FUNCTION_THREAD if vm.campaign => 0x6,
        FUNCTION_THREAD | METHOD_THREAD => 0x2,
        ACTS_CALL_BUILTIN_FUNCTION => 0x8,
        ACTS_CALL_BUILTIN_METHOD => 0x9,
        ACTS_GET_BUILTIN_FUNCTION => 0xa,
        ACTS_GET_BUILTIN_METHOD => 0xb,
        other => other,
    };

    if flags & DEV_CALL != 0 {
        out |= 0x10;
    }

    if flags & (ACTS_USE_FULL_NAMESPACE | FLAT_ARGS) != 0 {
        out |= 0x20;
    }

    out
}

// AscmNodeFunctionCall::LoadData
pub fn call_data(vm: &Vm, op: Op) -> Result<(bool, usize), String> {
    use Op::*;

    let (params, data) = match op {
        ScriptThreadCallPointerEndOn
        | ScriptThreadCallPointer
        | ScriptMethodThreadCallPointer
        | ScriptMethodThreadCallPointerEndOn
        | IwBuiltinFunctionCallPointer
        | IwBuiltinMethodCallPointer => (true, 0),
        ScriptFunctionCallPointer | ScriptMethodCallPointer => (false, 0),
        ScriptThreadCallEndOn | ScriptThreadCall | ScriptMethodThreadCallEndOn | ScriptMethodThreadCall => (true, 4),
        ScriptFunctionCall | ScriptMethodCall => (false, 4),
        CallBuiltinFunction | CallBuiltinMethod => (true, 2),
        IwGetBuiltinFunction | IwGetBuiltinMethod => (false, 2),
        GetResolveFunction => (false, 4),
        _ => return Err(format!("invalid opcode for func call {}", op.name())),
    };

    Ok((params && vm.iw_calls, data))
}

#[derive(Clone, Copy, PartialEq)]
enum Callee {
    Script,
    Function,
    Method,
}

// AscmNodeFunctionCall::SetScriptCall
fn script_call(flags: u32, callee: Callee) -> Op {
    let (method, thread, child) = (flags & FCF_METHOD != 0, flags & FCF_THREAD != 0, flags & FCF_CHILDTHREAD != 0);

    match (callee, flags & FCF_GETTER != 0) {
        (Callee::Script, true) => Op::GetResolveFunction,
        (Callee::Function, true) => Op::IwGetBuiltinFunction,
        (Callee::Method, true) => Op::IwGetBuiltinMethod,
        (Callee::Function, false) => Op::CallBuiltinFunction,
        (Callee::Method, false) => Op::CallBuiltinMethod,
        (Callee::Script, false) => match (method, child, thread) {
            (true, true, _) => Op::ScriptMethodThreadCallEndOn,
            (true, _, true) => Op::ScriptMethodThreadCall,
            (true, ..) => Op::ScriptMethodCall,
            (false, true, _) => Op::ScriptThreadCallEndOn,
            (false, _, true) => Op::ScriptThreadCall,
            (false, ..) => Op::ScriptFunctionCall,
        },
    }
}

fn byte(vm: &Vm, op: Op, pos: Pos) -> Result<u8, Said> {
    vm.table()
        .byte(op)
        .ok_or_else(|| Said::at(pos, format!("can't find opcode {} for {}", op.name(), vm.name)))
}

fn node_op(node: &Placed, settled: &FxMap<u32, Callee>) -> Option<Op> {
    match &node.node {
        Node::Call { op, flags, .. } => match node.link.and_then(|l| settled.get(&l)) {
            Some(&callee) => Some(script_call(*flags, callee)),
            None => Some(*op),
        },
        _ => None,
    }
}

fn size(vm: &Vm, node: &Placed, op: Option<Op>, vars: usize) -> Result<usize, Said> {
    Ok(match &node.node {
        Node::Label(_) => 0,
        Node::Op(_) | Node::RawOp(_) => 1,
        Node::Global(_) => 3,
        Node::Data(_, v) => 1 + v.len(),
        Node::Hash(..) => 9,
        Node::Raw(v) => v.len(),
        Node::Call { .. } => {
            let op = op.unwrap_or(Op::ScriptFunctionCall);
            let (params, data) = call_data(vm, op).map_err(|said| Said::at(node.pos, said))?;

            1 + usize::from(params) + data
        }
        Node::Var(..) => 2,
        Node::Locals { params } => {
            let mut n = 1;
            if *params > 0 {
                n += 1 + (8 + usize::from(vm.param_flags)) * params;
            }

            if vars > *params {
                n += match vm.table().has(Op::IwRegisterVariable) {
                    true => 9 * (vars - params),
                    false => 2 + 8 * (vars - params),
                };
            }

            n
        }
        Node::Jump(..) => 3,
        Node::Switch(_) => 5,
        Node::Cases(cases) => 3 + CASE * cases.len(),
        Node::Lazy { .. } => 17,
    })
}

// FunctionObject::ComputeRelativeLocations
fn write_function(
    vm: &Vm,
    f: &Func,
    base: usize,
    settled: &FxMap<u32, Callee>,
    flocs: &mut FxMap<u32, (usize, Option<Op>)>,
    places: &mut Option<Vec<(u32, Pos)>>,
) -> Result<Vec<u8>, Said> {
    let mut ops = Vec::with_capacity(f.nodes.len());
    let mut rlocs = Vec::with_capacity(f.nodes.len());
    let mut labels: FxMap<u32, usize> = FxMap::default();
    let mut current = 0usize;
    for node in &f.nodes {
        let op = node_op(node, settled);
        rlocs.push(current);

        if let Node::Label(id) = node.node {
            labels.insert(id, current);
        }

        current += size(vm, node, op, f.vars.len())?;
        ops.push(op);
    }

    let lvars = f.vars.len();
    let mut out = Vec::with_capacity(current);
    for ((node, op), &rloc) in f.nodes.iter().zip(&ops).zip(&rlocs) {
        if let Some(link) = node.link {
            flocs.insert(link, (base + rloc, *op));
        }

        if let Some(places) = places
            && !matches!(node.node, Node::Label(_) | Node::Raw(_))
        {
            places.push(((base + rloc) as u32, node.pos));
        }

        match &node.node {
            Node::Label(_) => {}
            Node::Op(op) => out.push(byte(vm, *op, node.pos)?),
            Node::Data(op, v) => {
                out.push(byte(vm, *op, node.pos)?);
                v.write_to(&mut out);
            }
            Node::Hash(op, h) => {
                out.push(byte(vm, *op, node.pos)?);
                out.extend(h.to_le_bytes());
            }
            Node::Raw(v) => v.write_to(&mut out),
            Node::RawOp(v) => out.push(*v as u8),
            Node::Call { flags, params, .. } => {
                let op = op.unwrap_or(Op::ScriptFunctionCall);
                out.push(byte(vm, op, node.pos)?);

                let (with_params, data) = call_data(vm, op).map_err(|said| Said::at(node.pos, said))?;
                let behind = data == 4;
                if with_params && !behind {
                    out.push(*params);
                }

                if flags & FCF_POINTER == 0 {
                    out.extend((0..data).map(|i| i as u8));
                }

                if with_params && behind {
                    out.push(*params);
                }
            }
            Node::Var(op, id) => {
                out.push(byte(vm, *op, node.pos)?);
                out.push(lvars.wrapping_sub(id + 1) as u8);
            }
            Node::Locals { params } => {
                match *params > 0 {
                    true => {
                        out.push(byte(vm, Op::SafeCreateLocalVariables, node.pos)?);
                        out.push(*params as u8);

                        for (var, flag) in f.vars[..*params].iter().zip(&f.var_flags) {
                            out.extend(vm.field(var).to_le_bytes());
                            if vm.param_flags {
                                out.push(*flag);
                            }
                        }
                    }
                    false => out.push(byte(vm, Op::CheckClearParams, node.pos)?),
                }

                if lvars > *params {
                    if let Some(places) = places {
                        places.push(((base + out.len()) as u32, node.pos));
                    }

                    let vars = &f.vars[*params..];
                    let each = vm.table().byte(Op::IwRegisterVariable);
                    if each.is_none() {
                        out.push(byte(vm, Op::IwRegisterMultipleVariables, node.pos)?);
                        out.push(vars.len() as u8);
                    }

                    for var in vars {
                        out.extend(each);
                        out.extend(vm.field(var).to_le_bytes());
                    }
                }
            }
            Node::Jump(op, label) => {
                out.push(byte(vm, *op, node.pos)?);
                let target = labels.get(label).copied().unwrap_or(rloc) as i64;
                let delta = target - (rloc as i64 + 3);
                if !(-65536 < delta && delta < 65536) {
                    return Err(Said::at(node.pos, "max delta size"));
                }

                out.extend((delta as i16).to_le_bytes());
            }
            Node::Switch(label) => {
                out.push(byte(vm, Op::IwSwitch, node.pos)?);
                let table = labels.get(label).copied().unwrap_or(rloc) as i64 + 1;
                out.extend(((table - (rloc as i64 + 5)) as i32).to_le_bytes());
            }
            Node::Cases(cases) => {
                out.push(byte(vm, Op::IwEndSwitch, node.pos)?);
                let count = u16::try_from(cases.len()).map_err(|_| Said::at(node.pos, "too many cases in a switch"))?;
                out.extend(count.to_le_bytes());

                for (n, case) in cases.iter().enumerate() {
                    let target = labels.get(&case.label).copied().unwrap_or(rloc) as i64;
                    let delta = target - (rloc + 3 + CASE * n + 8) as i64;
                    if !(-0x80_0000..0x80_0000).contains(&delta) {
                        return Err(Said::at(node.pos, "max delta size"));
                    }

                    out.extend(case.value.to_le_bytes());
                    out.extend(&(delta as i32).to_le_bytes()[..3]);
                    out.push(case.kind);
                }
            }
            Node::Lazy { .. } => {
                out.push(byte(vm, Op::T8cGetLazyFunction, node.pos)?);
                out.extend([0u8; 16]);
            }
            Node::Global(op) => {
                out.push(byte(vm, *op, node.pos)?);
                out.extend([0u8; 2]);
            }
        }
    }

    Ok(out)
}

pub(super) fn pad_to(data: &mut Vec<u8>, align: usize) {
    while !data.len().is_multiple_of(align) {
        data.push(0);
    }
}

pub fn include_name(name: &str, ends: &str) -> String {
    match name.ends_with(".gsc") || name.ends_with(".csc") || hash::pattern(name.as_bytes()).is_some() {
        true => name.to_string(),
        false => format!("{name}{ends}"),
    }
}

fn notify_checksum(unit: &mut Unit, start: Pos, crc_link: u32) -> Result<(), Said> {
    let vm = unit.vm;
    let crc_name = vm.field(CHECKSUM_EXPORT);
    let (index, made) = unit.exports.entry(crc_name, u64_hash(crc_name), || Func::new(crc_name, 0, 0));
    if !made {
        return Err(Said::at(start, format!("can't register notif checksum export: {CHECKSUM_EXPORT}")));
    }

    let key = (vm.default_checksum as i32).to_string().into_bytes();
    let notified = match vm.checksum_hashed {
        true => Placed {
            node: Node::Data(Op::GetHash, Val::U64((vm.hash)(&key))),
            pos: start,
            link: None,
        },
        false => {
            let hash = hash::std_hash(&key);
            let (s, _) = unit.strings.entry([&*key, b"\0"].concat().into(), hash, Str::default);
            let s = unit.strings.at_mut(s);
            s.nodes.push(crc_link);
            s.force_len = CRC_LEN_PADDING;
            s.crc = true;

            Placed {
                node: Node::Data(Op::GetString, Val::U32(0xFFFF_FFFF)),
                pos: start,
                link: Some(crc_link),
            }
        }
    };

    let mut f = Func::new(crc_name, unit.current_ns, unit.file_ns);
    f.autoexec_order = i64::MIN;
    f.flags = CLASS_VTABLE;
    f.add(start, Node::Op(Op::CheckClearParams));
    f.add(start, Node::Op(Op::PreScriptCall));
    f.nodes.push(notified);
    f.add(start, Node::Op(Op::IwGetLevel));
    f.add(start, Node::Op(Op::IwNotify));
    f.add(start, Node::Op(Op::End));
    *unit.exports.at_mut(index) = f;

    Ok(())
}

fn merge_builtins(list: &mut Vec<Import>) {
    for n in (1..list.len()).rev() {
        let kind_of = |imp: &Import| imp.flags & !(GET_CALL | FLAT_ARGS);
        let (kind, given) = (kind_of(&list[n]), list[n].params);
        let twin = list[..n].iter().position(|imp| kind_of(imp) == kind && imp.params == given);

        if let Some(twin) = twin.filter(|_| kind & 0xF >= ACTS_GET_BUILTIN_FUNCTION) {
            let nodes = list.remove(n).nodes;
            list[twin].nodes.extend(nodes);
            list[twin].nodes.sort_unstable();
        }
    }
}

// CompileObject::Compile
pub fn write(unit: &mut Unit, name: &str) -> Result<Vec<u8>, Said> {
    let vm = unit.vm;
    let start = Pos { file: 0, line: 1, col: 1 };
    let crc_link = u32::MAX;
    if vm.notifies_checksum() {
        notify_checksum(unit, start, crc_link)?;
    }

    let mut settled: FxMap<u32, Callee> = FxMap::default();
    for i in unit.imports.order() {
        let key = *unit.imports.key(i);
        let script = unit.exports.get(&key.1).is_some_and(|f| f.ns == key.0);
        let pos = unit.import_pos.get(&key).copied().unwrap_or(start);
        let shown = || match unit.names.get(&key.1) {
            Some(name) => name.to_string(),
            None => format!("function_{:x}", key.1),
        };

        let list = unit.imports.at_mut(i);
        for imp in list.iter_mut() {
            let kind = imp.flags & 0xF;
            if imp.flags & GET_CALL != 0 && !script {
                imp.flags = (imp.flags & !0xF)
                    | match kind {
                        METHOD => ACTS_CALL_BUILTIN_METHOD,
                        FUNCTION => ACTS_CALL_BUILTIN_FUNCTION,
                        FUNC_METHOD => match names::is_method(vm, unit.heard, key.1) {
                            Some(true) => ACTS_GET_BUILTIN_METHOD,
                            Some(false) => ACTS_GET_BUILTIN_FUNCTION,
                            None => return Err(Said::at(pos, format!("neither the script nor the game has a function {}", shown()))),
                        },
                        _ => return Err(Said::at(pos, threaded_builtin(&shown()))),
                    };
            }

            let callee = match imp.flags & 0xF {
                ACTS_CALL_BUILTIN_FUNCTION | ACTS_GET_BUILTIN_FUNCTION => Callee::Function,
                ACTS_CALL_BUILTIN_METHOD | ACTS_GET_BUILTIN_METHOD => Callee::Method,
                _ => Callee::Script,
            };

            settled.extend(imp.nodes.iter().map(|link| (*link, callee)));
        }

        if !script {
            merge_builtins(list);
        }
    }

    let mut autoexecs = Vec::new();
    let mut others = Vec::new();
    for i in unit.exports.order() {
        match unit.exports.at(i).flags & AUTOEXEC != 0 {
            true => autoexecs.push(i),
            false => others.push(i),
        }
    }

    autoexecs.sort_by_key(|&i| unit.exports.at(i).autoexec_order);

    let mut data = vec![0u8; vm.header()];
    let mut inc_table = 0usize;
    let by_hash: Vec<u64> = unit.includes.iter().filter_map(|inc| hash::pattern(inc.as_bytes())).collect();
    let includes: Vec<u64> = unit
        .includes
        .iter()
        .map(|inc| (hash::path(&include_name(inc, unit.ends)), hash::pattern(inc.as_bytes()).is_some()))
        .filter(|(hash, given)| *given || !by_hash.contains(hash))
        .map(|(hash, _)| hash)
        .collect();

    if !includes.is_empty() {
        inc_table = data.len();
        data.extend(includes.iter().flat_map(|hash| hash.to_le_bytes()));
    }

    let exp_table = data.len();
    data.resize(data.len() + EXPORT_SIZE * unit.exports.len(), 0);
    let cseg = data.len();

    let order: Vec<usize> = autoexecs.iter().chain(&others).copied().collect();
    let mut flocs: FxMap<u32, (usize, Option<Op>)> = FxMap::default();
    for (n, &i) in order.iter().enumerate() {
        pad_to(&mut data, 16);
        data.extend([0u8; 8]);
        let f = unit.exports.at(i);
        let location = data.len();
        let written = write_function(vm, f, location, &settled, &mut flocs, &mut unit.places)?;
        let checksum = crc32(&written);
        data.extend(&written);
        let entry = exp_table + EXPORT_SIZE * n;
        let (crc_at, address_at, params_at, flags_at) = export_at(vm.layout);
        put64(&mut data, entry, f.name);
        put64(&mut data, entry + 8, f.ns);
        put64(&mut data, entry + 16, f.data_name);

        match vm.layout {
            Layout::Jup => put64(&mut data, entry + crc_at, checksum as u64),
            Layout::T10 | Layout::T9 => put32(&mut data, entry + crc_at, checksum),
        }

        put32(&mut data, entry + address_at, location as u32);
        data[entry + params_at] = f.params;
        data[entry + flags_at] = vm.export_flags(f.flags);
    }

    let cseg_size = data.len() - cseg;

    let put_places = |data: &mut Vec<u8>, links: &[u32]| {
        for link in links {
            data.extend((flocs.get(link).map_or(0, |(at, _)| at + 1) as u32).to_le_bytes());
        }
    };

    let put_uses = |data: &mut Vec<u8>, location: u32, links: &[u32]| {
        for chunk in links.chunks(0xFF) {
            data.extend(location.to_le_bytes());
            data.push(chunk.len() as u8);
            data.extend([0u8; 3]);
            put_places(data, chunk);
        }

        links.len().div_ceil(0xFF)
    };

    let mut crc_at = None;
    let mut locations: FxMap<usize, u32> = FxMap::default();
    for i in unit.strings.order() {
        let s = unit.strings.at(i);
        if s.dev {
            continue;
        }

        let location = data.len();
        locations.insert(i, location as u32);

        if s.crc {
            crc_at = Some(location);
        }

        let key = unit.strings.key(i);
        data.extend(&**key);
        data.push(0);

        if key.len() < s.force_len {
            data.resize(data.len() + s.force_len - key.len(), 0);
        }
    }

    let string_refs = data.len();
    let mut string_count = 0usize;
    for i in unit.strings.order() {
        let s = unit.strings.at(i);
        if s.dev {
            continue;
        }

        string_count += put_uses(&mut data, locations[&i], &s.nodes);
    }

    let mut tree_locs: FxMap<usize, u32> = FxMap::default();
    let mut anim_locs: FxMap<(usize, usize), u32> = FxMap::default();
    for t in unit.animtrees.order() {
        tree_locs.insert(t, data.len() as u32);
        data.extend(&*string_bytes(unit.animtrees.key(t)));
        data.push(0);

        let tree = unit.animtrees.at(t);
        for a in tree.anims.order() {
            anim_locs.insert((t, a), data.len() as u32);
            data.extend(&*string_bytes(tree.anims.key(a)));
            data.push(0);
        }
    }

    let anim_refs = data.len();
    let mut anim_count = 0usize;
    for t in unit.animtrees.order() {
        for chunk in unit.animtrees.at(t).animtree.chunks(0xFF) {
            data.extend((chunk.len() as u32).to_le_bytes());
            data.extend(tree_locs[&t].to_le_bytes());
            anim_count += 1;
            put_places(&mut data, chunk);
        }
    }

    let anim_double_refs = data.len();
    let mut anim_double_count = 0usize;
    for t in unit.animtrees.order() {
        let tree = unit.animtrees.at(t);
        for a in tree.anims.order() {
            for chunk in tree.anims.at(a).chunks(0xFF) {
                data.extend((chunk.len() as u32).to_le_bytes());
                data.extend(tree_locs[&t].to_le_bytes());
                data.extend(anim_locs[&(t, a)].to_le_bytes());
                anim_double_count += 1;
                put_places(&mut data, chunk);
            }
        }
    }

    let import_refs = data.len();
    let mut import_count = 0usize;
    for i in unit.imports.order() {
        let (ns, func) = *unit.imports.key(i);
        for imp in unit.imports.at(i) {
            for chunk in imp.nodes.chunks(0xFFFF) {
                data.extend(func.to_le_bytes());
                data.extend(ns.to_le_bytes());
                data.extend((chunk.len() as u16).to_le_bytes());
                data.push(imp.params);
                data.push(import_flags(vm, imp.flags));
                data.extend([0u8; 4]);
                import_count += 1;

                for link in chunk {
                    let (at, op) = flocs.get(link).copied().unwrap_or((0, None));
                    let skip = match op {
                        Some(Op::CallBuiltinFunction | Op::CallBuiltinMethod) if vm.iw_calls => 2,
                        _ => 1,
                    };

                    data.extend(((at + skip) as u32).to_le_bytes());
                }
            }
        }
    }

    let checksum = match vm.default_checksum as i32 {
        0 => {
            let checksum = crc32(&data) as i32;
            if let Some(at) = crc_at {
                let digits = checksum.to_string();
                let n = digits.len().min(CRC_LEN_PADDING - 1);
                data[at..at + n].copy_from_slice(&digits.as_bytes()[..n]);
                data[at + n] = 0;
            }

            checksum
        }
        given => given,
    };

    let dev_refs = data.len();
    let mut dev_count = 0usize;
    for i in unit.strings.order() {
        let s = unit.strings.at(i);
        if !s.dev {
            continue;
        }

        dev_count += put_uses(&mut data, 0, &s.nodes);
    }

    let (string_count_at, checksum_at, string_table_at) = moved(vm.layout);

    put64(&mut data, 0, vm.magic);
    put64(&mut data, at::NAME, hash::path(name));
    put32(&mut data, checksum_at, checksum as u32);
    put16(&mut data, at::INCLUDES_COUNT, includes.len() as u16);
    put32(&mut data, at::INCLUDE_TABLE, inc_table as u32);
    put16(&mut data, string_count_at, string_count as u16);
    put32(&mut data, string_table_at, string_refs as u32);
    put16(&mut data, at::DEVBLOCK_STRING_COUNT, dev_count as u16);
    put32(&mut data, at::DEVBLOCK_STRING_OFFSET, dev_refs as u32);
    put16(&mut data, at::EXPORT_COUNT, unit.exports.len() as u16);
    put32(&mut data, at::EXPORT_OFFSET, exp_table as u32);
    put32(&mut data, at::CSEG_OFFSET, cseg as u32);
    put32(&mut data, at::CSEG_SIZE, cseg_size as u32);
    put16(&mut data, at::IMPORTS_COUNT, import_count as u16);
    put32(&mut data, at::IMPORT_TABLE, import_refs as u32);
    put16(&mut data, at::ANIMTREE_COUNT, anim_double_count as u16);
    put32(&mut data, at::ANIMTREE_OFFSET, anim_double_refs as u32);
    put16(&mut data, at::ANIMTREE_USE_COUNT, anim_count as u16);
    put32(&mut data, at::ANIMTREE_USE_OFFSET, anim_refs as u32);

    let size = data.len() as u32;
    put32(&mut data, at::SIZE1, size);
    if vm.campaign {
        put32(&mut data, at::SIZE2, size);
    }

    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acts::ir::PRIVATE;
    use crate::jup::vm::{MWIII, MWIII_SP};

    #[test]
    fn flags_map_as_the_8b_handler_maps_them() {
        let vm = &super::super::vm::MWIII;
        assert_eq!(vm.export_flags(CLASS_VTABLE), 0x15);
        assert_eq!(vm.export_flags(AUTOEXEC), 0x01);
        assert_eq!(vm.export_flags(PRIVATE), 0x04);
        assert_eq!(vm.export_flags(0), 0);

        assert_eq!(import_flags(&MWIII, FUNCTION | GET_CALL), 0x04);
        assert_eq!(import_flags(&MWIII, METHOD), 0x07);
        assert_eq!(import_flags(&MWIII, FUNC_METHOD | GET_CALL), 0x05);
        assert_eq!(import_flags(&MWIII, FUNCTION_THREAD), 0x02);
        assert_eq!(import_flags(&MWIII, METHOD_THREAD), 0x02);
        assert_eq!(import_flags(&MWIII_SP, FUNCTION_THREAD), 0x06);
        assert_eq!(import_flags(&MWIII_SP, METHOD_THREAD), 0x02);
        assert_eq!(import_flags(&MWIII_SP, METHOD_CHILDTHREAD), 0x01);
        assert_eq!(import_flags(&MWIII, FUNCTION_CHILDTHREAD), 0x01);
        assert_eq!(import_flags(&MWIII, ACTS_CALL_BUILTIN_FUNCTION | GET_CALL), 0x08);
        assert_eq!(import_flags(&MWIII, ACTS_CALL_BUILTIN_METHOD | DEV_CALL), 0x19);
        assert_eq!(import_flags(&MWIII, FUNCTION | ACTS_USE_FULL_NAMESPACE), 0x24);
    }

    #[test]
    fn calls_carry_what_load_data_says() {
        use super::super::vm::{BO6, MWIII};

        assert_eq!(call_data(&MWIII, Op::ScriptFunctionCall), Ok((false, 4)));
        assert_eq!(call_data(&MWIII, Op::ScriptThreadCall), Ok((true, 4)));
        assert_eq!(call_data(&MWIII, Op::CallBuiltinMethod), Ok((true, 2)));
        assert_eq!(call_data(&MWIII, Op::ScriptFunctionCallPointer), Ok((false, 0)));
        assert_eq!(call_data(&MWIII, Op::ScriptThreadCallPointer), Ok((true, 0)));
        assert!(call_data(&MWIII, Op::ClassFunctionCall).is_err());
        assert_eq!(call_data(&BO6, Op::ScriptThreadCall), Ok((false, 4)));
        assert_eq!(call_data(&BO6, Op::CallBuiltinMethod), Ok((false, 2)));
    }

    #[test]
    fn includes_get_their_extension() {
        assert_eq!(include_name("scripts\\mp\\utility", ".gsc"), "scripts\\mp\\utility.gsc");
        assert_eq!(include_name("a.gsc", ".gsc"), "a.gsc");
        assert_eq!(include_name("script_1234", ".gsc"), "script_1234");
    }
}
