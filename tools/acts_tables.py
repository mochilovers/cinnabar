#!/usr/bin/env python3
import pathlib
import re
import sys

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

CALL = re.compile(r"RegisterOpCode\(\s*PLATFORM_(\w+)\s*,\s*OPCODE_(\w+)\s*((?:,\s*0x[0-9A-Fa-f]+\s*)+)\)", re.S)
VALUE = re.compile(r"0x[0-9A-Fa-f]+")
COMMENT = re.compile(r"//[^\n]*")


def main():
    if len(sys.argv) != 2:
        sys.exit(USAGE)
    acts = pathlib.Path(sys.argv[1])
    out_dir = pathlib.Path(__file__).resolve().parent.parent / "data"
    for vm, name, platform in MAPS:
        source = acts / "src/core/acts/tools/gsc/opcodes" / name
        text = COMMENT.sub("", source.read_text(encoding="utf-8"))
        rows = []
        for plat, op, values in CALL.findall(text):
            if plat != platform:
                continue
            for value in VALUE.findall(values):
                rows.append((op, int(value, 16)))
        if not rows:
            sys.exit(f"{source}: no {platform} opcodes found")
        out = out_dir / f"{vm}_code.txt"
        lines = [f"# written by tools/acts_tables.py from atian-cod-tools by ate47 (gpl-3.0), "
                 f"src/core/acts/tools/gsc/opcodes/{name}, PLATFORM_{platform}"]
        grouped = {}
        for op, value in rows:
            grouped.setdefault(op, []).append(value)
        lines += [op + "".join(f" 0x{value:x}" for value in values) for op, values in grouped.items()]
        out.write_text("\n".join(lines) + "\n", encoding="utf-8")
        print(f"wrote {out} ({len(rows)} rows)")


if __name__ == "__main__":
    main()
