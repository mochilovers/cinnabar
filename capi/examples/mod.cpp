#include "cinnabar.hpp"

#include <cstdio>

#ifdef _WIN32
#define EXAMPLE_API extern "C" __declspec(dllexport)
#else
#define EXAMPLE_API extern "C"
#endif

namespace
{

cinnabar::context& gsc()
{
    static cinnabar::context context = [] {
        cinnabar::context made(cinnabar::game::iw5);
        made.add_function("example_log", 0x7F00);
        made.add_method("example_heal", 0x9F00);
        return made;
    }();
    return context;
}

constexpr const char* script = R"(
#include maps\mp\example_lib;

init()
{
    example_log( greet( "player" ) );
    level.player example_heal( 50 );
}
)";

constexpr const char* library = R"(
greet( who )
{
    return "hello " + who;
}
)";

cinnabar::include read(std::string_view name)
{
    if (name == "maps/mp/example_lib.gsc")
    {
        return cinnabar::include::source(library);
    }
    return cinnabar::include::missing();
}

} // namespace

EXAMPLE_API int example_run()
{
    try
    {
        const auto made = gsc().compile(script, "maps/mp/example.gsc", {}, read);
        const auto source = gsc().decompile(made);
        std::printf("%zu bytes of bytecode, %zu of stack\n%s", made.bytecode().size(), made.stack().size(), source.c_str());
        return source.find("level.player example_heal( 50 )") == std::string::npos;
    }
    catch (const cinnabar::error& error)
    {
        std::printf("%u:%u: %s\n", error.line(), error.col(), error.what());
        return 1;
    }
}
