use crc32fast::hash as crc32;

use crate::FxMap;
use crate::acts::ir::AUTOEXEC;
use crate::encoding::string_bytes;
use crate::fault::Pos;

use super::compiler::*;
use super::lexer::Said;
use super::object::{CHECKSUM_EXPORT, include_name, pad_to, put16, put32, put64};
use super::opcode::Op;
use super::vm::Vm;

const EXPORT_SIZE: usize = 24;

mod at {
    pub const CHECKSUM: usize = 0x08;
    pub const NAME: usize = 0x10;
    pub const STRING_COUNT: usize = 0x18;
    pub const EXPORT_COUNT: usize = 0x1A;
    pub const IMPORT_COUNT: usize = 0x1C;
    pub const GLOBAL_COUNT: usize = 0x20;
    pub const INCLUDE_COUNT: usize = 0x24;
    pub const DEV_STRING_COUNT: usize = 0x26;
    pub const DEV_STRING_TABLE: usize = 0x28;
    pub const CSEG_OFFSET: usize = 0x2C;
    pub const STRING_TABLE: usize = 0x30;
    pub const INCLUDE_TABLE: usize = 0x34;
    pub const EXPORT_TABLE: usize = 0x38;
    pub const IMPORT_TABLE: usize = 0x3C;
    pub const GLOBAL_TABLE: usize = 0x44;
    pub const SIZE: usize = 0x48;
    pub const CSEG_SIZE: usize = 0x50;
}

#[derive(Clone, Copy, Default)]
struct Place {
    op: u32,
    data: u32,
}

struct Code<'a> {
    vm: &'static Vm,
    out: &'a mut Vec<u8>,
}

impl Code<'_> {
    // AscmNodeOpCode::Write
    fn op(&mut self, op: Op, pos: Pos) -> Result<(), Said> {
        let id = self
            .vm
            .table()
            .id(op)
            .ok_or_else(|| Said::at(pos, format!("can't find opcode {} for {}", op.name(), self.vm.name)))?;

        self.value(Val::U16(id));

        Ok(())
    }

    fn value(&mut self, v: Val) {
        pad_to(self.out, v.len());
        v.write_to(self.out);
    }
}

// T9GSCOBJHandler::MapFlagsImportToInt
fn import_flags(flags: u8) -> u8 {
    let mut out = match flags & 0xF {
        FUNC_METHOD => 0x5,
        FUNCTION => 0x4,
        FUNCTION_THREAD => 0x6,
        FUNCTION_CHILDTHREAD => 0x3,
        METHOD => 0x7,
        METHOD_THREAD => 0x2,
        METHOD_CHILDTHREAD => 0x1,
        other => other,
    };

    if flags & GET_CALL != 0 {
        out |= 0x10;
    }

    if flags & DEV_CALL != 0 {
        out |= 0x20;
    }

    out
}

// FunctionObject::ComputeRelativeLocations
fn write_function(
    vm: &'static Vm,
    f: &Func,
    out: &mut Vec<u8>,
    placed: &mut FxMap<u32, Place>,
    places: &mut Option<Vec<(u32, Pos)>>,
) -> Result<(), Said> {
    let mut code = Code { vm, out };
    let mut labels: Vec<usize> = vec![0; f.label_count()];
    let mut jumps: Vec<(usize, u32, Pos)> = Vec::new();
    for node in &f.nodes {
        let pos = node.pos;
        if let Node::Label(id) = node.node {
            labels[id as usize] = code.out.len();
            continue;
        }

        let start = code.out.len().next_multiple_of(2) as u32;
        if let Some(places) = places
            && !matches!(node.node, Node::Raw(_))
        {
            places.push((start, pos));
        }

        let mut data = 0;
        match &node.node {
            Node::Label(_) => {}
            Node::Op(op) => code.op(*op, pos)?,
            Node::RawOp(id) => code.value(Val::U16(*id)),
            Node::Raw(v) => code.value(*v),
            Node::Data(op, v) => {
                code.op(*op, pos)?;
                code.value(*v);
                data = code.out.len() - v.len();
            }
            Node::Hash(op, hash) => {
                code.op(*op, pos)?;
                code.value(Val::U32(*hash as u32));
            }
            Node::Global(op) => {
                code.op(*op, pos)?;
                data = code.out.len();
                code.value(Val::U16(0));
            }
            // AscmNodeFunctionCall::Write
            Node::Call {
                op,
                flags,
                params,
                ns,
                name,
            } => {
                code.op(*op, pos)?;

                if !matches!(op, Op::GetFunction | Op::GetResolveFunction) {
                    code.value(Val::U8(*params));
                }

                if flags & FCF_POINTER_CLASS != 0 {
                    code.value(Val::U32(*name as u32));
                } else if flags & FCF_POINTER == 0 {
                    code.value(Val::U64(name << 32 | *ns as u32 as u64));
                }
            }
            Node::Var(op, id) => {
                code.op(*op, pos)?;
                code.value(Val::U8(f.vars.len().wrapping_sub(id + 1) as u8));
            }
            // AscmNodeCreateLocalVariables::Write
            Node::Locals { .. } if f.vars.is_empty() => code.op(Op::CheckClearParams, pos)?,
            Node::Locals { .. } => {
                code.op(Op::SafeCreateLocalVariables, pos)?;
                code.value(Val::U8(f.vars.len() as u8));

                for (var, flags) in f.vars.iter().zip(&f.var_flags) {
                    code.value(Val::U32(vm.field(var) as u32));
                    code.value(Val::U8(*flags));
                }
            }
            Node::Jump(op, label) => {
                code.op(*op, pos)?;
                jumps.push((code.out.len(), *label, pos));
                code.value(Val::U16(0));
            }
            Node::Lazy { ns, name, path } => {
                code.op(Op::T8cGetLazyFunction, pos)?;
                code.value(Val::U32(*ns as u32));
                code.value(Val::U32(*name as u32));
                code.out.extend(path.to_le_bytes());
            }
            Node::Switch(_) => code.op(Op::IwSwitch, pos)?,
            Node::Cases(_) => code.op(Op::IwEndSwitch, pos)?,
        }

        if let Some(link) = node.link {
            placed.insert(
                link,
                Place {
                    op: start,
                    data: data as u32,
                },
            );
        }
    }

    // AscmNodeJump::Write
    for (at, label, pos) in jumps {
        let delta = labels[label as usize] as i64 - (at as i64 + 2);
        if !(-65536 < delta && delta < 65536) {
            return Err(Said::at(pos, "max delta size"));
        }

        put16(code.out, at, delta as u16);
    }

    Ok(())
}

// GOHF_NOTIFY_CRC
fn notify_checksum(unit: &mut Unit, start: Pos) -> Result<(), Said> {
    let vm = unit.vm;
    let name = vm.field(CHECKSUM_EXPORT);
    let (index, made) = unit.exports.entry(name, u64_hash(name), || Func::new(name, 0, 0));
    if !made {
        return Err(Said::at(start, format!("can't register notif checksum export: {CHECKSUM_EXPORT}")));
    }

    let mut f = Func::new(name, unit.current_ns, unit.file_ns);
    f.flags = CLASS_VTABLE;
    f.autoexec_order = i64::MIN;
    f.add(start, Node::Op(Op::CheckClearParams));
    f.add(start, Node::Op(Op::PreScriptCall));

    f.add(
        start,
        Node::Data(Op::GetNegUnsignedInteger, Val::U32(vm.default_checksum.wrapping_neg())),
    );

    unit.global_node(&mut f, start, "level", Op::GetGlobal);
    f.add(start, Node::Op(Op::Notify));
    f.add(start, Node::Op(Op::End));
    *unit.exports.at_mut(index) = f;

    Ok(())
}

// GSCOBJHandler::GetStringHeader
fn put_text(data: &mut Vec<u8>, text: &[u8]) {
    data.extend([0x8B, (text.len() + 1) as u8, 0]);
    data.extend(text);
    data.push(0);
}

// CompileObject::Compile
pub fn write(unit: &mut Unit, name: &str) -> Result<Vec<u8>, Said> {
    let vm = unit.vm;
    notify_checksum(unit, Pos { file: 0, line: 1, col: 1 })?;

    let (mut autoexecs, others): (Vec<usize>, Vec<usize>) = unit
        .exports
        .order()
        .into_iter()
        .partition(|&i| unit.exports.at(i).flags & AUTOEXEC != 0);

    autoexecs.sort_by_key(|&i| unit.exports.at(i).autoexec_order);

    let mut data = vec![0u8; vm.header()];
    let include_table = match unit.includes.is_empty() {
        true => 0,
        false => data.len(),
    };

    for include in &unit.includes {
        data.extend((vm.path)(&include_name(include, unit.ends)).to_le_bytes());
    }

    let export_table = data.len();
    data.resize(data.len() + EXPORT_SIZE * unit.exports.len(), 0);
    let cseg = data.len();

    let mut placed: FxMap<u32, Place> = FxMap::default();
    for (n, i) in autoexecs.into_iter().chain(others).enumerate() {
        pad_to(&mut data, 16);
        data.extend([0u8; 8]);
        let f = unit.exports.at(i);
        let location = data.len();
        write_function(vm, f, &mut data, &mut placed, &mut unit.places)?;
        let checksum = crc32(&data[location..]);
        let entry = export_table + EXPORT_SIZE * n;

        for (i, word) in [checksum, location as u32, f.name as u32, f.ns as u32, f.data_name as u32]
            .into_iter()
            .enumerate()
        {
            put32(&mut data, entry + 4 * i, word);
        }

        data[entry + 20] = f.params;
        data[entry + 21] = vm.export_flags(f.flags);
    }

    let cseg_size = data.len() - cseg;

    let put_places = |data: &mut Vec<u8>, links: &[u32]| {
        for link in links {
            data.extend(placed.get(link).copied().unwrap_or_default().data.to_le_bytes());
        }
    };

    let put_uses = |data: &mut Vec<u8>, location: u32, links: &[u32]| {
        for chunk in links.chunks(0xFF) {
            data.extend(location.to_le_bytes());
            data.extend([chunk.len() as u8, 0, 0, 0]);
            put_places(data, chunk);
        }

        links.len().div_ceil(0xFF)
    };

    let (dev, live): (Vec<usize>, Vec<usize>) = unit.strings.order().into_iter().partition(|&i| unit.strings.at(i).dev);
    let mut locations = Vec::with_capacity(live.len());
    for &i in &live {
        locations.push(data.len() as u32);
        put_text(&mut data, unit.strings.key(i));
    }

    let string_table = data.len();
    let mut string_count = 0;
    for (&i, location) in live.iter().zip(locations) {
        string_count += put_uses(&mut data, location, &unit.strings.at(i).nodes);
    }

    for i in unit.animtrees.order() {
        put_text(&mut data, &string_bytes(unit.animtrees.key(i)));
    }

    let global_table = data.len();
    let mut global_count = 0;
    for i in unit.globals.order() {
        for chunk in unit.globals.at(i).chunks(0xFF) {
            data.extend((vm.field(unit.globals.key(i)) as u32).to_le_bytes());
            data.extend((chunk.len() as u32).to_le_bytes());
            put_places(&mut data, chunk);
            global_count += 1;
        }
    }

    let import_table = data.len();
    let mut import_count = 0;
    for i in unit.imports.order() {
        let (ns, name) = *unit.imports.key(i);
        for import in unit.imports.at(i) {
            for chunk in import.nodes.chunks(0xFFFF) {
                data.extend((name as u32).to_le_bytes());
                data.extend((ns as u32).to_le_bytes());
                data.extend((chunk.len() as u16).to_le_bytes());
                data.extend([import.params, import_flags(import.flags)]);
                import_count += 1;

                for link in chunk {
                    data.extend(placed.get(link).copied().unwrap_or_default().op.to_le_bytes());
                }
            }
        }
    }

    let dev_table = data.len();
    let mut dev_count = 0;
    for i in dev {
        dev_count += put_uses(&mut data, 0, &unit.strings.at(i).nodes);
    }

    put64(&mut data, 0, vm.magic);
    put64(&mut data, at::NAME, (vm.path)(name));
    put32(&mut data, at::CHECKSUM, vm.default_checksum);

    for (at, count) in [
        (at::STRING_COUNT, string_count),
        (at::EXPORT_COUNT, unit.exports.len()),
        (at::IMPORT_COUNT, import_count),
        (at::GLOBAL_COUNT, global_count),
        (at::INCLUDE_COUNT, unit.includes.len()),
        (at::DEV_STRING_COUNT, dev_count),
    ] {
        put16(&mut data, at, count as u16);
    }

    let size = data.len();
    for (at, place) in [
        (at::DEV_STRING_TABLE, dev_table),
        (at::CSEG_OFFSET, cseg),
        (at::STRING_TABLE, string_table),
        (at::INCLUDE_TABLE, include_table),
        (at::EXPORT_TABLE, export_table),
        (at::IMPORT_TABLE, import_table),
        (at::GLOBAL_TABLE, global_table),
        (at::SIZE, size),
        (at::CSEG_SIZE, cseg_size),
    ] {
        put32(&mut data, at, place as u32);
    }

    Ok(data)
}
