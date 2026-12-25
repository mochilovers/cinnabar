# Black ops objects

> the compiled gsc of black ops 3, black ops 4 and cold war listed and decompiled, read as acts reads it

`cinnabar::objects` reads the compiled gsc of black ops 3, black ops 4 and cold war as acts' object handlers read it
(`vm/gsc_vm_t7.hpp`, `gsc_vm_t8.hpp`, `gsc_vm_t9.hpp`, the structs of `data/`): the header, includes, exports,
imports and the call sites they link (the import's flags choose the call's opcode), strings, globals, anim trees,
then each export's code by that vm's opcode map, aligned as the vm aligns, opcodes of one byte or two. `listing`
gives each function's opcodes with the tables resolved; `decompile` goes through mwiii's decompiler.

| vm | game | header | opcodes, from acts |
| --- | --- | --- | --- |
| 0x1a, 0x1c | black ops 3 | `T7GSCOBJ`, two byte opcodes | `gsc_opcodes_t7_1a.hpp`, `_1c`, pc |
| 0x1b | black ops 3 | `T7GSCOBJ`, one byte opcodes | `gsc_opcodes_t7_1b.hpp`, pc |
| 0x31 | black ops 4 | `T831GSCOBJ`: names as text, 32 bit hashes | `gsc_opcodes_t8_31.hpp`, playstation, the only map acts has |
| 0x34, 0x36 | black ops 4 | `T8GSCOBJ` | `gsc_opcodes_t8_34.hpp`, `_36`, pc |
| 0x35 | black ops 4 | `T8GSCOBJ` | `gsc_opcodes_t8_35.hpp`, pc, 18 opcodes: header and tables, a function using another fails in words |
| 0x37 | cold war | `T937GSCOBJ`, black ops 4's flags | `gsc_opcodes_t9_37.hpp`, pc |
| 0x38 | cold war | `T9GSCOBJ`, flags of its own | `gsc_opcodes_t9_38.hpp`, pc |

> [!IMPORTANT]
> Not tried on a real black ops script yet: every reader is proved on objects written byte by byte from acts'
> structs (`src/objects/tests.rs`). Class calls, vtables, lazy links and dev
> blocks in black ops code have no fixture.

- **strings**: black ops 4 and cold war keep theirs encrypted. They are never decrypted: shown as their bytes,
  `"_encstr_8513A74299"`, as `iw::disassembler` writes one; acts' `decryptutils` is not ported.
- **hashes**: written as acts writes one it can't name; no name list is shipped.
- **dev strings**: their text lives in the script's debug file; without one, `"<dev string:x1a2b>"`.
- **not read**: black ops 2 (acts maps 12 xbox opcodes for it), the consoles' maps but 0x31's.

## Debug files

A black ops 3 script, or a black ops 4 one of vm 0x31, can come with treyarch's debug file (`.gdb` beside it), read
as acts reads one (`gsc_gdb.hpp`, `vm/gdb_t78.hpp`): `objects::lines` gives each function its source lines, and
`listing_with` and `decompile_with` give the dev strings their text. Its magic is `\x80GDB\r\n\0` and a version byte
(0x12 for vm 0x1a and 0x1b, 0x13 for 0x1c, 0x21 for 0x31); one whose checksum isn't the script's is refused, as acts
refuses it. The names it keeps are listed, never used to name hashes.
