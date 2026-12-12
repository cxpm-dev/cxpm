#!/bin/sh
# Install cxpm on Linux or macOS:
#
#   curl -fsSL https://cxpm.dev/install.sh | sh
#
# Downloads the prebuilt cxpm for this system into ~/.cxpm/bin and adds that
# folder to PATH in your shell's startup file. Run it again to update.
#
# Settings (environment variables):
#   CXPM_INSTALL    install folder (default ~/.cxpm); cxpm goes in $CXPM_INSTALL/bin
#   CXPM_DOWNLOAD   where release files are (default: the latest GitHub release)
#   CXPM_NO_MODIFY_PATH=1   don't touch shell startup files
set -eu

repo_url="https://github.com/cxpm-dev/cxpm/releases/latest/download"
download="${CXPM_DOWNLOAD:-$repo_url}"
install="${CXPM_INSTALL:-$HOME/.cxpm}"
bin="$install/bin"

say() { printf '%s\n' "$*"; }
fail() { printf 'error: %s\n' "$*" >&2; exit 1; }

# Which release file fits this system.
case "$(uname -s)" in
  Linux) os=unknown-linux-musl ;;
  Darwin) os=apple-darwin ;;
  *) fail "unsupported system $(uname -s); on Windows use install.ps1" ;;
esac
case "$(uname -m)" in
  x86_64 | amd64) arch=x86_64 ;;
  arm64 | aarch64) arch=aarch64 ;;
  *) fail "unsupported processor $(uname -m)" ;;
esac
if [ "$os" = unknown-linux-musl ] && [ "$arch" = aarch64 ]; then
  fail "no prebuilt cxpm for ARM Linux yet; build it from source: https://cxpm.dev/docs/install.html#other-systems"
fi
target="$arch-$os"
file="cxpm-$target.tar.gz"

command -v curl >/dev/null || fail "curl is required"
command -v tar >/dev/null || fail "tar is required"

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

say "Downloading cxpm for $target..."
curl -fsSL "$download/$file" -o "$tmp/$file" || fail "could not download $download/$file"
if curl -fsSL "$download/$file.sha256" -o "$tmp/sum" 2>/dev/null; then
  expected=$(cut -d' ' -f1 <"$tmp/sum")
  if command -v sha256sum >/dev/null; then
    actual=$(sha256sum "$tmp/$file" | cut -d' ' -f1)
  else
    actual=$(shasum -a 256 "$tmp/$file" | cut -d' ' -f1)
  fi
  [ "$expected" = "$actual" ] || fail "checksum mismatch for $file"
fi
tar -xzf "$tmp/$file" -C "$tmp"
mkdir -p "$bin"
mv -f "$tmp/cxpm" "$bin/cxpm"
chmod 755 "$bin/cxpm"
say "Installed $("$bin/cxpm" --version) to $bin/cxpm"

# Put $bin first on PATH, in the startup files of the user's shell. bash on
# Linux reads ~/.bashrc in terminals but only its login file over ssh or on a
# text console, so both get the line.
line="export PATH=\"$bin:\$PATH\""
login=""
case "${SHELL:-}" in
  */zsh) rc="$HOME/.zshrc" ;;
  */bash)
    if [ "$(uname -s)" = Darwin ]; then rc="$HOME/.bash_profile"; else
      rc="$HOME/.bashrc"
      if [ -f "$HOME/.bash_profile" ]; then login="$HOME/.bash_profile"; else login="$HOME/.profile"; fi
    fi ;;
  */fish) rc="$HOME/.config/fish/config.fish"; line="fish_add_path -m $bin" ;;
  *) rc="$HOME/.profile" ;;
esac
add_path() { # $1: startup file
  if [ -f "$1" ] && grep -qF "$bin" "$1"; then return; fi
  mkdir -p "$(dirname "$1")"
  printf '\n# cxpm\n%s\n' "$line" >>"$1"
  say "Added $bin to PATH in $1"
}
if [ "${CXPM_NO_MODIFY_PATH:-}" = 1 ]; then
  say "Add $bin to your PATH to use cxpm."
else
  add_path "$rc"
  if [ -n "$login" ]; then add_path "$login"; fi
fi

# Another program called `cxpm` (libXpm's XPM image checker, on many Linux
# desktops) must not win. New terminals find ours first; say how to fix it if not.
other=""
IFS=:
for dir in $PATH; do
  if [ -n "$dir" ] && [ "$dir" != "$bin" ] && [ -x "$dir/cxpm" ]; then other="$dir/cxpm"; break; fi
done
unset IFS
if [ -n "$other" ]; then
  say ""
  case "$("$other" --version 2>/dev/null)" in
    cxpm\ *) say "Note: an older cxpm is also installed at $other." ;;
    *) say "Note: $other is a different program with the same name (libXpm's image checker)." ;;
  esac
  say "New terminals run this cxpm first. If \`cxpm --version\` doesn't show $("$bin/cxpm" --version), run:"
  say "  $line"
fi

# What cxpm still needs from the system, and how to install it. With PATH as
# it will be in a new terminal (doctor also warns if another `cxpm` wins).
say ""
PATH="$bin:$PATH" "$bin/cxpm" doctor || true

say ""
say "Open a new terminal (or run: export PATH=\"$bin:\$PATH\"), then:"
say "  cxpm init hello && cd hello && cxpm run"
