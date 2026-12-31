use std::fmt;
use std::sync::{Arc, OnceLock};

use crate::jup::hash;
use crate::{FxMap, FxSet, Game, iw, zone};

const CDB: &[u8] = b"PNDB";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Function,
    Method,
    Token,
    Path,
    Opcode,
    Hash,
    Dvar,
    Asset,
    Tag,
    Script,
    Omnvar,
    Text,
}

impl Kind {
    pub const ALL: [Kind; 12] = [
        Kind::Function,
        Kind::Method,
        Kind::Token,
        Kind::Path,
        Kind::Opcode,
        Kind::Hash,
        Kind::Dvar,
        Kind::Asset,
        Kind::Tag,
        Kind::Script,
        Kind::Omnvar,
        Kind::Text,
    ];

    pub fn from_name(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.name().eq_ignore_ascii_case(name))
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Function => "function",
            Kind::Method => "method",
            Kind::Token => "token",
            Kind::Path => "path",
            Kind::Opcode => "opcode",
            Kind::Hash => "hash",
            Kind::Dvar => "dvar",
            Kind::Asset => "asset",
            Kind::Tag => "tag",
            Kind::Script => "script",
            Kind::Omnvar => "omnvar",
            Kind::Text => "text",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    Taken { kind: Kind, name: String, id: u64 },
    Unfit { kind: Kind, name: String, why: &'static str },
    Range { kind: Kind, id: u64, max: u64 },
    Hashed { kind: Kind, name: String, id: u64 },
    Fixed { kind: Kind, game: Game },
    Full { kind: Kind },
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::Taken { kind, name, id } => write!(f, "{} '{name}' already defined as {id:#x}", kind.name()),
            Refused::Unfit { kind, name, why } => write!(f, "'{name}' can't name a {}: {why}", kind.name()),
            Refused::Range { kind, id, max } => write!(f, "{} id {id:#x} is past {max:#x}, the last this game can write", kind.name()),
            Refused::Hashed { kind, name, id } => write!(f, "{} '{name}' hashes to {id:#x} in this game, no other id fits", kind.name()),
            Refused::Fixed { kind, game } => write!(f, "{} takes no {} names", game.name(), kind.name()),
            Refused::Full { kind } => write!(f, "no {} id is left after the last one", kind.name()),
        }
    }
}

impl std::error::Error for Refused {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Way {
    Iw9,
    Iw9Path,
    Jup,
    T10,
    Path,
    Hash64,
    Hash64A,
    Dvar,
    Asset,
    Tag,
    Omnvar,
    Text,
    T7,
    T8,
}

const WAYS: usize = Way::T8 as usize + 1;

impl Way {
    pub fn hash(self, name: &str) -> u64 {
        let bytes = name.as_bytes();

        self.pattern(name).unwrap_or_else(|| match self {
            Way::Iw9 => iw::hash::fnv(name),
            Way::Iw9Path => iw::hash::fnv_path(name),
            Way::Jup => hash::jup_scr(bytes),
            Way::T10 => hash::t10_scr(bytes),
            Way::Path | Way::Asset => hash::iw_asset(bytes),
            Way::Hash64 => hash::hash64(bytes),
            Way::Hash64A => hash::hash64a(bytes),
            Way::Dvar => hash::iw_dvar(bytes),
            Way::Tag => hash::x32(bytes),
            Way::Omnvar => hash::t10_omnvar(bytes),
            Way::Text => hash::text(bytes),
            Way::T7 => hash::t7(bytes),
            Way::T8 => hash::t89_scr(bytes),
        })
    }

    fn pattern(self, name: &str) -> Option<u64> {
        match self {
            Way::Iw9 | Way::Iw9Path => None,
            Way::Text => hash::text_pattern(name.as_bytes()),
            _ => hash::pattern(name.as_bytes()),
        }
    }

    fn enter(self, map: &mut FxMap<u64, u32>, name: &str, i: u32) {
        if self.pattern(name).is_none() {
            map.entry(self.hash(name)).or_insert(i);
        }
    }
}

pub const HASHES: [&str; 5] = ["script", "field", "path", "dvar", "asset"];

pub fn hash(kind: &str, text: &str) -> Option<u64> {
    hash_in(Game::Jup, kind, text)
}

pub fn hash_in(game: Game, kind: &str, text: &str) -> Option<u64> {
    let secure = matches!(game, Game::Bo6 | Game::Bo6V1 | Game::Bo7 | Game::Mw4 | Game::Mw4_1b | Game::Mw4_1a);

    Some(match kind {
        "script" if game == Game::T9 => hash::t89_scr(text.as_bytes()),
        "field" if game == Game::T9 => hash::t9_field(text),
        "path" if game == Game::T9 => hash::t9_path(text),
        "script" if secure => Way::T10.hash(text),
        "script" => Way::Jup.hash(text),
        "field" if secure => hash::t10_field(text),
        "field" => hash::field(text),
        "path" => hash::path(text),
        "dvar" => Way::Dvar.hash(text),
        "asset" => Way::Asset.hash(text),
        _ => return None,
    })
}

#[derive(Clone, Default)]
pub struct Known {
    text: String,
    ends: Vec<u32>,
    maps: [OnceLock<FxMap<u64, u32>>; WAYS],
}

impl Known {
    pub fn new() -> Known {
        Known::default()
    }

    pub fn read(bytes: &[u8]) -> Result<Known, String> {
        let mut known = Known::default();
        if bytes.starts_with(CDB) {
            known.learn(cdb(bytes)?.iter().filter_map(|name| std::str::from_utf8(name).ok()));

            return Ok(known);
        }

        let text = std::str::from_utf8(bytes).map_err(|_| "neither a .cdb nor a text file with a name a line")?;
        known.learn(text.trim_start_matches('\u{FEFF}').lines());

        Ok(known)
    }

    pub fn len(&self) -> usize {
        self.ends.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &str> {
        (0..self.ends.len()).map(|i| self.at(i))
    }

    pub fn learn<S: AsRef<str>>(&mut self, names: impl IntoIterator<Item = S>) -> usize {
        let had = self.ends.len();
        for name in names {
            let name = name.as_ref();
            if plain(name) {
                self.push(name);
            }
        }

        self.ends.len() - had
    }

    fn at(&self, i: usize) -> &str {
        let start = match i {
            0 => 0,
            _ => self.ends[i - 1] as usize,
        };

        &self.text[start..self.ends[i] as usize]
    }

    fn push(&mut self, name: &str) {
        let Ok(end) = u32::try_from(self.text.len() + name.len()) else {
            return;
        };

        self.text.push_str(name);
        let i = self.ends.len() as u32;
        self.ends.push(end);

        for (way, map) in EVERY_WAY.iter().zip(&mut self.maps) {
            if let Some(map) = map.get_mut() {
                way.enter(map, name, i);
            }
        }
    }

    pub(crate) fn find(&self, way: Way, value: u64) -> Option<&str> {
        if self.is_empty() || value == 0 {
            return None;
        }

        let map = self.maps[way as usize].get_or_init(|| {
            let mut map = FxMap::with_capacity_and_hasher(self.ends.len(), Default::default());
            for i in 0..self.ends.len() {
                way.enter(&mut map, self.at(i), i as u32);
            }

            map
        });

        map.get(&value).map(|i| self.at(*i as usize))
    }

    pub(crate) fn forget(&mut self, way: Way, value: u64) -> bool {
        let had = self.find(way, value).is_some();
        if had {
            self.keep(|name| way.hash(name) != value);
        }

        had
    }

    pub(crate) fn drop_name(&mut self, name: &str) {
        self.keep(|held| held != name);
    }

    fn keep(&mut self, stays: impl Fn(&str) -> bool) {
        let mut kept = Known::default();
        for name in self.iter().filter(|name| stays(name)) {
            kept.push(name);
        }

        *self = kept;
    }
}

// deps::dzporter::cdb::CDBRead
fn cdb(bytes: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    let field = |i: usize| {
        let field = bytes.get(4 * i..4 * i + 4).ok_or("cut short in its header")?;

        Ok::<usize, String>(u32::from_le_bytes(field.try_into().unwrap()) as usize)
    };

    let [count, packed, size] = [field(1)?, field(2)?, field(3)?];
    if count == 0 {
        return Ok(Vec::new());
    }

    let block = bytes[16..].get(..packed).ok_or("cut short in its names")?;
    if size / 255 > packed {
        return Err("its header gives more bytes than its block can hold".into());
    }

    let text = zone::lz4::block(block, size)?;
    let names: Vec<Vec<u8>> = text
        .split_inclusive(|b| *b == 0)
        .take(count)
        .map(|name| name[..name.len() - 1].to_vec())
        .collect();

    match names.len() == count {
        true => Ok(names),
        false => Err(format!("it has {} names where its header says {count}", names.len())),
    }
}

#[derive(Clone, Copy, Default)]
pub struct Heard<'a> {
    given: Option<&'a Known>,
    known: Option<&'a Known>,
    gone: Option<&'a FxSet<(Kind, u64)>>,
    kinds: Option<&'a FxMap<(Kind, u64), Box<str>>>,
}

impl<'a> From<&'a Known> for Heard<'a> {
    fn from(known: &'a Known) -> Heard<'a> {
        Heard {
            known: Some(known),
            ..Heard::default()
        }
    }
}

impl<'a> Heard<'a> {
    pub(crate) fn of(own: &'a Own) -> Heard<'a> {
        Heard {
            given: Some(&own.given),
            known: Some(&own.known),
            gone: Some(&own.gone).filter(|gone| !gone.is_empty()),
            kinds: Some(&own.kinds),
        }
    }

    pub(crate) fn find(&self, way: Way, value: u64) -> Option<&'a str> {
        [self.given, self.known]
            .into_iter()
            .flatten()
            .find_map(|names| names.find(way, value))
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &'a str> + use<'a> {
        [self.given, self.known].into_iter().flatten().flat_map(Known::iter)
    }

    pub(crate) fn added(&self, kind: Kind, value: u64) -> bool {
        self.kinds.is_some_and(|kinds| kinds.contains_key(&(kind, value)))
    }

    pub(crate) fn has(&self, kind: Kind, value: u64) -> bool {
        self.gone.is_none_or(|gone| !gone.contains(&(kind, value)))
    }
}

impl fmt::Debug for Known {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Known({} names)", self.len())
    }
}

const EVERY_WAY: [Way; WAYS] = [
    Way::Iw9,
    Way::Iw9Path,
    Way::Jup,
    Way::T10,
    Way::Path,
    Way::Hash64,
    Way::Hash64A,
    Way::Dvar,
    Way::Asset,
    Way::Tag,
    Way::Omnvar,
    Way::Text,
    Way::T7,
    Way::T8,
];

pub(crate) fn plain(text: &str) -> bool {
    !text.is_empty() && !text.bytes().any(|b| b < b' ' || b == b'"' || b == 0x7F)
}

pub(crate) fn identifier(name: &str) -> bool {
    let bytes = name.as_bytes();

    bytes.first().is_some_and(|b| *b == b'_' || b.is_ascii_alphabetic()) && bytes.iter().all(|b| *b == b'_' || b.is_ascii_alphanumeric())
}

#[derive(Clone, Default)]
pub(crate) struct Extra {
    ids: FxMap<Box<str>, u64>,
    names: FxMap<u64, Vec<Box<str>>>,
    gone: FxSet<Box<str>>,
}

pub(crate) enum Seek {
    Own(u64),
    Gone,
    Stock,
}

impl Extra {
    fn is_empty(&self) -> bool {
        self.ids.is_empty() && self.gone.is_empty()
    }

    pub fn seek(&self, name: &str) -> Seek {
        match self.ids.get(name) {
            Some(id) => Seek::Own(*id),
            None if self.gone.contains(name) => Seek::Gone,
            None => Seek::Stock,
        }
    }

    pub fn pick<'a>(&'a self, id: u64, stock: Option<&'a str>, stands_in: impl Fn(&str) -> bool) -> Option<&'a str> {
        let stock = stock.filter(|name| !self.gone.contains(*name));
        if stock.is_some_and(|name| !stands_in(name)) {
            return stock;
        }

        self.names.get(&id).and_then(|names| names.first()).map(|name| &**name).or(stock)
    }

    pub fn add(&mut self, name: &str, id: u64) {
        self.ids.insert(name.into(), id);
        self.names.entry(id).or_default().push(name.into());
    }

    pub fn put_back(&mut self, name: &str) -> bool {
        self.gone.remove(name)
    }

    pub fn drop_own(&mut self, name: &str) -> Option<u64> {
        let id = self.ids.remove(name)?;
        if let Some(names) = self.names.get_mut(&id) {
            names.retain(|held| **held != *name);
            if names.is_empty() {
                self.names.remove(&id);
            }
        }

        Some(id)
    }

    pub fn drop_stock(&mut self, name: &str) {
        self.gone.insert(name.into());
    }

    pub fn last(&self) -> Option<u64> {
        self.names.keys().copied().max()
    }

    pub fn each(&self) -> impl Iterator<Item = (&str, u64)> {
        self.ids.iter().map(|(name, id)| (&**name, *id))
    }

    pub fn each_gone(&self) -> impl Iterator<Item = &str> {
        self.gone.iter().map(|name| &**name)
    }

    pub fn is_gone(&self, name: &str) -> bool {
        self.gone.contains(name)
    }
}

#[derive(Clone, Default)]
pub(crate) struct Own {
    pub funcs: Extra,
    pub meths: Extra,
    pub tokens: Extra,
    pub paths: Extra,
    pub given: Known,
    pub kinds: FxMap<(Kind, u64), Box<str>>,
    pub known: Arc<Known>,
    pub gone: FxSet<(Kind, u64)>,
}

impl Own {
    pub fn is_empty(&self) -> bool {
        [&self.funcs, &self.meths, &self.tokens, &self.paths]
            .iter()
            .all(|extra| extra.is_empty())
            && self.given.is_empty()
            && self.known.is_empty()
            && self.gone.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packed(names: &[&str], count: u32) -> Vec<u8> {
        let mut text: Vec<u8> = names.iter().flat_map(|name| [name.as_bytes(), b"\0"].concat()).collect();
        text.resize(text.len() + 8 * names.len(), 0);

        let block = lz4_flex::block::compress(&text);
        let mut file = CDB.to_vec();
        for field in [count, block.len() as u32, text.len() as u32] {
            file.extend(field.to_le_bytes());
        }

        file.extend(block);
        file.push(0);

        file
    }

    #[test]
    fn a_list_is_read_from_a_cdb_and_from_text() {
        let file = packed(&["health", "scripts/mp/demo"], 2);
        for list in [
            &file[..],
            b"health\r\nscripts/mp/demo\r\n",
            b"\xEF\xBB\xBFhealth\n\nscripts/mp/demo",
        ] {
            let known = Known::read(list).unwrap();
            assert_eq!(known.iter().collect::<Vec<_>>(), ["health", "scripts/mp/demo"]);
        }

        assert!(Known::read(&packed(&[], 0)).unwrap().is_empty());
        assert!(Known::read(b"\xFF\xFE").is_err() && Known::read(&packed(&["health"], 200)).is_err());
        assert!((4..file.len() - 1).all(|cut| Known::read(&file[..cut]).is_err()));

        let mut huge = file.clone();
        huge[12..16].fill(0xFF);
        assert!(Known::read(&huge).is_err());
    }

    #[test]
    fn a_name_is_hashed_as_mwiii_hashes_its_kind() {
        assert_eq!(hash("script", "Scripts/MP/Demo"), hash("script", "scripts/mp/demo"));
        assert!(HASHES.iter().all(|kind| hash(kind, "health").is_some()) && hash("other", "health").is_none());
        assert_ne!(hash("field", "health"), hash("dvar", "health"));
    }

    #[test]
    fn a_name_has_the_hash_a_script_compiles_to() {
        for game in [
            Game::Jup,
            Game::JupSp,
            Game::Bo6,
            Game::Bo6V1,
            Game::Bo7,
            Game::Mw4,
            Game::Mw4_1b,
            Game::Mw4_1a,
        ] {
            for (kind, letter) in [("script", 's'), ("dvar", 'd'), ("asset", 'a')] {
                for name in [
                    "scripts/MP/Demo",
                    "caf\u{e9}",
                    "\u{c9}T\u{c9}",
                    "\u{130}\u{416}",
                    "hash_1f2e3d4c5b6a7980",
                ] {
                    let source = format!("main()\n{{\n\tx = #{letter}\"{name}\";\n}}\n");
                    let made = crate::compile(&source, "t.gsc", game, &|_| None).unwrap();
                    let wanted = hash_in(game, kind, name).unwrap().to_le_bytes();
                    assert!(made.bytecode.windows(8).any(|b| b == wanted), "{game:?} {kind} {name}");
                }
            }
        }
    }
}
