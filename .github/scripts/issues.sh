#!/usr/bin/env bash
# Marks the issues a pull request says it closes: labelled when it reaches
# develop, closed when it reaches main.
#   issues.sh numbers       reads a pull request body, prints the issue numbers
#   issues.sh               needs REPO, BRANCH, GH_TOKEN and GITHUB_EVENT_PATH
set -u

numbers() {
    grep -oiE '(^|[^[:alnum:]_])(close[sd]?|fix(e[sd])?|resolve[sd]?)[[:space:]]+#[0-9]+' |
        grep -oE '[0-9]+$' | sort -un
}

if [ "${1:-}" = numbers ]; then
    numbers
    exit 0
fi

found=$(
    jq -r '.commits[].id' "$GITHUB_EVENT_PATH" | grep -E '^[0-9a-f]{40}$' | while read -r sha; do
        gh api "repos/$REPO/commits/$sha/pulls" \
            --jq '.[] | select(.merged_at != null and .base.ref == "develop") | .body // ""' | numbers
    done | sort -un
)

for n in $found; do
    # Not there, a pull request, or closed already: nothing to do.
    state=$(gh api "repos/$REPO/issues/$n" --jq 'if .pull_request then "pull" else .state end' 2>/dev/null) || continue
    [ "$state" = open ] || continue
    if [ "$BRANCH" = main ]; then
        gh api -X PATCH "repos/$REPO/issues/$n" -f state=closed -f state_reason=completed --silent && echo "closed #$n"
    else
        gh api -X POST "repos/$REPO/issues/$n/labels" -f 'labels[]=fixed in develop' --silent && echo "labelled #$n"
    fi
done
