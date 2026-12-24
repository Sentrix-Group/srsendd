#!/usr/bin/env bash
# cert-of.sh < apksigner-output
#
# Prints the certificate SHA-256 of the first signer from what `apksigner verify
# --verbose --print-certs` wrote. The line is "Signer #1 certificate SHA-256
# digest: ..." for a JAR signature and "V2 Signer: certificate SHA-256 digest:
# ..." for the APK signature scheme the app is signed with; the public key
# digest, a different number, is never taken. Fails when there is none.
set -euo pipefail
got=$(sed -n 's/^.*[Ss]igner[ :#0-9]*certificate SHA-256 digest: *//p' | head -n 1 | tr -d '\r')
[ -n "$got" ] || { echo "no certificate digest in the apksigner output" >&2; exit 1; }
printf '%s\n' "$got"
