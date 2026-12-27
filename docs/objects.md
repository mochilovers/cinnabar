# Black ops objects

`cinnabar::objects` lists and decompiles the compiled gsc of black ops 3, black ops 4 and cold war. It reads them the
way acts' object handlers do (`vm/gsc_vm_t7.hpp`, `gsc_vm_t8.hpp`, `gsc_vm_t9.hpp` and the structs of `data/`). That
covers the header, includes, exports, imports and their call sites, strings, globals, anim trees and each export's
code, using the opcode map of that vm. An import's flags choose the call's opcode. Opcodes are one byte or two,
aligned the way the vm aligns them. `listing` gives each function's opcodes with the tables resolved. `decompile`
uses the mwiii decompiler.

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
> (`src/objects/tests.rs`). Class calls, vtables, lazy links and dev blocks in black ops code have no test there.

- A call's number of arguments is read from its import. The byte for it in the code is 0 until the game links the
  script, in all 168,966 calls of black ops 4's dump that take any. acts reads that byte, so it needs a script dumped
  from the running game.
- Black ops 4 and cold war encrypt their strings. cinnabar doesn't decrypt them (acts' `decryptutils` is not ported)
  and shows their bytes, like `"_encstr_8513A74299"`, the way `iw::disassembler` does. A plain string that acts compiled
  for cold war has a header of three bytes, `8b`, its length and one, and `00`, which is left out.
- Hashes are written the way acts writes them, or with the names a context [learned](api.md#names). No name list is
  shipped. A hash here has 32 bits, so give it names of these games alone: another game's can fit by chance.
- Dev string text is stored in the script's debug file. Without one, you get `"<dev string:x1a2b>"`.
- Black ops 2 is not read (acts maps 12 xbox opcodes for it). The console maps are not read either, except 0x31's.

## Debug files

A black ops 3 script, or a black ops 4 one of vm 0x31, can come with treyarch's debug file (a `.gdb` beside it). It is
read the way acts reads it (`gsc_gdb.hpp`, `vm/gdb_t78.hpp`). `objects::lines` gives each function its source lines,
and `listing_with` and `decompile_with` fill in the dev string text. The file starts with `\x80GDB\r\n\0` and a version
byte (0x12 for vm 0x1a and 0x1b, 0x13 for 0x1c, 0x21 for 0x31). A debug file with a different checksum from the script
is refused, as in acts. The names in it are listed but never used to name hashes.
