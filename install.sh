#!/bin/sh
# Installs srsendd for the current user, with no admin rights:
#
#   curl -fsSL https://github.com/Sentrix-Group/srsendd/releases/latest/download/install.sh | sh
#
# It downloads the archive of this machine from a GitHub release over HTTPS,
# checks it against the release's SHA256SUMS (and stops if they differ), puts
# `srsendd` in ~/.local/bin and makes sure that folder is in your PATH, once.
# Linux and macOS (from 0.1.1), on x86_64 and arm64.
# Running it again updates. To remove it, see the last lines it prints.
#
# For testing only: SRSENDD_BASE_URL points at a folder holding the archive and
# SHA256SUMS (an https URL, a file:// URL, or a local path). SRSENDD_VERSION
# (for example 0.1.0) picks a release instead of the latest. SRSENDD_INSTALL_DIR
# picks the folder. SRSENDD_NO_PATH=1 leaves your shell files alone.
#
# The copy in the nightly pre-release says `channel=nightly`: it installs the
# newest nightly build as `srsendd-nightly`, beside `srsendd`.
set -eu
channel=stable

repo="Sentrix-Group/srsendd"
dir="${SRSENDD_INSTALL_DIR:-$HOME/.local/bin}"
if [ "$channel" = nightly ]; then name=srsendd-nightly other=srsendd; else name=srsendd other=srsendd-nightly; fi

say() { printf '%s\n' "$*"; }
die() { printf 'install: %s\n' "$*" >&2; exit 1; }

# Which archive fits this machine.
os=$(uname -s)
arch=$(uname -m)
case "$os/$arch" in
  Linux/x86_64) target=x86_64-unknown-linux-musl ;;
  Linux/aarch64 | Linux/arm64) target=aarch64-unknown-linux-musl ;;
  Darwin/arm64) target=aarch64-apple-darwin ;;
  Darwin/x86_64)
    # A shell that runs under Rosetta says x86_64 on an Apple silicon Mac: take the build of the machine.
    if [ "$( (sysctl -n sysctl.proc_translated || /usr/sbin/sysctl -n sysctl.proc_translated) 2> /dev/null || true)" = 1 ]; then
      target=aarch64-apple-darwin
    else
      target=x86_64-apple-darwin
    fi
    ;;
  *) die "no build for $os $arch (there are Linux and macOS on x86_64 and arm64, and Windows through install.ps1)" ;;
esac
no_mac="there is no macOS build in 0.1.0; it comes in 0.1.1. Until then, use the web app in a browser: https://srsendd.com/app/"
[ "$channel" != nightly ] || no_mac="there is no nightly build for macOS yet"
if [ "$os" = Darwin ]; then
  case "${SRSENDD_VERSION:-}" in 0.1.0 | v0.1.0) die "$no_mac" ;; esac
fi
archive="srsendd-$target.tar.gz"

if [ -n "${SRSENDD_BASE_URL:-}" ]; then
  base="$SRSENDD_BASE_URL"
elif [ "$channel" = nightly ]; then
  base="https://github.com/$repo/releases/download/nightly"
elif [ -n "${SRSENDD_VERSION:-}" ]; then
  base="https://github.com/$repo/releases/download/v${SRSENDD_VERSION#v}"
else
  base="https://github.com/$repo/releases/latest/download"
fi
case "$base" in
  https://*) ;;
  file://* | /*) say "install: reading from a local folder ($base), which is for testing" ;;
  *) die "refusing to download over anything but HTTPS: $base" ;;
esac
case "$base" in /*) base="file://$base" ;; esac

tmp=$(mktemp -d "${TMPDIR:-/tmp}/srsendd-install.XXXXXX")
trap 'rm -rf "$tmp"' EXIT INT TERM

fetch() { # url file
  if command -v curl > /dev/null 2>&1; then
    curl -fsSL --proto '=https,file' --tlsv1.2 -o "$2" "$1"
  elif command -v wget > /dev/null 2>&1; then
    case "$1" in
      file://*) cp "${1#file://}" "$2" ;;
      *)
        # The wget of BusyBox (Alpine) cannot be told to stay on HTTPS.
        wget --help 2>&1 | grep -q -- --https-only || die "this wget cannot keep a download on HTTPS: install curl and run this again"
        wget -q --https-only -O "$2" "$1"
        ;;
    esac
  else
    die "needs curl or wget"
  fi
}

sha256_of() {
  if command -v sha256sum > /dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1
  elif command -v shasum > /dev/null 2>&1; then shasum -a 256 "$1" | cut -d' ' -f1
  else die "needs sha256sum or shasum to check the download"; fi
}

say "Downloading $archive"
if ! fetch "$base/$archive" "$tmp/$archive"; then
  # The latest release may still be 0.1.0, which has no macOS file.
  [ "$os" != Darwin ] || say "install: $no_mac" >&2
  die "cannot download $base/$archive"
fi
fetch "$base/SHA256SUMS" "$tmp/SHA256SUMS" || die "cannot download $base/SHA256SUMS"

want=$(awk -v f="$archive" '$2 == f || $2 == "*" f { print $1 }' "$tmp/SHA256SUMS" | head -n 1)
[ -n "$want" ] || die "SHA256SUMS has no entry for $archive; nothing was installed"
got=$(sha256_of "$tmp/$archive")
if [ "$got" != "$want" ]; then
  die "the download does not match SHA256SUMS (wanted $want, got $got); nothing was installed"
fi
say "Checked: SHA-256 $got"

mkdir "$tmp/x"
tar -xzf "$tmp/$archive" -C "$tmp/x" || die "cannot unpack $archive"
[ -f "$tmp/x/srsendd" ] || die "the archive has no srsendd"
chmod 755 "$tmp/x/srsendd"

mkdir -p "$dir"
had=0
[ -f "$dir/$name" ] && had=1
# Replaced in one move, so that a running copy or a failure never leaves half a file.
cp "$tmp/x/srsendd" "$dir/.$name.new.$$"
mv -f "$dir/.$name.new.$$" "$dir/$name"
if [ "$had" = 1 ]; then say "Updated $dir/$name"; else say "Installed $dir/$name"; fi

# PATH: only when the folder is not there already, and the lines are added once.
marker="# added by the srsendd installer"
touched=""
case ":$PATH:" in
  *":$dir:"*) ;;
  *)
    if [ "${SRSENDD_NO_PATH:-}" != 1 ]; then
      line="export PATH=\"$dir:\$PATH\""
      for rc in "$HOME/.profile" "$HOME/.bashrc" "$HOME/.zshrc"; do
        # .profile always; the others only if the person uses that shell. On macOS the
        # shell is zsh, which does not read .profile, and a new Mac has no .zshrc: make it.
        if [ "$rc" = "$HOME/.profile" ] || [ -f "$rc" ] || { [ "$os" = Darwin ] && [ "$rc" = "$HOME/.zshrc" ]; }; then
          if ! grep -qF "$marker" "$rc" 2> /dev/null; then
            printf '\n%s\n%s\n' "$marker" "$line" >> "$rc"
            touched="$touched $rc"
          fi
        fi
      done
      [ -z "$touched" ] || say "Added $dir to your PATH in:$touched (open a new terminal, or run: export PATH=\"$dir:\$PATH\")"
    else
      say "Add $dir to your PATH to type $name anywhere."
    fi
    ;;
esac

"$dir/$name" --version 2> /dev/null || true
say ""
say "Done. Type $name in a new terminal."
say "To uninstall: rm \"$dir/$name\""
# Only the files that carry the lines, from this run or an earlier one.
marked=""
for rc in "$HOME/.profile" "$HOME/.bashrc" "$HOME/.zshrc"; do
  if grep -qF "$marker" "$rc" 2> /dev/null; then marked="$marked $rc"; fi
done
# The other one still needs them.
[ -z "$marked" ] || [ -f "$dir/$other" ] || say "and delete the two lines after '$marker' from:$marked"
