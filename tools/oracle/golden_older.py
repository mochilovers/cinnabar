#!/usr/bin/env python3
import pathlib
import re
import subprocess
import sys
import tempfile

from golden_rows import TESTS, save, summed

USAGE = "usage: python3 tools/oracle/golden_older.py <build folder of tools/oracle/older.sh>"

OLDER = ["iw5", "iw6", "iw7", "s1", "s2", "h1", "h2"]
NEWER = ["iw8", "s4"]
PLACED = re.compile(r"^\[ERROR\]:\w+:[^:]*:(\d+):(\d+): (.*)$")
BARE = re.compile(r"^\[ERROR\]: (.*)$")


def failure(said, unplaced):
    for line in said.splitlines():
        placed = PLACED.match(line)
        if placed:
            col = "-" if unplaced else placed.group(2)
            return f"fail {placed.group(1)} {col} {placed.group(3)}"
        bare = BARE.match(line)
        if bare:
            return f"fail 0 0 {bare.group(1)}"
    sys.exit(f"gsc-tool said something this script can't read: {said!r}")


def text(data):
    lines = data.replace(b"\r\n", b"\n").splitlines(keepends=True)
    return b"".join(line for line in lines if not line.startswith(b"//"))


def golden(oracle, folders, games, kinds, more):
    rows = []
    with tempfile.TemporaryDirectory() as scratch:
        out = pathlib.Path(scratch) / "out"
        for script in [s for folder in folders for s in sorted(folder.glob("*.gsc"))]:
            for game in games:
                for build in ("dev", "prod"):
                    run = subprocess.run(
                        [str(oracle), "comp", game, build, script.name, str(out), ".", *more],
                        cwd=script.parent,
                        capture_output=True,
                        text=True,
                    )
                    head = f"{script.name} {game} {build}"
                    if run.returncode != 0:
                        rows.append(f"{head} {failure(run.stdout + run.stderr, game in NEWER)}")
                        continue
                    parts = []
                    for kind in kinds:
                        if kind == "devmap" and game in NEWER:
                            parts.append("-")
                            continue
                        data = pathlib.Path(f"{out}.{kind}").read_bytes()
                        if kind in ("listing", "source"):
                            data = text(data)
                        parts.append(summed(data))
                    rows.append(f"{head} {' '.join(parts)}")
    return rows


def main():
    if len(sys.argv) != 2:
        sys.exit(USAGE)
    oracle = pathlib.Path(sys.argv[1]).resolve() / "older"
    head = [
        "# gsc-tool main's own output for each script of tests/corpus and tests/older and each older game,",
        "# from tools/oracle/older.sh (see docs/testing.md): script game build, then each of bytecode, stack,",
        "# devmap as length and fnv-1a 64, or fail, the line, the column and gsc-tool's words",
    ]
    kinds = ["bytecode", "stack", "devmap"]
    save("golden_older.txt", head, golden(oracle, [TESTS / "corpus", TESTS / "older"], OLDER, kinds, []))
    head = [
        "# gsc-tool main's own output for each script of tests/custom and each game but iw9, with the functions, methods",
        "# and defines of tests/custom/given.txt added to it, from tools/oracle/older.sh (see docs/testing.md):",
        "# script game build, then each of bytecode, stack, devmap, listing, decompile as length and fnv-1a 64,",
        "# or fail, the line, the column and gsc-tool's words; iw8 and s4 without the devmap and the column, whose",
        "# places cinnabar takes from old_code",
    ]
    kinds += ["listing", "source"]
    save("golden_custom.txt", head, golden(oracle, [TESTS / "custom"], OLDER + NEWER, kinds, ["given.txt"]))


main()
