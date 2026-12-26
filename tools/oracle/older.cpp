#include "xsk/stdinc.hpp"
#include "xsk/utils/zlib.hpp"
#include "xsk/gsc/common/asset.hpp"
#include "xsk/gsc/engine/iw5_pc.hpp"
#include "xsk/gsc/engine/iw6_pc.hpp"
#include "xsk/gsc/engine/iw7.hpp"
#include "xsk/gsc/engine/iw8.hpp"
#include "xsk/gsc/engine/iw9.hpp"
#include "xsk/gsc/engine/s1_pc.hpp"
#include "xsk/gsc/engine/s2.hpp"
#include "xsk/gsc/engine/s4.hpp"
#include "xsk/gsc/engine/h1.hpp"
#include "xsk/gsc/engine/h2.hpp"

using namespace xsk;
using namespace xsk::gsc;

static std::string root = ".";

static auto read_all(std::filesystem::path const& path) -> std::vector<u8>
{
    std::ifstream f(path, std::ios::binary);
    if (!f) throw std::runtime_error("file read error");
    return std::vector<u8>((std::istreambuf_iterator<char>(f)), std::istreambuf_iterator<char>());
}

static auto fs_read(context const*, std::string const& name) -> std::pair<buffer, std::vector<u8>>
{
    return { {}, read_all(std::filesystem::path(root) / name) };
}

static auto save(std::string const& path, u8 const* data, usize size) -> void
{
    std::ofstream f(path, std::ios::binary);
    f.write(reinterpret_cast<char const*>(data), size);
}

static auto make(std::string const& game) -> std::unique_ptr<context>
{
    auto const server = instance::server;
    if (game == "iw5") return std::make_unique<iw5_pc::context>(server);
    if (game == "iw6") return std::make_unique<iw6_pc::context>(server);
    if (game == "iw7") return std::make_unique<iw7::context>(server);
    if (game == "iw8") return std::make_unique<iw8::context>(server);
    if (game == "iw9") return std::make_unique<iw9::context>(server);
    if (game == "s1") return std::make_unique<s1_pc::context>(server);
    if (game == "s2") return std::make_unique<s2::context>(server);
    if (game == "s4") return std::make_unique<s4::context>(server);
    if (game == "h1") return std::make_unique<h1::context>(server);
    if (game == "h2") return std::make_unique<h2::context>(server);
    return nullptr;
}

struct given
{
    std::vector<std::array<std::string, 3>> builtins;
    std::vector<std::string> defines;
};

static auto read_given(std::string const& file) -> given
{
    std::ifstream f(file);
    if (!f) throw std::runtime_error("file read error");
    auto out = given{};
    for (std::string line; std::getline(f, line);)
    {
        auto const at = line.find(' ');
        auto const kind = line.substr(0, at);
        auto const rest = line.substr(at + 1);
        if (kind == "define")
            out.defines.push_back(rest);
        else
            out.builtins.push_back({ kind, rest.substr(0, rest.find(' ')), rest.substr(rest.find(' ') + 1) });
    }
    return out;
}

static auto add(context& ctx, given const& more) -> void
{
    for (auto const& [kind, name, id] : more.builtins)
    {
        auto const same = id.starts_with('=');
        if (kind == "func")
            ctx.func_add(name, same ? ctx.func_id(id.substr(1)) : static_cast<u16>(std::stoul(id)));
        else
            ctx.meth_add(name, same ? ctx.meth_id(id.substr(1)) : static_cast<u16>(std::stoul(id)));
    }
}

static auto read_asset(std::string const& file) -> std::pair<std::vector<u8>, std::vector<u8>>
{
    auto data = read_all(file);
    asset script;
    script.deserialize(data);
    return { script.bytecode, utils::zlib::decompress(script.buffer, script.length) };
}

int main(int argc, char** argv)
{
    if (argc < 5) { std::cerr << "usage\n"; return 2; }
    auto mode = std::string{ argv[1] };
    auto ctx = make(argv[2]);
    if (!ctx) { std::cerr << "game\n"; return 2; }

    try
    {
        if (mode == "comp")
        {
            if (argc < 6) { std::cerr << "usage\n"; return 2; }
            auto dev = std::string{ argv[3] } == "dev";
            auto file = std::string{ argv[4] };
            auto out = std::string{ argv[5] };
            if (argc > 6) root = argv[6];
            auto more = argc > 7 ? read_given(argv[7]) : given{};
            ctx->init(dev ? build::dev : build::prod, fs_read, more.defines);
            add(*ctx, more);
            auto data = read_all(file);
            auto prog = ctx->compiler().compile(file, data);
            auto [bc, st, dm] = ctx->assembler().assemble(*prog);
            save(out + ".bytecode", bc.data, bc.size);
            save(out + ".stack", st.data, st.size);
            save(out + ".devmap", dm.data, dm.size);
            auto text = ctx->printer().print(*prog);
            save(out + ".asm", text.data(), text.size());
            if (argc > 7)
            {
                auto code = std::vector<u8>(bc.data, bc.data + bc.size);
                auto words = std::vector<u8>(st.data, st.data + st.size);
                auto back = ctx->printer().print(*ctx->disassembler().disassemble(code, words));
                save(out + ".listing", back.data(), back.size());
                auto tree = ctx->decompiler().decompile(*ctx->disassembler().disassemble(code, words));
                auto source = ctx->printer().print(*tree);
                save(out + ".source", source.data(), source.size());
            }
            return 0;
        }

        ctx->init(build::prod, fs_read);
        auto [script, stack] = read_asset(argv[3]);
        auto outasm = ctx->disassembler().disassemble(script, stack);
        if (mode == "disasm")
        {
            auto text = ctx->printer().print(*outasm);
            save(argv[4], text.data(), text.size());
            return 0;
        }
        if (mode == "decomp")
        {
            auto outast = ctx->decompiler().decompile(*outasm);
            auto text = ctx->printer().print(*outast);
            save(argv[4], text.data(), text.size());
            return 0;
        }
        std::cerr << "mode\n";
        return 2;
    }
    catch (std::exception const& e)
    {
        std::cout << e.what() << "\n";
        return 1;
    }
}
