#!/usr/bin/env bash
# previous-tag.sh TEXT
#
# Prints TEXT when it is a version tag such as v0.1.0, and nothing otherwise. The release
# workflow asks GitHub for the latest release; with none, `gh api` writes the 404 body to
# stdout, and that must not be handed to generate-notes as the previous tag.
set -euo pipefail
case "${1:-}" in
  v[0-9]*.[0-9]*.[0-9]*) [[ ${1} =~ ^v[0-9]+\.[0-9]+\.[0-9]+([-+][0-9A-Za-z.-]+)?$ ]] && printf '%s\n' "$1" || true ;;
  *) ;;
esac
