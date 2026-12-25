# cinnabar

<img src="images/icon.png" width="96" align="right" alt="cinnabar's icon (pixel girl holding a crystal ball)">

A high-performance Call of Duty `.gsc` compiler and decompiler written in Rust.

## Contents

- [What it does](#what-it-does)
- [Install](#install)
- [Quick start](#quick-start)
- [Games](#games)
- [As a library](#as-a-library)
- [Working on cinnabar](#working-on-cinnabar)
- [Docs](#docs)
- [Credits](#credits)
- [License](#license)

## What it does

- **Compiling & decompiling:** cinnabar is based off [gsc-tool](https://github.com/xensik/gsc-tool) for every game before IW9. for JUP, T10 (BO6), and SAT (BO7), [ates](https://github.com/ate47/atian-cod-tools) was used. cinnabar produces byte-identical compiled GSC, making it work in the engine(s) as expected.
- **Checks:** Mistakes with their line and column, nothing written, fast enough for every keystroke.
- **Reads fastfiles.** Takes the scripts out of `.ff` *(if available)*.
- **Reads compiled lua.** Havok script and luajit chunks as listings, from the library.
- **Knows a workspace.** Definitions, uses, problems across files and renames, for editors, from the library.

> [!NOTE]
> Nothing locked is opened. An encrypted fastfile or string is said to be so and left alone. No game files are included.

## Install

With [rust](https://rustup.rs) installed:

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

A loader that runs `acts gscc` can run `cinnabar gscc` with the same arguments. Every flag: [docs/api.md](docs/api.md).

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
| modern warfare 2019 | `iw8` | ✅ | ✅ |
| vanguard | `s4` | ✅ | ✅ |
| modern warfare ii (2022) | `iw9` | ✅ | ✅ |
| modern warfare iii (2023) | `mwiii` | ✅ | ✅ |
| black ops 6 | `bo6`, `bo6_v1` | ✅ | ✅ |
| black ops 7 | `bo7` | ✅ | ✅ |

⚠ T7, T8, and T9 is planned and can decompile as of now, but may not work.

## As a library

```toml
[dependencies]
cinnabar = { git = "https://github.com/mochilovers/cinnabar" }
```

```rust
use cinnabar::{Game, compile, decompile};

let made = compile(source, "custom_scripts/x.gsc", Game::Jup, &|_| None)?;
let text = decompile(&made, Game::Jup)?;
```

## Working on cinnabar

```powershell
cargo test --workspace
```

| path | what |
| --- | --- |
| `src/front/` | the iw games' lexer, preprocessor and parser |
| `src/iw/` | the iw games' compiler, disassembler and decompiler |
| `src/jup/` | mwiii and black ops 6 and 7 |
| `src/acts/` | the decompiler mwiii and the black ops games share |
| `src/objects/` | black ops 3, black ops 4 and cold war objects |
| `src/zone/` | fastfiles |
| `src/luac/` | compiled lua |
| `src/sense/` | the workspace |
| `hellea/` | oodle blocks, decoded without oodle |
| `data/` | opcode, builtin and token tables, written by `tools/` |
| `tests/` | scripts and the output they are held to |

The code has no comments; the reasons are in `docs/`.

## Credits

- [xensik](https://github.com/xensik/gsc-tool) - gsc-tool, which the IW-based games are ported from
- [ate47](https://github.com/ate47/atian-cod-tools) - atian-cod-tools (acts), which mwiii, black ops 6/7, lua and fastfiles are ported from
- [Lierrmm](https://github.com/Lierrmm/GSCLSP) & [mjkzy](https://github.com/mjkzy) - GSCLSP, which the workspace is ported from

## License

cinnabar is **GPL-3.0** (see [LICENSE](LICENSE)). The licenses of third-party projects are in [licenses/](licenses).
