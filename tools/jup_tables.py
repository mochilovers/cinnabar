#!/usr/bin/env python3
import pathlib
import sys

from acts_opcodes import FOLDER, owners, rows_of, write

USAGE = "usage: python3 tools/jup_tables.py <atian-cod-tools checkout>"
MAPS = [
    ("gsc_opcodes_jup_8b.hpp", "VMI_JUP_8B", "mwiii", "jup_code.txt", [("WaitTillMatch2", 0xA0)]),
    ("gsc_opcodes_jup_8a.hpp", "VMI_JUP_8A", "mwiiia", "jup_sp_code.txt", [("WaitTillMatch2", 0x45)]),
]


def main():
    if len(sys.argv) != 2:
        sys.exit(USAGE)
    for file, vm, game, out, extra in MAPS:
        path = f"{FOLDER}/{file}"
        source = pathlib.Path(sys.argv[1]) / path
        text = source.read_text(encoding="utf-8")
        if vm not in text or f'"{game}"' not in text:
            sys.exit(f"{source}: not the vm '{game}' names")
        rows = rows_of(text, "PC")
        if not rows:
            sys.exit(f"{source}: no opcodes found")
        rows += extra
        owner = owners(rows, game)
        lines = [f"{name} 0x{value:02x}" for name, value in rows]
        write(out, "jup_tables.py", path, lines, f"{len(rows)} rows, {len(owner)} bytes")


if __name__ == "__main__":
    main()
