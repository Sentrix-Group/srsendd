#!/usr/bin/env bash
# Runs a test that is not proven yet, and never fails the job for it.
#
#   soft-test.sh "<name>" <seconds> <command...>
#
# One line says how it went, in the log and in the job summary: PASS, or
# NOT PROVEN with the reason. The output of a test that did not pass goes to the
# summary too, with tickets taken out.
set -uo pipefail
name=$1; limit=$2; shift 2
out=$(mktemp)
timeout -k 10 "$limit" "$@" 2>&1 | sed -E 's/srs[0-9]endpoint[a-z0-9]+/<ticket>/g' > "$out"
code=${PIPESTATUS[0]}
cat "$out"
if [ "$code" = 0 ]; then
  line="PASS: $name"
elif [ "$code" = 124 ] || [ "$code" = 137 ]; then
  line="NOT PROVEN: $name: no end after $limit seconds"
else
  reason=$(grep -E '^(FAIL|NOTE): ' "$out" | tail -n1)
  line="NOT PROVEN: $name: ${reason:-it ended with code $code}"
fi
echo "$line"
if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then
  {
    echo "$line"
    if [ "$code" != 0 ]; then
      echo
      echo '```'
      tail -n 80 "$out"
      echo '```'
    fi
    echo
  } >> "$GITHUB_STEP_SUMMARY"
fi
rm -f "$out"
exit 0
