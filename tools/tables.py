#!/usr/bin/env python3
import pathlib
import re
import sys

USAGE = "usage: python3 tools/tables.py <gsc-tool checkout> <nengine checkout>\n       python3 tools/tables.py --old <gsc-tool checkout>"

PAIR = re.compile(r'\{\s*(0x[0-9A-Fa-f]+)\s*,\s*"([^"]*)"\s*\}')
CODE = re.compile(r'\{\s*(0x[0-9A-Fa-f]+)\s*,\s*opcode::(\w+)\s*\}')


def live(path):
    lines = path.read_text(encoding="utf-8").splitlines()
    return "\n".join(line for line in lines if not line.lstrip().startswith("//"))


def pairs(path):
    return [(name, int(num, 16)) for num, name in PAIR.findall(live(path))]


def codes(path):
    return [(name, int(num, 16)) for num, name in CODE.findall(live(path))]


def merge(first, second, what):
    held = {}
    for name, num in first:
        held.setdefault(name, num)
    out = list(first)
    for name, num in second:
        if name not in held:
            out.append((name, num))
        elif held[name] != num:
            sys.exit(f"{what}: {name} is {held[name]:#x} in one table and {num:#x} in the other")
    return out


def write(out, name, rows, source, width, empty=False):
    rows = [(row, num) for row, num in rows if row or empty]
    for row, _ in rows:
        if (not row and not empty) or row.startswith("#") or any(c.isspace() and c != " " for c in row):
            sys.exit(f"{name}: a name cinnabar can't keep on one line: {row!r}")
    lines = [f"# {line}" for line in source]
    lines += [f"{row} {num:#0{width + 2}x}" for row, num in rows]
    (out / name).write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"{name}: {len(rows)}")


OLD = {"iw5": "iw5_pc", "iw6": "iw6_pc", "iw7": "iw7", "s1": "s1_pc", "s2": "s2", "h1": "h1", "h2": "h2"}


def old(gsc, out):
    note = "written by tools/tables.py --old from gsc-tool by xensik (gpl-3.0), src/gsc/engine/"
    for game, file in OLD.items():
        write(out, f"{game}_code.txt", codes(gsc / f"{file}_code.cpp"), [note + f"{file}_code.cpp"], 2)
        for kind, width in (("func", 3), ("meth", 4), ("token", 4)):
            write(out, f"{game}_{kind}.txt", pairs(gsc / f"{file}_{kind}.cpp"), [note + f"{file}_{kind}.cpp"], width, empty=True)


def main():
    if len(sys.argv) == 3 and sys.argv[1] == "--old":
        out = pathlib.Path(__file__).resolve().parent.parent / "data"
        old(pathlib.Path(sys.argv[2]) / "src" / "gsc" / "engine", out)
        return
    if len(sys.argv) != 3:
        sys.exit(USAGE)
    gsc = pathlib.Path(sys.argv[1]) / "src" / "gsc" / "engine"
    nengine = pathlib.Path(sys.argv[2]) / "src" / "game" / "scripting" / "tokens"
    out = pathlib.Path(__file__).resolve().parent.parent / "data"
    out.mkdir(exist_ok=True)

    note = "written by tools/tables.py from gsc-tool by xensik (gpl-3.0), src/gsc/engine/"
    for game in ("iw8", "iw9", "s4"):
        write(out, f"{game}_code.txt", codes(gsc / f"{game}_code.cpp"), [note + f"{game}_code.cpp"], 2)

    for kind, width in (("func", 3), ("meth", 4), ("token", 4)):
        write(out, f"iw8_{kind}.txt", pairs(gsc / f"iw8_{kind}.cpp"), [note + f"iw8_{kind}.cpp"], width)

    for kind in ("func", "meth"):
        write(out, f"iw9_{kind}.txt", pairs(gsc / f"iw9_{kind}.cpp"), [note + f"iw9_{kind}.cpp"], 16)

    both = "and nengine's src/game/scripting/tokens/"
    for kind, width in (("func", 3), ("meth", 4), ("token", 4)):
        rows = merge(pairs(gsc / f"s4_{kind}.cpp"), pairs(nengine / f"s4_{kind}.cpp"), f"s4 {kind}")
        write(out, f"s4_{kind}.txt", rows, [note + f"s4_{kind}.cpp", both + f"s4_{kind}.cpp"], width)


main()
