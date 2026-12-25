#!/usr/bin/env bash
set -euo pipefail
gsc=$(cd "$1" && pwd)
out=$(mkdir -p "$2" && cd "$2" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$out/obj"
engine="iw5_pc iw5_pc_code iw5_pc_func iw5_pc_meth iw5_pc_token
    iw6_pc iw6_pc_code iw6_pc_func iw6_pc_meth iw6_pc_token
    iw7 iw7_code iw7_func iw7_meth iw7_token
    s1_pc s1_pc_code s1_pc_func s1_pc_meth s1_pc_token
    s2 s2_code s2_func s2_meth s2_token
    h1 h1_code h1_func h1_meth h1_token
    h2 h2_code h2_func h2_meth h2_token"
srcs=("$gsc"/src/gsc/*.cpp "$gsc"/src/gsc/common/*.cpp "$gsc"/src/utils/*.cpp)
for e in $engine; do srcs+=("$gsc/src/gsc/engine/$e.cpp"); done
srcs+=("$here/older.cpp")
objs=()
for s in "${srcs[@]}"; do
    o="$out/obj/$(basename "${s%.cpp}").o"
    objs+=("$o")
    [ -f "$o" ] || g++ -std=c++20 -O1 -w -I"$gsc/include" -c "$s" -o "$o" &
    while [ "$(jobs -r | wc -l)" -ge 3 ]; do wait -n; done
done
wait
g++ -o "$out/older" "${objs[@]}" -lz
echo "built $out/older"
