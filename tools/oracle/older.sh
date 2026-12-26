#!/usr/bin/env bash
set -euo pipefail
gsc=$(cd "$1" && pwd)
out=$(mkdir -p "$2" && cd "$2" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$out/src" "$out/obj"
python3 -I - "$gsc/src/gsc/assembler.cpp" "$out/src/assembler.cpp" <<'PY'
import pathlib, re, sys
text = pathlib.Path(sys.argv[1]).read_text()
own = "ctx_->engine() != engine::iw5 && ctx_->engine() != engine::iw8"
was = r"\(std::stoi\((inst\.data\[[^;]*?\])\) & 0xFFFFFF\) \+ 0x800000"
text, count = re.subn(was, rf"((std::stoi(\1) < 0 && {own}) ? std::stoi(\1) : std::stoi(\1) & 0xFFFFFF) + 0x800000", text)
if count != 1:
    sys.exit(f"a negative case: {count} places, not 1")
pathlib.Path(sys.argv[2]).write_text(text)
PY
python3 -I "$here/switch.py" "$gsc/src/gsc/compiler.cpp" "$out/src/compiler.cpp"
engine="iw5_pc iw5_pc_code iw5_pc_func iw5_pc_meth iw5_pc_token
    iw6_pc iw6_pc_code iw6_pc_func iw6_pc_meth iw6_pc_token
    iw7 iw7_code iw7_func iw7_meth iw7_token
    iw8 iw8_code iw8_crypt iw8_func iw8_meth iw8_token
    iw9 iw9_code iw9_func iw9_meth iw9_path iw9_hash
    s1_pc s1_pc_code s1_pc_func s1_pc_meth s1_pc_token
    s2 s2_code s2_func s2_meth s2_token
    s4 s4_code s4_func s4_meth s4_token
    h1 h1_code h1_func h1_meth h1_token
    h2 h2_code h2_func h2_meth h2_token"
srcs=("$out"/src/{assembler,compiler}.cpp "$gsc"/src/gsc/common/*.cpp "$gsc"/src/utils/*.cpp)
for s in "$gsc"/src/gsc/*.cpp; do [ -f "$out/src/${s##*/}" ] || srcs+=("$s"); done
for e in $engine; do srcs+=("$gsc/src/gsc/engine/$e.cpp"); done
srcs+=("$here/older.cpp")
objs=()
for s in "${srcs[@]}"; do
    o="$out/obj/$(basename "${s%.cpp}").o"
    objs+=("$o")
    [ -f "$o" ] || g++ -std=c++20 -O1 -w -I"$gsc/include" -c "$s" -o "$o" &
    while [ "$(jobs -r | wc -l)" -ge "${JOBS:-3}" ]; do wait -n; done
done
wait
g++ -o "$out/older" "${objs[@]}" -lz
echo "built $out/older"
