#!/usr/bin/env python3
import pathlib
import re
import sys

USAGE = """usage: python3 tools/tables.py <gsc-tool checkout> <nengine checkout>
       python3 tools/tables.py --old <gsc-tool checkout>
       python3 tools/tables.py --names <gsc-tool checkout>"""

DATA = pathlib.Path(__file__).resolve().parent.parent / "data"
KINDS = (("func", 3), ("meth", 4), ("token", 4))

PAIR = re.compile(r'\{\s*(0x[0-9A-Fa-f]+)\s*,\s*"([^"]*)"\s*\}')
CRYPT = re.compile(r"\{\s*crypt::(\w+)\s*,\s*(-?\d+)\s*\}")
CODE = re.compile(r'\{\s*(0x[0-9A-Fa-f]+)\s*,\s*opcode::(\w+)\s*\}')


def live(path):
    lines = path.read_text(encoding="utf-8").splitlines()
    return "\n".join(line for line in lines if not line.lstrip().startswith("//"))


def pairs(path):
    return [(name, int(num, 16)) for num, name in PAIR.findall(live(path))]


def calls(rows):
    return [(name if name.startswith("_") else name.lower(), num) for name, num in rows]


def codes(path):
    return [(name, int(num, 16)) for num, name in CODE.findall(live(path))]


def s4_sources(kind):
    return [f"{written('')}s4_{kind}.cpp", f"and nengine's src/game/scripting/tokens/s4_{kind}.cpp"]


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


def engine(checkout):
    return pathlib.Path(checkout) / "src" / "gsc" / "engine"


def written(way):
    return f"written by tools/tables.py{way} from gsc-tool by xensik (gpl-3.0), src/gsc/engine/"


def save(name, lines):
    (DATA / name).write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")


def write(name, rows, source, width, empty=False):
    rows = [(row, num) for row, num in rows if row or empty]
    for row, _ in rows:
        if (not row and not empty) or row.startswith("#") or any(c.isspace() and c != " " for c in row):
            sys.exit(f"{name}: a name cinnabar can't keep on one line: {row!r}")
    lines = [f"# {line}" for line in source]
    lines += [f"{row} {num:#0{width + 2}x}" for row, num in rows]
    save(name, lines)
    print(f"{name}: {len(rows)}")


OLD = {"iw5": "iw5_pc", "iw6": "iw6_pc", "iw7": "iw7", "s1": "s1_pc", "s2": "s2", "h1": "h1", "h2": "h2"}


def old(gsc):
    note = written(" --old")
    for game, file in OLD.items():
        write(f"{game}_code.txt", codes(gsc / f"{file}_code.cpp"), [note + f"{file}_code.cpp"], 2)
        for kind, width in KINDS:
            write(f"{game}_{kind}.txt", pairs(gsc / f"{file}_{kind}.cpp"), [note + f"{file}_{kind}.cpp"], width, empty=True)


def vanguard(gsc):
    more = "and gsc-tool's main branch (--names)"
    for kind, width in (("func", 3), ("meth", 4)):
        lines = (DATA / f"s4_{kind}.txt").read_text(encoding="utf-8").splitlines()
        rows = [line.rsplit(" ", 1) for line in lines if not line.startswith("#")]
        rows = [(name, int(num, 16)) for name, num in rows]
        held = {}
        for name, num in rows:
            held.setdefault(name, []).append(num)
        for name, num in calls(pairs(gsc / f"s4_{kind}.cpp")):
            if name not in held:
                rows.append((name, num))
            elif num not in held[name]:
                sys.exit(f"s4 {kind}: {name} is {held[name][0]:#x} here and {num:#x} in main")
        write(f"s4_{kind}.txt", rows, [*s4_sources(kind), more], width)


LATER = {
    "scripts/mp/killstreaks/nuke",
    "allowable_double_attachments",
    "beginbrc130playeraniminfilsequence",
    "bot_invalid_attachment_combos",
    "calculatespawndisttoballstart",
    "distsqtoballstart",
    "getjuggtimeoutenabled",
    "helperdrone_watchscamblereffectdist",
    "hudammount",
    "infilfreefallparachuteaudio",
    "ismeleedefaultweapon",
    "vehicle_clearpreventcollisiondamagefortimeafterexit",
    "vehicle_docollisiondamage",
    "vehicle_preventcollisiondamagefortimeafterexit",
    "vehicle_preventcollisiondamagefortimeafterexitinternal",
    "vehicle_shoulddocollisiondamage",
}


def once(rows):
    held = {}
    for name, num in rows:
        if name not in held or name in LATER:
            held[name] = num
    return sorted(held.items(), key=lambda row: row[1])


LAST_120 = {"func": 0x418, "meth": 0x8786, "token": 0xE2C0}


def version_120(gsc):
    note = written("")
    for kind, width in KINDS[:2]:
        rows = [(name, num) for name, num in pairs(gsc / f"iw8_{kind}.cpp") if num <= LAST_120[kind]]
        write(f"iw8_120_{kind}.txt", rows, [note + f"iw8_{kind}.cpp"], width)


LOST = {"getplayergpadenabled": 0x8737, "setautoboxcalculationusingdobj": 0x8788}


def settled(rows):
    if LOST.keys() & dict(rows).keys():
        return rows
    kept = [(name, num) for name, num in rows if num not in (0x8737, 0x8738)]
    return [(name, num - (0x8738 < num < 0x8789)) for name, num in kept] + list(LOST.items())


def crypt(gsc):
    routines, turns = live(gsc / "iw8_crypt.cpp").split("crypt_rots\n", 1)
    turns = "".join(re.findall(r"\d", turns))
    lines = [f"# {written(' --names')}iw8_crypt.cpp"]
    for way, value in CRYPT.findall(routines):
        row = int(value) * 254
        lines.append({"none": way, "rot": f"{way} {turns[row:row + 254]}"}.get(way, f"{way} {value}"))
    save("iw8_crypt.txt", lines)
    print(f"iw8_crypt.txt: {len(lines) - 1}")


def warfare(gsc):
    note = written(" --names")
    for kind, width in KINDS:
        rows = pairs(gsc / f"iw8_{kind}.cpp")
        if kind == "meth":
            rows = settled(rows)
        held = once(rows)
        write(f"iw8_{kind}.txt", held, [note + f"iw8_{kind}.cpp"], width)
        if kind == "token":
            now = dict(held)
            moved = [(name, num) for name, num in rows if num <= LAST_120[kind] and num != now[name]]
            write(f"iw8_120_{kind}.txt", moved, [note + f"iw8_{kind}.cpp"], width)


def main():
    if len(sys.argv) != 3:
        sys.exit(USAGE)
    if sys.argv[1] == "--names":
        gsc = engine(sys.argv[2])
        vanguard(gsc)
        warfare(gsc)
        crypt(gsc)
        return
    if sys.argv[1] == "--old":
        old(engine(sys.argv[2]))
        return
    gsc = engine(sys.argv[1])
    nengine = pathlib.Path(sys.argv[2]) / "src" / "game" / "scripting" / "tokens"
    DATA.mkdir(exist_ok=True)

    note = written("")
    for game in ("iw8", "iw9", "s4"):
        write(f"{game}_code.txt", codes(gsc / f"{game}_code.cpp"), [note + f"{game}_code.cpp"], 2)
    version_120(gsc)

    for kind in ("func", "meth"):
        write(f"iw9_{kind}.txt", pairs(gsc / f"iw9_{kind}.cpp"), [note + f"iw9_{kind}.cpp"], 16)

    for kind, width in KINDS:
        rows = merge(pairs(gsc / f"s4_{kind}.cpp"), pairs(nengine / f"s4_{kind}.cpp"), f"s4 {kind}")
        write(f"s4_{kind}.txt", rows if kind == "token" else calls(rows), s4_sources(kind), width)


main()
