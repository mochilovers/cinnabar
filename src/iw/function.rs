use std::ops::Range;

use crate::FxMap;
use crate::iw::opcode::Op;
use crate::text::Text;

pub struct Inst {
    pub index: u32,
    pub size: u32,
    pub pos: (u16, u16),
    pub op: Op,
    pub from: u32,
    pub count: u32,
}

impl Inst {
    pub fn operands(&self) -> Range<usize> {
        self.from as usize..(self.from + self.count) as usize
    }
}

pub struct Func {
    pub index: u32,
    pub size: u32,
    pub id: u32,
    pub name: Text,
    pub insts: Vec<Inst>,
    pub data: Vec<Text>,
    pub labels: FxMap<u32, Text>,
}
