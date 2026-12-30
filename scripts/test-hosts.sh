#!/usr/bin/env bash
# Build standalone consumers against an already built libscraps_ui_ffi.
set -euo pipefail
if [[ $# -ne 2 ]]; then
    echo "Usage: $0 path/to/library-directory path/to/output-directory" >&2
    exit 2
fi
lib=$(cd "$1" && pwd)
mkdir -p "$2"
out=$(cd "$2" && pwd)
cd "$(dirname "$0")/.."
flags=(-Wall -Wextra -Werror -Iinclude)
links=(-L"$lib" -lscraps_ui_ffi "-Wl,-rpath,$lib")
for demo in embedded document; do
    "${CC:-cc}" -std=c11 "${flags[@]}" "ffi/tests/$demo.c" "${links[@]}" -o "$out/$demo"
    "$out/$demo"
done
"${CXX:-c++}" -std=c++17 "${flags[@]}" ffi/examples/counter.cpp "${links[@]}" -o "$out/counter"
"$out/counter" "$out/count.ppm"

