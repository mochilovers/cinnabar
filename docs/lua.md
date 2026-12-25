# Compiled lua

`cinnabar::luac` turns a compiled lua chunk from the games into a listing. It shows the header, each function with its
parameters, upvalues and constants, each instruction by name with its operands and the constants they refer to, and
the nested functions. It is a port of acts' lua tools (`src/core/acts/tools/lua/`). Where acts doesn't cover
something, it follows each format's own public source.

| kind | starts with | games, according to acts' data | read using |
| --- | --- | --- | --- |
| havok script | `\x1bLua`, 5.1, format 14 | black ops 3 and 4 | acts' `lua.cpp` and its opcode map, plus hksc's layout and operand modes (mit) |
| havok script | `\x1bLua`, 5.1, format 13 | black ops ii | the same, with hksc's numbering for it (no shifts or bitwise ops) |
| luajit | `\x1bLJ`, version 2 | cold war, modern warfare iii | acts' `lua_jit.cpp` for the header and luajit's `lj_bcread.c` for the prototypes (mit) |

- Havok script instructions are listed the way acts lists them. Operands are read by hksc's modes (`r` for registers,
  `k` for constants, jumps shown by where they land, `CLOSURE` by the function it makes, `SETLIST` by batch). All
  constant kinds are read, and `xhash` is written the way acts writes it. Structures after the main function are read
  when the build byte says they are there. Big endian is used when the header says so.
- Luajit functions are listed in the order the dump stores them, children first. They are named by where they are
  (`main`, `main.0`, `main.1.0`), and instruction lines match luajit's `jit/bc.lua`. With debug info you also get line
  numbers and the names of parameters and upvalues.
- `luac::size` reads a chunk to its end and returns its length, so you can cut it out of a larger buffer.
- A chunk that is cut short, or has a count past its end, returns an error and never panics. A zlib-packed chunk also
  returns an error, so inflate it first. acts has no lua decompiler, so cinnabar has none either.

| acts | cinnabar |
| --- | --- |
| uses black ops 3's opcode map for every format | reads format 13 with hksc's numbering for black ops ii |
| always reads the debug word and the next word as two u32 | follows hksc's call of duty loader, where 0 means no hash, 1 means a hash and anything else is an error |
| doesn't read structures after the main function | reads them when the build byte's structures bit is set |
| reads only the luajit header | reads and lists every prototype, including big endian |
