# Testing

## Contents

- [Against gsc-tool](#against-gsc-tool)
- [Older games](#older-games)
- [mwiii](#mwiii)
- [Compiled lua and fastfiles](#compiled-lua-and-fastfiles)

## Against gsc-tool

`tools/oracle/build.sh` builds gsc-tool's `old_code` branch with a small driver (`tools/oracle/oracle.cpp`), using g++
13's `<format>` in place of fmt and giving s4 the same tables cinnabar uses. `tests/golden.txt` stores its output for
each test script, game and build as a length and an fnv-1a hash. `cargo test` checks cinnabar against all 96 (iw8, iw9
and s4, with older games [below](#older-games)). While porting, both were also run on thousands of random mutations of
the test scripts and on generated scripts full of brackets, pointers and tuples. Every one gave the same bytes or the
same error at the same position, apart from the [known differences](iw.md#where-it-differs-from-gsc-tool).

```text
cargo test --workspace
```

`tests/decompile.rs` round trips every test script through the decompiler. It also covers shapes that decompilers often
get wrong, places where gsc-tool's decompiler is wrong, mutated bytes (which must not panic) and the deepest nesting
the compiler accepts. While porting, 1000 generated scripts were round tripped per game. 2928 of 3000 compiles matched
byte for byte, and the rest are covered by the [decompiler's table](decompiler.md#iw8-iw9-and-s4).

`tests/command.rs` tests the command line. It decompiles a ghosts `.gscbin` and recompiles the source to the same
bytecode, lists it, checks that it is refused without a game, and unpacks a hand built ghosts fastfile (with a script
named by path, one by number and one whose name leaves the folder), including a truncated copy.

## Older games

`tools/oracle/older.sh` builds gsc-tool's `main` branch at `1ce127f1` with another driver (`tools/oracle/older.cpp`),
which compiles, lists and decompiles with each older game's pc engine. cinnabar's tables for these games come from the
same checkout (`tools/tables.py --old`), so both use the same names. `tools/oracle/golden_older.py` writes
`tests/golden_older.txt` from it. For each script in `tests/corpus` and `tests/older` (which uses main-only rules that
iw8, iw9 and s4 reject), every older game and both builds, it stores the length and fnv-1a 64 of the bytecode, stack and
devmap, or main's error with its line and column. `cargo test` checks all 280.

```text
tools/oracle/older.sh <gsc-tool main checkout> <build folder>
python3 tools/oracle/golden_older.py <build folder>
```

`tests/decompile.rs` also round trips these scripts for every older game, including the shapes main's decompiler gets
wrong. While porting, the games' own scripts were checked too. They are not in the repo.

- main's own iw5 sources (its `test/data/raw/iw5`, 173 scripts), compiled by both for every older game and build:
  each the same bytes for iw5, and for every other game the same bytes or refused by both, where the script uses a
  builtin or a word that game lacks;
- the games' compiled scripts main's tests keep (iw5 1273, iw6 621, h1 1122): every listing the same as main's, each
  one decompiled and compiled again, its numbers in the [decompiler's table](decompiler.md#older-games).

## mwiii

cinnabar is compared with acts itself ([mwiii](mwiii.md#checked-against-acts)). Every mwiii test script gives acts'
bytes, except the byte acts picks at random for `!`. The black ops 6 tests keep acts' output:

- `tests/bo6.rs`: five scripts of `tests/corpus_bo6` and four of `tests/corpus_jup`, on both maps where acts compiles
  them, each the same bytes as the `.gscc` acts wrote beside it, and its decompile compiled back to them; what acts
  refuses (`!==`, `^=` on `bo6_v1`, a path call, `t"tag"`, a false or unknown `#static_assert`, `constexpr()` of a
  variable) refused; each map named by its own listing. `directives.gsc` holds acts' newer preprocessor and grammar:
  `#insert` text, a nested `#else`, `#static_assert`, `constexpr()` and the black ops 6 defines.
- `tests/bo7.rs`: three scripts of `tests/corpus_bo7`, four of `tests/corpus_bo6` and three of `tests/corpus_jup`, each
  the same bytes as the `.gscc` acts wrote for black ops 7, and its decompile compiled back to them; one script with
  `-D` defines; what acts refuses (`!==`, `^=`, a path call, `t"tag"`, `waittill` as a value or with no caller, `endon`
  with no event) refused.
- `a_folder_of_scripts_is_acts_own` in `tests/bo7.rs` is ignored by default. It does the same for each `x.gsc` with
  acts' `x.gscc` beside it in the folder `CINNABAR_BO7_SCRIPTS` names. Use it for scripts that can not be kept here.

To make a fixture again, compile with acts beside the script:
`acts gscc -g bo6 -p <bo6 or bo6_v1> --name custom_scripts/<file> -o <name>.<map> <file>`. For black ops 7 use an acts
without the local set fold ([why](mwiii.md#black-ops-7)):
`acts gscc -g bo7 -p bo7 --name custom_scripts/<file> -o <name>.bo7 <file>`.

The rest was checked against acts' source before acts could be run:

- unit tests on the constants each part takes from acts: the 8b opcode bytes, the hashes (two names acts' own source lists by hash,
  `getfirstarraykey` and `getnextarraykey`, come out the same), the integer forms, the
  import and export flag maps, the header layout, a whole bare script's bytes worked out by
  hand, and the operands after each kind of call;
- every corpus script (`tests/corpus_jup`) read back by the listing's decoder: each
  function writes back to its own bytes, its export crc is its crc-32, every jump lands on
  an instruction, each string, anim and import reference sits on its opcode's operand, and
  the file's checksum is the crc-32 acts computes;
- while porting, acts' own compiler test scripts (`test/gsc-compiler`) were checked: its
  two mwiii scripts compile, and each of the others compiles or fails as acts fails for
  mwiii (a class, an event handler, a keyword used as a name);
- `tests/golden_jup.txt`, the length and fnv-1a 64 of each corpus script's `.gscc`, so a change shows;
  `CINNABAR_BLESS_JUP=1` rewrites it after a change meant to move it (last for the local set fold);
- mistakes at their place, and `check` on 2000 mutations of the corpus, never
  panicking and always quick;
- `tests/jup_decompile.rs`: every mwiii corpus script compiled, decompiled and compiled again, dev and prod: 16
  round trips, every one the same bytes, checksum included; eight scripts of one shape each read back as written and
  compiled back to their bytes; a damaged `.gscc`, a byte changed at a time, decompiled in words or not at all, never
  a panic, and soon;
- `src/objects/tests.rs`: a fixture for each black ops vm read into a listing and decompiled, every byte of each
  changed in turn and read without a panic, and debug files for 0x1b and 0x31.

## Compiled lua and fastfiles

Neither has been tested on a real game file yet.

- luajit: `tests/luac/demo.lua` and `kinds.lua` compiled by luajit 2.1 with `luajit -b` (stripped, as games keep
  them) and `-bg`, and beside each the listing `luajit -bl` gave: every instruction line is held to luajit's own,
  and no luajit is needed to run them. The games' luajit takes `xhash` literals, and how one is dumped is in no
  public source: a chunk holding one is refused whole by its length check, never misread.
- havok script: built byte by byte as hksc's `luaU_dump` writes a chunk with call of duty's switches on and acts
  reads one back (a header, the 14 types, a function of 17 instructions and 10 constants, two nested), in both
  byte orders and black ops ii's numbering. `tests/luac/havok.luac` is that chunk as a file
  (`CINNABAR_BLESS_LUAC=1` writes it again).
- fastfiles: every format built byte by byte from acts' layouts and read back (`src/zone/fixture.rs`): blocks of
  each packing, streams of the system's zlib kept as bytes, hellea's own oodle vectors, a signed stream stitched
  past 8 mb; each locked format said and refused; scripts found by each kind of record, an iw8 `.gscbin` built
  from its record read back into a listing, and one written in text mode or named with no nul read mended.
- every cut and many broken bytes of each never panic.
