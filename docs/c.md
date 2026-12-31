# In a c or c++ project

> cinnabar linked into another program: a c header, a c++ one over it, and the lines that add it to cmake or premake

## Contents

- [Add it](#add-it)
- [In c++](#in-c)
- [In c](#in-c-1)
- [Builtins of your own](#builtins-of-your-own)
- [Names](#names)
- [Includes](#includes)
- [Every call](#every-call)
- [What links with what](#what-links-with-what)
- [What it leaves out](#what-it-leaves-out)
- [The header](#the-header)

It is the `capi` crate over the rust library: a static library or a dll with plain c functions, `cinnabar.h`, and
`cinnabar.hpp`, one c++17 header over those. Coming from gsc-tool: [gsc-tool.md](gsc-tool.md).

It is built from source with [rust](https://rustup.rs) 1.101 or later (`rustup update`), which the machine that builds
the program needs and the one that runs it does not. A 32-bit build needs its target once: `rustup target add
i686-pc-windows-msvc`. The first build fetches six small crates from crates.io, none with c in it, at the versions
`Cargo.lock` names. For a machine with no network, `cargo fetch --locked` in cinnabar's folder gets them ahead. What is
built holds no path of the machine that built it.

> [!IMPORTANT]
> cinnabar is gpl-3.0, as gsc-tool is. A program that links it, static or dll, and is given to others has to be given
> under terms the gpl allows.

## Add it

### CMake

With cinnabar in a folder of the project, a submodule for one:

```cmake
add_subdirectory(deps/cinnabar)
target_link_libraries(mod PRIVATE cinnabar::cinnabar)
```

Or fetched:

```cmake
include(FetchContent)
FetchContent_Declare(cinnabar GIT_REPOSITORY https://github.com/mochilovers/cinnabar GIT_TAG main)
FetchContent_MakeAvailable(cinnabar)
target_link_libraries(mod PRIVATE cinnabar::cinnabar)
```

The build runs cargo for the target the project's compiler makes, and again when cinnabar's source changes. A missing
cargo or a missing rust target is said when cmake configures, with what to install. cmake 3.21 or later; the options
are cache variables, and one the project `set()` before the `add_subdirectory` counts the same. The c++ in what links
cinnabar is compiled as c++17 or later, whatever the project asks for.

| option | does |
| --- | --- |
| `CINNABAR_SHARED` | `cinnabar::cinnabar` is `cinnabar_c.dll` and not the static library; `cinnabar::static` and `cinnabar::shared` are always there |
| `CINNABAR_TARGET` | the rust target, where the one picked from the compiler is not it |
| `CINNABAR_CARGO_DIR` | where cargo builds; build folders that share one build cinnabar once |
| `CINNABAR_TESTS` | builds `capi/tests`, for `ctest` |

The dll has to stand beside the program: `$<TARGET_RUNTIME_DLLS:mod>` is it (`capi/examples/cmake`). A static library
of the project's own that links cinnabar does not hold it: what links that one links cinnabar too, which cmake does by
itself within a build, and not for a library that is installed or exported.

### Premake

```lua
include "deps/cinnabar/capi/cinnabar.lua"

workspace "mod"
    configurations { "Debug", "Release" }
    architecture "x86_64"
    cppdialect "C++17"

project "mod"
    kind "SharedLib"
    files { "src/**.cpp" }
    cinnabar.import()

cinnabar.project()
```

`cinnabar.import()` in each project that uses it, `cinnabar.project()` once, last. The first links the static library
and adds its header's folder, the second is a makefile project that runs cargo first. `cinnabar.includes()` is the
folder alone. The architecture picks the rust target, `x86_64`, `x86` or `ARM64`, and is set on the workspace, since
cinnabar's own project needs it too. Visual studio and `gmake` with mingw's gcc both work.

### Anything else

```text
cargo rustc --lib --release --package cinnabar-c --crate-type staticlib,cdylib --target x86_64-pc-windows-msvc
```

It writes `target/x86_64-pc-windows-msvc/release/cinnabar_c.lib`, `cinnabar_c.dll` and the dll's `cinnabar_c.dll.lib`.
The headers are in `capi/include`. Beside the static library link `kernel32 ntdll userenv ws2_32 dbghelp
synchronization`. A `RUSTFLAGS` in the environment takes the place of the flags in `.cargo/config.toml`, and the dll
then needs the c runtime's own dlls; the cmake and premake builds give that flag themselves. A plain `cargo build` works
too, but makes a `cinnabar_c.lib` of 76 mb in place of 31: it also builds the rust library [another
crate](#with-another-rust-library) takes, and rust then leaves out the link time optimization.

### With another rust library

One program can't link two rust static libraries with msvc, since each holds rust's own library. Build one crate that
holds both, and link that one alone. With cinnabar in `deps/cinnabar` and the other library in `deps/other`, its
`Cargo.toml` is

```toml
[package]
name = "together"
version = "0.1.0"
edition = "2024"

[lib]
crate-type = ["staticlib"]

[dependencies]
cinnabar-c = { path = "../cinnabar/capi" }
other = { path = "../other" }

[profile.release]
lto = "fat"
codegen-units = 1
```

and its `src/lib.rs` names both, since rust leaves out a crate nothing names:

```rust
use cinnabar_c as _;
use other as _;
```

```text
cargo rustc --lib --release --target x86_64-pc-windows-msvc -- -C target-feature=+crt-static
```

- Every `cinnabar_*` function is in `together.lib` as in `cinnabar_c.lib`. The headers, the libraries to link beside it
  and the c runtimes it goes with are the same, and so is what is said here about calling it.
- The other library needs `rlib` or `lib` among its `crate-type`s, as cinnabar has, and its own functions stay as they
  are.
- The profile is the one of the crate that is built, so cinnabar's own counts for nothing here. Leave `panic` as it is:
  with `"abort"` a panic ends the program and is no `CINNABAR_INTERNAL`.
- From cmake or premake, build it with cargo as a step of your own, in place of cinnabar's files. Do not link
  `cinnabar::cinnabar` beside it.

`capi/examples/together` is such a crate, with a function of its own in place of the other library.

## In c++

```cpp
#include <cinnabar.hpp>

cinnabar::context gsc(cinnabar::game::iw5);
gsc.add_function("mymod_print", 0x7F00);
gsc.add_method("mymod_heal", 0x9F00);

try
{
    const cinnabar::script made = gsc.compile(source, "maps/mp/mymod.gsc", {}, [&](std::string_view name) {
        return name == "maps/mp/_lib.gsc" ? cinnabar::include::source(library) : cinnabar::include::missing();
    });
    load(made.bytecode().data(), made.bytecode().size(), made.stack().data(), made.stack().size());
}
catch (const cinnabar::error& error)
{
    log("%u:%u: %s", error.line(), error.col(), error.what());
}

const std::string text = gsc.decompile(cinnabar::script(bytecode, stack));
```

- A failure throws `cinnabar::error`: `what()` in words, `status()`, and `line()` and `col()` for a mistake in a
  script, 0 for any other failure. `check` gives a script's mistake back as a `std::optional<mistake>`.
- `bytecode()`, `stack()` and `devmap()` are `cinnabar::bytes`, a pointer and a size into the script, which they keep:
  the bytes are good for as long as they are held, the script gone or not, and so are those of a zone's `scripts()`.
  `copy()` makes a vector. Where cinnabar takes a `bytes` it takes any container of bytes, and keeps none of it.
- An exception thrown by the reader comes out of `compile`, `check` or `functions` as it was thrown.
- `script::open` reads a `.gscbin`, a `.gscc` or a black ops object, and `context::file` writes a `.gscbin` or `.gscc`.
- `context::assembly` is each function's instructions, with their offset, size, name, operands, line and column;
  `at(offset)` is the one that holds a byte. A routine, an instruction and a list of them keep the assembly alive, and
  the words read out of one are good for as long as any of those is.
- `decompile_object` and `disassemble_object` read a black ops 3, 4 or cold war object, and `cinnabar::zone` takes the
  scripts out of a fastfile.

`capi/examples` is a small mod and a program that loads it, for cmake and for premake.

## In c

```c
#include <cinnabar.h>

cinnabar_context *gsc = cinnabar_context_new(CINNABAR_H1);
cinnabar_add(gsc, CINNABAR_FUNCTION, "mymod_print", CINNABAR_NUL, CINNABAR_ANY, NULL, NULL);

cinnabar_script *made = NULL;
cinnabar_fault *fault = NULL;
cinnabar_options options = { sizeof(options) };
options.include = read_file;
options.user = &files;
if (cinnabar_compile(gsc, source, CINNABAR_NUL, "maps/mp/mymod.gsc", CINNABAR_NUL, &options, &made, &fault) == CINNABAR_OK)
{
    size_t size;
    const uint8_t *bytecode = cinnabar_script_data(made, CINNABAR_BYTECODE, &size);
}
else
{
    printf("%u:%u: %s\n", cinnabar_fault_line(fault), cinnabar_fault_col(fault), cinnabar_fault_said(fault, NULL));
}
cinnabar_fault_free(fault);
cinnabar_script_free(made);
cinnabar_context_free(gsc);
```

| about | rule |
| --- | --- |
| memory | what a call makes through a `**` is the caller's, freed by its own `cinnabar_*_free`, which takes null; a pointer read out of one lives as long as it does; nothing given to a call is kept after it, and no memory is freed by one side that the other made |
| text | a pointer and a size in bytes, or `CINNABAR_NUL` for up to the nul; a null is empty text with a size of 0 and a misuse with any other; text that comes back ends in a nul its size does not count |
| encoding | utf-8, and each byte that is not utf-8 kept as it is both ways, so a latin-1 script compiles and reads back as its own bytes |
| bytes | always with their size: `CINNABAR_NUL` is refused |
| a failure | a `cinnabar_status`, and where asked for a `cinnabar_fault` with its words, its line and its column; a script's mistake has both from 1, `1:1` where it has no better place, and any other failure has 0; on success the fault is set to null |
| a misuse | a null, a number that means nothing or options with no size give `CINNABAR_MISUSE` in words |
| a panic | stops at the library and comes back as `CINNABAR_INTERNAL`, or as the 0 or null of a call that gives no status |
| threads | any number may use one context at once; `cinnabar_add`, `_remove`, `_learn` and `_share` are safe beside a compile, which goes on with the names it began with; a script, an assembly and a zone are read only; free a thing when nobody uses it |
| the include callback | runs on the thread that called, during the call; it may use any context, that one too; it must return, so no `longjmp` and no exception out of it |
| the stack | a compile and a decompile need a deep one, and run on one of their own where the caller's is small ([api](api.md#threads-and-the-stack)). On windows the calling thread is a fiber for that long, so don't keep a `GetCurrentFiber()` of the include callback's. In a 32-bit program a fiber of your own needs `FIBER_FLAG_FLOAT_SWITCH`, or the call resets its floating-point control words |
| `DllMain` | a compile and a decompile work there as a dll is loaded, and as `FreeLibrary` unloads it. Not as the process ends: a thread windows stopped may hold a lock they wait for |
| the compiler | `cinnabar.h` wants c99, `cinnabar.hpp` c++17; the calls and the callbacks are plain c ones (`__cdecl`), so a 32-bit project built with `/Gz` or `/Gr` can't use the header |

A `cinnabar_define` with no text, a null, is a `-D` flag as the game's own tool reads it: `NAME` is `1` for an iw game
and empty for the others, `NAME=text` is that text. With a text, empty or not, the name expands to it. In c++ the two
are `{ "NAME" }` and `{ "NAME", "text" }`.

`cinnabar_options` begins with its own size, so a program built with an older header goes on working with a newer
library. `cinnabar_abi()` is the library's `CINNABAR_ABI`, which goes up when a function or a struct changes in a way
an older program would misread; one that loads the dll itself compares the two. Functions, statuses, games and kinds
are only added to between.

| status | when |
| --- | --- |
| `CINNABAR_OK` | done |
| `CINNABAR_MISTAKE` | the script has a mistake |
| `CINNABAR_UNREADABLE` | the bytes given are not what was asked for |
| `CINNABAR_UNKNOWN` | no such name |
| `CINNABAR_TAKEN` | the name is defined already |
| `CINNABAR_UNFIT` | no script can write the name |
| `CINNABAR_RANGE` | the id does not fit the game |
| `CINNABAR_HASHED` | the game hashes the name, to another id |
| `CINNABAR_FIXED` | the game takes no names of that kind |
| `CINNABAR_FULL` | no id is left after the last |
| `CINNABAR_MISUSE` | the call itself is wrong |
| `CINNABAR_INTERNAL` | a bug in cinnabar, or no memory for the stack it runs on |

## Builtins of your own

`add` gives a context a function or a method the game's table lacks; compile, check, the listing, the assembly and the
decompile all know it from then on. Without an id it takes the first one after the last the table and the context
hold, or the name's hash where the game hashes its builtins. Every case, by game: [api](api.md#builtins-of-your-own).

The id is what the engine looks the function up by, so register the same one there.

## Names

`id` is the number of a name and `name` the name of a number, or nothing; `shown` is what a decompile would write for
the number, a stand-in like `_func_7F00` where nobody knows it; `names` lists every one. The kinds, and which games
have them: [api](api.md#names).

mwii, mwiii and black ops scripts hold only hashes, and the library has no list of the names behind them: a decompile
writes a stand-in for each, but for mwii's builtins. `learn` takes names, a name a line, and the decompile, the listing
and `name` use them.
`share` gives one context's learned list to another with nothing copied, in place of its own; what was added to either
stays where it was. `decompile_object` and `disassemble_object` take a context for its learned names, for black ops 3, 4
and cold war.

## Includes

The reader is asked for `#include maps\mp\_lib;` as `maps/mp/_lib.gsc`, `.csc` for a client script, for `#inline` as
`.gsh`, and for mwiii's and black ops' `#insert` by the path as written. It answers with one of:

| c | c++ | is |
| --- | --- | --- |
| nothing called | `include::missing()` | not there: a mistake at the line that asked |
| `cinnabar_include_source` | `include::source` | its text |
| `cinnabar_include_script`, `_compiled` | `include::compiled` | it compiled, by bytecode and stack, as a game's own scripts are found |
| `cinnabar_include_functions` | `include::functions` | the names of its functions, one a line |
| `cinnabar_include_refuse` | `include::refused` | a mistake at the line that asked, in these words |

An `#include` takes any of them, and only the names of the functions are read from it. `functions` gives those of a
source, to keep in place of reading a file again for each script that includes it.

## Every call

Those that say `status` give a `cinnabar_status`. The place for a `cinnabar_fault *` may be null, and so may any other
place for an answer but that of the thing made.

| about cinnabar | does |
| --- | --- |
| `cinnabar_abi` | the `CINNABAR_ABI` the library was built with |
| `cinnabar_version` | its version, `0.4.6` |
| `cinnabar_game_name`, `cinnabar_game_from_name` | a game's name, null for a number that is none; the game of a name, any `Game::from_name` takes (`mwr`), 0 for one that is none |
| `cinnabar_kind_name`, `cinnabar_kind_from_name` | the same for a kind of name |

| a context | does |
| --- | --- |
| `cinnabar_context_new` | one for a game, null for a number that is none |
| `cinnabar_context_copy` | another that knows the same, each its own from then on |
| `cinnabar_context_free` | frees it |
| `cinnabar_context_game` | its game |
| `cinnabar_add` | status; gives it a name of a kind, with an id or `CINNABAR_ANY`, and the id it has into `given` |
| `cinnabar_remove` | status; takes a name out, and the id it had into `id` |
| `cinnabar_learn` | adds names to its learned list, one a line, and says how many it kept |
| `cinnabar_share` | gives it another's learned list in place of its own |
| `cinnabar_id` | status; the id of a name |
| `cinnabar_name` | the name of an id |
| `cinnabar_shown` | the same, or the stand-in a decompile writes |
| `cinnabar_names` | calls `each` with every name of a kind and its id, sorted by id, until it returns false; gives how many there are, whether or not all were called; `each` may be null |

`cinnabar_name` and `cinnabar_shown` write into `to`, which holds `size` bytes, as much as fits and a nul, and return
the whole length without the nul: 0 is no name, and `size` or more means it was cut. With `to` null they only measure.

| a script | does |
| --- | --- |
| `cinnabar_compile` | status; a source into a script. `name` is the script's own in the game, `__FILE__`, and may be empty; for mwiii it is also [the file calls by path look for](mwiii.md#the-file-a-script-is); the options may be null |
| `cinnabar_check` | status; the source's first mistake, with nothing made |
| `cinnabar_functions` | status; the names of the functions a source defines, one a line |
| `cinnabar_script_new` | status; a script from bytecode, a stack and a devmap, the last two empty where the game has none |
| `cinnabar_script_open` | status; one from a `.gscbin`, a `.gscc` or a black ops object, whole |
| `cinnabar_script_free` | frees it |
| `cinnabar_script_data` | its `CINNABAR_BYTECODE`, `CINNABAR_STACK` or `CINNABAR_DEVMAP`; for mwiii and black ops the bytecode is the whole `.gscc` |
| `cinnabar_script_file` | status; the `.gscbin` or `.gscc` it is written as |
| `cinnabar_decompile` | status; its source |
| `cinnabar_disassemble` | status; its listing |

| what a reader answers with | does |
| --- | --- |
| `cinnabar_include_source`, `cinnabar_include_script`, `cinnabar_include_compiled`, `cinnabar_include_functions`, `cinnabar_include_refuse` | [the table above](#includes); called again, the last counts |

| an assembly | does |
| --- | --- |
| `cinnabar_assembly_new` | status; reads a script's instructions |
| `cinnabar_assembly_free` | frees it |
| `cinnabar_assembly_routines` | its functions as an array: `first` and `count` are its instructions' place in the other |
| `cinnabar_assembly_instructions` | every instruction as an array, in order; `routine` is its function's place in the first |
| `cinnabar_assembly_at` | the instruction that holds a byte of the bytecode, or null |

| a black ops 3, 4 or cold war object, a fastfile | does |
| --- | --- |
| `cinnabar_object_decompile`, `cinnabar_object_disassemble` | status; an object's source or listing, with a context for its learned names and the debug file's bytes, either of them null |
| `cinnabar_zone_open`, `cinnabar_zone_free` | status; a fastfile that is not encrypted; frees it |
| `cinnabar_zone_game` | its game, 0 where the file leaves that open or no context is for it |
| `cinnabar_zone_scripts` | the scripts in it as an array, each with its name in the game and the bytes `cinnabar_script_open` takes |

| what comes back | does |
| --- | --- |
| `cinnabar_buffer_data`, `cinnabar_buffer_free` | the bytes and their size; frees them |
| `cinnabar_fault_said`, `cinnabar_fault_status`, `cinnabar_fault_line`, `cinnabar_fault_col`, `cinnabar_fault_free` | its words, status and place; frees it |

| in `cinnabar_options` | is |
| --- | --- |
| `size` | `sizeof(cinnabar_options)`, always |
| `build` | `CINNABAR_DEV`, 0, keeps the developer blocks, `CINNABAR_PROD` leaves them out |
| `devmap` | `CINNABAR_DEVMAP_USUAL`, 0, as the game's compiler does ([api](api.md#includes-and-options)), `CINNABAR_DEVMAP_WITH`, `CINNABAR_DEVMAP_WITHOUT` |
| `flags` | `CINNABAR_LENIENT`, a file that isn't there is taken on trust; `CINNABAR_CLIENT`, a `.csc`, whose includes end in `.csc`; both by `\|` |
| `reserved` | 0 |
| `defines`, `define_count` | an array of `cinnabar_define` |
| `include`, `user` | the reader, and what it is called with; none is a reader that has no file |

The games are `CINNABAR_IW5`, `CINNABAR_IW6`, `CINNABAR_IW7`, `CINNABAR_IW8`, `CINNABAR_IW9`, `CINNABAR_S1`,
`CINNABAR_S2`, `CINNABAR_S4`, `CINNABAR_H1`, `CINNABAR_H2`, `CINNABAR_JUP`, `CINNABAR_BO6`, `CINNABAR_BO6_V1`,
`CINNABAR_BO7`, `CINNABAR_IW8_120`, `CINNABAR_JUP_SP`, mwiii's campaign, `CINNABAR_MW4`, `CINNABAR_MW4_1B`,
`CINNABAR_MW4_1A` and `CINNABAR_T9`; the kinds `CINNABAR_FUNCTION`,
`CINNABAR_METHOD`, `CINNABAR_TOKEN`, `CINNABAR_PATH`, `CINNABAR_OPCODE`, `CINNABAR_HASH`, `CINNABAR_DVAR`,
`CINNABAR_ASSET`, `CINNABAR_TAG`, `CINNABAR_SCRIPT`, `CINNABAR_OMNVAR` and `CINNABAR_TEXT`. 0 is none of either.

## What links with what

`tools/embed.py` clones the checkout into an empty folder and builds and runs the tests and the examples each way:

| compiler | x64 | 32-bit |
| --- | --- | --- |
| msvc, static library, `/MT` `/MTd` `/MD` `/MDd` | yes | yes |
| msvc, static library, `/GL` and `/LTCG` | yes | yes |
| msvc, dll | yes | yes |
| clang-cl, static library | yes | yes |
| mingw gcc, static library and dll | yes | not tried |
| cmake's `FetchContent` | yes | not tried |
| premake, visual studio, debug and release | yes | yes |
| premake, `gmake` with mingw gcc | yes | not tried |
| msvc, [a crate that holds it](#with-another-rust-library), `/MT` and `/MD` | yes | yes |

- One static library serves all four c runtimes: it names none, so the program's own is linked.
- The dll has the c runtime in it and imports only windows' own dlls. It is 24 mb, and the static library adds about as
  much to a program: most of that is the games' names.
- ARM64 has its target in the cmake and premake files, and has not been built. Linux and macos have theirs in the cmake
  file and have not been tried through it.
- Windows 10 and later, as rust's own targets ask.
- Two rust static libraries do not link into one program with msvc: both hold rust's own library, and the second is
  refused (`LNK2005: rust_eh_personality`). Take cinnabar's dll there, or build [one crate that holds
  both](#with-another-rust-library).
- 32-bit takes scripts nested as deep as 64-bit does, on a stack of 32 mb and not 64.
- The first build takes about half a minute, and later ones nothing.

## What it leaves out

| rust | in c | why |
| --- | --- | --- |
| `Context`, `Options`, `Include`, `Assembly`, `Known` | all of it | |
| `objects` | the decompile and the listing, with a debug file | a mod reads the same bytes as the tool; its table of lines is for tools about debug files |
| `zone` | open, and the scripts in it | what a program that reads game scripts begins with |
| `carve` | what opens a script (`cinnabar_script_open`) | finding scripts in other bytes is for tools |
| `luac` | none | compiled lua, not gsc |
| `sense` | none | made for an editor in rust, large and still changing: a c shape for it would be fixed too early |

## The header

`cinnabar.h` is written by [cbindgen](https://github.com/mozilla/cbindgen) from `capi/src` and checked in, so building
needs no cbindgen. After a change there:

```text
cargo install cbindgen --version 0.29.4 --locked
cbindgen -q --config capi/cbindgen.toml --crate cinnabar-c capi --output capi/include/cinnabar.h
```

A test holds the two together ([testing](testing.md#the-c-library)). `cinnabar.hpp` is written by hand.
