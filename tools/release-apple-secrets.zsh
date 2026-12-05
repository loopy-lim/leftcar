#!/bin/zsh

# Registers the Apple distribution secrets that release.yml's build-macos job
# reads: a Developer ID Application .p12 built from local key/certificate files,
# plus the App Store Connect API key used for notarization.
#
# This moves a private signing key into GitHub, so the account owner runs it
# themselves. Secret values never appear in the output; --dry-run exercises the
# whole recipe, including a non-interactive signature with the imported
# identity, and stops before the first `gh secret set`.
#
# usage: release-apple-secrets.zsh --repo <owner/name> \
#          --identity "<Developer ID Application: Name (TEAMID)>" \
#          --key <private-key.pem> --cert <certificate.pem> --ca <developer-id-ca.pem> \
#          --api-key <AuthKey_KEYID.p8> --issuer <issuer-uuid> [--dry-run]

set -euo pipefail

repo="" identity="" key="" cert="" ca="" api_key="" issuer="" dry=""

while (( $# )); do
  case "$1" in
    --repo) repo="$2"; shift 2 ;;
    --identity) identity="$2"; shift 2 ;;
    --key) key="$2"; shift 2 ;;
    --cert) cert="$2"; shift 2 ;;
    --ca) ca="$2"; shift 2 ;;
    --api-key) api_key="$2"; shift 2 ;;
    --issuer) issuer="$2"; shift 2 ;;
    --dry-run) dry=1; shift ;;
    *) print -u2 "unknown argument: $1"; exit 2 ;;
  esac
done

for required in repo identity key cert ca api_key issuer; do
  if [[ -z "${(P)required}" ]]; then print -u2 "missing --${required//_/-}"; exit 2; fi
done
for file in key cert ca api_key; do
  if [[ ! -f "${(P)file}" ]]; then print -u2 "not a file: ${(P)file}"; exit 2; fi
done
if [[ "${api_key:t}" != AuthKey_*.p8 ]]; then print -u2 "--api-key must be the AuthKey_<KEYID>.p8 file"; exit 2; fi
key_id="${${api_key:t}#AuthKey_}"; key_id="${key_id%.p8}"
if [[ ! "$issuer" =~ ^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$ ]]; then
  print -u2 -- "--issuer must be the App Store Connect API issuer UUID"; exit 2
fi
if [[ -z "$dry" ]] && ! command -v gh >/dev/null; then print -u2 "gh is required"; exit 2; fi

umask 077
work=$(mktemp -d "${TMPDIR:-/tmp}/leftcar-secrets.XXXXXX")
trap 'rm -rf "$work"' EXIT

password=$(/usr/bin/openssl rand -hex 24)
# Apple's `security import` on current macOS rejects PBES2/AES-256 PKCS12 files
# ("MAC verification failed") and accepts only the legacy 3DES/SHA-1 profile that
# Keychain Access writes. The system LibreSSL produces that profile by default.
/usr/bin/openssl pkcs12 -export -inkey "$key" -in "$cert" -certfile "$ca" \
  -name "$identity" -out "$work/cert.p12" -passout "pass:$password"

# The same import and partition recipe release.yml uses on the runner.
keychain="$work/probe.keychain-db"
security create-keychain -p probe "$keychain"
security set-keychain-settings -lut 600 "$keychain"
security unlock-keychain -p probe "$keychain"
security import "$work/cert.p12" -k "$keychain" -P "$password" -T /usr/bin/codesign
security set-key-partition-list -S apple-tool:,apple: -s -k probe "$keychain" >/dev/null
if ! security find-identity -v -p codesigning "$keychain" | grep -F "$identity" >/dev/null; then
  print -u2 "the imported .p12 does not provide a valid codesigning identity named: $identity"; exit 1
fi
cp /bin/ls "$work/probe"
if ! codesign --force --timestamp --sign "$identity" --keychain "$keychain" "$work/probe" 2>"$work/probe.log"; then
  cat "$work/probe.log" >&2; print -u2 "non-interactive signing with the imported identity failed"; exit 1
fi
security delete-keychain "$keychain" >/dev/null 2>&1 || true
print "p12 recipe verified: the identity imports and signs with a secure timestamp"

/usr/bin/openssl base64 -A -in "$work/cert.p12" -out "$work/cert.b64"
/usr/bin/openssl base64 -A -in "$api_key" -out "$work/api.b64"
print -r -- "$password" > "$work/password"
print -r -- "$identity" > "$work/identity"
print -r -- "$key_id" > "$work/key-id"
print -r -- "$issuer" > "$work/issuer"

set_secret() {
  if [[ -n "$dry" ]]; then
    print -r -- "dry-run: gh secret set $1 --repo $repo < $2"
  else
    gh secret set "$1" --repo "$repo" < "$2"
  fi
}
set_secret APPLE_CERTIFICATE_BASE64 "$work/cert.b64"
set_secret APPLE_CERTIFICATE_PASSWORD "$work/password"
set_secret APPLE_SIGNING_IDENTITY "$work/identity"
set_secret APPLE_API_KEY_BASE64 "$work/api.b64"
set_secret APPLE_API_KEY_ID "$work/key-id"
set_secret APPLE_API_ISSUER "$work/issuer"

if [[ -n "$dry" ]]; then
  print "dry-run complete: no secret was sent to GitHub"
else
  gh secret list --repo "$repo" | grep -E '^APPLE_' || true
  print "Apple distribution secrets registered for $repo"
fi
