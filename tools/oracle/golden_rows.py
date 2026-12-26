import pathlib

TESTS = pathlib.Path(__file__).resolve().parent.parent.parent / "tests"


def summed(data):
    value = 0xCBF29CE484222325
    for byte in data:
        value ^= byte
        value = (value * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return f"{len(data)} {value:016x}"


def save(name, head, rows):
    path = TESTS / name
    path.write_text("\n".join(head + rows) + "\n", encoding="utf-8", newline="\n")
    print(f"{path.name}: {len(rows)} rows")
