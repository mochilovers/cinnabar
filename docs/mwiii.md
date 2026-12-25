# Modern warfare iii, black ops 6 and black ops 7

> gsc compiled to the `.gscc` object acts writes for mwiii, black ops 6 and black ops 7, as cengine runs it

## Contents

- [The object](#the-object)
- [Black ops 6](#black-ops-6)
- [Black ops 7](#black-ops-7)
- [The local set fold](#the-local-set-fold)
- [acts' language](#acts-language)
- [Where it differs from acts](#where-it-differs-from-acts)
- [Checked against acts](#checked-against-acts)

For modern warfare iii it is the `.gscc` object file the gsc compiler of
[atian-cod-tools](https://github.com/ate47/atian-cod-tools) (acts) by ate47 writes, as cengine runs it
(`acts gscc <file> -g mwiii --name <name>`): a port of acts' own preprocessor, grammar, compiler and object writer.

> [!IMPORTANT]
> The output is compared with acts itself (atian-cod-tools at `b85fb92c`) with one patch, the
> [local set fold](#the-local-set-fold). Black ops 6's corpus keeps acts' own `.gscc` beside each script (`tests/corpus_bo6`, `tests/bo6.rs`); mwiii's
> keeps cinnabar's bytes (`tests/golden_jup.txt`), which equal acts' but for `!`'s random byte (see
> [testing](testing.md#mwiii)).

## The object

| names | opcodes | builtins | canonical ids | calls |
| --- | --- | --- | --- | --- |
| `jup`, `mwiii`, `mw23` | 132 bytes (8b, pc) | any, by hash | names hashed (fnv) | linked by the game, builtin unless the script holds it |

cinnabar follows acts' code path for `gscc -g mwiii` on pc, a server script, no other
flags. The name selects the vm `VMI_JUP_8B` (magic `0xa0d4353478b`, the one cengine
checks), its opcode map `gsc_opcodes_jup_8b.hpp` and the object layout of
`MW23BGSCOBJHandler`:

| part | what acts writes |
| --- | --- |
| header | `GscObj23`, 0x60 bytes: name (the hashed `--name`), checksum, counts and offsets |
| includes | each `#include`/`#using` path's asset hash, `.gsc` added, sorted as `std::set` sorts |
| exports | 40 bytes each: name, namespace, file namespace, the function's crc-32, address, params, flags |
| functions | each at 8 past a 16 byte boundary; locals as one `SafeCreateLocalVariables` for the parameters and one `IW_RegisterMultipleVariables` for the rest |
| strings | each once, then its references; a string used only in developer code goes in the dev table, at place zero |
| anim trees | names, then their `#animtree` references and their `%anim` references |
| imports | 24 bytes each: name, namespace, count, params, flags, then where the game links each call |
| checksum | `$notif_checkum` comes first, notifying level with a string that holds the crc-32 of the file before it, which is the header's checksum too |

Exports, strings, anim trees and imports are written in the order acts walks its
`std::unordered_map`s, which acts.exe gets from msvc's `xhash`; `src/jup/order.rs`
emulates it. Calls are linked by the game: acts writes `00 01 02 03` where a script call's
offset goes and `00 01` for a builtin's, and a call to a name the script doesn't hold, in
that namespace, is a builtin, by its hash.

What compiles: functions with defaults (`f(a, b = 2)`), `private` and `autoexec`
(`autoexec(2)` orders them), lambdas (`function(x) { ... }`, `(x) => { ... }`), every
statement (`if`, `while`, `do`, `for`, `foreach (k, v in a)`, `switch` as a chain of
comparisons, `break`, `continue`, `return`, `wait`, labels and `goto`, `devop(n)`),
calls and method calls, `thread`, `childthread`, pointers (`[[ f ]]()`, `builtin [[ f ]]()`),
references (`&f`, `&ns::f`), namespace and path calls (`utility::f()`,
`scripts\engine\utility::f()`), `waittill`, `notify`, `endon`, `waitframe`, `isdefined`,
`istrue`, `getthread`, arrays (`["k": v]`), structs (`{#name: v}`), vectors, `?:`, `??`,
`?.`, `is` (`x is undefined`, `x is int`), `[a, b] = f();`, every hash (`#"x"`, `@"dvar"`,
`%"asset"`, `t"tag"`, `s"x"`, `#name`), `&"istrings"`, anim trees (`#using_animtree`,
`#animtree`, `$tree`, `%anim`, `%tree::anim`), `#namespace`, `#file`, `#constexpr`,
developer blocks and the dev calls (`assert`, `assertmsg`, `assertex`, `println`) acts
wraps in one outside them, and its preprocessor.

## Black ops 6

`-g bo6` is acts' vm `VMI_T10_14` (magic `0xa0d43534714`) with the `T1010GSCOBJHandler` layout. acts registers no
map for it until `-p` picks one, and it has two: `bo6` and `bo6_v1` (`gsc_opcodes_t10_14.hpp`, written into
`data/t10_bo6_code.txt` and `data/t10_bo6v1_code.txt` by `tools/t10_tables.py`). cinnabar names them `bo6` (also
`t10`, `cer`, `blackops6`) and `bo6_v1`. The mwiii back end compiles both; `src/jup/vm.rs` holds what differs:

| part | mwiii | black ops 6 |
| --- | --- | --- |
| header | `GscObj23`, 0x60 bytes | `GscObj24`, 0x58 bytes: string count at 0x22, checksum at 0x24, string table at 0x54 |
| export | 64 bit checksum at +0x18, address +0x20 | 32 bit checksum at +0x18, address +0x1c, params +0x20, flags +0x21 |
| export flags | autoexec 1, linked 2, private 4, variadic 0x40, vtable 0x15 | the same, and event 0x20 |
| field hash | fnv-1a, `HashField` | `HashT10Scr`: secure hash, key `zt@f3yp(d[kkd=_@` |
| `#"x"` | `Hash64`, masked | `Hash64A`, unmasked |
| `s"x"` | `GetHash` | `T10_GetScrHash` |
| `&"x"` | `IW_GetIString`, the words | `IW_GetLocalizedHash`, the path hash of the words |
| calls | a param count after the opcode | no param count |
| params | hashes | a hash and a flag byte each (`VARIADIC` for `vararg`) |
| `endon` | one event, `IW_SingleEndOn` | any number, `EndOn` and a count |
| `??` | a temporary and `IsDefined` | `JumpOnDefinedExpr` |
| `x is false` | a temporary and `==` | `=== 0` |
| `path::f()` | names the script and includes it | refused: no file namespace |
| checksum | the crc-32 of the object | `0x2f6bd24a`, acts' default, notified from the start |
| more | | `event_handler[name]`, `...` (`vararg`, `varargcount`), `flat_args(a, n)`, `projectplanning_assertmsgcerberusorlater` and `print` as dev calls, `xhash` and `xhashasset` types |

A compiled black ops 6 script names neither map. The listing and the decompile use acts' `ComputePlatform` to pick
one: `bo6_v1` only where its bytes open the first function as acts' vtable does and `bo6`'s do not.

Black ops 6's other opcodes (`T10_Try`, two and four float vectors, three locals at once) are read past in a
listing and not decompiled. acts compiles a foreach in mwiii's form for black ops 6, and the decompiler reads it back.
It reads the game's own form too, as acts' `ComputeForEachBlocksKeys` does: `if (isdefined(a))` around a loop over
`getarraykeys(a)`, its locals cleared after it.

The game's own scripts use opcodes that acts' compiler never writes. The decompiler reads them as acts' decompiler
reads them:

| opcode | operand |
| --- | --- |
| `IW_Switch` | the distance to its case table; the table follows `IW_EndSwitch`: a count, then 12 bytes a case (an 8 byte value, a 3 byte distance to its code, its type) |
| `IW_ClearFieldVariableRef`, `IW_EvalLocalVariableObjectCached`, `IW_EvalArrayCachedField`, `IW_EvalLocalArrayCached` | a local, one byte |
| `IW_GetBuiltinFunction`, `IW_GetBuiltinMethod` | an import, two bytes |
| `ClearFieldVariable`, `IW_EvalLevelFieldVariable(Ref)`, `IW_EvalAnimFieldVar(Ref)`, `IW_EvalSelfFieldVar(Ref)` and their sets | a field's hash, eight bytes |
| `IW_WaitTillMatch` | two bytes acts reads past |
| `T9_EvalLocalVariableCachedDouble` | two locals |

acts' map has no name for `0x4c`, which `anim/squadmanager.gsc` uses where its source has `anim notify(...)`,
`anim endon(...)` and `anim f(...)`. `tools/t10_tables.py` adds it to the `bo6` map as `IW_GetAnim`. Every one of the
game's 1588 scripts decompiles (2026-12-14); acts writes `InvalidOpCode(0x4c, ...)` in five of its functions.

Modern warfare iii's own scripts (season 6, 3270 from every zone, 2026-12-17) differ from acts' output in three
more places, and the decompiler reads them as acts reads them:

| the game's file | how it is read |
| --- | --- |
| a script thread call's param byte holds another value | the import's param count, which acts writes over the byte before it reads |
| a builtin call's param byte | the byte, as for acts' own files: its import's count is wrong |
| dead code after a `return` ends in a jump past the else, and an if inside jumps to the else's start | a plain if: no else is made where a jump of the then lands on the else's start |
| an if between a call and the unpacking of its array (`[a] = f()`) | the unpacking stays two sets where a jump lands on the second |

3269 of the 3270 decompile. `cp_mp/killstreaks/auto_drone.gsc` does not: a `goto` lands inside a statement, as in
acts' own output, which leaves its label out.

## Black ops 7

`-g bo7` is acts' vm `VMI_SAT_1A` (magic `0xa0d4353471a`) with the `T1116GSCOBJHandler` layout, which is black ops 6's.
acts has one map for it, `-p bo7` (`gsc_opcodes_sat_1a.hpp`, written into `data/t11_bo7_code.txt` by
`tools/t10_tables.py`). cinnabar names it `bo7`, `t11`, `sat` and `blackops7`. The same back end compiles it, and
all that is not in this table is as in black ops 6:

| part | black ops 6 | black ops 7 |
| --- | --- | --- |
| the checksum's notify | a string of its digits, `GetString` | the `Hash64A` of its digits, `GetHash` |
| `endon` | `EndOn` and a count | `SAT_Endon` after a `PreScriptCall`, no count |
| `waittill` | leaves nothing on the stack | leaves a value, so a `DecTop` follows its `ClearParams` |
| `o"x"` | refused | `SAT_GetOmnVarHash`, `HashT10OmnVar` |
| `^=` | on `bo6`, refused on `bo6_v1` | refused: the map has no `Bit_Xor` |
| local set | folded | not folded |
| defines | `_T10`, `_BLACK_OPS_6` | `_T11`, `_BLACK_OPS_7` |

The [local set fold](#the-local-set-fold) is a patch to acts. The acts that black ops 7 is held to is the
stock build kronos ships (dev-3.3.0), which does not have it. `folds_local_sets` in `src/jup/vm.rs` turns it on or off
for a vm.

> [!NOTE]
> Not known: whether black ops 7's `SetVariableField` stores through a local's ref. Black ops 6's does not. Kronos'
> own `zm_local_xp.gsc` sets locals in the form that is not folded. No output of cinnabar was run in the game
> (2026-12-23).

## The local set fold

The patched acts has `FunctionObject::FoldLocalVariableSets`, called from `OptimizeNodes` where the map has
`SetLocalVariableCached`. A local's `EvalLocalVariableRefCached` and the `SetVariableField` after it become one
`SetLocalVariableCached`. Black ops 6's `SetVariableField` stores only through a field's or an array's ref, so
without the fold no local was ever set. A label between the two keeps them apart, as acts' `HasRef` does.

The jup map has the opcode too, so mwiii's output changes in the same way. `compiler::fold_local_sets` is the port.
The decompiler reads a set either way: a default param, a switch's temporary and `[a, b] = f()` match a folded set
and an unfolded one.

## acts' language

acts parses with an antlr grammar of its own (`grammar/gscLegacy.g4`, `gsc.g4` before `530f9cfa`), not gsc-tool's, and
cinnabar's parser takes the same language, antlr's choices where the grammar is
ambiguous included:

- the preprocessor works a line at a time: `#ifdef`, `#ifndef`, `#else`, `#endif`,
  `#define name text`, `#insert file`, `#error`, `#warning`, `#region`; a define's text,
  which keeps the space after its name, is swapped for any name in a line, inside strings
  too; an `#insert` puts the file's text, preprocessed and on one line, in place of its own
  line, and keeps its defines; `_SUPPORTS_GCSC` and `_GSC` are defined, with `_JUP` and `_PC`
  for mwiii, `_T10` and `_BLACK_OPS_6` (or `_BLACK_OPS_6_(V1)`) for black ops 6, `_T11` and `_BLACK_OPS_7`
  for black ops 7, as empty text;
  `-D` adds more, as acts' does (loaders often pass `-DBO6` for black ops 6, `-DBO7` for black ops 7);
- `#static_assert(condition, "message");` fails the compile where the condition is a constant
  zero, and `constexpr(value)` is a constant's number, refused where the value is not one;
- `-1` is one token: write `x - 1`, as `x-1` and `x -1` are a name and a number; there is
  no minus before a name;
- `a/b` is a path token: write `a / b`;
- `class`, `var`, `function`, `private`, `autoexec`, `detour`, `in`, `is`, `not`, `new`,
  `nop`, `devop`, `builtin`, `constexpr` and the statement words are keywords, not names;
- `#include` and `#using` read nothing; another script's function is called as
  `namespace::f()` or `path::f()`, and a plain call is the script's own or a builtin;
- a struct's keys are `#hash`es, and comments are what the preprocessor blanks.

acts' quirks are kept: a define longer than its name (`#define N 100`, `" 100"` being
longer than `N`), once swapped in, swaps defines through the rest of the file and ends the
directives there; a vector's second and third components may fail
without failing the compile; text the lexer can't read is skipped with the character after
it and reported only when the compile fails anyway.

What mwiii's vm or acts lacks fails as in acts: classes, `event_handler`, `...`, `*` and
`&` parameters, `===`, `!==`, `<==`, `>==`, `a.(e)`, `&a.b`, `@ns<path>::f`, `nop`, `new`,
`compiler::`, a thread on a builtin, a reference to a builtin. Black ops 6 and 7 have
`event_handler`, `...` and `===`; what their maps lack fails the same way.

## Where it differs from acts

| acts | cinnabar |
| --- | --- |
| `!` is `BoolNot`, which 8b registers as 0x1a and 0x53; acts picks one at random each time (`GetOpCodeId`, a `mt19937` seeded from `random_device`) | always 0x1a, so a script with `!`, `is undefined` or `is not` matches acts' bytes, and its checksum, only by chance |
| a constant condition dividing by zero, or `INT64_MIN / -1`, crashes | `division by zero in a constant expression` |
| a `#constexpr` that names itself recurses until it crashes | `constexpr x refers to itself` |
| `no end for multiline comments` at the file's last line | at the comment |
| `#insert` read from its working folder | read through `includes` |
| input that isn't utf-8 throws | the api takes `&str`; the command line reads lossily |
| more than 32 autoexecs sharing an order are sorted unstably | stably |
| antlr reports every syntax error, in its words | the first, in words of the same kinds (`mismatched input`, `no viable alternative`) |
| a link-time error (a thread on a builtin) has no place | the call's place |
| messages capitalized, columns from 0 | lowercase, columns from 1 |
| none | input nested deeper than any script (1200 statements and parentheses, an expression 4096 tall) is refused |

## Checked against acts

Every corpus script that acts compiles gives the same bytes in cinnabar, on mwiii and on both black ops 6 maps.
This confirms the table order (`order.rs`), crc_cpp's `crc32` as the standard crc-32, and zero padding in the import
and export structs. Each script acts refuses, cinnabar refuses too.

The 22 scripts of [cicada](https://github.com/mochilovers/cicada)'s black ops 6 port were checked the same way (2026-12-13).
Compiled with `-g bo6 -p bo6 -DBO6`, every file is the same to the byte. On mwiii every file is the same but for the byte of
each `!`: acts picks `BoolNot`'s id at random from the two the map holds (`GetOpCodeId`, `utils::data::Rand`), so two
acts runs differ there too, with the crcs that follow from it.

Black ops 7 was checked against kronos' acts (dev-3.3.0). Its corpus and kronos' 12 scripts (2026-12-23, `-DBO7`) give
the same bytes, and each decompile compiles back to them. That acts is an older one: it refuses
`#static_assert`, which cinnabar takes for every game.

A parse that antlr resolves differently from this parser, in shapes no corpus script has, is still possible. A
struct value as a statement is one example.

To compare again, build acts, put the script and acts' file in `tests/corpus_bo6` as the others are, add its name to
`cases()` in `tests/bo6.rs`, and run it. The command line's output is the same bytes, so a `cmp` of the two files does as well:

```text
acts gscc -g bo6 -p bo6 --name custom_scripts/x.gsc -o tests/corpus_bo6/x.bo6 x.gsc
cargo test --test bo6
```
