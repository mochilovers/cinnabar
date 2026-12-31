/* cinnabar as a c++17 library, over cinnabar.h: docs/c.md, gpl-3.0 */

#pragma once

#if !(defined(_MSVC_LANG) && _MSVC_LANG >= 201703L) && __cplusplus < 201703L
#error "cinnabar.hpp needs c++17: /std:c++17 or -std=c++17"
#endif

#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <exception>
#include <functional>
#include <iterator>
#include <memory>
#include <optional>
#include <stdexcept>
#include <string>
#include <string_view>
#include <type_traits>
#include <utility>
#include <vector>

#include "cinnabar.h"

namespace cinnabar
{

enum class game : std::uint32_t
{
    iw5 = CINNABAR_IW5,
    iw6 = CINNABAR_IW6,
    iw7 = CINNABAR_IW7,
    iw8 = CINNABAR_IW8,
    iw8_120 = CINNABAR_IW8_120,
    iw9 = CINNABAR_IW9,
    s1 = CINNABAR_S1,
    s2 = CINNABAR_S2,
    s4 = CINNABAR_S4,
    h1 = CINNABAR_H1,
    h2 = CINNABAR_H2,
    jup = CINNABAR_JUP,
    jup_sp = CINNABAR_JUP_SP,
    bo6 = CINNABAR_BO6,
    bo6_v1 = CINNABAR_BO6_V1,
    bo7 = CINNABAR_BO7,
    mw4 = CINNABAR_MW4,
    mw4_1b = CINNABAR_MW4_1B,
    mw4_1a = CINNABAR_MW4_1A,
    t9 = CINNABAR_T9,
};

enum class kind : std::uint32_t
{
    function = CINNABAR_FUNCTION,
    method = CINNABAR_METHOD,
    token = CINNABAR_TOKEN,
    path = CINNABAR_PATH,
    opcode = CINNABAR_OPCODE,
    hash = CINNABAR_HASH,
    dvar = CINNABAR_DVAR,
    asset = CINNABAR_ASSET,
    tag = CINNABAR_TAG,
    script = CINNABAR_SCRIPT,
    omnvar = CINNABAR_OMNVAR,
    text = CINNABAR_TEXT,
};

enum class status : std::uint32_t
{
    ok = CINNABAR_OK,
    mistake = CINNABAR_MISTAKE,
    unreadable = CINNABAR_UNREADABLE,
    unknown = CINNABAR_UNKNOWN,
    taken = CINNABAR_TAKEN,
    unfit = CINNABAR_UNFIT,
    range = CINNABAR_RANGE,
    hashed = CINNABAR_HASHED,
    fixed = CINNABAR_FIXED,
    full = CINNABAR_FULL,
    misuse = CINNABAR_MISUSE,
    internal = CINNABAR_INTERNAL,
};

enum class build : std::uint32_t
{
    dev = CINNABAR_DEV,
    prod = CINNABAR_PROD,
};

enum class devmap : std::uint32_t
{
    usual = CINNABAR_DEVMAP_USUAL,
    with = CINNABAR_DEVMAP_WITH,
    without = CINNABAR_DEVMAP_WITHOUT,
};

class error : public std::runtime_error
{
public:
    error(cinnabar::status status, const std::string& said, std::uint32_t line = 0, std::uint32_t col = 0)
        : std::runtime_error(said), status_(status), line_(line), col_(col)
    {
    }

    cinnabar::status status() const noexcept
    {
        return status_;
    }

    std::uint32_t line() const noexcept
    {
        return line_;
    }

    std::uint32_t col() const noexcept
    {
        return col_;
    }

private:
    cinnabar::status status_;
    std::uint32_t line_;
    std::uint32_t col_;
};

struct mistake
{
    std::uint32_t line = 0;
    std::uint32_t col = 0;
    std::string said;
};

class bytes
{
public:
    bytes() noexcept = default;

    bytes(const void* data, std::size_t size, std::shared_ptr<const void> from = {}) noexcept
        : data_(static_cast<const std::uint8_t*>(data)), size_(size), from_(std::move(from))
    {
    }

    template <typename T,
        typename = std::enable_if_t<!std::is_same_v<std::decay_t<T>, bytes>>,
        typename Item = std::remove_pointer_t<decltype(std::declval<const T&>().data())>,
        typename = std::enable_if_t<sizeof(Item) == 1>>
    bytes(const T& held) noexcept : bytes(held.data(), held.size())
    {
    }

    const std::uint8_t* data() const noexcept
    {
        return data_;
    }

    std::size_t size() const noexcept
    {
        return size_;
    }

    bool empty() const noexcept
    {
        return size_ == 0;
    }

    const std::uint8_t* begin() const noexcept
    {
        return data_;
    }

    const std::uint8_t* end() const noexcept
    {
        return data_ + size_;
    }

    std::uint8_t operator[](std::size_t at) const noexcept
    {
        return data_[at];
    }

    std::vector<std::uint8_t> copy() const
    {
        return { begin(), end() };
    }

private:
    const std::uint8_t* data_ = nullptr;
    std::size_t size_ = 0;
    std::shared_ptr<const void> from_;
};

namespace detail
{

template <typename T, void (*Free)(T*)>
struct freed
{
    void operator()(T* it) const noexcept
    {
        Free(it);
    }
};

template <typename T, void (*Free)(T*)>
using held = std::unique_ptr<T, freed<T, Free>>;

using fault = held<cinnabar_fault, cinnabar_fault_free>;

[[noreturn]] inline void raise(cinnabar_status status, cinnabar_fault* found)
{
    const fault held(found);
    std::size_t size = 0;
    const char* said = cinnabar_fault_said(found, &size);
    throw error(static_cast<cinnabar::status>(status),
        said ? std::string(said, size) : std::string("cinnabar failed"),
        cinnabar_fault_line(found),
        cinnabar_fault_col(found));
}

template <typename T, void (*Free)(T*), typename Call>
held<T, Free> made(Call call, const std::exception_ptr* thrown = nullptr)
{
    T* out = nullptr;
    cinnabar_fault* found = nullptr;
    const cinnabar_status status = call(&out, &found);
    held<T, Free> kept(out);
    if (thrown && *thrown)
    {
        cinnabar_fault_free(found);
        std::rethrow_exception(*thrown);
    }
    if (status != CINNABAR_OK)
    {
        raise(status, found);
    }
    return kept;
}

template <typename Out = std::string, typename Call>
Out written(Call call, const std::exception_ptr* thrown = nullptr)
{
    const auto text = made<cinnabar_buffer, cinnabar_buffer_free>(call, thrown);
    std::size_t size = 0;
    const char* data = cinnabar_buffer_data(text.get(), &size);
    return Out(data, data + size);
}

inline std::vector<std::string> lines(std::string_view text)
{
    std::vector<std::string> out;
    while (!text.empty())
    {
        const std::size_t end = text.find('\n');
        out.emplace_back(text.substr(0, end));
        text.remove_prefix(end == std::string_view::npos ? text.size() : end + 1);
    }
    return out;
}

template <typename Names>
std::string joined(const Names& names)
{
    std::string out;
    for (const auto& name : names)
    {
        out.append(std::string_view(name));
        out.push_back('\n');
    }
    return out;
}

inline std::string_view view(const cinnabar_view& text) noexcept
{
    return { text.data, text.size };
}

template <typename Read>
std::optional<std::string> name(Read read)
{
    char first[128];
    const std::size_t size = read(first, sizeof(first));
    if (size == 0)
    {
        return std::nullopt;
    }
    if (size < sizeof(first))
    {
        return std::string(first, size);
    }
    std::string out(size + 1, '\0');
    out.resize((std::min)(read(out.data(), out.size()), size));
    return out;
}

} // namespace detail

inline const char* version() noexcept
{
    return cinnabar_version();
}

inline const char* name_of(game game) noexcept
{
    return cinnabar_game_name(static_cast<cinnabar_game>(game));
}

inline const char* name_of(kind kind) noexcept
{
    return cinnabar_kind_name(static_cast<cinnabar_kind>(kind));
}

inline std::optional<game> game_named(std::string_view name) noexcept
{
    const cinnabar_game found = cinnabar_game_from_name(name.data(), name.size());
    return found ? std::optional<game>(static_cast<game>(found)) : std::nullopt;
}

inline std::optional<kind> kind_named(std::string_view name) noexcept
{
    const cinnabar_kind found = cinnabar_kind_from_name(name.data(), name.size());
    return found ? std::optional<kind>(static_cast<kind>(found)) : std::nullopt;
}

class script
{
public:
    script() = default;

    script(bytes bytecode, bytes stack, bytes devmap = {})
        : held_(detail::made<cinnabar_script, cinnabar_script_free>([&](cinnabar_script** out, cinnabar_fault** fault) {
              return cinnabar_script_new(
                  bytecode.data(), bytecode.size(), stack.data(), stack.size(), devmap.data(), devmap.size(), out, fault);
          }))
    {
    }

    static script open(bytes file)
    {
        return script(detail::made<cinnabar_script, cinnabar_script_free>(
            [&](cinnabar_script** out, cinnabar_fault** fault) { return cinnabar_script_open(file.data(), file.size(), out, fault); }));
    }

    bytes bytecode() const noexcept
    {
        return part(CINNABAR_BYTECODE);
    }

    bytes stack() const noexcept
    {
        return part(CINNABAR_STACK);
    }

    bytes devmap() const noexcept
    {
        return part(CINNABAR_DEVMAP);
    }

    explicit operator bool() const noexcept
    {
        return held_ != nullptr;
    }

    const cinnabar_script* get() const noexcept
    {
        return held_.get();
    }

private:
    friend class context;

    explicit script(detail::held<cinnabar_script, cinnabar_script_free> made) : held_(std::move(made))
    {
    }

    bytes part(std::uint32_t which) const noexcept
    {
        std::size_t size = 0;
        const std::uint8_t* data = cinnabar_script_data(held_.get(), which, &size);
        return { data, size, held_ };
    }

    std::shared_ptr<cinnabar_script> held_;
};

class include
{
public:
    include() = default;

    static include missing()
    {
        return {};
    }

    static include source(std::string text)
    {
        return include(what::source, std::move(text), {});
    }

    static include compiled(script made)
    {
        return include(what::compiled, {}, std::move(made));
    }

    template <typename Names>
    static include functions(const Names& names)
    {
        return include(what::functions, detail::joined(names), {});
    }

    static include refused(std::string why)
    {
        return include(what::refused, std::move(why), {});
    }

private:
    friend class context;

    enum class what
    {
        missing,
        source,
        compiled,
        functions,
        refused,
    };

    include(what what, std::string text, script made) : what_(what), text_(std::move(text)), made_(std::move(made))
    {
    }

    void give(cinnabar_included* file) const noexcept
    {
        switch (what_)
        {
        case what::source:
            return cinnabar_include_source(file, text_.data(), text_.size());
        case what::compiled:
            return cinnabar_include_script(file, made_.get());
        case what::functions:
            return cinnabar_include_functions(file, text_.data(), text_.size());
        case what::refused:
            return cinnabar_include_refuse(file, text_.data(), text_.size());
        case what::missing:
            return;
        }
    }

    what what_ = what::missing;
    std::string text_;
    script made_;
};

using reader = std::function<include(std::string_view)>;

struct define
{
    std::string name;
    std::optional<std::string> text{};
};

struct options
{
    cinnabar::build build = cinnabar::build::dev;
    cinnabar::devmap devmap = cinnabar::devmap::usual;
    bool lenient = false;
    bool client = false;
    std::vector<define> defines;
};

class assembly
{
public:
    class instruction
    {
    public:
        explicit instruction(std::shared_ptr<const cinnabar_instruction> it) noexcept : it_(std::move(it))
        {
        }

        std::string_view name() const noexcept
        {
            return detail::view(it_->name);
        }

        std::size_t operand_count() const noexcept
        {
            return it_->operand_count;
        }

        std::string_view operand(std::size_t at) const noexcept
        {
            return detail::view(it_->operands[at]);
        }

        std::uint16_t opcode() const noexcept
        {
            return static_cast<std::uint16_t>(it_->opcode);
        }

        std::uint32_t offset() const noexcept
        {
            return it_->offset;
        }

        std::uint32_t size() const noexcept
        {
            return it_->size;
        }

        std::uint32_t line() const noexcept
        {
            return it_->line;
        }

        std::uint32_t col() const noexcept
        {
            return it_->col;
        }

    private:
        std::shared_ptr<const cinnabar_instruction> it_;
    };

    template <typename Item, typename Raw>
    class list
    {
    public:
        class iterator
        {
        public:
            using iterator_category = std::input_iterator_tag;
            using value_type = Item;
            using difference_type = std::ptrdiff_t;
            using pointer = void;
            using reference = Item;

            iterator() = default;

            iterator(std::shared_ptr<const Raw> first, std::size_t at) noexcept : first_(std::move(first)), at_(at)
            {
            }

            Item operator*() const noexcept
            {
                return Item(std::shared_ptr<const Raw>(first_, first_.get() + at_));
            }

            iterator& operator++() noexcept
            {
                ++at_;
                return *this;
            }

            iterator operator++(int) noexcept
            {
                iterator was = *this;
                ++at_;
                return was;
            }

            bool operator==(const iterator& other) const noexcept
            {
                return at_ == other.at_;
            }

            bool operator!=(const iterator& other) const noexcept
            {
                return at_ != other.at_;
            }

        private:
            std::shared_ptr<const Raw> first_;
            std::size_t at_ = 0;
        };

        list(std::shared_ptr<const Raw> first, std::size_t count) noexcept : first_(std::move(first)), count_(count)
        {
        }

        iterator begin() const noexcept
        {
            return { first_, 0 };
        }

        iterator end() const noexcept
        {
            return { first_, count_ };
        }

        std::size_t size() const noexcept
        {
            return count_;
        }

        bool empty() const noexcept
        {
            return count_ == 0;
        }

        Item operator[](std::size_t at) const noexcept
        {
            return Item(std::shared_ptr<const Raw>(first_, first_.get() + at));
        }

    private:
        std::shared_ptr<const Raw> first_;
        std::size_t count_;
    };

    using instructions_list = list<instruction, cinnabar_instruction>;

    class routine
    {
    public:
        routine(std::shared_ptr<const cinnabar_routine> it, const cinnabar_instruction* all) noexcept : it_(std::move(it)), all_(all)
        {
        }

        std::string_view name() const noexcept
        {
            return detail::view(it_->name);
        }

        std::uint32_t offset() const noexcept
        {
            return it_->offset;
        }

        std::uint32_t size() const noexcept
        {
            return it_->size;
        }

        instructions_list instructions() const noexcept
        {
            return { std::shared_ptr<const cinnabar_instruction>(it_, all_ + it_->first), it_->count };
        }

    private:
        std::shared_ptr<const cinnabar_routine> it_;
        const cinnabar_instruction* all_;
    };

    std::size_t routine_count() const noexcept
    {
        std::size_t count = 0;
        cinnabar_assembly_routines(held_.get(), &count);
        return count;
    }

    routine routine_at(std::size_t at) const noexcept
    {
        const cinnabar_routine* first = cinnabar_assembly_routines(held_.get(), nullptr);
        return { std::shared_ptr<const cinnabar_routine>(held_, first + at), cinnabar_assembly_instructions(held_.get(), nullptr) };
    }

    std::vector<routine> routines() const
    {
        std::vector<routine> out;
        const std::size_t count = routine_count();
        out.reserve(count);
        for (std::size_t at = 0; at < count; ++at)
        {
            out.push_back(routine_at(at));
        }
        return out;
    }

    instructions_list instructions() const noexcept
    {
        std::size_t count = 0;
        const cinnabar_instruction* first = cinnabar_assembly_instructions(held_.get(), &count);
        return { std::shared_ptr<const cinnabar_instruction>(held_, first), count };
    }

    std::optional<instruction> at(std::uint32_t offset) const noexcept
    {
        const cinnabar_instruction* found = cinnabar_assembly_at(held_.get(), offset);
        return found ? std::optional<instruction>(std::shared_ptr<const cinnabar_instruction>(held_, found)) : std::nullopt;
    }

    std::optional<routine> routine_of(std::uint32_t offset) const noexcept
    {
        const cinnabar_instruction* found = cinnabar_assembly_at(held_.get(), offset);
        return found ? std::optional<routine>(routine_at(found->routine)) : std::nullopt;
    }

private:
    friend class context;

    explicit assembly(detail::held<cinnabar_assembly, cinnabar_assembly_free> made) : held_(std::move(made))
    {
    }

    std::shared_ptr<cinnabar_assembly> held_;
};

class context
{
public:
    explicit context(cinnabar::game game) : held_(cinnabar_context_new(static_cast<cinnabar_game>(game)))
    {
        if (!held_)
        {
            throw error(status::misuse, "no such game");
        }
    }

    context(const context& other) : held_(cinnabar_context_copy(other.get()))
    {
    }

    context(context&&) noexcept = default;

    context& operator=(const context& other)
    {
        held_.reset(cinnabar_context_copy(other.get()));
        return *this;
    }

    context& operator=(context&&) noexcept = default;

    ~context() = default;

    cinnabar::game game() const noexcept
    {
        return static_cast<cinnabar::game>(cinnabar_context_game(get()));
    }

    cinnabar_context* get() const noexcept
    {
        return held_.get();
    }

    std::uint64_t add(kind kind, std::string_view name, std::optional<std::uint64_t> id = std::nullopt)
    {
        std::uint64_t given = 0;
        cinnabar_fault* fault = nullptr;
        const cinnabar_status status = cinnabar_add(
            get(), static_cast<cinnabar_kind>(kind), name.data(), name.size(), id.value_or(CINNABAR_ANY), &given, &fault);
        if (status != CINNABAR_OK)
        {
            detail::raise(status, fault);
        }
        return given;
    }

    std::uint64_t add_function(std::string_view name, std::optional<std::uint64_t> id = std::nullopt)
    {
        return add(kind::function, name, id);
    }

    std::uint64_t add_method(std::string_view name, std::optional<std::uint64_t> id = std::nullopt)
    {
        return add(kind::method, name, id);
    }

    std::optional<std::uint64_t> remove(kind kind, std::string_view name)
    {
        std::uint64_t id = 0;
        const cinnabar_status status = cinnabar_remove(get(), static_cast<cinnabar_kind>(kind), name.data(), name.size(), &id);
        return status == CINNABAR_OK ? std::optional<std::uint64_t>(id) : std::nullopt;
    }

    std::size_t learn(std::string_view lines)
    {
        return cinnabar_learn(get(), lines.data(), lines.size());
    }

    template <typename Names, typename = std::enable_if_t<!std::is_convertible_v<const Names&, std::string_view>>>
    std::size_t learn(const Names& names)
    {
        return learn(std::string_view(detail::joined(names)));
    }

    void share(const context& from)
    {
        cinnabar_share(get(), from.get());
    }

    std::optional<std::uint64_t> id(kind kind, std::string_view name) const
    {
        std::uint64_t id = 0;
        const cinnabar_status status = cinnabar_id(get(), static_cast<cinnabar_kind>(kind), name.data(), name.size(), &id);
        return status == CINNABAR_OK ? std::optional<std::uint64_t>(id) : std::nullopt;
    }

    std::optional<std::string> name(kind kind, std::uint64_t id) const
    {
        return detail::name(
            [&](char* to, std::size_t size) { return cinnabar_name(get(), static_cast<cinnabar_kind>(kind), id, to, size); });
    }

    std::optional<std::string> shown(kind kind, std::uint64_t id) const
    {
        return detail::name(
            [&](char* to, std::size_t size) { return cinnabar_shown(get(), static_cast<cinnabar_kind>(kind), id, to, size); });
    }

    std::vector<std::pair<std::string, std::uint64_t>> names(kind kind) const
    {
        struct state
        {
            std::vector<std::pair<std::string, std::uint64_t>> out;
            std::exception_ptr thrown;
        } state;
        const cinnabar_name_fn each = [](void* user, const char* name, std::size_t size, std::uint64_t id) noexcept -> bool {
            auto& state = *static_cast<struct state*>(user);
            try
            {
                state.out.emplace_back(std::string(name, size), id);
                return true;
            }
            catch (...)
            {
                state.thrown = std::current_exception();
                return false;
            }
        };
        cinnabar_names(get(), static_cast<cinnabar_kind>(kind), each, &state);
        if (state.thrown)
        {
            std::rethrow_exception(state.thrown);
        }
        return std::move(state.out);
    }

    script compile(std::string_view source, std::string_view name, const options& options = {}, const reader& read = {}) const
    {
        asked job(options, read);
        return script(detail::made<cinnabar_script, cinnabar_script_free>(
            [&](cinnabar_script** out, cinnabar_fault** fault) {
                return cinnabar_compile(get(), source.data(), source.size(), name.data(), name.size(), &job.raw, out, fault);
            },
            &job.thrown));
    }

    std::optional<mistake> check(std::string_view source, std::string_view name, const options& options = {}, const reader& read = {}) const
    {
        asked job(options, read);
        cinnabar_fault* found = nullptr;
        const cinnabar_status status = cinnabar_check(get(), source.data(), source.size(), name.data(), name.size(), &job.raw, &found);
        detail::fault held(found);
        if (job.thrown)
        {
            std::rethrow_exception(job.thrown);
        }
        if (status == CINNABAR_OK)
        {
            return std::nullopt;
        }
        if (status != CINNABAR_MISTAKE)
        {
            detail::raise(status, held.release());
        }
        std::size_t size = 0;
        const char* said = cinnabar_fault_said(found, &size);
        return mistake{ cinnabar_fault_line(found), cinnabar_fault_col(found), std::string(said, size) };
    }

    std::vector<std::string> functions(
        std::string_view source, std::string_view name, const options& options = {}, const reader& read = {}) const
    {
        asked job(options, read);
        return detail::lines(detail::written(
            [&](cinnabar_buffer** out, cinnabar_fault** fault) {
                return cinnabar_functions(get(), source.data(), source.size(), name.data(), name.size(), &job.raw, out, fault);
            },
            &job.thrown));
    }

    std::string decompile(const script& made) const
    {
        return detail::written(
            [&](cinnabar_buffer** out, cinnabar_fault** fault) { return cinnabar_decompile(get(), made.get(), out, fault); });
    }

    std::string disassemble(const script& made) const
    {
        return detail::written(
            [&](cinnabar_buffer** out, cinnabar_fault** fault) { return cinnabar_disassemble(get(), made.get(), out, fault); });
    }

    std::vector<std::uint8_t> file(const script& made) const
    {
        return detail::written<std::vector<std::uint8_t>>(
            [&](cinnabar_buffer** out, cinnabar_fault** fault) { return cinnabar_script_file(get(), made.get(), out, fault); });
    }

    cinnabar::assembly assembly(const script& made) const
    {
        return cinnabar::assembly(detail::made<cinnabar_assembly, cinnabar_assembly_free>(
            [&](cinnabar_assembly** out, cinnabar_fault** fault) { return cinnabar_assembly_new(get(), made.get(), out, fault); }));
    }

private:
    struct asked
    {
        asked(const options& options, const reader& reads) : read(reads)
        {
            for (const auto& [name, text] : options.defines)
            {
                defines.push_back({ name.c_str(), text ? text->c_str() : nullptr });
            }
            raw.size = sizeof(raw);
            raw.build = static_cast<std::uint32_t>(options.build);
            raw.devmap = static_cast<std::uint32_t>(options.devmap);
            raw.flags = (options.lenient ? CINNABAR_LENIENT : 0u) | (options.client ? CINNABAR_CLIENT : 0u);
            raw.defines = defines.data();
            raw.define_count = defines.size();
            if (reads)
            {
                raw.include = ask;
                raw.user = this;
            }
        }

        asked(const asked&) = delete;
        asked& operator=(const asked&) = delete;

        static void ask(void* user, const char* name, std::size_t size, cinnabar_included* file) noexcept
        {
            auto& self = *static_cast<asked*>(user);
            try
            {
                self.read(std::string_view(name, size)).give(file);
            }
            catch (...)
            {
                self.thrown = std::current_exception();
                cinnabar_include_refuse(file, "its reader threw", CINNABAR_NUL);
            }
        }

        const reader& read;
        std::vector<cinnabar_define> defines;
        std::exception_ptr thrown;
        cinnabar_options raw{};
    };

    detail::held<cinnabar_context, cinnabar_context_free> held_;
};

inline std::string decompile_object(bytes file, const context* names = nullptr, bytes debug = {})
{
    return detail::written([&](cinnabar_buffer** out, cinnabar_fault** fault) {
        return cinnabar_object_decompile(
            names ? names->get() : nullptr, file.data(), file.size(), debug.data(), debug.size(), out, fault);
    });
}

inline std::string disassemble_object(bytes file, const context* names = nullptr, bytes debug = {})
{
    return detail::written([&](cinnabar_buffer** out, cinnabar_fault** fault) {
        return cinnabar_object_disassemble(
            names ? names->get() : nullptr, file.data(), file.size(), debug.data(), debug.size(), out, fault);
    });
}

class zone
{
public:
    explicit zone(bytes file)
        : held_(detail::made<cinnabar_zone, cinnabar_zone_free>(
              [&](cinnabar_zone** out, cinnabar_fault** fault) { return cinnabar_zone_open(file.data(), file.size(), out, fault); }))
    {
    }

    std::optional<cinnabar::game> game() const noexcept
    {
        const cinnabar_game found = cinnabar_zone_game(held_.get());
        return found ? std::optional<cinnabar::game>(static_cast<cinnabar::game>(found)) : std::nullopt;
    }

    std::vector<std::pair<std::string, bytes>> scripts() const
    {
        std::vector<std::pair<std::string, bytes>> out;
        std::size_t count = 0;
        const cinnabar_entry* entries = cinnabar_zone_scripts(held_.get(), &count);
        out.reserve(count);
        for (std::size_t at = 0; at < count; ++at)
        {
            out.emplace_back(detail::view(entries[at].name), bytes(entries[at].data, entries[at].size, held_));
        }
        return out;
    }

private:
    std::shared_ptr<cinnabar_zone> held_;
};

} // namespace cinnabar
