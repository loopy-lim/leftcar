#!/usr/bin/env bash
set -euo pipefail

engine=sway
if [[ ${1:-} == --hyprland ]]; then
    engine=hyprland
    shift
fi
if (( $# < 1 || $# > 2 )); then
    printf 'Usage: bash tools/linux-workspace.sh [--hyprland] STATE_DIRECTORY [LEFTCAR_HOSTD]\n' >&2
    exit 2
fi
programs=(foot flock setsid dbus-run-session)
if [[ $engine == hyprland ]]; then
    programs+=(Hyprland hyprctl weston bwrap jq)
else
    programs+=(sway)
fi
for program in "${programs[@]}"; do
    command -v "$program" >/dev/null || { printf '%s is required\n' "$program" >&2; exit 1; }
done
hostd=$(command -v "${2:-leftcar-hostd}") || { printf 'leftcar-hostd was not found\n' >&2; exit 1; }
hostd=$(realpath -- "$hostd")

umask 077
mkdir -p -- "$1"
state=$(realpath -- "$1")
if [[ ! -O $state || $(stat -c '%a' -- "$state") != 700 ]]; then
    printf 'Use a private workspace directory (owned by you, mode 0700)\n' >&2
    exit 1
fi
exec {lock}>"$state/workspace.lock"
flock -n "$lock" || { printf 'Workspace is already running\n' >&2; exit 1; }
exec {global_lock}>"${XDG_RUNTIME_DIR:-/tmp}/leftcar-workspace-$UID.lock"
if ! flock -w "${LEFTCAR_WORKSPACE_LOCK_WAIT:-600}" "$global_lock"; then
    printf 'Another leftcar workspace holds %s; set LEFTCAR_WORKSPACE_LOCK_WAIT to wait longer\n' \
        "/proc/self/fd/${global_lock}" >&2
    exit 1
fi

runtime=$(mktemp -d /tmp/leftcar-ws.XXXXXX)
carrier= compositor= host=
stop_group() {
    local pid=$1
    if [[ -n $pid ]]; then
        kill -TERM -- "-$pid" 2>/dev/null || kill -TERM "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
    fi
}
cleanup() {
    if [[ -n $host ]]; then
        kill -TERM "$host" 2>/dev/null || true
        wait "$host" 2>/dev/null || true
    fi
    stop_group "$compositor"
    stop_group "$carrier"
    rm -rf -- "$runtime"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
unset DISPLAY WAYLAND_DISPLAY WAYLAND_SOCKET SWAYSOCK HYPRLAND_INSTANCE_SIGNATURE DBUS_SESSION_BUS_ADDRESS
unset LEFTCAR_RELAY_URL LEFTCAR_BENCHMARK_PROFILE LEFTCAR_BENCHMARK_ROOT LEFTCAR_BENCHMARK_SYSTEM_AUDIO LEFTCAR_BENCHMARK_SOURCE_ID
export XDG_RUNTIME_DIR="$runtime" XDG_DATA_HOME="$state/data" XDG_CONFIG_HOME="$state/config" XDG_CACHE_HOME="$state/cache"
export LEFTCAR_LINUX_CODEC="${LEFTCAR_LINUX_CODEC:-h264}"
cd "$state"

wait_socket() {
    local pid=$1 path=$2 candidate attempt
    for (( attempt=0; attempt<100; attempt++ )); do
        for candidate in "$path"*; do
            if [[ -S $candidate ]]; then printf '%s\n' "$candidate"; return; fi
        done
        kill -0 "$pid" 2>/dev/null || break
        sleep .1
    done
    printf 'Workspace compositor did not open socket: %s\n' "$path" >&2
    return 1
}

start_sway() {
    printf '%s\n' 'xwayland disable' 'output HEADLESS-1 mode 1920x1080@60Hz' 'exec foot' > "$runtime/sway.conf"
    setsid env WLR_BACKENDS=headless WLR_HEADLESS_OUTPUTS=1 WLR_RENDERER=pixman \
        dbus-run-session -- sway -c "$runtime/sway.conf" {lock}>&- &
    compositor=$!
    WAYLAND_DISPLAY=$(wait_socket "$compositor" "$runtime/wayland-")
}

start_hyprland() {
    local nodes=(/dev/dri/renderD*)
    local render_node=${LEFTCAR_WORKSPACE_RENDER_NODE:-}
    if [[ -z $render_node && ${#nodes[@]} == 1 && -c ${nodes[0]} ]]; then render_node=${nodes[0]}; fi
    if [[ ! $render_node =~ ^/dev/dri/renderD[0-9]+$ || ! -c $render_node || -L $render_node ]]; then
        printf 'Set LEFTCAR_WORKSPACE_RENDER_NODE to a /dev/dri/renderD… device\n' >&2
        return 1
    fi
    local sandbox=(bwrap --bind / / --dev /dev --dir /dev/dri --dev-bind "$render_node" "$render_node" --proc /proc)
    if [[ -d /run/user/$UID ]]; then sandbox+=(--tmpfs "/run/user/$UID"); fi
    local weston_runtime="$runtime/w"
    mkdir -m 700 -- "$weston_runtime"
    setsid "${sandbox[@]}" -- env XDG_RUNTIME_DIR="$weston_runtime" weston --backend=headless \
        --renderer=gl --shell=kiosk --no-config --idle-time=0 --socket=carrier \
        --width=1920 --height=1080 --fake-seat {lock}>&- &
    carrier=$!
    local carrier_socket
    carrier_socket=$(wait_socket "$carrier" "$weston_runtime/carrier")
    printf '%s\n' \
        'hl.config({xwayland={enabled=false}, misc={disable_hyprland_logo=true,disable_splash_rendering=true}})' \
        'hl.monitor({output="",mode="1920x1080@60",position="0x0",scale=1})' > "$runtime/hyprland.lua"
    setsid "${sandbox[@]}" -- env WAYLAND_DISPLAY="$carrier_socket" dbus-run-session -- \
        Hyprland -c "$runtime/hyprland.lua" {lock}>&- &
    compositor=$!
    WAYLAND_DISPLAY=$(wait_socket "$compositor" "$runtime/wayland-")
    local instance= socket candidate attempt
    for (( attempt=0; attempt<100; attempt++ )); do
        for socket in "$runtime"/hypr/*/.socket.sock; do
            [[ -S $socket ]] || continue
            candidate=${socket%/.socket.sock}
            candidate=${candidate##*/}
            if hyprctl -i "$candidate" monitors -j 2>/dev/null |
                jq -e 'map(.name) == ["WAYLAND-1"]' >/dev/null 2>&1; then
                instance=$candidate
                break 2
            fi
        done
        kill -0 "$compositor" 2>/dev/null || break
        sleep .1
    done
    if [[ -z $instance ]]; then
        printf 'The independent Hyprland session did not expose its carrier output\n' >&2
        return 1
    fi
    hyprctl -i "$instance" output create headless LEFTCAR-1
    hyprctl -i "$instance" eval 'hl.monitor({output="WAYLAND-1",disabled=true})'
    for (( attempt=0; attempt<50; attempt++ )); do
        if hyprctl -i "$instance" monitors -j | jq -e 'map(.name) == ["LEFTCAR-1"]' >/dev/null; then
            hyprctl -i "$instance" eval 'hl.exec_cmd("foot")'
            return
        fi
        kill -0 "$compositor" 2>/dev/null || break
        sleep .1
    done
    printf 'Hyprland did not settle on LEFTCAR-1 alone; refusing to start the Host\n' >&2
    return 1
}

if [[ $engine == hyprland ]]; then start_hyprland; else start_sway; fi
export WAYLAND_DISPLAY
printf 'Workspace panel files: %s/leftcar\n' "$runtime"
"$hostd" {lock}>&- &
host=$!
processes=("$compositor" "$host")
if [[ -n $carrier ]]; then processes+=("$carrier"); fi
wait -n "${processes[@]}"
