#!/usr/bin/env bash
# THROWAWAY debugging-loop artifact (perf bug: stream smoke fps 34~47, target 60).
# Runs the ignored stream smoke test once, prints the full `stream smoke ok:` line
# and exits RED (1) when fps < 58, GREEN (0) when fps >= 58.
# A missing ok-line (test panicked / zero frames, e.g. DPMS off) also exits RED.
set -uo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$repo_root/apps/host-desktop/src-tauri"

export PATH="$HOME/.cargo/bin:$PATH"
export WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-wayland-1}"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
export LEFTCAR_STREAM_SMOKE=1

log="$repo_root/tools/debug/smoke-fps-last.log"

status=0
cargo test stream_smoke -- --ignored --nocapture 2>&1 | tee "$log" || status=$?

line="$(grep 'stream smoke ok:' "$log" | tail -1)"
if [[ -z "$line" ]]; then
    echo "smoke-fps-loop: RED — no 'stream smoke ok:' line (cargo exit=${status}; zero frames or test panic — check DPMS)" >&2
    exit 1
fi

echo "VERDICT: $line"
fps="$(printf '%s\n' "$line" | sed -n 's/.*fps=\([0-9][0-9]*\).*/\1/p' | tail -1)"
if [[ -z "$fps" ]]; then
    echo "smoke-fps-loop: RED — could not parse fps from: $line" >&2
    exit 1
fi
if (( fps < 58 )); then
    echo "smoke-fps-loop: RED  fps=$fps (< 58)"
    exit 1
fi
echo "smoke-fps-loop: GREEN fps=$fps (>= 58)"
exit 0
