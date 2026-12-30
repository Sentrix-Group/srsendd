#!/bin/sh
# Writes the install scripts of the nightly pre-release into a folder:
#   tests/install/nightly.sh folder
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
sed 's/^channel=stable$/channel=nightly/' "$root/install.sh" > "$1/install.sh"
sed 's/^\$channel = "stable"/$channel = "nightly"/' "$root/install.ps1" > "$1/install.ps1"
grep -q '^channel=nightly$' "$1/install.sh"
grep -q '^\$channel = "nightly"' "$1/install.ps1"
