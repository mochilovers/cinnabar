#!/usr/bin/env python3
import pathlib
import re
import sys

USAGE = "usage: python3 tools/jup_tables.py <atian-cod-tools checkout>"

CALL = re.compile(r"RegisterOpCode\(\s*PLATFORM_PC\s*,\s*OPCODE_(\w+)\s*((?:,\s*0x[0-9A-Fa-f]+\s*)+)\)")
VALUE = re.compile(r"0x[0-9A-Fa-f]+")


def main():
    if len(sys.argv) != 2:
        sys.exit(USAGE)
    acts = pathlib.Path(sys.argv[1])
    source = acts / "src/core/acts/tools/gsc/opcodes/gsc_opcodes_jup_8b.hpp"
    text = source.read_text(encoding="utf-8")
    if "VMI_JUP_8B" not in text or '"mwiii"' not in text:
        sys.exit(f"{source}: not the vm 'mwiii' names")
    rows = []
    for name, values in CALL.findall(text):
        for value in VALUE.findall(values):
            rows.append((name, int(value, 16)))
    if not rows:
        sys.exit(f"{source}: no opcodes found")
    owner = {}
    for name, value in rows:
        if value > 0xFF:
            sys.exit(f"{name}: {value:#x} is past a byte, and mwiii's opcodes are one byte")
        if owner.setdefault(value, name) != name:
            sys.exit(f"{value:#x} is both {owner[value]} and {name}")
    out = pathlib.Path(__file__).resolve().parent.parent / "data/jup_code.txt"
    lines = [f"# written by tools/jup_tables.py from atian-cod-tools by ate47 (gpl-3.0), "
             "src/core/acts/tools/gsc/opcodes/gsc_opcodes_jup_8b.hpp"]
    lines += [f"{name} 0x{value:02x}" for name, value in rows]
    out.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"wrote {out} ({len(rows)} rows, {len(owner)} bytes)")


if __name__ == "__main__":
    main()
