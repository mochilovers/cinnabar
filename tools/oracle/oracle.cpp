#include "xsk/stdinc.hpp"
#include "xsk/gsc/engine/iw8.hpp"
#include "xsk/gsc/engine/iw9.hpp"
#include "xsk/gsc/engine/s4.hpp"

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

int main(int argc, char** argv)
{
    if (argc < 6) { std::cerr << "usage\n"; return 2; }
    auto game = std::string{ argv[1] };
    auto dev = std::string{ argv[2] } == "dev";
    auto file = std::string{ argv[3] };
    auto name = std::string{ argv[4] };
    auto out = std::string{ argv[5] };
    if (argc > 6) root = argv[6];

    std::unique_ptr<context> ctx;
    if (game == "iw8") ctx = std::make_unique<iw8::context>();
    else if (game == "iw9") ctx = std::make_unique<iw9::context>();
    else if (game == "s4") ctx = std::make_unique<s4::context>();
    else { std::cerr << "game\n"; return 2; }

    ctx->init(dev ? build::dev : build::prod, fs_read);

    try
    {
        auto data = read_all(file);
        auto prog = ctx->compiler().compile(name, data);
        auto [bc, st, dm] = ctx->assembler().assemble(*prog);
        save(out + ".bytecode", bc.data, bc.size);
        save(out + ".stack", st.data, st.size);
        save(out + ".devmap", dm.data, dm.size);
        auto text = ctx->source().dump(*prog);
        save(out + ".asm", text.data(), text.size());
    }
    catch (std::exception const& e)
    {
        std::cout << e.what() << "\n";
        return 1;
    }

    return 0;
}
