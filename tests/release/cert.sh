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
exit "$failed"
