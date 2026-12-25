# Where it comes from

> each part's file and the gsc-tool or acts source it is ported from, where the tables came from, and what is not ported

## Contents

- [How it is built](#how-it-is-built)
- [Where the tables came from](#where-the-tables-came-from)
- [What is not ported](#what-is-not-ported)
- [Upstream names](#upstream-names)
- [Licenses](#licenses)

## How it is built

The iw games are ported from gsc-tool's `old_code` branch for iw8, iw9 and s4, and from its `main` branch for the
older games, whose rules a game's `measured` prop turns on in the same files ([iw](iw.md#older-games)).

| part | file | from gsc-tool |
| --- | --- | --- |
| lexer | `src/front/lexer.rs` | `lexer.cpp` |
| preprocessor | `src/front/preprocessor.rs` | `preprocessor.cpp` |
| parser | `src/front/parser.rs` | `gen/gsc/parser.ypp`, read by hand |
| tree | `src/front/ast.rs` | `common/ast.hpp` |
| compiler | `src/iw/compiler.rs`, `src/iw/scope.rs` | `compiler.cpp`, `common/scope.cpp` |
| assembler | `src/iw/assembler.rs` | `assembler.cpp` |
| disassembler, listing | `src/iw/disassembler.rs` | `disassembler.cpp`, `source.cpp` |
| decompiler | `src/iw/decompiler.rs` | `decompiler.cpp` |
| its tree | `src/iw/tree.rs` | `common/ast.hpp` |
| printer | `src/iw/printer.rs` | `source.cpp` (`source::dump` of a program) |
| games | `src/iw/mod.rs`, `src/iw/tables.rs`, `src/iw/opcode.rs` | `context.cpp`, `engine/{iw8,iw9,s4}*.cpp` |
| older games | the same files, each part's `measured` arms | `main` branch at `1ce127f1`: the same files there, `engine/{iw5_pc,iw6_pc,iw7,s1_pc,s2,h1,h2}*.cpp` |

mwiii's parts are ported from acts, its files in `src/core/acts/tools/gsc/` unless a path says otherwise:

| part | file | from acts |
| --- | --- | --- |
| preprocessor, lexer | `src/jup/lexer.rs` | `src/core/shared/core/preprocessor.cpp`, `grammar/gsc.g4` |
| parser, tree | `src/jup/parser.rs`, `src/jup/ast.rs` | `grammar/gsc.g4`, read by hand |
| compiler | `src/jup/compiler.rs` | `compiler/gsc_compiler_parser.cpp`, `gsc_compiler_asm.hpp`, `gsc_compiler_function_object.cpp` |
| object writer | `src/jup/object.rs` | `compiler/gsc_compiler_script_object.cpp`, `vm/gsc_vm_jup.hpp`, `data/gsc_data_jup.hpp` |
| table order | `src/jup/order.rs` | msvc's `xhash`, which acts.exe is built with |
| hashes | `src/jup/hash.rs` | `src/core/shared/utils/hash_mini.hpp`, `gsc_opcodes.cpp` (`VmInfo::HashField`) |
| opcodes | `src/jup/opcode.rs` | `opcodes/gsc_opcodes_jup_8b.hpp`, `opcodes/gsc_opcodes_t10_14.hpp`, `opcodes/gsc_opcodes_sat_1a.hpp` |
| each vm's choices | `src/jup/vm.rs` | `vm/gsc_vm_jup.hpp`, `vm/gsc_vm_t10.hpp`, `vm/gsc_vm_sat.hpp`, `data/gsc_data_t10.hpp`, `RegisterVM` in each map |
| listing | `src/jup/disassembler.rs` | none; it reads back what the writer writes |
| decompiler | `src/acts/asm.rs`, `src/acts/blocks.rs`, `src/acts/node.rs`, `src/acts/write.rs` | `decompiler/gsc_decompiler_asm.cpp`, `gsc_decompiler_opcodes.cpp`, `gsc_decompiler_asm_nodes.hpp`, `gsc_decompiler.cpp` |
| decompiler's input | `src/acts/ir.rs`, `src/acts/opcode.rs` | `gsc_opcodes.hpp` (`OPCode`), `decompiler/gsc_decompiler_object.cpp` |
| mwiii decompiled | `src/jup/decompile.rs` | none: the `.gscc` read into the decompiler's input, the order search |
| black ops objects | `src/objects/mod.rs`, `src/objects/code.rs` | `vm/gsc_vm_t7.hpp`, `gsc_vm_t8.hpp`, `gsc_vm_t9.hpp`, `data/gsc_data_t7.hpp`, `gsc_data_t8.hpp`, `gsc_data_t9.hpp`, `decompiler/gsc_decompiler_opcodes.cpp` (operands) |
| debug files | `src/objects/gdb.rs` | `gsc_gdb.hpp`, `vm/gdb_t78.hpp` |
| compiled lua | `src/luac/mod.rs`, `src/luac/hks.rs`, `src/luac/jit.rs` | `tools/lua/lua.cpp`, `lua_opcodes.cpp`, `lua_opcodes_load.cpp`, `lua_jit.cpp`, `fastfile/handlers/handler_lua_xhash.cpp`; hksc (mit) `ldump.c`, `lundump.c`, `lopcodes.def`; luajit (mit) `lj_bcread.c`, `lj_bcwrite.c`, `lj_bc.h`, `jit/bc.lua` |
| fastfiles: heads, blocks, zones | `src/zone/mod.rs`, `src/zone/treyarch.rs`, `src/zone/iw.rs`, `src/zone/ghosts.rs` (ghosts', cinnabar's own) | `tools/fastfile/decompressors/decompressor_{t6,t78,t9,iw}.cpp`, `fastfile_data_tre.hpp`, `fastfile_data_iw.cpp`, `fastfile_flexible.cpp`, `fastfile_handlers.hpp` |
| scripts by their records | `src/zone/records.rs` | `tools/fastfile/handlers/handler_gsc.cpp`, `bo1_remaster_scripts.cpp` |
| deflate, zlib, lz4 | `src/zone/inflate.rs`, `src/zone/lz4.rs` | none; rfc 1950, 1951 and lz4's block format, by hand |
| compiled scripts found in other bytes | `src/carve.rs` | none; cinnabar's own: a script told by its first bytes (`what`), every one in a buffer cut out by its own header (`scan`), a `.gscbin`'s parts, a name hashed as mwiii hashes its kind |

The front end (`src/front/`) knows nothing of bytes; a game tells it only its build and
which keywords it has. A family of games is a `Backend` (`src/lib.rs`): `build` from
source to `Compiled`, `listing`, and `files`. The iw games build through the shared front
end; mwiii, whose language is acts', through its own in `src/jup/`. Another family joins
with a module of its own and a `Game` that names it.

## Where the tables came from

`tools/tables.py` writes the iw games' `data/*.txt` (`name id` a line, the id in hex):

```text
python3 tools/tables.py <gsc-tool checkout> <nengine checkout>
python3 tools/tables.py --old <gsc-tool main checkout>
```

| file | source |
| --- | --- |
| `data/{iw8,iw9,s4}_code.txt` | gsc-tool `src/gsc/engine/<game>_code.cpp` |
| `data/iw8_{func,meth,token}.txt` | gsc-tool `src/gsc/engine/iw8_{func,meth,token}.cpp` |
| `data/iw9_{func,meth}.txt` | gsc-tool `src/gsc/engine/iw9_{func,meth}.cpp` |
| `data/s4_{func,meth,token}.txt` | gsc-tool's four s4 functions, then nengine's `src/game/scripting/tokens/s4_*.cpp` |
| `data/{iw5,iw6,iw7,s1,s2,h1,h2}_{code,func,meth,token}.txt` | gsc-tool's `main` branch, `src/gsc/engine/<game>[_pc]_{code,func,meth,token}.cpp` (`tools/tables.py --old`) |
| `data/{iw4,iw5}_docs.txt` | GSCLSP `GSCLSP.Core/data/<game>_builtins.json`: arguments, their words, counts, how often each is called (`tools/docs.py`) |

The tables are read at build time by `build.rs`. Only what the compiler reads is kept. iw9 hashes every name when it compiles, so its hash
and path tables, which only name things when decompiling, are left out; its listings show
script names as `_id_` hex.

`tools/jup_tables.py` writes mwiii's opcode map, `data/jup_code.txt`, from acts'
`gsc_opcodes_jup_8b.hpp`. mwiii hashes every name, builtins too, so it needs no builtin
or token table.

```text
python3 tools/jup_tables.py <atian-cod-tools checkout>
```

`tools/t10_tables.py` writes black ops 6's two maps, `data/t10_bo6_code.txt` (`PLATFORM_BO6`) and
`data/t10_bo6v1_code.txt` (`PLATFORM_BO6_V1`), from `gsc_opcodes_t10_14.hpp`, and black ops 7's one,
`data/t11_bo7_code.txt` (`PLATFORM_BO7`), from `gsc_opcodes_sat_1a.hpp`.

```text
python3 tools/t10_tables.py <atian-cod-tools checkout>
```

`tools/acts_tables.py` writes the black ops vms' opcode maps, `data/<vm>_code.txt` (`name value...` a line), from
acts' `opcodes/gsc_opcodes_<vm>.hpp`, the pc map of each but 0x31's, which acts has for the playstation alone.

```text
python3 tools/acts_tables.py <atian-cod-tools checkout>
```

## What is not ported

- listings turned back into bytes (gsc-tool's `asm` mode)
- includes given as compiled scripts: `includes` returns source
- gsc-tool's `arc` family (t6 to t9) and its console engines of the older games (iw5, iw6 and s1 on ps3 and xbox 360)
- big endian console targets; every game here is pc and little endian
- a lua decompiler (acts has none), luajit 2.0's bytecode; zstd, oodle's other codecs and fastfile patches (acts'
  bdiff); a fastfile's assets past its scripts
- from acts: its other vms (mwiii's 8a map, `mwiiia`, black ops 2, the t10 family but black ops 6's 14, the sat
  family but black ops 7's 1a, mw4's iw10 1b), its new ast compiler (`--ast`), the string decryption of black ops 4 and cold war (`decryptutils`), acts' own debug data
  (`GSC_ACTS_DEBUG`), client scripts (`.csc`), several inputs in one `.gscc`, `--detour`, the
  debug file of `-d`, `--crc`, `--obfuscate`, `--define-as-constxpr` and
  `--mod-tool`, which `gscc -g mwiii --name` doesn't use

## Upstream names

The code has no comments but bare upstream names, such as `// CompileObject::Compile`: the function in acts the code
under it is ported from.

## Licenses

| project | license | file |
| --- | --- | --- |
| [gsc-tool](https://github.com/xensik/gsc-tool) by xensik | gpl-3.0 | `LICENSE` |
| [atian-cod-tools](https://github.com/ate47/atian-cod-tools) (acts) by ate47 | gpl-3.0 or mit, taken here under gpl-3.0 | `licenses/acts`, `licenses/acts-mit` |
| [GSCLSP](https://github.com/Lierrmm/GSCLSP) by Lierrmm and mjkzy | mit | `licenses/gsclsp` |
| [nengine](https://github.com/mochilovers/nengine) | mit | `licenses/nengine` |
| [hksc](https://github.com/ate47/hksc) | mit | `licenses/hksc` |
| [luajit](https://github.com/LuaJIT/LuaJIT) by Mike Pall | mit | `licenses/luajit` |
