#!/usr/bin/env bash
# The certificate comparison of the release workflow: the same fingerprint in
# keytool's and apksigner's writing is a match, anything else is not.
set -uo pipefail
here=$(cd "$(dirname "$0")" && pwd)
run="$here/../../apps/android/scripts/cert-matches.sh"
plain=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef
colons=01:23:45:67:89:AB:CD:EF:01:23:45:67:89:AB:CD:EF:01:23:45:67:89:AB:CD:EF:01:23:45:67:89:AB:CD:EF
other=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdee
failed=0
expect() { # description wanted-status got expected
  "$run" "$3" "$4" 2>/dev/null
  local code=$?
  if [ "$code" = "$2" ]; then echo "ok   $1"; else echo "FAIL $1 (exit $code, wanted $2)"; failed=1; fi
}
expect "apksigner writing and keytool writing are the same" 0 "$plain" "$colons"
expect "the other way round" 0 "$colons" "$plain"
expect "capitals, spaces and a line end" 0 "$plain" " ${colons//:/ }
"
expect "the same writing" 0 "$plain" "$plain"
expect "one digit different" 1 "$plain" "$other"
expect "empty expected value is no match" 2 "$plain" ""
expect "half a fingerprint is no match" 2 "$plain" "${colons:0:40}"
expect "not hex is no match" 2 "$plain" "zz${plain:2}"
expect "empty APK value is no match" 2 "" "$colons"

# Reading the digest out of apksigner's output, in the writing of the APK
# signature scheme v2 (what the app is signed with) and of a JAR signature.
of="$here/../../apps/android/scripts/cert-of.sh"
reads() { # description wanted-output input
  local out; out=$(printf '%s\n' "$3" | "$of" 2>/dev/null) || out=""
  if [ "$out" = "$2" ]; then echo "ok   $1"; else echo "FAIL $1 (got '$out')"; failed=1; fi
}
key=ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff
v2="Verifies
Verified using v2 scheme (APK Signature Scheme v2): true
Number of signers: 1
V2 Signer: certificate SHA-256 digest: $plain
V2 Signer: public key SHA-256 digest: $key"
jar="Signer #1 certificate DN: CN=x
Signer #1 certificate SHA-256 digest: $plain
Signer #1 public key SHA-256 digest: $key"
reads "a v2 signer line gives the certificate, not the public key" "$plain" "$v2"
reads "a JAR signer line gives the certificate" "$plain" "$jar"
reads "no digest line gives nothing" "" "Verifies"
reads "only a public key digest gives nothing" "" "V2 Signer: public key SHA-256 digest: $key"

# The previous release tag handed to generate-notes: a version tag, or nothing.
prev="$here/../../apps/android/scripts/previous-tag.sh"
tagis() { # description wanted input
  local out; out=$("$prev" "$3" 2>/dev/null) || out="ERR"
  if [ "$out" = "$2" ]; then echo "ok   $1"; else echo "FAIL $1 (got '$out')"; failed=1; fi
}
tagis "a version tag is kept" "v0.1.0" "v0.1.0"
tagis "a pre-release tag is kept" "v1.2.3-rc.1" "v1.2.3-rc.1"
tagis "the 404 body is dropped" "" '{"message":"Not Found","documentation_url":"https://docs.github.com/rest/releases/releases#get-the-latest-release","status":"404"}'
tagis "null is dropped" "" "null"
tagis "empty is dropped" "" ""
exit "$failed"
