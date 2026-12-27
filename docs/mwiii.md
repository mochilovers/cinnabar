# Modern warfare iii, black ops 6, black ops 7 and modern warfare 4

## Contents

- [The object](#the-object)
- [The file a script is](#the-file-a-script-is)
- [Switches](#switches)
- [Calls to the game's own functions](#calls-to-the-games-own-functions)
- [Its campaign](#its-campaign)
- [Black ops 6](#black-ops-6)
- [Black ops 7](#black-ops-7)
- [Modern warfare 4](#modern-warfare-4)
- [The local set fold](#the-local-set-fold)
- [acts' language](#acts-language)
- [Where it differs from acts](#where-it-differs-from-acts)
- [Checked against acts](#checked-against-acts)

cinnabar compiles modern warfare iii, black ops 6, black ops 7 and modern warfare 4 scripts into the `.gscc` object that the gsc
compiler in [atian-cod-tools](https://github.com/ate47/atian-cod-tools) (acts) by ate47 writes
(`acts gscc <file> -g mwiii --name <name>`), in the form cengine runs. It is a port of acts' preprocessor, grammar,
compiler and object writer.

> [!IMPORTANT]
> The output is compared with acts itself (atian-cod-tools at `b85fb92c`, whose compiler is still that of `main` at
> `9add5fcc`, [last looked at](source.md#last-compared)). The black ops 6 tests keep acts' own `.gscc` next to each script
> (`tests/corpus_bo6`, `tests/bo6.rs`). The mwiii tests keep cinnabar's bytes (`tests/golden_jup.txt`), which equal acts'
> but for the random byte in `!` and where the game reads a file [another way than acts writes
> it](#where-it-differs-from-acts) (see [testing](testing.md#mwiii)).

## The object

| names | opcodes | builtins | canonical ids | calls |
| --- | --- | --- | --- | --- |
| `jup`, `mwiii`, `mw23` | 133 bytes (8b, pc) | any, by hash | names hashed (fnv) | linked by the game, builtin unless the script holds it |

cinnabar follows the same path acts takes for `gscc -g mwiii` on pc with a server script and no other flags. That
picks the vm `VMI_JUP_8B` (magic `0xa0d4353478b`, which cengine checks), its opcode map `gsc_opcodes_jup_8b.hpp` and
the `MW23BGSCOBJHandler` object layout:

| part | what acts writes |
| --- | --- |
| header | `GscObj23`, 0x60 bytes: name (the hashed `--name`), checksum, counts and offsets |
| includes | each `#include`/`#using` path's asset hash, `.gsc` added, sorted as `std::set` sorts |
| exports | 40 bytes each: name, namespace, [file namespace](#the-file-a-script-is), the function's crc-32, address, params, flags |
| functions | each at 8 past a 16 byte boundary; locals as one `SafeCreateLocalVariables` for the parameters and one `IW_RegisterMultipleVariables` for the rest |
| strings | each once, then its references; a string used only in developer code goes in the dev table, at place zero |
| anim trees | names, then their `#animtree` references and their `%anim` references |
| imports | 24 bytes each: name, namespace, count, params, flags, then where the game links each call |
| checksum | `$notif_checkum` comes first, notifying level with a string that holds the crc-32 of the file before it, which is the header's checksum too |

Exports, strings, anim trees and imports are written in the order of acts' `std::unordered_map`s, which acts.exe gets
from msvc's `xhash`. `src/jup/order.rs` reproduces it. The game links calls. acts writes `00 01 02 03` where a script
call's offset goes and `00 01` for a builtin. The count of a thread call's params stands behind the offset, that of a
builtin call's before it. A call to a name the script doesn't define in that namespace is treated as a builtin, by its
hash.

Supported syntax includes default parameters (`f(a, b = 2)`), `private` and `autoexec`
(`autoexec(2)` sets the order), lambdas (`function(x) { ... }`, `(x) => { ... }`), every
statement (`if`, `while`, `do`, `for`, `foreach (k, v in a)`, `switch` as a chain of
comparisons, `break`, `continue`, `return`, `wait`, labels and `goto`, `devop(n)`),
calls and method calls, `thread`, `childthread`, pointers (`[[ f ]]()`, `builtin [[ f ]]()`),
references (`&f`, `&ns::f`, `&scripts\engine\utility::f`), the game's own functions (`builtin::f()`,
`self builtin::f()`, `&builtin::f`, [below](#calls-to-the-games-own-functions)), namespace and path calls
(`utility::f()`, `scripts\engine\utility::f()`), `waittill`, `notify`, `endon`, `waitframe`, `isdefined`,
`istrue`, `getthread`, `waittillmatch`, arrays (`["k": v]`), structs (`{#name: v}`), vectors, `?:`, `??`,
`?.`, `is` (`x is undefined`, `x is int`), `[a, b] = f();`, every hash (`#"x"`, `@"dvar"`,
`%"asset"`, `t"tag"`, `s"x"`, `#name`), `&"istrings"`, anim trees (`#using_animtree`,
`#animtree`, `$tree`, `%anim`, `%tree::anim`, `%anim@1`), `#namespace`, `#file`, `#constexpr`,
developer blocks, the dev calls (`assert`, `assertmsg`, `assertex`, `println`), which acts
wraps in a developer block if they aren't in one, and acts' preprocessor.

A decompile writes `path::f()` and `&path::f` where the context [knows](api.md#names) the script's path, and
`namespace_<hash>\` for the path where it doesn't. A client script's `#using` comes back with its `.csc`.

## The file a script is

A function has two names for where it is from: its namespace, and its file namespace, which is the script's path without
the `.gsc`, hashed as a field is. `scripts\mp\mymod::f()` finds the function by the second, any other call by the first.
Each of the game's 3,083 multiplayer scripts has one file namespace, and in the 1,452 whose path people have found it is that
path's hash. In the campaign it is the same for 1,762 scripts, 976 of them with a path found. The other 26 have no
function. So cinnabar gives every script one:

| the script has | its file namespace |
| --- | --- |
| `#file scripts\mp\mymod;` | that path, whatever the script is named |
| a name, `scripts/mp/mymod.gsc` | the name without its `.gsc` or `.csc`. Capitals and the way the slashes lean make no difference |
| a hashed name, `script_4c770a9a4ad7659c.gsc` | the path with that hash, where the context [learned](api.md#names) it |
| a hashed name it didn't learn, or no name | its `#namespace`, as acts does it, or none. No call by path finds the script in the game: give it a `#file` |

The name is the one given to the compile. On the command line it is `--name`, or else the file's path from `--root`, so
`cinnabar compile scripts/mp/mymod.gsc -g mwiii` run in the mod's folder needs neither. A folder linked into the root
counts as in it. A file outside of `--root` has no name. `cinnabar gscc` is acts' own command line, so there a script
without `--name` has none.

A decompile writes the `#file`, by path or as `#file namespace_<hash>;`, so the script keeps it under any name. A script
without a `#namespace` has `#namespace namespace_0;` below it, since a `#file` alone is the namespace too, as in acts.
Black ops 6 and 7 have no calls by path, and a `#file` changes nothing there, as in acts.

There is no `#file` in it where the file namespace is one of the script's own namespaces and no path the context
learned, and the script takes its next name's. acts and older versions of cinnabar left every script without a `#file` like that, and no
call by path finds those. A script with a `#file` and no `#namespace` looks the same, so write both to keep the file.
None of the game's own is like that.

## Switches

A `switch` compiles to what acts makes of it, a comparison for each case. The game's compiler writes a table instead,
`IW_Switch` with the distance to it and the table behind `IW_EndSwitch`: a count, then 12 bytes a case, which are the
value, the distance to its code in three bytes, and its type. The rows go by their value, the default is the last.

| type | case | value |
| --- | --- | --- |
| 0 | `default:` | `0xddefdeffdeffdeff` |
| 1 | `case 5:` | the number, in 64 bits: -1 is `0xffffffffffffffff` |
| 2 | `case "axis":` | the text's hash: fnv-1a from `0xcbf29ce484222325` with the prime `0x10000000193`, over the text as it is, so capitals count |
| 4 | `case #"axis":` | the hash, with its top bit |
| 5 | `case t"axis":` | the hash |
| 6 | `case %"axis":` | the hash, without its top bit |
| 7 | `case @"axis":` | the hash |

Of the games' own tables only black ops 7's have the type 6, and none has 5 or 7: these are as acts reads them. acts
writes a type it doesn't know as a number, and so does cinnabar. None of the games' own has one.

mwiii finds a row by a binary search over all 64 bits of the value, with no sign, and the integers of a script have 64
too (its handler of `IW_Switch`, 2026-12-26). Only an asset's hash loses its top bit before that. The games' own tables
agree: 61 of the 132 `#` hashes in multiplayer's have the bit, 20 of 44 in the campaign's and 503 of 1,009 in black ops
7's, and none of black ops 7's 478 assets. A negative number stands in 64 bits in seven of black ops 7's. Multiplayer
has none, and the campaign has two rows of `0x00000000ffffffff`, in `script_3c5077a8847a5d9e` and
`script_ae604151e11db2c`. Their source most likely said `case -1:`. A decompile writes what the row has,
`case 4294967295:`, which compiles back to it.

A text is there as a hash alone. A decompile writes the text where the file has one with that hash or the context
[learned](api.md#names) it, and else `case #text"hash_863773b8960b3944":`, which says that it is a text and not a hash.

`#text"..."` is the text's hash, `#text"hash_..."` the hash given. It is for a `case`, by itself or in a `#constexpr`,
and makes that switch a table like the game's, for mwiii, its campaign and black ops 6 and 7. Each other case in it has
to be a number, an ascii text or a hash. So a decompiled switch compiles to comparisons where all of its texts are known
and to a table where one is not. Both find the same case.

## Calls to the game's own functions

A plain `f()` is the script's own function where it has one of that name, and the game's where it has none. To call the
game's past one of the script's, name it with `builtin::`:

| written | is |
| --- | --- |
| `builtin::f()`, `self builtin::f()` | the game's function, the game's method |
| `&builtin::f` | a pointer to it, to call with `builtin [[ p ]]()` or `self builtin [[ p ]]()`. To the method, where cinnabar's [list of the game's builtins](source.md#builtins) has `f` as a method alone, else to the function |
| `&builtin method::f`, `&builtin function::f` | a pointer to the one named, for `iprintlnbold` and the like, which are both |
| `&f` | the same as `&builtin::f` where the script has no `f` but the list does. Refused where neither has |

After `builtin::` a name is only ever the game's: `builtin::waittillmatch()` is a call to a function of that name and
not the opcode. A decompile writes the prefix for a pointer, and for a call where the plain name would be something
else. acts has none of this. It takes `builtin` in `builtin [[ p ]]()` alone, and refuses `&f` for a function of the
game's.

## Its campaign

The campaign runs on a vm of its own, acts' `VMI_JUP_8A` (magic `0xa0d4353478a`, `gsc_opcodes_jup_8a.hpp`, the layout
`MW23GSCOBJHandler`), so a script for it wants `-g mwiii_sp` (also `jup_sp`, `mw23a` and acts' `mwiiia`). A decompile
takes either name for either, since the file says which it is. What isn't in this table works like multiplayer:

| part | mwiii | its campaign |
| --- | --- | --- |
| header | one size, at 0x48 | the file's size twice, at 0x48 and 0x54 |
| locals | one `IW_RegisterMultipleVariables` with a count | an `IW_RegisterVariable` each |
| checksum | a function of its own notifies it | only in the header |
| flag of `thread f()` | `0x02` | `0x06`; `self thread f()` keeps `0x02` |
| strings | encrypted in the game's own files, no longer than 255 characters | plain, of any length: the game has one of 280 |

All 1788 scripts of the game's campaign decompile, and all of them compile again (2026-12-26,
[open issues](open.md#modern-warfare-iiis-own-scripts)). None was run in the game.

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
| `s"x"` | `GetHash` | `T10_GetScrHash` |
| `&"x"` | `IW_GetIString`, the words | `IW_GetLocalizedHash`, the path hash of the words |
| calls | a param count, behind a thread call's offset and before a builtin call's | no param count |
| params | hashes | a hash and a flag byte each (`VARIADIC` for `vararg`) |
| `endon` | one event, `IW_SingleEndOn` | any number, `EndOn` and a count |
| `??` | a temporary and `IsDefined` | `JumpOnDefinedExpr` |
| `x is false` | a temporary and `==` | `=== 0` |
| `path::f()` | names the script and includes it | refused: no file namespace |
| checksum | the crc-32 of the object | `0x2f6bd24a`, acts' default, notified from the start |
| more | | `event_handler[name]`, `...` (`vararg`, `varargcount`), `flat_args(a, n)`, `projectplanning_assertmsgcerberusorlater` and `print` as dev calls, `xhash` and `xhashasset` types |

A compiled black ops 6 script doesn't say which map it used. The listing and decompiler use acts' `ComputePlatform` to
choose. It picks `bo6_v1` only when the first function opens like acts' vtable under that map and not under `bo6`.

`( a, b )` and `( a, b, c, d )` are vectors of two and four floats, where the map has their opcodes. Black ops 6's has
no `T10_Vector2`, so there `( a, b )` can only hold numbers, and `bo6_v1`'s has none of the four. The listing reads
`T10_Try`, but the decompiler doesn't support it. acts compiles `foreach` for black ops 6 the mwiii way, and the
decompiler reads it back. It also reads the game's own form, like acts' `ComputeForEachBlocksKeys`, which is an `if
(isdefined(a))` around a loop over `getarraykeys(a)` with its locals cleared after.

The game's scripts use some opcodes acts' compiler never writes. The decompiler reads them the way acts' does:

| opcode | operand |
| --- | --- |
| `IW_Switch` | the distance to its [case table](#switches), which follows `IW_EndSwitch` |
| `IW_ClearFieldVariableRef`, `IW_EvalLocalVariableObjectCached`, `IW_EvalArrayCachedField`, `IW_EvalLocalArrayCached` | a local, one byte |
| `IW_GetBuiltinFunction`, `IW_GetBuiltinMethod` | an import, two bytes |
| `ClearFieldVariable`, `IW_EvalLevelFieldVariable(Ref)`, `IW_EvalAnimFieldVar(Ref)`, `IW_EvalSelfFieldVar(Ref)` and their sets | a field's hash, eight bytes |
| `IW_WaitTillMatch` | two bytes acts reads past: `01`, and the opcode `WaitTillMatch2` (`0xa0` for mwiii, `0x45` for its campaign, `0x12` for black ops 7) |
| `JumpOnDefined` | the distance it jumps, two bytes |
| `T9_EvalLocalVariableCachedDouble`, `T10_EvalLocalVariableCachedTriple` | two locals, three locals |

acts' map has no name for `0x4c`, which `anim/squadmanager.gsc` uses for `anim notify(...)`, `anim endon(...)` and
`anim f(...)`. `tools/t10_tables.py` adds it to the `bo6` map as `IW_GetAnim`. All 1588 of the game's scripts decompile
(2026-12-14). acts writes `InvalidOpCode(0x4c, ...)` in five of their functions.

Modern warfare iii's own scripts (season 6, 3270 from every zone, 2026-12-17) differ from acts' output in three
more places, and the decompiler reads them as acts reads them:

| the game's file | how it is read |
| --- | --- |
| a script thread call's param count is behind its offset | the import's param count, as acts does, so a file of acts or of an older cinnabar reads the same. The listing shows the byte the game reads, which is no count in such a file, and the import's as `takes` |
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
| `^=` | on `bo6`, refused on `bo6_v1` | on |
| `t"x"` | refused | `IW_GetTagHash` |
| `( a, b )` | numbers only | any two values |
| `world.x` | `world` is a local like any other | the object `GetWorldObject` gives, unless a local has the name |
| `profilestart()`, `profilestop()` | `ProfileStart`, `ProfileStop` | the same |
| `waittillmatch` | taken for a builtin | `IW_WaitTillMatch`, as for mwiii |
| defines | `_T10`, `_BLACK_OPS_6` | `_T11`, `_BLACK_OPS_7` |

acts' map has no name for ten of the opcodes the game's scripts use, and prints `InvalidOpCode(0x...)` for them.
`tools/t10_tables.py` adds them, and `WaitTillMatch2`. Each is settled by scripts that another game has too, or by what
stands around it:

| byte | opcode | known by |
| --- | --- | --- |
| `0x02` | `DevOp` | black ops 6's copy of `snd::dvar`, which has `DevOp( 0x2 )` there; mwiii's `DevOp` is the same byte |
| `0x07` | `IW_GetThread` | black ops 6's copies, `level.snd... = getthread();` |
| `0x1a`, `0x59` | `T10_GetVector4`, `T10_Vector4` | sixteen bytes of floats follow the first, four values are taken by the second |
| `0x8f`, `0x83` | `T10_GetVector2`, `T10_Vector2` | the same with two |
| `0x44` | `GetWorldObject` | a field always follows, `mapdata` and `playerdata`, which black ops 6 reads from `world` |
| `0x58` | `IW_GetTagHash` | mwiii's copy of a unit test has `t"hash_9d1b361a"` there, the same value |
| `0x5e` | `Bit_Xor` | two values in and one out, where the other operators are all known |
| `0x97` | `IW_GetAnim` | black ops 6's copy of `squadmanager` |

acts' map for an older version of the game (`gsc_opcodes_sat_14.hpp`) has six of these names, at other bytes but for
`IW_GetThread`. All 4680 scripts of a dump of 2026-10-17 decompile. What doesn't compile again is in
[open issues](open.md#black-ops-7s-own-scripts).

Black ops 7 has the [local set fold](#the-local-set-fold) since acts has it for every game. The game's own compiler
writes nothing else: 237 of its scripts, one in sixteen of a dump, have 22,498 `SetLocalVariableCached` and not one
local set through its ref (2026-12-27). cinnabar 0.4.6 left it out, as did acts dev-3.3.0, which kronos ships.

> [!NOTE]
> cinnabar's output for black ops 7 has not been run in the game (2026-12-27).

## Modern warfare 4

The game has changed its vm since its beta. acts has a map for each, and so has cinnabar, written by
`tools/t10_tables.py`:

| game | acts' vm | magic | map |
| --- | --- | --- | --- |
| `mw4`, `iw10`, `modernwarfare7` | `VMI_IW10_1C` | `0xa0d4353471c` | `data/iw10_code.txt`, from `gsc_opcodes_iw10_1c.hpp` |
| `mw4_1b`, `iw10_1b`, `modernwarfare7_1b` | `VMI_IW10_1B` | `0xa0d4353471b` | `data/iw10_1b_code.txt`, from `gsc_opcodes_iw10_1b.hpp` |
| `mw4_1a`, `iw10_1a`, `modernwarfare7_1a`, or `bo7` with `-p mw4` | `VMI_SAT_1A` on `PLATFORM_MW4` | `0xa0d4353471a` | `data/iw10_1a_code.txt`, from `gsc_opcodes_iw10_1a.hpp` |
| `bo7`, for the beta | `VMI_SAT_1A` on `PLATFORM_BO7` | `0xa0d4353471a` | `data/t11_bo7_code.txt` |

The beta of 2026-08 has black ops 7's own map: each of the 22,534 functions in its 616 scripts opens with that map's
`CheckClearParams` or `SafeCreateLocalVariables`. `mw4_1a` has the same magic with other opcodes, and its first
function tells the two apart: a script is `mw4_1a` only where that opens with one of the two opcodes under its map and
not under black ops 7's. acts asks for `-p` instead.

All three have black ops 7's layout, hashes, checksum, `endon` and `waittill`. What differs:

| part | black ops 7 | modern warfare 4 |
| --- | --- | --- |
| defines | `_T11`, `_BLACK_OPS_7` | `_IW10` and `_PC`, on `mw4_1a` `_T11` and `_MODERN_WARFARE_4` |
| a number from -255 to 255 | `GetByte`, `GetNegByte` | the same on `mw4_1b` and `mw4_1a`. `mw4` has neither opcode, so these are `GetUnsignedShort` and `GetNegUnsignedShort` |
| `NegUnsignedLongInteger` | none | on `mw4`. acts names it and neither writes nor reads it. cinnabar reads it, taking it for eight bytes that hold the number without its sign, as the shorter ones do, and writes such a number as `GetLongInteger`, like acts |
| `^=`, `t"x"`, `( a, b )`, `getthread()`, `world.x` | on | refused, or an unknown variable: acts' maps lack the opcodes |
| `builtin [[ f ]]()` | on | the same on `mw4_1a`, refused on `mw4` and `mw4_1b` |
| `devop( n )` | byte `n` as it is | the same, as acts does. Black ops 7's `DevOp( 2 )` is no opcode the three maps name, so a script with it doesn't decompile again |
| `waittillmatch` | `IW_WaitTillMatch` | taken for a builtin, as acts does. The maps have the opcode, but the second byte the game wants after it isn't known |

`mw4` has two bytes each for `GetLongInteger`, `GetUnsignedInteger` and `GetNegUnsignedInteger`. acts picks one at
random each time, and cinnabar always takes the first of its list. A script with a number past 65535 or below -65535
therefore matches acts' bytes, and its checksum, only by chance.

614 of the beta's 616 scripts decompile, and all 614 compile again (2026-12-27). The two others each have an opcode no
map names, `0x7d` in `script_524e8e6beee6f64` and `0x8d` in `script_6166935e9348b0f0`. One script each is too little
to tell what they are.

Compiled for the later versions, 545 of the 614 are accepted by `mw4` and by `mw4_1b`, and 554 by `mw4_1a`. The others use
an opcode the map lacks, mostly `IW_GetAnim`. What is accepted decompiles again, but for the one script with a
`DevOp( 2 )`.

No script of a later version was at hand. The opcodes acts has no name for, which black ops 7's own scripts settled, are
still unknown in the other three maps, so some of the game's scripts may not decompile there.

> [!NOTE]
> cinnabar's output for modern warfare 4 has not been run in the game (2026-12-27).

## The local set fold

acts has `FunctionObject::FoldLocalVariableSets` since `18fb00a7`, called from `OptimizeNodes` when the map has
`SetLocalVariableCached`. It merges a local's `EvalLocalVariableRefCached` and the following `SetVariableField` into one
`SetLocalVariableCached`. Black ops 6's `SetVariableField` only stores through a field or array ref, so without the fold
no local was ever set. A label between the two stops the merge, as acts' `HasRef` does.

The maps of mwiii, its campaign, black ops 7 and modern warfare 4 have this opcode too, so their output changes the same way. `compiler::fold_local_sets` is the port. The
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
  for black ops 7, `_IW10` and `_PC` for modern warfare 4, as empty text;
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
`" 100"` is longer than `N`), defines keep being substituted for the rest of the file and directives stop working. Text
the lexer can't read is skipped along with the next character, and only reported if the compile fails for another
reason.

Anything mwiii's vm or acts doesn't support fails the same way as in acts. That includes classes, `event_handler`,
`...`, `*` and `&` parameters, `===`, `!==`, `<==`, `>==`, `a.(e)`, `&a.b`, `@ns<path>::f`, `nop`, `new`, `compiler::`,
and a thread on a builtin. Black ops 6 and 7 support `event_handler`, `...` and `===`, and anything their maps lack
fails the same way.

## Where it differs from acts

| acts | cinnabar |
| --- | --- |
| `!` is `BoolNot`, which 8b registers as 0x1a and 0x53; acts picks one at random each time (`GetOpCodeId`, a `mt19937` seeded from `random_device`) | always 0x1a, so a script with `!`, `is undefined` or `is not` matches acts' bytes, and its checksum, only by chance |
| the campaign's `IW_RegisterVariable` is 0x2b or 0xa4, at random too | always 0x2b, like all 86,039 of the game's own |
| `self childthread f()` has the flag `0x08` for the campaign, a call to a builtin | `0x01`, as the game's own 282 have it |
| `%name@1`, an animation some campaign scripts have, is a syntax error | the animation of that name |
| a string over 255 characters is refused | taken for the campaign |
| a thread call's param count stands between its opcode and its offset | behind the offset, for mwiii and its campaign, as in all 25,009 and 20,408 of the game's own. In the game a thread called acts' way breaks at its first `wait` |
| a script without `#file` has its `#namespace` for a file namespace, so no call by path finds it | the path of [its name](#the-file-a-script-is), for mwiii and its campaign |
| `#"x"` loses its top bit for mwiii (`Hash64`) | all 64 bits (`Hash64A`), as the game's own have them: the bit is set in 3,842 of 7,739 in multiplayer, and in 2,052 of 4,498 in the campaign. A hash without the bit still reads as its name, for the files of acts and of an older cinnabar |
| a decompile writes a [case's text](#switches) as `#"hash_..."`, which compiles to a comparison that never matches | the text, or `#text"hash_..."` |
| a decompile leaves the file namespace out | writes it as `#file` |
| the text that takes the checksum's digits is held as `"0"`, so a script's own `"0"` turns into those digits, for mwiii: `case "0":` never matches | an entry of its own. A script without a `"0"` has the same bytes |
| a constant condition dividing by zero, or `INT64_MIN / -1`, crashes | `division by zero in a constant expression` |
| `var_`, `event_`, `function_`, `file_`, `namespace_`, `script_` and `hash_` make any name a hash, read up to the first letter that is no hex digit: `ent.script_noteworthy` is the field with the hash 0, `ent.script_delay` with `0xde` | only where the whole rest is hex. `script_noteworthy` and `script_delay` are the fields of that name, and `script_face` is still `0xface` |
| a script in a `#using script_<hash>;` and in a `path::f()` too is included twice | once |
| `builtin::f()` and `&builtin::f` are syntax errors, and `&f` is refused for a function of the game's | they name [the game's own functions](#calls-to-the-games-own-functions) |
| `&path::f` is a syntax error, though acts' own decompile writes it | read as `path::f()` is: the import has the flag of a path, `0x20`, and the script is included |
| `"_encstr_91a318dd"` is that text | the encrypted string of those bytes, which a decompile writes that way, where the first byte is one an encrypted string begins with |
| `( 0, 0, hieght )` with a mistake past the first of a vector's numbers compiles, to code that lacks a value | refused, with the mistake |
| a call with `flat_args(...)` has no mark | the import's flag `0x20`, for black ops 7, as all of the game's own have it. A plain call before it, with the same name and number of arguments, shares its import and leaves it unmarked, there too |
| `( a, b )` and `( a, b, c, d )` are syntax errors | vectors of two and four floats, for black ops |
| `waittillmatch(a, b)` calls a builtin of that name, which the game does not have | its opcodes, for mwiii, its campaign and black ops 7 |
| `profilestart()` and `profilestop()` do too | their opcodes, for black ops 6 and 7 |
| black ops 7's `^=`, `t"x"`, `getthread()` and `devop(n)` are refused, as its map lacks the opcodes, and `world` is an unknown variable | they compile |
| a `#constexpr` that names itself recurses until it crashes | `constexpr x refers to itself` |
| reports `no end for multiline comments` at the last line | reports it at the comment |
| reads `#insert` from its working folder | reads it through `includes` |
| throws on input that isn't utf-8 | the api takes `&str`, and `text_of`, which the command line reads with, keeps every byte |
| sorts more than 32 autoexecs with the same order unstably | sorts them stably |
| reports every syntax error | reports the first, with similar messages (`mismatched input`, `no viable alternative`) |
| gives no position for a link error (a thread on a builtin) | gives the call's position |
| capitalized messages, columns from 0 | lowercase messages, columns from 1 |
| no limits | rejects nesting past 1200 statements and parentheses, expressions more than 4096 deep and statements that compile to over a million instructions |

## Checked against acts

Every test script that acts compiles gives the same bytes in cinnabar, on mwiii and both black ops 6 maps. This
confirms the table order (`order.rs`), that crc_cpp's `crc32` is the standard crc-32 and the zero padding in the import
and export structs. cinnabar also refuses every script acts refuses.

Since then mwiii and its campaign have the game's own place for a thread call's param count, its file namespaces and its
full hashes ([above](#where-it-differs-from-acts)). With these three undone in the output for all the test scripts, dev
and prod, it is the old output again to the byte, but for the checksums (2026-12-26). `tests/jup.rs` holds the
campaign's file to acts' the same way.

The 22 scripts of [cicada](https://github.com/mochilovers/cicada)'s black ops 6 port were checked the same way
(2026-12-13). Compiled with `-g bo6 -p bo6 -DBO6`, every file is the same to the byte. On mwiii every file was the same
but for the byte of each `!`: acts picks `BoolNot`'s id at random from the two the map holds (`GetOpCodeId`,
`utils::data::Rand`), so two acts runs differ there too, with the crcs that follow from it.

The campaign was checked against acts dev-3.4.0 (2026-12-26). The mwiii test scripts come out at the same size, and
differed only in the bytes acts picks at random, the crcs that follow from them and the flag of `self childthread`.
`tests/corpus_jup_sp` keeps one of acts' files, from a run whose picks were cinnabar's.

Black ops 7 was checked against kronos' acts (dev-3.3.0), before the [fold](#the-local-set-fold). The test scripts and kronos' 12 scripts (2026-12-23,
`-DBO7`) give the same bytes, and each decompile compiles back to them. That acts version is older and rejects
`#static_assert`, which cinnabar accepts for every game. The test scripts were made again with acts dev-3.4.0, which
folds, and give the same bytes (2026-12-27).

There may still be rare syntax, not covered by any test script, that antlr parses differently than cinnabar. A struct
value used as a statement is one example.

To compare again, build acts, add the script and acts' output to `tests/corpus_bo6` like the others, add its name to
`cases()` in `tests/bo6.rs` and run the test. The command line writes the same bytes, so `cmp` on the two files works
too.

```text
acts gscc -g bo6 -p bo6 --name custom_scripts/x.gsc -o tests/corpus_bo6/x.bo6 x.gsc
cargo test --test bo6
```
