# iw games

> gsc compiled to the bytecode of every game on gsc-tool's iw engines, byte for byte as gsc-tool makes it

## Contents

- [Games](#games)
- [Older games](#older-games)
- [The language](#the-language)
- [Where it differs from gsc-tool](#where-it-differs-from-gsc-tool)

cinnabar reads a gsc script and makes what a game loads: three buffers, the bytecode, the stack beside it (function
sizes and names, strings, far calls), and the devmap of each instruction's line and column. It is a line-for-line port
of [gsc-tool](https://github.com/xensik/gsc-tool) by xensik, from two of its branches, and gives the same bytes as each:

| games | gsc-tool branch | held to ([testing](testing.md)) |
| --- | --- | --- |
| iw5, iw6, iw7, s1, s2, h1, h2 | `main` at `1ce127f1`, each game's pc engine | `tests/golden_older.txt`: every script of `tests/corpus` and `tests/older`, every game, both builds |
| iw8, iw9, s4 | `old_code` | `tests/golden.txt`: every script of `tests/corpus`, every game, both builds |

## Games

| game | names | opcodes | builtin functions | builtin methods | canonical ids | calls |
| --- | --- | --- | --- | --- | --- | --- |
| modern warfare 3 | `iw5`, `mw3` | 153 | 455 | 781 | 31168 tokens | local and far, offsets shifted by 10 |
| ghosts | `iw6`, `ghosts` | 153 | 605 | 1066 | 38306 tokens | local and far, offsets shifted by 10 |
| advanced warfare | `s1`, `aw` | 154 | 735 | 1389 | 42942 tokens | local and far, offsets shifted by 10 |
| infinite warfare | `iw7`, `infinitewarfare` | 153 | 806 | 1483 | 23579 tokens, four bytes | local and far, offsets shifted by 9 |
| modern warfare remastered | `h1`, `mwr` | 154 | 778 | 1415 | 42947 tokens | local and far, offsets shifted by 10 |
| wwii | `s2`, `wwii`, `ww2` | 155 | 1000 | 1700 | 826 tokens | local and far, offsets shifted by 8 |
| modern warfare 2 campaign remastered | `h2`, `mw2cr` | 154 | 800 | 1491 | 42524 tokens | local and far, offsets shifted by 8 |
| modern warfare 2019 | `iw8`, `mw19` | 190 | 1065 | 2032 | 58048 tokens, four bytes | local and far, offsets shifted by 9 |
| modern warfare ii 2022 | `iw9`, `mw22` | 167 | 905 hashes | 1469 hashes | names hashed (fnv) | all far, builtins by hash |
| vanguard | `s4`, `vanguard` | 190 | 123 | 232 | 335 tokens, four bytes | local and far, offsets shifted by 8 |

A canonical id is two bytes where the row does not say four. iw5 writes a string's place in two bytes, every later
game in four. Modern warfare iii, a compiler of its own, is [its page](mwiii.md).

Everything gsc-tool's iw compiler compiles is compiled for each iw game: functions and
their parameters, locals created and removed as blocks meet, `if`/`else`, `while`, `do`,
`for`, `foreach` (iw9's with its own key temporary), `switch` on integers or strings,
`break`/`continue`/`return`, threads and childthreads, method calls, function pointers
and references (`::f`, `path::f`, `[[ f ]]()`, `call [[ f ]]()`), builtins with their
ids, `wait`, `waittill`, `waittillmatch`, `waittillframeend`, `waitframe`, `notify`,
`endon`, arrays, tuples (`[a, b] = f();`), vectors, all operators, `isdefined` and
`istrue`, animtrees (`#using_animtree`, `%anim`, `#animtree`), `&"istrings"`, deprecated
constants, `#include` far calls, developer blocks (`/# #/`), and the preprocessor
(`#define` with `#` and `##`, `#if`, `#ifdef`, `#elif`, `#undef`, `#inline` headers,
`__FILE__`, `__LINE__`, `__DATE__`, `__TIME__`).

> [!NOTE]
> s4's builtins are the ones nengine ships, and its table keeps `bbPrint` in capitals;
> names are lowercased before lookup, so that one can't be called, as in gsc-tool.

## Older games

iw5 to h2 follow gsc-tool's `main` branch, whose compiler does more than `old_code`'s. Each row was measured against
main's own output and against the games' real scripts:

| what | iw5 to h2, as `main` | iw8, iw9 and s4, as `old_code` |
| --- | --- | --- |
| an expression of literals and constants | worked out as it compiles: `X = 8 * 8;` then `a = X;` is `GetByte 64`, `2 * 3` is `GetByte 6`, `( X, -X, 1 / 4 )` is `GetVector 64 -64 0.25` | compiled as written |
| a switch's table | its integer cases highest first | the cases in the order written |
| the devmap | a dev build's alone, each place after its opcode | both builds' |
| a developer block (`/# #/`) | read in every build, so a mistake in one is a mistake in a prod build, and kept in a dev build alone | passed by in a prod build |
| `/$ $/` (s1, s2, h1, h2) | read as the game's `developer_script 2` and left out of every build | none |
| an integer literal | its opcode picked by its decimal reading, its value read as c's `strtoll` reads it, octal too, and cut to 32 bits: `0100000` is `GetInteger 32768`, a literal past 64 bits keeps its low 32 bits | `integer literal out of range` past 32 bits |
| a parameter named twice | the second set safely, as a local already made | `local variable 'a' not found` |
| a constant condition | any integer that reads nonzero, `while ( 4294967295 )` too | an integer that fits 32 bits |
| a far call's script | named bare | named with its `.gsc` (iw8 and s4) |
| a mistake | main's words at main's place: `expected ';', got 'f'`, a call's mistake at its name | bison's, a call's mistake at its first token |

An older game's client reads its scripts as source and compiles them itself. A compile here is the check and the
listing.

## The language

The iw parser takes exactly bison's language. Where bison settles a conflict by precedence
it settles it the same way: the dangling `else` binds near; `-` negates only a name, a
paren, a subscript or a field; two `[` standing straight before a whole expression that a
`]` follows are a pointer call's brackets, never an array's (so `[[1, 2]]` is an array
of an array and `[[a]]` must be called). Its syntax errors are bison's words, with what
was expected named when it is one to four things, at the token bison fails on.

For the older games it takes main's grammar: a subscript, a field and a method call follow a name, a call, a paren or
a vector; a literal takes none of them but a string's `.size`, so `( 64 )[0]` keeps its parens.

## Where it differs from gsc-tool

| gsc-tool | cinnabar |
| --- | --- |
| `old_code`: an integer or float too large dies with `stoi` | `integer literal out of range` (or float, hexadecimal, octal, binary) at the literal |
| `#if` and `#define` mistakes say `expected 48 found 43` | the kinds by name: `expected identifier found ]` |
| a mistake in a header gives the header's line | the `#inline` line, the header's place in the words |
| a missing include or an unknown builtin id has no place | the line that asked |
| a recursive header crashes | `recursive header inclusion` |
| `__DATE__` and `__TIME__` read the local clock | utc, with no libc to ask for a time zone |
| constants print a deprecation warning | nothing printed |
| none | input nested deeper than any script (2048 levels, an expression 1024 tall) is refused, as is a macro that expands past four million tokens |
| an iw9 function's name is read as a canonical id it never writes, which fails for a 64 bit `_id_` name | not read, so a decompiled iw9 script compiles |

`_id_`, `_func_` and `_meth_` ids are read as gsc-tool reads them on windows, where its
`stoul` is 32 bits. A script's bytes that are not utf-8, a latin-1 string's, are kept as gsc-tool keeps them:
`text_of` holds each one and the compile writes it back ([api](api.md)).
