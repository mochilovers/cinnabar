# From gsc-tool

> what a program that embeds gsc-tool writes in its place

## Contents

- [The parts](#the-parts)
- [The same mod](#the-same-mod)
- [What behaves otherwise](#what-behaves-otherwise)
- [What there is no match for](#what-there-is-no-match-for)
- [The command line](#the-command-line)

Held against gsc-tool's `main` branch at `1ce127f1`. How to add cinnabar to the project: [c.md](c.md#add-it). The
names here are the c++ ones; the rust ones are the same words ([api](api.md)).

## The parts

| gsc-tool | cinnabar |
| --- | --- |
| `std::make_unique<iw5_pc::context>(instance::server)` | `cinnabar::context(cinnabar::game::iw5)` |
| `init(build::dev, callback, defines)` | none: the build, the defines and the reader are given to each compile |
| `build::dev`, `build::prod` | `build::dev`, `build::prod` |
| `build::dev_blocks`, `build::dev_maps` | `build::dev` with `devmap::without`, `build::prod` with `devmap::with` |
| `instance::client` | `options::client` |
| `func_add(name, id)`, `meth_add(name, id)` | `add_function(name, id)`, `add_method(name, id)` |
| none | `add` for tokens and paths, `remove`, an id picked for you |
| `func_id(name)`, `meth_id`, `token_id`, `path_id`, `hash_id`, `opcode_id` | `id(kind, name)` |
| `func_name(id)`, `meth_name`, `token_name`, `path_name`, `hash_name` | `shown(kind, id)`, with its `_func_1234` where there is no name; `name(kind, id)` is nothing there |
| `func_exists(name)` | `id(kind::function, name)` has a value |
| `func_map()`, `meth_map()` | `names(kind)` |
| `compiler().compile(file, data)`, then `assembler().assemble(*out)` | `compile(source, name, options, reader)` |
| `buffer` of the bytecode, the stack and the devmap | `script::bytecode()`, `stack()`, `devmap()` |
| `disassembler().disassemble(script, stack)` | `assembly(script)`, or `disassemble(script)` for its text |
| `decompiler().decompile(*assembly)`, then `printer().print(*program)` | `decompile(script)` |
| `asset::deserialize`, `asset::serialize` | `script::open`, `context::file` |
| the callback's `{ {}, data }` | `include::source(text)` |
| the callback's `{ buffer, stack }` | `include::compiled(script(bytecode, stack))` |
| a throw in the callback | `include::missing()`, `include::refused(why)`, or a throw, which comes out of the compile as it was |
| `include_functions(name)` | `functions(source, name)`, and `include::functions(names)` to give them back |
| `comp_error` and the others, the place in their words | `cinnabar::error` with `line()` and `col()` |
| `engine_name()` | `name_of(game)`, in small letters |

## The same mod

gsc-tool:

```cpp
auto ctx = std::make_unique<xsk::gsc::iw5_pc::context>(xsk::gsc::instance::server);
ctx->init(xsk::gsc::build::prod, [](auto const*, auto const& path) -> std::pair<xsk::gsc::buffer, std::vector<std::uint8_t>> {
    return { {}, read_file(path) };
});
ctx->func_add("mymod_print", 0x7F00);
ctx->meth_add("mymod_heal", 0x9F00);

auto data = read_file("maps/mp/mymod.gsc");
auto const program = ctx->compiler().compile("maps/mp/mymod.gsc", data);
auto const [bytecode, stack, devmap] = ctx->assembler().assemble(*program);
load(bytecode.data, bytecode.size, stack.data, stack.size);
```

cinnabar:

```cpp
cinnabar::context gsc(cinnabar::game::iw5);
gsc.add_function("mymod_print", 0x7F00);
gsc.add_method("mymod_heal", 0x9F00);

cinnabar::options options;
options.build = cinnabar::build::prod;
const auto made = gsc.compile(read_file("maps/mp/mymod.gsc"), "maps/mp/mymod.gsc", options, [](std::string_view path) {
    return exists(path) ? cinnabar::include::source(read_file(path)) : cinnabar::include::missing();
});
load(made.bytecode().data(), made.bytecode().size(), made.stack().data(), made.stack().size());
```

The bytes are the same: `cargo test` holds both to it, with builtins and defines added
([testing](testing.md#builtins-and-defines-of-its-own)).

## What behaves otherwise

| when | gsc-tool | cinnabar |
| --- | --- | --- |
| a builtin is added in capitals | kept so, and never found, since a script's names are lowercased | lowercased as the script's are |
| a name is added that the table has | throws | `status::taken`, with the id it has in the words |
| an id is added that has a name | the new name compiles to it, the old one is still shown | the same; once the old one is removed, the new one is shown |
| an id has only a stand-in, `_func_123` | the stand-in is still shown | the new name is |
| a name no script can write is added | taken | `status::unfit` |
| `func_add` on iw9 | nothing: iw9 finds its builtins by hash, which it does not look in | works; the id is the name's hash, and any other is refused |
| `func_id` of a name there is not | throws, `token_id` gives 0 | nothing |
| one context, two threads | not safe | safe, a change beside a compile too |
| the same include read by two scripts | read once, kept until `cleanup()` | asked for each time, so a changed file is seen; give `include::functions` to spare the reading |
| the callback answers an include with nothing in it | `empty file` | a script with no functions; a file that isn't there is `include::missing()` |
| `stack` and `bytecode` | good until the next compile | the script's own, good for as long as they are held |
| iw8, iw9 and s4 | `main` as it is now | `old_code` as it was, but for iw8's ids and call offsets, which are `main`'s (`iw8_120` has `old_code`'s): places and devmap differ, and some bytes, `1 + 2` being worked out by `main` alone ([iw](iw.md#older-games)) |

`#ifdef IW5` and the like read as in gsc-tool: a game's name in capitals is defined for it. So do defines: `"DEBUG"` is
`{ "DEBUG" }` and 1, `"LIMIT=3"` is `{ "LIMIT", "3" }`, `"NOTHING="` is `{ "NOTHING", "" }`.

## What there is no match for

- Building bytes from a listing (`asm`), and an ast to read or edit between the steps.
- iw5, iw6 and s1 for consoles, and black ops ii (`t6`). Black ops 3, 4 and cold war are decompiled and not compiled.
- `build::dev_blocks2`: `/$ $/` is read and left out.
- `decrypt_string`: nothing locked is opened.
- Macros with `...` and `__VA_ARGS__`, and the rest `main`'s preprocessor learned of c since `old_code`. A macro's
  argument keeps its own place in the devmap, where `main` gives it the parameter's.
- `rename`.

## The command line

| gsc-tool | cinnabar |
| --- | --- |
| `-m comp -g iw5 -s pc -p x.gsc` | `compile x.gsc -g iw5 --prod` |
| `-m comp -g iw5 -s pc -d -p x.gsc` | `compile x.gsc -g iw5` |
| `-m decomp -g iw5 -s pc -p x.gscbin` | `decompile x.gscbin -g iw5` |
| `-m disasm -g iw5 -s pc -p x.gscbin` | `decompile x.gscbin -g iw5 --asm` |
| `-m parse -g iw5 -s pc -p x.gsc` | `check x.gsc -g iw5`, which compiles it too |
| `-i client` | none: a `.csc` is a client script |
| `-w <folder>` | `--root <folder>` |
| `-z` | `--raw`, for a compile |
| `-D NAME=text` | `-DNAME=text` |
