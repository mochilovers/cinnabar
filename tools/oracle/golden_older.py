#!/usr/bin/env python3
import pathlib
import re
import subprocess
import sys
import tempfile

USAGE = "usage: python3 tools/oracle/golden_older.py <build folder of tools/oracle/older.sh>"

GAMES = ["iw5", "iw6", "iw7", "s1", "s2", "h1", "h2"]
PLACED = re.compile(r"^\[ERROR\]:\w+:[^:]*:(\d+):(\d+): (.*)$")
BARE = re.compile(r"^\[ERROR\]: (.*)$")


def fnv(data):
    value = 0xCBF29CE484222325
    for byte in data:
        value ^= byte
        value = (value * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return value


def failure(said):
    for line in said.splitlines():
        placed = PLACED.match(line)
        if placed:
            return f"fail {placed.group(1)} {placed.group(2)} {placed.group(3)}"
        bare = BARE.match(line)
        if bare:
            return f"fail 0 0 {bare.group(1)}"
    sys.exit(f"gsc-tool said something this script can't read: {said!r}")


def main():
    if len(sys.argv) != 2:
        sys.exit(USAGE)
    oracle = pathlib.Path(sys.argv[1]).resolve() / "older"
    here = pathlib.Path(__file__).resolve().parent.parent.parent
    folders = [here / "tests" / "corpus", here / "tests" / "older"]
    rows = [
        "# gsc-tool main's own output for each script of tests/corpus and tests/older and each older game,",
        "# from tools/oracle/older.sh (see docs/testing.md): script game build, then each of bytecode, stack,",
        "# devmap as length and fnv-1a 64, or fail, the line, the column and gsc-tool's words",
    ]
    with tempfile.TemporaryDirectory() as scratch:
        out = pathlib.Path(scratch) / "out"
        for script in [s for folder in folders for s in sorted(folder.glob("*.gsc"))]:
            for game in GAMES:
                for build in ("dev", "prod"):
                    run = subprocess.run(
                        [str(oracle), "comp", game, build, script.name, str(out), "."],
                        cwd=script.parent,
                        capture_output=True,
                        text=True,
                    )
                    head = f"{script.name} {game} {build}"
                    if run.returncode != 0:
                        rows.append(f"{head} {failure(run.stdout + run.stderr)}")
                        continue
                    parts = []
                    for kind in ("bytecode", "stack", "devmap"):
                        data = pathlib.Path(f"{out}.{kind}").read_bytes()
                        parts.append(f"{len(data)} {fnv(data):016x}")
                    rows.append(f"{head} {' '.join(parts)}")
    (here / "tests" / "golden_older.txt").write_text("\n".join(rows) + "\n", encoding="utf-8")
    print(f"{len(rows) - 3} rows")


main()
