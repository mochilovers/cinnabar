#!/usr/bin/env python3
import pathlib
import re
import sys

from acts_opcodes import FOLDER, rows_of, write

USAGE = "usage: python3 tools/acts_tables.py <atian-cod-tools checkout>"

MAPS = [
    ("t7_1a", "gsc_opcodes_t7_1a.hpp", "PC"),
    ("t7_1b", "gsc_opcodes_t7_1b.hpp", "PC"),
    ("t7_1c", "gsc_opcodes_t7_1c.hpp", "PC"),
    ("t8_31", "gsc_opcodes_t8_31.hpp", "PLAYSTATION"),
    ("t8_34", "gsc_opcodes_t8_34.hpp", "PC"),
    ("t8_35", "gsc_opcodes_t8_35.hpp", "PC"),
    ("t8_36", "gsc_opcodes_t8_36.hpp", "PC"),
    ("t9_37", "gsc_opcodes_t9_37.hpp", "PC"),
    ("t9_38", "gsc_opcodes_t9_38.hpp", "PC"),
]

COMMENT = re.compile(r"//[^\n]*")


def main():
    if len(sys.argv) != 2:
        sys.exit(USAGE)
    for vm, name, platform in MAPS:
        source = pathlib.Path(sys.argv[1]) / FOLDER / name
        text = COMMENT.sub("", source.read_text(encoding="utf-8"))
        rows = rows_of(text, platform)
        if not rows:
            sys.exit(f"{source}: no {platform} opcodes found")
        grouped = {}
        for op, value in rows:
            grouped.setdefault(op, []).append(value)
        lines = [op + "".join(f" 0x{value:x}" for value in values) for op, values in grouped.items()]
        write(f"{vm}_code.txt", "acts_tables.py", f"{FOLDER}/{name}, PLATFORM_{platform}", lines, f"{len(rows)} rows")


if __name__ == "__main__":
    main()
