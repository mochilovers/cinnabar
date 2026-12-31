# Black ops objects

`cinnabar::objects` lists and decompiles the compiled gsc of black ops 3, black ops 4 and cold war. It reads them the
way acts' object handlers do (`vm/gsc_vm_t7.hpp`, `gsc_vm_t8.hpp`, `gsc_vm_t9.hpp` and the structs of `data/`). That
covers the header, includes, exports, imports and their call sites, strings, globals, anim trees and each export's
code, using the opcode map of that vm. An import's flags choose the call's opcode. Opcodes are one byte or two,
aligned the way the vm aligns them. `listing` gives each function's opcodes with the tables resolved. `decompile`
uses the mwiii decompiler. Cold war's vm 0x38 is also compiled, as the game `t9`: see [below](#cold-war-compiled).

| vm | game | header | opcodes, from acts |
| --- | --- | --- | --- |
| 0x1a, 0x1c | black ops 3 | `T7GSCOBJ`, two byte opcodes | `gsc_opcodes_t7_1a.hpp`, `_1c`, pc |
| 0x1b | black ops 3 | `T7GSCOBJ`, one byte opcodes | `gsc_opcodes_t7_1b.hpp`, pc |
| 0x31 | black ops 4 | `T831GSCOBJ`, names as text, 32 bit hashes | `gsc_opcodes_t8_31.hpp`, playstation, the only map acts has |
| 0x34, 0x36 | black ops 4 | `T8GSCOBJ` | `gsc_opcodes_t8_34.hpp`, `_36`, pc |
| 0x35 | black ops 4 | `T8GSCOBJ` | `gsc_opcodes_t8_35.hpp`, pc. It has only 18 opcodes, so the header and tables are read and a function using any other opcode gives an error |
| 0x37 | cold war | `T937GSCOBJ`, black ops 4's flags | `gsc_opcodes_t9_37.hpp`, pc |
| 0x38 | cold war | `T9GSCOBJ`, its own flags | `gsc_opcodes_t9_38.hpp`, pc |

> [!IMPORTANT]
> Every script of black ops 4 and cold war in a dump, 2633 for vm 0x36 and 2829 for 0x38, decompiles (2026-12-26). The
> other vms have not met a real script. Every reader is tested on objects written byte by byte from acts' structs
> (`src/objects/tests.rs`). Class calls, vtables, lazy links and dev blocks in black ops 3 and 4 code have no test there.

- A call's number of arguments is read from its import. The byte for it in the code is 0 until the game links the
  script, in all 168,966 calls of black ops 4's dump that take any. acts reads that byte, so it needs a script dumped
  from the running game.
- Black ops 4 and cold war encrypt their strings. cinnabar doesn't decrypt them (acts' `decryptutils` is not ported)
  and shows their bytes, like `"_encstr_8513A74299"`, the way `iw::disassembler` does. A plain string that acts compiled
  for cold war has a header of three bytes, `8b`, its length and one, and `00`, which is left out.
- Hashes are written the way acts writes them, or with the names a context [learned](api.md#names). No name list is
  shipped. A hash here has 32 bits, so give it names of these games alone: another game's can fit by chance.
- Dev string text is stored in the script's debug file. Without one, you get `"<dev string:x1a2b>"`, or the string's
  number, `"<dev string:3>"`, where the script has no offset for it, as in what acts compiles.
- Black ops 2 is not read (acts maps 12 xbox opcodes for it). The console maps are not read either, except 0x31's.

## Cold war, compiled

`cinnabar compile x.gsc -g t9` and `cinnabar gscc -g t9` write the object acts writes with `gscc -g cw`. A `.csc`
defines `_CSC` in place of `_GSC` and `gscc` writes it as `.cscc`, as acts does. `src/jup/t9.rs` writes the object, and
the language is [the one acts reads](mwiii.md#acts-language).

What cold war has that mwiii doesn't: `*` and `&` parameters, `&a` for a local, `@ns<path>::f`, `class`, `new`,
`compiler::`, `event_handler`, `...`, `===`, a `foreach` on an iterator, vectors of 0, 1 and -1 in one byte, and opcodes
of two bytes. What it lacks: `builtin::`, `@"dvar"`, `%"asset"`, `t"x"` and vectors of any size but three.

- An opcode has up to a few hundred numbers in this vm, all with the same meaning. acts picks one at random for each
  use, so two runs of acts never give the same file. cinnabar takes the first of acts' list.
- acts registers a class and refuses its methods and most of what it can hold, "Class not yet fully implemented".
  cinnabar does the same.
- acts reads the `var_`, `function_` and `script_` names loosely, which gives `ent.script_noteworthy` the hash 0.
  cinnabar gives it [the hash of its name](mwiii.md#where-it-differs-from-acts), as it does for each of acts' games.
- acts' decompile writes a class whose name it doesn't know as `class_<hash>`, which its compiler takes for a name and
  hashes again. cinnabar compiles that the same way and writes `var_<hash>`, which both read as the hash.
- `pixbeginevent( "name" )` takes a plain string as well as a hash. acts refuses it.

Compared on the 1,900 scripts of a cold war source dump (2026-12-31), against acts built to take the first opcode of
its list in place of a random one. acts compiles 1,692 of them and refuses 208. Of the 1,692, 1,438 are the same bytes.
The other 254 each use a name that acts reads loosely, and with acts' reading put into cinnabar for the test, all 1,692
are the same bytes. cinnabar compiles 5 of the 208: three that acts refuses over two such names becoming one, and two
with `pixbeginevent( "name" )`.

All 1,692 objects acts made decompile, and 1,691 compile again: 1,649 with the same code in every function (559 of
them the same bytes, the others with their tables in another order) and 42 with a function that differs. The one
refused has three parameters that acts gave the hash 0. What differs is a dev block inside another one, code behind a
`return`, a default value that reads a later parameter, and names acts read loosely.

> [!NOTE]
> cinnabar's output for cold war has not been run in the game (2026-12-31).

## Debug files

A black ops 3 script, or a black ops 4 one of vm 0x31, can come with treyarch's debug file (a `.gdb` beside it). It is
read the way acts reads it (`gsc_gdb.hpp`, `vm/gdb_t78.hpp`). `objects::lines` gives each function its source lines,
and `listing_with` and `decompile_with` fill in the dev string text. The file starts with `\x80GDB\r\n\0` and a version
byte (0x12 for vm 0x1a and 0x1b, 0x13 for 0x1c, 0x21 for 0x31). A debug file with a different checksum from the script
is refused, as in acts. The names in it are listed but never used to name hashes.
