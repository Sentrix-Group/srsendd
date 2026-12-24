#!/bin/sh
# Runs install.sh against a fake release made from a local build:
#   tests/install/test.sh path/to/srsendd
set -eu
bin=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
case "$(uname -s)/$(uname -m)" in
  Linux/x86_64) t=x86_64-unknown-linux-musl ;;
  Linux/aarch64) t=aarch64-unknown-linux-musl ;;
  # No macOS build in 0.1.0: the installer must say so (checked below, with a fake uname).
  Darwin/*) fake=$work/fake; mkdir "$fake"; printf '#!/bin/sh\ncase "$1" in -s) echo Darwin ;; *) echo arm64 ;; esac\n' > "$fake/uname"; chmod +x "$fake/uname"
    if PATH="$fake:/usr/bin:/bin" HOME="$work" sh "$root/install.sh" > "$work/mac" 2>&1; then echo "FAIL macOS was installed"; exit 1; fi
    grep -q "no macOS build in 0.1.0" "$work/mac" && echo "ok   macOS says there is no build yet" || { echo "FAIL wrong macOS message"; cat "$work/mac"; exit 1; }
    echo "install.sh passed (macOS: refused with a clear message)"; exit 0 ;;
esac
# On any system: a Mac is told clearly, and nothing is downloaded.
mkdir "$work/fake"; printf '#!/bin/sh\ncase "$1" in -s) echo Darwin ;; *) echo arm64 ;; esac\n' > "$work/fake/uname"; chmod +x "$work/fake/uname"
if PATH="$work/fake:/usr/bin:/bin" HOME="$work" SRSENDD_BASE_URL=http://example.invalid sh "$root/install.sh" > "$work/mac" 2>&1; then echo "FAIL macOS was installed"; exit 1; fi
grep -q "no macOS build in 0.1.0; it comes in 0.1.1" "$work/mac" && echo "ok   macOS says there is no build yet" || { echo "FAIL wrong macOS message"; cat "$work/mac"; exit 1; }
mkdir "$work/rel" "$work/pkg" "$work/home"
cp "$bin" "$work/pkg/srsendd"
tar -czf "$work/rel/srsendd-$t.tar.gz" -C "$work/pkg" .
if command -v sha256sum > /dev/null; then (cd "$work/rel" && sha256sum "srsendd-$t.tar.gz" > SHA256SUMS)
else (cd "$work/rel" && shasum -a 256 "srsendd-$t.tar.gz" > SHA256SUMS); fi

ok() { printf 'ok   %s\n' "$1"; }
no() { printf 'FAIL %s\n' "$1"; exit 1; }
inst() { HOME="$work/home" PATH=/usr/bin:/bin SRSENDD_BASE_URL="$work/rel" sh "$root/install.sh"; }

inst > "$work/out1" 2>&1 || { cat "$work/out1"; no "first install"; }
[ -x "$work/home/.local/bin/srsendd" ] || no "the binary is not installed"
ok "installs into ~/.local/bin"
grep -q "Checked: SHA-256" "$work/out1" && ok "checks the hash" || no "no hash check"
# A new login shell finds it from any folder.
mkdir "$work/elsewhere"
(cd "$work/elsewhere" && env -i HOME="$work/home" PATH=/usr/bin:/bin sh -c '. "$HOME/.profile"; srsendd --version' > /dev/null) \
  && ok "typing srsendd works from another folder" || no "srsendd is not on the PATH"
inst > "$work/out2" 2>&1 || no "second install"
grep -q "Updated" "$work/out2" && ok "running again updates" || no "no update message"
[ "$(grep -c 'added by the srsendd installer' "$work/home/.profile")" = 1 ] && ok "the PATH line is added once" || no "PATH line repeated"
grep -q "To uninstall" "$work/out2" && ok "prints how to uninstall" || no "no uninstall hint"

# A changed archive is refused, and what was there stays.
before=$(cksum < "$work/home/.local/bin/srsendd")
echo tampered >> "$work/rel/srsendd-$t.tar.gz"
if inst > "$work/out3" 2>&1; then no "a changed archive was installed"; fi
grep -q "does not match SHA256SUMS" "$work/out3" && ok "stops when the hash differs" || no "wrong message"
[ "$(cksum < "$work/home/.local/bin/srsendd")" = "$before" ] && ok "the installed copy was left alone" || no "the installed copy changed"
# No HTTPS, no download.
if HOME="$work/home" SRSENDD_BASE_URL=http://example.invalid/x sh "$root/install.sh" > "$work/out4" 2>&1; then no "plain http was accepted"; fi
grep -q "HTTPS" "$work/out4" && ok "refuses plain http" || no "wrong message for http"
echo "install.sh passed"
