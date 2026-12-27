# iw games

## Contents

- [Games](#games)
- [Modern warfare 2019 at 1.20.4](#modern-warfare-2019-at-1204)
- [Older games](#older-games)
- [The language](#the-language)
- [Where it differs from gsc-tool](#where-it-differs-from-gsc-tool)

cinnabar compiles a gsc script into the three buffers a game loads. These are the bytecode, the stack (function sizes
and names, strings, far calls) and the devmap (the line and column of each instruction). It is a line by line port of
[gsc-tool](https://github.com/xensik/gsc-tool) by xensik from two of its branches, and produces the same bytes:

| games | gsc-tool branch | held to ([testing](testing.md)) |
| --- | --- | --- |
| iw5, iw6, iw7, s1, s2, h1, h2 | `main` at `1ce127f1`, each game's pc engine | `tests/golden_older.txt`: every script of `tests/corpus` and `tests/older`, every game, both builds |
| iw8, iw8_120, iw9, s4 | `old_code`, with `main`'s names, ids and call offsets for iw8 | `tests/golden.txt`: every script of `tests/corpus`, every game, both builds |

## Games

| game | names | opcodes | builtin functions | builtin methods | canonical ids | calls |
| --- | --- | --- | --- | --- | --- | --- |
| modern warfare 3 | `iw5`, `mw3` | 153 | 455 | 781 | 31168 tokens | local and far, offsets shifted by 10 |
| ghosts | `iw6`, `ghosts` | 153 | 605 | 1066 | 38306 tokens | local and far, offsets shifted by 10 |
| advanced warfare | `s1`, `aw` | 154 | 735 | 1389 | 42942 tokens | local and far, offsets shifted by 10 |
| infinite warfare | `iw7`, `infinitewarfare` | 153 | 806 | 1483 | 23579 tokens, four bytes | local and far, offsets shifted by 9 |
| modern warfare remastered | `h1`, `mwr` | 154 | 778 | 1415 | 42947 tokens | local and far, offsets shifted by 10 |
| wwii | `s2`, `wwii`, `ww2` | 155 | 1000 | 1700 | 855 tokens | local and far, offsets shifted by 8 |
| modern warfare 2 campaign remastered | `h2`, `mw2cr` | 154 | 800 | 1491 | 42524 tokens | local and far, offsets shifted by 8 |
| modern warfare 2019 | `iw8`, `mw19` | 190 | 1065 | 2032 | 63179 tokens, four bytes | local and far, offsets shifted by 8 |
| modern warfare 2019, 1.20.4 | `iw8_120`, `mw19_120` | 190 | 1048 | 1927 | 58048 tokens, four bytes | local and far, offsets shifted by 9 |
| modern warfare ii 2022 | `iw9`, `mw22` | 167 | 905 hashes | 1469 hashes | names hashed (fnv) | all far, builtins by hash |
| vanguard | `s4`, `vanguard` | 190 | 693 | 1446 | 335 tokens, four bytes | local and far, offsets shifted by 8 |

A canonical id is two bytes unless the table says four. iw5 stores a string's position in two bytes and later games use
four. Modern warfare iii has its own compiler, described on [its own page](mwiii.md).

Every iw game supports everything gsc-tool's iw compiler does. That includes functions and
parameters, locals created and removed as blocks join, `if`/`else`, `while`, `do`,
`for`, `foreach` (iw9's has its own key temporary), `switch` on integers and strings,
`break`/`continue`/`return`, threads and childthreads, method calls, function pointers
and references (`::f`, `path::f`, `[[ f ]]()`, `call [[ f ]]()`), builtins with their
ids, `wait`, `waittill`, `waittillmatch`, `waittillframeend`, `waitframe`, `notify`,
`endon`, arrays, tuples (`[a, b] = f();`), vectors, all operators, `isdefined` and
`istrue`, animtrees (`#using_animtree`, `%anim`, `#animtree`), `&"istrings"`, deprecated
constants, `#include` far calls, developer blocks (`/# #/`) and the preprocessor
(`#define` with `#` and `##`, `#if`, `#ifdef`, `#elif`, `#undef`, `#inline` headers,
`__FILE__`, `__LINE__`, `__DATE__`, `__TIME__`, and the game's name in capitals, `IW5`), and defines from outside
([api](api.md#library)).

> [!NOTE]
> iw8 is modern warfare 2019 at game version 1.69, as gsc-tool's `main` has it since `768ef19`. cinnabar 0.4.6 and
> older had `old_code`'s numbers, which don't fit the scripts of 1.69, where 230 functions and 154 methods have another
> id. Bytes compiled by those versions show wrong names when read as `iw8` now, and should be compiled again. They are
> right for the game at version 1.20.4, which is `iw8_120`.

## Modern warfare 2019 at 1.20.4

`iw8_120` is the same engine at game version 1.20.4: the same language and opcodes, and `IW8` defined in its scripts as
well. A compiled script doesn't say which of the two it is for, so `-g` has to. What differs was read from that game's
own code, not tried in it:

| what | `iw8`, 1.69 | `iw8_120`, 1.20.4 |
| --- | --- | --- |
| local calls, `::f` of the same script, a switch's jumps | the offset as it is | twice the offset |
| the highest name id a script can hold | `0x1472f` | `0xe2c0`; a field past it is written as text |
| names | 63179 | the same up to `0xe2c0`, and the first id of 16 names that have two |
| functions | those after `0x337` one to three higher, to `0x448` at least | `0x1` to `0x418` |
| methods | those after `0x8709` two higher, to `0x87ed` at least | `0x8000` to `0x8786` |

`old_code` has 17 functions and 105 methods past the last the game has, `radiusdamagestepped` and `setshowinrealism`
among them. cinnabar leaves them out, so a script that calls one is told so when it compiles. Every other script gives
the bytes `old_code` gives.

> [!NOTE]
> s4's builtins come from nengine and the rest of gsc-tool `main`'s, and its tokens from nengine alone. gsc-tool spells
> `bbPrint` with a capital there and lowercases a name before it looks, so no script can call it. cinnabar has it as
> `bbprint`.

## Older games

iw5 to h2 follow gsc-tool's `main` branch, whose compiler does more than `old_code`'s. Each row was checked against
main's output and the games' real scripts:

| what | iw5 to h2, as `main` | iw8, iw9 and s4, as `old_code` |
| --- | --- | --- |
| an expression of literals and constants | worked out as it compiles: `X = 8 * 8;` then `a = X;` is `GetByte 64`, `2 * 3` is `GetByte 6`, `( X, -X, 1 / 4 )` is `GetVector 64 -64 0.25` | compiled as written |
| a switch's table | its integer cases highest first | the cases in the order written |
| the devmap | a dev build's alone, each place after its opcode | both builds' |
| a developer block (`/# #/`) | read in every build, so a mistake in one is a mistake in a prod build, and kept in a dev build alone | passed by in a prod build |
| `/$ $/` (s1, s2, h1, h2) | read as the game's `developer_script 2` and left out of every build | none |
| an integer literal | its opcode picked by its decimal reading, its value read as c's `strtoll` reads it, octal too, and cut to 32 bits: `0100000` is `GetInteger 32768`, a literal past 64 bits keeps its low 32 bits | `integer literal out of range` past 32 bits |
| a parameter named twice | the second set safely, as a local already made | `local variable 'a' not found` |
| a string a macro turns into text, `#x` | with its quotes, `"hi"` | without them, `hi` |
| a constant condition | any integer that reads nonzero, `while ( 4294967295 )` too | an integer that fits 32 bits |
| a far call's script | named bare | named with its `.gsc` (iw8 and s4) |
| a mistake | main's words at main's place: `expected ';', got 'f'`, a call's mistake at its name | bison's, a call's mistake at its first token |

Older games compile script source themselves, so here compiling is mainly for checking and listing.

## The language

The iw parser accepts the language of gsc-tool's bison grammar and resolves conflicts the same way. A dangling `else`
binds to the nearest `if`, and `-` only negates a name, paren, subscript or field. Syntax errors use bison's messages at
the same token, and name what was expected when it is one to four things. It takes three things more, which main's
grammar has and the scripts of iw8, iw9 and s4 need:

- a subscript, a field, `.size` or a call after a paren or a vector: `( a - b )[2]`, `( [ a, b ] )[1]`,
  `( 0, 0, 80 )[2]`, `( [ a, b ] ) thread f();`
- an array of one as an item: `[ [ a ], [ b, b ] ]`. `[[ a ]]` is a pointer call where a `(` follows it and an array in
  an array where none does, but not after a name or as a statement, where it must be called.
- a `wait`, a `waitframe()` or a call as the last part of a `for`: `for (;; waitframe())`.

The older games use main's grammar, where a subscript, field or method call can follow a name, call, paren or vector.
A literal can't take any of them except a string's `.size`, so `( 64 )[0]` needs its parens.

## Where it differs from gsc-tool

| gsc-tool | cinnabar |
| --- | --- |
| `old_code`: an integer or float too large dies with `stoi` | `integer literal out of range` (or float, hexadecimal, octal, binary) at the literal |
| `#if` and `#define` mistakes say `expected 48 found 43` | the kinds by name: `expected identifier found ]` |
| a mistake in a header gives the header's line | gives the `#inline` line, with the header's position in the message |
| a missing include or an unknown builtin id has no position | gives the line that used it |
| 33 iw8 names have two ids each, and a script read back gets the first where the game's had the second | one id each, the one the game's scripts use. The other reads as `_id_E373`, which compiles back to itself |
| `main` puts iw8's methods from `getwartrackpassengerenabled` to `sendclientmatchdataforclient` one id too high and lacks two, so `0x8745`, which the game's scripts call with an omnvar's name, reads as `skydive_cutautodeployoff` | the game's ids ([source](source.md#where-the-tables-came-from)): `0x8745` is `getclientomnvar` |
| writes a negative case, `case -1:`, as `0x17fffff`, which the game never finds: it looks for 24 bits, `0x7fffff` | `0x7fffff`, and the case reads back as `-1`. Read from the code of iw6, iw7, iw8_120, s1, s2, s4, h1 and h2. iw5 and iw8 keep gsc-tool's word ([open issues](open.md#a-negative-case)) |
| a name iw9 keeps as a hash, which decompiles to `"dvar_7686FCB92CCC5EDB"`, compiles back as that text, so `getdvarint` asks for a dvar of that name | the hash again, for `dvar_`, `enum_` and `stat_` with sixteen hex digits and `hunk_` with eight. No text in iw9's own scripts has that shape |
| `old_code`: `( a - b )[2]`, `( 0, 0, 80 )[2]`, `( [ a, b ] )[1]`, `( [ a, b ] ) thread f();` and `[ [ a ], [ b, b ] ]` are syntax errors | compiles them, like `main`: 34 of the games' scripts have one |
| `old_code`: a switch on both strings and integers is `switch cases with different types`, and a compiled one is `endswitch type mismatch` | compiles and decompiles it, like `main`: six scripts of iw8 and s4 have one |
| a `case` whose id is 0 reads as a second `default:` | the string its text names, as `main` has it for s2 alone. One script of iw8 has one, `scripts/cp/cp_damage` |
| `old_code`: `%walk_6@2` is `bad token: '@'` | an animation's name can have an `@`, as two of the games' scripts have |
| `old_code`: a `break` or `continue` after another or after a `return`, in the same block, is `illegal break statement` | compiles it, like `main`: a script of iw9 has one, `scripts/mp/spawnscoring` |
| `for (;;) { if ( a ) {} }` reads back as `while ( a ) {}`, which comes to an end | the `for (;;)` it is |
| `old_code`: a macro that turns `a[1]` into text, `#x`, makes `a{1}`, and `{ a }` into `[ a ]` | `a[1]` and `{ a }`, like `main` |
| `old_code`: a new array written two deep, `a["x"]["y"] = 1;`, is `internal: var created but not set` | compiles it, like `main` and the games' own compilers |
| leaves a local behind, or takes away one too many (`RemoveLocalVariables 255`), where a `break` stands inside an `if` in a loop or a switch, where the last case of a switch has no `break`, where a switch with a `default:` never comes out, and where a `waittill` makes its locals after others that both sides of an `if` keep. What runs next reads another local, and nothing says so | the same locals on every way to a place, as the games' own compilers have them: in their 12,500 scripts here one function of iw9 has not |
| `old_code`: writes the jumps of an iw9 switch in 16 bits and a zero, where the game reads 24, so every case jumps ahead, out of the script. `main` writes `0xff` there, right up to 32 kb | 24 bits, as the game's own code reads them and all 16,881 cases of its scripts have them. Not tried in the game |
| `main`: `f().x[a] = 1;` is `expected lvalue for assignment` | compiles it, as `f().x = 1;` is: a script of wwii has one, `864` |
| an encrypted path, `_encstr_96322092::main();`, dies with `stoul` in iw8 and s4 | keeps the bytes as they were |
| a recursive header crashes | `recursive header inclusion` |
| `__DATE__` and `__TIME__` use local time | uses utc |
| constants print a deprecation warning | nothing printed |
| no limits | rejects nesting past 2048 levels, expressions more than 1024 deep and macros that expand past four million tokens |
| reads an iw9 function's name as a canonical id it never writes, which fails for 64 bit `_id_` names | skips that, so decompiled iw9 scripts compile |
| hashes the words `_func_...` themselves for an iw9 builtin the table doesn't name | reads sixteen hex digits after `_func_` or `_meth_` as the hash itself, like `main`, so a decompiled one compiles back. Fewer digits still hash as words |

`_id_`, `_func_` and `_meth_` ids are read as gsc-tool reads them on windows, where its
`stoul` is 32 bits. Bytes that aren't utf-8, such as in latin-1 strings, are kept the way gsc-tool keeps them.
`text_of` stores each one and compiling writes it back ([api](api.md)).
