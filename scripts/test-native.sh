#!/usr/bin/env bash
# Interoperability fixtures only. The Rust framework has no C++ build step.
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
mkdir -p "$CARGO_TARGET_DIR/native-tests"
CARGO_TARGET_DIR=$(cd "$CARGO_TARGET_DIR" && pwd)
out="$CARGO_TARGET_DIR/native-tests"
case "$(uname -s)" in
  Darwin) shared=-dynamiclib; ext=dylib ;;
  Linux) shared=-shared; ext=so ;;
  *) echo "This test runner supports macOS and Linux." >&2; exit 2 ;;
esac

cargo build --locked -p scraps_ui_ffi
scripts/test-hosts.sh "$CARGO_TARGET_DIR/debug" "$out"

export SCRAPS_UI_TEST_PLUGIN="$out/test_plugin.$ext"
"${CXX:-c++}" -std=c++20 -fPIC "$shared" -Iinclude ffi/tests/native_surface_plugin.cpp -o "$SCRAPS_UI_TEST_PLUGIN"
if [[ "$ext" == dylib ]]; then
    export SCRAPS_UI_IOSURFACE_TEST_PLUGIN="$out/iosurface.dylib"
    "${CC:-cc}" -std=c11 -fPIC "$shared" -Iinclude ffi/tests/iosurface.c \
        -framework CoreFoundation -framework IOSurface -o "$SCRAPS_UI_IOSURFACE_TEST_PLUGIN"
fi
# Hardware-specific DMA-BUF and EGL tests have separate prerequisites.
cargo test --locked -p scraps_ui --test native -- \
    --include-ignored --test-threads=1 --skip vulkan_dma_buf --skip egl_image_and_fence

