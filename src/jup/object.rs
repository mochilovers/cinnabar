use crate::FxMap;
use crate::fault::Pos;

use super::compiler::*;
use super::hash::{self, crc32};
use super::lexer::Said;
use super::opcode::Op;
use super::vm::{Layout, Vm};

pub const EXPORT_SIZE: usize = 40;
pub const IMPORT_SIZE: usize = 24;
const CRC_LEN_PADDING: usize = 21;

pub mod at
{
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
    pub const STRING_TABLE: usize = 0x58;
}

pub mod at_t10
{
    pub const STRING_COUNT: usize = 0x22;
    pub const CHECKSUM: usize = 0x24;
    pub const STRING_TABLE: usize = 0x54;
}

pub fn moved(layout: Layout) -> (usize, usize, usize)
{
    match layout
    {
        Layout::Jup => (at::STRING_COUNT, at::CHECKSUM, at::STRING_TABLE),
        Layout::T10 => (at_t10::STRING_COUNT, at_t10::CHECKSUM, at_t10::STRING_TABLE),
    }
}

pub fn export_at(layout: Layout) -> (usize, usize, usize, usize)
{
    match layout
    {
        Layout::Jup => (24, 32, 36, 37),
        Layout::T10 => (24, 28, 32, 33),
    }
}

fn put16(data: &mut [u8], at: usize, v: u16)
{
    data[at..at + 2].copy_from_slice(&v.to_le_bytes());
}

fn put32(data: &mut [u8], at: usize, v: u32)
{
    data[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

fn put64(data: &mut [u8], at: usize, v: u64)
{
    data[at..at + 8].copy_from_slice(&v.to_le_bytes());
}

// MW23BGSCOBJHandler::MapFlagsImportToInt
pub fn import_flags(flags: u8) -> u8
{
    let mut out = match flags & 0xF
    {
        FUNC_METHOD => 0x5,
        FUNCTION => 0x4,
        METHOD => 0x7,
        METHOD_CHILDTHREAD | FUNCTION_CHILDTHREAD => 0x1,
        FUNCTION_THREAD | METHOD_THREAD => 0x2,
        ACTS_CALL_BUILTIN_FUNCTION => 0x8,
        ACTS_CALL_BUILTIN_METHOD => 0x9,
        0x8 => 0xa,
        0xa => 0xb,
        other => other,
    };
    if flags & DEV_CALL != 0
    {
        out |= 0x10;
    }
    if flags & ACTS_USE_FULL_NAMESPACE != 0
    {
        out |= 0x20;
    }
    out
}

// AscmNodeFunctionCall::LoadData
pub fn call_data(vm: &Vm, op: Op) -> Result<(bool, usize), String>
{
    use Op::*;
    let (params, data) = match op
    {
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

// AscmNodeFunctionCall::SetScriptCall
fn script_call(vm: &Vm, flags: u32, script: bool) -> Result<Op, String>
{
    if flags & FCF_GETTER != 0
    {
        return match script || !vm.table().has(Op::IwGetBuiltinFunction)
        {
            true => Ok(Op::GetResolveFunction),
            false => Err("builtin getters not implemented for this vm".to_string()),
        };
    }
    let (method, thread, child) = (flags & FCF_METHOD != 0, flags & FCF_THREAD != 0, flags & FCF_CHILDTHREAD != 0);
    Ok(match (script, method, child, thread)
    {
        (true, true, true, _) => Op::ScriptMethodThreadCallEndOn,
        (true, true, _, true) => Op::ScriptMethodThreadCall,
        (true, true, ..) => Op::ScriptMethodCall,
        (true, false, true, _) => Op::ScriptThreadCallEndOn,
        (true, false, _, true) => Op::ScriptThreadCall,
        (true, false, ..) => Op::ScriptFunctionCall,
        (false, true, ..) => Op::CallBuiltinMethod,
        (false, false, ..) => Op::CallBuiltinFunction,
    })
}

fn byte(vm: &Vm, op: Op, pos: Pos) -> Result<u8, Said>
{
    vm.table().byte(op).ok_or_else(|| Said {
        pos,
        said: format!("can't find opcode {} for {}", op.name(), vm.name),
    })
}

fn node_op(vm: &Vm, node: &Placed, settled: &FxMap<u32, bool>) -> Result<Option<Op>, Said>
{
    Ok(match &node.node
    {
        Node::Call { op, flags, .. } => match node.link.and_then(|l| settled.get(&l))
        {
            Some(&script) => Some(script_call(vm, *flags, script).map_err(|said| Said { pos: node.pos, said })?),
            None => Some(*op),
        },
        _ => None,
    })
}

fn size(vm: &Vm, node: &Placed, op: Option<Op>) -> Result<usize, Said>
{
    Ok(match &node.node
    {
        Node::Label(_) => 0,
        Node::Op(_) | Node::RawOp(_) => 1,
        Node::Data(_, v) => 1 + v.len(),
        Node::Hash(..) => 9,
        Node::Raw(b) => b.len(),
        Node::Call { .. } =>
        {
            let op = op.unwrap_or(Op::ScriptFunctionCall);
            let (params, data) = call_data(vm, op).map_err(|said| Said { pos: node.pos, said })?;
            1 + usize::from(params) + data
        }
        Node::Var(..) => 2,
        Node::Locals { vars, params, .. } =>
        {
            let mut n = 1;
            if *params > 0
            {
                n += 1 + (8 + usize::from(vm.param_flags)) * params;
            }
            if vars.len() > *params
            {
                n += 2 + 8 * (vars.len() - params);
            }
            n
        }
        Node::Jump(..) => 3,
        Node::Lazy => 17,
    })
}

// FunctionObject::ComputeRelativeLocations
fn write_function(
    vm: &Vm,
    f: &Func,
    base: usize,
    settled: &FxMap<u32, bool>,
    flocs: &mut FxMap<u32, (usize, Option<Op>)>,
) -> Result<Vec<u8>, Said>
{
    let mut ops = Vec::with_capacity(f.nodes.len());
    let mut rlocs = Vec::with_capacity(f.nodes.len());
    let mut labels: FxMap<u32, usize> = FxMap::default();
    let mut current = 0usize;
    for node in &f.nodes
    {
        let op = node_op(vm, node, settled)?;
        rlocs.push(current);
        if let Node::Label(id) = node.node
        {
            labels.insert(id, current);
        }
        current += size(vm, node, op)?;
        ops.push(op);
    }
    let lvars = f.vars.len();
    let mut out = Vec::with_capacity(current);
    for ((node, op), &rloc) in f.nodes.iter().zip(&ops).zip(&rlocs)
    {
        if let Some(link) = node.link
        {
            flocs.insert(link, (base + rloc, *op));
        }
        match &node.node
        {
            Node::Label(_) => {}
            Node::Op(op) => out.push(byte(vm, *op, node.pos)?),
            Node::Data(op, v) =>
            {
                out.push(byte(vm, *op, node.pos)?);
                v.write_to(&mut out);
            }
            Node::Hash(op, h) =>
            {
                out.push(byte(vm, *op, node.pos)?);
                out.extend(h.to_le_bytes());
            }
            Node::Raw(b) => out.extend(b),
            Node::RawOp(v) => out.push(*v as u8),
            Node::Call { flags, params, .. } =>
            {
                let op = op.unwrap_or(Op::ScriptFunctionCall);
                out.push(byte(vm, op, node.pos)?);
                let (with_params, data) = call_data(vm, op).map_err(|said| Said { pos: node.pos, said })?;
                if with_params
                {
                    out.push(*params);
                }
                if flags & FCF_POINTER == 0
                {
                    out.extend((0..data).map(|i| i as u8));
                }
            }
            Node::Var(op, id) =>
            {
                out.push(byte(vm, *op, node.pos)?);
                out.push(lvars.wrapping_sub(id + 1) as u8);
            }
            Node::Locals { vars, flags, params } =>
            {
                match *params > 0
                {
                    true =>
                    {
                        out.push(byte(vm, Op::SafeCreateLocalVariables, node.pos)?);
                        out.push(*params as u8);
                        for (var, flag) in vars[..*params].iter().zip(flags)
                        {
                            out.extend(vm.field(var).to_le_bytes());
                            if vm.param_flags
                            {
                                out.push(*flag);
                            }
                        }
                    }
                    false => out.push(byte(vm, Op::CheckClearParams, node.pos)?),
                }
                if vars.len() > *params
                {
                    out.push(byte(vm, Op::IwRegisterMultipleVariables, node.pos)?);
                    out.push((vars.len() - params) as u8);
                    for var in &vars[*params..]
                    {
                        out.extend(vm.field(var).to_le_bytes());
                    }
                }
            }
            Node::Jump(op, label) =>
            {
                out.push(byte(vm, *op, node.pos)?);
                let target = labels.get(label).copied().unwrap_or(rloc) as i64;
                let delta = target - (rloc as i64 + 3);
                if !(-65536 < delta && delta < 65536)
                {
                    return Err(Said {
                        pos: node.pos,
                        said: "max delta size".to_string(),
                    });
                }
                out.extend((delta as i16).to_le_bytes());
            }
            Node::Lazy =>
            {
                out.push(byte(vm, Op::T8cGetLazyFunction, node.pos)?);
                out.extend([0u8; 16]);
            }
        }
    }
    Ok(out)
}

fn pad_to(data: &mut Vec<u8>, align: usize)
{
    while !data.len().is_multiple_of(align)
    {
        data.push(0);
    }
}

fn include_name(name: &str) -> String
{
    match name.ends_with(".gsc") || name.ends_with(".csc") || name.starts_with("script_")
    {
        true => name.to_string(),
        false => format!("{name}.gsc"),
    }
}

// CompileObject::Compile
pub fn write(unit: &mut Unit, name: &str) -> Result<Vec<u8>, Said>
{
    let vm = unit.vm;
    let crc_name = vm.field("$notif_checkum");
    let start = Pos { file: 0, line: 1, col: 1 };
    let (index, made) = unit.exports.entry(crc_name, u64_hash(crc_name), || Func::new(crc_name, 0, 0));
    if !made
    {
        return Err(Said {
            pos: start,
            said: "can't register notif checksum export: $notif_checkum".to_string(),
        });
    }
    let crc_link = u32::MAX;
    {
        let key = (vm.default_checksum as i32).to_string().into_bytes();
        let notified = match vm.checksum_hashed
        {
            true => Placed {
                node: Node::Data(Op::GetHash, Val::U64((vm.hash)(&key))),
                pos: start,
                link: None,
            },
            false =>
            {
                let (s, _) = unit.strings.entry(key.clone(), hash::std_hash(&key), Str::default);
                let s = unit.strings.at_mut(s);
                if s.nodes.is_empty() || s.dev
                {
                    s.dev = false;
                }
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
    }

    let mut settled: FxMap<u32, bool> = FxMap::default();
    for i in unit.imports.order()
    {
        let key = *unit.imports.key(i);
        let script = unit.exports.get(&key.1).is_some_and(|f| f.ns == key.0);
        let pos = unit.import_pos.get(&key).copied().unwrap_or(start);
        let shown = || unit.names.get(&key.1).cloned().unwrap_or_else(|| format!("function_{:x}", key.1));
        for imp in unit.imports.at_mut(i)
        {
            if imp.flags & GET_CALL == 0
            {
                for &link in &imp.nodes
                {
                    settled.insert(link, true);
                }
                continue;
            }
            let kind = imp.flags & 0xF;
            if kind == FUNC_METHOD && !script
            {
                return Err(Said {
                    pos,
                    said: "getter for builtin methods not implemented in this vm yet".to_string(),
                });
            }
            if !script
            {
                if matches!(kind, FUNCTION_CHILDTHREAD | FUNCTION_THREAD | METHOD_CHILDTHREAD | METHOD_THREAD)
                {
                    return Err(Said {
                        pos,
                        said: format!("usage of thread modifier on a builtin call {}", shown()),
                    });
                }
                imp.flags = (imp.flags & !0xF)
                    | match kind
                    {
                        METHOD => ACTS_CALL_BUILTIN_METHOD,
                        FUNCTION => ACTS_CALL_BUILTIN_FUNCTION,
                        _ =>
                        {
                            return Err(Said {
                                pos,
                                said: format!("unknown builtin call {kind} {}", shown()),
                            });
                        }
                    };
            }
            for &link in &imp.nodes
            {
                settled.insert(link, script);
            }
        }
    }

    let mut autoexecs = Vec::new();
    let mut others = Vec::new();
    for i in unit.exports.order()
    {
        match unit.exports.at(i).flags & AUTOEXEC != 0
        {
            true => autoexecs.push(i),
            false => others.push(i),
        }
    }
    autoexecs.sort_by_key(|&i| unit.exports.at(i).autoexec_order);

    let mut data = vec![0u8; vm.header()];
    let mut inc_table = 0usize;
    if !unit.includes.is_empty()
    {
        inc_table = data.len();
        for inc in &unit.includes
        {
            data.extend(hash::path(&include_name(inc)).to_le_bytes());
        }
    }
    let exp_table = data.len();
    data.resize(data.len() + EXPORT_SIZE * unit.exports.len(), 0);
    let cseg = data.len();

    let order: Vec<usize> = autoexecs.iter().chain(&others).copied().collect();
    let mut flocs: FxMap<u32, (usize, Option<Op>)> = FxMap::default();
    for (n, &i) in order.iter().enumerate()
    {
        pad_to(&mut data, 16);
        data.extend([0u8; 8]);
        let f = unit.exports.at(i);
        let location = data.len();
        let written = write_function(vm, f, location, &settled, &mut flocs)?;
        let checksum = crc32(&written);
        data.extend(&written);
        let entry = exp_table + EXPORT_SIZE * n;
        let (crc_at, address_at, params_at, flags_at) = export_at(vm.layout);
        put64(&mut data, entry, f.name);
        put64(&mut data, entry + 8, f.ns);
        put64(&mut data, entry + 16, f.data_name);
        match vm.layout
        {
            Layout::Jup => put64(&mut data, entry + crc_at, checksum as u64),
            Layout::T10 => put32(&mut data, entry + crc_at, checksum),
        }
        put32(&mut data, entry + address_at, location as u32);
        data[entry + params_at] = f.params;
        data[entry + flags_at] = vm.export_flags(f.flags);
    }
    let cseg_size = data.len() - cseg;

    let data_loc = |link: &u32| flocs.get(link).map_or(0, |(at, _)| at + 1) as u32;

    let mut crc_at = None;
    let mut locations: FxMap<usize, u32> = FxMap::default();
    for i in unit.strings.order()
    {
        let s = unit.strings.at(i);
        if s.dev
        {
            continue;
        }
        let location = data.len();
        locations.insert(i, location as u32);
        if s.crc
        {
            crc_at = Some(location);
        }
        let key = unit.strings.key(i);
        data.extend(key);
        data.push(0);
        if key.len() < s.force_len
        {
            data.resize(data.len() + s.force_len - key.len(), 0);
        }
    }
    let string_refs = data.len();
    let mut string_count = 0usize;
    for i in unit.strings.order()
    {
        let s = unit.strings.at(i);
        if s.dev
        {
            continue;
        }
        for chunk in s.nodes.chunks(0xFF)
        {
            data.extend(locations[&i].to_le_bytes());
            data.push(chunk.len() as u8);
            data.extend([0u8; 3]);
            string_count += 1;
            for link in chunk
            {
                data.extend(data_loc(link).to_le_bytes());
            }
        }
    }

    let mut tree_locs: FxMap<usize, u32> = FxMap::default();
    let mut anim_locs: FxMap<(usize, usize), u32> = FxMap::default();
    for t in unit.animtrees.order()
    {
        tree_locs.insert(t, data.len() as u32);
        data.extend(unit.animtrees.key(t).as_bytes());
        data.push(0);
        let tree = unit.animtrees.at(t);
        for a in tree.anims.order()
        {
            anim_locs.insert((t, a), data.len() as u32);
            data.extend(tree.anims.key(a).as_bytes());
            data.push(0);
        }
    }
    let anim_refs = data.len();
    let mut anim_count = 0usize;
    for t in unit.animtrees.order()
    {
        for chunk in unit.animtrees.at(t).animtree.chunks(0xFF)
        {
            data.extend((chunk.len() as u32).to_le_bytes());
            data.extend(tree_locs[&t].to_le_bytes());
            anim_count += 1;
            for link in chunk
            {
                data.extend(data_loc(link).to_le_bytes());
            }
        }
    }
    let anim_double_refs = data.len();
    let mut anim_double_count = 0usize;
    for t in unit.animtrees.order()
    {
        let tree = unit.animtrees.at(t);
        for a in tree.anims.order()
        {
            for chunk in tree.anims.at(a).chunks(0xFF)
            {
                data.extend((chunk.len() as u32).to_le_bytes());
                data.extend(tree_locs[&t].to_le_bytes());
                data.extend(anim_locs[&(t, a)].to_le_bytes());
                anim_double_count += 1;
                for link in chunk
                {
                    data.extend(data_loc(link).to_le_bytes());
                }
            }
        }
    }

    let import_refs = data.len();
    let mut import_count = 0usize;
    for i in unit.imports.order()
    {
        let (ns, func) = *unit.imports.key(i);
        for imp in unit.imports.at(i)
        {
            for chunk in imp.nodes.chunks(0xFFFF)
            {
                data.extend(func.to_le_bytes());
                data.extend(ns.to_le_bytes());
                data.extend((chunk.len() as u16).to_le_bytes());
                data.push(imp.params);
                data.push(import_flags(imp.flags));
                data.extend([0u8; 4]);
                import_count += 1;
                for link in chunk
                {
                    let (at, op) = flocs.get(link).copied().unwrap_or((0, None));
                    let skip = match op
                    {
                        Some(Op::CallBuiltinFunction | Op::CallBuiltinMethod) if vm.iw_calls => 2,
                        _ => 1,
                    };
                    data.extend(((at + skip) as u32).to_le_bytes());
                }
            }
        }
    }

    let checksum = match vm.default_checksum as i32
    {
        0 =>
        {
            let checksum = crc32(&data) as i32;
            if let Some(at) = crc_at
            {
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
    for i in unit.strings.order()
    {
        let s = unit.strings.at(i);
        if !s.dev
        {
            continue;
        }
        for chunk in s.nodes.chunks(0xFF)
        {
            data.extend(0u32.to_le_bytes());
            data.push(chunk.len() as u8);
            data.extend([0u8; 3]);
            dev_count += 1;
            for link in chunk
            {
                data.extend(data_loc(link).to_le_bytes());
            }
        }
    }

    let (string_count_at, checksum_at, string_table_at) = moved(vm.layout);
    put64(&mut data, 0, vm.magic);
    put64(&mut data, at::NAME, hash::path(name));
    put32(&mut data, checksum_at, checksum as u32);
    put16(&mut data, at::INCLUDES_COUNT, unit.includes.len() as u16);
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
    Ok(data)
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn flags_map_as_the_8b_handler_maps_them()
    {
        let vm = &super::super::vm::MWIII;
        assert_eq!(vm.export_flags(CLASS_VTABLE), 0x15);
        assert_eq!(vm.export_flags(AUTOEXEC), 0x01);
        assert_eq!(vm.export_flags(PRIVATE), 0x04);
        assert_eq!(vm.export_flags(0), 0);
        assert_eq!(import_flags(FUNCTION | GET_CALL), 0x04);
        assert_eq!(import_flags(METHOD), 0x07);
        assert_eq!(import_flags(FUNC_METHOD | GET_CALL), 0x05);
        assert_eq!(import_flags(FUNCTION_THREAD), 0x02);
        assert_eq!(import_flags(METHOD_THREAD), 0x02);
        assert_eq!(import_flags(FUNCTION_CHILDTHREAD), 0x01);
        assert_eq!(import_flags(ACTS_CALL_BUILTIN_FUNCTION | GET_CALL), 0x08);
        assert_eq!(import_flags(ACTS_CALL_BUILTIN_METHOD | DEV_CALL), 0x19);
        assert_eq!(import_flags(FUNCTION | ACTS_USE_FULL_NAMESPACE), 0x24);
    }

    #[test]
    fn calls_carry_what_load_data_says()
    {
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
    fn includes_get_their_extension()
    {
        assert_eq!(include_name("scripts\\mp\\utility"), "scripts\\mp\\utility.gsc");
        assert_eq!(include_name("a.gsc"), "a.gsc");
        assert_eq!(include_name("script_1234"), "script_1234");
    }
}
