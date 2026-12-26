import pathlib, re, sys

text = pathlib.Path(sys.argv[1]).read_text()
last = """
        if (auto const& entry = stm.body->block->list.back(); entry->is<stmt_case>())
        {
            auto* last_ctx = scopes_.at(entry->as<stmt_case>().body.get()).get();

            if (%s)
            {
                break_blks_.push_back(last_ctx);%s
            }
        }

"""
broke = "last_ctx->abort == scope::abort_none && std::find(childs.begin(), childs.end(), last_ctx) == childs.end()"
for name, was, own in (
    ("process", r"\n        scp\.append\(break_blks_\);\n        scp\.merge\(childs\);", (broke, "\n                childs.push_back(last_ctx);")),
    ("emit", r"(?<=push_back\(default_ctx\);\n)\n        scp\.init\(break_blks_\);", ("last_ctx->abort == scope::abort_none", "")),
):
    text, count = re.subn(was, lambda m: last % own + m[0].lstrip("\n"), text)
    if count != 1:
        sys.exit(f"a last case that runs off, {name}: {count} places, not 1")
pathlib.Path(sys.argv[2]).write_text("#include <algorithm>\n" + text)
