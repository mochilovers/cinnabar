use crate::fault::{Done, Fault};
use crate::iw::opcode::{self, Op};

#[inline]
fn hash_bytes(bytes: &[u8]) -> u64
{
    const K: u64 = 0x517cc1b727220a95;
    let mut h: u64 = bytes.len() as u64;
    let mut chunks = bytes.chunks_exact(8);
    for c in &mut chunks
    {
        let w = u64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]);
        h = (h.rotate_left(5) ^ w).wrapping_mul(K);
    }
    let rem = chunks.remainder();
    if !rem.is_empty()
    {
        let mut tail = 0u64;
        for (i, &b) in rem.iter().enumerate()
        {
            tail |= (b as u64) << (i * 8);
        }
        h = (h.rotate_left(5) ^ tail).wrapping_mul(K);
    }
    h ^= h >> 33;
    h
}

#[inline]
fn mix64(mut x: u64) -> u64
{
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51afd7ed558ccd);
    x ^= x >> 33;
    x
}

#[inline]
fn read_u16(bytes: &[u8], idx: usize) -> u16
{
    let o = idx * 2;
    u16::from_le_bytes([bytes[o], bytes[o + 1]])
}

#[inline]
fn read_u32(bytes: &[u8], idx: usize) -> u32
{
    let o = idx * 4;
    u32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]])
}

#[inline]
fn read_u64_at(bytes: &[u8], off: usize) -> u64
{
    u64::from_le_bytes([
        bytes[off],
        bytes[off + 1],
        bytes[off + 2],
        bytes[off + 3],
        bytes[off + 4],
        bytes[off + 5],
        bytes[off + 6],
        bytes[off + 7],
    ])
}

#[inline]
fn read_u32_at(bytes: &[u8], off: usize) -> u32
{
    u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
}

#[inline]
fn span_str(strings: &'static str, span: u32) -> &'static str
{
    let off = (span >> 8) as usize;
    let len = (span & 0xFF) as usize;
    &strings[off..off + len]
}

struct DenseMap
{
    strings: &'static str,
    base: u32,
    rev: &'static [u8],
    fwd: &'static [u8],
    mask: usize,
    wide: bool,
}

impl DenseMap
{
    #[inline]
    fn get_id(&self, name: &str) -> Option<u32>
    {
        let mut s = (hash_bytes(name.as_bytes()) as usize) & self.mask;
        if self.wide
        {
            loop
            {
                let idx = read_u32(self.fwd, s);
                if idx == u32::MAX
                {
                    return None;
                }
                let span = read_u32(self.rev, idx as usize);
                if span_str(self.strings, span) == name
                {
                    return Some(self.base + idx);
                }
                s = (s + 1) & self.mask;
            }
        }
        else
        {
            loop
            {
                let idx = read_u16(self.fwd, s);
                if idx == u16::MAX
                {
                    return None;
                }
                let span = read_u32(self.rev, idx as usize);
                if span_str(self.strings, span) == name
                {
                    return Some(self.base + idx as u32);
                }
                s = (s + 1) & self.mask;
            }
        }
    }

    #[inline]
    fn get_name(&self, id: u32) -> Option<&'static str>
    {
        let idx = id.checked_sub(self.base)? as usize;
        if idx * 4 >= self.rev.len()
        {
            return None;
        }
        let span = read_u32(self.rev, idx);
        if span == u32::MAX
        {
            return None;
        }
        Some(span_str(self.strings, span))
    }
}

struct SparseMap
{
    strings: &'static str,
    fwd: &'static [u8],
    fwd_mask: usize,
    rev: &'static [u8],
    rev_mask: usize,
}

impl SparseMap
{
    #[inline]
    fn get_id(&self, name: &str) -> Option<u32>
    {
        let mut s = (hash_bytes(name.as_bytes()) as usize) & self.fwd_mask;
        loop
        {
            let off = s * 8;
            let span = read_u32_at(self.fwd, off);
            if span == u32::MAX
            {
                return None;
            }
            if span_str(self.strings, span) == name
            {
                return Some(read_u32_at(self.fwd, off + 4));
            }
            s = (s + 1) & self.fwd_mask;
        }
    }

    #[inline]
    fn get_name(&self, id: u32) -> Option<&'static str>
    {
        let mut s = (mix64(id as u64) as usize) & self.rev_mask;
        loop
        {
            let off = s * 8;
            let span = read_u32_at(self.rev, off + 4);
            if span == u32::MAX
            {
                return None;
            }
            if read_u32_at(self.rev, off) == id
            {
                return Some(span_str(self.strings, span));
            }
            s = (s + 1) & self.rev_mask;
        }
    }
}

enum NameMap
{
    Empty,
    Dense(DenseMap),
    Sparse(SparseMap),
}

impl NameMap
{
    #[inline]
    fn get_id(&self, name: &str) -> Option<u32>
    {
        match self
        {
            NameMap::Empty => None,
            NameMap::Dense(m) => m.get_id(name),
            NameMap::Sparse(m) => m.get_id(name),
        }
    }

    #[inline]
    fn get_name(&self, id: u32) -> Option<&'static str>
    {
        match self
        {
            NameMap::Empty => None,
            NameMap::Dense(m) => m.get_name(id),
            NameMap::Sparse(m) => m.get_name(id),
        }
    }
}

struct HashMap64
{
    strings: &'static str,
    slots: &'static [u8],
    mask: usize,
}

impl HashMap64
{
    const EMPTY: HashMap64 = HashMap64
    {
        strings: "",
        slots: &[],
        mask: 0,
    };

    #[inline]
    fn get(&self, hash: u64) -> Option<&'static str>
    {
        if self.slots.is_empty()
        {
            return None;
        }
        let mut s = (mix64(hash) as usize) & self.mask;
        loop
        {
            let off = s * 12;
            let span = read_u32_at(self.slots, off + 8);
            if span == u32::MAX
            {
                return None;
            }
            if read_u64_at(self.slots, off) == hash
            {
                return Some(span_str(self.strings, span));
            }
            s = (s + 1) & self.mask;
        }
    }
}

const fn build_ids(pairs: &[(Op, u8)]) -> [Option<u8>; opcode::COUNT]
{
    let mut ids = [None; opcode::COUNT];
    let mut i = 0;
    while i < pairs.len()
    {
        let (op, b) = pairs[i];
        ids[op as usize] = Some(b);
        i += 1;
    }
    ids
}

pub struct Tables
{
    code: [Option<Op>; 256],
    ids: [Option<u8>; opcode::COUNT],
    funcs: NameMap,
    meths: NameMap,
    tokens: NameMap,
    func_hashes: HashMap64,
    meth_hashes: HashMap64,
}

impl Tables
{
    #[inline]
    pub fn opcode_id(&self, op: Op) -> Done<u8>
    {
        self.ids[op as usize].ok_or_else(|| Fault::bare(format!("couldn't resolve opcode id for '{}'", op.name())))
    }

    #[inline]
    pub fn opcode(&self, byte: u8) -> Option<Op>
    {
        self.code[byte as usize]
    }

    #[inline]
    pub fn has_func(&self, name: &str) -> bool
    {
        self.funcs.get_id(name).is_some()
    }

    #[inline]
    pub fn has_meth(&self, name: &str) -> bool
    {
        self.meths.get_id(name).is_some()
    }

    #[inline]
    pub fn has_func_hash(&self, hash: u64) -> bool
    {
        self.func_hashes.get(hash).is_some()
    }

    #[inline]
    pub fn has_meth_hash(&self, hash: u64) -> bool
    {
        self.meth_hashes.get(hash).is_some()
    }

    #[inline]
    pub fn func(&self, name: &str) -> Option<u16>
    {
        self.funcs.get_id(name).map(|v| v as u16)
    }

    #[inline]
    pub fn meth(&self, name: &str) -> Option<u16>
    {
        self.meths.get_id(name).map(|v| v as u16)
    }

    #[inline]
    pub fn token(&self, name: &str) -> Option<u32>
    {
        self.tokens.get_id(name)
    }

    #[inline]
    pub fn func_name(&self, id: u16) -> String
    {
        match self.funcs.get_name(id as u32)
        {
            Some(name) => name.to_string(),
            None => format!("_func_{id:04X}"),
        }
    }

    #[inline]
    pub fn meth_name(&self, id: u16) -> String
    {
        match self.meths.get_name(id as u32)
        {
            Some(name) => name.to_string(),
            None => format!("_meth_{id:04X}"),
        }
    }

    #[inline]
    pub fn token_name(&self, id: u32) -> String
    {
        match self.tokens.get_name(id)
        {
            Some(name) => name.to_string(),
            None => format!("_id_{id:04X}"),
        }
    }

    #[inline]
    pub fn func_hash_name(&self, hash: u64) -> String
    {
        match self.func_hashes.get(hash)
        {
            Some(name) => name.to_string(),
            None => format!("_func_{hash:16X}"),
        }
    }

    #[inline]
    pub fn meth_hash_name(&self, hash: u64) -> String
    {
        match self.meth_hashes.get(hash)
        {
            Some(name) => name.to_string(),
            None => format!("_meth_{hash:16X}"),
        }
    }
}

include!(concat!(env!("OUT_DIR"), "/iw_tables_gen.rs"));

pub fn parse_hex(text: &str, bits: u32) -> Option<u64>
{
    let text = text.trim_start();
    let (negative, text) = match text.as_bytes().first()
    {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let text = match text.get(..2)
    {
        Some("0x" | "0X") if text[2..].starts_with(|c: char| c.is_ascii_hexdigit()) => &text[2..],
        _ => text,
    };
    let digits: &str = &text[..text.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(text.len())];
    if digits.is_empty()
    {
        return None;
    }
    let value = u64::from_str_radix(digits, 16).ok()?;
    if bits < 64 && value >> bits != 0
    {
        return None;
    }
    let mask = match bits
    {
        64 => u64::MAX,
        _ => (1u64 << bits) - 1,
    };
    Some(match negative
    {
        true => value.wrapping_neg() & mask,
        false => value,
    })
}

pub fn hash_id(name: &str) -> Done<u64>
{
    if let Some(hex) = name.strip_prefix("_id_")
    {
        return parse_hex(hex, 64).ok_or_else(|| Fault::bare(format!("couldn't read id '{name}'")));
    }
    Ok(fnv(name))
}

fn fnv(name: &str) -> u64
{
    let mut hash: u64 = 0x79D6530B0BB9B5D1;
    for mut byte in name.bytes()
    {
        if byte == 0
        {
            break;
        }
        if byte.wrapping_sub(65) <= 25
        {
            byte += 32;
        }
        hash = 0x10000000233u64.wrapping_mul(byte as u64 ^ hash);
    }
    hash
}

pub fn builtin_hash(name: &str, prefix: &str) -> Done<u64>
{
    if let Some(hex) = name.strip_prefix(prefix)
    {
        return parse_hex(hex, 64).ok_or_else(|| Fault::bare(format!("couldn't read id '{name}'")));
    }
    Ok(fnv(name))
}

pub fn path_id(name: &str) -> Done<u64>
{
    if let Some(hex) = name.strip_prefix("_id_")
    {
        return parse_hex(hex, 64).ok_or_else(|| Fault::bare(format!("couldn't read id '{name}'")));
    }
    let mut hash: u64 = 0x47F5817A5EF961BA;
    for mut byte in name.bytes()
    {
        if byte == 0
        {
            break;
        }
        if byte == b'\\'
        {
            byte = b'/';
        }
        else if byte.wrapping_sub(65) <= 25
        {
            byte += 32;
        }
        hash = 0x100000001B3u64.wrapping_mul(byte as u64 ^ hash);
    }
    Ok(hash & 0x7FFFFFFFFFFFFFFF)
}

#[cfg(test)]
mod tests
{
    use super::*;
    use crate::iw::opcode::ALL;

    #[test]
    fn tables_load()
    {
        let t = iw8();
        assert_eq!(t.opcode_id(Op::End).unwrap(), t.opcode_id(Op::End).unwrap());
        assert!(t.func("getfirstarraykey").is_some());
        assert!(t.meth("setorigin").is_some() || t.meth("delete").is_some());
        assert!(t.token("main").is_some());
        assert_eq!(t.func_name(t.func("abs").unwrap()), "abs");
        assert!(s4().func("getnextarraykey").is_some());
        assert!(s4().token("main").is_some());
        assert!(iw9().has_func_hash(fnv("getfirstarraykey")));
        assert!(iw9().opcode_id(Op::GetInteger).is_err());
        assert_eq!(ALL.iter().filter(|op| iw8().opcode_id(**op).is_ok()).count(), 190);
    }

    #[test]
    fn hashes()
    {
        assert_eq!(hash_id("_id_ABC").unwrap(), 0xABC);
        assert_eq!(hash_id("Main").unwrap(), hash_id("main").unwrap());
        assert_eq!(path_id("a\\B.gsc").unwrap(), path_id("a/b.gsc").unwrap());
        assert!(hash_id("_id_zz").is_err());
        assert_eq!(parse_hex(" 0x1F", 32), Some(0x1F));
        assert_eq!(parse_hex("12zz", 32), Some(0x12));
        assert_eq!(parse_hex("1FFFFFFFF", 32), None);
    }
}
