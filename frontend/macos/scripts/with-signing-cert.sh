#!/usr/bin/env bash
# Runs a command with the certificate releases are signed with at hand: in a keychain of its own, made for
# the command and gone after it, whether it succeeds or not.
#
#   MACOS_SIGNING_P12=<base64> MACOS_SIGNING_PASSWORD=<password> with-signing-cert.sh <command> [argument …]
#
# The command gets JANUS_SIGN_IDENTITY and JANUS_SIGN_KEYCHAIN, and neither the certificate nor its password.
set -euo pipefail

[ -n "${MACOS_SIGNING_P12:-}" ] || { echo "没有签名证书（MACOS_SIGNING_P12）" >&2; exit 1; }
p12="$MACOS_SIGNING_P12" password="${MACOS_SIGNING_PASSWORD:-}"
unset MACOS_SIGNING_P12 MACOS_SIGNING_PASSWORD

umask 077
tmp="$(mktemp -d)"
kc="$tmp/signing.keychain-db"
# This may be the maintainer's own Mac: the list of keychains is put back without this one, whatever else
# was added to it meanwhile.
listed() { security list-keychains -d user | sed -e 's/^ *"//' -e 's/"$//'; }
keep() {
  others=()
  while IFS= read -r one; do
    case "$one" in "" | */"${tmp##*/}"/*) ;; *) others+=("$one") ;; esac
  done < <(listed)
}
clean() {
  keep
  security list-keychains -d user -s "${others[@]+"${others[@]}"}" || true
  security delete-keychain "$kc" 2>/dev/null || true
  rm -rf "$tmp"
}
trap clean EXIT
trap 'exit 130' INT TERM HUP

kp="$(openssl rand -hex 16)"
printf '%s' "$p12" | base64 --decode >"$tmp/signing.p12"
security create-keychain -p "$kp" "$kc"
security set-keychain-settings -lut 3600 "$kc"
security unlock-keychain -p "$kp" "$kc"
security import "$tmp/signing.p12" -k "$kc" -P "$password" -T /usr/bin/codesign >/dev/null
rm -f "$tmp/signing.p12"
security set-key-partition-list -S apple-tool:,apple: -s -k "$kp" "$kc" >/dev/null
# codesign finds the private key only in a keychain on the user's search list, even with --keychain.
keep
security list-keychains -d user -s "$kc" "${others[@]+"${others[@]}"}"
# Without `-v`: a self-signed certificate is not "valid" to the system, and codesign signs with it all the same.
id="$(security find-identity -p codesigning "$kc" | awk '$1 ~ /^[0-9]+\)$/ { print $2; exit }')"
[ -n "$id" ] || { echo "签名证书里没有能给代码签名的身份" >&2; exit 1; }
unset p12 password kp
JANUS_SIGN_IDENTITY="$id" JANUS_SIGN_KEYCHAIN="$kc" "$@"
