# Modern warfare iii, black ops 6 and black ops 7

## Contents

- [The object](#the-object)
- [Black ops 6](#black-ops-6)
- [Black ops 7](#black-ops-7)
- [The local set fold](#the-local-set-fold)
- [acts' language](#acts-language)
- [Where it differs from acts](#where-it-differs-from-acts)
- [Checked against acts](#checked-against-acts)

cinnabar compiles modern warfare iii, black ops 6 and black ops 7 scripts into the `.gscc` object that the gsc
compiler in [atian-cod-tools](https://github.com/ate47/atian-cod-tools) (acts) by ate47 writes
(`acts gscc <file> -g mwiii --name <name>`), in the form cengine runs. It is a port of acts' preprocessor, grammar,
compiler and object writer.

> [!IMPORTANT]
> The output is compared with acts itself (atian-cod-tools at `b85fb92c`) with one patch, the
> [local set fold](#the-local-set-fold). The black ops 6 tests keep acts' own `.gscc` next to each script
> (`tests/corpus_bo6`, `tests/bo6.rs`). The mwiii tests keep cinnabar's bytes (`tests/golden_jup.txt`), which equal acts'
> except for the random byte in `!` (see [testing](testing.md#mwiii)).

## The object

| names | opcodes | builtins | canonical ids | calls |
| --- | --- | --- | --- | --- |
| `jup`, `mwiii`, `mw23` | 132 bytes (8b, pc) | any, by hash | names hashed (fnv) | linked by the game, builtin unless the script holds it |

cinnabar follows the same path acts takes for `gscc -g mwiii` on pc with a server script and no other flags. That
picks the vm `VMI_JUP_8B` (magic `0xa0d4353478b`, which cengine checks), its opcode map `gsc_opcodes_jup_8b.hpp` and
the `MW23BGSCOBJHandler` object layout:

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

Exports, strings, anim trees and imports are written in the order of acts' `std::unordered_map`s, which acts.exe gets
from msvc's `xhash`. `src/jup/order.rs` reproduces it. The game links calls. acts writes `00 01 02 03` where a script
call's offset goes and `00 01` for a builtin. A call to a name the script doesn't define in that namespace is treated as
a builtin, by its hash.

Supported syntax includes default parameters (`f(a, b = 2)`), `private` and `autoexec`
(`autoexec(2)` sets the order), lambdas (`function(x) { ... }`, `(x) => { ... }`), every
statement (`if`, `while`, `do`, `for`, `foreach (k, v in a)`, `switch` as a chain of
comparisons, `break`, `continue`, `return`, `wait`, labels and `goto`, `devop(n)`),
calls and method calls, `thread`, `childthread`, pointers (`[[ f ]]()`, `builtin [[ f ]]()`),
references (`&f`, `&ns::f`), namespace and path calls (`utility::f()`,
`scripts\engine\utility::f()`), `waittill`, `notify`, `endon`, `waitframe`, `isdefined`,
`istrue`, `getthread`, arrays (`["k": v]`), structs (`{#name: v}`), vectors, `?:`, `??`,
`?.`, `is` (`x is undefined`, `x is int`), `[a, b] = f();`, every hash (`#"x"`, `@"dvar"`,
`%"asset"`, `t"tag"`, `s"x"`, `#name`), `&"istrings"`, anim trees (`#using_animtree`,
`#animtree`, `$tree`, `%anim`, `%tree::anim`), `#namespace`, `#file`, `#constexpr`,
developer blocks, the dev calls (`assert`, `assertmsg`, `assertex`, `println`), which acts
wraps in a developer block if they aren't in one, and acts' preprocessor.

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

A compiled black ops 6 script doesn't say which map it used. The listing and decompiler use acts' `ComputePlatform` to
choose. It picks `bo6_v1` only when the first function opens like acts' vtable under that map and not under `bo6`.

The listing reads black ops 6's other opcodes (`T10_Try`, two and four float vectors, three locals at once) but the
decompiler doesn't support them. acts compiles `foreach` for black ops 6 the mwiii way, and the decompiler reads it
back. It also reads the game's own form, like acts' `ComputeForEachBlocksKeys`, which is an `if (isdefined(a))` around a
loop over `getarraykeys(a)` with its locals cleared after.

The game's scripts use some opcodes acts' compiler never writes. The decompiler reads them the way acts' does:

| opcode | operand |
| --- | --- |
| `IW_Switch` | the distance to its case table; the table follows `IW_EndSwitch`: a count, then 12 bytes a case (an 8 byte value, a 3 byte distance to its code, its type) |
| `IW_ClearFieldVariableRef`, `IW_EvalLocalVariableObjectCached`, `IW_EvalArrayCachedField`, `IW_EvalLocalArrayCached` | a local, one byte |
| `IW_GetBuiltinFunction`, `IW_GetBuiltinMethod` | an import, two bytes |
| `ClearFieldVariable`, `IW_EvalLevelFieldVariable(Ref)`, `IW_EvalAnimFieldVar(Ref)`, `IW_EvalSelfFieldVar(Ref)` and their sets | a field's hash, eight bytes |
| `IW_WaitTillMatch` | two bytes acts reads past |
| `T9_EvalLocalVariableCachedDouble` | two locals |

acts' map has no name for `0x4c`, which `anim/squadmanager.gsc` uses for `anim notify(...)`, `anim endon(...)` and
`anim f(...)`. `tools/t10_tables.py` adds it to the `bo6` map as `IW_GetAnim`. All 1588 of the game's scripts decompile
(2026-12-14). acts writes `InvalidOpCode(0x4c, ...)` in five of their functions.

Modern warfare iii's own scripts (season 6, 3270 from every zone, 2026-12-17) differ from acts' output in three
more places, and the decompiler reads them as acts reads them:

| the game's file | how it is read |
| --- | --- |
| a script thread call's param byte holds another value | the import's param count, which acts writes over the byte before it reads |
| a builtin call's param byte | the byte, as for acts' own files: its import's count is wrong |
| dead code after a `return` ends in a jump past the else, and an if inside jumps to the else's start | a plain if: no else is made where a jump of the then lands on the else's start |
| an if between a call and the unpacking of its array (`[a] = f()`) | the unpacking stays two sets where a jump lands on the second |

3269 of the 3270 decompile. `cp_mp/killstreaks/auto_drone.gsc` doesn't, because a `goto` lands inside a statement.
acts' output leaves that label out too.

## Black ops 7

`-g bo7` is acts' vm `VMI_SAT_1A` (magic `0xa0d4353471a`) with the `T1116GSCOBJHandler` layout, the same layout as
black ops 6. acts has one map for it, `-p bo7` (`gsc_opcodes_sat_1a.hpp`, written into `data/t11_bo7_code.txt` by
`tools/t10_tables.py`). cinnabar accepts `bo7`, `t11`, `sat` and `blackops7`. It uses the same back end, and anything
not in this table works like black ops 6:

| part | black ops 6 | black ops 7 |
| --- | --- | --- |
| the checksum's notify | a string of its digits, `GetString` | the `Hash64A` of its digits, `GetHash` |
| `endon` | `EndOn` and a count | `SAT_Endon` after a `PreScriptCall`, no count |
| `waittill` | leaves nothing on the stack | leaves a value, so a `DecTop` follows its `ClearParams` |
| `o"x"` | refused | `SAT_GetOmnVarHash`, `HashT10OmnVar` |
| `^=` | on `bo6`, refused on `bo6_v1` | refused: the map has no `Bit_Xor` |
| local set | folded | not folded |
| defines | `_T10`, `_BLACK_OPS_6` | `_T11`, `_BLACK_OPS_7` |

The [local set fold](#the-local-set-fold) is a patch to acts. Black ops 7 is tested against the stock acts build that
kronos ships (dev-3.3.0), which doesn't have it. `folds_local_sets` in `src/jup/vm.rs` turns the fold on or off per vm.

> [!NOTE]
> We don't know whether black ops 7's `SetVariableField` stores through a local's ref. Black ops 6's doesn't. Kronos'
> own `zm_local_xp.gsc` sets locals without the fold. cinnabar's output has not been run in the game (2026-12-23).

## The local set fold

The patched acts has `FunctionObject::FoldLocalVariableSets`, called from `OptimizeNodes` when the map has
`SetLocalVariableCached`. It merges a local's `EvalLocalVariableRefCached` and the following `SetVariableField` into one
`SetLocalVariableCached`. Black ops 6's `SetVariableField` only stores through a field or array ref, so without the fold
no local was ever set. A label between the two stops the merge, as acts' `HasRef` does.

The jup map has this opcode too, so mwiii output changes the same way. `compiler::fold_local_sets` is the port. The
decompiler reads both forms, so default params, switch temporaries and `[a, b] = f()` work with or without the fold.

## acts' language

acts uses its own antlr grammar (`grammar/gscLegacy.g4`, `gsc.g4` before `530f9cfa`) instead of gsc-tool's. cinnabar's
parser accepts the same language, including antlr's choices where the grammar is ambiguous:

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

cinnabar keeps acts' quirks. Once a define whose text is longer than its name is substituted (`#define N 100`, since
`" 100"` is longer than `N`), defines keep being substituted for the rest of the file and directives stop working. A
vector's second and third components can fail without failing the compile. Text the lexer can't read is skipped along
with the next character, and only reported if the compile fails for another reason.

Anything mwiii's vm or acts doesn't support fails the same way as in acts. That includes classes, `event_handler`,
`...`, `*` and `&` parameters, `===`, `!==`, `<==`, `>==`, `a.(e)`, `&a.b`, `@ns<path>::f`, `nop`, `new`, `compiler::`,
a thread on a builtin and a reference to a builtin. Black ops 6 and 7 support `event_handler`, `...` and `===`, and
anything their maps lack fails the same way.

## Where it differs from acts

| acts | cinnabar |
| --- | --- |
| `!` is `BoolNot`, which 8b registers as 0x1a and 0x53; acts picks one at random each time (`GetOpCodeId`, a `mt19937` seeded from `random_device`) | always 0x1a, so a script with `!`, `is undefined` or `is not` matches acts' bytes, and its checksum, only by chance |
| a constant condition dividing by zero, or `INT64_MIN / -1`, crashes | `division by zero in a constant expression` |
| a `#constexpr` that names itself recurses until it crashes | `constexpr x refers to itself` |
| reports `no end for multiline comments` at the last line | reports it at the comment |
| reads `#insert` from its working folder | reads it through `includes` |
| throws on input that isn't utf-8 | the api takes `&str` and the command line reads lossily |
| sorts more than 32 autoexecs with the same order unstably | sorts them stably |
| reports every syntax error | reports the first, with similar messages (`mismatched input`, `no viable alternative`) |
| gives no position for a link error (a thread on a builtin) | gives the call's position |
| capitalized messages, columns from 0 | lowercase messages, columns from 1 |
| no limits | rejects nesting past 1200 statements and parentheses, or expressions more than 4096 deep |

## Checked against acts

Every test script that acts compiles gives the same bytes in cinnabar, on mwiii and both black ops 6 maps. This
confirms the table order (`order.rs`), that crc_cpp's `crc32` is the standard crc-32 and the zero padding in the import
and export structs. cinnabar also refuses every script acts refuses.

The 22 scripts of [cicada](https://github.com/mochilovers/cicada)'s black ops 6 port were checked the same way (2026-12-13).
Compiled with `-g bo6 -p bo6 -DBO6`, every file is the same to the byte. On mwiii every file is the same but for the byte of
each `!`: acts picks `BoolNot`'s id at random from the two the map holds (`GetOpCodeId`, `utils::data::Rand`), so two
acts runs differ there too, with the crcs that follow from it.

Black ops 7 was checked against kronos' acts (dev-3.3.0). The test scripts and kronos' 12 scripts (2026-12-23,
`-DBO7`) give the same bytes, and each decompile compiles back to them. That acts version is older and rejects
`#static_assert`, which cinnabar accepts for every game.

There may still be rare syntax, not covered by any test script, that antlr parses differently than cinnabar. A struct
value used as a statement is one example.

To compare again, build acts, add the script and acts' output to `tests/corpus_bo6` like the others, add its name to
`cases()` in `tests/bo6.rs` and run the test. The command line writes the same bytes, so `cmp` on the two files works
too.

```text
acts gscc -g bo6 -p bo6 --name custom_scripts/x.gsc -o tests/corpus_bo6/x.bo6 x.gsc
cargo test --test bo6
```
