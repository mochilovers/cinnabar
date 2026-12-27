use std::rc::Rc;

use super::opcode::Op;
use crate::names::Way;

pub const TEXT: &str = "#text";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vm {
    Jup(u8),
    T10,
    T11,
    Iw10(u8),
    T7,
    T8(u8),
    T9(u8),
}

impl Vm {
    pub fn word(self) -> String {
        match self {
            Vm::Jup(rev) => format!("jup {rev:x}"),
            Vm::T10 => "t10 14".into(),
            Vm::T11 => "t11 1a".into(),
            Vm::Iw10(rev) => format!("iw10 {rev:x}"),
            Vm::T7 => "t7 1b".into(),
            Vm::T8(rev) => format!("t8 {rev:x}"),
            Vm::T9(rev) => format!("t9 {rev:x}"),
        }
    }

    pub fn adds_at_front(self) -> bool {
        matches!(self, Vm::T8(_) | Vm::T9(_))
    }

    pub fn foreach_calls(self) -> bool {
        self.iw()
    }

    pub fn waittill_returns(self) -> bool {
        matches!(self, Vm::T11 | Vm::Iw10(_))
    }

    pub fn iw(self) -> bool {
        matches!(self, Vm::Jup(_) | Vm::T10 | Vm::T11 | Vm::Iw10(_))
    }

    pub fn field_way(self) -> Way {
        match self {
            Vm::Jup(_) => Way::Jup,
            Vm::T10 | Vm::T11 | Vm::Iw10(_) => Way::T10,
            Vm::T7 => Way::T7,
            Vm::T8(_) | Vm::T9(_) => Way::T8,
        }
    }

    pub fn path_way(self) -> Way {
        match self.iw() {
            true => Way::Path,
            false => Way::Hash64,
        }
    }

    pub fn hash_ways(self, prefix: &str) -> &'static [(&'static str, Way)] {
        match (self, prefix) {
            (Vm::Jup(_), "#") => &[("#", Way::Hash64A), ("s", Way::Jup), ("#", Way::Hash64)],
            (Vm::T10 | Vm::T11 | Vm::Iw10(_), "#") => &[("#", Way::Hash64A)],
            (Vm::T7, "#") => &[("#", Way::T7)],
            (_, "#") => &[("#", Way::Hash64)],
            (_, "@") => &[("@", Way::Dvar)],
            (_, "%") => &[("%", Way::Asset)],
            (_, "&") => &[("&", Way::Asset)],
            (_, "t") => &[("t", Way::Tag)],
            (_, "s") => &[("s", Way::T10)],
            (_, "o") => &[("o", Way::Omnvar)],
            (_, TEXT) => &[(TEXT, Way::Text)],
            _ => &[],
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Text {
    Plain(Rc<[u8]>),
    Encrypted(Rc<[u8]>),
    Dev(Rc<[u8]>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Call {
    pub name: u64,
    pub ns: u64,
    pub params: Option<u8>,
    pub path: bool,
    pub qualified: bool,
    pub prefix: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Local {
    pub name: u64,
    pub flags: u8,
}

pub const VAR_ARRAY_REF: u8 = 0x01;
pub const VAR_VARIADIC: u8 = 0x02;
pub const VAR_T9_REF: u8 = 0x04;

#[derive(Clone, Debug, PartialEq)]
pub enum CaseValue {
    Default,
    Int(i64),
    Str(Text),
    Hash(u64, &'static str),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    None,
    Int(i64),
    Float(f32),
    Vector([f32; 3]),
    Floats(Vec<f32>),
    Hash(u64),
    Var(u8),
    Vars(u8, u8),
    Vars3(u8, u8, u8),
    VarField(u8, u64),
    GlobalField(u64, u64),
    Str(Text),
    AnimTree(Text),
    Anim(Text, Text),
    Jump(usize),
    Call(Call),
    Locals(Vec<Local>),
    Count(u8),
    Switch(Vec<(CaseValue, usize)>, usize),
    ClassCall(u8, u64),
    Lazy(u64, u64, u64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Inst {
    pub at: usize,
    pub op: Op,
    pub arg: Arg,
}

pub const LINKED: u8 = 0x01;
pub const AUTOEXEC: u8 = 0x02;
pub const PRIVATE: u8 = 0x04;
pub const CLASS_MEMBER: u8 = 0x08;
pub const CLASS_DESTRUCTOR: u8 = 0x10;
pub const VE: u8 = 0x20;
pub const EVENT: u8 = 0x40;
pub const CLASS_LINKED: u8 = 0x80;

#[derive(Clone, Debug)]
pub struct Function {
    pub name: u64,
    pub ns: u64,
    pub file_ns: u64,
    pub checksum: u64,
    pub address: usize,
    pub params: u8,
    pub flags: u8,
    pub raw_flags: u8,
    pub vtable: bool,
    pub insts: Vec<Inst>,
    pub end: usize,
}

#[derive(Clone, Debug)]
pub struct Script {
    pub vm: Vm,
    pub magic: u64,
    pub name: Name,
    pub size: usize,
    pub checksum: u32,
    pub includes: Vec<Name>,
    pub functions: Vec<Function>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Name {
    Hash(u64),
    Text(Vec<u8>),
}
