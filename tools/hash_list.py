#!/usr/bin/env python3
import pathlib
import struct
import sys

from names import BUILTINS, DATA, NAME, WAYS, clean

USAGE = "usage: python3 tools/hash_list.py <hashes101-bo7.cdb>"
TABLES = ("t11_bo7", "iw10")
CREDIT = ", hashes101 by hey101 and jacksonvey"


def unpacked(block):
    out, at = bytearray(), 0

    def length(at, size):
        while size >= 15:
            size += block[at]
            at += 1
            if block[at - 1] != 255:
                break
        return at, size

    while at < len(block):
        token = block[at]
        at, size = length(at + 1, token >> 4)
        out += block[at:at + size]
        at += size
        if at >= len(block):
            break
        back = struct.unpack_from("<H", block, at)[0]
        at, size = length(at + 2, token & 15)
        size += 4
        start = len(out) - back
        piece = out[start:start + size]
        out += (piece * (size // len(piece) + 1))[:size]
    return bytes(out)


def listed(file):
    data = file.read_bytes()
    magic, count, packed, size = struct.unpack_from("<4s3I", data)
    if magic != b"PNDB":
        sys.exit(f"{file}: not a .cdb")
    text = unpacked(data[16:16 + packed])
    if len(text) != size:
        sys.exit(f"{file}: damaged")
    names = text[:size - 8 * count].split(b"\0")[:count]
    return zip(struct.unpack_from(f"<{count}Q", text, size - 8 * count), names)


def main():
    if len(sys.argv) != 2:
        sys.exit(USAGE)
    rows = {num: clean(name.decode("latin-1")) for num, name in listed(pathlib.Path(sys.argv[1]))}
    for table in TABLES:
        for what, _ in BUILTINS:
            file = DATA / f"{table}_{what}.txt"
            head, *lines = file.read_text(encoding="utf-8").splitlines()
            held = [(name, int(num, 16)) for name, num in (line.rsplit(" ", 1) for line in lines)]
            found = 0
            for n, (name, num) in enumerate(held):
                new = rows.get(num)
                if name.startswith("function_") and new and NAME.fullmatch(new) and WAYS["t10"](new.encode()) == num:
                    held[n] = new, num
                    found += 1
            held.sort(key=lambda row: (row[0].startswith("function_"), row[1] if row[0].startswith("function_") else 0, row[0]))
            head = head if CREDIT in head else head + CREDIT
            text = "\n".join([head, *(f"{name} {num:#018x}" for name, num in held)]) + "\n"
            file.write_text(text, encoding="utf-8", newline="\n")
            named = sum(not name.startswith("function_") for name, _ in held)
            print(f"{file.name}: {found} named, {named} of {len(held)} have a name")


if __name__ == "__main__":
    main()
