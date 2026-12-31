use super::compiler::CLASS_VTABLE;
use super::hash;
use super::opcode::{self, Op, Operand, Table};
use crate::acts::ir::{self, AUTOEXEC, EVENT, PRIVATE, VE};
use crate::bytes::{size_at, u16_at, u64_at};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Jup,
    T10,
    T9,
}

pub const USE_PRE_SCRIPT_CALL: u8 = 1 << 1;
pub const RETURN_VALUE: u8 = 1 << 2;
pub const SELF_PARAM: u8 = 1 << 3;
pub const USE_COUNT: u8 = 1 << 4;
pub const UNPACK: u8 = 1 << 5;
pub const HASH_PARAM: u8 = 1 << 6;

pub struct OpFunc {
    pub name: &'static str,
    pub hash: u64,
    pub usage: &'static str,
    pub op: Op,
    pub flags: u8,
    pub min: usize,
    pub max: usize,
}

impl OpFunc {
    pub fn has(&self, flag: u8) -> bool {
        self.flags & flag == flag
    }
}

macro_rules! funcs {
    ($way:ident; $($name:literal, $usage:literal, $op:ident, $flags:expr, $min:literal..=$max:literal;)*) => {
        &[$(OpFunc {
            name: $name,
            hash: hash::$way($name.as_bytes()),
            usage: $usage,
            op: Op::$op,
            flags: $flags,
            min: $min,
            max: $max,
        }),*]
    };
}

macro_rules! dev_calls {
    ($way:ident; $($name:literal),*) => {
        &[$(hash::$way($name.as_bytes()) & hash::MASK60),*]
    };
}

macro_rules! t9_globals {
    ($($name:literal),*) => {
        &[$((hash::t89_scr($name.as_bytes()), $name, Op::GetGlobal, Some(Op::GetGlobalObject))),*]
    };
}

macro_rules! globals {
    ($way:ident) => {
        &[
            (hash::$way(b"level"), "level", Op::IwGetLevel, None),
            (hash::$way(b"game"), "game", Op::IwGetGame, Some(Op::IwGetGameRef)),
            (hash::$way(b"anim"), "anim", Op::IwGetAnim, None),
        ]
    };
}

const JUP_FUNCS: &[OpFunc] = funcs! {
    jup_scr;
    "waittill", "<caller> waittill(event, var*)", IwSingleWaitTill, SELF_PARAM | UNPACK, 1..=255;
    "isdefined", "isdefined(object) -> bool", IsDefined, RETURN_VALUE, 1..=1;
    "waittillmatch", "<caller> waittillmatch(event, match)", IwWaitTillMatch, SELF_PARAM, 2..=2;
    "notify", "<caller> notify(event, param*)", IwNotify, SELF_PARAM | USE_PRE_SCRIPT_CALL, 1..=255;
    "endon", "<caller> endon(event)", IwSingleEndon, SELF_PARAM, 1..=1;
    "wait", "wait(time)", Wait, 0, 1..=1;
    "waitframe", "waitframe()", IwWaitFrame, 0, 0..=0;
    "getthread", "getthread() -> thread", IwGetThread, RETURN_VALUE, 0..=0;
    "istrue", "istrue(object) -> bool", IwIsTrue, RETURN_VALUE, 1..=1;
    "waittillframeend", "waittillframeend()", WaitTillFrameEnd, 0, 0..=0;
};

const T10_FUNCS: &[OpFunc] = funcs! {
    t10_scr;
    "waittill", "<caller> waittill(event, var*)", IwSingleWaitTill, SELF_PARAM | UNPACK, 1..=255;
    "isdefined", "isdefined(object) -> bool", IsDefined, RETURN_VALUE, 1..=1;
    "notify", "<caller> notify(event, param*)", IwNotify, SELF_PARAM | USE_PRE_SCRIPT_CALL, 1..=255;
    "endon", "<caller> endon(event+)", EndOn, SELF_PARAM | USE_COUNT, 1..=255;
    "wait", "wait(time)", Wait, 0, 1..=1;
    "waitframe", "waitframe()", IwWaitFrame, 0, 0..=0;
    "getthread", "getthread() -> thread", IwGetThread, RETURN_VALUE, 0..=0;
    "istrue", "istrue(object) -> bool", IwIsTrue, RETURN_VALUE, 1..=1;
    "flat_args", "flat_args(array, count) -> bool", T10FlatArgs, RETURN_VALUE, 2..=2;
    "waittillframeend", "waittillframeend()", WaitTillFrameEnd, 0, 0..=0;
    "profilestart", "profilestart()", ProfileStart, 0, 0..=0;
    "profilestop", "profilestop()", ProfileStop, 0, 0..=0;
};

const T11_FUNCS: &[OpFunc] = funcs! {
    t10_scr;
    "waittill", "<caller> waittill(event, var*)", IwSingleWaitTill, SELF_PARAM | UNPACK | RETURN_VALUE, 1..=255;
    "waittillmatch", "<caller> waittillmatch(event, match)", IwWaitTillMatch, SELF_PARAM | RETURN_VALUE, 2..=2;
    "isdefined", "isdefined(object) -> bool", IsDefined, RETURN_VALUE, 1..=1;
    "notify", "<caller> notify(event, param*)", IwNotify, SELF_PARAM | USE_PRE_SCRIPT_CALL, 1..=255;
    "endon", "<caller> endon(event+)", SatEndon, SELF_PARAM | USE_PRE_SCRIPT_CALL, 1..=255;
    "wait", "wait(time)", Wait, 0, 1..=1;
    "waitframe", "waitframe()", IwWaitFrame, 0, 0..=0;
    "getthread", "getthread() -> thread", IwGetThread, RETURN_VALUE, 0..=0;
    "istrue", "istrue(object) -> bool", IwIsTrue, RETURN_VALUE, 1..=1;
    "flat_args", "flat_args(array, count) -> bool", T10FlatArgs, RETURN_VALUE, 2..=2;
    "waittillframeend", "waittillframeend()", WaitTillFrameEnd, 0, 0..=0;
    "profilestart", "profilestart()", ProfileStart, 0, 0..=0;
    "profilestop", "profilestop()", ProfileStop, 0, 0..=0;
};

const T9_FUNCS: &[OpFunc] = funcs! {
    t89_scr;
    "profilestart", "profilestart()", ProfileStart, 0, 0..=0;
    "profilestop", "profilestop()", ProfileStop, 0, 0..=0;
    "pixbeginevent", "pixbeginevent(#\"name\")", PixBeginEvent, HASH_PARAM, 0..=0;
    "pixendevent", "pixendevent()", PixEndEvent, 0, 0..=0;
    "isdefined", "isdefined(object) -> bool", IsDefined, RETURN_VALUE, 1..=1;
    "notify", "<caller> notify(event, param*)", Notify, SELF_PARAM | USE_PRE_SCRIPT_CALL, 1..=255;
    "endon", "<caller> endon(event+)", EndOn, SELF_PARAM | USE_COUNT, 1..=255;
    "endoncallback", "<caller> endoncallback(func, event+)", EndOnCallback, SELF_PARAM | USE_COUNT, 2..=255;
    "endoncallbackparam", "<caller> endoncallback(func, param, event+)", T9EndOnCallbackParam, SELF_PARAM | USE_COUNT, 3..=255;
    "vectorscale", "vectorscale(vector, factor) -> vector", VectorScale, RETURN_VALUE, 2..=2;
    "waittill", "<caller> waittill(event) -> struct", WaitTill, SELF_PARAM | USE_COUNT | RETURN_VALUE, 1..=255;
    "waittillmatch", "<caller> waittillmatch(event, match) -> struct", WaitTillMatch, SELF_PARAM | USE_COUNT | RETURN_VALUE, 2..=255;
    "waittillmatchtimeout", "<caller> waittillmatchtimeout(event, match, timeout) -> struct", WaitTillMatchTimeout, SELF_PARAM | USE_COUNT | RETURN_VALUE, 3..=255;
    "waittilltimeout", "<caller> waittilltimeout(event, timeout) -> struct", WaittillTimeout, SELF_PARAM | USE_COUNT | RETURN_VALUE, 2..=255;
    "wait", "wait(time)", Wait, 0, 1..=1;
    "waitframe", "waitframe(frames)", WaitFrame, 0, 1..=1;
    "waittillframeend", "waittillframeend()", WaitTillFrameEnd, 0, 0..=0;
};

pub const RAW_VTABLE: u8 = 0x15;

pub type Hasher = fn(&[u8]) -> u64;

pub struct Vm {
    pub name: &'static str,
    pub magic: u64,
    pub ir: ir::Vm,
    pub layout: Layout,
    pub table: fn() -> &'static Table,
    // VmInfo::HashField
    pub field: fn(&str) -> u64,
    // VmInfo::HashPath
    pub path: fn(&str) -> u64,
    pub hash: Hasher,
    pub scr: (Op, Hasher),
    pub funcs: &'static [OpFunc],
    pub dev_calls: &'static [u64],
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
    pub marks_flat_args: bool,
    // MW23GSCOBJHandler
    pub campaign: bool,
    // VMF_CLIENT_VM
    pub client: bool,
    // VmInfo::compilerHookFunctionName
    pub compiler_hook: Option<&'static str>,
    pub defines: &'static [&'static str],
}

impl Vm {
    pub fn aligned(&self) -> bool {
        self.layout == Layout::T9
    }

    pub fn table(&self) -> &'static Table {
        (self.table)()
    }

    pub fn field(&self, name: &str) -> u64 {
        (self.field)(name)
    }

    // GOHF_NOTIFY_CRC_STRING
    pub fn notifies_checksum(&self) -> bool {
        !self.campaign
    }

    pub fn operand(&self, op: Op) -> Operand {
        match self.iw_calls {
            true => op.operand(),
            false => op.operand_without_counts(),
        }
    }

    pub fn header(&self) -> usize {
        match self.layout {
            Layout::Jup => 0x60,
            Layout::T10 | Layout::T9 => 0x58,
        }
    }

    pub fn export_flags(&self, flags: u8) -> u8 {
        if flags == CLASS_VTABLE {
            return RAW_VTABLE;
        }

        let mut out = 0;
        if flags & AUTOEXEC != 0 {
            out |= 1;
        }

        if flags & 0x01 != 0 {
            out |= 2;
        }

        if flags & PRIVATE != 0 {
            out |= 4;
        }

        if self.layout != Layout::Jup && flags & EVENT != 0 {
            out |= 0x20;
        }

        if flags & VE != 0 {
            out |= 0x40;
        }

        out
    }

    pub fn export_flags_back(&self, raw: u8) -> u8 {
        if raw == RAW_VTABLE {
            return CLASS_VTABLE;
        }

        let mut out = 0;
        if raw & 1 != 0 {
            out |= AUTOEXEC;
        }

        if raw & 2 != 0 {
            out |= 0x01;
        }

        if raw & 4 != 0 {
            out |= PRIVATE;
        }

        if self.layout != Layout::Jup && raw & 0x20 != 0 {
            out |= EVENT;
        }

        if raw & 0x40 != 0 {
            out |= VE;
        }

        out
    }
}

pub static MWIII: Vm = Vm {
    name: "mwiii",
    magic: 0xa0d4353478b,
    ir: ir::Vm::Jup(0x8b),
    layout: Layout::Jup,
    table: opcode::table,
    field: hash::field,
    path: hash::path,
    hash: hash::hash64a,
    scr: (Op::GetHash, hash::jup_scr),
    funcs: JUP_FUNCS,
    dev_calls: dev_calls!(jup_scr; "assert", "assertmsg", "assertex", "println"),
    globals: globals!(jup_scr),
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
    marks_flat_args: false,
    campaign: false,
    client: false,
    compiler_hook: None,
    defines: &["_SUPPORTS_GCSC", "_JUP", "_PC", "_GSC"],
};

pub static MWIII_SP: Vm = Vm {
    name: "mwiii_sp",
    magic: 0xa0d4353478a,
    ir: ir::Vm::Jup(0x8a),
    table: opcode::mwiii_sp,
    campaign: true,
    ..MWIII
};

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
    path: hash::path,
    hash: hash::hash64a,
    scr: (Op::T10GetScrHash, hash::t10_scr),
    funcs: T10_FUNCS,
    dev_calls: dev_calls!(
        t10_scr;
        "assert",
        "assertmsg",
        "projectplanning_assertmsgcerberusorlater",
        "assertex",
        "println",
        "print"
    ),
    globals: globals!(t10_scr),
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
    marks_flat_args: false,
    campaign: false,
    client: false,
    compiler_hook: None,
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
    marks_flat_args: true,
    defines: &["_SUPPORTS_GCSC", "_T11", "_BLACK_OPS_7", "_GSC"],
    ..BO6
};

const IW10_FUNCS: &[OpFunc] = funcs! {
    t10_scr;
    "waittill", "<caller> waittill(event, var*)", IwSingleWaitTill, SELF_PARAM | UNPACK | RETURN_VALUE, 1..=255;
    "isdefined", "isdefined(object) -> bool", IsDefined, RETURN_VALUE, 1..=1;
    "notify", "<caller> notify(event, param*)", IwNotify, SELF_PARAM | USE_PRE_SCRIPT_CALL, 1..=255;
    "endon", "<caller> endon(event+)", SatEndon, SELF_PARAM | USE_PRE_SCRIPT_CALL, 1..=255;
    "wait", "wait(time)", Wait, 0, 1..=1;
    "waitframe", "waitframe()", IwWaitFrame, 0, 0..=0;
    "getthread", "getthread() -> thread", IwGetThread, RETURN_VALUE, 0..=0;
    "istrue", "istrue(object) -> bool", IwIsTrue, RETURN_VALUE, 1..=1;
    "flat_args", "flat_args(array, count) -> bool", T10FlatArgs, RETURN_VALUE, 2..=2;
    "waittillframeend", "waittillframeend()", WaitTillFrameEnd, 0, 0..=0;
    "profilestart", "profilestart()", ProfileStart, 0, 0..=0;
    "profilestop", "profilestop()", ProfileStop, 0, 0..=0;
};

pub static MW4: Vm = Vm {
    name: "mw4",
    magic: 0xa0d4353471c,
    ir: ir::Vm::Iw10(0x1c),
    table: opcode::mw4,
    funcs: IW10_FUNCS,
    defines: &["_SUPPORTS_GCSC", "_IW10", "_PC", "_GSC"],
    ..BO7
};

pub static MW4_1B: Vm = Vm {
    name: "mw4_1b",
    magic: 0xa0d4353471b,
    ir: ir::Vm::Iw10(0x1b),
    table: opcode::mw4_1b,
    ..MW4
};

pub static MW4_1A: Vm = Vm {
    name: "mw4_1a",
    magic: BO7.magic,
    ir: ir::Vm::Iw10(0x1a),
    table: opcode::mw4_1a,
    defines: &["_SUPPORTS_GCSC", "_T11", "_MODERN_WARFARE_4", "_GSC"],
    ..MW4
};

// OpCodeT938Registry::OpCode
pub static T9: Vm = Vm {
    name: "t9",
    magic: 0x38000a0d43534780,
    ir: ir::Vm::T9(0x38),
    layout: Layout::T9,
    table: opcode::t9,
    field: hash::t9_field,
    path: hash::t9_path,
    hash: hash::hash64,
    scr: (Op::GetHash, hash::t89_scr),
    funcs: T9_FUNCS,
    dev_calls: dev_calls!(t89_scr; "assert", "assertmsg", "errormsg", "throw", "println"),
    globals: t9_globals!("level", "game", "classes", "mission", "anim", "world", "sharedstructs", "memory"),
    datatypes: &[
        "functionptr",
        "scriptfunctionptr",
        "codefunctionptr",
        "string",
        "array",
        "weapon",
        "int",
        "float",
        "vec",
        "class",
        "struct",
        "hash",
    ],
    iw_calls: false,
    param_flags: true,
    full_file_namespace: false,
    istring_hashed: false,
    file_namespace: false,
    event_handler: true,
    vararg: true,
    default_checksum: 0xC97916A2,
    checksum_hashed: false,
    marks_flat_args: false,
    campaign: false,
    client: true,
    compiler_hook: Some("isprofilebuild"),
    defines: &["_SUPPORTS_GCSC", "_T9", "_PC", "_GSC", "_SUPPORTS_LAZYLINK"],
};

pub fn of_bytes(bytes: &[u8]) -> Option<&'static Vm> {
    let magic = u64_at(bytes, 0)?;
    if let Some(vm) = [&MWIII, &MWIII_SP, &BO7, &MW4, &MW4_1B].into_iter().find(|vm| vm.magic == magic) {
        let opens = |vm: &Vm, byte: u8| matches!(vm.table().op(byte), Some(Op::CheckClearParams | Op::SafeCreateLocalVariables));

        return match first_function(bytes).and_then(<[u8]>::first) {
            Some(&byte) if magic == MW4_1A.magic && opens(&MW4_1A, byte) && !opens(&BO7, byte) => Some(&MW4_1A),
            _ => Some(vm),
        };
    }

    if magic != BO6.magic {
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

    match first {
        Some(code) if expect(&BO6_V1, code) && !expect(&BO6, code) => Some(&BO6_V1),
        _ => Some(&BO6),
    }
}

fn first_function(bytes: &[u8]) -> Option<&[u8]> {
    if u16_at(bytes, 0x18)? == 0 {
        return None;
    }

    let table = size_at(bytes, 0x40)?;
    let address = size_at(bytes, table + 0x1C)?;

    bytes.get(address..)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_ops_6s_maps_differ_where_the_platforms_do() {
        assert_eq!(BO6.table().byte(Op::CheckClearParams), Some(0x0b));
        assert_eq!(BO6.table().byte(Op::SafeCreateLocalVariables), Some(0x56));
        assert_eq!(BO6_V1.table().byte(Op::CheckClearParams), Some(0x31));
        assert_eq!(BO6.table().byte(Op::SetLocalVariableCached), Some(0x96));
        assert_eq!(BO6_V1.table().byte(Op::SetLocalVariableCached), Some(0x71));
    }

    #[test]
    fn black_ops_7_has_its_own_map_and_no_param_count_on_endon() {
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
    fn export_flags_go_back_as_they_came() {
        for vm in [&MWIII, &MWIII_SP, &BO6, &BO7, &MW4] {
            for flags in [0, AUTOEXEC, PRIVATE, VE, AUTOEXEC | PRIVATE, CLASS_VTABLE] {
                assert_eq!(vm.export_flags_back(vm.export_flags(flags)), flags, "{} {flags:#x}", vm.name);
            }
        }

        assert_eq!(BO6.export_flags(EVENT), 0x20);
        assert_eq!(BO6.export_flags_back(0x20), EVENT);
        assert_eq!(MWIII.export_flags(EVENT), 0);
    }
}
