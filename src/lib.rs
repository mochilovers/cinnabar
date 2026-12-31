mod acts;
mod assembly;
mod bytes;
pub mod carve;
mod context;
mod encoding;
mod fault;
mod front;
mod gscbin;
mod iw;
mod jup;
pub mod luac;
mod names;
mod number;
pub mod objects;
pub mod sense;
mod stack;
mod text;
mod zlib;
pub mod zone;

pub(crate) use rustc_hash::{FxHashMap as FxMap, FxHashSet as FxSet};

pub const HEADER: &str = "// decompiled by cinnabar https://github.com/mochilovers/cinnabar\n";

pub use assembly::{Assembly, Instruction, Routine};
pub use context::Context;
pub use encoding::{bytes_of, text_of};
pub use names::{Kind, Known, Refused};
pub use stack::internal;

use fault::{Files, mistake};
use names::Own;
use stack::roomy;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Game {
    Iw5,
    Iw6,
    Iw7,
    Iw8,
    Iw8_120,
    Iw9,
    S1,
    S2,
    S4,
    H1,
    H2,
    Jup,
    JupSp,
    Bo6,
    Bo6V1,
    Bo7,
    Mw4,
    Mw4_1b,
    Mw4_1a,
    T9,
}

impl Game {
    pub const ALL: [Game; 20] = [
        Game::Iw5,
        Game::Iw6,
        Game::Iw7,
        Game::Iw8,
        Game::Iw8_120,
        Game::Iw9,
        Game::S1,
        Game::S2,
        Game::S4,
        Game::H1,
        Game::H2,
        Game::Jup,
        Game::JupSp,
        Game::Bo6,
        Game::Bo6V1,
        Game::Bo7,
        Game::Mw4,
        Game::Mw4_1b,
        Game::Mw4_1a,
        Game::T9,
    ];

    pub fn from_name(name: &str) -> Option<Game> {
        match name.to_ascii_lowercase().as_str() {
            "iw5" | "mw3" => Some(Game::Iw5),
            "iw6" | "ghosts" => Some(Game::Iw6),
            "iw7" | "infinitewarfare" => Some(Game::Iw7),
            "iw8" | "mw19" => Some(Game::Iw8),
            "iw8_120" | "mw19_120" => Some(Game::Iw8_120),
            "iw9" | "mw22" => Some(Game::Iw9),
            "s1" | "aw" => Some(Game::S1),
            "s2" | "wwii" | "ww2" => Some(Game::S2),
            "s4" | "vanguard" => Some(Game::S4),
            "h1" | "mwr" => Some(Game::H1),
            "h2" | "mw2cr" => Some(Game::H2),
            "jup" | "mwiii" | "mw23" => Some(Game::Jup),
            "jup_sp" | "mwiii_sp" | "jupa" | "mwiiia" | "mw23a" => Some(Game::JupSp),
            "bo6" | "t10" | "cer" | "blackops6" => Some(Game::Bo6),
            "bo6_v1" | "bo6v1" => Some(Game::Bo6V1),
            "bo7" | "t11" | "sat" | "blackops7" => Some(Game::Bo7),
            "mw4" | "iw10" | "modernwarfare7" => Some(Game::Mw4),
            "mw4_1b" | "iw10_1b" | "modernwarfare7_1b" => Some(Game::Mw4_1b),
            "mw4_1a" | "iw10_1a" | "modernwarfare7_1a" => Some(Game::Mw4_1a),
            "t9" | "cw" | "bocw" | "coldwar" | "blackopscoldwar" => Some(Game::T9),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Game::Iw5 => "iw5",
            Game::Iw6 => "iw6",
            Game::Iw7 => "iw7",
            Game::Iw8 => "iw8",
            Game::Iw8_120 => "iw8_120",
            Game::Iw9 => "iw9",
            Game::S1 => "s1",
            Game::S2 => "s2",
            Game::S4 => "s4",
            Game::H1 => "h1",
            Game::H2 => "h2",
            Game::Jup => "jup",
            Game::JupSp => "jup_sp",
            Game::Bo6 => "bo6",
            Game::Bo6V1 => "bo6_v1",
            Game::Bo7 => "bo7",
            Game::Mw4 => "mw4",
            Game::Mw4_1b => "mw4_1b",
            Game::Mw4_1a => "mw4_1a",
            Game::T9 => "t9",
        }
    }

    pub fn acts(self) -> bool {
        matches!(
            self,
            Game::Jup | Game::JupSp | Game::Bo6 | Game::Bo6V1 | Game::Bo7 | Game::Mw4 | Game::Mw4_1b | Game::Mw4_1a | Game::T9
        )
    }

    pub fn define_of(self, arg: &str) -> Option<Define> {
        let (name, text) = define_of(arg)?;

        Some(match self.acts() || arg.contains('=') {
            true => (name, text),
            false => (name, "1".to_string()),
        })
    }

    fn backend(self) -> &'static dyn Backend {
        match self {
            Game::Iw5 => &iw::IW5,
            Game::Iw6 => &iw::IW6,
            Game::Iw7 => &iw::IW7,
            Game::Iw8 => &iw::IW8,
            Game::Iw8_120 => &iw::IW8_120,
            Game::Iw9 => &iw::IW9,
            Game::S1 => &iw::S1,
            Game::S2 => &iw::S2,
            Game::S4 => &iw::S4,
            Game::H1 => &iw::H1,
            Game::H2 => &iw::H2,
            Game::Jup => &jup::JUP,
            Game::JupSp => &jup::JUP_SP,
            Game::Bo6 => &jup::BO6,
            Game::Bo6V1 => &jup::BO6_V1,
            Game::Bo7 => &jup::BO7,
            Game::Mw4 => &jup::MW4,
            Game::Mw4_1b => &jup::MW4_1B,
            Game::Mw4_1a => &jup::MW4_1A,
            Game::T9 => &jup::T9,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mistake {
    pub line: usize,
    pub col: usize,
    pub said: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Compiled {
    pub bytecode: Vec<u8>,
    pub stack: Vec<u8>,
    pub devmap: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Build {
    #[default]
    Dev,
    Prod,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Options {
    pub build: Build,
    pub devmap: Option<bool>,
    pub defines: Vec<Define>,
    pub lenient: bool,
    pub client: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Include {
    Source(String),
    Compiled(Compiled),
    Functions(Vec<String>),
    Refused(String),
    Missing,
}

impl From<Option<String>> for Include {
    fn from(text: Option<String>) -> Include {
        match text {
            Some(text) => Include::Source(text),
            None => Include::Missing,
        }
    }
}

pub(crate) struct Job<'a> {
    pub source: &'a str,
    pub name: &'a str,
    pub options: &'a Options,
    pub own: Option<&'a Own>,
    pub includes: Read<'a>,
}

impl Job<'_> {
    pub fn dev(&self) -> bool {
        self.options.build == Build::Dev
    }

    fn end(&self) -> &'static str {
        match self.options.client {
            true => ".csc",
            false => ".gsc",
        }
    }

    fn defines(&self) -> Result<String, Mistake> {
        front::command_line(&self.options.defines).map_err(|f| mistake(f, &Files::default()))
    }
}

pub(crate) trait Backend: Sync {
    fn build(&self, job: &Job) -> Result<Compiled, Mistake>;

    fn functions(&self, job: &Job) -> Result<Vec<String>, Mistake>;

    fn listing(&self, compiled: &Compiled, own: Option<&Own>) -> String;

    fn assembly(&self, compiled: &Compiled, own: Option<&Own>) -> Result<Assembly, String>;

    fn files(&self, compiled: &Compiled) -> Vec<(&'static str, Vec<u8>)>;

    fn decompile(&self, compiled: &Compiled, own: Option<&Own>) -> Result<String, String>;

    fn id(&self, own: &Own, kind: Kind, name: &str) -> Option<u64>;

    fn name<'a>(&'a self, own: &'a Own, kind: Kind, id: u64) -> Option<&'a str>;

    fn shown(&self, own: &Own, kind: Kind, id: u64) -> Option<String>;

    fn names(&self, own: &Own, kind: Kind) -> Vec<(String, u64)>;

    fn add(&self, own: &mut Own, kind: Kind, name: &str, id: Option<u64>) -> Result<u64, Refused>;

    fn remove(&self, own: &mut Own, kind: Kind, name: &str) -> Option<u64>;

    fn learns(&self) -> bool;
}

pub fn check(source: &str, name: &str, game: Game) -> Vec<Mistake> {
    check_defined(source, name, game, &[], &|_| None)
}

pub fn check_with(source: &str, name: &str, game: Game, includes: &dyn Fn(&str) -> Option<String>) -> Vec<Mistake> {
    compile(source, name, game, includes).err().unwrap_or_default()
}

pub fn compile(source: &str, name: &str, game: Game, includes: &dyn Fn(&str) -> Option<String>) -> Result<Compiled, Vec<Mistake>> {
    compile_build(source, name, game, Build::Dev, includes)
}

pub fn compile_build(
    source: &str,
    name: &str,
    game: Game,
    build: Build,
    includes: &dyn Fn(&str) -> Option<String>,
) -> Result<Compiled, Vec<Mistake>> {
    compile_defined(source, name, game, build, &[], includes)
}

pub fn disassemble(compiled: &Compiled, game: Game) -> String {
    game.backend().listing(compiled, None)
}

pub fn decompile(compiled: &Compiled, game: Game) -> Result<String, String> {
    game.backend().decompile(compiled, None).map(|text| format!("{HEADER}{text}"))
}

pub fn files(compiled: &Compiled, game: Game, build: Build) -> Vec<(&'static str, Vec<u8>)> {
    let _ = build;

    game.backend().files(compiled)
}

pub(crate) type Read<'a> = &'a dyn Fn(&str) -> Include;

pub type Define = (String, String);

pub fn define_of(arg: &str) -> Option<Define> {
    let (name, text) = arg.split_once('=').unwrap_or((arg, ""));

    match name.is_empty() {
        true => None,
        false => Some((name.to_string(), text.to_string())),
    }
}

pub(crate) fn build(
    game: Game,
    own: Option<&Own>,
    source: &str,
    name: &str,
    options: &Options,
    includes: Read,
) -> Result<Compiled, Vec<Mistake>> {
    roomy(includes, |includes| {
        game.backend().build(&Job {
            source,
            name,
            options,
            own,
            includes,
        })
    })
    .map_err(|m| vec![m])
}

pub fn compile_defined(
    source: &str,
    name: &str,
    game: Game,
    build: Build,
    defines: &[Define],
    includes: &dyn Fn(&str) -> Option<String>,
) -> Result<Compiled, Vec<Mistake>> {
    let options = Options {
        build,
        defines: defines.to_vec(),
        ..Options::default()
    };

    self::build(game, None, source, name, &options, &|name| includes(name).into())
}

pub fn check_defined(source: &str, name: &str, game: Game, defines: &[Define], includes: &dyn Fn(&str) -> Option<String>) -> Vec<Mistake> {
    let options = Options {
        defines: defines.to_vec(),
        lenient: true,
        ..Options::default()
    };

    build(game, None, source, name, &options, &|name| includes(name).into())
        .err()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_by_name() {
        assert_eq!(Game::from_name("MW19"), Some(Game::Iw8));
        assert_eq!(Game::from_name("mw22"), Some(Game::Iw9));
        assert_eq!(Game::from_name("vanguard"), Some(Game::S4));
        assert_eq!(Game::from_name("MWIII"), Some(Game::Jup));
        assert_eq!(Game::from_name("jup"), Some(Game::Jup));
        assert_eq!(Game::from_name("mw23"), Some(Game::Jup));
        assert_eq!(Game::from_name("t6"), None);

        for game in Game::ALL {
            assert_eq!(Game::from_name(game.name()), Some(game));
        }
    }

    #[test]
    fn header_mistakes_point_at_the_inline() {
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
    fn check_takes_unread_includes_on_trust() {
        let source = "#include scripts\\mp\\utility;\nmain()\n{\n    foo();\n}\n";
        assert!(check(source, "t.gsc", Game::Iw8).is_empty());

        let found = check_with(source, "t.gsc", Game::Iw8, &|_| None);
        assert_eq!(found[0].line, 1);
        assert!(found[0].said.contains("couldn't open scripts/mp/utility.gsc"));
    }
}
