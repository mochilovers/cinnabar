mod acts;
pub mod carve;
mod fault;
mod front;
mod iw;
mod jup;
pub mod luac;
pub mod objects;
pub mod sense;
pub mod zone;

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::mpsc;

pub const HEADER: &str = "// decompiled by cinnabar https://github.com/mochilovers/cinnabar\n";

#[derive(Default)]
pub(crate) struct FxHasher(u64);

impl Hasher for FxHasher
{
    #[inline]
    fn finish(&self) -> u64
    {
        self.0
    }

    #[inline]
    fn write(&mut self, bytes: &[u8])
    {
        const K: u64 = 0x517cc1b727220a95;
        let mut h = self.0;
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
        self.0 = h;
    }

    #[inline]
    fn write_u8(&mut self, n: u8)
    {
        self.write_u64(n as u64);
    }

    #[inline]
    fn write_u16(&mut self, n: u16)
    {
        self.write_u64(n as u64);
    }

    #[inline]
    fn write_u32(&mut self, n: u32)
    {
        self.write_u64(n as u64);
    }

    #[inline]
    fn write_u64(&mut self, n: u64)
    {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x517cc1b727220a95);
    }

    #[inline]
    fn write_usize(&mut self, n: usize)
    {
        self.write_u64(n as u64);
    }

    #[inline]
    fn write_i32(&mut self, n: i32)
    {
        self.write_u64(n as u64);
    }
}

pub(crate) type FxMap<K, V> = HashMap<K, V, BuildHasherDefault<FxHasher>>;
pub(crate) type FxSet<K> = HashSet<K, BuildHasherDefault<FxHasher>>;

use fault::{Done, Fault, Files};
use front::Front;
use front::ast::{Decl, Program};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Game
{
    Iw5,
    Iw6,
    Iw7,
    Iw8,
    Iw9,
    S1,
    S2,
    S4,
    H1,
    H2,
    Jup,
    Bo6,
    Bo6V1,
    Bo7,
}

impl Game
{
    pub const ALL: [Game; 14] = [
        Game::Iw5,
        Game::Iw6,
        Game::Iw7,
        Game::Iw8,
        Game::Iw9,
        Game::S1,
        Game::S2,
        Game::S4,
        Game::H1,
        Game::H2,
        Game::Jup,
        Game::Bo6,
        Game::Bo6V1,
        Game::Bo7,
    ];

    pub fn from_name(name: &str) -> Option<Game>
    {
        match name.to_ascii_lowercase().as_str()
        {
            "iw5" | "mw3" => Some(Game::Iw5),
            "iw6" | "ghosts" => Some(Game::Iw6),
            "iw7" | "infinitewarfare" => Some(Game::Iw7),
            "iw8" | "mw19" => Some(Game::Iw8),
            "iw9" | "mw22" => Some(Game::Iw9),
            "s1" | "aw" => Some(Game::S1),
            "s2" | "wwii" | "ww2" => Some(Game::S2),
            "s4" | "vanguard" => Some(Game::S4),
            "h1" | "mwr" => Some(Game::H1),
            "h2" | "mw2cr" => Some(Game::H2),
            "jup" | "mwiii" | "mw23" => Some(Game::Jup),
            "bo6" | "t10" | "cer" | "blackops6" => Some(Game::Bo6),
            "bo6_v1" | "bo6v1" => Some(Game::Bo6V1),
            "bo7" | "t11" | "sat" | "blackops7" => Some(Game::Bo7),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str
    {
        match self
        {
            Game::Iw5 => "iw5",
            Game::Iw6 => "iw6",
            Game::Iw7 => "iw7",
            Game::Iw8 => "iw8",
            Game::Iw9 => "iw9",
            Game::S1 => "s1",
            Game::S2 => "s2",
            Game::S4 => "s4",
            Game::H1 => "h1",
            Game::H2 => "h2",
            Game::Jup => "jup",
            Game::Bo6 => "bo6",
            Game::Bo6V1 => "bo6_v1",
            Game::Bo7 => "bo7",
        }
    }

    pub fn acts(self) -> bool
    {
        matches!(self, Game::Jup | Game::Bo6 | Game::Bo6V1 | Game::Bo7)
    }

    fn backend(self) -> &'static dyn Backend
    {
        match self
        {
            Game::Iw5 => &iw::IW5,
            Game::Iw6 => &iw::IW6,
            Game::Iw7 => &iw::IW7,
            Game::Iw8 => &iw::IW8,
            Game::Iw9 => &iw::IW9,
            Game::S1 => &iw::S1,
            Game::S2 => &iw::S2,
            Game::S4 => &iw::S4,
            Game::H1 => &iw::H1,
            Game::H2 => &iw::H2,
            Game::Jup => &jup::JUP,
            Game::Bo6 => &jup::BO6,
            Game::Bo6V1 => &jup::BO6_V1,
            Game::Bo7 => &jup::BO7,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mistake
{
    pub line: usize,
    pub col: usize,
    pub said: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Compiled
{
    pub bytecode: Vec<u8>,
    pub stack: Vec<u8>,
    pub devmap: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Build
{
    #[default]
    Dev,
    Prod,
}

pub(crate) trait Backend: Sync
{
    fn build(&self, source: &str, name: &str, build: Build, defines: &[Define], includes: Read, lenient: bool)
    -> Result<Compiled, Mistake>;
    fn listing(&self, compiled: &Compiled) -> String;
    fn files(&self, compiled: &Compiled) -> Vec<(&'static str, Vec<u8>)>;
    fn decompile(&self, compiled: &Compiled) -> Result<String, String>
    {
        let _ = compiled;
        Err("no decompiler for this game yet".to_string())
    }
}

#[derive(Default)]
pub(crate) struct Includes
{
    pub files: Vec<Included>,
    pub unread: Vec<String>,
}

pub(crate) struct Included
{
    pub path: String,
    pub funcs: Vec<String>,
}

pub(crate) const STACK: usize = 64 << 20;

#[cfg(windows)]
pub(crate) fn has_roomy_stack() -> bool
{
    unsafe extern "system"
    {
        fn GetCurrentThreadStackLimits(low: *mut usize, high: *mut usize);
    }
    let (mut low, mut high) = (0usize, 0usize);
    unsafe { GetCurrentThreadStackLimits(&mut low, &mut high) };
    high.saturating_sub(low) >= STACK
}

#[cfg(not(windows))]
pub(crate) fn has_roomy_stack() -> bool
{
    false
}

pub fn check(source: &str, name: &str, game: Game) -> Vec<Mistake>
{
    let none = |_: &str| None;
    roomy(&none, |read| run(source, name, game, Build::Dev, read, true))
        .err()
        .into_iter()
        .collect()
}

pub fn check_with(source: &str, name: &str, game: Game, includes: &dyn Fn(&str) -> Option<String>) -> Vec<Mistake>
{
    roomy(includes, |read| run(source, name, game, Build::Dev, read, false))
        .err()
        .into_iter()
        .collect()
}

pub fn compile(source: &str, name: &str, game: Game, includes: &dyn Fn(&str) -> Option<String>) -> Result<Compiled, Vec<Mistake>>
{
    compile_build(source, name, game, Build::Dev, includes)
}

pub fn compile_build(
    source: &str,
    name: &str,
    game: Game,
    build: Build,
    includes: &dyn Fn(&str) -> Option<String>,
) -> Result<Compiled, Vec<Mistake>>
{
    roomy(includes, |read| run(source, name, game, build, read, false)).map_err(|m| vec![m])
}

pub fn disassemble(compiled: &Compiled, game: Game) -> String
{
    game.backend().listing(compiled)
}

pub fn decompile(compiled: &Compiled, game: Game) -> Result<String, String>
{
    game.backend().decompile(compiled).map(|text| format!("{}{text}", HEADER))
}

pub fn files(compiled: &Compiled, game: Game, build: Build) -> Vec<(&'static str, Vec<u8>)>
{
    let _ = build;
    game.backend().files(compiled)
}

pub(crate) type Read<'a> = &'a dyn Fn(&str) -> Option<String>;

fn internal() -> Mistake
{
    Mistake {
        line: 1,
        col: 1,
        said: "internal compiler error".to_string(),
    }
}

fn roomy<T: Send>(includes: Read, work: impl FnOnce(Read) -> Result<T, Mistake> + Send) -> Result<T, Mistake>
{
    if has_roomy_stack()
    {
        return match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(includes)))
        {
            Ok(out) => out,
            Err(_) => Err(internal()),
        };
    }
    let (ask, asked) = mpsc::channel::<String>();
    let (answer, answered) = mpsc::channel::<Option<String>>();
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new().stack_size(STACK).spawn_scoped(scope, move || {
            let read = move |name: &str| -> Option<String> {
                ask.send(name.to_string()).ok()?;
                answered.recv().ok().flatten()
            };
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&read)))
        });
        let worker = match worker
        {
            Ok(worker) => worker,
            Err(_) =>
            {
                return Err(Mistake {
                    line: 1,
                    col: 1,
                    said: "couldn't start a compile thread".to_string(),
                });
            }
        };
        for name in asked.iter()
        {
            if answer.send(includes(&name)).is_err()
            {
                break;
            }
        }
        match worker.join()
        {
            Ok(Ok(out)) => out,
            _ => Err(internal()),
        }
    })
}

fn run(source: &str, name: &str, game: Game, build: Build, includes: Read, lenient: bool) -> Result<Compiled, Mistake>
{
    game.backend().build(source, name, build, &[], includes, lenient)
}

pub type Define = (String, String);

pub fn define_of(arg: &str) -> Option<Define>
{
    let (name, text) = arg.split_once('=').unwrap_or((arg, ""));
    match name.is_empty()
    {
        true => None,
        false => Some((name.to_string(), text.to_string())),
    }
}

pub fn compile_defined(
    source: &str,
    name: &str,
    game: Game,
    build: Build,
    defines: &[Define],
    includes: &dyn Fn(&str) -> Option<String>,
) -> Result<Compiled, Vec<Mistake>>
{
    roomy(includes, |read| game.backend().build(source, name, build, defines, read, false)).map_err(|m| vec![m])
}

pub fn check_defined(source: &str, name: &str, game: Game, defines: &[Define], includes: &dyn Fn(&str) -> Option<String>) -> Vec<Mistake>
{
    roomy(includes, |read| game.backend().build(source, name, Build::Dev, defines, read, true))
        .err()
        .into_iter()
        .collect()
}

pub(crate) fn gsc_tool(
    spec: &iw::Spec,
    source: &str,
    name: &str,
    build: Build,
    includes: Read,
    lenient: bool,
) -> Result<Compiled, Mistake>
{
    let front = spec.front(build == Build::Dev);
    let (program, files) = front::parse(name, source, front, includes, lenient);
    let program = program.map_err(|f| mistake(f, &files))?;
    let read = read_includes(&program, front, includes, lenient).map_err(|f| mistake(f, &files))?;
    spec.compile(&program, &read, front.dev).map_err(|f| mistake(f, &files))
}

fn zlib_stored(data: &[u8]) -> Vec<u8>
{
    let mut out = vec![0x78, 0x01];
    let mut chunks = data.chunks(0xFFFF).peekable();
    if chunks.peek().is_none()
    {
        out.extend_from_slice(&[1, 0, 0, 0xFF, 0xFF]);
    }
    while let Some(chunk) = chunks.next()
    {
        let last = chunks.peek().is_none();
        out.push(last as u8);
        let len = chunk.len() as u16;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(chunk);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for byte in data
    {
        a = (a + *byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    out.extend_from_slice(&((b << 16) | a).to_be_bytes());
    out
}

const HELD: std::ops::Range<u32> = 0xF780..0xF800;

fn held(byte: u8) -> char
{
    char::from_u32(0xF700 + byte as u32).unwrap_or(char::REPLACEMENT_CHARACTER)
}

fn keep(out: &mut String, text: &str)
{
    for c in text.chars()
    {
        match HELD.contains(&(c as u32))
        {
            true => out.extend(c.encode_utf8(&mut [0; 4]).bytes().map(held)),
            false => out.push(c),
        }
    }
}

pub fn text_of(bytes: &[u8]) -> String
{
    if bytes.is_ascii()
    {
        return String::from_utf8(bytes.to_vec()).unwrap_or_default();
    }
    let mut out = String::with_capacity(bytes.len());
    let mut rest = bytes;
    loop
    {
        match std::str::from_utf8(rest)
        {
            Ok(text) =>
            {
                keep(&mut out, text);
                return out;
            }
            Err(e) =>
            {
                let (good, bad) = rest.split_at(e.valid_up_to());
                keep(&mut out, std::str::from_utf8(good).unwrap_or_default());
                let cut = e.error_len().unwrap_or(bad.len());
                out.extend(bad[..cut].iter().copied().map(held));
                rest = &bad[cut..];
            }
        }
    }
}

pub(crate) fn bytes_of(text: &str) -> Vec<u8>
{
    if text.is_ascii()
    {
        return text.as_bytes().to_vec();
    }
    let mut out = Vec::with_capacity(text.len());
    for c in text.chars()
    {
        match HELD.contains(&(c as u32))
        {
            true => out.push((c as u32 - 0xF700) as u8),
            false => out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()),
        }
    }
    out
}

pub(crate) fn gscbin(bytecode: &[u8], stack: &[u8]) -> Vec<u8>
{
    let packed = zlib_stored(stack);
    let mut out = b"GSC\0".to_vec();
    out.extend_from_slice(&(packed.len() as u32).to_le_bytes());
    out.extend_from_slice(&(stack.len() as u32).to_le_bytes());
    out.extend_from_slice(&(bytecode.len() as u32).to_le_bytes());
    out.extend_from_slice(&packed);
    out.extend_from_slice(bytecode);
    out
}

fn read_includes(program: &Program, front: Front, includes: &dyn Fn(&str) -> Option<String>, lenient: bool) -> Done<Includes>
{
    let mut out = Includes::default();
    let mut seen = HashSet::new();
    for inc in &program.includes
    {
        if !seen.insert(inc.path.as_str())
        {
            return Err(Fault::at(inc.pos, format!("duplicated include file {}", inc.path)));
        }
        let file = format!("{}.gsc", inc.path);
        let text = match includes(&file)
        {
            Some(text) => text,
            None if lenient =>
            {
                out.unread.push(inc.path.clone());
                continue;
            }
            None =>
            {
                return Err(Fault::at(
                    inc.pos,
                    format!("parsing include file '{}': couldn't open {file}", inc.path),
                ));
            }
        };
        let (parsed, files) = front::parse(&inc.path, &text, front, includes, lenient);
        let parsed = parsed.map_err(|f| {
            let at = f
                .pos
                .map(|p| format!(" at {}:{}:{}", files.name(p.file), p.line, p.col))
                .unwrap_or_default();
            Fault::at(inc.pos, format!("parsing include file '{}': {}{at}", inc.path, f.said))
        })?;
        let funcs = parsed
            .decls
            .iter()
            .filter_map(|d| match d
            {
                Decl::Function(f) => Some(f.name.value.clone()),
                _ => None,
            })
            .collect();
        out.files.push(Included {
            path: inc.path.clone(),
            funcs,
        });
    }
    Ok(out)
}

fn mistake(fault: Fault, files: &Files) -> Mistake
{
    let pos = fault.pos.unwrap_or(fault::Pos { file: 0, line: 1, col: 1 });
    if pos.file == 0
    {
        return Mistake {
            line: pos.line as usize,
            col: pos.col as usize,
            said: fault.said,
        };
    }
    let root = files.root(pos);
    let said = format!("{} (in {} at {}:{})", fault.said, files.name(pos.file), pos.line, pos.col);
    Mistake {
        line: root.line as usize,
        col: root.col as usize,
        said,
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn games_by_name()
    {
        assert_eq!(Game::from_name("MW19"), Some(Game::Iw8));
        assert_eq!(Game::from_name("mw22"), Some(Game::Iw9));
        assert_eq!(Game::from_name("vanguard"), Some(Game::S4));
        assert_eq!(Game::from_name("MWIII"), Some(Game::Jup));
        assert_eq!(Game::from_name("jup"), Some(Game::Jup));
        assert_eq!(Game::from_name("mw23"), Some(Game::Jup));
        assert_eq!(Game::from_name("t6"), None);
        for game in Game::ALL
        {
            assert_eq!(Game::from_name(game.name()), Some(game));
        }
    }

    #[test]
    fn bytes_that_are_not_utf8_come_back_unchanged()
    {
        assert_eq!(text_of(b"Anton\xedn"), "Anton\u{F7ED}n");
        assert_eq!(text_of("caf\u{e9}".as_bytes()), "caf\u{e9}");
        for bytes in [
            &b"Anton\xedn"[..],
            "caf\u{e9}".as_bytes(),
            "\u{F7ED}".as_bytes(),
            b"a\xc3",
            b"\xff\xfe x \xe9\x80",
        ]
        {
            assert_eq!(bytes_of(&text_of(bytes)), bytes);
        }
    }

    #[test]
    fn latin1_strings_round_trip_through_the_decompiler()
    {
        let source = text_of(b"main()\n{\n    level.name = \"Zerst\xf6rer\";\n}\n");
        for game in [Game::Iw5, Game::Iw6, Game::H1, Game::Iw8]
        {
            let first = compile_build(&source, "t.gsc", game, Build::Prod, &|_| None).unwrap();
            assert!(first.stack.windows(9).any(|w| w == b"Zerst\xf6rer"), "{game:?}");
            let text = decompile(&first, game).unwrap();
            assert!(text.contains("Zerst\u{F7F6}rer"), "{game:?}: {text}");
            let again = compile_build(&text, "t.gsc", game, Build::Prod, &|_| None).unwrap();
            assert_eq!((again.bytecode, again.stack), (first.bytecode, first.stack), "{game:?}");
        }
    }

    #[test]
    fn stored_zlib_is_well_formed()
    {
        let z = zlib_stored(b"abc");
        assert_eq!(&z[..2], &[0x78, 0x01]);
        assert_eq!(z[2], 1);
        assert_eq!(&z[3..7], &[3, 0, 0xFC, 0xFF]);
        assert_eq!(&z[7..10], b"abc");
        assert_eq!(&z[10..], &0x024d0127u32.to_be_bytes());
    }

    #[test]
    fn header_mistakes_point_at_the_inline()
    {
        let headers = |name: &str| (name == "h.gsh").then(|| "#define A\nmain() {}\n".to_string());
        let found = check_with("#inline h;\n", "t.gsc", Game::Iw8, &headers);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].line, found[0].col), (1, 1));
        assert!(
            found[0].said.starts_with("not allowed inside a gsh file (in h.gsh at 2:1)"),
            "{}",
            found[0].said
        );
    }

    #[test]
    fn check_takes_unread_includes_on_trust()
    {
        let source = "#include scripts\\mp\\utility;\nmain()\n{\n    foo();\n}\n";
        assert!(check(source, "t.gsc", Game::Iw8).is_empty());
        let found = check_with(source, "t.gsc", Game::Iw8, &|_| None);
        assert_eq!(found[0].line, 1);
        assert!(found[0].said.contains("couldn't open scripts/mp/utility.gsc"));
    }
}
