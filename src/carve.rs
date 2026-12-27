use crate::bytes::{size_at, u64_at};
use crate::jup::object::{at, moved};
use crate::jup::vm;
use crate::names::Known;

pub use crate::gscbin::{compiled, listing_iw, mended, mended_compiled, read as gscbin};
pub use crate::names::{HASHES, hash, hash_in};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Jup,
    Object(u8, u8),
    Gscbin,
    Lua,
}

impl Kind {
    pub fn word(self) -> String {
        match self {
            Kind::Jup => "mwiii or black ops 6 gsc".into(),
            Kind::Object(0x80, 0x1A..=0x1C) => "black ops 3 gsc".into(),
            Kind::Object(0x80, 0x31 | 0x34 | 0x35 | 0x36) => "black ops 4 gsc".into(),
            Kind::Object(0x80, 0x37 | 0x38) => "cold war gsc".into(),
            Kind::Object(vm, rev) => format!("gsc, vm {vm:02x}.{rev:02x}"),
            Kind::Gscbin => "gscbin".into(),
            Kind::Lua => "compiled lua".into(),
        }
    }

    pub fn ext(self) -> &'static str {
        match self {
            Kind::Jup | Kind::Object(..) => "gscc",
            Kind::Gscbin => "gscbin",
            Kind::Lua => "luac",
        }
    }

    pub fn read(self) -> bool {
        match self {
            Kind::Jup | Kind::Gscbin | Kind::Lua => true,
            Kind::Object(0x80, rev) => crate::objects::map(rev).is_some(),
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub at: usize,
    pub len: usize,
    pub kind: Kind,
    pub sure: bool,
    pub name: Option<u64>,
    pub said: Option<usize>,
}

pub(crate) const LONGEST: usize = 64 << 20;
const GUESS: usize = 4 << 20;
const LUA_GUESS: usize = 1 << 20;

fn object(bytes: &[u8]) -> Option<(Kind, Option<usize>, Option<u64>)> {
    if bytes.len() < 8 || &bytes[1..7] != b"GSC\r\n\0" {
        return None;
    }

    let Some(vm) = vm::of_bytes(bytes) else {
        return Some(black_ops(bytes));
    };

    let size = size_at(bytes, at::SIZE1).filter(|size| (vm.header()..=LONGEST).contains(size));
    let inside = |off: usize| size_at(bytes, off).zip(size).is_some_and(|(place, size)| place <= size);
    let (_, _, string_table) = moved(vm.layout);
    let holds = size.is_some()
        && [
            at::EXPORT_OFFSET,
            string_table,
            at::INCLUDE_TABLE,
            at::IMPORT_TABLE,
            at::CSEG_OFFSET,
        ]
        .into_iter()
        .all(inside);

    Some((Kind::Jup, size.filter(|_| holds), u64_at(bytes, at::NAME)))
}

fn black_ops(bytes: &[u8]) -> (Kind, Option<usize>, Option<u64>) {
    let kind = Kind::Object(bytes[0], bytes[7]);
    let (place, tables): (usize, &[usize]) = match (bytes[0], bytes[7]) {
        (0x80, 0x34..=0x36) => (0x48, &[0x18, 0x20, 0x24, 0x30, 0x38]),
        (0x80, 0x37) => (0x44, &[0x18, 0x20, 0x24, 0x30, 0x34]),
        (0x80, 0x38) => (0x48, &[0x2C, 0x30, 0x34, 0x38, 0x3C]),
        _ => return (kind, None, None),
    };

    let size = size_at(bytes, place).filter(|size| (0x58..=LONGEST).contains(size));
    let holds = size.is_some_and(|size| tables.iter().all(|&at| size_at(bytes, at).is_some_and(|place| place <= size)));

    (kind, size.filter(|_| holds), u64_at(bytes, 0x10).filter(|_| holds))
}

fn lua(bytes: &[u8]) -> bool {
    bytes.len() >= 12
        && match &bytes[..4] {
            b"\x1bLua" => (0x50..=0x54).contains(&bytes[4]),
            [0x1b, b'L', b'J', version] => *version == 2 || *version >= 0x80,
            _ => false,
        }
}

pub fn what(bytes: &[u8]) -> Option<Kind> {
    what_raw(bytes).or_else(|| mended_compiled(bytes).map(|_| Kind::Gscbin))
}

pub fn what_raw(bytes: &[u8]) -> Option<Kind> {
    if let Some((kind, ..)) = object(bytes) {
        return Some(kind);
    }

    if lua(bytes) {
        return Some(Kind::Lua);
    }

    if gscbin(bytes).is_some() {
        return Some(Kind::Gscbin);
    }

    None
}

pub fn scan(bytes: &[u8]) -> Vec<Found> {
    let mut starts: Vec<(usize, Kind, Option<usize>, Option<u64>)> = Vec::new();
    let mut i = 0;
    while i + 12 <= bytes.len() {
        let here = &bytes[i..];
        let found = match bytes[i] {
            b'G' if i > 0 && here.starts_with(b"GSC\r\n\0") => object(&bytes[i - 1..]).map(|(kind, len, name)| (i - 1, kind, len, name)),
            b'G' if here.starts_with(b"GSC\0") => {
                gscbin(here).map(|(name, packed, _, code)| (i, Kind::Gscbin, Some(name.len() + 13 + packed.len() + code.len()), None))
            }
            0x1b if lua(here) => Some((i, Kind::Lua, crate::luac::size(here).ok(), None)),
            _ => None,
        };

        match found {
            Some(found) => {
                i = found.0.max(i) + 8;
                starts.push(found);
            }
            None => i += 1,
        }
    }

    let mut out = Vec::with_capacity(starts.len());
    for (n, &(at, kind, said, name)) in starts.iter().enumerate() {
        let next = starts.get(n + 1).map_or(bytes.len(), |(next, ..)| *next);
        let cap = if kind == Kind::Lua { LUA_GUESS } else { GUESS };
        let (len, sure) = match said {
            Some(len) if at + len <= bytes.len() => (len, true),
            _ => ((next - at).min(cap), false),
        };

        out.push(Found {
            at,
            len,
            kind,
            sure,
            name,
            said,
        });
    }

    out
}

pub fn listing(bytes: &[u8]) -> Result<String, String> {
    listing_known(bytes, &Known::default())
}

pub fn listing_known(bytes: &[u8], known: &Known) -> Result<String, String> {
    if lua(bytes) {
        return crate::luac::listing(bytes);
    }

    match object(bytes) {
        Some((Kind::Jup, ..)) => crate::jup::disassembler::decode(bytes).map(|_| crate::jup::disassembler::listing(bytes, known.into())),
        Some((kind, ..)) if kind.read() => crate::objects::listing_known(bytes, None, known),
        Some((kind, ..)) => Err(format!("can't list a {}, there is no opcode map for its vm", kind.word())),
        None => Err("not a supported compiled script".into()),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::{Build, Game, compile, files};

    const SOURCE: &str = "init()\n{\n    level.rounds = 3;\n    level thread watch();\n}\n\nwatch()\n{\n    wait 1;\n}\n";

    pub fn built(game: Game) -> Vec<u8> {
        let compiled = compile(SOURCE, "scripts/mp/demo", game, &|_| None).unwrap();

        files(&compiled, game, Build::default()).into_iter().next().unwrap().1
    }

    #[test]
    fn lua_chunks_of_both_kinds_are_found_and_cut_to_their_own_end() {
        let jit = include_bytes!("../tests/luac/demo.luac");
        let havok = include_bytes!("../tests/luac/havok.luac");
        assert_eq!(
            (what(jit), what(havok), what(b"\x1bLJ\x01 luajit 2.0 is not read")),
            (Some(Kind::Lua), Some(Kind::Lua), None)
        );

        let mut buffer = vec![0x5Au8; 21];
        buffer.extend_from_slice(jit);
        buffer.extend_from_slice(&[0u8; 300]);
        let second = buffer.len();
        buffer.extend_from_slice(havok);
        buffer.extend_from_slice(b"and words after it");

        let found = scan(&buffer);
        assert_eq!(
            found.iter().map(|f| (f.at, f.len, f.kind, f.sure)).collect::<Vec<_>>(),
            [(21, jit.len(), Kind::Lua, true), (second, havok.len(), Kind::Lua, true)]
        );

        assert_eq!(listing(&buffer[21..21 + jit.len()]).unwrap(), crate::luac::listing(jit).unwrap());
    }

    #[test]
    fn compiled_scripts_are_found_among_other_bytes_and_cut_by_their_own_headers() {
        let (jup, bin) = (built(Game::Jup), built(Game::Iw8));
        assert_eq!(
            (what(&jup), what(&bin), what(b"init() {}\n"), what(&[])),
            (Some(Kind::Jup), Some(Kind::Gscbin), None, None)
        );

        let mut buffer = vec![0xAAu8; 37];
        let first = buffer.len();
        buffer.extend_from_slice(&jup);
        buffer.extend_from_slice(b"...GSC\r\n no script, only its letters ...GSC\0 nor this");
        let second = buffer.len();
        buffer.extend_from_slice(&bin);
        buffer.extend_from_slice(&[0u8; 9]);
        let third = buffer.len();
        buffer.extend_from_slice(&jup);
        let fourth = buffer.len();
        buffer.extend_from_slice(b"\x1bLua\x51\x0e\x00\x04\x08\x04\x08 a chunk of hks");

        let found = scan(&buffer);
        assert_eq!(
            found.iter().map(|f| (f.at, f.len, f.kind, f.sure)).collect::<Vec<_>>(),
            [
                (first, jup.len(), Kind::Jup, true),
                (second, bin.len(), Kind::Gscbin, true),
                (third, jup.len(), Kind::Jup, true),
                (fourth, buffer.len() - fourth, Kind::Lua, false)
            ]
        );

        assert!(found[0].name.is_some() && found[0].name == found[2].name);

        let cut = &buffer[found[0].at..found[0].at + found[0].len];
        assert_eq!(listing(cut).unwrap(), listing(&jup).unwrap());
        assert!(listing(&jup).unwrap().contains("watch") || !listing(&jup).unwrap().is_empty());
    }

    #[test]
    fn a_header_that_says_too_much_or_another_vm_is_a_guess_and_never_a_panic() {
        let jup = built(Game::Jup);
        let short = &jup[..jup.len() - 40];
        let found = scan(short);
        assert_eq!(
            (found.len(), found[0].sure, found[0].len, found[0].said),
            (1, false, short.len(), Some(jup.len()))
        );

        let mut buffer = b"\x80GSC\r\n\x00\x36".to_vec();
        buffer.extend_from_slice(&[7u8; 300]);
        let other = buffer.len();
        buffer.extend_from_slice(&jup);

        let found = scan(&buffer);
        assert_eq!(
            (found[0].kind, found[0].len, found[0].sure, found[1].at),
            (Kind::Object(0x80, 0x36), other, false, other)
        );

        assert_eq!(found[0].kind.word(), "black ops 4 gsc");
        assert!(found[0].kind.read() && listing(&buffer[..other]).is_err());

        let mut unknown = b"\x80GSC\r\n\x00\x40".to_vec();
        unknown.extend_from_slice(&[0u8; 64]);
        assert!(!what(&unknown).unwrap().read());
        assert!(listing(&unknown).unwrap_err().contains("no opcode map"));

        for cut in (0..jup.len()).step_by(7) {
            let _ = scan(&jup[cut..]);
            let _ = scan(&jup[..cut]);
            let _ = what(&jup[cut..]);
        }

        let noise: Vec<u8> = (0..4096u32).map(|n| (n.wrapping_mul(2654435761) >> 13) as u8).collect();
        let _ = scan(&noise);
    }

    #[test]
    fn a_header_left_behind_never_hides_the_script_lying_inside_what_it_claims() {
        let jup = built(Game::Jup);
        let mut buffer = jup[..vm::MWIII.header()].to_vec();
        buffer.extend_from_slice(&[0u8; 24]);
        let live = buffer.len();
        buffer.extend_from_slice(&jup);
        buffer.extend_from_slice(&[0u8; 64]);
        let found = scan(&buffer);
        assert_eq!(found.iter().map(|f| f.at).collect::<Vec<_>>(), [0, live]);
        assert_eq!(&buffer[found[1].at..found[1].at + found[1].len], &jup[..]);
        assert!(listing(&buffer[found[1].at..found[1].at + found[1].len]).is_ok());
    }

    #[test]
    fn black_ops_objects_are_cut_by_their_own_headers_and_read_back() {
        let (bo4, war, bo3) = (
            crate::objects::tests::t8_or_t9(0x36),
            crate::objects::tests::t8_or_t9(0x38),
            crate::objects::tests::t7(0x1c),
        );

        let mut buffer = vec![0x55u8; 21];
        let first = buffer.len();
        buffer.extend_from_slice(&bo4);
        buffer.extend_from_slice(&[0u8; 11]);
        let second = buffer.len();
        buffer.extend_from_slice(&war);
        let third = buffer.len();
        buffer.extend_from_slice(&bo3);

        let found = scan(&buffer);
        assert_eq!(
            found.iter().map(|f| (f.at, f.kind, f.sure)).collect::<Vec<_>>(),
            [
                (first, Kind::Object(0x80, 0x36), true),
                (second, Kind::Object(0x80, 0x38), true),
                (third, Kind::Object(0x80, 0x1C), false)
            ]
        );

        assert_eq!((found[0].len, found[1].len), (bo4.len(), war.len()));
        assert_eq!(found[0].name, Some(0x5c41_9e7a_1234_5678));

        assert_eq!(
            (found[0].kind.word(), found[1].kind.word(), found[2].kind.word()),
            ("black ops 4 gsc".into(), "cold war gsc".into(), "black ops 3 gsc".into())
        );

        assert_eq!(listing(&buffer[first..first + found[0].len]).unwrap(), listing(&bo4).unwrap());
        assert_eq!(listing(&buffer[third..]).unwrap(), listing(&bo3).unwrap());

        let (war37, bo4_31) = (crate::objects::tests::t8_or_t9(0x37), crate::objects::tests::t8_or_t9(0x31));
        let found = scan(&war37);
        assert_eq!(
            (found.len(), found[0].kind, found[0].sure, found[0].len),
            (1, Kind::Object(0x80, 0x37), true, war37.len())
        );

        assert_eq!(found[0].kind.word(), "cold war gsc");

        let found = scan(&bo4_31);
        assert_eq!(
            (found[0].kind, found[0].sure, found[0].kind.word()),
            (Kind::Object(0x80, 0x31), false, "black ops 4 gsc".into())
        );

        assert_eq!(listing(&bo4_31).unwrap(), crate::objects::listing(&bo4_31).unwrap());
    }
}
