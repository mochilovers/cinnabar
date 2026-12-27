#!/usr/bin/env python3
import collections
import pathlib
import sys

from names import BUILTINS, DATA, WAYS, held, links, save

USAGE = "usage: python3 tools/mw4_names.py <folder of modern warfare 4's .gscc>"


def main():
    if len(sys.argv) != 2:
        sys.exit(USAGE)
    called = collections.defaultdict(set)
    files = sorted(pathlib.Path(sys.argv[1]).rglob("*.gscc"))
    if not files:
        sys.exit(f"{sys.argv[1]}: no .gscc")
    for file in files:
        for name, kind in links(file)[1]:
            if kind & 8:
                called[8 | kind & 1].add(name)
    lists = [file for what, _ in BUILTINS for file in DATA.glob(f"*_{what}.txt") if not file.name.startswith("iw10_")]
    known = {WAYS["t10"](name.encode()): name for file in sorted(lists) for name in sorted(held(file))}
    for what, kind in BUILTINS:
        rows = dict(line.rsplit(" ", 1)[::-1] for line in (DATA / f"t11_bo7_{what}.txt").read_text(encoding="utf-8").splitlines() if line[0] != "#")
        new = [num for num in called[kind] if f"{num:#018x}" not in rows]
        rows |= {f"{num:#018x}": known.get(num, f"function_{num:x}") for num in new}
        lines = [f"{name} {num}" for num, name in sorted(rows.items(), key=lambda row: (row[1].startswith("function_"), row[1]))]
        save(f"iw10_{what}.txt", f"written by tools/mw4_names.py from t11_bo7_{what}.txt and the scripts of modern warfare 4's beta, names from data/", lines)
        print(f"iw10_{what}.txt: {len(lines)}, {len(new)} of them new and {sum(num in known for num in new)} of those with a name")


if __name__ == "__main__":
    main()
