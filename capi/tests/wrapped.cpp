#ifdef _WIN32
#include <windows.h>
#endif

#include "cinnabar.hpp"

#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <map>
#include <thread>

#define CHECK(what)                                                    \
    do                                                                 \
    {                                                                  \
        if (!(what))                                                   \
        {                                                              \
            std::fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #what); \
            std::exit(1);                                              \
        }                                                              \
    } while (false)

namespace
{

constexpr std::string_view iw_source = "#include maps\\lib;\n\nmain()\n{\n    x = mymod_print(helper(1));\n    self mymod_heal(x);\n}\n";
constexpr std::string_view iw_library = "helper(a)\n{\n    return a;\n}\n";
constexpr std::string_view acts_source =
    "function main()\n{\n    level.mymod_ready = 1;\n    self mymod_heal(#\"mymod_event\");\n}\n";

constexpr cinnabar::game iw_games[] = {
    cinnabar::game::iw5,
    cinnabar::game::iw6,
    cinnabar::game::iw7,
    cinnabar::game::iw8,
    cinnabar::game::iw8_120,
    cinnabar::game::iw9,
    cinnabar::game::s1,
    cinnabar::game::s2,
    cinnabar::game::s4,
    cinnabar::game::h1,
    cinnabar::game::h2,
};

constexpr cinnabar::game acts_games[] = {
    cinnabar::game::jup,
    cinnabar::game::jup_sp,
    cinnabar::game::bo6,
    cinnabar::game::bo6_v1,
    cinnabar::game::bo7,
    cinnabar::game::mw4,
    cinnabar::game::mw4_1b,
    cinnabar::game::mw4_1a,
    cinnabar::game::t9,
};

std::vector<std::uint8_t> whole(const std::string& path)
{
    std::ifstream file(path, std::ios::binary);
    CHECK(file.good());
    return { std::istreambuf_iterator<char>(file), std::istreambuf_iterator<char>() };
}

bool same(cinnabar::bytes a, cinnabar::bytes b)
{
    return a.copy() == b.copy();
}

bool has(const std::string& text, std::string_view part)
{
    return text.find(part) != std::string::npos;
}

cinnabar::context custom(cinnabar::game game)
{
    cinnabar::context context(game);
    context.add_function("mymod_print");
    context.add_method("mymod_heal");
    return context;
}

template <typename Call>
cinnabar::error thrown(Call call)
{
    try
    {
        call();
    }
    catch (const cinnabar::error& error)
    {
        return error;
    }
    return { cinnabar::status::ok, "nothing thrown" };
}

void iw(cinnabar::game game)
{
    const cinnabar::context context = custom(game);
    CHECK(context.game() == game && cinnabar::game_named(cinnabar::name_of(game)) == game);
    const cinnabar::reader read = [](std::string_view name) {
        return name == "maps/lib.gsc" ? cinnabar::include::source(std::string(iw_library)) : cinnabar::include::missing();
    };
    for (const auto build : { cinnabar::build::dev, cinnabar::build::prod })
    {
        cinnabar::options options;
        options.build = build;
        options.devmap = cinnabar::devmap::with;
        const auto script = context.compile(iw_source, "t.gsc", options, read);
        CHECK(!script.bytecode().empty() && !script.stack().empty());
        const auto text = context.decompile(script);
        CHECK(has(text, "mymod_print( ") && has(text, "self mymod_heal( "));
        const auto again = context.compile(text, "t.gsc", options);
        CHECK(same(again.bytecode(), script.bytecode()) && same(again.stack(), script.stack()));
        CHECK(has(context.disassemble(script), "mymod_heal"));

        const auto assembly = context.assembly(script);
        CHECK(assembly.routine_count() == 1);
        std::size_t seen = 0;
        for (const auto& routine : assembly.routines())
        {
            for (const auto instruction : routine.instructions())
            {
                CHECK(instruction.line() <= 7 && (seen == 0 || instruction.line() >= 3));
                CHECK(assembly.at(instruction.offset())->offset() == instruction.offset());
                CHECK(context.name(cinnabar::kind::opcode, instruction.opcode()) == std::string(instruction.name()));
                ++seen;
            }
        }
        CHECK(seen > 5 && seen == assembly.instructions().size());
        std::size_t passing = 0;
        for (const auto instruction : context.assembly(context.compile(iw_source, "t.gsc", options, read)).instructions())
        {
            CHECK(instruction.name() == assembly.instructions()[passing++].name());
        }
        CHECK(seen == passing);
        const auto list = context.assembly(script).instructions();
        const std::vector<cinnabar::assembly::instruction> kept(list.begin(), list.end());
        CHECK(kept.size() == seen && kept.back().offset() == assembly.instructions()[seen - 1].offset());
        CHECK(std::count_if(list.begin(), list.end(), [](const auto& it) { return it.name() == "OP_End"; }) <= 1);
        CHECK(context.assembly(script).routines()[0].instructions()[0].name() == assembly.instructions()[0].name());
        const cinnabar::bytes bytecode = context.compile(iw_source, "t.gsc", options, read).bytecode();
        const auto stack = context.compile(iw_source, "t.gsc", options, read).stack();
        CHECK(same(bytecode, script.bytecode()) && same(stack, script.stack()));
        CHECK(assembly.routine_of(assembly.instructions()[0].offset())->offset() == assembly.instructions()[0].offset());

        const auto file = context.file(script);
        CHECK(same(cinnabar::script::open(file).bytecode(), script.bytecode()));
        CHECK(same(cinnabar::script(script.bytecode(), script.stack()).stack(), script.stack()));

        const auto library = context.compile(iw_library, "maps/lib.gsc", options);
        const std::vector<cinnabar::include> forms = {
            cinnabar::include::compiled(library),
            cinnabar::include::functions(std::vector<std::string>{ "helper" }),
            cinnabar::include::functions(context.functions(iw_library, "maps/lib.gsc")),
        };
        for (const auto& form : forms)
        {
            const auto other = context.compile(iw_source, "t.gsc", options, [&](std::string_view) { return form; });
            CHECK(same(other.bytecode(), script.bytecode()));
        }
    }
    const auto refused = thrown([&] {
        context.compile(iw_source, "t.gsc", {}, [](std::string_view) { return cinnabar::include::refused("not today"); });
    });
    CHECK(refused.status() == cinnabar::status::mistake && refused.line() == 1 && has(refused.what(), "not today"));
    const auto mistake = context.check("main()\n{\n    foo(;\n}\n", "t.gsc");
    CHECK(mistake && mistake->line == 3 && mistake->col == 9 && !mistake->said.empty());
    CHECK(!context.check("main()\n{\n}\n", "t.gsc"));
}

void acts(cinnabar::game game)
{
    cinnabar::context context(game);
    const auto script = context.compile(acts_source, "scripts/t.gsc");
    CHECK(!has(context.decompile(script), "mymod"));
    CHECK(context.learn("mymod_ready\nmymod_event\r\n\nmain") == 3);
    CHECK(context.learn(std::vector<std::string>{ "mymod_heal" }) == 1);
    const auto text = context.decompile(script);
    CHECK(has(text, "level.mymod_ready = 1;") && has(text, "self mymod_heal( #\"mymod_event\" );"));
    CHECK(same(context.compile(text, "scripts/t.gsc").bytecode(), script.bytecode())
        || context.compile(text, "scripts/t.gsc").bytecode().size() == script.bytecode().size());
    const auto id = context.id(cinnabar::kind::method, "mymod_heal");
    CHECK(id && context.name(cinnabar::kind::method, *id) == "mymod_heal");
    CHECK(thrown([&] { context.add_method("mymod_new", 7); }).status() == cinnabar::status::hashed);

    cinnabar::context other(game);
    other.share(context);
    CHECK(has(other.decompile(script), "mymod_heal"));
    CHECK(same(cinnabar::script::open(script.bytecode()).bytecode(), script.bytecode()));
}

void defines()
{
    const cinnabar::context context(cinnabar::game::h1);
    cinnabar::options options;
    options.defines = { { "FLAG" }, { "LIMIT", "30" }, { "NOTHING", "" } };
    const auto text = context.decompile(
        context.compile("main()\n{\n    level.a = FLAG;\n    level.b = LIMIT NOTHING;\n}\n", "t.gsc", options));
    CHECK(has(text, "level.a = 1;") && has(text, "level.b = 30;"));
    options.defines = { { "" } };
    CHECK(thrown([&] { context.check("main()\n{\n}\n", "t.gsc", options); }).status() == cinnabar::status::misuse);
}

void files(const std::string& folder)
{
    cinnabar::context names(cinnabar::game::bo7);
    names.learn("mymod_start");
    const auto object = whole(folder + "/black_ops.gscc");
    CHECK(has(cinnabar::decompile_object(object, &names), "function autoexec mymod_start("));
    CHECK(has(cinnabar::disassemble_object(object, &names), "sub:mymod_start"));
    CHECK(!has(cinnabar::decompile_object(object), "mymod_start"));

    const auto file = whole(folder + "/ghosts.ff");
    const cinnabar::zone zone(file);
    CHECK(zone.game() == cinnabar::game::iw6 && zone.scripts().size() == 1);
    const auto kept = cinnabar::zone(file).scripts();
    CHECK(kept[0].first == "maps/mp/alien/_hive.gscbin" && same(kept[0].second, zone.scripts()[0].second));
    const cinnabar::context context(*zone.game());
    CHECK(has(context.decompile(cinnabar::script::open(kept[0].second)), "level.rounds = 3;"));
}

void names()
{
    cinnabar::context context(cinnabar::game::s1);
    std::map<std::string, std::uint64_t> all;
    for (const auto& [name, id] : context.names(cinnabar::kind::function))
    {
        all.emplace(name, id);
    }
    CHECK(all.size() > 500 && all.count("spawnstruct") == 1);
    CHECK(context.id(cinnabar::kind::function, "SpawnStruct") == all["spawnstruct"]);
    CHECK(context.remove(cinnabar::kind::function, "spawnstruct") == all["spawnstruct"]);
    CHECK(!context.id(cinnabar::kind::function, "spawnstruct") && !context.name(cinnabar::kind::function, all["spawnstruct"]));
    CHECK(thrown([&] { context.add_function("level"); }).status() == cinnabar::status::unfit);
    const std::string longest(300, 'a');
    const auto id = context.add_function(longest);
    CHECK(context.name(cinnabar::kind::function, id) == longest);

    const cinnabar::context copy = context;
    context.remove(cinnabar::kind::function, longest);
    CHECK(copy.id(cinnabar::kind::function, longest) && !context.id(cinnabar::kind::function, longest));
}

void exceptions()
{
    struct mine
    {
        int value;
    };
    const cinnabar::context context = custom(cinnabar::game::iw6);
    for (int round = 0; round < 2; ++round)
    {
        int caught = 0;
        try
        {
            const cinnabar::reader read = [](std::string_view) -> cinnabar::include { throw mine{ 42 }; };
            if (round == 0)
            {
                context.compile(iw_source, "t.gsc", {}, read);
            }
            else
            {
                context.check(iw_source, "t.gsc", {}, read);
            }
        }
        catch (const mine& value)
        {
            caught = value.value;
        }
        CHECK(caught == 42);
    }
}

void threads()
{
    cinnabar::context context = custom(cinnabar::game::h2);
    const cinnabar::reader read = [](std::string_view) { return cinnabar::include::source(std::string(iw_library)); };
    const auto want = context.compile(iw_source, "t.gsc", {}, read);
    std::vector<std::thread> running;
    for (int n = 0; n < 8; ++n)
    {
        running.emplace_back([&, n] {
            const std::string own = "mymod_thread_" + std::to_string(n);
            for (int round = 0; round < 20; ++round)
            {
                context.add_function(own, 0x7000 + static_cast<std::uint64_t>(n));
                CHECK(same(context.compile(iw_source, "t.gsc", {}, read).bytecode(), want.bytecode()));
                CHECK(context.name(cinnabar::kind::function, 0x7000 + static_cast<std::uint64_t>(n)) == own);
                CHECK(context.remove(cinnabar::kind::function, own));
            }
        });
    }
    for (auto& thread : running)
    {
        thread.join();
    }
}

#ifdef _WIN32
DWORD WINAPI deep(void*)
{
    std::string nested = "main(a)\n{\n    ";
    for (int n = 0; n < 1000; ++n)
    {
        nested += "if (a) ";
    }
    nested += "a = 1;\n}\n";
    const cinnabar::context context(cinnabar::game::iw8);
    context.decompile(context.compile(nested, "t.gsc"));
    return 7;
}

void small_stack()
{
    const HANDLE thread = CreateThread(nullptr, 64 * 1024, deep, nullptr, STACK_SIZE_PARAM_IS_A_RESERVATION, nullptr);
    CHECK(thread != nullptr && WaitForSingleObject(thread, INFINITE) == WAIT_OBJECT_0);
    DWORD code = 0;
    CHECK(GetExitCodeThread(thread, &code) && code == 7);
    CloseHandle(thread);
}
#endif

void wrong()
{
    const cinnabar::context context(cinnabar::game::iw5);
    CHECK(thrown([&] { context.decompile(cinnabar::script()); }).status() == cinnabar::status::misuse);
    CHECK(thrown([&] { cinnabar::script::open(std::string("junk")); }).status() == cinnabar::status::unreadable);
    CHECK(thrown([&] { cinnabar::zone(std::string("junk")); }).status() == cinnabar::status::unreadable);
    CHECK(thrown([&] { cinnabar::decompile_object(std::string("junk")); }).status() == cinnabar::status::unreadable);
    CHECK(thrown([&] { cinnabar::context(static_cast<cinnabar::game>(99)); }).status() == cinnabar::status::misuse);
    const std::string latin = "main()\n{\n    level.name = \"Zerst\xf6rer\";\n}\n";
    CHECK(has(context.decompile(context.compile(latin, "t.gsc")), "Zerst\xf6rer"));
}

} // namespace

int main(int count, char** given)
{
    CHECK(cinnabar_abi() == CINNABAR_ABI);
    for (const auto game : iw_games)
    {
        iw(game);
    }
    for (const auto game : acts_games)
    {
        acts(game);
    }
    names();
    defines();
    CHECK(count == 2);
    files(given[1]);
    exceptions();
    threads();
#ifdef _WIN32
    small_stack();
#endif
    wrong();
    std::printf("c++: ok, cinnabar %s, %u bit\n", cinnabar::version(), static_cast<unsigned>(sizeof(void*) * 8));
    return 0;
}
