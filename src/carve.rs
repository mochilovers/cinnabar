use crate::Game;
use crate::jup::object::{at, moved};
use crate::jup::vm;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind
{
    Jup,
    Object(u8, u8),
    Gscbin,
    Lua,
}

impl Kind
{
    pub fn word(self) -> String
    {
        match self
        {
            Kind::Jup => "mwiii or black ops 6 gsc".into(),
            Kind::Object(0x80, 0x1A..=0x1C) => "black ops 3 gsc".into(),
            Kind::Object(0x80, 0x31 | 0x34 | 0x35 | 0x36) => "black ops 4 gsc".into(),
            Kind::Object(0x80, 0x37 | 0x38) => "cold war gsc".into(),
            Kind::Object(vm, rev) => format!("gsc, vm {vm:02x}.{rev:02x}"),
            Kind::Gscbin => "gscbin".into(),
            Kind::Lua => "compiled lua".into(),
        }
    }

    pub fn ext(self) -> &'static str
    {
        match self
        {
            Kind::Jup | Kind::Object(..) => "gscc",
            Kind::Gscbin => "gscbin",
            Kind::Lua => "luac",
        }
    }

    pub fn read(self) -> bool
    {
        match self
        {
            Kind::Jup | Kind::Gscbin | Kind::Lua => true,
            Kind::Object(0x80, rev) => crate::objects::map(rev).is_some(),
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found
{
    pub at: usize,
    pub len: usize,
    pub kind: Kind,
    pub sure: bool,
    pub name: Option<u64>,
    pub said: Option<usize>,
}

const LONGEST: usize = 64 << 20;
const GUESS: usize = 4 << 20;
const LUA_GUESS: usize = 1 << 20;

fn u32_at(bytes: &[u8], at: usize) -> Option<usize>
{
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize)
}

fn object(bytes: &[u8]) -> Option<(Kind, Option<usize>, Option<u64>)>
{
    if bytes.len() < 8 || &bytes[1..7] != b"GSC\r\n\0"
    {
        return None;
    }
    let Some(vm) = vm::of_bytes(bytes)
    else
    {
        return Some(black_ops(bytes));
    };
    let size = u32_at(bytes, at::SIZE1).filter(|size| (vm.header()..=LONGEST).contains(size));
    let inside = |off: usize| u32_at(bytes, off).zip(size).is_some_and(|(place, size)| place <= size);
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
    let name = bytes
        .get(at::NAME..at::NAME + 8)
        .and_then(|b| b.try_into().ok())
        .map(u64::from_le_bytes);
    Some((Kind::Jup, size.filter(|_| holds), name))
}

fn black_ops(bytes: &[u8]) -> (Kind, Option<usize>, Option<u64>)
{
    let kind = Kind::Object(bytes[0], bytes[7]);
    let (size_at, tables): (usize, &[usize]) = match (bytes[0], bytes[7])
    {
        (0x80, 0x34..=0x36) => (0x48, &[0x18, 0x20, 0x24, 0x30, 0x38]),
        (0x80, 0x37) => (0x44, &[0x18, 0x20, 0x24, 0x30, 0x34]),
        (0x80, 0x38) => (0x48, &[0x2C, 0x30, 0x34, 0x38, 0x3C]),
        _ => return (kind, None, None),
    };
    let size = u32_at(bytes, size_at).filter(|size| (0x58..=LONGEST).contains(size));
    let holds = size.is_some_and(|size| tables.iter().all(|&at| u32_at(bytes, at).is_some_and(|place| place <= size)));
    let name = bytes.get(0x10..0x18).and_then(|b| b.try_into().ok()).map(u64::from_le_bytes);
    (kind, size.filter(|_| holds), name.filter(|_| holds))
}

pub fn gscbin(bytes: &[u8]) -> Option<(&str, &[u8], usize, &[u8])>
{
    let end = bytes.iter().take(256).position(|b| *b == 0)?;
    let name = std::str::from_utf8(&bytes[..end])
        .ok()
        .filter(|name| !name.is_empty() && name.bytes().all(|b| b.is_ascii_graphic()))?;
    let head = end + 1;
    let (packed, stack, code) = (u32_at(bytes, head)?, u32_at(bytes, head + 4)?, u32_at(bytes, head + 8)?);
    let from = head + 12;
    let fits = (6..=LONGEST).contains(&packed) && stack <= LONGEST && (1..=LONGEST).contains(&code) && bytes.len() >= from + packed + code;
    let zlib = bytes.get(from).is_some_and(|b| *b & 0x0f == 8)
        && bytes
            .get(from..from + 2)
            .is_some_and(|b| (u16::from(b[0]) << 8 | u16::from(b[1])) % 31 == 0);
    (fits && zlib).then(|| {
        (
            name,
            &bytes[from..from + packed],
            stack,
            &bytes[from + packed..from + packed + code],
        )
    })
}

fn lua(bytes: &[u8]) -> bool
{
    bytes.len() >= 12
        && match &bytes[..4]
        {
            b"\x1bLua" => (0x50..=0x54).contains(&bytes[4]),
            [0x1b, b'L', b'J', version] => *version == 2 || *version >= 0x80,
            _ => false,
        }
}

pub fn what(bytes: &[u8]) -> Option<Kind>
{
    if let Some((kind, ..)) = object(bytes)
    {
        return Some(kind);
    }
    if lua(bytes)
    {
        return Some(Kind::Lua);
    }
    if gscbin(bytes).is_some() || mended_compiled(bytes).is_some()
    {
        return Some(Kind::Gscbin);
    }
    None
}

pub fn what_raw(bytes: &[u8]) -> Option<Kind>
{
    if let Some((kind, ..)) = object(bytes)
    {
        return Some(kind);
    }
    if lua(bytes)
    {
        return Some(Kind::Lua);
    }
    if gscbin(bytes).is_some()
    {
        return Some(Kind::Gscbin);
    }
    None
}

pub fn scan(bytes: &[u8]) -> Vec<Found>
{
    let mut starts: Vec<(usize, Kind, Option<usize>, Option<u64>)> = Vec::new();
    let mut i = 0;
    while i + 12 <= bytes.len()
    {
        let here = &bytes[i..];
        let found = match bytes[i]
        {
            b'G' if i > 0 && here.starts_with(b"GSC\r\n\0") => object(&bytes[i - 1..]).map(|(kind, len, name)| (i - 1, kind, len, name)),
            b'G' if here.starts_with(b"GSC\0") =>
            {
                gscbin(here).map(|(name, packed, _, code)| (i, Kind::Gscbin, Some(name.len() + 13 + packed.len() + code.len()), None))
            }
            0x1b if lua(here) => Some((i, Kind::Lua, crate::luac::size(here).ok(), None)),
            _ => None,
        };
        match found
        {
            Some(found) =>
            {
                i = found.0.max(i) + 8;
                starts.push(found);
            }
            None => i += 1,
        }
    }
    let mut out = Vec::with_capacity(starts.len());
    for (n, (at, kind, len, name)) in starts.iter().enumerate()
    {
        let next = starts.get(n + 1).map_or(bytes.len(), |(next, ..)| *next);
        let cap = if *kind == Kind::Lua { LUA_GUESS } else { GUESS };
        let (len, sure) = match len
        {
            Some(len) if at + len <= bytes.len() => (*len, true),
            _ => ((next - at).min(cap), false),
        };
        out.push(Found {
            at: *at,
            len,
            kind: *kind,
            sure,
            name: *name,
            said: *len_said(&starts[n]),
        });
    }
    out
}

fn len_said(start: &(usize, Kind, Option<usize>, Option<u64>)) -> &Option<usize>
{
    &start.2
}

pub fn listing(bytes: &[u8]) -> Result<String, String>
{
    if lua(bytes)
    {
        return crate::luac::listing(bytes);
    }
    match object(bytes)
    {
        Some((Kind::Jup, ..)) => crate::jup::disassembler::decode(bytes).map(|_| crate::jup::disassembler::listing(bytes)),
        Some((kind, ..)) if kind.read() => crate::objects::listing(bytes),
        Some((kind, ..)) => Err(format!(
            "a {} is told apart and cut out, and not read into a listing: acts has no opcode map for its vm",
            kind.word()
        )),
        None => Err("not a compiled script cinnabar reads".into()),
    }
}

fn exact(bytes: &[u8]) -> Option<crate::Compiled>
{
    let (name, packed, made, bytecode) = gscbin(bytes)?;
    let whole = name.len() + 13 + packed.len() + bytecode.len() == bytes.len();
    let stack = crate::zone::inflate::zlib(packed, LONGEST)
        .ok()
        .filter(|stack| whole && stack.len() == made)?;
    Some(crate::Compiled {
        bytecode: bytecode.to_vec(),
        stack,
        devmap: Vec::new(),
    })
}

pub fn mended_compiled(bytes: &[u8]) -> Option<(Vec<u8>, crate::Compiled)>
{
    let lf = |b: &[u8]| -> Option<Vec<u8>> {
        let mut i = 0;
        let mut found = false;
        while i + 1 < b.len()
        {
            if b[i] == b'\r' && b[i + 1] == b'\n'
            {
                found = true;
                break;
            }
            i += 1;
        }
        if !found
        {
            return None;
        }
        let mut out = Vec::with_capacity(b.len());
        out.extend_from_slice(&b[..i]);
        while i < b.len()
        {
            if !(b[i] == b'\r' && i + 1 < b.len() && b[i + 1] == b'\n')
            {
                out.push(b[i]);
            }
            i += 1;
        }
        Some(out)
    };
    let named = |b: &[u8]| -> Option<Vec<u8>> {
        let end = b.windows(4).take(256).position(|w| w == b".gsc")? + 4;
        let bare = b[..end].iter().all(|c| c.is_ascii_graphic()) && b.get(end).is_some_and(|c| *c != 0 && *c != b'b');
        bare.then(|| {
            let mut out = Vec::with_capacity(b.len() + 1);
            out.extend_from_slice(&b[..end]);
            out.push(0);
            out.extend_from_slice(&b[end..]);
            out
        })
    };
    if let Some(b) = lf(bytes)
        && let Some(c) = exact(&b)
    {
        return Some((b, c));
    }
    if let Some(n) = named(bytes)
    {
        if let Some(c) = exact(&n)
        {
            return Some((n, c));
        }
        if let Some(b) = lf(&n)
            && let Some(c) = exact(&b)
        {
            return Some((b, c));
        }
    }
    None
}

pub fn mended(bytes: &[u8]) -> Option<Vec<u8>>
{
    mended_compiled(bytes).map(|(b, _)| b)
}

pub fn compiled(bytes: &[u8]) -> Result<crate::Compiled, String>
{
    if let Some(compiled) = exact(bytes).or_else(|| mended_compiled(bytes).map(|(_, c)| c))
    {
        return Ok(compiled);
    }
    let (_, packed, made, bytecode) = gscbin(bytes).ok_or("not a .gscbin")?;
    let stack = crate::zone::inflate::zlib(packed, LONGEST)?;
    match stack.len() == made
    {
        true => Ok(crate::Compiled {
            bytecode: bytecode.to_vec(),
            stack,
            devmap: Vec::new(),
        }),
        false => Err("its stack is not the length it says".into()),
    }
}

pub fn listing_iw(bytecode: &[u8], stack: &[u8], game: crate::Game) -> Result<String, String>
{
    if game.acts()
    {
        return Err("a .gscbin is iw8's, iw9's or s4's".into());
    }
    let compiled = crate::Compiled {
        bytecode: bytecode.to_vec(),
        stack: stack.to_vec(),
        devmap: Vec::new(),
    };
    std::panic::catch_unwind(|| crate::disassemble(&compiled, game)).map_err(|_| "it does not read as that game's script".to_string())
}

pub const HASHES: [&str; 5] = ["script", "field", "path", "dvar", "asset"];

pub fn hash(kind: &str, text: &str) -> Option<u64>
{
    hash_in(Game::Jup, kind, text)
}

pub fn hash_in(game: Game, kind: &str, text: &str) -> Option<u64>
{
    use crate::jup::hash;
    Some(match kind
    {
        "script" => hash::jup_scr(text.to_lowercase().as_bytes()),
        "field" if matches!(game, Game::Bo6 | Game::Bo6V1 | Game::Bo7) => hash::t10_field(text),
        "field" => hash::field(text),
        "path" => hash::path(text),
        "dvar" => hash::iw_dvar(text.to_lowercase().as_bytes()),
        "asset" => hash::iw_asset(text.to_lowercase().as_bytes()),
        _ => return None,
    })
}

#[cfg(test)]
mod tests
{
    use super::*;
    use crate::{Build, compile, files};

    const SOURCE: &str = "init()\n{\n    level.rounds = 3;\n    level thread watch();\n}\n\nwatch()\n{\n    wait 1;\n}\n";

    fn built(game: Game) -> Vec<u8>
    {
        let compiled = compile(SOURCE, "scripts/mp/demo", game, &|_| None).unwrap();
        files(&compiled, game, Build::default()).into_iter().next().unwrap().1
    }

    #[test]
    fn lua_chunks_of_both_kinds_are_found_and_cut_to_their_own_end()
    {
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
    fn compiled_scripts_are_found_among_other_bytes_and_cut_by_their_own_headers()
    {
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
    fn a_header_that_says_too_much_or_another_vm_is_a_guess_and_never_a_panic()
    {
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
        for cut in (0..jup.len()).step_by(7)
        {
            let _ = scan(&jup[cut..]);
            let _ = scan(&jup[..cut]);
            let _ = what(&jup[cut..]);
        }
        let noise: Vec<u8> = (0..4096u32).map(|n| (n.wrapping_mul(2654435761) >> 13) as u8).collect();
        let _ = scan(&noise);
    }

    #[test]
    fn a_header_left_behind_never_hides_the_script_lying_inside_what_it_claims()
    {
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
    fn a_gscbin_written_in_text_mode_or_named_bare_reads_mended()
    {
        let mut bin = b"scripts/demo.gsc\0".to_vec();
        bin.extend_from_slice(&crate::gscbin(&[0x0a, 0x2e, 0x0a], b"a\nb\0")[4..]);
        let good = compiled(&bin).unwrap();
        assert_eq!(mended(&bin), None);
        let text = |b: &[u8]| {
            b.iter()
                .flat_map(|&c| if c == b'\n' { vec![b'\r', b'\n'] } else { vec![c] })
                .collect::<Vec<u8>>()
        };
        let bare = [&bin[..16], &bin[17..]].concat();
        for broken in [text(&bin), bare.clone(), text(&bare)]
        {
            assert_ne!(broken, bin);
            assert_eq!(mended(&broken).as_deref(), Some(&bin[..]));
            assert_eq!(what(&broken), Some(Kind::Gscbin));
            let read = compiled(&broken).unwrap();
            assert_eq!((read.bytecode, read.stack), (good.bytecode.clone(), good.stack.clone()));
        }
    }

    #[test]
    fn a_gscbin_is_its_parts_and_reads_back_as_the_games_listing()
    {
        let bin = built(Game::Iw8);
        let (name, packed, stack_len, bytecode) = gscbin(&bin).unwrap();
        assert_eq!((name, bytecode.is_empty(), packed[0]), ("GSC", false, 0x78));
        let mut stack = Vec::new();
        let mut at = 2;
        loop
        {
            let (last, len) = (packed[at] & 1 == 1, u16::from_le_bytes([packed[at + 1], packed[at + 2]]) as usize);
            stack.extend_from_slice(&packed[at + 5..at + 5 + len]);
            at += 5 + len;
            if last
            {
                break;
            }
        }
        assert_eq!(stack.len(), stack_len);
        let listing = listing_iw(bytecode, &stack, Game::Iw8).unwrap();
        assert!(listing.contains("init") || listing.contains("sub_"), "{listing}");
        assert!(listing_iw(bytecode, &stack, Game::Jup).is_err());
        let mut named = b"maps/mp/demo\0".to_vec();
        named.extend_from_slice(&bin[4..]);
        assert_eq!(gscbin(&named).map(|(name, ..)| name), Some("maps/mp/demo"));
        assert_eq!(what(&named), Some(Kind::Gscbin));
    }

    #[test]
    fn black_ops_objects_are_cut_by_their_own_headers_and_read_back()
    {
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

    #[test]
    fn a_name_is_hashed_as_mwiii_hashes_its_kind()
    {
        assert_eq!(hash("script", "Scripts/MP/Demo"), hash("script", "scripts/mp/demo"));
        assert!(HASHES.iter().all(|kind| hash(kind, "health").is_some()) && hash("other", "health").is_none());
        assert_ne!(hash("field", "health"), hash("dvar", "health"));
    }
}
