# Workspace

`cinnabar::sense` reads a folder of scripts and a game's script dump without compiling anything. It finds where each
function is, where each call goes and what is wrong across files, and it can make some changes for you. It is a port of
[GSCLSP](https://github.com/Lierrmm/GSCLSP) by Lierrmm and mjkzy (`licenses/gsclsp`), including its lexer, file scan,
indexer and resolution order. Since it only reads text, it also works on unfinished scripts and on dumps where every
name is hashed. Use the compiler for grammar errors.

## Contents

- [Parts](#parts)
- [Engine names](#engine-names)
- [Problems](#problems)
- [Changes](#changes)

## Parts

| part | file | does |
| --- | --- | --- |
| lexer | `src/sense/lex.rs` | reads everything in one pass without rejecting any input, and records where each token is. A path's backslashes are part of the name, a `#` at the start of a line makes it a directive, and `/@ @/` is a comment. `uncommented` blanks every comment but keeps lines and bytes in place |
| scan | `src/sense/scan.rs` | collects what a script declares, ignoring comments. That means functions, includes, usings, inlines, its namespace, the path it replaces, `level.` fields, `#define`s and names set outside functions |
| index | `src/sense/index.rs` | reads every script of a workspace and a game dump once, and records who defines what, what each include leads to, which files make up a namespace and where each call goes. `Index::of` a [context](api.md#a-context) knows the builtins its caller added and not those it removed |
| ask | `src/sense/ask.rs` | go to definition, hover, completion and find all uses of a function |
| problems | `src/sense/problems.rs` | problems that need the whole workspace to find ([below](#problems)) |
| fix | `src/sense/fix.rs` | adds a missing include or renames a function. It returns edits and writes nothing itself |

Calls resolve in the same order as GSCLSP. First the file's own functions, then the engine's, a qualified target, the
file's includes, its usings, and finally any script that has the name, in games that allow it.

For `#ifdef`s, each script records the lines its game never reads (`File::dead`, `inactive`). A function, macro or
field defined in more than one branch is the one the game reads. A variable or constant set in each branch counts as
set once, and a return in each branch doesn't leave unreachable code. `branches` returns each `#ifdef` branch with its
directive, contents, nested branches and whether the game reads it, so an editor can fold them.

Functions, macros, fields, names set outside functions and variables keep their comment for hover. That is the comment
above them (`/@ @/`, `/* */` or `//` lines), or else one after them on the same line.

## Engine names

Engine names are picked the way GSCLSP picks them. Games that gsc-tool supports use its tables. Older games use call of
duty 4's documented list, which has each argument's description and how often stock scripts call each function. Other
games borrow the names from that list. All of it is in `data/` and nothing is downloaded
([where the tables came from](source.md#where-the-tables-came-from)).

mwiii has its own names, from acts' list and the game's scripts. Black ops 6 and 7 have those their scripts call, which
is not every one the engine has, so a call that matches none of them isn't marked.

The supported games (`sense::GAMES`) are iw3, iw4, iw5, iw6, iw7, iw8, iw8_120, iw9, s1, s2, s4, t4, t5, t6, t7, t8, t9,
h1, h2, jup, jup_sp, bo6, bo6_v1, bo7, mw4, mw4_1b and mw4_1a.

## Problems

These are GSCLSP's checks under their own codes, followed by cinnabar's. They are tested against auroramod's notes on
gsc script errors. A call is only reported as unresolved when the index has enough to know. A workspace opened without
its game dump, or a script that includes something not indexed, isn't marked. Grammar errors, such as a missing `;`,
are left to `cinnabar::check`. Comments are never treated as code, so a commented out `if`, `#ifdef` or `/#` is ignored.

| code | when | mute |
| --- | --- | --- |
| `gsclsp.unresolvedFunction` | no script or engine function matches a call | never |
| `gsclsp.invalidBuiltinArgCount` | an engine function gets too few or too many arguments | `arity`, `builtin-args` |
| `gsclsp.recursiveFunction` | a function calls itself | `recursive` |
| `gsclsp.earlyReturn` | there is code after a return | `early-return`, `unreachable` |
| `gsclsp.missingAnimtree` | `#animtree` is used with no tree | never |
| `gsclsp.constReassignment` | a constant is set again | `const` |
| `gsclsp.variableShadowsNamespace` | a variable has the same name as a namespace the file uses | `shadowed-namespace` |
| `gsclsp.misleadingIndentation` | a line is indented like part of an `if` but isn't | `braces` |
| `cinnabar.outOfReach` | a call to another script's function without an include or path | `out-of-reach`, `not-included` |
| `cinnabar.loopWait` | an endless loop with no wait, which the game stops as an infinite loop | `loop-wait`, `infinite-loop` |
| `cinnabar.threadLeak` | an endless loop or single waittill with no endon that the game ending would trigger | `thread-leak`, `no-endon` |
| `cinnabar.playerThread` | a player thread without `self endon( "disconnect" )` | `player-thread`, `disconnect` |
| `cinnabar.tooManyArgs` | a script function gets more arguments than it takes (the game's `checkclearparams`) | `too-many-args` |
| `cinnabar.neverSet` | a variable is read but never set | `never-set`, `undefined` |

To mute a problem, put `// gsclsp-disable: <word>, <word>` on the line above it, or in the file's first comments to
mute it for the whole file. `all` mutes everything that can be muted.

## Changes

`sense::fix` offers two changes, each returned as edits:

- `include_for` adds the include for a function that isn't reachable, after the last include. On namespace games it
  adds a `#using` and puts the namespace on the call.
- `rename` renames a function where it is defined and everywhere it is used (`uses`). It only changes calls that
  resolve to that function, not every matching name. `rename_doubt` says why a rename isn't possible.
