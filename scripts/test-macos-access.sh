#!/usr/bin/env bash
# Inspect only the fixture's AppKit views on the UI thread.
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ $(uname -s) != Darwin ]]; then
    echo "The AppKit check needs macOS." >&2
    exit 2
fi
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
cargo build --locked -p scraps_ui --lib
lib="$CARGO_TARGET_DIR/debug"
out="$CARGO_TARGET_DIR/native-tests"
mkdir -p "$out"
"${CC:-clang}" -Wall -Wextra -Werror -fobjc-arc -c scripts/macos/access.m -o "$out/access.o"
"${RUSTC:-rustc}" --edition 2024 -Dwarnings scripts/macos/access.rs \
    --extern scraps_ui="$lib/libscraps_ui.rlib" -L "dependency=$lib/deps" \
    -C "link-arg=$out/access.o" -l framework=AppKit -o "$out/appkit-check"
python3 - "$out/appkit-check" <<'PY'
import subprocess
import sys

subprocess.run([sys.argv[1]], check=True, timeout=60)
PY
