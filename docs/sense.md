# Workspace

> a folder of scripts and a game's dump read whole without compiling: where each function is, where a call ends up,
> what is wrong across files, and what a workspace can change

`cinnabar::sense` is a port of [GSCLSP](https://github.com/Lierrmm/GSCLSP) by Lierrmm and mjkzy (`licenses/gsclsp`):
its lexer, its scan of a file, its indexer and its order of resolution. It reads text and never compiles, so a script
half written, or dumped from a game with every name hashed, reads the same; the compiler beside it still says what the
grammar forbids.

## Contents

- [Parts](#parts)
- [Engine names](#engine-names)
- [Problems](#problems)
- [Changes](#changes)

## Parts

| part | file | does |
| --- | --- | --- |
| lexer | `src/sense/lex.rs` | one pass, nothing refused, every token with where it is; a path's backslashes are part of a name, a `#` first on its line takes the line as a directive, `/@ @/` is a comment; `uncommented` blanks every comment with its lines and bytes kept, for what reads a line at a time |
| scan | `src/sense/scan.rs` | what a script declares, line by line over its code alone (a comment declares, sets and opens nothing, wherever it begins): functions, includes, usings, inlines, its namespace, the path it stands in for, `level.` fields, `#define`s, names set outside any function |
| index | `src/sense/index.rs` | every script of a workspace and of a game's dump, read once: who defines what, what an include leads to, which files hold a namespace, where a call ends up |
| ask | `src/sense/ask.rs` | definition, hover, completion and every use of a function, by where each resolves |
| problems | `src/sense/problems.rs` | what only a workspace can say is wrong ([below](#problems)) |
| fix | `src/sense/fix.rs` | an include to add and a function renamed, as edits; nothing here writes |

A call resolves in GSCLSP's order: the file's own functions, the engine's, a qualified target, what the file includes,
what it uses, and for the games that allow it any script that has the name. Each script keeps the lines its index's
game never reads (`File::dead`, `inactive`): a function, a macro or a field an `#ifdef` gives in more than one branch
is the one the game reads, a variable or constant set in each branch is set once, and a return in each branch leaves
nothing unreached. `branches` gives each `#ifdef` branch whole (its directive, what is under it to its next
directive, nested ones inside, whether the game reads it), for an editor to fold. A function, a macro, a field, a name
set outside any function and a variable carry the comment
above them (a `/@ @/` block rendered, a `/* */` block, `//` lines), else one after them on their line, for hover.

## Engine names

Each game's engine names are read as GSCLSP picks them: gsc-tool's tables for the games it keeps, call of duty 4's
documented list (GSCLSP's own, with each argument's words and how often stock scripts call each) for the older ones
and as words lent to the rest, shipped here rather than fetched (`data/`, [where the tables came from](source.md#where-the-tables-came-from)).

The games it reads (`sense::GAMES`): iw3, iw4, iw5, iw6, iw7, iw8, iw9, s1, s2, s4, t4, t5, t6, t7, t8, t9, h1, h2 and
jup.

## Problems

GSCLSP's checks under their own codes, then cinnabar's own, held to auroramod's word on gsc's script errors. A call is
called unresolved only where the index could know better: a workspace opened without its game's dump, or a script
that includes one the index has not read, is not marked for it. A missing `;` and every other mistake of grammar are
left to `cinnabar::check`. What a comment holds is never code: a commented out `if` and the `*/` under it are no
statement, nor is an `#ifdef` or a `/#` written inside one.

| code | when | mute |
| --- | --- | --- |
| `gsclsp.unresolvedFunction` | a call no script and no engine answers | never |
| `gsclsp.invalidBuiltinArgCount` | an engine function given too few or too many arguments | `arity`, `builtin-args` |
| `gsclsp.recursiveFunction` | a function that calls itself | `recursive` |
| `gsclsp.earlyReturn` | code under a return | `early-return`, `unreachable` |
| `gsclsp.missingAnimtree` | `#animtree` with no tree | never |
| `gsclsp.constReassignment` | a constant set again | `const` |
| `gsclsp.variableShadowsNamespace` | a variable named like a namespace the file uses | `shadowed-namespace` |
| `gsclsp.misleadingIndentation` | a line that looks like part of an `if` it is not part of | `braces` |
| `cinnabar.entityThread` | on mwiii, `ent thread name( … )`, which compiles and then misbehaves in the game | `entity-thread` |
| `cinnabar.outOfReach` | a call to a function another script defines, which this one neither includes nor names by path | `out-of-reach`, `not-included` |
| `cinnabar.loopWait` | an endless loop with nothing in it that waits, which the game stops as an infinite loop | `loop-wait`, `infinite-loop` |
| `cinnabar.threadLeak` | a thread nothing ends: an endless loop or a lone waittill with no endon the game's end can send | `thread-leak`, `no-endon` |
| `cinnabar.playerThread` | a player's thread with no `self endon( "disconnect" )` | `player-thread`, `disconnect` |
| `cinnabar.tooManyArgs` | a script's function given more arguments than it takes, the game's own `checkclearparams` | `too-many-args` |
| `cinnabar.neverSet` | a variable a function reads and never sets | `never-set`, `undefined` |

A mute is `// gsclsp-disable: <word>, <word>` above a line, or in a file's first comments for the whole file; `all`
mutes every one that can be muted.

## Changes

`sense::fix` offers what a workspace can change, each as edits for whoever writes them:

- `include_for`: the include that brings into reach a function no script in reach defines, placed after the last one
  (a `#using` and the namespace's call on the namespace games);
- `rename`: a function renamed in the script that defines it and at every use that resolves to it (`uses`), never by a
  name alone; `rename_doubt` says why one can not be.
