# Open issues

> what cinnabar still gets wrong with the games' own compiled scripts, why, and what would settle it

## Contents

- [Where it stands](#where-it-stands)
- [Scripts that do not compile again](#scripts-that-do-not-compile-again)
- [A negative case](#a-negative-case)
- [WWII names](#wwii-names)
- [Modern warfare iii's own scripts](#modern-warfare-iiis-own-scripts)
- [Black ops 7's own scripts](#black-ops-7s-own-scripts)
- [A goto out of a switch](#a-goto-out-of-a-switch)

Measured on compiled scripts dumped from the games, which are not in the repo. "gsc-tool" is its `main` branch at
`bc3a9b8`, and `old_code` the branch cinnabar's iw8, iw9 and s4 are ported from ([source](source.md#how-it-is-built)).
Nothing here was tried inside a game, but for what [mwiii's part](#modern-warfare-iiis-own-scripts) says.

## Where it stands

| game | scripts | decompile | compile again |
| --- | --- | --- | --- |
| iw8, game version 1.69 | 3100 | all | all |
| s4 | 2390 | all | 2386 |
| iw9 | 2923 | all | all of 2772: some scripts are there twice, in two containers |
| iw9, the campaign | 1209 | all | all |

Every script that compiles again has the same calls, builtins, fields, strings and animations as the game's, and its
jumps take the same ways through it.

## Scripts that do not compile again

Four in all, of s4.

`scripts/common/trigger`, `scripts/common/omnvars_shared`, `hashed/script_909b25045be2bdf8` and
`hashed/script_e6b584dded79d75b` were compiled for another version of vanguard, whose builtins have other ids. What
walks an array there is `0x22` and `0x24`, where every other script has `0x9b` and `0xb1`, `getfirstarraykey` and
`getnextarraykey`. So a `foreach` comes back as a `for` with `_func_0022` in it and `__asm_var_clear( 2 )` after it,
which no source can say, and the other builtins have wrong names: `botclearscriptgoal` in `trigger`, for one. The game
would call the wrong ones too, if it runs these scripts.

To settle it: the function table of that version.

## A negative case

`case -1:` compiled for iw5 or iw8 may never match in the game. gsc-tool writes its word as `0x17fffff`. In the code of
iw6, iw7, iw8_120, s1, s2, s4, h1 and h2 the game adds `0x800000` to the value it looks for and keeps 24 bits of it,
`0x7fffff`, so for those cinnabar writes that word. iw5 and iw8, game version 1.69, most likely do the same, but none of
their scripts here has a negative case and neither game's code was here to read, so they keep gsc-tool's word.

To settle it: a script of either game with a negative case, its code, or `case -1:` tried in it with both words.

## WWII names

cinnabar's s2 tables are gsc-tool's at `1ce127f1`. Its `cd67abd` changed them, by its own words with tokens checked
against the retail game:

| what | cinnabar | gsc-tool |
| --- | --- | --- |
| tokens | 826 rows | 855 rows: 66 names more, 36 of cinnabar's gone, `printonteam` with one id and not two |
| function `0x2d2` | `isdefined`, a second id of it | `_func_2D2` |

No name both have compiles to another id. The 36 gone, `giveloadout`, `getrankxp` and `scoreinfo` among them, would be
written as strings and no longer as ids.

To settle it: compiled scripts of the game, to see which ids they use, as was done for
[iw8](testing.md#against-gsc-tool). Then `tools/tables.py --old` on a newer checkout, and `tests/golden_older.txt`
again.

s4 has names left out as well, for [a reason of its own](source.md#where-the-tables-came-from).

## Modern warfare iii's own scripts

All 3083 of multiplayer decompile, and all of them compile again (2026-12-26). Both files were read side by side, the
game's and the one compiled again, down each side of every jump. In all of the 67,669 functions they make the same
calls, writes, waits and returns in the same order, but for what stands here:

- Seven functions set their parameters' defaults in another order than the parameters have. None of them reads another,
  so the decompile writes `f( a = 1, b = 2 )` all the same.
- `function_6ab3fa08604ded12` of `script_14183df6f9af8737` pushes a 0 that nothing takes, which no source says.
- `function_4c3b4b4059b45fba` of `script_222f62686867436a` calls `callback::callback` with one argument, where the
  call's import gives two. The decompile has the one.

3015 scripts have all the calls of the game's file, leaving out how a `foreach` walks its array. The other 68 lack some
that nothing can reach: a decompile leaves out what follows a `return`, and a compile the inside of an `if ( false )`.

Three scripts have a hole in the game's own bytes, one each:

| script | what the bytes lack | the decompile |
| --- | --- | --- |
| `script_7b2517368c79e5bc` | the value of `level.commonitem.itemcallbacks[ itemtype ] =` | `undefined /* no value in the file */` |
| `script_b6e69ac53e6ee66` | the value after the `:` of a `?:` | the same |
| `script_3aacf02225ca0da5` | the object `.index` is read from, right after a method call | `( x getlinkedscriptableinstance() ).index`, which fits the three arguments the import gives |

In the first two a struct is wanted, and `{}` is nowhere in the 3083 scripts, where `[]` stands 12,040 times. The game's
compiler may write nothing for it.

All 1788 of the campaign decompile and compile again too, and their 43,889 functions do the same, but for a few with
their defaults in another order and two that push a value nothing takes. 1766 scripts have all the calls of the game's
file, and the other 22 lack calls nothing can reach.

Tried in the game, in multiplayer (2026-12-26): thread calls in every form, calls by path into scripts without a
`#file`, the full `#"x"` ([mwiii](mwiii.md#where-it-differs-from-acts)), and a table compiled from
[`case #text"..."`](mwiii.md#switches) with texts, hashes and numbers. `case -1:` and numbers past 32 bits were among
them, `5000000000` and its negative, and `4294967295` was told from `-1`. 16 large scripts of the game's own, decompiled
and compiled again as they came, ran a match without a script error. So did 1,329 at once, and 1,345 at once as a
release build.

Not tried: the campaign with any of these. Its own scripts have the same bytes there, but nobody has read how its vm
finds a row, and two of its tables have [a -1 in 32 bits](mwiii.md#switches).

A `case` of a text the file doesn't have elsewhere is its hash in a decompile, and compiles to such a table. Even with
every text people have found learned, 759 cases of multiplayer, 70 of the campaign and 2,953 of black ops 7 stay hashes.

The game's compiler drops the caller of `self f()` and `self thread f()` where `f` is a script's function. Only the kind
in the call's import tells them from `f()` and `thread f()`: 23,740 and 7,048 of multiplayer's calls are written that
way, and black ops 7 does the same. A decompile shows them without the `self`, like acts'. They mean the same, but the
source most likely said `self`. With it, a compile would write a longer call than the game's, as acts does.

## Black ops 7's own scripts

All 4680 of a dump of 2026-10-17 decompile, and all of them compile again (2026-12-26). Their 120,257 functions do the
same as the game's, down each side of every jump, but for a few with their defaults in another order. 4613 scripts have
all the calls of the game's file, and the other 67 lack some that nothing can reach. Left out of that: the game's
`foreach` walks `getarraykeys(a)`, and cinnabar's `getfirstarraykey` and `getnextarraykey`, as acts writes it. The game
has both and uses them in a few scripts. And where a function returns a value, the game reads it before it stops the
profiler, and a decompile shows `profilestop();` first.

`waittillmatch` compiles for mwiii and black ops 7. Black ops 6 has the opcode, but what follows it is known from the
other two alone, and none of its own compiled scripts were here to read, so there it is still taken for a builtin.
`( a, b )` of anything but numbers is refused for it, as its map has no name for that opcode.

## A goto out of a switch

For mwiii and black ops 6 and 7, a script with a `goto` out of a `switch` to a place past the `if` around it compiles,
but does not decompile: `a conditional jump at 0x1e to 0x3a was left unshaped`. acts compiles a `switch` to comparisons
and marks no end, so the `goto` reads like the `break` of a longer `switch`.

```
if ( a )
{
    switch ( p )
    {
        case 0:
            goto out;
    }

    iprintln( a );
}

iprintln( p );
out:
```

None of the games' own scripts here has it. Of 30,000 random scripts full of `goto`, 53 failed with that message
(2026-12-26). The shortest comes down to the one above, and the others were not looked into.
