# Decompiler

## Contents

- [iw8, iw9 and s4](#iw8-iw9-and-s4)
- [Older games](#older-games)
- [Modern warfare iii](#modern-warfare-iii)
- [Names of the hashed games](#names-of-the-hashed-games)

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
| locals | `var_<slot>`, or on iw9 `_id_<hash>` with sixteen hex digits, or the name where the context [learned](#names-of-the-hashed-games) it |
| functions, fields, iw9's scripts | their names. iw9 does the same as for locals, and an `_id_<hash>` compiles back to its hash |
| calls to other scripts | the full `path::f()`, so no `#include` is needed |
| builtins neither the tables nor the [context](api.md#builtins-of-your-own) name | `_func_XXXX`, `_meth_XXXX`, or on iw9 `_func_<hash>`, `_meth_<hash>` |
| `#using_animtree` | placed before the first function whose animation uses the tree |
| developer blocks | written inline. The bytes don't mark `/# #/`, and plain code compiles the same in a developer build |
| constants, `#define`, `#include`, comments | gone, since compiling removes them |
| `x += y`, `-x` | `x = x + y`, `0 - x`, which give the same bytes |
| `::name` of a method where a function has that name too | `::_meth_XXXX`, since `::name` would be the function |

Every test script compiles, decompiles and recompiles to the same bytecode and stack for iw8, iw8_120, iw9 and s4 in
both builds (`tests/decompile.rs`). The devmap can differ because lines move.

cinnabar keeps gsc-tool's output wherever it compiles back to the same script. Where it doesn't, cinnabar writes
something that does:

| gsc-tool | cinnabar |
| --- | --- |
| a string's newline, tab or return escaped, then every backslash doubled | each escaped once |
| only a binary inside a binary gets parens, so `(a ? b : c) * 2` comes back as `a ? b : c * 2` | a ternary under a binary, a `!` or `~`, or another ternary's test keeps its parens |
| an array or another literal before a subscript or a call written bare, `[ a, b ][1]`, `[ a, b ] thread f();` and `9 f();`, which no grammar takes | `( [ a, b ] )[1]`, as for the [older games](#older-games) |
| a vector built at run time from constants comes back as a literal vector | `( ( 5 ), 1, 2 )`, built at run time again |
| an if/else that ends a loop comes back as `if { ...; continue; }` and the else after it, moving the else's locals into the loop | an if/else when its locals show it |
| an if ending a case takes in the empty cases that end the switch | they stay cases |
| a `while` that starts a case, after an assignment ending the case before, comes back as a `for` and the case is lost | a while |
| an empty loop inside an if reads as a do and runs off its list | an empty loop |
| an empty if that ends a function comes back as `if (x) return;` | `if (x) {}` |
| a negative case comes back as the unsigned number its table holds | the int it is |
| an encrypted tree name of no length, `_encstr_B40101`, which the game writes for an animation of the same tree as the one before, comes back as a tree of its own | no second `#using_animtree` |
| a local made in front of a new array, or in a `waittill` in front of others, is lost, and so are the locals of a switch left by a `break` inside an `if` or by its last case with no `break`. After them another local's name is written, or `__asm_var_access( 2 )` | each read has the name of the local it reads. The [older games](#older-games) had this too |
| labels hold 16 bits of an instruction's index, so a script past 64 kb of bytecode fails | 32 bits |
| a script's own function named like a builtin keeps that name, which no compiler takes | written by its id, `_id_1276A`, and so are the calls to it |
| malformed bytes run off a list or the stack | an error starting with `decompiler`, never a panic |

Some things can't be recovered. These are floats past six significant digits (the disassembler writes `%g`, like
gsc-tool), a `default:` written before a `case` with the same label (the table always lists default last), and an empty
last `if (a) {} else {}`, which reads as `if (a) return; return;`. `a && (!b)` comes back as `a && !b`, which is the
same opcode.

## Older games

For iw5, iw6, iw7, s1, s2, h1 and h2 this is gsc-tool's `main` branch decompiler, matching the compiler those games
use. It has main's rules for an if at the end of a function or loop, `for (;;)` with its step, a statement after a
`return`, `default:` and its case's locals, and main's printer, which only adds parens where main's grammar needs
them. The output matches main's `source::dump`. Where main's output doesn't compile back to the same script, cinnabar
writes something that does:

| gsc-tool main | cinnabar |
| --- | --- |
| a literal before a subscript, a field or a call written bare, `64[0]` and `[] f()`, which main's grammar refuses | `( 64 )[0]`, `( [] ) f()` |
| a subscript that starts with a bracket written bare, `a[[[ b ]]()]`, which main's grammar reads as a pointer call on `a` | `a[( [[ b ]]() )]` |
| a negative integer case as the 24 bits its table holds, `case 16777211:`, which main's compile sorts as a large case | `case -5:`, back in its place |
| `GetInteger` of a value a shorter opcode holds (an octal or out-of-range literal) as that value, which compiles to the shorter opcode | the value past 32 bits, `4295000064`, which compiles back to `GetInteger` with the same low 32 bits |

Every script in `tests/corpus` and `tests/older` that main can compile also survives compile, decompile and recompile
for every older game in both builds (`tests/decompile.rs`). The games' own scripts from gsc-tool's tests were checked
the same way. They are not in the repo.

| game | scripts | listing as main's | source as main's | back to its bytes | main's own |
| --- | --- | --- | --- | --- | --- |
| iw5 | 1273 | 1273 | 1197 | 1096 | 1065 |
| iw6 | 621 | 621 | 561 | 464 | 439 |
| h1 | 1122 | 1122 | 1066 | 973 | 951 |

All of them decompile, and all the output recompiles except one h1 script that assigns to a call, which main also
rejects. Where a script doesn't come back to the same bytes, main's doesn't either. The game's own compiler laid it
out differently, usually in switch case order, which changes local slots and jump targets.

## Modern warfare iii

`decompile(&compiled, Game::Jup)` turns a `.gscc` into source in acts' "treyarch" format. It has a comment header (name,
size, magic, crc), the `#using`s, the script's own path as [`#file`](mwiii.md#the-file-a-script-is), and each function
under its `#namespace` with acts' function comments (namespace, params and flags, checksum, offset, size). A script
holds its names only as hashes. Those cinnabar [knows](#names-of-the-hashed-games) are written by name, and the others
like acts writes unknown names (`var_1a2b`, `function_…`, `namespace_…`, `script_…`, `#"hash_…"`). Both compile back to
the same hash.

The decompiler is a port of acts' (`tools/gsc/decompiler/`), in `src/acts/`. It runs each function's stack like
`ASMContext`, then applies acts' block passes (default params, dev blocks, switches, foreach, loops, `for`, ifs, bool
returns) and its printer. It doesn't read bytes itself. Each vm's reader gives it opcode names, operands and names, so
mwiii and the black ops objects share it.

When cinnabar compiles the output again, it produces the same `.gscc` including the checksum, as long as the search
below finds the original function order. Two things written for a release build change the bytes and not what the script
does: a developer block inside another is left out, and a variable that only a developer block sets gets a line that says
it is undefined, both in the second table.

| the bytes keep | the decompile writes |
| --- | --- |
| every table in the order acts walks its unordered maps (`order.rs`), which follows where the source first used each name | the functions in an order whose compile walks every table the same, searched for against a model of acts' maps |
| includes in `std::set` order of their paths | `script_<hex>` names, zero padded where the hashes alone would sort another way, with the path after them as a comment. Calls into them have the path |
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
| a loop whose last statement steps its variable is a `for`, even where an `if` jumps past that step, or past the start value in front of the loop | a `while` there, since a `for` always steps and always starts |
| acts' own switch (comparisons on a temporary) left as jumps | read back as a switch |
| a text case of the game's own switches is written as a hash, `case #"hash_..."`, which never matches it | the text, or [`case #text"hash_..."`](mwiii.md#switches) where nobody knows it |
| the last case of a table is the `default` where its value looks like one, a lone `case 0:` too | the one the table says is the default |
| a developer block inside another is written as one, and a release build ends the outer block at the first `#/` | only the outer one, since what is in it is developer code anyway |
| the file namespace is left out | `#file` |
| an array's key is left out wherever it is the value's place in the list, `[ 5:a, b ]` for keys 5 and 1, though its compiler counts from the first value without one | left out only while every key so far is its value's place |
| operands printed by acts' ranks | a right operand of the same rank in parentheses, a float with every digit it needs |
| each opcode read saves the stack there (`PushLocation`) | saved only where a jump lands: a place read is not read again |
| a method call something is read from, `self f()[ 0 ]`, which its grammar refuses | in parentheses, `( self f() )[ 0 ]` |
| `if ( !isdefined( a ) ) a = b;` at the start is the default `a = b`, whichever parameters `b` names | an `if` where `b` stands after `a`, since a default can't read what comes later |
| a variable read before anything sets it is written as it stands, which its compiler refuses | `name = undefined;` at the start of the function, for mwiii and black ops 6 and 7. The same where only a developer block sets it, and something outside of one reads it |
| a `foreach` of the game's own names its key `__k0` and clears it and the array after the loop | no key where nothing reads it, and no clearing |
| `<error pop>` for a value the bytes never push | `undefined /* no value in the file */` |

The game's scripts read variables that only a developer block sets. A release build leaves the block out, so nothing sets
them there, and the game reads such a variable as undefined. `name = undefined;` says the same. In a script written by
hand it stays an error in a release build, `unknown variable`, as in acts, because there it is most likely a mistake. A
developer block inside another stays one too: the preprocessor drops everything up to the first `#/`, and the second
`#/` is left over.

An encrypted string of the game stands as `"_encstr_<hex>"`, its bytes in hex, and compiles back to those bytes. Those
of iw8 are decrypted, as gsc-tool's `main` does it, so they stand as their text and compile to a plain string, not to
the game's bytes. One stays in hex where no routine fits it, where its text could not be compiled again, or where it is
the name of a function, a field, an animation or a script and the text is no such name. iw8_120 and s4 keep the hex,
since nothing here says their routines are the same.

A byte that is no utf-8 keeps its value in the files the command line writes, so a decompile saved to a file compiles to
the same strings.

## Names of the hashed games

iw9, mwiii and the black ops scripts have no names in them, only hashes, and cinnabar ships no list of names. A decompile
writes a stand-in for each, and a compile reads it back as that hash:

| game | what | stand-in |
| --- | --- | --- |
| iw9 | functions, fields, variables, scripts | `_id_<hash>`, with sixteen hex digits |
| iw9 | builtins | their names, from its table, else `_func_<hash>`, `_meth_<hash>` |
| mwiii, black ops | functions, the game's own too | `function_<hash>` |
| mwiii, black ops | fields, variables | `var_<hash>` |
| mwiii, black ops | namespaces, scripts | `namespace_<hash>`, `script_<hash>` |
| mwiii, black ops | `#"x"`, `@"x"`, `%"x"`, `t"x"` | `#"hash_<hash>"` and the like |
| mwiii, black ops 6 and 7 | [the text of a `case`](mwiii.md#switches) that is not in the file | `#text"hash_<hash>"` |

A [context](api.md#names) that `learn`ed names, or was given them by `add`, writes those instead. So does `--names` on the
[command line](api.md#command-line).

The names change nothing in the bytes. The games' own scripts, 15,695 of iw9, mwiii and black ops 6 and 7, gave the same
bytes decompiled with 239,000 names as with none (2026-12-26), but for a switch on texts: with all of them known it
compiles to comparisons, else to a table. A devmap can differ too, since a name moves what stands after it on its line.

A name that is a stand-in itself, `script_face`, is read as the hash `0xface`. A decompile leaves it as `var_…`, which
compiles back. acts reads one like `script_noteworthy` that way too ([mwiii](mwiii.md#where-it-differs-from-acts)).
