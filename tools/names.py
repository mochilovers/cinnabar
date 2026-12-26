#!/usr/bin/env python3
import collections
import concurrent.futures
import csv
import pathlib
import re
import struct
import subprocess
import sys
import tempfile

USAGE = "usage: python3 tools/names.py <HashIndex checkout> <atian-cod-tools checkout> <jup|bo6|bo7|any game>=<folder of scripts>..."

ROOT = pathlib.Path(__file__).resolve().parent.parent
DATA = ROOT / "data"
TABLES = {"jup": "jup", "bo6": "t10_bo6", "bo7": "t11_bo7"}
BUILTINS = (("func", 8), ("meth", 9))
FROM_SOURCE = {"bo6"}

MASK = (1 << 64) - 1
SCR = 0x10000000233


def fnv(name, start):
    for byte in name:
        start = ((start ^ byte) * SCR) & MASK
    return start


KEY = b"zt@f3yp(d[kkd=_@"
WAYS = {
    "jup": lambda name: fnv(name, 0x79D6530B0BB9B5D1),
    "t10": lambda name: fnv(name[1:], fnv(name[:1] + KEY, 0x1C2F2E3C8A257D07)),
}
FIELD = {"jup": "jup", "bo6": "t10", "bo7": "t10"}

STRING = re.compile(r'([#@%&so]?)"((?:[^"\\]|\\.)*)"')
PATH = re.compile(r"\w+(?:\\\w+)+")
NAME = re.compile(r"[A-Za-z_]\w*")
STAND_IN = re.compile(r"(?:function|var|namespace|event|class|script|hash|file|LOC|_id|_func|_meth)_([0-9a-fA-F]+)")


def split(items, parts=64):
    return [items[n::parts] for n in range(parts) if items[n::parts]]


def spread(pool, work, items):
    return [out for part in pool.map(work, split(items)) for out in part]


def clean(name):
    name = name.lower().replace("\\", "/")
    fits = name.isascii() and name.isprintable() and name == name.strip() and 0 < len(name) < 256
    return name if fits and '"' not in name and name[0] != "#" else None


def listed(file):
    with file.open(encoding="utf-8", errors="replace", newline="") as lines:
        return {name for name in (clean(line.rstrip("\r\n").partition(",")[2]) for line in lines) if name}


def hashed(part):
    return [(name, [by(name.encode()) for by in WAYS.values()]) for name in part]


def u(data, at, kind):
    return struct.unpack_from("<" + kind, data, at)[0]


def links(file):
    data = file.read_bytes()
    exports = [u(data, u(data, 0x40, "I") + 40 * n, "Q") for n in range(u(data, 0x18, "H"))]
    imports = []
    at = u(data, 0x4C, "I")
    for _ in range(u(data, 0x1E, "H")):
        imports.append((u(data, at, "Q"), data[at + 19] & 0xF))
        at += 24 + 4 * u(data, at + 16, "H")
    return exports, imports


def words(text):
    paths = PATH.findall(text)
    found = {*NAME.findall(text), *(quoted for _, quoted in STRING.findall(text)), *paths, *(path + ".gsc" for path in paths)}
    return {name for name in map(clean, found) if name and not STAND_IN.fullmatch(name) and not name.startswith("_encstr_")}


def script(file):
    lines = file.read_text(encoding="utf-8", errors="replace").splitlines()
    return words("\n".join(line for line in lines if not line.lstrip().startswith("//")))


def of_game(pool, game, folders):
    called, defined, said = collections.defaultdict(set), set(), set()
    for folder in folders:
        files = sorted(folder.rglob("*.gscc")) if game in TABLES else []
        for exports, imports in pool.map(links, files, chunksize=32):
            defined.update(exports)
            for name, kind in imports:
                if kind & 8:
                    called[8 | kind & 1].add(name)
        with tempfile.TemporaryDirectory() as out:
            command = ["cargo", "run", "--release", "--quiet", "--", "decompile", str(folder), "-g", game, "-o", out]
            subprocess.run(command, cwd=ROOT, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            files = list(pathlib.Path(out).rglob("*.?sc"))
            said.update(*pool.map(script, files, chunksize=32))
            print(f"{game}: {len(files)} scripts of {folder} read")
    if game in FROM_SOURCE:
        called = {kind: names - defined for kind, names in called.items()}
    return called, said


def kinds_of(order, called):
    funcs, meths = called[8] - called[9], called[9] - called[8]
    wrong = least = sum(num in funcs for num in order)
    first = 0
    for n, num in enumerate(order, 1):
        wrong += (num in meths) - (num in funcs)
        if wrong < least:
            first, least = n, wrong
    print(f"jup: {first} functions and {len(order) - first} methods in acts' list, {least} called as the other")
    return {8: called[8] | set(order[:first]), 9: called[9] | set(order[first:])}


def save(file, head, lines):
    (DATA / file).write_text("\n".join([f"# {head}", *lines]) + "\n", encoding="utf-8", newline="\n")


def builtins(game, called, names):
    for what, kind in BUILTINS:
        found = [(names.get(num), num) for num in called[kind]]
        lines = [f"{name} {num:#018x}" for name, num in sorted(row for row in found if row[0])]
        lines += [f"function_{num:x} {num:#018x}" for name, num in sorted(found, key=lambda row: row[1]) if not name]
        source = "acts' config/funcs_mwiii.csv and the game's scripts" if game == "jup" else "the game's scripts"
        file = f"{TABLES[game]}_{what}.txt"
        save(file, f"written by tools/names.py from {source}, names from HashIndex by ate47 (mit) and data/", lines)
        print(f"{file}: {len(lines)}, {sum(bool(name) for name, _ in found)} with a name")


def held(file):
    names = {name.rsplit(" 0x", 1)[0].lower() for name in file.read_text(encoding="utf-8").splitlines() if name[0] != "#"}
    return {name for name in names if clean(name) and not STAND_IN.fullmatch(name)}


def main():
    folders = collections.defaultdict(list)
    for arg in sys.argv[3:]:
        game, found, folder = arg.partition("=")
        if not found:
            sys.exit(USAGE)
        folders[game].append(pathlib.Path(folder).resolve())
    if not set(TABLES) <= set(folders):
        sys.exit(USAGE)

    index, acts = (pathlib.Path(arg) for arg in sys.argv[1:3])
    with (acts / "config" / "funcs_mwiii.csv").open(encoding="utf-8") as lines:
        order = [int(row["name"], 16) for row in csv.DictReader(lines)]
    lists = [file for kind in ("scr", "global") for file in (index / "hashes" / kind).glob("*.csv")]
    names = set().union(*map(listed, lists), *(held(file) for kind in ("func", "meth", "token") for file in DATA.glob(f"*_{kind}.txt")))

    calls = {}
    with concurrent.futures.ProcessPoolExecutor() as pool:
        for game in folders:
            called, said = of_game(pool, game, folders[game])
            names |= said
            if game in TABLES:
                calls[game] = called

        stems = {name[:-4] for name in names if "/" in name and name.endswith((".gsc", ".csc"))}
        names |= {stem.rsplit("/", 1)[1] for stem in stems}

        fields = {way: {} for way in WAYS}
        for name, nums in spread(pool, hashed, sorted(filter(NAME.fullmatch, names))):
            for way, num in zip(WAYS, nums):
                fields[way][num] = name

    calls["jup"] = kinds_of(order, calls["jup"])
    for game, called in calls.items():
        builtins(game, called, fields[FIELD[game]])


if __name__ == "__main__":
    main()
