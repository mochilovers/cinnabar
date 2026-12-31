use crate::FxMap;

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Assembly {
    pub routines: Vec<Routine>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Routine {
    pub name: String,
    pub offset: u32,
    pub size: u32,
    pub instructions: Vec<Instruction>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instruction {
    pub offset: u32,
    pub size: u32,
    pub opcode: u16,
    pub name: &'static str,
    pub line: u32,
    pub col: u32,
    pub operands: Vec<String>,
}

impl Assembly {
    pub fn at(&self, offset: u32) -> Option<(&Routine, &Instruction)> {
        let routine = holds(&self.routines, offset, |r| (r.offset, r.size))?;
        let instruction = holds(&routine.instructions, offset, |i| (i.offset, i.size))?;

        Some((routine, instruction))
    }
}

fn holds<T>(list: &[T], offset: u32, span: impl Fn(&T) -> (u32, u32)) -> Option<&T> {
    let after = list.partition_point(|entry| span(entry).0 <= offset);
    let entry = &list[after.checked_sub(1)?];
    let (start, size) = span(entry);

    (offset - start < size).then_some(entry)
}

pub(crate) fn places(devmap: &[u8], past: u32) -> FxMap<u32, (u32, u32)> {
    let Some((count, rows)) = devmap.split_first_chunk() else {
        return FxMap::default();
    };

    rows.as_chunks()
        .0
        .iter()
        .take(u32::from_le_bytes(*count) as usize)
        .map(|&[a, b, c, d, line, line_high, col, col_high]| {
            let at = u32::from_le_bytes([a, b, c, d]);
            let line = u16::from_le_bytes([line, line_high]) as u32;
            let col = u16::from_le_bytes([col, col_high]) as u32;

            (at.wrapping_sub(past), (line, col))
        })
        .collect()
}
