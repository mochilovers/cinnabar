#!/usr/bin/env python3
import json
import pathlib
import re
import sys

USAGE = "usage: python3 tools/docs.py <GSCLSP checkout>"

NAME = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
LEAD = re.compile(r"^\s*\d+\s*:\s*<[^>]*>\s*")


def clean(text):
    text = LEAD.sub("", text or "")
    return " ".join(text.replace("|", "/").split())


def rows(entries, kind):
    out = []
    for entry in entries:
        name = entry.get("name", "")
        if not NAME.fullmatch(name):
            continue
        params, notes = [], []
        for arg in entry.get("args") or []:
            if isinstance(arg, str):
                params.append(arg.replace(" ", "_"))
                notes.append("")
                continue
            named = (arg.get("name") or "").strip().replace(" ", "_")
            if not named:
                continue
            params.append(named if arg.get("required", True) else named + "?")
            notes.append(clean(arg.get("description")))
        count = lambda key: "" if entry.get(key) is None else str(entry[key])
        fields = [name, kind, count("minArgs"), count("maxArgs"), count("observedCalls"), entry.get("target") or "", ",".join(params), " | ".join(notes)]
        if any("\t" in f or "\n" in f for f in fields):
            sys.exit(f"{name}: a field cinnabar can't keep on one line")
        out.append("\t".join(fields))
    return out


def main():
    if len(sys.argv) != 2:
        sys.exit(USAGE)
    data = pathlib.Path(sys.argv[1]) / "GSCLSP.Core" / "data"
    out = pathlib.Path(__file__).resolve().parent.parent / "data"
    for source in sorted(data.glob("*_builtins.json")):
        game = source.name.split("_")[0]
        doc = json.loads(source.read_text(encoding="utf-8"))
        lines = [f"# written by tools/docs.py from GSCLSP by Lierrmm and mjkzy (mit), GSCLSP.Core/data/{source.name}"]
        lines += rows(doc.get("functions", []), "f") + rows(doc.get("methods", []), "m")
        (out / f"{game}_docs.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")
        print(f"{game}_docs.txt: {len(lines) - 1}")


main()
