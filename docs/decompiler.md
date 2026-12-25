# Decompiler

## Contents

- [iw8, iw9 and s4](#iw8-iw9-and-s4)
- [Older games](#older-games)
- [Modern warfare iii](#modern-warfare-iii)

The decompiler turns compiled iw5 to iw9, s1, s2, s4, h1, h2 and mwiii scripts back into gsc that compiles to the
same bytes. Every output starts with `// decompiled by cinnabar https://github.com/mochilovers/cinnabar`, like
gsc-tool adds its own line. Compiling drops it along with other comments.

## iw8, iw9 and s4

This is gsc-tool's `old_code` decompiler. It disassembles the bytes, runs each function's instructions on a stack to
get statements and jumps, folds the jumps back into loops, switches, ifs, breaks and continues, gathers tuples, and
names the locals. The output matches gsc-tool's `source::dump`, with four space indents, spaces inside every paren and
bracket, a blank line around each if, loop and switch, and no braces around a single plain statement.

| what | how it comes back |
| --- | --- |
| locals | `var_<slot>`, or on iw9 `_id_<hash>` with sixteen hex digits |
| functions, fields | their names, or on iw9 `_id_<hash>`, which compiles back to the same hash |
| calls to other scripts | the full `path::f()`, so no `#include` is needed |
| builtins the tables don't name | `_func_XXXX`, `_meth_XXXX`, or on iw9 `_func_<hash>` |
| `#using_animtree` | placed before the first function whose animation uses the tree |
| developer blocks | written inline. The bytes don't mark `/# #/`, and plain code compiles the same in a developer build |
| constants, `#define`, `#include`, comments | gone, since compiling removes them |
| `x += y`, `-x` | `x = x + y`, `0 - x`, which give the same bytes |

Every test script compiles, decompiles and recompiles to the same bytecode and stack for iw8, iw9 and s4 in both
builds (`tests/decompile.rs`). The devmap can differ because lines move. There is one exception. iw9 hashes builtin
names as text, and gsc-tool's `hash_id` only reads `_id_`, so a builtin missing from iw9's table (`_func_08F` in
`ids.gsc`) comes back as `_func_<hash>`, which compiles to a hash of that text. The rest of that script must still
match.

cinnabar keeps gsc-tool's output wherever it compiles back to the same script. Where it doesn't, cinnabar writes
something that does:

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
| malformed bytes run off a list or the stack | an error starting with `decompiler`, never a panic |

Some things can't be recovered. These are iw9 builtins missing from its table (above), floats past six significant
digits (the disassembler writes `%g`, like gsc-tool), a `default:` written before a `case` with the same label (the
table always lists default last), and an empty last `if (a) {} else {}`, which reads as `if (a) return; return;`.
cinnabar also keeps gsc-tool's compiler bugs to get the same bytes (`RemoveLocalVariables 255` after one switch
shape). `a && (!b)` comes back as `a && !b`, which is the same opcode.

## Older games

For iw5, iw6, iw7, s1, s2, h1 and h2 this is gsc-tool's `main` branch decompiler, matching the compiler those games
use. It has main's rules for an if at the end of a function or loop, `for (;;)` with its step, a statement after a
`return`, `default:` and its case's locals, and main's printer, which only adds parens where main's grammar needs
them. The output matches main's `source::dump`. Where main's output doesn't compile back to the same script, cinnabar
writes something that does:

| gsc-tool main | cinnabar |
| --- | --- |
| a literal before a subscript, a field or a call written bare, `64[0]` and `[] f()`, which main's grammar refuses | `( 64 )[0]`, `( [] ) f()` |
| a negative integer case as the 24 bits its table holds, `case 16777211:`, which main's compile sorts as a large case | `case -5:`, back in its place |
| `GetInteger` of a value a shorter opcode holds (an octal or out-of-range literal) as that value, which compiles to the shorter opcode | the value past 32 bits, `4295000064`, which compiles back to `GetInteger` with the same low 32 bits |

Every script in `tests/corpus` and `tests/older` that main can compile also survives compile, decompile and recompile
for every older game in both builds (`tests/decompile.rs`). The games' own scripts from gsc-tool's tests were checked
the same way. They are not in the repo.

| game | scripts | listing as main's | source as main's | back to its bytes | main's own |
| --- | --- | --- | --- | --- | --- |
| iw5 | 1273 | 1273 | 1197 | 1095 | 1065 |
| iw6 | 621 | 621 | 561 | 457 | 439 |
| h1 | 1122 | 1122 | 1066 | 968 | 951 |

All of them decompile, and all the output recompiles except one h1 script that assigns to a call, which main also
rejects. Where a script doesn't come back to the same bytes, main's doesn't either. The game's own compiler laid it
out differently, usually in switch case order, which changes local slots and jump targets.

## Modern warfare iii

`decompile(&compiled, Game::Jup)` turns a `.gscc` into source in acts' "treyarch" format. It has a comment header
(name, size, magic, crc), the `#using`s, and each function under its `#namespace` with acts' function comments
(namespace, params and flags, checksum, offset, size). Names stored only as hashes are written like acts writes unknown
names (`var_1a2b`, `function_…`, `namespace_…`, `script_…`, `#"hash_…"`), and cinnabar compiles each back to the same
hash.

The decompiler is a port of acts' (`tools/gsc/decompiler/`), in `src/acts/`. It runs each function's stack like
`ASMContext`, then applies acts' block passes (default params, dev blocks, switches, foreach, loops, `for`, ifs, bool
returns) and its printer. It doesn't read bytes itself. Each vm's reader gives it opcode names, operands and names, so
mwiii and the black ops objects share it.

When cinnabar compiles the output again, it produces the same `.gscc` including the checksum, as long as the search
below finds the original function order:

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
> The order search moves one function at a time and tries the smallest moves first, within a fixed amount of work per
> file. It gives up after a while with no improvement, so even a large file that can't be matched finishes quickly.
> Every test script round trips (up to 9 functions). On 20 generated scripts of each size (2026-12-14), without dev
> strings all but one matched at 20 functions or fewer, half at 24 and 3 at 32. With dev strings the results were 18 at
> 8 functions, 15 at 12, 12 at 16, 7 at 20 and 4 at 24. When it doesn't match, the output is still the same program and
> compiles to the same length, with tables in a different order. A real game's `.gscc` decompiles but won't round trip,
> because the game's compiler orders tables differently.
>
> cinnabar doesn't search for files acts couldn't have produced, such as ones without acts' checksum function or whose
> export or string table splits a bucket's keys (`fittable`). Their functions stay in file order and dev strings keep
> their first placeholders. To speed up the search, each attempt is measured without writing the file (`Measure`), and
> a test checks that this matches a full write. If a file has many dev strings across many buckets, the remaining work
> goes to the first placeholder's buckets only. acts keys the checksum string by the default checksum's digits (`0`, or
> `795595338` for black ops 6). Of 452 scripts compiled for black ops 6, 419 matched their original table layout
> (2026-12-14).

| acts | cinnabar |
| --- | --- |
| a jump to the function's `End` is a `return` | a jump stays a jump: an else, a break |
| a jump to the next opcode is dropped | kept: an empty else, a break at a case's end |
| loops, `for` and switches made wherever its passes find them | made only where they compile back to the same jumps, else a label and a `goto` |
| acts' own switch (comparisons on a temporary) left as jumps | read back as a switch |
| operands printed by acts' ranks | a right operand of the same rank in parentheses, a float with every digit it needs |
| each opcode read saves the stack there (`PushLocation`) | saved only where a jump lands: a place read is not read again |
