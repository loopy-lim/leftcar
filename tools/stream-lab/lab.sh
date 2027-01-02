#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'EOF'
usage: bash tools/stream-lab/lab.sh <command> [options]

  preflight    check binaries and tools, and that no build is running
  sway-prefix  install sway, wlroots and libliftoff under the lab directory (no root)
  emulator     start only the emulator
  up           start the workspace Host, the test clip and the emulator, then open the stream
  down         stop the emulator, the test clip and the workspace Host
  status       show what is running and the live session
  install-apk  install the Viewer APK on the emulator
  pair         pair the emulator Viewer with the workspace Host by pairing code
  run          collect rounds and summarize: [--rounds N] [--duration S] [--warmup S] [--output DIR] [--teardown]

environment: LEFTCAR_STREAM_LAB_HOME (default ~/.local/share/leftcar-stream-lab),
             LEFTCAR_HOSTD, LEFTCAR_CLI, LEFTCAR_APK, LEFTCAR_LAB_AVD (default leftcar-perf),
             LEFTCAR_LAB_GPU (default swiftshader_indirect), LEFTCAR_LAB_PACKAGE (default leftcar.ll3.kr),
             ANDROID_HOME
EOF
}

here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../.." && pwd)
lab=${LEFTCAR_STREAM_LAB_HOME:-$HOME/.local/share/leftcar-stream-lab}
hostd=${LEFTCAR_HOSTD:-$repo/apps/host-desktop/src-tauri/target/release/leftcar-hostd}
cli=${LEFTCAR_CLI:-${hostd%leftcar-hostd}leftcar-cli}
apk=${LEFTCAR_APK:-$repo/apps/viewer-expo/android/app/build/outputs/apk/release/app-release.apk}
sdk=${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}}
adb=$sdk/platform-tools/adb
emulator=$sdk/emulator/emulator
avd=${LEFTCAR_LAB_AVD:-leftcar-perf}
serial=emulator-5556
package=${LEFTCAR_LAB_PACKAGE:-leftcar.ll3.kr}
endpoint=10.0.2.2:7777
clip=$lab/testclip-1080p60.mp4
clip_seconds=60
phase_seconds=30
workspace_state=$lab/workspace
clip_start=

ui() { ADB="$adb" python3 "$here/ui.py" "$serial" "$@"; }
on_emulator() { "$adb" -s "$serial" shell "$@"; }
pid_owns() { [[ -n $1 && -r /proc/$1/cmdline && $(tr '\0' '\n' < "/proc/$1/cmdline") == *"$2"* ]]; }
mpv_running() { [[ -f $lab/pids/mpv.pid ]] && pid_owns "$(cat "$lab/pids/mpv.pid")" leftcar-testclip; }
stop_logged_process() {
  local pid
  if [[ -f $lab/pids/$1.pid ]]; then
    pid=$(cat "$lab/pids/$1.pid")
    if pid_owns "$pid" "$2"; then kill "$pid" 2>/dev/null || true; fi
    rm -f "$lab/pids/$1.pid"
  fi
}
emulator_running() { "$adb" devices 2>/dev/null | grep -q "^$serial[[:space:]]\+device$"; }
workspace_running() { pgrep -x leftcar-hostd >/dev/null 2>&1 && [[ -n $(workspace_runtime) ]]; }
workspace_runtime() { sed -n 's/^Workspace panel files: \(.*\)\/leftcar$/\1/p' "$lab/logs/workspace.log" 2>/dev/null | tail -1; }

lc() {
  "$cli" --token-file "$(workspace_runtime)/leftcar/panel-token" --port-file "$(workspace_runtime)/leftcar/panel-port" "$@"
}

session_count() {
  local status
  status=$(lc --json status 2>/dev/null) || { echo 0; return 0; }
  python3 -c 'import json, sys; print(len(json.load(sys.stdin)["status"].get("sessions", [])))' <<<"$status"
}

pacing_snapshot() {
  grep '"event":"linux_media_pacing"' "$lab/logs/workspace.log" | tail -1 || true
}

builds_running() {
  ps -eo comm,args | awk '$1 ~ /^(cargo|rustc|cargo-ndk|gradle|buildkitd)$/ || ($1 == "docker" && $2 == "build") || ($1 == "java" && /GradleWrapperMain/)' | grep -q .
}

sway_env() {
  if command -v sway >/dev/null 2>&1; then return 0; fi
  local prefix=$lab/sway-prefix/root
  if [[ ! -x $prefix/usr/bin/sway ]]; then
    echo "sway is missing: install the system package or run 'lab.sh sway-prefix'" >&2
    return 1
  fi
  export PATH="$prefix/usr/bin:$PATH"
  export LD_LIBRARY_PATH="${LD_LIBRARY_PATH:+$LD_LIBRARY_PATH:}$prefix/usr/lib"
  sway --version > /dev/null || { echo "the sway prefix is incomplete: run 'lab.sh sway-prefix' again" >&2; return 1; }
}

package_field() { bsdtar -xOf /var/lib/pacman/sync/extra.db "$1" | awk -v field="$2" '$0 == "%" field "%" { getline; print; exit }'; }
package_depends() { bsdtar -xOf /var/lib/pacman/sync/extra.db "$1" | awk '/^%DEPENDS%$/{ on=1; next } /^%/{ on=0 } on'; }
depends_without_versions() { package_depends "$1" | sed -E 's/\.so=.*//; s/[<>=].*//'; }

fetch_package() {
  local name=$1 mirror=$2 prefix=$3 entry file sha real
  entry=$(bsdtar -tf /var/lib/pacman/sync/extra.db | grep -E "^$name-[0-9][0-9:.a-z-]*/desc$" | head -1)
  [[ -n $entry ]] || { echo "no $name in the pacman sync database; refresh it as root" >&2; return 1; }
  file=$(package_field "$entry" FILENAME)
  sha=$(package_field "$entry" SHA256SUM)
  for real in "$file" "${file//:/}"; do
    if [[ ! -f $prefix/pkg/$real ]]; then
      curl -fsSL --retry 2 -o "$prefix/pkg/$real" "$mirror/$real" || { rm -f "$prefix/pkg/$real"; continue; }
    fi
    if [[ $(sha256sum "$prefix/pkg/$real" | cut -d' ' -f1) == "$sha" ]]; then
      bsdtar -xf "$prefix/pkg/$real" -C "$prefix/root"
      echo "installed $real"
      return 0
    fi
    rm -f "$prefix/pkg/$real"
  done
  echo "download or checksum failed: $file" >&2
  return 1
}

sway_prefix() {
  local prefix=$lab/sway-prefix mirror=${LEFTCAR_SWAY_MIRROR:-}
  if [[ -z $mirror ]]; then
    mirror=$(sed -n 's|^Server = \(.*\)/\$repo/os/\$arch$|\1|p' /etc/pacman.d/mirrorlist | head -1)
  fi
  [[ -n $mirror ]] || { echo "no pacman mirror found; set LEFTCAR_SWAY_MIRROR" >&2; return 1; }
  mkdir -p "$prefix/pkg" "$prefix/root"
  local wlroots liftoff
  fetch_package sway "$mirror/extra/os/x86_64" "$prefix"
  for wlroots in $(depends_without_versions "$(bsdtar -tf /var/lib/pacman/sync/extra.db | grep -E '^sway-[0-9][0-9:.a-z-]*/desc$' | head -1)" | grep -oE '^wlroots[0-9.]*'); do
    fetch_package "$wlroots" "$mirror/extra/os/x86_64" "$prefix"
    for liftoff in $(depends_without_versions "$(bsdtar -tf /var/lib/pacman/sync/extra.db | grep -E "^$wlroots-[0-9][0-9:.a-z-]*/desc$" | head -1)" | grep -oE '^libliftoff[0-9.]*'); do
      fetch_package "$liftoff" "$mirror/extra/os/x86_64" "$prefix"
    done
  done
  if LD_LIBRARY_PATH="$prefix/root/usr/lib" ldd "$prefix/root/usr/bin/sway" | grep -q 'not found'; then return 1; fi
  LD_LIBRARY_PATH="$prefix/root/usr/lib" "$prefix/root/usr/bin/sway" --version
}

preflight() {
  local program missing=()
  for program in curl ffmpeg mpv foot flock setsid dbus-run-session python3; do
    command -v "$program" >/dev/null 2>&1 || missing+=("$program")
  done
  [[ -x $adb ]] || missing+=("adb at $adb")
  [[ -x $emulator ]] || missing+=("emulator at $emulator")
  [[ -x $hostd ]] || missing+=("leftcar-hostd at $hostd (cargo build --release --locked --manifest-path apps/host-desktop/src-tauri/Cargo.toml --bin leftcar-hostd --bin leftcar-cli)")
  [[ -x $cli ]] || missing+=("leftcar-cli at $cli")
  sway_env || missing+=("sway")
  if builds_running; then
    echo "a build is running; the GPU must not be shared with builds" >&2
    missing+=("idle build")
  fi
  if (( ${#missing[@]} )); then printf 'missing: %s\n' "${missing[*]}" >&2; return 1; fi
  echo "preflight ok"
}

ensure_clip() {
  [[ -s $clip ]] && return 0
  mkdir -p "$lab"
  ffmpeg -hide_banner -loglevel error -y \
    -f lavfi -t "$phase_seconds" -i "testsrc2=size=1920x1080:rate=60" \
    -f lavfi -t "$phase_seconds" -i "mandelbrot=size=1920x1080:rate=60" \
    -filter_complex "[0:v][1:v]concat=n=2:v=1:a=0,format=yuv420p[v]" -map "[v]" \
    -c:v libx264 -preset veryfast -crf 16 -profile:v high -g 120 -movflags +faststart "$clip"
  echo "generated $clip"
}

clip_up() {
  ensure_clip
  if mpv_running; then return 0; fi
  local runtime socket
  runtime=$(workspace_runtime)
  socket=$(ls "$runtime"/wayland-* | grep -v '\.lock$' | head -1)
  (WAYLAND_DISPLAY="$socket" XDG_RUNTIME_DIR="$runtime" setsid nohup mpv --vo=wlshm --fullscreen --loop-file=inf \
    --no-audio --no-osc --msg-level=all=warn --title=leftcar-testclip "$clip" > "$lab/logs/mpv.log" 2>&1 < /dev/null & echo $! > "$lab/pids/mpv.pid")
  clip_start=$(date +%s.%N)
  sleep 2
  mpv_running || { echo "mpv failed on the workspace output" >&2; tail -5 "$lab/logs/mpv.log" >&2; return 1; }
}

clip_restart() {
  local pid attempt
  if mpv_running; then
    pid=$(cat "$lab/pids/mpv.pid")
    kill "$pid" 2>/dev/null || true
    for attempt in $(seq 1 20); do kill -0 "$pid" 2>/dev/null || break; sleep 0.25; done
    if kill -0 "$pid" 2>/dev/null; then kill -KILL "$pid" 2>/dev/null || true; fi
    rm -f "$lab/pids/mpv.pid"
  fi
  clip_up
}

workspace_up() {
  sway_env
  if workspace_running; then echo "workspace Host already running"; clip_up; return 0; fi
  mkdir -p "$lab/logs" "$lab/pids"
  mkdir -p "$workspace_state" && chmod 700 "$workspace_state"
  : > "$lab/logs/workspace.log"
  (setsid nohup bash "$repo/tools/linux-workspace.sh" "$workspace_state" "$hostd" > "$lab/logs/workspace.log" 2>&1 < /dev/null & echo $! > "$lab/pids/workspace.pid")
  local attempt
  for attempt in $(seq 1 60); do
    grep -q '^Workspace panel files: ' "$lab/logs/workspace.log" 2>/dev/null && break
    sleep 0.5
  done
  workspace_running || { echo "the workspace did not start" >&2; tail -8 "$lab/logs/workspace.log" >&2; return 1; }
  echo "workspace Host running"
  clip_up
}

emu_console() {
  python3 - "$@" <<'EOF'
import pathlib, socket, sys, time

port = 5556
token = (pathlib.Path.home() / ".emulator_console_auth_token").read_text().strip()


def read_until_quiet(connection):
    chunks = []
    connection.settimeout(1.5)
    while True:
        try:
            data = connection.recv(65536)
        except socket.timeout:
            break
        if not data:
            break
        chunks.append(data)
        if not data.endswith(b"\n"):
            time.sleep(0.2)
    return b"".join(chunks).decode(errors="replace")


with socket.create_connection(("127.0.0.1", port), timeout=10) as connection:
    read_until_quiet(connection)
    connection.sendall(f"auth {token}\n".encode())
    read_until_quiet(connection)
    for command in sys.argv[1:]:
        connection.sendall((command + "\n").encode())
        print(read_until_quiet(connection).strip())
EOF
}

emulator_up() {
  if emulator_running; then emu_console "redir add udp:5001:5001" > /dev/null; return 0; fi
  if ss -ltn 2>/dev/null | grep -q ':5556 '; then echo "console port 5556 is busy" >&2; return 1; fi
  mkdir -p "$lab/logs" "$lab/pids"
  "$adb" start-server > /dev/null 2>&1
  (setsid nohup "$emulator" -avd "$avd" -port 5556 -no-window -no-audio -no-boot-anim \
    -gpu "${LEFTCAR_LAB_GPU:-swiftshader_indirect}" -no-snapshot -netdelay none -netspeed full \
    > "$lab/logs/emulator.log" 2>&1 < /dev/null & echo $! > "$lab/pids/emulator.pid")
  local attempt booted=
  for attempt in $(seq 1 60); do
    booted=$("$adb" -s "$serial" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r' || true)
    [[ $booted == 1 ]] && break
    sleep 2
  done
  if [[ $booted != 1 ]]; then
    echo "the emulator did not boot" >&2
    tail -8 "$lab/logs/emulator.log" >&2
    stop_emulator
    return 1
  fi
  emu_console "redir add udp:5001:5001" > /dev/null
  on_emulator settings put system screen_off_timeout 2147483647
  echo "emulator running"
}

stop_emulator() {
  local pid attempt
  pid=
  [[ ! -f $lab/pids/emulator.pid ]] || pid=$(cat "$lab/pids/emulator.pid")
  if emulator_running; then "$adb" -s "$serial" emu kill > /dev/null 2>&1 || true; fi
  if [[ -n $pid ]] && pid_owns "$pid" Android/Sdk/emulator; then
    for attempt in $(seq 1 20); do kill -0 "$pid" 2>/dev/null || break; sleep 0.5; done
    if kill -0 "$pid" 2>/dev/null; then
      kill -TERM -- "-$pid" 2>/dev/null || kill -TERM "$pid" 2>/dev/null || true
      for attempt in $(seq 1 10); do kill -0 "$pid" 2>/dev/null || break; sleep 0.5; done
      if kill -0 "$pid" 2>/dev/null; then kill -KILL -- "-$pid" 2>/dev/null || kill -KILL "$pid" 2>/dev/null || true; fi
    fi
  fi
  rm -f "$lab/pids/emulator.pid"
}

open_stream() {
  if (( $(session_count) >= 1 )); then echo "stream already open"; return 0; fi
  emulator_running || { echo "the emulator is not running" >&2; return 1; }
  on_emulator am start -n "$package/dev.leftcar.viewer.MainActivity" > /dev/null 2>&1 || true
  if ui wait "desc='View Displays'" --timeout 5 > /dev/null 2>&1; then ui tap "desc='View Displays'"; fi
  ui wait "desc='Open: HEADLESS-1'" --timeout 15 || { ui dump | head -12 >&2; echo "the Viewer cannot list HEADLESS-1: run 'lab.sh pair'" >&2; return 1; }
  ui tap "desc='Open: HEADLESS-1'"
  local attempt
  for attempt in $(seq 1 40); do
    (( $(session_count) >= 1 )) && break
    sleep 0.5
  done
  (( $(session_count) >= 1 )) || { ui dump | head -12 >&2; echo "the stream did not start" >&2; return 1; }
  dismiss_fullscreen_hint
  echo "stream open"
}

pair() {
  workspace_running || { echo "start the workspace first: lab.sh up" >&2; return 1; }
  emulator_running || { echo "start the emulator first: lab.sh up" >&2; return 1; }
  shell_restart_viewer
  if ui wait "desc='View Displays'|desc='Open: " --timeout 5; then echo "already paired"; return 0; fi
  ui tap "^Button +text='' desc='Add computer'"
  sleep 1
  ui tap "desc='Enter code' click=true"
  sleep 1
  ui tap "Button.*desc='Connect a Computer"
  ui wait "Button.*desc='QR Code'" --timeout 20
  ui tap "Button.*desc='Delete: $endpoint'" > /dev/null 2>&1 || true
  if ! ui wait "^EditText +.*desc='Direct Address Entry'" --timeout 2 > /dev/null 2>&1; then
    ui tap "^Button +text='' desc='Direct Address Entry'"
    ui wait "^EditText +.*desc='Direct Address Entry'" --timeout 10
  fi
  ui tap "^Button +text='' desc='Cancel'" > /dev/null 2>&1 || true
  ui tap "^EditText +.*desc='Direct Address Entry'"
  sleep 1
  ui text "$endpoint"
  sleep 1
  ui tap "^Button +text='' desc='Connect' click=true"
  ui wait "text='OK'|Computer to connect: |desc='Open: |text='Select Display'" --timeout 30
  if ui wait "desc='Open: |text='Select Display'" --timeout 2 > /dev/null 2>&1; then echo "already authorized"; return 0; fi
  ui tap "^Button +text='OK'" > /dev/null 2>&1 || true
  ui wait "Computer to connect: $endpoint" --timeout 20
  local offer code
  offer=$(lc --json pair begin)
  code=$(python3 -c 'import json, sys; print(json.load(sys.stdin)["code"])' <<<"$offer")
  ui tap "EditText.*Enter 6-Digit Pairing Code" > /dev/null 2>&1 || ui tap "text='·'"
  sleep 1
  ui text "$code"
  ui wait "text='Select Display'|desc='Open: " --timeout 30
  lc devices grant || true
  ui tap "^Button +text='' desc='Retry'" > /dev/null 2>&1 || true
  ui wait "desc='Open: HEADLESS-1'" --timeout 20
  echo "paired"
}

shell_restart_viewer() {
  on_emulator am force-stop "$package"
  sleep 1
  on_emulator am start -n "$package/dev.leftcar.viewer.MainActivity" > /dev/null 2>&1
  sleep 5
}

dismiss_fullscreen_hint() {
  ui tap "text='Got it'" > /dev/null 2>&1 || true
}

ensure_paired() {
  local locale
  locale=$(on_emulator getprop persist.sys.locale | tr -d '\r')
  [[ -n $locale ]] || locale=$(on_emulator getprop ro.product.locale | tr -d '\r')
  [[ $locale == en* ]] || { echo "the Viewer selectors expect an English AVD locale, not '$locale'" >&2; return 1; }
  on_emulator am start -n "$package/dev.leftcar.viewer.MainActivity" > /dev/null 2>&1 || true
  sleep 4
  if ui wait "desc='View Displays'|desc='Open: " --timeout 4; then return 0; fi
  pair
}

down() {
  local pid attempt
  stop_logged_process logcat logcat
  stop_logged_process mpv leftcar-testclip
  if [[ -f $lab/pids/workspace.pid ]]; then
    pid=$(cat "$lab/pids/workspace.pid")
    if pid_owns "$pid" linux-workspace.sh; then
      kill -TERM "$pid" 2>/dev/null || true
      for attempt in $(seq 1 30); do pgrep -x leftcar-hostd > /dev/null 2>&1 || break; sleep 0.5; done
    fi
    rm -f "$lab/pids/workspace.pid"
  fi
  stop_emulator
  echo "stopped"
}

status() {
  echo "workspace Host: $(workspace_running && echo running || echo stopped)"
  echo "test clip: $(mpv_running && echo playing || echo stopped)"
  echo "emulator: $("$adb" devices 2>/dev/null | grep -q "^$serial[[:space:]]\+device$" && echo running || echo stopped)"
  if workspace_running; then lc status; fi
}

run() {
  local rounds=5 duration=180 warmup=30 output= teardown=0 round out
  while (( $# )); do
    case $1 in
      --rounds) rounds=$2; shift 2 ;;
      --duration) duration=$2; shift 2 ;;
      --warmup) warmup=$2; shift 2 ;;
      --output) output=$2; shift 2 ;;
      --teardown) teardown=1; shift ;;
      *) usage; return 2 ;;
    esac
  done
  out=${output:-$lab/runs/$(date +%Y%m%d-%H%M%S)}
  if [[ -e $out/round-1.status.jsonl ]]; then echo "$out already holds a run; choose another --output" >&2; return 1; fi
  preflight
  workspace_up
  emulator_up
  open_stream
  mkdir -p "$out"
  echo "warm-up ${warmup}s"
  sleep "$warmup"
  (setsid nohup "$adb" -s "$serial" logcat -v threadtime -T 1 > "$out/logcat.txt" 2>&1 < /dev/null & echo $! > "$lab/pids/logcat.pid")
  trap 'stop_logged_process collector collect-status; stop_logged_process logcat logcat' EXIT
  trap 'exit 130' INT
  trap 'exit 143' TERM
  for round in $(seq 1 "$rounds"); do
    echo "round $round/$rounds: ${duration}s from $(date +%H:%M:%S)"
    clip_restart
    [[ -n $clip_start ]] || { echo "the test clip did not restart" >&2; return 1; }
    pacing_snapshot > "$out/round-$round.pacing.start.json"
    python3 "$here/collect-status.py" --cli "$cli" --token-file "$(workspace_runtime)/leftcar/panel-token" \
      --port-file "$(workspace_runtime)/leftcar/panel-port" --duration "$duration" --log "$out/round-$round.status.jsonl" &
    echo $! > "$lab/pids/collector.pid"
    wait "$!"
    rm -f "$lab/pids/collector.pid"
    pacing_snapshot > "$out/round-$round.pacing.end.json"
    python3 -c 'import json, sys; json.dump({"round": int(sys.argv[2]), "mpvStart": float(sys.argv[3]), "clipSeconds": int(sys.argv[4]), "phaseSeconds": int(sys.argv[5])}, open(sys.argv[1], "w"))' \
      "$out/round-$round.meta.json" "$round" "$clip_start" "$clip_seconds" "$phase_seconds"
    python3 "$repo/tools/stream-gate.py" --log "$out/round-$round.status.jsonl" --min-short-side 1080 --fps-target 60 \
      --min-duration $((duration - 10)) --report "$out/round-$round.gate.json" > "$out/round-$round.gate.txt" || true
    (( $(session_count) >= 1 )) || open_stream
  done
  stop_logged_process logcat logcat
  python3 "$here/summarize.py" "$out" | tee "$out/summary.txt"
  echo "results in $out"
  if (( teardown )); then down; fi
}

command=${1:-}
[[ -n $command ]] || { usage; exit 2; }
shift
case $command in
  preflight) preflight ;;
  sway-prefix) sway_prefix ;;
  emulator) emulator_up ;;
  up) preflight; workspace_up; emulator_up; ensure_paired; open_stream ;;
  down) down ;;
  status) status ;;
  install-apk)
    emulator_running || { echo "the emulator is not running" >&2; exit 1; }
    "$adb" -s "$serial" install -r "$apk"
    ;;
  pair) pair ;;
  run) run "$@" ;;
  *) usage; exit 2 ;;
esac
