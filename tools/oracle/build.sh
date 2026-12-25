#!/usr/bin/env bash
set -euo pipefail
gsc=$(cd "$1" && pwd)
out=$(mkdir -p "$2" && cd "$2" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
data="$here/../../data"
rm -rf "$out/include" && cp -r "$gsc/include" "$out/include"
mkdir -p "$out/src" "$out/obj"
cp "$here/oracle.cpp" "$out/src/"
python3 -I - "$data" "$out" <<'PY'
import pathlib, re, sys
data, out = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
counts = {}
for kind, ty in (("func", "u16"), ("meth", "u16"), ("token", "u32")):
    rows = [l.rsplit(" ", 1) for l in (data / f"s4_{kind}.txt").read_text().splitlines() if l and not l.startswith("#")]
    counts[kind] = len(rows)
    body = ",\n".join(f'    {{ {num}, "{name}" }}' for name, num in rows)
    (out / "src" / f"s4_{kind}.cpp").write_text(
        f'#include "xsk/gsc/engine/s4.hpp"\nnamespace xsk::gsc::s4 {{\n'
        f'extern std::array<std::pair<{ty}, char const*>, {kind}_count> const {kind}_list\n{{{{\n{body}\n}}}};\n}}\n')
h = out / "include/xsk/gsc/engine/s4.hpp"
t = h.read_text()
for kind, n in counts.items():
    t = re.sub(rf"{kind}_count = \d+", f"{kind}_count = {n}", t)
h.write_text(t)
PY
engine="iw8 iw8_code iw8_func iw8_meth iw8_token iw9 iw9_code iw9_func iw9_meth iw9_path iw9_hash s4 s4_code"
srcs=("$gsc"/src/gsc/*.cpp "$gsc"/src/gsc/common/*.cpp "$gsc"/src/utils/*.cpp)
for e in $engine; do srcs+=("$gsc/src/gsc/engine/$e.cpp"); done
srcs+=("$out/src/s4_func.cpp" "$out/src/s4_meth.cpp" "$out/src/s4_token.cpp" "$out/src/oracle.cpp")
objs=()
for s in "${srcs[@]}"; do
    o="$out/obj/$(basename "${s%.cpp}").o"
    objs+=("$o")
    [ -f "$o" ] || g++ -std=c++20 -O1 -w -I"$out/include" -c "$s" -o "$o" &
    while [ "$(jobs -r | wc -l)" -ge 3 ]; do wait -n; done
done
wait
g++ -o "$out/oracle" "${objs[@]}" -lz
echo "built $out/oracle"
