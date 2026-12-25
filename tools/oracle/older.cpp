#include "xsk/stdinc.hpp"
#include "xsk/utils/zlib.hpp"
#include "xsk/gsc/common/asset.hpp"
#include "xsk/gsc/engine/iw5_pc.hpp"
#include "xsk/gsc/engine/iw6_pc.hpp"
#include "xsk/gsc/engine/iw7.hpp"
#include "xsk/gsc/engine/s1_pc.hpp"
#include "xsk/gsc/engine/s2.hpp"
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
    if (game == "s1") return std::make_unique<s1_pc::context>(server);
    if (game == "s2") return std::make_unique<s2::context>(server);
    if (game == "h1") return std::make_unique<h1::context>(server);
    if (game == "h2") return std::make_unique<h2::context>(server);
    return nullptr;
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
            ctx->init(dev ? build::dev : build::prod, fs_read);
            auto data = read_all(file);
            auto prog = ctx->compiler().compile(file, data);
            auto [bc, st, dm] = ctx->assembler().assemble(*prog);
            save(out + ".bytecode", bc.data, bc.size);
            save(out + ".stack", st.data, st.size);
            save(out + ".devmap", dm.data, dm.size);
            auto text = ctx->printer().print(*prog);
            save(out + ".asm", text.data(), text.size());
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
