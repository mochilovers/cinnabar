#!/usr/bin/env python3
import pathlib
import sys

from acts_opcodes import FOLDER, owners, rows_of, write

USAGE = "usage: python3 tools/t10_tables.py <atian-cod-tools checkout>"

VMS = [
    (f"{FOLDER}/gsc_opcodes_t10_14.hpp", "VMI_T10_14", "bo6", {"BO6": "t10_bo6_code.txt", "BO6_V1": "t10_bo6v1_code.txt"}),
    (f"{FOLDER}/gsc_opcodes_sat_1a.hpp", "VMI_SAT_1A", "bo7", {"BO7": "t11_bo7_code.txt"}),
    (f"{FOLDER}/gsc_opcodes_iw10_1a.hpp", "VMI_SAT_1A", "mw4_1a", {"MW4": "iw10_1a_code.txt"}),
    (f"{FOLDER}/gsc_opcodes_iw10_1b.hpp", "VMI_IW10_1B", "mw4_1b", {"PC": "iw10_1b_code.txt"}),
    (f"{FOLDER}/gsc_opcodes_iw10_1c.hpp", "VMI_IW10_1C", "mw4", {"PC": "iw10_code.txt"}),
]
EXTRA = {
    "BO6": [("IW_GetAnim", 0x4C)],
    "BO7": [
        ("DevOp", 0x02),
        ("IW_GetThread", 0x07),
        ("WaitTillMatch2", 0x12),
        ("T10_GetVector4", 0x1A),
        ("GetWorldObject", 0x44),
        ("IW_GetTagHash", 0x58),
        ("T10_Vector4", 0x59),
        ("Bit_Xor", 0x5E),
        ("T10_Vector2", 0x83),
        ("T10_GetVector2", 0x8F),
        ("IW_GetAnim", 0x97),
    ],
}


def tables(checkout, path, vm, game, platforms):
    source = checkout / path
    text = source.read_text(encoding="utf-8")
    if vm not in text or f'"{game}"' not in text:
        sys.exit(f"{source}: not the vm '{game}' names")
    for platform, file in platforms.items():
        rows = rows_of(text, platform)
        if not rows:
            sys.exit(f"{source}: no opcodes for PLATFORM_{platform}")
        rows += EXTRA.get(platform, [])
        owner = owners(rows, game, f"PLATFORM_{platform}: ")
        kept = dict.fromkeys(rows)
        lines = [f"{name} 0x{value:02x}" for name, value in kept]
        write(file, "t10_tables.py", f"{path}, PLATFORM_{platform}", lines, f"{len(kept)} rows, {len(owner)} bytes")


def main():
    if len(sys.argv) != 2:
        sys.exit(USAGE)
    for vm in VMS:
        tables(pathlib.Path(sys.argv[1]), *vm)


if __name__ == "__main__":
    main()
