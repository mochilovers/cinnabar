# cinnabar

<img src="images/icon.png" width="96" align="right" alt="cinnabar's icon (pixel girl holding a crystal ball)">

A fast Call of Duty `.gsc` compiler and decompiler, written in Rust.

cinnabar checks scripts for mistakes, takes scripts out of .ff fastfiles when applicable, and works as a Rust, C or C++ library. cinnabar was also built in mind to adapt to your current codebase & mods.

<img src="images/docs/benchmark.png" alt="cinnabar benchmark results 12/31/2026">

## Install

With [rust](https://rustup.rs) 1.101 or later:

```powershell
git clone https://github.com/mochilovers/cinnabar
cd cinnabar
cargo build --release
```

The exe is `target/release/cinnabar.exe`.

## Use

```powershell
cinnabar compile x.gsc -g bo6 -o out/x
cinnabar compile Scripts -g bo6 -o out
cinnabar check x.gsc -g iw8
cinnabar decompile Scripts -o dump
cinnabar zone mp_alien_town.ff -o out
```

`cinnabar gscc` takes the same arguments as `acts gscc`. Every command and flag is in [docs/api.md](docs/api.md).

Black ops 7's scripts have hashes for names. To see the names, add `--names` with `hashes101-bo7.cdb` from [hashes101](https://github.com/hey101/hashes101).

## Games

Each one compiles and decompiles.

| game | `-g` |
| --- | --- |
| modern warfare 3 (2011) | `iw5` |
| ghosts | `iw6` |
| advanced warfare | `s1` |
| infinite warfare | `iw7` |
| modern warfare remastered | `h1` |
| wwii | `s2` |
| modern warfare 2 campaign remastered | `h2` |
| modern warfare 2019 | `iw8`, `iw8_120` (version 1.20.4) |
| black ops cold war | `t9` |
| vanguard | `s4` |
| modern warfare ii (2022) | `iw9` |
| modern warfare iii (2023) | `mwiii`, `mwiii_sp` (campaign) |
| black ops 6 | `bo6`, `bo6_v1` |
| black ops 7 | `bo7` |
| modern warfare 4 (2026) | `mw4`, `mw4_1b` and `mw4_1a` (older versions), `bo7` (beta) |

Black ops 3 and 4 only decompile for now, and it may not work.

## As a library

```toml
[dependencies]
cinnabar = { git = "https://github.com/mochilovers/cinnabar", default-features = false }
```

```rust
use cinnabar::{Game, compile, decompile};

let made = compile(source, "custom_scripts/x.gsc", Game::Jup, &|_| None)?;
let text = decompile(&made, Game::Jup)?;
```

More: [the Rust library](docs/api.md), [C and C++](docs/c.md), [moving from gsc-tool](docs/gsc-tool.md), [how the source is laid out](docs/source.md).

## Credits

- [xensik](https://github.com/xensik/gsc-tool) - gsc-tool, which the IW-based games are ported from
- [ate47](https://github.com/ate47/atian-cod-tools) - atian-cod-tools (acts), which mwiii, cold war, black ops 6/7, lua and fastfiles are ported from, and [HashIndex](https://github.com/ate47/HashIndex), the names of the builtins of mwiii and black ops 6/7
- [hey101](https://github.com/hey101) - [hashes101](https://github.com/hey101/hashes101), the list of black ops 7's names, with many of its hashes from [jacksonvey](https://github.com/jacksonvey)
- [Lierrmm](https://github.com/Lierrmm/GSCLSP) & [mjkzy](https://github.com/mjkzy) - GSCLSP, which the workspace is ported from
- [g-rl](https://github.com/g-rl) - author of cinnabar
- [hurleuse](https://github.com/hurleuse) - additional features & testing

## License

cinnabar is **GPL-3.0** (see [LICENSE](LICENSE)). The licenses of third-party projects are in [licenses/](licenses).
