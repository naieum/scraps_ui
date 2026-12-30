#!/usr/bin/env bash
# Run inside the session to check the window system, renderer, and PNG readback.
set -euo pipefail

if [[ $# -gt 2 || ${1:-} == --help ]]; then
    echo "Usage: $0 [path-to-gallery] [wayland|x11]"
    exit 0
fi
gallery=${1:-target/release/examples/gallery}
backend=${2:-wayland}
case "$backend" in
    wayland) : "${WAYLAND_DISPLAY:?Run inside a Wayland session}"; unset DISPLAY ;;
    x11) : "${DISPLAY:?Run inside an X11 or XWayland session}"; unset WAYLAND_DISPLAY ;;
    *) echo "Expected wayland or x11" >&2; exit 2 ;;
esac

export SCRAPS_UI_BENCH=1 SCRAPS_UI_WINDOW_BACKEND="$backend"
export WGPU_BACKEND="${WGPU_BACKEND:-vulkan}"
output=$(mktemp -d "${TMPDIR:-/tmp}/scraps_ui-smoke.XXXXXXXX")
echo "Saving results under $output"
timeout "${SCRAPS_UI_SMOKE_TIMEOUT:-90}" "$gallery" --page studio --screenshot "$output/studio.png" 2>&1 | tee "$output/window.log"
grep -Fq "[scraps_ui] display=$backend" "$output/window.log"
grep -Fq "[scraps_ui] first_present_ms=" "$output/window.log"
if [[ $WGPU_BACKEND == vulkan ]]; then
    grep -Fq "gpu=Vulkan" "$output/window.log"
fi
[[ $(od -An -N8 -tx1 "$output/studio.png" | tr -d '[:space:]') == 89504e470d0a1a0a ]]
echo "Window presentation and GPU readback passed on $backend."
