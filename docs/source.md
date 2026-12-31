# Where it comes from

## Contents

- [How it is built](#how-it-is-built)
- [Where the tables came from](#where-the-tables-came-from)
- [Builtins](#builtins)
- [What is not ported](#what-is-not-ported)
- [Last compared](#last-compared)
- [Upstream names](#upstream-names)
- [Licenses](#licenses)

## How it is built

iw8, iw9 and s4 are ported from gsc-tool's `old_code` branch (now its tag `archive/old_code`). Older games are ported
from its `main` branch, and their rules are turned on in the same files by a game's `measured` prop
([iw](iw.md#older-games)).

| part | file | from gsc-tool |
| --- | --- | --- |
| lexer | `src/front/lexer.rs` | `lexer.cpp` |
| preprocessor | `src/front/preprocessor.rs` | `preprocessor.cpp` |
| parser | `src/front/parser.rs` | `gen/gsc/parser.ypp`, read by hand |
| tree | `src/front/ast.rs` | `common/ast.hpp` |
| compiler | `src/iw/compiler.rs`, `src/iw/scope.rs` | `compiler.cpp`, `common/scope.cpp` |
| a function's instructions | `src/iw/function.rs` | `common/assembly.hpp` |
| a switch's cases in order | `src/iw/stable_sort.rs` | none; libstdc++'s `std::stable_sort`: `main` compares only integer cases, so its steps decide where the others land |
| assembler | `src/iw/assembler.rs` | `assembler.cpp` |
| disassembler, listing | `src/iw/disassembler.rs` | `disassembler.cpp`, `source.cpp` |
| mw2019's encrypted strings | `src/iw/crypt.rs` | `main` branch: `context.cpp` (`decrypt_string`), `engine/iw8_crypt.cpp` |
| decompiler | `src/iw/decompiler.rs` | `decompiler.cpp` |
| its tree | `src/iw/tree.rs` | `common/ast.hpp` |
| printer | `src/iw/printer.rs` | `source.cpp` (`source::dump` of a program) |
| games | `src/iw/mod.rs`, `src/iw/tables.rs`, `src/iw/opcode.rs` | `context.cpp`, `engine/{iw8,iw9,s4}*.cpp` |
| older games | the same files, each part's `measured` arms | `main` branch at `1ce127f1`: the same files there, `engine/{iw5_pc,iw6_pc,iw7,s1_pc,s2,h1,h2}*.cpp` |

mwiii is ported from acts. Paths below are under `src/core/acts/tools/gsc/` unless they say otherwise.

| part | file | from acts |
| --- | --- | --- |
| preprocessor, lexer | `src/jup/preprocessor.rs`, `src/jup/lexer.rs` | `src/core/shared/core/preprocessor.cpp`, `grammar/gsc.g4` |
| parser, tree | `src/jup/parser.rs`, `src/jup/ast.rs` | `grammar/gsc.g4`, read by hand |
| compiler | `src/jup/compiler.rs` | `compiler/gsc_compiler_parser.cpp`, `gsc_compiler_asm.hpp`, `gsc_compiler_function_object.cpp` |
| object writer | `src/jup/object.rs` | `compiler/gsc_compiler_script_object.cpp`, `vm/gsc_vm_jup.hpp`, `data/gsc_data_jup.hpp` |
| table order | `src/jup/order.rs` | msvc's `xhash`, which acts.exe is built with |
| hashes | `src/jup/hash.rs` | `src/core/shared/utils/hash_mini.hpp`, `gsc_opcodes.cpp` (`VmInfo::HashField`); crc-32 is the `crc32fast` crate |
| opcodes | `src/jup/opcode.rs` | `opcodes/gsc_opcodes_jup_8b.hpp`, `opcodes/gsc_opcodes_jup_8a.hpp`, `opcodes/gsc_opcodes_t10_14.hpp`, `opcodes/gsc_opcodes_sat_1a.hpp` |
| each vm's choices | `src/jup/vm.rs` | `vm/gsc_vm_jup.hpp`, `vm/gsc_vm_t10.hpp`, `vm/gsc_vm_sat.hpp`, `data/gsc_data_t10.hpp`, `RegisterVM` in each map |
| cold war's object | `src/jup/t9.rs` | `vm/gsc_vm_t9.hpp`, `data/gsc_data_t9.hpp`, `compiler/gsc_compiler.cpp` |
| listing | `src/jup/disassembler.rs` | none; it reads back what the writer writes |
| decompiler | `src/acts/asm.rs`, `src/acts/blocks.rs`, `src/acts/node.rs`, `src/acts/write.rs` | `decompiler/gsc_decompiler_asm.cpp`, `gsc_decompiler_opcodes.cpp`, `gsc_decompiler_asm_nodes.hpp`, `gsc_decompiler.cpp` |
| decompiler's input | `src/acts/ir.rs`, `src/acts/opcode.rs` | `gsc_opcodes.hpp` (`OPCode`), `decompiler/gsc_decompiler_object.cpp` |
| mwiii decompiled | `src/jup/decompile.rs` | none: the `.gscc` read into the decompiler's input |
| the order its functions were written in | `src/jup/search.rs` | none: searched for ([decompiler](decompiler.md#modern-warfare-iii)) |
| black ops objects | `src/objects/mod.rs`, `src/objects/code.rs` | `vm/gsc_vm_t7.hpp`, `gsc_vm_t8.hpp`, `gsc_vm_t9.hpp`, `data/gsc_data_t7.hpp`, `gsc_data_t8.hpp`, `gsc_data_t9.hpp`, `decompiler/gsc_decompiler_opcodes.cpp` (operands) |
| debug files | `src/objects/gdb.rs` | `gsc_gdb.hpp`, `vm/gdb_t78.hpp` |
| compiled lua | `src/luac/mod.rs`, `src/luac/hks.rs`, `src/luac/jit.rs` | `tools/lua/lua.cpp`, `lua_opcodes.cpp`, `lua_opcodes_load.cpp`, `lua_jit.cpp`, `fastfile/handlers/handler_lua_xhash.cpp`; hksc (mit) `ldump.c`, `lundump.c`, `lopcodes.def`; luajit (mit) `lj_bcread.c`, `lj_bcwrite.c`, `lj_bc.h`, `jit/bc.lua` |
| fastfiles: heads, blocks, zones | `src/zone/mod.rs`, `src/zone/treyarch.rs`, `src/zone/iw.rs`, `src/zone/ghosts.rs` (ghosts', cinnabar's own) | `tools/fastfile/decompressors/decompressor_{t6,t78,t9,iw}.cpp`, `fastfile_data_tre.hpp`, `fastfile_data_iw.cpp`, `fastfile_flexible.cpp`, `fastfile_handlers.hpp` |
| scripts by their records | `src/zone/records.rs` | `tools/fastfile/handlers/handler_gsc.cpp`, `bo1_remaster_scripts.cpp` |
| deflate, zlib, lz4 | `src/zlib.rs`, `src/zone/lz4.rs` | none; the crates `miniz_oxide` and `lz4_flex`, with cinnabar's words for what they refuse |
| compiled scripts found in other bytes | `src/carve.rs` | none; cinnabar's own: a script told by its first bytes (`what`), every one in a buffer cut out by its own header (`scan`) |
| a `.gscbin` | `src/gscbin.rs` | none; gsc-tool's layout, written, and read back even when its line ends or its name were changed |
| numbers in a script's text | `src/number.rs` | none; each reader (`stoul`, `strtoll`, `atoll`, ..) as the c or c++ function of its name reads, their rules differ |
| names and their ids | `src/names.rs` | `deps/dzporter_cdb.cpp` for a `.cdb`; else none, the names a program adds or learns, and a name hashed as each game hashes its kind |

The front end (`src/front/`) doesn't deal with bytes. A game only tells it the build type and which keywords exist. Each
family of games is a `Backend` (`src/lib.rs`) with `build` (source to `Compiled`), `listing` and `files`. The iw games
share the front end. mwiii uses its own in `src/jup/` because it uses acts' language. A new family adds its own module
and a `Game` for it.

## Where the tables came from

`tools/tables.py` writes the iw games' `data/*.txt` (`name id` a line, the id in hex):

```text
python3 tools/tables.py <gsc-tool checkout> <nengine checkout>
python3 tools/tables.py --old <gsc-tool main checkout>
python3 tools/tables.py --names <gsc-tool main checkout>
```

| file | source |
| --- | --- |
| `data/{iw8,iw9,s4}_code.txt` | gsc-tool `src/gsc/engine/<game>_code.cpp` |
| `data/iw8_{func,meth,token}.txt` | gsc-tool's `main` branch at `bc3a9b8`, `src/gsc/engine/iw8_{func,meth,token}.cpp`, each name with one id and 82 methods with their right one (`--names`) |
| `data/iw8_crypt.txt` | gsc-tool's `main` branch at `bc3a9b8`, `src/gsc/engine/iw8_crypt.cpp`: how each kind of encrypted string is read, a line for each, with the turns of a `rot` on it (`--names`) |
| `data/iw8_120_{func,meth}.txt` | gsc-tool `src/gsc/engine/iw8_{func,meth}.cpp`, up to the last id game version 1.20.4 has |
| `data/iw8_120_token.txt` | the names iw8_120 has at another id than iw8, from `main`'s `iw8_token.cpp` (`--names`). The rest are iw8's own up to `0xe2c0`, and so are the opcodes |
| `data/iw9_{func,meth}.txt` | gsc-tool `src/gsc/engine/iw9_{func,meth}.cpp` |
| `data/s4_{func,meth,token}.txt` | gsc-tool's four s4 functions, then nengine's `src/game/scripting/tokens/s4_*.cpp`, then the functions and methods of gsc-tool's `main` neither has (`--names`) |
| `data/{iw5,iw6,iw7,s1,s2,h1,h2}_{code,func,meth,token}.txt` | gsc-tool's `main` branch, `src/gsc/engine/<game>[_pc]_{code,func,meth,token}.cpp` (`tools/tables.py --old`) |
| `data/s2_{func,token}.txt` | the same files of `main` at `bc3a9b8`, whose tokens are in the order of the game's |
| `data/{jup,t10_bo6,t11_bo7}_{func,meth}.txt` | acts, HashIndex by ate47, hashes101 by hey101 and jacksonvey and the games' scripts ([builtins](#builtins)) |
| `data/{iw4,iw5}_docs.txt` | GSCLSP `GSCLSP.Core/data/<game>_builtins.json`, with arguments, descriptions, counts and call frequency (`tools/docs.py`) |

`build.rs` reads the tables at build time and lays each out by the hashes of `src/iw/hash.rs`, which the lookups in
`src/iw/tables.rs` also use. iw9 hashes every name when compiling, so gsc-tool's hash and path lists for it, which only
name what is read back, are left out, and a decompile shows those names as `_id_` hex.

`main` gives 33 iw8 names two ids. The game's own scripts use both ids of 17 of them, often in one script, so one of
the two is another name that isn't known. Those keep the first id. The other 16 have the second, `LATER` in
`tools/tables.py`, because no script of the game uses their first. iw8_120 has the first id of all 33, as the second is
past its last.

`main` also has the wrong name at 82 iw8 method ids, `0x8737` to `0x8788`. Game version 1.69 has every method from
`old_code`'s `0x870a` on two ids higher. `main` goes from two to three partway, so it leaves `0x8737` and `0x8738`
nameless and has no `getplayergpadenabled` and no `setautoboxcalculationusingdobj`. The game's own scripts call these
ids as methods two higher than in `old_code`: `0x8745` always with an omnvar's name, so it is `getclientomnvar`, and
`0x8740` after `0x873d`, `stopcinematicforplayer` after `playcinematicforplayer`. `settled` in `tools/tables.py` puts
them right, and leaves a table that has the two names as it is.

gsc-tool `main` has 408 more s4 tokens. They are left out. A token cinnabar doesn't have is written as a string, which
the game reads as well, and adding one changes the bytes of scripts that compile today.

`tools/jup_tables.py` writes mwiii's opcode maps, `data/jup_code.txt` from acts' `gsc_opcodes_jup_8b.hpp` and
`data/jup_sp_code.txt`, its campaign's, from `gsc_opcodes_jup_8a.hpp`. mwiii hashes every name, builtins too, so a
compile needs no token table, and its [builtins](#builtins) only for `&f`.

```text
python3 tools/jup_tables.py <atian-cod-tools checkout>
```

`tools/t10_tables.py` writes black ops 6's two maps, `data/t10_bo6_code.txt` (`PLATFORM_BO6`) and
`data/t10_bo6v1_code.txt` (`PLATFORM_BO6_V1`), from `gsc_opcodes_t10_14.hpp`, and black ops 7's one,
`data/t11_bo7_code.txt` (`PLATFORM_BO7`), from `gsc_opcodes_sat_1a.hpp`, and modern warfare 4's three,
`data/iw10_code.txt`, `data/iw10_1b_code.txt` and `data/iw10_1a_code.txt` (`PLATFORM_MW4`), from
`gsc_opcodes_iw10_{1c,1b,1a}.hpp`.

```text
python3 tools/t10_tables.py <atian-cod-tools checkout>
```

`tools/acts_tables.py` writes the black ops vms' opcode maps, `data/<vm>_code.txt` (`name value...` a line), from
acts' `opcodes/gsc_opcodes_<vm>.hpp`, the pc map of each but 0x31's, which acts has for the playstation alone.

```text
python3 tools/acts_tables.py <atian-cod-tools checkout>
```

Opcodes acts has no name for, or doesn't list, are in `EXTRA` of the first two tools, for mwiii and black ops 6 and 7.
[How they were found](mwiii.md#black-ops-7) is with the games.

The three read acts' opcode files and write their tables through `tools/acts_opcodes.py`.

## Builtins

mwiii and black ops 6 and 7 keep a name as its hash, builtins too. Their builtins are in `data/<game>_{func,meth}.txt`,
the name and its hash a line, with `function_<hash>` where the name isn't known. The compiler reads from them whether
the `f` in `&f` is a function or a method, and the [workspace](sense.md#engine-names) which calls there are.

```text
python3 tools/names.py <HashIndex checkout> <atian-cod-tools checkout> <jup|bo6|bo7|any game>=<folder of scripts>...
```

It wants a folder for each of the three games, and takes more than one for a game and folders of any other. A name is
looked for by its hash among those of [HashIndex](https://github.com/ate47/HashIndex) by ate47 (`hashes/scr` and
`hashes/global`, last at `d62989c`), the tables here, and every string and name the scripts of all the folders have in
them. The last run had multiplayer and the campaign of mwiii and mwii, black ops 6 and 7, mw2019 and vanguard
(2026-12-26), and gsc-tool's list of iw9's names too, which cinnabar no longer has.

| game | builtins from | functions, named | methods, named |
| --- | --- | --- | --- |
| mwiii | acts' `config/funcs_mwiii.csv`, and what the game's scripts import as builtins | 1,833, 1,452 | 2,569, 2,112 |
| black ops 6 | what scripts of [bo6-source](https://github.com/ate47/bo6-source) call and none defines, compiled by cinnabar | 876, 778 | 1,199, 1,044 |
| black ops 7 | what scripts of [bo7-source](https://github.com/ate47/bo7-source) import as builtins | 1,876, 1,412 | 2,273, 1,832 |

acts' list has the functions first and the methods after them, with no mark between. The tool puts it where the scripts'
own calls fit best: two of them say otherwise. The lists of black ops 6 and 7 have only what the scripts read call, not
all the engine has.

Modern warfare 4's, `data/iw10_{func,meth}.txt`, are black ops 7's and the 132 functions and 169 methods more that the
616 scripts of its beta import, 215 of these with a name from the tables here. The names below are in both. It may have some the game no longer has,
and lacks what only later versions have.

```text
python3 tools/mw4_names.py <folder of modern warfare 4's .gscc>
```

[hashes101](https://github.com/hey101/hashes101) by hey101 and jacksonvey names 187 functions and 215 methods of black ops 7 that HashIndex does
not (2026-12-27). `tools/hash_list.py` puts them into the tables of black ops 7 and modern warfare 4, each only where the
name has the builtin's hash. Run it again after `tools/names.py`. The list itself has no license, so it is not in the
repository.

```text
python3 tools/hash_list.py <hashes101-bo7.cdb>
```

## What is not ported

- listings turned back into bytes (gsc-tool's `asm` mode)
- includes given as compiled scripts: `includes` returns source
- gsc-tool's `arc` family (t6 to t9) and its console engines of the older games (iw5, iw6 and s1 on ps3 and xbox 360)
- big endian console targets; every game here is pc and little endian
- a lua decompiler (acts has none), luajit 2.0's bytecode; zstd, oodle's other codecs and fastfile patches (acts'
  bdiff); a fastfile's assets past its scripts
- from acts: its other vms (black ops 2, the t10 family but black ops 6's 14, the sat family but black ops 7's 1a), its new ast compiler (`--ast`), the string decryption of black ops 4 and cold war (`decryptutils`), acts' own
  debug data (`GSC_ACTS_DEBUG`), client scripts (`.csc`) for any game but cold war, several inputs in one `.gscc`, `--detour`, the debug file of
  `-d`, `--crc`, `--obfuscate`, `--define-as-constxpr` and `--mod-tool`, which `gscc -g mwiii --name` doesn't use

## Last compared

The last commit of each project whose changes were read and taken over, or left out as [above](#what-is-not-ported)
(2026-12-27). Start from here the next time.

| project | branch | commit |
| --- | --- | --- |
| [gsc-tool](https://github.com/xensik/gsc-tool) | `main` | `bc3a9b8` |
| [atian-cod-tools](https://github.com/ate47/atian-cod-tools) | `main` | `9add5fcc` |

```text
git log bc3a9b8..origin/main
git log 9add5fcc..upstream/main
```

The `1ce127f1` and `b85fb92c` named elsewhere are what the test files were made with.

## Upstream names

The only comments in the code are upstream names, such as `// CompileObject::Compile`, naming the acts function the code
below was ported from.

## Licenses

| project | license | file |
| --- | --- | --- |
| [gsc-tool](https://github.com/xensik/gsc-tool) by xensik | gpl-3.0 | `LICENSE` |
| [atian-cod-tools](https://github.com/ate47/atian-cod-tools) (acts) by ate47 | gpl-3.0 or mit, taken here under gpl-3.0 | `licenses/acts`, `licenses/acts-mit` |
| [HashIndex](https://github.com/ate47/HashIndex) by ate47 | mit | `licenses/hashindex` |
| [GSCLSP](https://github.com/Lierrmm/GSCLSP) by Lierrmm and mjkzy | mit | `licenses/gsclsp` |
| [nengine](https://github.com/mochilovers/nengine) | mit | `licenses/nengine` |
| [hksc](https://github.com/ate47/hksc) | mit | `licenses/hksc` |
| [luajit](https://github.com/LuaJIT/LuaJIT) by Mike Pall | mit | `licenses/luajit` |

The crates cinnabar is built with (`Cargo.toml`) are fetched by cargo and not kept here. Each may be had under mit:
`cargo tree -f "{p} {l}"` lists them.
