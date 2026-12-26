#!/usr/bin/env python3
import pathlib
import subprocess
import sys
import tempfile

from golden_rows import TESTS, save, summed

USAGE = "usage: python3 tools/oracle/golden.py <build folder of tools/oracle/build.sh>"


def main():
    if len(sys.argv) != 2:
        sys.exit(USAGE)
    folder = pathlib.Path(sys.argv[1]).resolve()
    games = {"iw8": ("oracle", "iw8"), "iw8_120": ("oracle_120", "iw8"), "iw9": ("oracle", "iw9"), "s4": ("oracle", "s4")}
    head = [
        "# gsc-tool's own output for each corpus script, from tools/oracle (see docs/testing.md):",
        "# script game build, then each of bytecode, stack, devmap as length and fnv-1a 64",
    ]
    rows = []
    with tempfile.TemporaryDirectory() as scratch:
        out = pathlib.Path(scratch) / "out"
        for script in sorted((TESTS / "corpus").glob("*.gsc")):
            for game, (oracle, asked) in games.items():
                for build in ("dev", "prod"):
                    run = [str(folder / oracle), asked, build, script.name, script.name, str(out), "."]
                    subprocess.run(run, cwd=script.parent, check=True)
                    parts = [summed(pathlib.Path(f"{out}.{kind}").read_bytes()) for kind in ("bytecode", "stack", "devmap")]
                    rows.append(f"{script.name} {game} {build} {' '.join(parts)}")
    save("golden.txt", head, rows)


main()
