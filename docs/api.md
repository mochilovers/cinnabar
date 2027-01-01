# Api and command line

For C and C++, see [c.md](c.md).

## Contents

- [Library](#library)
- [A context](#a-context)
- [Builtins of your own](#builtins-of-your-own)
- [Names](#names)
- [Includes and options](#includes-and-options)
- [Assembly](#assembly)
- [Threads and the stack](#threads-and-the-stack)
- [Command line](#command-line)

## Library

```rust
pub enum Game { Iw5, Iw6, Iw7, Iw8, Iw8_120, Iw9, S1, S2, S4, H1, H2, Jup, JupSp, Bo6, Bo6V1, Bo7, Mw4, Mw4_1b, Mw4_1a, T9 }   // Game::ALL, Game::from_name, Game::name

pub struct Mistake { pub line: usize, pub col: usize, pub said: String }   // 1-based
pub struct Compiled { pub bytecode: Vec<u8>, pub stack: Vec<u8>, pub devmap: Vec<u8> }
pub enum Build { Dev, Prod }

pub fn check(source: &str, name: &str, game: Game) -> Vec<Mistake>;
pub fn check_with(source: &str, name: &str, game: Game, includes: &dyn Fn(&str) -> Option<String>) -> Vec<Mistake>;
pub fn compile(source: &str, name: &str, game: Game, includes: &dyn Fn(&str) -> Option<String>) -> Result<Compiled, Vec<Mistake>>;
pub fn compile_build(source: &str, name: &str, game: Game, build: Build, includes: &dyn Fn(&str) -> Option<String>) -> Result<Compiled, Vec<Mistake>>;
pub fn compile_defined(source: &str, name: &str, game: Game, build: Build, defines: &[Define], includes: &dyn Fn(&str) -> Option<String>) -> Result<Compiled, Vec<Mistake>>;
pub fn check_defined(source: &str, name: &str, game: Game, defines: &[Define], includes: &dyn Fn(&str) -> Option<String>) -> Vec<Mistake>;
pub fn define_of(arg: &str) -> Option<Define>;                        // `NAME=text`, or `NAME` and no text
pub fn Game::define_of(self, arg: &str) -> Option<Define>;           // a `-D` flag as the game's own tool reads it
pub fn disassemble(compiled: &Compiled, game: Game) -> String;
pub fn files(compiled: &Compiled, game: Game, build: Build) -> Vec<(&'static str, Vec<u8>)>;
pub fn decompile(compiled: &Compiled, game: Game) -> Result<String, String>;
pub fn text_of(bytes: &[u8]) -> String;                                // a script's bytes as text that compiles back to them
pub fn bytes_of(text: &str) -> Vec<u8>;                                // and back
pub fn internal(said: &str) -> bool;                                 // a failure in words is cinnabar's own, and not the script's

pub fn objects::listing(bytes: &[u8]) -> Result<String, String>;                         // a black ops object
pub fn objects::listing_with(bytes: &[u8], debug: Option<&[u8]>) -> Result<String, String>;
pub fn objects::decompile(bytes: &[u8]) -> Result<String, String>;
pub fn objects::decompile_with(bytes: &[u8], debug: Option<&[u8]>) -> Result<String, String>;
pub fn objects::lines(bytes: &[u8], debug: &[u8]) -> Result<Vec<objects::gdb::Lines>, String>;

pub const HEADER: &str;                                            // every decompile's first line

pub fn luac::listing(bytes: &[u8]) -> Result<String, String>;     // a compiled lua chunk as its listing
pub fn luac::size(bytes: &[u8]) -> Result<usize, String>;         // how long the chunk at the start of bytes is
pub fn zone::head(bytes: &[u8]) -> Option<zone::Head>;            // sixteen bytes tell what it is, 64 kb the rest
pub fn zone::unpack(bytes: &[u8]) -> Result<Vec<u8>, String>;     // the zone, where nothing locks it
pub fn zone::scripts(zone: &[u8], head: &zone::Head) -> Vec<(String, Vec<u8>)>;
```

- `Game::from_name` takes gsc-tool's name or a common one, in any case: `iw5`/`mw3`, `iw6`/`ghosts`,
  `iw7`/`infinitewarfare`, `iw8`/`mw19`, `iw8_120`/`mw19_120`, `iw9`/`mw22`, `s1`/`aw`, `s2`/`wwii`/`ww2`,
  `s4`/`vanguard`, `h1`/`mwr`, `h2`/`mw2cr`, `jup`/`mwiii`/`mw23`, `jup_sp`/`mwiii_sp`/`mw23a`, `bo6`/`t10`/`cer`/
  `blackops6`, `bo6_v1`, `bo7`/`t11`/`sat`/`blackops7`, `mw4`/`iw10`/`modernwarfare7`, `mw4_1b`/`iw10_1b`/`modernwarfare7_1b`,
  `mw4_1a`/`iw10_1a`/`modernwarfare7_1a`, `t9`/`cw`/`bocw`/`coldwar`/`blackopscoldwar`. `Game::name` is gsc-tool's, and `jup_sp` mwiii's campaign.
- `check` lexes, preprocesses, parses and compiles without producing output. It reads no other
  file. An `#include` it can't read is trusted (a call that nothing else matches is assumed to be there)
  and an `#inline` header is treated as empty. It is fast enough to run on every keystroke (a
  23,000 line script takes about 50 ms in a release build) and it never panics.
- `check_with` and `compile` read `#include path;` as `path.gsc` and `#inline path;` as
  `path.gsh` through `includes`. A missing file is reported at the line that asked for it.
- `compile` keeps developer blocks; `compile_build` chooses.
- `compile_defined` and `check_defined` take extra defines, like gsc-tool's and acts' `-D` (`Define` is a name and its
  text, and an empty text expands to nothing). `Game::define_of` reads a flag the way they do. A bare `NAME` is `1` for
  an iw game and empty for the others, and `NAME=` is empty for all. For an iw game each one is a `#define` read before
  the script and before every file it includes. A name can have parameters (`-D"F(x)=x + x"`), and defining it again in
  the script is a mistake, as in gsc-tool. For mwiii and black ops 6 and 7 a game's own defines (`_T10`,
  `_BLACK_OPS_6`) override yours if the names match, as in acts.
- An iw game's name in capitals (`IW5`, `S1`) is defined for it and expands to nothing, as in gsc-tool, so a script
  can't use that word for anything else.
- Like gsc-tool, a compile stops at the first mistake, so you get one or none. A mistake
  inside a header is reported at the `#inline` line, and the message gives the line in the header.
- `disassemble` returns gsc-tool's assembly listing of compiled bytes. For mwiii it lists each
  function of the `.gscc` with its tables resolved.
- `decompile` turns compiled bytes back into gsc, or returns an error message. It never panics. The first line of its
  output is `HEADER`, `// decompiled by cinnabar https://github.com/mochilovers/cinnabar`. For mwiii, pass the `.gscc`
  in `Compiled::bytecode`. If no function order reproduces the file, it still decompiles, using the closest order found.
- `objects::listing` and `decompile` take a whole black ops object. An unsupported vm or a truncated file returns
  an error.
- `files` returns the files a compile should be written as, each with an extension and bytes. The iw games get
  `.gscbin` (with a zlib compressed stack) and `.gscmap` (the devmap). mwiii gets `.gscc`. The command line writes
  these, so your program can write the same files. An older game's prod build has an empty devmap, as in gsc-tool main.
- `text_of` reads a script file byte for byte, as gsc-tool does. UTF-8 is kept, and any other byte (such as a latin-1
  string) is stored as a char from U+F780 to U+F7FF, which compiles back to the same byte. The command line reads
  every script and include this way.
- `name` is the script's name, as `__FILE__` sees it. For mwiii, black ops 6 and 7 it is acts' `--name`, hashed into the
  header. For mwiii and its campaign it is also [the file a script is](mwiii.md#the-file-a-script-is), which calls by path
  (`scripts\mp\mymod::f()`) look for, so give the path the script has in the game or write a `#file`.
- For mwiii, `Compiled::bytecode` is the whole `.gscc`, and the stack and devmap are
  empty. `check` reads no files. `#insert` is the only directive that would read one, and
  a check treats a missing one as empty. A 43,000 line script takes about 110 ms
  in a release build. `Build::Prod` is acts' `--dev-block-as-comment`.

## A context

The functions above know a game as it ships. A `Context` is a game and what its caller knows beside it: builtins of a
mod, names of hashes. Each of them is a method of it too, and one that knows nothing more gives the same bytes.

```rust
impl Context {
    pub fn new(game: Game) -> Context;
    pub fn game(&self) -> Game;

    pub fn add(&mut self, kind: Kind, name: &str, id: Option<u64>) -> Result<u64, Refused>;
    pub fn remove(&mut self, kind: Kind, name: &str) -> Option<u64>;
    pub fn learn<S: AsRef<str>>(&mut self, names: impl IntoIterator<Item = S>) -> usize;
    pub fn known(&self) -> &Arc<Known>;
    pub fn share(&mut self, known: Arc<Known>);

    pub fn id(&self, kind: Kind, name: &str) -> Option<u64>;
    pub fn name(&self, kind: Kind, id: u64) -> Option<&str>;
    pub fn shown(&self, kind: Kind, id: u64) -> Option<String>;
    pub fn names(&self, kind: Kind) -> Vec<(String, u64)>;

    pub fn compile(&self, source: &str, name: &str, options: &Options, includes: &dyn Fn(&str) -> Include) -> Result<Compiled, Vec<Mistake>>;
    pub fn check(&self, source: &str, name: &str, options: &Options, includes: &dyn Fn(&str) -> Include) -> Vec<Mistake>;
    pub fn functions(&self, source: &str, name: &str, options: &Options, includes: &dyn Fn(&str) -> Include) -> Result<Vec<String>, Vec<Mistake>>;
    pub fn disassemble(&self, compiled: &Compiled) -> String;
    pub fn assembly(&self, compiled: &Compiled) -> Result<Assembly, String>;
    pub fn decompile(&self, compiled: &Compiled) -> Result<String, String>;
    pub fn files(&self, compiled: &Compiled) -> Vec<(&'static str, Vec<u8>)>;
}

pub enum Kind { Function, Method, Token, Path, Opcode, Hash, Dvar, Asset, Tag, Script, Omnvar, Text }   // Kind::ALL, Kind::from_name, Kind::name

pub fn Known::read(bytes: &[u8]) -> Result<Known, String>;
pub fn carve::listing_known(bytes: &[u8], known: &Known) -> Result<String, String>;
pub fn objects::listing_known(bytes: &[u8], debug: Option<&[u8]>, known: &Known) -> Result<String, String>;
pub fn objects::decompile_known(bytes: &[u8], debug: Option<&[u8]>, known: &Known) -> Result<String, String>;
```

```rust
use cinnabar::{Context, Game, Include, Kind, Options};

let mut gsc = Context::new(Game::H1);
gsc.add(Kind::Function, "mymod_print", Some(0x7F00))?;
let made = gsc.compile("main() { mymod_print( 1 ); }", "x.gsc", &Options::default(), &|_| Include::Missing)?;
assert!(gsc.decompile(&made)?.contains("mymod_print( 1 );"));
```

A context is cheap to make: the game's tables are the program's own and are shared.

## Builtins of your own

`add` gives a context a name its game lacks and says the id it has from then on. Compile, check, the listing, the
assembly and the decompile know it, and so does the workspace, through `sense::Index::of` ([sense](sense.md)).

| case | iw5 to iw8, s1, s2, s4, h1, h2 | iw9, mwiii, black ops 6 and 7 |
| --- | --- | --- |
| kinds taken | function, method, token, path, which is a token with a folder in it | iw9: function, method, token, path; the others: every kind but opcode, and omnvar for black ops 7 and modern warfare 4 alone |
| id | given, or the first after the last the table and the context hold | the name's hash; any other is `Refused::Hashed` |
| last id | `0xFFFF`; a token's `0xFFFE`, or `0xFFFFFFFE` where the game writes four bytes; past it, or a token's 0, `Refused::Range` | |
| no id left after the last | `Refused::Full` | |
| capitals | read as small letters, as in a script | iw9 the same; the others show the name as it was given, and its hash has no capitals |
| the name is there | `Refused::Taken`, with its id, whether the game or the caller gave it | the same, for that kind; a learned name is not in the way, nor is one of the table for mwiii and black ops |
| the id has a name | both compile to it; the table's is shown, or the first added | |
| the id has a stand-in, `_func_123` | the name takes its place | |
| a script defines a function of that name | a mistake, as with any builtin | iw9 the same; the others have no builtins to clash with |
| a name no script can write, a keyword, a stand-in | `Refused::Unfit` | the same, and a function or a method named like an instruction, `waittill` |

`remove` takes a name out, the table's own too: a script may then define that function itself, and its id reads back as
another name it has or as a stand-in. Adding it again with its id puts it back. It takes the name out as the kind it is
told and leaves the others: a function `x` and a method `x` are two.

A script compiled before the context knew `mymod_print`, with a function of that name in it, decompiles to source this
context refuses: there the name is the builtin's. Another context, or one that `remove`d it, takes it. iw9 writes the
function's `_id_` stand-in.

An iw9 path ends in `.gsc`, or in `.csc` where it is given so: they are two hashes, and a client script's calls hold the
second.

## Names

`id` and `name` go both ways between a name and its number, `shown` is what a decompile writes for a number, and
`names` lists each kind whole, sorted by number.

| kind | is | iw5 to s4 | iw9 | mwiii, black ops 6 and 7 |
| --- | --- | --- | --- | --- |
| `Function`, `Method` | a builtin | its table | its table | its table |
| `Token` | a field, a variable, a function's or a string's canonical name | its table | none | none |
| `Path` | a script, `maps/mp/_utility` | the tokens that are one | none | none |
| `Opcode` | an instruction, `OP_End`, by its byte | its table | its table | its table |
| `Hash`, `Dvar`, `Asset`, `Tag`, `Script` | `#"x"`, `@"x"`, `%"x"`, `t"x"`, `s"x"` | none | none | none |
| `Omnvar` | black ops 7's and modern warfare 4's `o"x"` | none | none | none |
| `Text` | [the text of a `case`](mwiii.md#switches), capitals and all | none | none | none |

- "Its table" is a list cinnabar comes with, "none" a kind that has only the names a context was given.
- An unknown name or number is `None`. `shown` still gives the stand-in for a number of the right size
  (`_func_7F00`, `var_1d25...`), which a compile reads back as that number.
- For a kind that is hashed `id` always answers, with the hash the game would use, whether the name is known or not.
  iw9's functions and methods are the exception: one it does not know is no builtin, and `None`.
- `name` never gives a stand-in: a number gsc-tool's table lists only as `_func_123` has no name, and a learned `var_12`
  or `a b` names no function.
- How many real names the tables hold differs: wwii's has 52 functions of 1000, iw8's 1053 of 1065.

iw9's, mwiii's and black ops' scripts hold hashes alone, and cinnabar has no list of the names behind them. A decompile
and a listing write a [stand-in](decompiler.md#names-of-the-hashed-games) for each. iw9's builtins are the exception,
which its table names. The tables of mwiii's and black ops 6 and 7's builtins are for `name`, `names`, the workspace and
`&f`: a decompile still writes such a builtin as `function_<hash>`.

`learn` takes names, from a file of your own for example, and says how many it kept: all but the empty ones and those
with a quote or a control character in them, a name it had already counted again. A decompile and a listing show them
from then on. An added name is shown before a learned one. A learned name is never a claim about a kind: it is shown
wherever its hash turns up and can be written, and so is an added one. It changes nothing in what a script compiles to,
but for an mwiii script whose own name is a hash: a learned path with that hash is [the file it
is](mwiii.md#the-file-a-script-is). A script's path has two hashes, so give it both ways: `scripts\mp\mymod.gsc` for a
`#using`, and `scripts\mp\mymod` for a `#file` and a call by path.

A learned stand-in, `script_<hash>.gsc` or `var_<hash>`, is counted but names nothing: it is no path for a script, and
the real name behind that hash is found whichever of the two was learned first. As a `Text` only `hash_<hash>` is one,
`var_12` is a text like any other.

`Known::read` makes one from the bytes of a list: acts' `.cdb`, or text with a name a line. Of a `.cdb` only the names
are used, each hashed as the game hashes its kind. The hash the file gives with it is not read, so a wrong pair in a list
names nothing.

A `Known` is that list, once in memory: `known` gives it out and `share` puts it into another context in place of the
one there, with nothing copied, or into `objects::decompile_known` for black ops 3, 4 and cold war. What was added stays
with its context.

## Includes and options

```rust
pub struct Options {
    pub build: Build,             // Dev
    pub devmap: Option<bool>,     // None: as the game's compiler does, a dev build's alone for iw5 to h2
    pub defines: Vec<Define>,
    pub lenient: bool,            // as `check`: a file that isn't there is taken on trust
    pub client: bool,             // a .csc, whose includes end in .csc
}

pub enum Include { Source(String), Compiled(Compiled), Functions(Vec<String>), Refused(String), Missing }
```

An `#include` needs only the names of a script's functions, so it may be answered with its source, with it compiled, as
a game's own scripts are found, or with the names (`functions` gives them). `#inline` and `#insert` need a source.
`Refused` is a mistake at the line that asked, in its words.

## Assembly

```rust
pub struct Assembly { pub routines: Vec<Routine> }          // Assembly::at(offset): the routine and the instruction that hold a byte
pub struct Routine { pub name: String, pub offset: u32, pub size: u32, pub instructions: Vec<Instruction> }
pub struct Instruction { pub offset: u32, pub size: u32, pub opcode: u8, pub name: &'static str, pub line: u32, pub col: u32, pub operands: Vec<String> }
```

Offsets count from the start of the bytecode. The line and the column come from the devmap and are 0 in a script
compiled without one: mwiii and black ops 6 and 7 have one only where `Options::devmap` is `Some(true)`. For an iw game
they are gsc-tool's places, so what opens a function before its first statement has the place before it, and the first
function's has none. Its devmap holds them in two bytes each, so line 65,536 reads as 0. A mistake's line is whole.

## Threads and the stack

A `Context` is read by any number of threads at once.

A script may nest deeper than a thread's usual 1 mb stack holds, so a compile, a check and a decompile run on 64 mb, 32
in a 32-bit program. The include reader runs on the caller's own thread and stack, and a panic in it comes out of the
call.

- On windows that is the caller's stack where it has as much, else a fiber's, on the caller's thread, which costs about
  0.01 ms. It is not a thread's, because windows tells every dll of the process when a thread starts and when it ends:
  inside mwiii that takes 16 ms, for an empty thread too, where a compile takes under 0.1 to 9 ms (2026-12-26).
  `std::thread::current()` comes before the fiber, because rust's library drops what a thread keeps (`thread_local!`)
  only if it first heard of the thread while that was no fiber.
- Elsewhere it is always a thread's.

## Command line

```text
cinnabar compile <file.gsc> -g <game> [-o out] [--name asset/name.gsc] [--root dir] [--prod] [--raw] [--asm] [-DNAME[=text]]
cinnabar compile <folder> -g <game> -o <folder> [--root dir] [--prod] [--raw] [-DNAME[=text]]
cinnabar check <file.gsc> -g <game> [--name asset/name.gsc] [--root dir] [-DNAME[=text]]
cinnabar decompile <file> [-g <game>] [-o out] [--asm] [--names <list>]
cinnabar decompile <folder> -o <folder> [-g <game>] [--asm] [--names <list>]
cinnabar zone <file.ff> [-g <game>] [-o folder] [--names <list>]
cinnabar gscc <file.gsc> -g <game> [-p <platform>] [-o out] [--name asset/name.gsc] [-DNAME[=text]]
```

A folder's `.gsc` and `.csc` are each compiled to a file of their own, at the same place under `-o`, on all cores. A
script's name is its path from `--root`, or from the folder where `--root` doesn't hold it. `gscc` takes a folder too.

| flag | does |
| --- | --- |
| `-g` | the game: `iw5`, `iw6`, `iw7`, `iw8`, `iw8_120`, `iw9`, `s1`, `s2`, `s4`, `h1`, `h2`, `mwiii`, `mwiii_sp`, `bo6`, `bo6_v1`, `bo7`, `mw4`, `mw4_1b`, `mw4_1a`, `t9`, or any name `Game::from_name` takes |
| `-o` | where to write. Defaults to the input's name, and a decompile prints to the console |
| `--name` | the script's name inside the game (`__FILE__`). For mwiii, cold war and black ops 6 and 7 it is hashed into the header. Without it mwiii and its campaign take the file's path from `--root`, or no name where the file is outside of it, and the others and `gscc` a zero hash, as acts does |
| `-g` with a `.csc`, by its name or `--name` | a client script. Its includes and its calls into other scripts end in `.csc` |
| `--root` | the folder to read includes, headers and inserts from. The script's folder is tried next |
| `--prod` | drop developer blocks |
| `--raw` | write `.cgsc` and `.cgsc.stack` as zonetool takes them, not `.gscbin` (iw games) |
| `--asm` | print the listing instead of writing files. With `decompile`, shows the listing instead of source |
| `--names` | names to show for hashes, for `decompile` and `zone`: a `.cdb`, as [hashes101](https://github.com/hey101/hashes101) is for black ops 7, or a text file with a name a line. One a flag, and the first list with a name for a hash is the one shown |
| `-D` | a define, as gsc-tool's and acts' `-DNAME` or `-DNAME=text`, one a flag |
| `-p` | acts' platform. `bo6` or `bo6_v1` picks the black ops 6 opcode map, `bo7` or `mw4` picks the map of vm 1a, black ops 7's or [modern warfare 4's](mwiii.md#modern-warfare-4), `pc` does nothing and anything else is refused |

A compile writes `.gscbin` and `.gscmap` files like gsc-tool. For mwiii and black ops 6 and 7 it writes a `.gscc`
like acts, adding `.gscc` to whatever `-o` says and creating any folders.

```text
cinnabar compile x.gsc -g mwiii -o out/x --name custom_scripts/x.gsc    # writes out/x.gscc
```

Mistakes print as `file:line:col: message`. The exit code is 0 on success, 1 for a mistake in the script, and 2 for a
bad command line or a file that can't be read or written.

`cinnabar --help` lists the commands, `cinnabar <command> --help` a command's flags, and `--version` says the version. A
value may stand in its flag's own word, `-gbo6` or `--game=bo6`. Of a flag given twice the last counts, but for `-D`,
which adds up. A flag that means nothing to a command is taken and left alone.

### Decompile

| input | result |
| --- | --- |
| a `.gscbin` | prints the source. The file doesn't record its game, so `-g` is required |
| a `.gscc` or black ops object | prints the source |
| a folder | decompiles every script under it on all threads into the same paths under `-o`, as `.gsc` (`.gscasm` with `--asm`). Other files are skipped |

A folder run reports each script that fails and how many succeeded, and exits with an error if any failed. It also
repairs a `.gscbin` that a dumper wrote in text mode or without the nul after its name.

### Zone

Unpacks an unencrypted fastfile and writes each script it names into `-o` (by default the fastfile's name without
the extension), with the decompiled `.gsc` next to it where possible. For an encrypted fastfile it says so and fails.

```text
cinnabar zone mp_alien_town.ff                 # writes mp_alien_town/maps/mp/alien/_hive.gscbin and .gsc
cinnabar decompile _hive.gscbin -g ghosts      # prints the source
cinnabar decompile Scripts -o dump             # writes dump/<path>.gsc for each script under Scripts
```

### In place of acts

`gscc` is `compile` with acts' command line, so a loader that runs `acts gscc` only needs the program name
changed:

```text
cinnabar gscc custom_scripts/x.gsc -o compiled/x -g mwiii --name custom_scripts/x.gsc
cinnabar gscc custom_scripts/x.gsc -o compiled/t10/x -g bo6 -p bo6 -DBO6 --name custom_scripts/x.gsc
cinnabar gscc custom_scripts/x.gsc -o compiled/sat/x -g bo7 -p bo7 -DBO7 --name custom_scripts/x.gsc
```

The release build is a single file. The c runtime is linked in, so it only needs windows' own dlls.

### Speed

| run | cinnabar | acts |
| --- | --- | --- |
| black ops 6's 1588 scripts decompiled | 2.2 s | 8.8 s (`gscd -g`) |
| cicada's 22 scripts decompiled | 0.09 s | 0.32 s |

Measured 2026-12-14 with 0.4.1 on four cores.
