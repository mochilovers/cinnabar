# Decompiler

> compiled iw5 to iw9, s1, s2, s4, h1, h2 and mwiii scripts written back as gsc that compiles to the same bytes

## Contents

- [iw8, iw9 and s4](#iw8-iw9-and-s4)
- [Older games](#older-games)
- [Modern warfare iii](#modern-warfare-iii)

Every decompile opens with `// decompiled by cinnabar https://github.com/mochilovers/cinnabar`, as gsc-tool's opens
with its own line. A compile drops it with the other comments.

## iw8, iw9 and s4

`decompile` is gsc-tool's decompiler, `old_code` branch: the bytes disassembled, each function's instructions run
on a stack into statements and jumps, the jumps folded back into loops, switches, ifs, breaks and continues, tuples
gathered up, then the locals named. It writes what gsc-tool's `source::dump` writes: four spaces a level, a space
inside every paren and bracket, a blank line around each if, loop and switch, a block of one plain statement
without its braces.

| what | how it comes back |
| --- | --- |
| locals | `var_<slot>`, iw9 `_id_<hash>`, sixteen hex digits |
| functions, fields | their names; iw9 `_id_<hash>`, which compiles back to the same hash |
| calls to other scripts | `path::f()` in full, so no `#include` is needed |
| builtins the tables don't name | `_func_XXXX`, `_meth_XXXX`; iw9 `_func_<hash>` |
| `#using_animtree` | before the function whose animation first names the tree |
| developer blocks | inline: the bytes keep no mark of `/# #/`, and plain code compiles to the same bytes in a developer build |
| constants, `#define`, `#include`, comments | gone, as the compile left them |
| `x += y`, `-x` | `x = x + y`, `0 - x`, the same bytes |

Every corpus script, for iw8, iw9 and s4 and both builds, compiles, decompiles and compiles again to the same
bytecode and stack (`tests/decompile.rs`); the devmap may differ, since lines move. One exception is named there:
iw9 hashes a builtin's name as text, and gsc-tool's `hash_id` reads only `_id_`, so a builtin iw9's table doesn't
name (`_func_08F` in `ids.gsc`) comes back as `_func_<hash>`, which compiles to the hash of those words. All else
in that script must still match.

gsc-tool's output is kept wherever it reads back as the same script; where it doesn't, cinnabar writes what does:

| gsc-tool | cinnabar |
| --- | --- |
| a string's newline, tab or return escaped, then every backslash doubled | each escaped once |
| only a binary inside a binary gets parens, so `(a ? b : c) * 2` comes back as `a ? b : c * 2` | a ternary under a binary, a `!` or `~`, or another ternary's test keeps its parens |
| a vector built at run time from constants comes back as a literal vector | `( ( 5 ), 1, 2 )`, built at run time again |
| an if/else that ends a loop comes back as `if { ...; continue; }` and the else after it, moving the else's locals into the loop | an if/else when its locals show it |
| an if ending a case takes in the empty cases that end the switch | they stay cases |
| a `while` that starts a case, after an assignment ending the case before, comes back as a `for` and the case is lost | a while |
| an empty loop inside an if reads as a do and runs off its list | an empty loop |
| an empty if that ends a function comes back as `if (x) return;` | `if (x) {}` |
| a negative iw9 case comes back as the unsigned number its table holds | the int it is |
| labels hold 16 bits of an instruction's index, so a script past 64 kb of bytecode fails | 32 bits |
| malformed bytes run off a list or the stack | `decompiler: ...` words, never a panic |

Where it can't come back: an iw9 builtin its table doesn't name (above); a float past six significant digits (the
disassembler writes `%g`, as gsc-tool's does); a `default:` written before a `case` sharing its label, since the
table lists the default last; an empty last `if (a) {} else {}`, which reads as `if (a) return; return;`; what the
compiler itself compiles wrong, gsc-tool's bug kept for its bytes (`RemoveLocalVariables 255` after one switch
shape); `a && (!b)`, which reads back as `a && !b`, one opcode.

## Older games

For iw5, iw6, iw7, s1, s2, h1 and h2, `decompile` is gsc-tool's decompiler of its `main` branch, the one those games
compile with: its rules for an if that ends a function or a loop, `for (;;)` with its step, a statement after a
`return`, a `default:` and the locals of its case, and its printer, whose parens wrap only what main's grammar needs
them round. It writes what main's `source::dump` writes, and keeps main's words wherever they read back as the same
script; where they do not, it writes what does:

| gsc-tool main | cinnabar |
| --- | --- |
| a literal before a subscript, a field or a call written bare, `64[0]` and `[] f()`, which main's grammar refuses | `( 64 )[0]`, `( [] ) f()` |
| a negative integer case as the 24 bits its table holds, `case 16777211:`, which main's compile sorts as a large case | `case -5:`, back in its place |
| `GetInteger` of a value a shorter opcode holds (an octal or out-of-range literal) as that value, which compiles to the shorter opcode | the value past 32 bits, `4295000064`, which compiles back to `GetInteger` with the same low 32 bits |

Every script of `tests/corpus` and `tests/older` that main compiles, for every older game and both builds, compiles,
decompiles and compiles again to the same bytecode and stack (`tests/decompile.rs`). The games' own compiled scripts, the ones
gsc-tool's tests keep, were read the same way, and are not in the repo:

| game | scripts | listing as main's | source as main's | back to its bytes | main's own |
| --- | --- | --- | --- | --- | --- |
| iw5 | 1273 | 1273 | 1197 | 1095 | 1065 |
| iw6 | 621 | 621 | 561 | 457 | 439 |
| h1 | 1122 | 1122 | 1066 | 968 | 951 |

Each decompiles, and each source compiles again but one h1 script that assigns to a call, which main refuses too.
Where one does not come back to its bytes, main's does not either: the game's own compiler laid it out its own way,
mostly a switch's cases in another order, then the slot a local takes and where a jump lands.

## Modern warfare iii

`decompile(&compiled, Game::Jup)` writes a `.gscc` back as source in acts' own format, its "treyarch" formatter: a
comment header (name, size, magic, crc), the `#using`s, each function under its `#namespace` with acts' function
header as comments (namespace, params and flags, checksum, offset, size), then its body. A name the file keeps only
as a hash is written as acts writes one it can't name, `var_1a2b`, `function_…`, `namespace_…`, `script_…`,
`#"hash_…"`, and cinnabar's mwiii front end reads each back as that hash.

The decompiler is a port of acts' (`tools/gsc/decompiler/`): each function's stack run as `ASMContext` runs it,
acts' block passes (default params, dev blocks, switches, foreach, loops, `for`, ifs, bool returns) and its printer,
in `src/acts/`. It knows no bytes: each vm's reader hands it acts' opcode names, operands read and names looked up,
so mwiii and the black ops objects go through the same one.

Compiled again by cinnabar, the source gives the same `.gscc`, checksum and all, where the search below finds the
order the functions were written in:

| the bytes keep | the decompile writes |
| --- | --- |
| every table in the order acts walks its unordered maps (`order.rs`), which follows where the source first used each name | the functions in an order whose compile walks every table the same, searched for against a model of acts' maps |
| includes in `std::set` order of their paths | `script_<hex>` names, zero padded where the hashes alone would sort another way |
| autoexecs by their order | `autoexec(n)` where the written order alone wouldn't keep it |
| dev strings, whose text lives only in acts' debug file | stand-ins (`<dev string:n>`) whose hashes land where the lost texts' did |
| a call by a path known only by its hash | `namespace_<hex>\::f()`, read by the compiler as that namespace, with no include |
| acts' lowerings: foreach on `getfirstarraykey`, a switch as comparisons on a temporary, `??`, `?.`, `is false`, dev calls in dev blocks | what they were written from |
| every jump | an else, a `break` or a `continue` where one compiles back to it, else `goto` and a label |

> [!NOTE]
> The order search moves one function at a time against the model, the shortest moves first, within one bound
> of work for the whole decompile. It stops when a while has passed with no walk nearer, so a file no order fits
> is given up on soon, however big. Every corpus script round trips (9 functions at most). Of generated scripts
> (20 of each, 2026-12-14): without dev strings all but one at 20 functions or fewer, half at 24, 3 at 32; with
> dev strings 18 at 8 functions, 15 at 12, 12 at 16, 7 at 20, 4 at 24. Short, the source is the same program and compiles to the same length, its
> tables in another order. A real game's `.gscc` decompiles but does not round trip: its compiler orders tables its
> own way.
>
> A file no compile by acts could lay out is not searched: one without the checksum function acts adds, or whose
> export or string table holds one bucket's keys apart (`fittable`). Its functions keep the file's order, its dev
> strings their first stand-ins. A walk is measured without being laid out, each map found by a dense key and each
> run of references held as two running hashes (`Measure`), held to the whole walk by a test. Where a file has many
> dev strings over many buckets, what is left of the bound goes on the first stand-in's buckets alone. acts keys the
> checksum string by the default checksum's digits: `0`, and black ops 6's `795595338`. Of 452 scripts compiled for
> black ops 6, 419 find an order that lays out their tables as the file does (2026-12-14).

| acts | cinnabar |
| --- | --- |
| a jump to the function's `End` is a `return` | a jump stays a jump: an else, a break |
| a jump to the next opcode is dropped | kept: an empty else, a break at a case's end |
| loops, `for` and switches made wherever its passes find them | made only where they compile back to the same jumps, else a label and a `goto` |
| acts' own switch (comparisons on a temporary) left as jumps | read back as a switch |
| operands printed by acts' ranks | a right operand of the same rank in parentheses, a float with every digit it needs |
| each opcode read saves the stack there (`PushLocation`) | saved only where a jump lands: a place read is not read again |
