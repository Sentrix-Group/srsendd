#!/usr/bin/env bash
# Tests changes.sh: each case is a list of files and the jobs it must turn on.
set -u
here=$(dirname "$0")
all="site browser clippy test msrv android fuzz crates"
fails=0
check() { # label, wanted jobs, files...
    local label=$1 want=$2 got tmp
    shift 2
    tmp=$(mktemp)
    [ $# -eq 0 ] || printf '%s\n' "$@" > "$tmp"
    got=$(GITHUB_OUTPUT=/dev/null bash "$here/changes.sh" "$tmp" | grep '=true$' | cut -d= -f1 | tr '\n' ' ')
    rm -f "$tmp"
    if [ "${got% }" != "$want" ]; then
        echo "FAIL  $label: wanted '$want', got '${got% }'"
        fails=$((fails + 1))
    fi
}
check "light" "" docs/usage.md README.md LICENSE-MIT deny.toml install.sh tests/install/run.sh \
    licenses/a.crates .github/workflows/slow.yml .github/dependabot.yml .github/ISSUE_TEMPLATE/bug.yml \
    fastlane/metadata/android/id/full_description.txt
check "site only" "site" CHANGELOG.md assets/web/a.png deploy/contact/worker.mjs .github/workflows/pages.yml
check "site texts" "site browser" web/content/en.toml web/static/site.css
check "site code" "site browser clippy test msrv" web/site-gen/src/lib.rs xtask/src/main.rs
check "android" "android" apps/android/app/build.gradle.kts
check "android logo" "site android" apps/android/app/src/main/res/drawable/logo.xml
check "nightly workflow" "site" .github/workflows/nightly.yml
check "android manifest" "site android" apps/android/app/src/main/AndroidManifest.xml
check "android scripts" "test android" apps/android/scripts/cert-of.sh
check "android readme" "" apps/android/README.md
check "android readme and code" "android" apps/android/README.md apps/android/app/build.gradle.kts
check "fuzz" "fuzz" fuzz/Cargo.lock
check "tests" "test" tests/tui/transfer.py deploy/relay/budget.sh
check "crates" "$all" crates/srsendd-core/src/send.rs
check "ci" "$all" .github/workflows/ci.yml
check "a mix" "site test android" README.md CHANGELOG.md apps/android/gradlew tests/relay/budget.sh
check "renamed from a crate" "$all" docs/new.md crates/srsendd/old.md
check "empty" "$all"
check "unknown" "$all" Makefile
check "unknown folder" "$all" .github/FUNDING.yml
check "300 files" "$all" $(seq -f 'docs/%g.md' 300)
[ "$fails" -eq 0 ] && echo "changes.sh: ok"
exit "$fails"
