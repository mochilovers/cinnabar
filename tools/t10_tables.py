#!/usr/bin/env python3
import pathlib
import re
import sys

USAGE = "usage: python3 tools/t10_tables.py <atian-cod-tools checkout>"

VALUE = re.compile(r"0x[0-9A-Fa-f]+")
OPCODES = "src/core/acts/tools/gsc/opcodes"
VMS = [
    (f"{OPCODES}/gsc_opcodes_t10_14.hpp", "VMI_T10_14", "bo6", {"PLATFORM_BO6": "t10_bo6_code.txt", "PLATFORM_BO6_V1": "t10_bo6v1_code.txt"}),
    (f"{OPCODES}/gsc_opcodes_sat_1a.hpp", "VMI_SAT_1A", "bo7", {"PLATFORM_BO7": "t11_bo7_code.txt"}),
]
EXTRA = {"PLATFORM_BO6": [("IW_GetAnim", 0x4C)]}


def rows_of(text, platform):
    call = re.compile(rf"RegisterOpCode\(\s*{platform}\s*,\s*OPCODE_(\w+)\s*((?:,\s*0x[0-9A-Fa-f]+\s*)+)\)")
    rows = []
    for name, values in call.findall(text):
        for value in VALUE.findall(values):
            rows.append((name, int(value, 16)))
    return rows


def write(checkout, path, vm, game, platforms):
    source = checkout / path
    text = source.read_text(encoding="utf-8")
    if vm not in text or f'"{game}"' not in text:
        sys.exit(f"{source}: not the vm '{game}' names")
    data = pathlib.Path(__file__).resolve().parent.parent / "data"
    for platform, file in platforms.items():
        rows = rows_of(text, platform)
        if not rows:
            sys.exit(f"{source}: no opcodes for {platform}")
        rows += EXTRA.get(platform, [])
        owner = {}
        kept = []
        for name, value in rows:
            if value > 0xFF:
                sys.exit(f"{name}: {value:#x} is past a byte, and {game}'s opcodes are one byte")
            if owner.setdefault(value, name) != name:
                sys.exit(f"{platform}: {value:#x} is both {owner[value]} and {name}")
            if (name, value) not in kept:
                kept.append((name, value))
        lines = [f"# written by tools/t10_tables.py from atian-cod-tools by ate47 (gpl-3.0), {path}, {platform}"]
        lines += [f"{name} 0x{value:02x}" for name, value in kept]
        out = data / file
        out.write_text("\n".join(lines) + "\n", encoding="utf-8")
        print(f"wrote {out} ({len(kept)} rows, {len(owner)} bytes)")


def main():
    if len(sys.argv) != 2:
        sys.exit(USAGE)
    for vm in VMS:
        write(pathlib.Path(sys.argv[1]), *vm)


if __name__ == "__main__":
    main()
