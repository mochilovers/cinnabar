# Compiled lua

> havok script and luajit chunks, as the games keep them, read into listings

`cinnabar::luac` reads a compiled lua chunk as the games keep it into a listing: its header, each function with
its parameters, upvalues and constants, its instructions by name with their operands and the constants they name,
and the functions nested in it. A port of acts' lua tools (`src/core/acts/tools/lua/`); where acts stops, each
format's own public source says the rest.

| kind | starts | games, as acts' data names them | read as |
| --- | --- | --- | --- |
| havok script | `\x1bLua`, 5.1, format 14 | black ops 3 and 4 | acts' `lua.cpp` and its opcode map; hksc's layout and operand modes (mit) |
| havok script | `\x1bLua`, 5.1, format 13 | black ops ii | the same, with hksc's numbering for it: no shifts or bitwise ops |
| luajit | `\x1bLJ`, version 2 | cold war, modern warfare iii | acts' `lua_jit.cpp` header; the prototypes from luajit's own `lj_bcread.c` (mit) |

- havok script: each instruction as acts lists it, its operands as hksc's modes read them (`r` registers, `k`
  constants, jumps by where they land, a `CLOSURE` by the function it makes, a `SETLIST` batch); constants of
  every kind, `xhash` as acts writes one; structures after the main function where the build byte says so; big
  endian where the header says so.
- luajit: functions in the order the dump lays them, children first, each named by where it sits (`main`,
  `main.0`, `main.1.0`), each instruction line as luajit's `jit/bc.lua` writes it; with debug info, lines and
  the names of parameters and upvalues.
- `luac::size` is how long a chunk is, read to its end, so a cut of it out of other bytes keeps that many.
- A chunk cut short, or a count past its end, is an Err, never a panic. A zlib-packed chunk is an Err: the caller
  inflates it. acts has no lua decompiler, so there is none here.

| acts | cinnabar |
| --- | --- |
| one opcode map, black ops 3's, whatever the format | format 13 read with hksc's numbering for black ops ii |
| the debug word and the word after it read as two u32 always | as hksc's call of duty loader: 0 no hash, 1 a hash, any other an error |
| structures after the main function not read | read where the build byte's structures bit is set |
| luajit: the header alone | every prototype read and listed, big endian too |
