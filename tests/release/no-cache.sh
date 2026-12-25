#!/usr/bin/env bash
# What people install is always built from nothing: the release and the nightly
# workflow use no cache of any kind. Fails if one appears there.
#
#   bash tests/release/no-cache.sh [file...]
set -euo pipefail

cd "$(dirname "$0")/../.."
if [ "$#" -eq 0 ]; then
  set -- .github/workflows/release.yml .github/workflows/nightly.yml
fi

# The cache actions, the cache options of the setup actions, and the actions
# that cache by themselves.
pattern='actions/cache|^[[:space:]]*(cache|cache-[a-z-]+|[a-z-]+-cache)[[:space:]]*:|setup-gradle|rust-cache|sccache|\bcache@'
bad=0
for file in "$@"; do
  [ -f "$file" ] || { echo "no such file: $file"; exit 2; }
  # Comments may say the word.
  if grep -nE "$pattern" "$file" | grep -vE '^[0-9]+:[[:space:]]*#'; then
    echo "FAIL $file uses a cache"
    bad=1
  else
    echo "ok   $file uses no cache"
  fi
done
exit "$bad"
