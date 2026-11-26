#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

app=apps/viewer-nsh
abi="${ABI:-arm64-v8a}"
keystore="${KEYSTORE:-}"
key_alias="${KEY_ALIAS:-nsh}"
stage="$(mktemp -d "${TMPDIR:-/tmp}/leftcar-viewer-nsh.XXXXXX")"
trap 'rm -rf "$stage"' EXIT

tar -C "$app" -cf - --exclude=.nsh --exclude=target --exclude=screens . | tar -C "$stage" -xf -

if [ -n "${SOCKET_HOSTS:-}" ]; then
  guest_host="${GUEST_HOST:-${SOCKET_HOSTS%%,*}}"
  python3 - "$stage" "$SOCKET_HOSTS" "$guest_host" <<'PY'
import json, sys
from urllib.parse import urlparse

stage, entries, guest_host = sys.argv[1:]
with open(f"{stage}/nsh.json") as handle:
    manifest = json.load(handle)
network = manifest.setdefault("capabilities", {}).setdefault("network", {})
for entry in (item.strip() for item in entries.split(",") if item.strip()):
    # ws(s):// 주소는 WebSocket 권한(network.http)으로, 그 외는 TCP 소켓으로 내려간다.
    if entry.startswith(("ws://", "wss://")):
        grants = network.setdefault("http", [])
        host = urlparse(entry).hostname
        if {"host": host} not in grants:
            grants.append({"host": host})
    else:
        sockets = network.setdefault("sockets", [])
        if entry not in sockets:
            sockets.append(entry)
with open(f"{stage}/nsh.json", "w") as handle:
    json.dump(manifest, handle, indent=2)
    handle.write("\n")
with open(f"{stage}/catalog/guest-config.ts", "w") as handle:
    handle.write(f'export const guestHost: string | null = "{guest_host}";\n')
PY
  echo "guest host: $guest_host (targets: $SOCKET_HOSTS)"
fi

package=(package --target android . --abi "$abi")
if [ -n "$keystore" ]; then
  cp "$keystore" "$stage/release.jks"
  package+=(--keystore release.jks --key-alias "$key_alias")
fi
(cd "$stage" && nsh "${package[@]}")

mkdir -p "$app/.nsh/out"
name="$(basename "$stage"/.nsh/out/*.apk)"
cp "$stage/.nsh/out/$name" "$app/.nsh/out/$name"
echo "APK: $app/.nsh/out/$name ($abi)"
sha256sum "$app/.nsh/out/$name"
echo "Install: adb install \"$app/.nsh/out/$name\""
