use crate::bytes::Reader;

const MAGIC: u64 = 0x0000_0a0d_4244_4780;

pub struct Gdb<'a> {
    bytes: &'a [u8],
    pub rev: u8,
    pub version: u32,
    pub checksum: u32,
    pub lines: Vec<u32>,
    pub names: Vec<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lines {
    pub name: u64,
    pub ns: u64,
    pub first: u32,
    pub last: u32,
}

pub fn read(bytes: &[u8]) -> Result<Gdb<'_>, String> {
    let r = Reader { bytes };
    let magic = r.u64(0).map_err(|_| "not a script debug file: too short")?;
    if magic & 0x00ff_ffff_ffff_ffff != MAGIC {
        return Err("not a script debug file (magic \\x80GDB\\r\\n\\0)".into());
    }

    let (lines_at, line_count) = (r.off(0x10)?, r.off(0x14)?);
    let (names_at, name_count) = (r.off(0x20)?, r.off(0x24)?);
    if line_count > bytes.len() / 8 || name_count > bytes.len() {
        return Err(format!("debug file counts past its size: {line_count} lines, {name_count} names"));
    }

    let lines = (0..line_count).map(|i| r.u32(lines_at + 8 * i)).collect::<Result<Vec<_>, _>>()?;
    let mut names = Vec::with_capacity(name_count);
    let mut at = names_at;
    for _ in 0..name_count {
        let name = r.cstr(at)?;
        at += name.len() + 1;
        names.push(name.to_vec());
    }

    Ok(Gdb {
        bytes,
        rev: (magic >> 56) as u8,
        version: r.u32(0x08)?,
        checksum: r.u32(0x0C)?,
        lines,
        names,
    })
}

impl Gdb<'_> {
    pub fn text(&self, at: usize) -> Option<Vec<u8>> {
        Reader { bytes: self.bytes }.cstr(at).ok().map(<[u8]>::to_vec)
    }

    pub fn span(&self, start: usize, end: usize) -> Option<(u32, u32)> {
        let inside = |o: &u32| (start..end).contains(&(*o as usize));
        let first = self.lines.iter().position(inside)?;
        let last = self.lines.iter().rposition(inside)?;

        Some((first as u32 + 1, last as u32 + 1))
    }
}
