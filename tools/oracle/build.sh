#!/usr/bin/env bash
set -euo pipefail
gsc=$(cd "$1" && pwd)
out=$(mkdir -p "$2" && cd "$2" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
data="$here/../../data"
rm -rf "$out/include" && cp -r "$gsc/include" "$out/include"
mkdir -p "$out/src" "$out/obj"
sed "s/props::offs9/props::offs8/" "$gsc/src/gsc/engine/iw8.cpp" > "$out/src/iw8.cpp"
cp "$here/oracle.cpp" "$out/src/"
python3 -I - "$gsc/src/gsc/assembler.cpp" "$out/src/assembler.cpp" <<'PY'
import pathlib, re, sys
text = pathlib.Path(sys.argv[1]).read_text()
was = r"(static_cast<i16>\(addr - index - 4\)\);\s+script_\.write<u(?:8|16)>\()0\);"
text, count = re.subn(was, r"\g<1>static_cast<u8>((addr - index - 4) >> 16));", text)
if count != 2:
    sys.exit(f"iw9's switch offsets: {count} places, not 2")
own = "ctx_->engine() != engine::iw8 || ctx_->props() & props::offs9"
was = r"\(std::stoi\((inst\.data\[[^;]*?\])\) & 0xFFFFFF\) \+ 0x800000"
text, count = re.subn(was, rf"((std::stoi(\1) < 0 && ({own})) ? std::stoi(\1) : std::stoi(\1) & 0xFFFFFF) + 0x800000", text)
if count != 1:
    sys.exit(f"a negative case: {count} places, not 1")
pathlib.Path(sys.argv[2]).write_text(text)
PY
python3 -I "$here/switch.py" "$gsc/src/gsc/compiler.cpp" "$out/src/compiler.cpp"
python3 -I - "$data" "$out" <<'PY'
import pathlib, re, sys
data, out = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
for game, top in (("s4", "0x110F4"), ("iw8", "0x1472F")):
    h = out / f"include/xsk/gsc/engine/{game}.hpp"
    t = re.sub(r"max_string_id = \w+", f"max_string_id = {top}", h.read_text())
    for kind, ty in (("func", "u16"), ("meth", "u16"), ("token", "u32")):
        rows = [l.rsplit(" ", 1) for l in (data / f"{game}_{kind}.txt").read_text().splitlines() if l and not l.startswith("#")]
        body = ",\n".join(f'    {{ {num}, "{name}" }}' for name, num in rows)
        (out / "src" / f"{game}_{kind}.cpp").write_text(
            f'#include "xsk/gsc/engine/{game}.hpp"\nnamespace xsk::gsc::{game} {{\n'
            f'extern std::array<std::pair<{ty}, char const*>, {kind}_count> const {kind}_list\n{{{{\n{body}\n}}}};\n}}\n')
        t = re.sub(rf"{kind}_count = \d+", f"{kind}_count = {len(rows)}", t)
    h.write_text(t)
PY
engine="iw8_code iw9 iw9_code iw9_func iw9_meth iw9_path iw9_hash s4 s4_code"
srcs=("$out"/src/{assembler,compiler}.cpp "$gsc"/src/gsc/common/*.cpp "$gsc"/src/utils/*.cpp)
for s in "$gsc"/src/gsc/*.cpp; do [ -f "$out/src/${s##*/}" ] || srcs+=("$s"); done
for e in $engine; do srcs+=("$gsc/src/gsc/engine/$e.cpp"); done
for e in iw8 iw8_func iw8_meth iw8_token s4_func s4_meth s4_token oracle; do srcs+=("$out/src/$e.cpp"); done
build() {
    [ -f "$2" ] || g++ -std=c++20 -O1 -w -I"$3" -c "$1" -o "$2" &
    while [ "$(jobs -r | wc -l)" -ge "${JOBS:-3}" ]; do wait -n; done
}
objs=()
for s in "${srcs[@]}"; do
    o="$out/obj/$(basename "${s%.cpp}").o"
    objs+=("$o")
    build "$s" "$o" "$out/include"
done
own=("${objs[@]}")
for e in iw8 iw8_func iw8_meth iw8_token; do
    own=("${own[@]/%\/obj\/$e.o//obj/120_$e.o}")
    build "$gsc/src/gsc/engine/$e.cpp" "$out/obj/120_$e.o" "$gsc/include"
done
wait
g++ -o "$out/oracle" "${objs[@]}" -lz
g++ -o "$out/oracle_120" "${own[@]}" -lz
echo "built $out/oracle and $out/oracle_120"
