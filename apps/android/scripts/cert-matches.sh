#!/usr/bin/env bash
# cert-matches.sh GOT EXPECTED
#
# Succeeds when two SHA-256 certificate fingerprints are the same one. keytool
# prints it with colons in capitals, apksigner without colons in small letters:
# colons, spaces and the case are ignored. Both must be 64 hex digits, so an
# empty or half-pasted value is never a match.
set -euo pipefail
norm() { printf '%s' "$1" | tr -d ': \t\r\n' | tr '[:upper:]' '[:lower:]'; }
got=$(norm "${1:-}")
expected=$(norm "${2:-}")
hex64='^[0-9a-f]{64}$'
[[ $got =~ $hex64 ]] || { echo "not a SHA-256 fingerprint (the APK's)" >&2; exit 2; }
[[ $expected =~ $hex64 ]] || { echo "not a SHA-256 fingerprint (the expected one)" >&2; exit 2; }
[ "$got" = "$expected" ]
