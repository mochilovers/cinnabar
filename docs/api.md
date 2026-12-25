# Api and command line

> cinnabar as a rust library and as a command line

## Contents

- [Library](#library)
- [Command line](#command-line)

## Library

```rust
pub enum Game { Iw5, Iw6, Iw7, Iw8, Iw9, S1, S2, S4, H1, H2, Jup, Bo6, Bo6V1, Bo7 }   // Game::ALL, Game::from_name, Game::name

pub struct Mistake { pub line: usize, pub col: usize, pub said: String }   // 1-based
pub struct Compiled { pub bytecode: Vec<u8>, pub stack: Vec<u8>, pub devmap: Vec<u8> }
pub enum Build { Dev, Prod }

pub fn check(source: &str, name: &str, game: Game) -> Vec<Mistake>;
pub fn check_with(source: &str, name: &str, game: Game, includes: &dyn Fn(&str) -> Option<String>) -> Vec<Mistake>;
pub fn compile(source: &str, name: &str, game: Game, includes: &dyn Fn(&str) -> Option<String>) -> Result<Compiled, Vec<Mistake>>;
pub fn compile_build(source: &str, name: &str, game: Game, build: Build, includes: &dyn Fn(&str) -> Option<String>) -> Result<Compiled, Vec<Mistake>>;
pub fn compile_defined(source: &str, name: &str, game: Game, build: Build, defines: &[Define], includes: &dyn Fn(&str) -> Option<String>) -> Result<Compiled, Vec<Mistake>>;
pub fn check_defined(source: &str, name: &str, game: Game, defines: &[Define], includes: &dyn Fn(&str) -> Option<String>) -> Vec<Mistake>;
pub fn define_of(arg: &str) -> Option<Define>;                        // acts' `-D` text, `NAME` or `NAME=text`
pub fn disassemble(compiled: &Compiled, game: Game) -> String;
pub fn files(compiled: &Compiled, game: Game, build: Build) -> Vec<(&'static str, Vec<u8>)>;
pub fn decompile(compiled: &Compiled, game: Game) -> Result<String, String>;
pub fn text_of(bytes: &[u8]) -> String;                                // a script's bytes as text that compiles back to them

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
  `iw7`/`infinitewarfare`, `iw8`/`mw19`, `iw9`/`mw22`, `s1`/`aw`, `s2`/`wwii`/`ww2`, `s4`/`vanguard`, `h1`/`mwr`,
  `h2`/`mw2cr`, `jup`/`mwiii`/`mw23`, `bo6`/`t10`/`cer`/`blackops6`, `bo6_v1`, `bo7`/`t11`/`sat`/`blackops7`. `Game::name` is gsc-tool's.
- `check` lexes, preprocesses, parses and compiles, and keeps no bytes. It reads no other
  file: an `#include` it can't read is taken on trust (a call nothing else claims goes
  there) and an `#inline` header reads as empty. It is meant for every keystroke: a
  23,000 line script checks in about 50 ms in a release build, and it never panics.
- `check_with` and `compile` read `#include path;` as `path.gsc` and `#inline path;` as
  `path.gsh` through `includes`. None is a mistake at the line that asked.
- `compile` keeps developer blocks; `compile_build` chooses.
- `compile_defined` and `check_defined` take defines from outside, as acts' `-D` gives them (`Define` is a name and
  its text). Only mwiii and black ops 6 and 7 read them; gsc-tool has no such flag, so the iw games pass them by. A game's
  own defines (`_T10`, `_BLACK_OPS_6`) win over one given of the same name.
- Like gsc-tool, a compile stops at its first mistake, so there is one or none. A mistake
  inside a header is placed at the `#inline` that read it and names the header's line in
  its words.
- `disassemble` gives gsc-tool's assembly listing of compiled bytes, and for mwiii each
  function of the `.gscc` decoded, its tables resolved.
- `decompile` gives compiled bytes back as gsc, or why it can't, and never panics: what it can't read comes back
  as words. Its first line is `HEADER`, `// decompiled by cinnabar https://github.com/mochilovers/cinnabar`. For mwiii it takes the `.gscc` in `Compiled::bytecode`; a file no order fits still decompiles, its
  functions in the best order found.
- `objects::listing` and `decompile` take a whole black ops object; a vm acts has no map for, or bytes cut short,
  fail in words.
- `files` gives the files a compile is written as, each an extension with its dot and its
  bytes: `.gscbin` (the stack zlib wrapped) and `.gscmap` (the devmap) for the iw games,
  `.gscc` for mwiii. The command line writes these, so any program that writes a compile
  writes the same files. An older game's prod build has an empty devmap, as gsc-tool main writes it.
- `text_of` reads a script file as gsc-tool does, byte for byte: utf-8 is kept, and each byte that is not, a latin-1
  string's, is held as a char of U+F780 to U+F7FF, which a compile writes back as that byte. The command line reads
  every script and include with it.
- `name` is the script's name, as `__FILE__` reads it; for mwiii,
  acts' `--name`, hashed into the header.
- For mwiii, `Compiled::bytecode` is the whole `.gscc`, and the stack and devmap are
  empty. `check` reads no file there: `#insert` is the one directive that reads one, and
  a check takes one it can't read as empty; a 43,000 line script checks in about 110 ms
  in a release build. `Build::Prod` is acts' `--dev-block-as-comment`.

Each call runs on a thread of its own with a 64 mb stack reserved, so a script nested as
deep as the parser allows can't run the caller's thread out of stack; the `includes`
reader still runs on the caller's thread.

## Command line

```text
cinnabar compile <file.gsc> -g <game> [-o out] [--name asset/name.gsc] [--root dir] [--prod] [--raw] [--asm] [-DNAME[=text]]
cinnabar check <file.gsc> -g <game> [--name asset/name.gsc] [--root dir] [-DNAME[=text]]
cinnabar decompile <file> [-g <game>] [-o out] [--asm]
cinnabar decompile <folder> -o <folder> [-g <game>] [--asm]
cinnabar zone <file.ff> [-g <game>] [-o folder]
cinnabar gscc <file.gsc> -g <game> [-p <platform>] [-o out] [--name asset/name.gsc] [-DNAME[=text]]
```

| flag | does |
| --- | --- |
| `-g` | the game: `iw5`, `iw6`, `iw7`, `iw8`, `iw9`, `s1`, `s2`, `s4`, `h1`, `h2`, `mwiii`, `bo6`, `bo6_v1`, `bo7`, or any name `Game::from_name` takes |
| `-o` | where to write (the input's name by default; a decompile prints where none is given) |
| `--name` | the script's name inside the game, `__FILE__`; for mwiii, hashed into the header, and nothing (a zero hash) when not given, as in acts |
| `--root` | where includes, headers and inserts are read from, then beside the script |
| `--prod` | drop developer blocks |
| `--raw` | write `.cgsc` and `.cgsc.stack` as zonetool takes them, not `.gscbin` (iw games) |
| `--asm` | print the listing instead of writing; for a decompile, the listing in place of the source |
| `-D` | a define, as acts' `-DNAME` or `-DNAME=text`, one a flag (mwiii and black ops 6 and 7) |
| `-p` | acts' platform: `bo6` or `bo6_v1` picks black ops 6's map, `bo7` is black ops 7's one map, `pc` changes nothing; any other is refused |

A compile writes gsc-tool's `.gscbin` and the devmap as `.gscmap`, or for mwiii and black ops 6 and 7 acts' `.gscc`,
named as acts names it: `.gscc` added to `-o` whatever it ends in, its folders made.

```text
cinnabar compile x.gsc -g mwiii -o out/x --name custom_scripts/x.gsc    # writes out/x.gscc
```

Mistakes print as `file:line:col: words`. The exit code is 0 when all went well, 1 on a mistake in the script, 2 on a
bad command line or a file it can not read or write.

### Decompile

| given | does |
| --- | --- |
| a `.gscbin` | prints its source; the file does not say its game, so `-g` is needed |
| a `.gscc` or a black ops object | prints its source |
| a folder | reads every file under it on all threads, writes each script's source into `-o` at its own path, `.gsc` for its extension (`.gscasm` with `--asm`); files that are not compiled scripts are left |

A folder run says each script that does not decompile and how many did, and fails if any did not. A `.gscbin` a dumper
wrote wrong is read put right: one written in text mode, or one whose name has no nul after it.

### Zone

Unpacks a fastfile where nothing locks it and writes each script its records name under `-o` (the fastfile's name
without its end by default), its source beside it as `.gsc` where it decompiles. An encrypted fastfile is said to be so,
and the command fails.

```text
cinnabar zone mp_alien_town.ff                 # writes mp_alien_town/maps/mp/alien/_hive.gscbin and .gsc
cinnabar decompile _hive.gscbin -g ghosts      # prints the source
cinnabar decompile Scripts -o dump             # writes dump/<path>.gsc for each script under Scripts
```

### In place of acts

`gscc` is `compile` under acts' own command line, so a loader that runs `acts gscc` runs cinnabar with only the
program's name changed:

```text
cinnabar gscc custom_scripts/x.gsc -o compiled/x -g mwiii --name custom_scripts/x.gsc
cinnabar gscc custom_scripts/x.gsc -o compiled/t10/x -g bo6 -p bo6 -DBO6 --name custom_scripts/x.gsc
cinnabar gscc custom_scripts/x.gsc -o compiled/sat/x -g bo7 -p bo7 -DBO7 --name custom_scripts/x.gsc
```

The release build is one file with nothing beside it: the c runtime is linked in, so it imports only windows' own dlls.

### Speed

| run | cinnabar | acts |
| --- | --- | --- |
| black ops 6's 1588 scripts decompiled | 2.2 s | 8.8 s (`gscd -g`) |
| cicada's 22 scripts decompiled | 0.09 s | 0.32 s |

Measured 2026-12-14 with 0.4.1 on four cores.
