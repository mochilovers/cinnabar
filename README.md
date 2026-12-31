# cinnabar

<img src="images/icon.png" width="96" align="right" alt="cinnabar's icon (pixel girl holding a crystal ball)">

A high-performance Call of Duty `.gsc` compiler and decompiler written in Rust.

<img src="images/docs/usage.png" width="436" alt="cinnabar in a terminal: a script compiled for mwiii, a mistake found at its line, a folder decompiled">

## What it does

- Compiles and decompiles GSC. Every game up to IW9 is based on [gsc-tool](https://github.com/xensik/gsc-tool). T9 (Cold War), JUP, T10 (BO6), SAT (BO7) and IW10 (MW4) are based on [ates](https://github.com/ate47/atian-cod-tools). The compiled GSC is byte-identical to theirs, so it works in the games as expected.
- Checks scripts for mistakes and gives the line and column of each one. It writes no files and is fast enough to run on every keystroke.
- Takes scripts out of `.ff` fastfiles (no game files included).
- Lists compiled lua (havok script and luajit), from the library.
- Finds definitions, uses and problems across a whole workspace and renames functions, for editors, from the library.
- Goes into a mod as a Rust, C or C++ library, for cmake and premake. It takes the mod's own functions and methods and gives any name's id and any id's name.

## Install

With [rust](https://rustup.rs) 1.101 or later (`rustup update`):

```powershell
git clone https://github.com/mochilovers/cinnabar
cd cinnabar
cargo build --release
```

The exe is `target/release/cinnabar.exe` and runs on its own.

## Quick start

```powershell
cinnabar compile x.gsc -g mwiii -o out/x
cinnabar check x.gsc -g iw8
cinnabar decompile x.gscbin -g ghosts -o x.gsc
cinnabar decompile Scripts -o dump
cinnabar zone mp_alien_town.ff -o out
```

Black ops 7's scripts hold hashes in place of names. To see the names, download `hashes101-bo7.cdb` from [hashes101](https://github.com/hey101/hashes101) and give it to the decompile:

```powershell
cinnabar decompile compiled -o dump --names hashes101-bo7.cdb
```

A loader that runs `acts gscc` can run `cinnabar gscc` with the same arguments. Every flag is listed in [docs/api.md](docs/api.md).

## Games

| game | `-g` | compiles | decompiles |
| --- | --- | --- | --- |
| modern warfare 3 (2011) | `iw5` | ✅ | ✅ |
| ghosts | `iw6` | ✅ | ✅ |
| advanced warfare | `s1` | ✅ | ✅ |
| infinite warfare | `iw7` | ✅ | ✅ |
| modern warfare remastered | `h1` | ✅ | ✅ |
| wwii | `s2` | ✅ | ✅ |
| modern warfare 2 campaign remastered | `h2` | ✅ | ✅ |
| modern warfare 2019 | `iw8` (version 1.69), `iw8_120` (version 1.20.4) | ✅ | ✅ |
| vanguard | `s4` | ✅ | ✅ |
| modern warfare ii (2022) | `iw9` | ✅ | ✅ |
| modern warfare iii (2023) | `mwiii`, `mwiii_sp` (its campaign) | ✅ | ✅ |
| black ops cold war | `t9` | ✅ | ✅ |
| black ops 6 | `bo6`, `bo6_v1` | ✅ | ✅ |
| black ops 7 | `bo7` | ✅ | ✅ |
| modern warfare 4 (2026) | `mw4`, `mw4_1b` and `mw4_1a` (older versions), `bo7` (its beta) | ✅ | ✅ |

⚠ T7 and T8 support is planned. They can be decompiled now, but it may not work.

## As a library

```toml
[dependencies]
cinnabar = { git = "https://github.com/mochilovers/cinnabar", default-features = false }
```

`default-features = false` leaves out the command line and the crates only it uses.

```rust
use cinnabar::{Game, compile, decompile};

let made = compile(source, "custom_scripts/x.gsc", Game::Jup, &|_| None)?;
let text = decompile(&made, Game::Jup)?;
```

In a c or c++ project, with [rust](https://rustup.rs) 1.101 or later on the machine that builds it:

```cmake
add_subdirectory(deps/cinnabar)
target_link_libraries(mod PRIVATE cinnabar::cinnabar)
```

```cpp
#include <cinnabar.hpp>

cinnabar::context gsc(cinnabar::game::iw5);
gsc.add_function("mymod_print", 0x7F00);
const auto made = gsc.compile(source, "maps/mp/mymod.gsc");
const auto text = gsc.decompile(made);
```

Premake, plain c, 32-bit and the dll: [docs/c.md](docs/c.md). From gsc-tool: [docs/gsc-tool.md](docs/gsc-tool.md).

## Working on cinnabar

```powershell
cargo test --workspace
```

| path | what |
| --- | --- |
| `src/front/` | the iw games' lexer, preprocessor and parser |
| `src/iw/` | the iw games' compiler, disassembler and decompiler |
| `src/jup/` | mwiii and black ops 6 and 7 |
| `src/acts/` | the decompiler shared by mwiii and the black ops games |
| `src/objects/` | black ops 3, black ops 4 and cold war objects |
| `src/zone/` | fastfiles |
| `src/luac/` | compiled lua |
| `src/sense/` | the workspace |
| `capi/` | the C and C++ library |
| `hellea/` | an oodle decoder |
| `data/` | opcode, builtin and token tables, written by `tools/` |
| `tests/` | test scripts and their expected output |

The code has no comments. The explanations are in `docs/`.

## Credits

- [xensik](https://github.com/xensik/gsc-tool) made gsc-tool, which the IW-based games are ported from
- [ate47](https://github.com/ate47/atian-cod-tools) made atian-cod-tools (acts), which mwiii, black ops 6/7, lua and fastfiles are ported from, and [HashIndex](https://github.com/ate47/HashIndex), the names of the builtins of mwiii and black ops 6/7
- [hey101](https://github.com/hey101) made [hashes101](https://github.com/hey101/hashes101), the list of black ops 7's names, with many of its hashes from [jacksonvey](https://github.com/jacksonvey). 402 builtins of black ops 7 have their names from it
- [Lierrmm](https://github.com/Lierrmm/GSCLSP) & [mjkzy](https://github.com/mjkzy) made GSCLSP, which the workspace is ported from

## License

cinnabar is **GPL-3.0** (see [LICENSE](LICENSE)). The licenses of third-party projects are in [licenses/](licenses).
