use crate::fault::{Done, Fault};
use crate::iw::crypt::Crypt;
use crate::iw::hash::{fnv, fnv_path, hash_bytes, mix64};
use crate::iw::opcode::{self, Op};
use crate::number::parse_hex;

#[inline]
fn read_u16(bytes: &[u8], idx: usize) -> u16 {
    u16::from_le_bytes(bytes.as_chunks().0[idx])
}

#[inline]
fn read_u32(bytes: &[u8], idx: usize) -> u32 {
    u32::from_le_bytes(bytes.as_chunks().0[idx])
}

#[inline]
fn read_u64_at(bytes: &[u8], off: usize) -> u64 {
    u64::from_le_bytes(*bytes[off..].first_chunk().unwrap())
}

#[inline]
fn read_u32_at(bytes: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(*bytes[off..].first_chunk().unwrap())
}

#[inline]
fn span_str(strings: &'static str, span: u32) -> &'static str {
    let off = (span >> 8) as usize;
    let len = (span & 0xFF) as usize;

    &strings[off..off + len]
}

struct DenseMap {
    strings: &'static str,
    base: u32,
    rev: &'static [u8],
    fwd: &'static [u8],
    mask: usize,
    wide: bool,
}

impl DenseMap {
    #[inline]
    fn get_id(&self, name: &str) -> Option<u32> {
        let mut s = (hash_bytes(name.as_bytes()) as usize) & self.mask;

        loop {
            let idx = match self.wide {
                true => read_u32(self.fwd, s),
                false => match read_u16(self.fwd, s) {
                    u16::MAX => u32::MAX,
                    idx => idx.into(),
                },
            };

            if idx == u32::MAX {
                return None;
            }

            let span = read_u32(self.rev, idx as usize);
            if span_str(self.strings, span) == name {
                return Some(self.base + idx);
            }

            s = (s + 1) & self.mask;
        }
    }

    #[inline]
    fn get_name(&self, id: u32) -> Option<&'static str> {
        let idx = id.checked_sub(self.base)? as usize;
        if idx >= self.rev.len() / 4 {
            return None;
        }

        let span = read_u32(self.rev, idx);
        if span == u32::MAX {
            return None;
        }

        Some(span_str(self.strings, span))
    }

    fn each(&self) -> Vec<(&'static str, u64)> {
        (0..self.rev.len() / 4)
            .map(|idx| (idx, read_u32(self.rev, idx)))
            .filter(|(_, span)| *span != u32::MAX)
            .map(|(idx, span)| (span_str(self.strings, span), self.base as u64 + idx as u64))
            .collect()
    }
}

struct SparseMap {
    strings: &'static str,
    fwd: &'static [u8],
    fwd_mask: usize,
    rev: &'static [u8],
    rev_mask: usize,
}

impl SparseMap {
    #[inline]
    fn get_id(&self, name: &str) -> Option<u32> {
        let mut s = (hash_bytes(name.as_bytes()) as usize) & self.fwd_mask;

        loop {
            let off = s * 8;
            let span = read_u32_at(self.fwd, off);
            if span == u32::MAX {
                return None;
            }

            if span_str(self.strings, span) == name {
                return Some(read_u32_at(self.fwd, off + 4));
            }

            s = (s + 1) & self.fwd_mask;
        }
    }

    #[inline]
    fn get_name(&self, id: u32) -> Option<&'static str> {
        let mut s = (mix64(id as u64) as usize) & self.rev_mask;

        loop {
            let off = s * 8;
            let span = read_u32_at(self.rev, off + 4);
            if span == u32::MAX {
                return None;
            }

            if read_u32_at(self.rev, off) == id {
                return Some(span_str(self.strings, span));
            }

            s = (s + 1) & self.rev_mask;
        }
    }

    fn each(&self) -> Vec<(&'static str, u64)> {
        let (names, ids) = (self.fwd.as_chunks::<8>().0, self.rev.as_chunks::<8>().0);
        let by_name = names.iter().map(|slot| (read_u32_at(slot, 0), read_u32_at(slot, 4)));
        let by_id = ids.iter().map(|slot| (read_u32_at(slot, 4), read_u32_at(slot, 0)));

        by_name
            .chain(by_id)
            .filter(|(span, _)| *span != u32::MAX)
            .map(|(span, id)| (span_str(self.strings, span), id as u64))
            .collect()
    }
}

pub const LAST_120: u32 = 0xE2C0;

struct OlderMap {
    last: u32,
    own: &'static NameMap,
    newer: &'static NameMap,
}

impl OlderMap {
    fn get_id(&self, name: &str) -> Option<u32> {
        let newer = || self.newer.get_id(name).filter(|id| *id <= self.last);

        self.own.get_id(name).or_else(newer)
    }

    fn get_name(&self, id: u32) -> Option<&'static str> {
        match id <= self.last {
            true => self.own.get_name(id).or_else(|| self.newer.get_name(id)),
            false => None,
        }
    }

    fn each(&self) -> Vec<(&'static str, u64)> {
        let mut all = self.newer.each();
        all.retain(|(_, id)| *id <= self.last.into());
        all.extend(self.own.each());

        all
    }
}

enum NameMap {
    Empty,
    Dense(DenseMap),
    Sparse(SparseMap),
    Older(OlderMap),
}

impl NameMap {
    #[inline]
    fn get_id(&self, name: &str) -> Option<u32> {
        match self {
            NameMap::Empty => None,
            NameMap::Dense(m) => m.get_id(name),
            NameMap::Sparse(m) => m.get_id(name),
            NameMap::Older(m) => m.get_id(name),
        }
    }

    #[inline]
    fn get_name(&self, id: u32) -> Option<&'static str> {
        match self {
            NameMap::Empty => None,
            NameMap::Dense(m) => m.get_name(id),
            NameMap::Sparse(m) => m.get_name(id),
            NameMap::Older(m) => m.get_name(id),
        }
    }

    fn each(&self) -> Vec<(&'static str, u64)> {
        match self {
            NameMap::Empty => Vec::new(),
            NameMap::Dense(m) => m.each(),
            NameMap::Sparse(m) => m.each(),
            NameMap::Older(m) => m.each(),
        }
    }
}

struct HashMap64 {
    strings: &'static str,
    slots: &'static [u8],
    mask: usize,
}

impl HashMap64 {
    const EMPTY: HashMap64 = HashMap64 {
        strings: "",
        slots: &[],
        mask: 0,
    };

    #[inline]
    fn get(&self, hash: u64) -> Option<&'static str> {
        if self.slots.is_empty() {
            return None;
        }

        let mut s = (mix64(hash) as usize) & self.mask;

        loop {
            let off = s * 12;
            let span = read_u32_at(self.slots, off + 8);
            if span == u32::MAX {
                return None;
            }

            if read_u64_at(self.slots, off) == hash {
                return Some(span_str(self.strings, span));
            }

            s = (s + 1) & self.mask;
        }
    }

    fn each(&self) -> Vec<(&'static str, u64)> {
        self.slots
            .as_chunks::<12>()
            .0
            .iter()
            .map(|slot| (read_u32_at(slot, 8), read_u64_at(slot, 0)))
            .filter(|(span, _)| *span != u32::MAX)
            .map(|(span, hash)| (span_str(self.strings, span), hash))
            .collect()
    }
}

const fn build_ids(pairs: &[(Op, u8)]) -> [Option<u8>; opcode::COUNT] {
    let mut ids = [None; opcode::COUNT];
    let mut i = 0;
    while i < pairs.len() {
        let (op, b) = pairs[i];
        ids[op as usize] = Some(b);
        i += 1;
    }

    ids
}

pub struct Tables {
    code: [Option<Op>; 256],
    ids: [Option<u8>; opcode::COUNT],
    funcs: NameMap,
    meths: NameMap,
    tokens: NameMap,
    func_hashes: HashMap64,
    meth_hashes: HashMap64,
    crypt: Option<Crypt>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Func,
    Meth,
    Token,
}

impl Tables {
    #[inline]
    pub fn opcode_id(&self, op: Op) -> Done<u8> {
        self.ids[op as usize].ok_or_else(|| Fault::bare(format!("couldn't resolve opcode id for '{}'", op.name())))
    }

    #[inline]
    pub fn opcode(&self, byte: u8) -> Option<Op> {
        self.code[byte as usize]
    }

    #[inline]
    pub fn id(&self, sort: Sort, name: &str) -> Option<u64> {
        let (ids, hashes) = self.sorted(sort);

        match hashes.slots.is_empty() {
            true => ids.get_id(name).map(u64::from),
            false => Some(fnv(name)).filter(|hash| hashes.get(*hash).is_some()),
        }
    }

    #[inline]
    pub fn name(&self, sort: Sort, id: u64) -> Option<&'static str> {
        let (ids, hashes) = self.sorted(sort);

        match hashes.slots.is_empty() {
            true => u32::try_from(id).ok().and_then(|id| ids.get_name(id)),
            false => hashes.get(id),
        }
    }

    #[inline]
    pub fn crypt(&self) -> Option<&Crypt> {
        self.crypt.as_ref()
    }

    pub fn each(&self, sort: Sort) -> Vec<(&'static str, u64)> {
        let (ids, hashes) = self.sorted(sort);

        match hashes.slots.is_empty() {
            true => ids.each(),
            false => hashes.each(),
        }
    }

    #[inline]
    fn sorted(&self, sort: Sort) -> (&NameMap, &HashMap64) {
        match sort {
            Sort::Func => (&self.funcs, &self.func_hashes),
            Sort::Meth => (&self.meths, &self.meth_hashes),
            Sort::Token => (&self.tokens, &HashMap64::EMPTY),
        }
    }
}

include!(concat!(env!("OUT_DIR"), "/iw_tables_gen.rs"));

pub fn hash_id(name: &str) -> Done<u64> {
    id_or(name, fnv)
}

pub fn path_id(name: &str) -> Done<u64> {
    id_or(name, fnv_path)
}

fn id_or(name: &str, hash: fn(&str) -> u64) -> Done<u64> {
    match name.strip_prefix("_id_") {
        Some(hex) => read_id(name, hex, 64),
        None => Ok(hash(name)),
    }
}

pub fn read_id(name: &str, hex: &str, bits: u32) -> Done<u64> {
    parse_hex(hex, bits).ok_or_else(|| Fault::bare(format!("couldn't read id '{name}'")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::iw::opcode::ALL;

    #[test]
    fn tables_load() {
        let t = iw8();
        assert_eq!(t.opcode_id(Op::End).unwrap(), t.opcode_id(Op::End).unwrap());
        assert!(t.id(Sort::Func, "getfirstarraykey").is_some());
        assert!(t.id(Sort::Meth, "setorigin").is_some() || t.id(Sort::Meth, "delete").is_some());
        assert!(t.id(Sort::Token, "main").is_some());
        assert_eq!(t.name(Sort::Func, t.id(Sort::Func, "abs").unwrap()), Some("abs"));
        assert!(s4().id(Sort::Func, "getnextarraykey").is_some());
        assert!(s4().id(Sort::Token, "main").is_some());
        assert_eq!(iw9().id(Sort::Func, "getfirstarraykey"), Some(fnv("getfirstarraykey")));
        assert!(iw9().opcode_id(Op::GetInteger).is_err());
        assert_eq!(ALL.iter().filter(|op| iw8().opcode_id(**op).is_ok()).count(), 190);
    }

    #[test]
    fn mw2019_has_the_ids_its_own_scripts_call() {
        let t = iw8();
        for (sort, name, id) in [
            (Sort::Func, "physics_setbodylinvel", 0x339),
            (Sort::Func, "makeweapon", 0x342),
            (Sort::Func, "isweapon", 0x363),
            (Sort::Func, "dospawnaitype", 0x3A0),
            (Sort::Meth, "sethidenameplate", 0x870C),
            (Sort::Meth, "setcorpsemodel", 0x8736),
            (Sort::Meth, "getplayergpadenabled", 0x8737),
            (Sort::Meth, "getwartrackpassengerenabled", 0x8738),
            (Sort::Meth, "playcinematicforplayer", 0x873D),
            (Sort::Meth, "getclientomnvar", 0x8745),
            (Sort::Meth, "sendclientmatchdataforclient", 0x8787),
            (Sort::Meth, "setautoboxcalculationusingdobj", 0x8788),
            (Sort::Meth, "setshowinrealism", 0x8789),
            (Sort::Token, "scripts/cp_mp/utility/player_utility", 0x8C7),
            (Sort::Token, "scripts/common/create_script_utility", 0xE309),
            (Sort::Token, "scripts/mp/killstreaks/nuke", 0xE36F),
        ] {
            assert_eq!(t.id(sort, name), Some(id), "{name}");
            assert_eq!(t.name(sort, id), Some(name));
        }

        assert_eq!(t.name(Sort::Token, 0xE373), None);
        assert_eq!(t.name(Sort::Token, 0x937), None);
    }

    #[test]
    fn mw2019_1_20_4_has_ids_and_a_limit_of_its_own() {
        let (t, now) = (iw8_120(), iw8());
        for (sort, name, id) in [
            (Sort::Func, "abs", 0x1),
            (Sort::Func, "getcompleteweaponname", 0x342),
            (Sort::Func, "getweaponindex", 0x418),
            (Sort::Meth, "getclientomnvar", 0x8743),
            (Sort::Meth, "setautoboxcalculationusingdobj", 0x8786),
            (Sort::Token, "weapon", 0x49F),
            (Sort::Token, "scripts/mp/killstreaks/nuke", 0x937),
        ] {
            assert_eq!(t.id(sort, name), Some(id), "{name}");
            assert_eq!(t.name(sort, id), Some(name));
        }

        for (sort, name) in [
            (Sort::Func, "radiusdamagestepped"),
            (Sort::Meth, "setshowinrealism"),
            (Sort::Token, "disablespawncamera"),
        ] {
            let id = now.id(sort, name).unwrap();
            assert_eq!((t.id(sort, name), t.name(sort, id)), (None, None), "{name}");
        }

        let tokens: std::collections::HashSet<u64> = t.each(Sort::Token).into_iter().map(|(_, id)| id).collect();
        assert_eq!((tokens.len(), tokens.iter().max()), (58048, Some(&LAST_120.into())));
        assert!(t.each(Sort::Token).iter().all(|(name, id)| t.id(Sort::Token, name) == Some(*id)));

        for byte in 0..=u8::MAX {
            assert_eq!(t.opcode(byte), now.opcode(byte));
        }
    }

    #[test]
    fn hashes() {
        assert_eq!(hash_id("_id_ABC").unwrap(), 0xABC);
        assert_eq!(hash_id("Main").unwrap(), hash_id("main").unwrap());
        assert_eq!(path_id("a\\B.gsc").unwrap(), path_id("a/b.gsc").unwrap());
        assert!(hash_id("_id_zz").is_err());
    }
}
