#!/usr/bin/env bash
# changelog-part.sh VERSION [FILE]
#
# Prints the part of CHANGELOG.md under "## [VERSION]", without that heading.
# Fails when there is no such part or it is empty: a release needs its notes.
set -euo pipefail
version=${1:?usage: changelog-part.sh VERSION [FILE]}
file=${2:-CHANGELOG.md}
part=$(awk -v head="## [$version]" '
  /^## / { on = (index($0, head) == 1); next }
  on { print }
' "$file" | sed '/./,$!d')
if [ -z "$part" ]; then
  echo "CHANGELOG: no part for version $version in $file. Move \"Unreleased\" under \"## [$version]\" first." >&2
  exit 1
fi
printf '%s\n' "$part"
