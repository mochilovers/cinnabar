import pathlib
import re
import sys

FOLDER = "src/core/acts/tools/gsc/opcodes"
DATA = pathlib.Path(__file__).resolve().parent.parent / "data"

CALL = re.compile(r"RegisterOpCode\(\s*PLATFORM_(\w+)\s*,\s*OPCODE_(\w+)\s*((?:,\s*0x[0-9A-Fa-f]+\s*)+)\)")
VALUE = re.compile(r"0x[0-9A-Fa-f]+")


def rows_of(text, platform):
    calls = [(name, values) for given, name, values in CALL.findall(text) if given == platform]
    return [(name, int(value, 16)) for name, values in calls for value in VALUE.findall(values)]


def owners(rows, game, place=""):
    owner = {}
    for name, value in rows:
        if value > 0xFF:
            sys.exit(f"{name}: {value:#x} is past a byte, and {game}'s opcodes are one byte")
        if owner.setdefault(value, name) != name:
            sys.exit(f"{place}{value:#x} is both {owner[value]} and {name}")
    return owner


def write(file, tool, source, lines, counts):
    out = DATA / file
    head = f"# written by tools/{tool} from atian-cod-tools by ate47 (gpl-3.0), {source}"
    out.write_text("\n".join([head, *lines]) + "\n", encoding="utf-8")
    print(f"wrote {out} ({counts})")
