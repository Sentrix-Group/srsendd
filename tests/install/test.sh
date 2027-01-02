#!/bin/sh
# Runs install.sh against a fake release made from a local build:
#   tests/install/test.sh path/to/srsendd
set -eu
bin=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
root=$(cd "$(dirname "$0")/../.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
real=$(uname -s)
case "$real/$(uname -m)" in
  Linux/x86_64) t=x86_64-unknown-linux-musl ;;
  Linux/aarch64) t=aarch64-unknown-linux-musl ;;
  Darwin/arm64) t=aarch64-apple-darwin ;;
  Darwin/x86_64) t=x86_64-apple-darwin ;;
  *) echo "FAIL no test for this system"; exit 1 ;;
esac

ok() { printf 'ok   %s\n' "$1"; }
no() { printf 'FAIL %s\n' "$1"; exit 1; }

# A Mac that is not there: uname and sysctl answer as one would. $1 is the processor, $2 is 1 under Rosetta.
mac() {
  fake="$work/mac-$1-$2"
  mkdir -p "$fake"
  printf '#!/bin/sh\ncase "$1" in -s) echo Darwin ;; *) echo %s ;; esac\n' "$1" > "$fake/uname"
  printf '#!/bin/sh\necho %s\n' "$2" > "$fake/sysctl"
  chmod +x "$fake/uname" "$fake/sysctl"
  printf '%s' "$fake"
}
mkdir "$work/empty"
# Which archive a Mac asks for. The folder is empty, so nothing is installed.
asks() { # processor rosetta archive
  if PATH="$(mac "$1" "$2"):/usr/bin:/bin" HOME="$work/nohome" SRSENDD_BASE_URL="$work/empty" sh "$root/install.sh" > "$work/asks" 2>&1; then no "installed from an empty folder"; fi
  grep -q "Downloading srsendd-$3.tar.gz" "$work/asks" || { cat "$work/asks"; no "a Mac with $1 (Rosetta $2) does not ask for $3"; }
}
asks arm64 0 aarch64-apple-darwin
ok "Apple silicon asks for the arm64 build"
asks x86_64 0 x86_64-apple-darwin
ok "an Intel Mac asks for the Intel build"
asks x86_64 1 aarch64-apple-darwin
ok "under Rosetta it asks for the arm64 build"
grep -q "no macOS build in 0.1.0" "$work/asks" && ok "a Mac that finds no file is told about 0.1.0" || no "no word about 0.1.0 when the file is missing"
if PATH="$(mac arm64 0):/usr/bin:/bin" HOME="$work/nohome" SRSENDD_VERSION=0.1.0 sh "$root/install.sh" > "$work/old" 2>&1; then no "0.1.0 was installed on a Mac"; fi
grep -q "no macOS build in 0.1.0; it comes in 0.1.1" "$work/old" && ! grep -q Downloading "$work/old" \
  && ok "0.1.0 on a Mac says there is no build, before any download" || { cat "$work/old"; no "wrong message for 0.1.0 on a Mac"; }
[ ! -e "$work/nohome" ] && ok "a refused install writes nothing" || no "a refused install left files"

mkdir "$work/rel" "$work/pkg" "$work/home"
cp "$bin" "$work/pkg/srsendd"
tar -czf "$work/rel/srsendd-$t.tar.gz" -C "$work/pkg" .
sums() { if command -v sha256sum > /dev/null; then (cd "$work/rel" && sha256sum srsendd-*.tar.gz > SHA256SUMS); else (cd "$work/rel" && shasum -a 256 srsendd-*.tar.gz > SHA256SUMS); fi; }
sums
inst() { HOME="$work/home" PATH=/usr/bin:/bin SRSENDD_BASE_URL="$work/rel" sh "$root/install.sh"; }
# A new zsh, as a terminal opens it, finds the program. $1 is the home folder.
in_zsh() { (cd "$work/elsewhere" && env -i HOME="$1" PATH=/usr/bin:/bin TERM=dumb zsh -l -i -c 'srsendd --version' 2> "$work/zsh-err" | grep -q srsendd); }

inst > "$work/out1" 2>&1 || { cat "$work/out1"; no "first install"; }
[ -x "$work/home/.local/bin/srsendd" ] || no "the binary is not installed"
ok "installs into ~/.local/bin"
grep -q "Checked: SHA-256" "$work/out1" && ok "checks the hash" || no "no hash check"
# A new login shell finds it from any folder.
mkdir "$work/elsewhere"
(cd "$work/elsewhere" && env -i HOME="$work/home" PATH=/usr/bin:/bin sh -c '. "$HOME/.profile"; srsendd --version' > /dev/null) \
  && ok "typing srsendd works from another folder" || no "srsendd is not on the PATH"
if [ "$real" = Darwin ]; then
  [ -f "$work/home/.zshrc" ] && ok "a Mac with no .zshrc gets one" || no "no .zshrc was made"
  in_zsh "$work/home" && ok "a new zsh finds srsendd" || { cat "$work/zsh-err"; no "a new zsh does not find srsendd"; }
else
  [ ! -e "$work/home/.zshrc" ] && [ ! -e "$work/home/.bashrc" ] && ok "no shell file is made for a shell that is not used" || no "a shell file was made"
fi
inst > "$work/out2" 2>&1 || no "second install"
grep -q "Updated" "$work/out2" && ok "running again updates" || no "no update message"
[ "$(grep -c 'added by the srsendd installer' "$work/home/.profile")" = 1 ] && ok "the PATH line is added once" || no "PATH line repeated"
grep -q "To uninstall" "$work/out2" && ok "prints how to uninstall" || no "no uninstall hint"
grep -q "from:.*$work/home/.profile" "$work/out2" && ! grep -q "bashrc" "$work/out2" && ok "the uninstall hint names only the files with the lines" || { cat "$work/out2"; no "wrong files in the uninstall hint"; }

# The nightly build goes beside it, and neither changes the other.
mkdir "$work/night"
sh "$root/tests/install/nightly.sh" "$work/night"
nightly() { HOME="$work/home" PATH=/usr/bin:/bin SRSENDD_BASE_URL="$work/rel" sh "$work/night/install.sh"; }
normal=$(ls -li "$work/home/.local/bin/srsendd")
nightly > "$work/night1" 2>&1 || { cat "$work/night1"; no "nightly install"; }
[ -x "$work/home/.local/bin/srsendd-nightly" ] && [ "$(ls -li "$work/home/.local/bin/srsendd")" = "$normal" ] \
  && ok "the nightly build installs as srsendd-nightly and leaves srsendd alone" || no "the nightly install is wrong"
[ "$(grep -c 'added by the srsendd installer' "$work/home/.profile")" = 1 ] || no "the nightly install repeats the PATH line"
grep -q "and delete" "$work/night1" && no "the uninstall hint takes the PATH from the other one" || ok "the uninstall hint keeps the PATH while the other one is there"
night=$(ls -li "$work/home/.local/bin/srsendd-nightly")
inst > "$work/out2b" 2>&1 || no "install after the nightly one"
[ "$(ls -li "$work/home/.local/bin/srsendd-nightly")" = "$night" ] && ok "updating srsendd leaves srsendd-nightly alone" || no "srsendd-nightly changed"
if PATH="$(mac arm64 0):/usr/bin:/bin" HOME="$work/nohome" SRSENDD_BASE_URL="$work/empty" sh "$work/night/install.sh" > "$work/nightmac" 2>&1; then no "a nightly build for a Mac?"; fi
grep -q "no nightly build for macOS yet" "$work/nightmac" && ok "a Mac is told there is no nightly build" || { cat "$work/nightmac"; no "wrong message for a nightly build on a Mac"; }

# The whole install as a Mac with an empty home folder, on any system: the archive holds this system's build.
mkdir "$work/machome"
[ "$t" = aarch64-apple-darwin ] || cp "$work/rel/srsendd-$t.tar.gz" "$work/rel/srsendd-aarch64-apple-darwin.tar.gz"
sums
macinst() { HOME="$work/machome" PATH="$(mac arm64 0):/usr/bin:/bin" SRSENDD_BASE_URL="$work/rel" sh "$root/install.sh"; }
macinst > "$work/mac1" 2>&1 || { cat "$work/mac1"; no "install as a Mac"; }
macinst > "$work/mac2" 2>&1 || { cat "$work/mac2"; no "second install as a Mac"; }
[ "$(grep -c 'added by the srsendd installer' "$work/machome/.zshrc")" = 1 ] && ok "a Mac gets the PATH line in a new .zshrc, once" || no "the .zshrc of a Mac is wrong"
grep -q "from:.*$work/machome/.profile.*$work/machome/.zshrc" "$work/mac2" && ok "the uninstall hint names .zshrc on a Mac" || { cat "$work/mac2"; no "the uninstall hint does not name .zshrc"; }
if command -v zsh > /dev/null 2>&1; then
  in_zsh "$work/machome" && ok "a new zsh finds srsendd after the install as a Mac" || { cat "$work/zsh-err"; no "a new zsh does not find srsendd"; }
else
  echo "skip a new zsh (there is no zsh here)"
fi
# A real Mac with Rosetta: an Intel shell still gets the arm64 build.
if [ "$real/$(uname -m)" = Darwin/arm64 ]; then
  if arch -x86_64 /usr/bin/true 2> /dev/null; then
    HOME="$work/rosetta" PATH=/usr/bin:/bin:/usr/sbin SRSENDD_BASE_URL="$work/rel" arch -x86_64 sh "$root/install.sh" > "$work/ros" 2>&1 || { cat "$work/ros"; no "install from an Intel shell"; }
    grep -q "Downloading srsendd-aarch64-apple-darwin.tar.gz" "$work/ros" && ok "an Intel shell under Rosetta installs the arm64 build" || { cat "$work/ros"; no "an Intel shell under Rosetta took the wrong build"; }
  else
    echo "skip the Intel shell (this Mac has no Rosetta)"
  fi
fi

# A changed archive is refused, and what was there stays.
before=$(cksum < "$work/home/.local/bin/srsendd")
echo tampered >> "$work/rel/srsendd-$t.tar.gz"
if inst > "$work/out3" 2>&1; then no "a changed archive was installed"; fi
grep -q "does not match SHA256SUMS" "$work/out3" && ok "stops when the hash differs" || no "wrong message"
[ "$(cksum < "$work/home/.local/bin/srsendd")" = "$before" ] && ok "the installed copy was left alone" || no "the installed copy changed"
# No HTTPS, no download.
if HOME="$work/home" SRSENDD_BASE_URL=http://example.invalid/x sh "$root/install.sh" > "$work/out4" 2>&1; then no "plain http was accepted"; fi
grep -q "HTTPS" "$work/out4" && ok "refuses plain http" || no "wrong message for http"
# Only BusyBox, as on Alpine: its wget cannot be kept to HTTPS, and the person is told what to do.
if command -v busybox > /dev/null; then
  mkdir "$work/busybox" && busybox --install -s "$work/busybox"
  if PATH="$work/busybox" HOME="$work/nohome" SRSENDD_BASE_URL=https://example.invalid/x sh "$root/install.sh" > "$work/out5" 2>&1; then no "installed from nowhere"; fi
  grep -q "install curl" "$work/out5" && ok "says what to do with the wget of BusyBox" || { cat "$work/out5"; no "wrong message for the wget of BusyBox"; }
fi
echo "install.sh passed"
