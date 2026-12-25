use super::compiler::{AUTOEXEC, CLASS_VTABLE, EVENT, PRIVATE, VE};
use super::hash;
use super::opcode::{self, Op, Operand, Table};
use crate::acts::ir;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout
{
    Jup,
    T10,
}

pub const USE_PRE_SCRIPT_CALL: u8 = 1 << 1;
pub const RETURN_VALUE: u8 = 1 << 2;
pub const SELF_PARAM: u8 = 1 << 3;
pub const USE_COUNT: u8 = 1 << 4;
pub const UNPACK: u8 = 1 << 5;

pub struct OpFunc
{
    pub name: &'static str,
    pub hash: u64,
    pub usage: &'static str,
    pub op: Op,
    pub flags: u8,
    pub min: usize,
    pub max: usize,
}

impl OpFunc
{
    pub fn has(&self, flag: u8) -> bool
    {
        self.flags & flag == flag
    }
}

const JUP_FUNCS: &[OpFunc] = &[
    OpFunc
    {
        name: "waittill",
        hash: hash::jup_scr(b"waittill"),
        usage: "<caller> waittill(event, var*)",
        op: Op::IwSingleWaitTill,
        flags: SELF_PARAM | UNPACK,
        min: 1,
        max: 255,
    },
    OpFunc {
        name: "isdefined",
        hash: hash::jup_scr(b"isdefined"),
        usage: "isdefined(object) -> bool",
        op: Op::IsDefined,
        flags: RETURN_VALUE,
        min: 1,
        max: 1,
    },
    OpFunc {
        name: "notify",
        hash: hash::jup_scr(b"notify"),
        usage: "<caller> notify(event, param*)",
        op: Op::IwNotify,
        flags: SELF_PARAM | USE_PRE_SCRIPT_CALL,
        min: 1,
        max: 255,
    },
    OpFunc {
        name: "endon",
        hash: hash::jup_scr(b"endon"),
        usage: "<caller> endon(event)",
        op: Op::IwSingleEndon,
        flags: SELF_PARAM,
        min: 1,
        max: 1,
    },
    OpFunc {
        name: "wait",
        hash: hash::jup_scr(b"wait"),
        usage: "wait(time)",
        op: Op::Wait,
        flags: 0,
        min: 1,
        max: 1,
    },
    OpFunc {
        name: "waitframe",
        hash: hash::jup_scr(b"waitframe"),
        usage: "waitframe()",
        op: Op::IwWaitFrame,
        flags: 0,
        min: 0,
        max: 0,
    },
    OpFunc {
        name: "getthread",
        hash: hash::jup_scr(b"getthread"),
        usage: "getthread() -> thread",
        op: Op::IwGetThread,
        flags: RETURN_VALUE,
        min: 0,
        max: 0,
    },
    OpFunc {
        name: "istrue",
        hash: hash::jup_scr(b"istrue"),
        usage: "istrue(object) -> bool",
        op: Op::IwIsTrue,
        flags: RETURN_VALUE,
        min: 1,
        max: 1,
    },
    OpFunc {
        name: "waittillframeend",
        hash: hash::jup_scr(b"waittillframeend"),
        usage: "waittillframeend()",
        op: Op::WaitTillFrameEnd,
        flags: 0,
        min: 0,
        max: 0,
    },
];

const T10_FUNCS: &[OpFunc] = &[
    OpFunc
    {
        name: "waittill",
        hash: hash::t10_scr(b"waittill"),
        usage: "<caller> waittill(event, var*)",
        op: Op::IwSingleWaitTill,
        flags: SELF_PARAM | UNPACK,
        min: 1,
        max: 255,
    },
    OpFunc {
        name: "isdefined",
        hash: hash::t10_scr(b"isdefined"),
        usage: "isdefined(object) -> bool",
        op: Op::IsDefined,
        flags: RETURN_VALUE,
        min: 1,
        max: 1,
    },
    OpFunc {
        name: "notify",
        hash: hash::t10_scr(b"notify"),
        usage: "<caller> notify(event, param*)",
        op: Op::IwNotify,
        flags: SELF_PARAM | USE_PRE_SCRIPT_CALL,
        min: 1,
        max: 255,
    },
    OpFunc {
        name: "endon",
        hash: hash::t10_scr(b"endon"),
        usage: "<caller> endon(event+)",
        op: Op::EndOn,
        flags: SELF_PARAM | USE_COUNT,
        min: 1,
        max: 255,
    },
    OpFunc {
        name: "wait",
        hash: hash::t10_scr(b"wait"),
        usage: "wait(time)",
        op: Op::Wait,
        flags: 0,
        min: 1,
        max: 1,
    },
    OpFunc {
        name: "waitframe",
        hash: hash::t10_scr(b"waitframe"),
        usage: "waitframe()",
        op: Op::IwWaitFrame,
        flags: 0,
        min: 0,
        max: 0,
    },
    OpFunc {
        name: "getthread",
        hash: hash::t10_scr(b"getthread"),
        usage: "getthread() -> thread",
        op: Op::IwGetThread,
        flags: RETURN_VALUE,
        min: 0,
        max: 0,
    },
    OpFunc {
        name: "istrue",
        hash: hash::t10_scr(b"istrue"),
        usage: "istrue(object) -> bool",
        op: Op::IwIsTrue,
        flags: RETURN_VALUE,
        min: 1,
        max: 1,
    },
    OpFunc {
        name: "flat_args",
        hash: hash::t10_scr(b"flat_args"),
        usage: "flat_args(array, count) -> bool",
        op: Op::T10FlatArgs,
        flags: RETURN_VALUE,
        min: 2,
        max: 2,
    },
    OpFunc {
        name: "waittillframeend",
        hash: hash::t10_scr(b"waittillframeend"),
        usage: "waittillframeend()",
        op: Op::WaitTillFrameEnd,
        flags: 0,
        min: 0,
        max: 0,
    },
];

const T11_FUNCS: &[OpFunc] = &[
    OpFunc
    {
        name: "waittill",
        hash: hash::t10_scr(b"waittill"),
        usage: "<caller> waittill(event, var*)",
        op: Op::IwSingleWaitTill,
        flags: SELF_PARAM | UNPACK | RETURN_VALUE,
        min: 1,
        max: 255,
    },
    OpFunc {
        name: "isdefined",
        hash: hash::t10_scr(b"isdefined"),
        usage: "isdefined(object) -> bool",
        op: Op::IsDefined,
        flags: RETURN_VALUE,
        min: 1,
        max: 1,
    },
    OpFunc {
        name: "notify",
        hash: hash::t10_scr(b"notify"),
        usage: "<caller> notify(event, param*)",
        op: Op::IwNotify,
        flags: SELF_PARAM | USE_PRE_SCRIPT_CALL,
        min: 1,
        max: 255,
    },
    OpFunc {
        name: "endon",
        hash: hash::t10_scr(b"endon"),
        usage: "<caller> endon(event+)",
        op: Op::SatEndon,
        flags: SELF_PARAM | USE_PRE_SCRIPT_CALL,
        min: 1,
        max: 255,
    },
    OpFunc {
        name: "wait",
        hash: hash::t10_scr(b"wait"),
        usage: "wait(time)",
        op: Op::Wait,
        flags: 0,
        min: 1,
        max: 1,
    },
    OpFunc {
        name: "waitframe",
        hash: hash::t10_scr(b"waitframe"),
        usage: "waitframe()",
        op: Op::IwWaitFrame,
        flags: 0,
        min: 0,
        max: 0,
    },
    OpFunc {
        name: "getthread",
        hash: hash::t10_scr(b"getthread"),
        usage: "getthread() -> thread",
        op: Op::IwGetThread,
        flags: RETURN_VALUE,
        min: 0,
        max: 0,
    },
    OpFunc {
        name: "istrue",
        hash: hash::t10_scr(b"istrue"),
        usage: "istrue(object) -> bool",
        op: Op::IwIsTrue,
        flags: RETURN_VALUE,
        min: 1,
        max: 1,
    },
    OpFunc {
        name: "flat_args",
        hash: hash::t10_scr(b"flat_args"),
        usage: "flat_args(array, count) -> bool",
        op: Op::T10FlatArgs,
        flags: RETURN_VALUE,
        min: 2,
        max: 2,
    },
    OpFunc {
        name: "waittillframeend",
        hash: hash::t10_scr(b"waittillframeend"),
        usage: "waittillframeend()",
        op: Op::WaitTillFrameEnd,
        flags: 0,
        min: 0,
        max: 0,
    },
];

const JUP_DEV_HASHES: &[u64] = &[
    hash::jup_scr(b"assert") & hash::MASK60,
    hash::jup_scr(b"assertmsg") & hash::MASK60,
    hash::jup_scr(b"assertex") & hash::MASK60,
    hash::jup_scr(b"println") & hash::MASK60,
];

const T10_DEV_HASHES: &[u64] = &[
    hash::t10_scr(b"assert") & hash::MASK60,
    hash::t10_scr(b"assertmsg") & hash::MASK60,
    hash::t10_scr(b"projectplanning_assertmsgcerberusorlater") & hash::MASK60,
    hash::t10_scr(b"assertex") & hash::MASK60,
    hash::t10_scr(b"println") & hash::MASK60,
    hash::t10_scr(b"print") & hash::MASK60,
];

const JUP_GLOBALS: [(u64, &'static str, Op, Option<Op>); 3] = [
    (hash::jup_scr(b"level"), "level", Op::IwGetLevel, None),
    (hash::jup_scr(b"game"), "game", Op::IwGetGame, Some(Op::IwGetGameRef)),
    (hash::jup_scr(b"anim"), "anim", Op::IwGetAnim, None),
];

const T10_GLOBALS: [(u64, &'static str, Op, Option<Op>); 3] = [
    (hash::t10_scr(b"level"), "level", Op::IwGetLevel, None),
    (hash::t10_scr(b"game"), "game", Op::IwGetGame, Some(Op::IwGetGameRef)),
    (hash::t10_scr(b"anim"), "anim", Op::IwGetAnim, None),
];

type Hasher = fn(&[u8]) -> u64;

pub struct Vm
{
    pub name: &'static str,
    pub magic: u64,
    pub ir: ir::Vm,
    pub layout: Layout,
    pub table: fn() -> &'static Table,
    // VmInfo::HashField
    pub field: fn(&str) -> u64,
    pub hash: Hasher,
    pub scr: (Op, Hasher),
    pub funcs: &'static [OpFunc],
    pub dev_calls: &'static [&'static str],
    pub dev_call_hashes: &'static [u64],
    pub globals: &'static [(u64, &'static str, Op, Option<Op>)],
    pub datatypes: &'static [&'static str],
    pub iw_calls: bool,
    pub param_flags: bool,
    pub full_file_namespace: bool,
    pub istring_hashed: bool,
    pub file_namespace: bool,
    pub event_handler: bool,
    pub vararg: bool,
    // T10GSCOBJHandler::GetDefaultChecksum
    pub default_checksum: u32,
    pub checksum_hashed: bool,
    pub folds_local_sets: bool,
    pub defines: &'static [&'static str],
}

impl Vm
{
    pub fn table(&self) -> &'static Table
    {
        (self.table)()
    }

    pub fn field(&self, name: &str) -> u64
    {
        (self.field)(name)
    }

    pub fn operand(&self, op: Op) -> Operand
    {
        match self.iw_calls
        {
            true => op.operand(),
            false => op.operand_without_counts(),
        }
    }

    pub fn header(&self) -> usize
    {
        match self.layout
        {
            Layout::Jup => 0x60,
            Layout::T10 => 0x58,
        }
    }

    pub fn export_flags(&self, flags: u8) -> u8
    {
        if flags == CLASS_VTABLE
        {
            return 0x15;
        }
        let mut out = 0;
        if flags & AUTOEXEC != 0
        {
            out |= 1;
        }
        if flags & 0x01 != 0
        {
            out |= 2;
        }
        if flags & PRIVATE != 0
        {
            out |= 4;
        }
        if self.layout == Layout::T10 && flags & EVENT != 0
        {
            out |= 0x20;
        }
        if flags & VE != 0
        {
            out |= 0x40;
        }
        out
    }

    pub fn export_flags_back(&self, raw: u8) -> u8
    {
        if raw == 0x15
        {
            return CLASS_VTABLE;
        }
        let mut out = 0;
        if raw & 1 != 0
        {
            out |= AUTOEXEC;
        }
        if raw & 2 != 0
        {
            out |= 0x01;
        }
        if raw & 4 != 0
        {
            out |= PRIVATE;
        }
        if self.layout == Layout::T10 && raw & 0x20 != 0
        {
            out |= EVENT;
        }
        if raw & 0x40 != 0
        {
            out |= VE;
        }
        out
    }
}

pub static MWIII: Vm = Vm {
    name: "mwiii",
    magic: 0xa0d4353478b,
    ir: ir::Vm::Jup,
    layout: Layout::Jup,
    table: opcode::table,
    field: hash::field,
    hash: hash::hash64,
    scr: (Op::GetHash, hash::jup_scr),
    funcs: JUP_FUNCS,
    dev_calls: &["assert", "assertmsg", "assertex", "println"],
    dev_call_hashes: JUP_DEV_HASHES,
    globals: &JUP_GLOBALS,
    datatypes: &[
        "builtinfunction",
        "builtinmethod",
        "function",
        "string",
        "istring",
        "struct",
        "int",
        "float",
        "vector",
    ],
    iw_calls: true,
    param_flags: false,
    full_file_namespace: true,
    istring_hashed: false,
    file_namespace: true,
    event_handler: false,
    vararg: false,
    default_checksum: 0,
    checksum_hashed: false,
    folds_local_sets: true,
    defines: &["_SUPPORTS_GCSC", "_JUP", "_PC", "_GSC"],
};

const T10_DEV_CALLS: &[&str] = &[
    "assert",
    "assertmsg",
    "projectplanning_assertmsgcerberusorlater",
    "assertex",
    "println",
    "print",
];
const T10_DATATYPES: &[&str] = &[
    "builtinfunction",
    "builtinmethod",
    "function",
    "string",
    "istring",
    "struct",
    "int",
    "float",
    "vector",
    "xhash",
    "xhashasset",
    "istring",
];

pub static BO6: Vm = Vm {
    name: "bo6",
    magic: 0xa0d43534714,
    ir: ir::Vm::T10,
    layout: Layout::T10,
    table: opcode::bo6,
    field: hash::t10_field,
    hash: hash::hash64a,
    scr: (Op::T10GetScrHash, hash::t10_scr),
    funcs: T10_FUNCS,
    dev_calls: T10_DEV_CALLS,
    dev_call_hashes: T10_DEV_HASHES,
    globals: &T10_GLOBALS,
    datatypes: T10_DATATYPES,
    iw_calls: false,
    param_flags: true,
    full_file_namespace: false,
    istring_hashed: true,
    file_namespace: false,
    event_handler: true,
    vararg: true,
    default_checksum: 0x2F6BD24A,
    checksum_hashed: false,
    folds_local_sets: true,
    defines: &["_SUPPORTS_GCSC", "_T10", "_BLACK_OPS_6", "_GSC"],
};

pub static BO6_V1: Vm = Vm {
    name: "bo6_v1",
    table: opcode::bo6_v1,
    defines: &["_SUPPORTS_GCSC", "_T10", "_BLACK_OPS_6_(V1)", "_GSC"],
    ..BO6
};

pub static BO7: Vm = Vm {
    name: "bo7",
    magic: 0xa0d4353471a,
    ir: ir::Vm::T11,
    table: opcode::bo7,
    funcs: T11_FUNCS,
    checksum_hashed: true,
    folds_local_sets: false,
    defines: &["_SUPPORTS_GCSC", "_T11", "_BLACK_OPS_7", "_GSC"],
    ..BO6
};

pub fn of_bytes(bytes: &[u8]) -> Option<&'static Vm>
{
    let magic = u64::from_le_bytes(bytes.get(..8)?.try_into().ok()?);
    if magic == MWIII.magic
    {
        return Some(&MWIII);
    }
    if magic == BO7.magic
    {
        return Some(&BO7);
    }
    if magic != BO6.magic
    {
        return None;
    }
    let expect = |vm: &Vm, code: &[u8]| {
        let t = vm.table();
        code.len() >= 3
            && t.op(code[0]) == Some(Op::CheckClearParams)
            && t.op(code[1]) == Some(Op::PreScriptCall)
            && t.op(code[2]) == Some(Op::GetString)
    };
    let first = first_function(bytes);
    match first
    {
        Some(code) if expect(&BO6_V1, code) && !expect(&BO6, code) => Some(&BO6_V1),
        _ => Some(&BO6),
    }
}

fn first_function(bytes: &[u8]) -> Option<&[u8]>
{
    let u16_at = |at: usize| bytes.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at = |at: usize| bytes.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    if u16_at(0x18)? == 0
    {
        return None;
    }
    let table = u32_at(0x40)? as usize;
    let address = u32_at(table + 0x1C)? as usize;
    bytes.get(address..)
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn black_ops_6s_maps_differ_where_the_platforms_do()
    {
        assert_eq!(BO6.table().byte(Op::CheckClearParams), Some(0x0b));
        assert_eq!(BO6.table().byte(Op::SafeCreateLocalVariables), Some(0x56));
        assert_eq!(BO6_V1.table().byte(Op::CheckClearParams), Some(0x31));
        assert_eq!(BO6.table().byte(Op::SetLocalVariableCached), Some(0x96));
        assert_eq!(BO6_V1.table().byte(Op::SetLocalVariableCached), Some(0x71));
    }

    #[test]
    fn black_ops_7_has_its_own_map_and_no_param_count_on_endon()
    {
        let t = BO7.table();
        assert_eq!(t.byte(Op::CheckClearParams), Some(0x34));
        assert_eq!(t.byte(Op::GetHash), Some(0x82));
        assert_eq!(t.byte(Op::SatEndon), Some(0x84));
        assert_eq!(t.byte(Op::SatGetOmnVarHash), Some(0x56));
        assert!(!t.has(Op::EndOn));
        assert_eq!(BO7.operand(Op::SatEndon), Operand::None);
        assert_eq!(BO7.operand(Op::SatGetOmnVarHash), Operand::U64);
    }

    #[test]
    fn export_flags_go_back_as_they_came()
    {
        for vm in [&MWIII, &BO6, &BO7]
        {
            for flags in [0, AUTOEXEC, PRIVATE, VE, AUTOEXEC | PRIVATE, CLASS_VTABLE]
            {
                assert_eq!(vm.export_flags_back(vm.export_flags(flags)), flags, "{} {flags:#x}", vm.name);
            }
        }
        assert_eq!(BO6.export_flags(EVENT), 0x20);
        assert_eq!(BO6.export_flags_back(0x20), EVENT);
        assert_eq!(MWIII.export_flags(EVENT), 0);
    }
}
