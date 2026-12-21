#!/bin/sh
# Re-copies the design tokens from a local checkout of the UI repository.
# Usage: web/vendor/sync.sh <path to the UI repository>
set -eu
[ $# -eq 1 ] || { echo "usage: $0 <path to the UI repository>" >&2; exit 2; }
src=$1
dest=$(dirname "$0")/sentrix-ui
git -C "$src" diff --quiet HEAD -- src/tokens.css || { echo "src/tokens.css has uncommitted changes" >&2; exit 1; }
commit=$(git -C "$src" rev-parse HEAD)
cp "$src/src/tokens.css" "$dest/tokens.css"
cat > "$dest/README.md" <<README
# Sentrix UI design tokens

Copied, do not edit here. Re-copy with \`web/vendor/sync.sh\`.

- Source: https://github.com/Sentrix-Group/ui (private), file \`src/tokens.css\`
- Commit: $commit
- Copied: $(date +%F)
README
