#!/usr/bin/env bash
# Tests which issue numbers issues.sh reads from a pull request body.
set -u
here=$(dirname "$0")
fails=0
check() { # label, wanted numbers, body
    local got
    got=$(printf '%s' "$3" | bash "$here/issues.sh" numbers | tr '\n' ' ')
    if [ "${got% }" != "$2" ]; then
        echo "FAIL  $1: wanted '$2', got '${got% }'"
        fails=$((fails + 1))
    fi
}
check "one" "199" "Adds a screen.

Closes #199"
check "every word" "1 2 3 4 5 6 7 8 9" "close #1 closes #2 closed #3 fix #4 fixes #5 fixed #6 resolve #7 resolves #8 resolved #9"
check "any case, once" "12 207" "CLOSES #207, Fixes #12 and fixes #12"
check "only after a word" "" "See #5 and #6. Part of #7. Closes 8. Closes # 9. Closes org/repo#10."
check "not inside a word" "" "prefix #3, encloses #4, hotfix #5"
# shellcheck disable=SC2016
check "nothing else is read" "2" 'Fixes #2; $(touch /tmp/x) `id` #3'
check "empty" "" ""
[ "$fails" -eq 0 ] && echo "issues-test: all pass"
exit "$fails"
