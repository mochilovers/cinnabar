# Testing

## Contents

- [Against gsc-tool](#against-gsc-tool)
- [Older games](#older-games)
- [Builtins and defines of its own](#builtins-and-defines-of-its-own)
- [The c library](#the-c-library)
- [mwiii](#mwiii)
- [Compiled lua and fastfiles](#compiled-lua-and-fastfiles)

What the files of `tests/` share is in a folder each: `tests/corpora/` reads the scripts and the golden files,
`tests/spoilt/` changes a script at random and checks it, `tests/acts/` holds a compile to acts' bytes and back.

## Against gsc-tool

`tools/oracle/build.sh` builds gsc-tool's `old_code` branch (now its tag `archive/old_code`) with a small driver
(`tools/oracle/oracle.cpp`), using g++ 13's `<format>` in place of fmt. It gives iw8 and s4 the same tables cinnabar
uses, iw8 the call offsets of game version 1.69, iw9 the switch jumps the game reads, s4 and iw8_120 the negative cases
theirs look for, and all of them the locals the games keep after a switch whose last case has no `break`
(`tools/oracle/switch.py`). A second build, `oracle_120`, keeps the branch's own iw8, which is game version 1.20.4's.
`tools/oracle/golden.py` writes `tests/golden.txt` from the two, which stores the output for each test script, game and
build as a length and an fnv-1a hash. `cargo test` checks cinnabar against all 128 (iw8, iw8_120, iw9 and s4, with older
games [below](#older-games)). While porting, both were also run on thousands of random mutations of the test scripts and
on generated scripts full of brackets, pointers and tuples. Every one gave the same bytes or the same error at the same
position, apart from the [known differences](iw.md#where-it-differs-from-gsc-tool).

```text
tools/oracle/build.sh <gsc-tool old_code checkout> <build folder>
python3 tools/oracle/golden.py <build folder>
cargo test --workspace
```

`tests/decompile.rs` round trips every test script through the decompiler. It also covers shapes that decompilers often
get wrong, places where gsc-tool's decompiler is wrong, mutated bytes (which must not panic) and the deepest nesting
the compiler accepts. While porting, 1000 generated scripts were round tripped per game. 2928 of 3000 compiles matched
byte for byte, and the rest are covered by the [decompiler's table](decompiler.md#iw8-iw9-and-s4).

`tests/locals.rs` compiles short functions for every iw game, follows each way through what comes out, and checks that a
place has the same locals whichever way it is reached. For iw9, whose locals have names, it also checks that each one
read is the one the script names. The functions are the smallest of the random ones gsc-tool's compiler got wrong. The
last run made 1.9 million of them, and all kept their locals.

iw8 was also checked against modern warfare 2019's own compiled scripts, which are not in the repo. All 3100 decompile
and compile again, each with the same calls, builtins, fields, strings and animations as the game's, and 1808 to the
same listing. The rest differ where the game's compiler lays things out its own way, as [the older
games](decompiler.md#older-games) do.

iw8_120 was held to `old_code` on the same scripts, decompiled as iw8 and compiled as iw8_120. 2487 give the same bytes.
523 compile here alone: 501 hold the encrypted paths `old_code` can't take, and 22 something else of what it refuses
([iw](iw.md#where-it-differs-from-gsc-tool)). 45 are refused here, 44 for a builtin the game doesn't have at 1.20.4 and
one for a function named like a builtin, which a decompile now writes by its id. 45 differ in where locals are taken
away: compiled as iw8, each of the 53 functions that differ is closer to the game's own than `old_code`'s, and 22 are
the same. There are no scripts of the game itself at that version here.

`tests/command.rs` tests the command line. It decompiles a ghosts `.gscbin` and recompiles the source to the same
bytecode, lists it, checks that it is refused without a game, and unpacks a hand built ghosts fastfile (with a script
named by path, one by number and one whose name leaves the folder), including a truncated copy. It decompiles a folder
of 40 scripts, a text file and a compiled lua, and checks that each script lands at its own path and that the one that
does not come back is named by its path as given. It also repeats a flag, where the last one counts, and checks lines
that are refused with exit code 2.

## Older games

`tools/oracle/older.sh` builds gsc-tool's `main` branch at `1ce127f1` with another driver (`tools/oracle/older.cpp`),
which compiles, lists and decompiles with each older game's pc engine. It changes two things: the locals after a switch
whose last case has no `break`, and the word of a negative case, for every game but iw5. cinnabar's tables for these
games come from the same checkout (`tools/tables.py --old`), so both use the same names. `tools/oracle/golden_older.py`
writes `tests/golden_older.txt` from it. For each script in `tests/corpus` and `tests/older` (which uses main-only rules
that iw8, iw9 and s4 reject), every older game and both builds, it stores the length and fnv-1a 64 of the bytecode,
stack and devmap, or main's error with its line and column. `cargo test` checks all 294.

```text
tools/oracle/older.sh <gsc-tool main checkout> <build folder>
python3 tools/oracle/golden_older.py <build folder>
```

`tests/decompile.rs` also round trips these scripts for every older game, including the shapes main's decompiler gets
wrong. While porting, the games' own scripts were checked too. They are not in the repo.

- main's own iw5 sources (its `test/data/raw/iw5`, 173 scripts), compiled by both for every older game and build:
  each the same bytes for iw5, and for every other game the same bytes or refused by both, where the script uses a
  builtin or a word that game lacks. Four of them differ now, `maps/paris_shared` among them, in the locals round a
  `break` ([iw](iw.md#where-it-differs-from-gsc-tool)), where iw5's own compiled ones have cinnabar's;
- the games' compiled scripts main's tests keep (iw5 1273, iw6 621, h1 1122): every listing the same as main's, each
  one decompiled and compiled again, its numbers in the [decompiler's table](decompiler.md#older-games);
- every fastfile of ghosts on steam, 722 of them: 1773 scripts come out, all by their path, and each decompiles and
  compiles again with the same calls, strings and ways through it, 1470 to the same listing.

## Builtins and defines of its own

`tests/custom/given.txt` is a list of functions, methods and defines, and the scripts beside it use them: calls,
pointers, a second name for the game's own function, a function named like one of them, defines in the script, in its
include and in its header, the game's name as a define, headers read inside an `#if`, and latin-1 text with a mistake
after it. The driver of [older games](#older-games) gives gsc-tool the same list, by its own `func_add`, `meth_add` and
`init`, and `golden_older.py` writes `tests/golden_custom.txt` from what it makes: each script, game and build, its
bytecode, stack, devmap, listing and decompile, or gsc-tool's words. `tests/context.rs` holds a `Context` to all 234.
iw8 and s4 are held without the devmap and a mistake's column, whose places are `old_code`'s in cinnabar, and iw9 is not
among them: gsc-tool takes no builtins for it.

The rest of `tests/context.rs` has no other program to be held to. For every game: a builtin added, called, listed,
decompiled and compiled again to the same bytes; ids given, picked, too high and used up; names that can't be added; one
removed and put back; every name of every kind to its id and back; the hashed games' names, stand-ins in a decompile till
they are learned; what no table names; each kind of include; the place of each instruction; many threads on one
context; the deepest script on a small stack; and the workspace's view of all of it. The hashes of mwiii and black ops
are held to numbers acts' own header gave when compiled (`src/jup/hash.rs`).

## The c library

- `cargo test --workspace` calls the functions from rust as c does (`capi/src/tests.rs`), and holds the header to them
  by name, count of arguments and the order of each struct's fields. It also sees that `plain.c` calls every function
  and [every call](c.md#every-call) names every function and constant. `capi/tests/linked.rs` calls them as another
  crate that depends on it.
- `cargo test -p cinnabar-c -- --ignored` holds the header to cbindgen's own output (cbindgen 0.29.4 on the path) and
  builds `capi/tests` with cmake: `plain.c` calls every function from c, and `wrapped.cpp` goes through the c++ header
  for every game, from threads, with readers that throw. The object and the fastfile they read are the ones the tests
  of `src/objects/tests.rs` and `tests/command.rs` build; `CINNABAR_BLESS_CAPI=1` writes them again.
- `python tools/embed.py <empty folder>` clones the last commit into the folder and builds and runs those tests and the
  examples in each way of [this table](c.md#what-links-with-what): 18 builds. It wants visual studio with clang, ninja,
  mingw's gcc and premake 5 on the path, and rust's targets for them.
- The tests in rust were run under miri, which found nothing. That was before a call's stack was [a
  fiber's](api.md#threads-and-the-stack).

## mwiii

cinnabar is compared with acts itself ([mwiii](mwiii.md#checked-against-acts)). Every mwiii test script gives acts'
bytes, except the byte acts picks at random for `!` and what [the game reads another
way](mwiii.md#where-it-differs-from-acts). The black ops 6 tests keep acts' output:

- `tests/bo6.rs`: five scripts of `tests/corpus_bo6` and four of `tests/corpus_jup`, on both maps where acts compiles
  them, each the same bytes as the `.gscc` acts wrote beside it, and its decompile compiled back to them; what acts
  refuses (`!==`, `^=` on `bo6_v1`, a path call, `t"tag"`, a false or unknown `#static_assert`, `constexpr()` of a
  variable) refused; each map named by its own listing. `directives.gsc` holds acts' newer preprocessor and grammar:
  `#insert` text, a nested `#else`, `#static_assert`, `constexpr()` and the black ops 6 defines.
- `tests/bo7.rs`: three scripts of `tests/corpus_bo7`, four of `tests/corpus_bo6` and three of `tests/corpus_jup`, each
  the same bytes as the `.gscc` acts wrote for black ops 7, and its decompile compiled back to them; one script with
  `-D` defines; what acts refuses (`!==`, a path call, `waittill` as a value or with no caller, `endon` with no event)
  refused; the opcodes acts has no name for compiled and read back as they were written.
- `tests/t9.rs`: three scripts of `tests/corpus_t9`, one of them a `.csc`, against the objects acts made of them, both ways:
  compiled to the same bytes, and decompiled to text that compiles to the same code. The objects are from an acts built
  with its `Rand` returning 0, as acts picks its opcodes at random: `acts gscc -g cw --name scripts/cinnabar/<file> -o
  <name> <file>`, with `--name-client` in place of `--name` for the `.csc`.
- `tests/mw4.rs`: the same scripts as `tests/bo7.rs` and one of `tests/corpus_mw4`, a number at each size, for the
  three versions of modern warfare 4, each the same bytes as acts' `.gscc` in `tests/corpus_mw4` and its decompile compiled
  back to them; what its maps lack refused; each version told by its names and its magic.
- `tests/jup.rs` holds `tests/corpus_jup_sp`, a script for mwiii's campaign, to the `.gscc` acts wrote beside it, with
  the file namespace, the place of a thread call's param count and the checksums as the game has them.
- `tests/mwiii.rs` holds what the game's own scripts have and acts' output has not: a thread call's param count behind
  the offset, [the file a script is](mwiii.md#the-file-a-script-is) by its name, all 64 bits of a `#"x"`, and [a case
  table](mwiii.md#switches) with its types and its numbers in 64 bits. It also holds that a decompile with developer
  blocks, and labels beside them, compiles as a release build, and that a script's `"0"` is not taken for the checksum.
- `a_folder_of_scripts_is_acts_own` in `tests/bo7.rs` is ignored by default. It does the same for each `x.gsc` with
  acts' `x.gscc` beside it in the folder `CINNABAR_BO7_SCRIPTS` names. Use it for scripts that can not be kept here.

To make a fixture again, compile with acts beside the script:
`acts gscc -g bo6 -p <bo6 or bo6_v1> --name custom_scripts/<file> -o <name>.<map> <file>`. For black ops 7 use an acts
with the [local set fold](mwiii.md#the-local-set-fold), `18fb00a7` or later:
`acts gscc -g bo7 -p bo7 --name custom_scripts/<file> -o <name>.bo7 <file>`. For modern warfare 4 it is
`acts gscc -g <mw4 or mw4_1b> --name custom_scripts/<file> -o <name>.<mw4 or mw4_1b> <file>`, and `-g bo7 -p mw4` for
`mw4_1a`, with acts at `e2ce4559` or later, again until the opcodes acts picks at random are cinnabar's. For the campaign it is
`acts gscc -g mwiiia --name custom_scripts/<file> -o <name>.mwiii_sp <file>`, again until each opcode acts picks at
random is [cinnabar's](mwiii.md#where-it-differs-from-acts).

The games' own scripts are not in the repo. All 3,083 of mwiii's multiplayer, 1,788 of its campaign and 4,680 of black
ops 7 decompile and compile again, as a developer and as a release build (2026-12-26). A release build of a decompile has
the functions of the game's script without what stands in its developer blocks, and lays out an `else`, a `break` or a
`continue` another way in 67 of about 232,000 of them. The dev calls stay, `println( a );` and the like: a block with
nothing but one is written as the call, and a compile puts the block around it in every build, as acts does. A reader
apart from cinnabar's own went over both files of each developer build:

- the file namespace is the game's in every script, and every thread call of mwiii has its param count where the game
  has it;
- no `#"x"`, `%"x"` or `t"x"` of mwiii's is lost or changed;
- with a `#text` case put into every switch, so that each compiles to a table, the tables have the game's own rows,
  types and order of code: 2,826 of 2,827, 2,089 of 2,090 and 3,516 of 3,518. The four others are in code nothing can
  reach, which a compile leaves out.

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
  `CINNABAR_BLESS_JUP=1` rewrites it after a change meant to move it (last for the thread calls, file namespaces and
  hashes of `tests/mwiii.rs`);
- mistakes at their place, and `check` on 2000 mutations of the corpus, never
  panicking and always quick;
- `tests/jup_decompile.rs`: every mwiii corpus script compiled, decompiled and compiled again, dev and prod: 16
  round trips, every one the same bytes, checksum included; eight scripts of one shape each read back as written and
  compiled back to their bytes; functions with awkward loops, switches and arrays read back word for word, for mwiii,
  its campaign and black ops 6 and 7; a damaged `.gscc`, a byte changed at a time, decompiled in words or not at all,
  never a panic, and soon;
- learned names never change a byte: the corpus decompiled with its own names and without, for mwiii, its campaign, both
  maps of black ops 6 and black ops 7, compiles to the same `.gscc` (`tests/context.rs`);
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
