# cinnabar

<img src="images/icon.png" width="96" align="right" alt="cinnabar's icon: a pixel girl holding a crystal ball">

> Call of Duty gsc compiler and decompiler: scripts to bytecode and back, for 13 games, in one exe.

![cinnabar](images/docs/banner.png)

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

- **Compiles.** The same bytes as gsc-tool for the iw games, and as acts for mwiii and black ops 6 and 7.
- **Decompiles.** One script or a whole folder, on every thread, back to gsc.
- **Checks.** Mistakes with their line and column, nothing written, fast enough for every keystroke.
- **Reads fastfiles.** Takes the scripts out of a `.ff` where nothing locks it.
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

The exe is `target/release/cinnabar.exe`. It runs on its own, with nothing beside it.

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
| modern warfare 3 (2011) | `iw5` | yes | yes |
| ghosts | `iw6` | yes | yes |
| advanced warfare | `s1` | yes | yes |
| infinite warfare | `iw7` | yes | yes |
| modern warfare remastered | `h1` | yes | yes |
| wwii | `s2` | yes | yes |
| modern warfare 2 campaign remastered | `h2` | yes | yes |
| modern warfare 2019 | `iw8` | yes | yes |
| vanguard | `s4` | yes | yes |
| modern warfare ii (2022) | `iw9` | yes | yes |
| modern warfare iii (2023) | `mwiii` | yes | yes |
| black ops 6 | `bo6`, `bo6_v1` | yes | yes |
| black ops 7 | `bo7` | yes | yes |
| black ops 3, black ops 4, cold war | | no | yes, not yet tried on real files |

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

## Docs

| doc | about |
| --- | --- |
| [docs/api.md](docs/api.md) | the library and every command and flag |
| [docs/iw.md](docs/iw.md) | the iw games, and where cinnabar differs from gsc-tool |
| [docs/mwiii.md](docs/mwiii.md) | mwiii and black ops 6 and 7, and where cinnabar differs from acts |
| [docs/decompiler.md](docs/decompiler.md) | what a decompile writes, and what does not come back |
| [docs/objects.md](docs/objects.md) | black ops 3, black ops 4 and cold war |
| [docs/fastfiles.md](docs/fastfiles.md) | which fastfiles are read |
| [docs/lua.md](docs/lua.md) | compiled lua |
| [docs/sense.md](docs/sense.md) | the workspace and the problems it finds |
| [docs/source.md](docs/source.md) | where each part and table comes from |
| [docs/testing.md](docs/testing.md) | how each part is checked |

## Credits

- [xensik](https://github.com/xensik/gsc-tool) - gsc-tool, which the iw games are ported from
- [ate47](https://github.com/ate47/atian-cod-tools) - atian-cod-tools (acts), which mwiii, black ops, lua and fastfiles are ported from
- [Lierrmm](https://github.com/Lierrmm/GSCLSP) & [mjkzy](https://github.com/mjkzy) - GSCLSP, which the workspace is ported from
- [nengine](https://github.com/mochilovers/nengine) - the vanguard builtin tables

## License

cinnabar is **gpl-3.0**, as gsc-tool is: see [LICENSE](LICENSE). The licenses of the other projects it takes from are in [licenses/](licenses).
