# Api and command line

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
- `check` lexes, preprocesses, parses and compiles without producing output. It reads no other
  file. An `#include` it can't read is trusted (a call that nothing else matches is assumed to be there)
  and an `#inline` header is treated as empty. It is fast enough to run on every keystroke (a
  23,000 line script takes about 50 ms in a release build) and it never panics.
- `check_with` and `compile` read `#include path;` as `path.gsc` and `#inline path;` as
  `path.gsh` through `includes`. A missing file is reported at the line that asked for it.
- `compile` keeps developer blocks; `compile_build` chooses.
- `compile_defined` and `check_defined` take extra defines, like acts' `-D` (`Define` is a name and
  its text). Only mwiii and black ops 6 and 7 use them. gsc-tool has no such flag, so the iw games ignore them.
  A game's own defines (`_T10`, `_BLACK_OPS_6`) override yours if the names match.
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
- `name` is the script's name, as `__FILE__` sees it. For mwiii it is
  acts' `--name`, hashed into the header.
- For mwiii, `Compiled::bytecode` is the whole `.gscc`, and the stack and devmap are
  empty. `check` reads no files. `#insert` is the only directive that would read one, and
  a check treats a missing one as empty. A 43,000 line script takes about 110 ms
  in a release build. `Build::Prod` is acts' `--dev-block-as-comment`.

Each call runs on its own thread with a 64 mb stack, so deeply nested scripts can't overflow the caller's
stack. The `includes` callback still runs on the caller's thread.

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
| `-o` | where to write. Defaults to the input's name, and a decompile prints to the console |
| `--name` | the script's name inside the game (`__FILE__`). For mwiii it is hashed into the header, and left as a zero hash if not given, as in acts |
| `--root` | the folder to read includes, headers and inserts from. The script's folder is tried next |
| `--prod` | drop developer blocks |
| `--raw` | write `.cgsc` and `.cgsc.stack` as zonetool takes them, not `.gscbin` (iw games) |
| `--asm` | print the listing instead of writing files. With `decompile`, shows the listing instead of source |
| `-D` | a define, as acts' `-DNAME` or `-DNAME=text`, one a flag (mwiii and black ops 6 and 7) |
| `-p` | acts' platform. `bo6` or `bo6_v1` picks the black ops 6 opcode map, `bo7` is the only black ops 7 map, `pc` does nothing and anything else is refused |

A compile writes `.gscbin` and `.gscmap` files like gsc-tool. For mwiii and black ops 6 and 7 it writes a `.gscc`
like acts, adding `.gscc` to whatever `-o` says and creating any folders.

```text
cinnabar compile x.gsc -g mwiii -o out/x --name custom_scripts/x.gsc    # writes out/x.gscc
```

Mistakes print as `file:line:col: message`. The exit code is 0 on success, 1 for a mistake in the script, and 2 for a
bad command line or a file that can't be read or written.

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
