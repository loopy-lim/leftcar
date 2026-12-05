#!/bin/zsh

# Notarizes a distribution-signed Host bundle, staples the ticket and re-zips it.
# CI and a local rehearsal share this one path. The bundle must already pass
# release-signing.mjs verify; this script never signs or builds.
#
# usage: release-macos-notarize.zsh <signed.app> <output.zip>
# credentials, exactly one set:
#   APPLE_KEYCHAIN_PROFILE                     profile stored by notarytool store-credentials
#   APPLE_API_KEY APPLE_API_KEY_ID APPLE_API_ISSUER
#   APPLE_ID APPLE_PASSWORD APPLE_TEAM_ID      app-specific password
# APPLE_SIGNING_IDENTITY (full name) additionally pins the expected sealing authority.

set -euo pipefail

app=${1:?"usage: release-macos-notarize.zsh <signed.app> <output.zip>"}
zip=${2:?"missing output zip path"}
tool_dir=${0:A:h}
repo_root=${tool_dir:h}
identity=${APPLE_SIGNING_IDENTITY:-}

typeset -a verify_args auth
if [[ -n "$identity" ]]; then
  verify_args=(--identity "$identity")
fi
bun "$repo_root/tools/release-signing.mjs" verify "$app" "${verify_args[@]}"

if [[ -n ${APPLE_KEYCHAIN_PROFILE:-} ]]; then
  auth=(--keychain-profile "$APPLE_KEYCHAIN_PROFILE")
elif [[ -n ${APPLE_API_KEY:-} && -n ${APPLE_API_KEY_ID:-} && -n ${APPLE_API_ISSUER:-} ]]; then
  auth=(--key "$APPLE_API_KEY" --key-id "$APPLE_API_KEY_ID" --issuer "$APPLE_API_ISSUER")
elif [[ -n ${APPLE_ID:-} && -n ${APPLE_PASSWORD:-} && -n ${APPLE_TEAM_ID:-} ]]; then
  auth=(--apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" --team-id "$APPLE_TEAM_ID")
else
  print -u2 "Notarization credentials missing. Set APPLE_KEYCHAIN_PROFILE, APPLE_API_KEY+_KEY_ID+_ISSUER, or APPLE_ID+APPLE_PASSWORD+APPLE_TEAM_ID."
  exit 2
fi

json_field() {
  print -r -- "$1" | bun -e "console.log(String(JSON.parse(await Bun.stdin.text())['$2'] ?? ''))"
}

ditto -c -k --sequesterRsrc --keepParent "$app" "$zip"
submission=$(xcrun notarytool submit "$zip" "${auth[@]}" --wait --output-format json)
print -r -- "$submission"
# "status" is a read-only zsh special, so the outcome uses its own name.
notary_status=$(json_field "$submission" status)
if [[ "$notary_status" != Accepted ]]; then
  notary_id=$(json_field "$submission" id)
  if [[ -n "$notary_id" ]]; then
    xcrun notarytool log "$notary_id" "${auth[@]}" > "${zip}.notarization-log.json"
    print -u2 "Notary log: ${zip}.notarization-log.json"
  fi
  print -u2 "Notarization ended with status: ${notary_status:-unknown}"
  exit 1
fi

xcrun stapler staple "$app"
xcrun stapler validate "$app"
rm -f "$zip"
ditto -c -k --sequesterRsrc --keepParent "$app" "$zip"

# The claim outsiders rely on: a fresh extraction that carries the download
# quarantine attribute must be accepted as Notarized Developer ID on first launch.
recipient=$(mktemp -d "${TMPDIR:-/tmp}/leftcar-recipient.XXXXXX")
trap 'rm -rf "$recipient"' EXIT
ditto -x -k "$zip" "$recipient"
extracted=$(find "$recipient" -maxdepth 1 -name '*.app' -type d | head -1)
if [[ -z "$extracted" ]]; then
  print -u2 "The zip does not contain an app bundle at its top level."
  exit 1
fi
xattr -r -w com.apple.quarantine "0083;$(date +%s);Safari;" "$extracted"
xcrun stapler validate "$extracted"
assessment=$(/usr/sbin/spctl --assess --type execute --verbose=2 "$extracted" 2>&1) || {
  print -u2 -r -- "$assessment"
  exit 1
}
print -r -- "$assessment"
if [[ "$assessment" != *"source=Notarized Developer ID"* ]]; then
  print -u2 "Gatekeeper does not accept the extracted app as Notarized Developer ID."
  exit 1
fi
print "Notarized, stapled and accepted by Gatekeeper after a quarantined extraction: $zip"
