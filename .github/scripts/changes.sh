#!/usr/bin/env bash
# Says which CI jobs the changed files need. The list of files comes from the
# file given as $1, or from GitHub: the pull request $PR, or the push from
# $BEFORE to $AFTER. No list, an error, or 300 files or more: every job runs.
set -u
names="site browser clippy test msrv android fuzz crates"
need=" "
add() { need="$need$* "; }

if [ $# -gt 0 ]; then
    list=$(cat "$1")
elif [ -n "${PR:-}" ]; then
    list=$(gh api --paginate "repos/$GITHUB_REPOSITORY/pulls/$PR/files" \
        --jq '.[] | .filename, .previous_filename // empty') || list=
else
    list=$(gh api "repos/$GITHUB_REPOSITORY/compare/${BEFORE:-}...${AFTER:-}" \
        --jq '.files[] | .filename, .previous_filename // empty') || list=
fi

if [ -z "$list" ] || [ "$(printf '%s\n' "$list" | wc -l)" -ge 300 ]; then
    add "$names"
else
    while IFS= read -r file; do
        # The first line that fits decides.
        case "$file" in
            CHANGELOG.md | assets/* | deploy/contact/* | .github/workflows/pages.yml) add site ;;
            # A test of the site reads these two.
            .github/workflows/nightly.yml) add site ;;
            apps/android/app/src/main/AndroidManifest.xml) add android site ;;
            .github/workflows/ci.yml | .github/scripts/*) add "$names" ;;
            docs/* | licenses/* | tests/install/* | .github/workflows/* | .github/ISSUE_TEMPLATE/*) ;;
            # The texts for the app stores.
            fastlane/*) ;;
            .github/PULL_REQUEST_TEMPLATE.md | .github/CODEOWNERS | .github/dependabot.yml) ;;
            LICENSE* | .gitignore | .gitattributes | deny.toml | install.sh | install.ps1) ;;
            web/content/* | web/static/* | web/design/* | web/vendor/*) add site browser ;;
            web/site-gen/* | web/site-wasm/* | xtask/*) add site browser clippy test msrv ;;
            # A test of the site compares the logo files of the app.
            apps/android/app/src/main/res/drawable/*) add android site ;;
            # tests/release/cert.sh runs the certificate scripts of the app.
            apps/android/scripts/*) add android test ;;
            apps/android/README.md) ;;
            apps/android/*) add android ;;
            fuzz/*) add fuzz ;;
            tests/* | deploy/relay/*) add test ;;
            */*) add "$names" ;;
            *.md) ;;
            *) add "$names" ;;
        esac
    done <<< "$list"
fi

for name in $names; do
    case "$need" in *" $name "*) on=true ;; *) on=false ;; esac
    echo "$name=$on"
done | tee -a "${GITHUB_OUTPUT:-/dev/null}"
