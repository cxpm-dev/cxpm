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
  fail "no prebuilt cxpm for ARM Linux yet; build it from source (see README)"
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

# Put $bin first on PATH, in the startup file of the user's shell.
line="export PATH=\"$bin:\$PATH\""
case "${SHELL:-}" in
  */zsh) rc="$HOME/.zshrc" ;;
  */bash) if [ "$(uname -s)" = Darwin ]; then rc="$HOME/.bash_profile"; else rc="$HOME/.bashrc"; fi ;;
  */fish) rc="$HOME/.config/fish/config.fish"; line="fish_add_path -m $bin" ;;
  *) rc="$HOME/.profile" ;;
esac
if [ "${CXPM_NO_MODIFY_PATH:-}" = 1 ]; then
  say "Add $bin to your PATH to use cxpm."
elif [ -f "$rc" ] && grep -qF "$bin" "$rc"; then
  : # already there
else
  mkdir -p "$(dirname "$rc")"
  printf '\n# cxpm\n%s\n' "$line" >>"$rc"
  say "Added $bin to PATH in $rc"
fi

# Another program called cxpm (libXpm ships one) must not win.
other=$(PATH="$bin:$PATH" command -v cxpm || true)
if [ "$other" != "$bin/cxpm" ]; then
  say "warning: \`cxpm\` runs $other; make sure $bin comes first on PATH."
fi

# What cxpm still needs from the system.
missing=""
command -v c++ >/dev/null || command -v clang++ >/dev/null || command -v g++ >/dev/null \
  || missing="$missing a C++ compiler,"
for tool in git cmake; do command -v "$tool" >/dev/null || missing="$missing $tool,"; done
if [ -n "$missing" ]; then
  say ""
  say "cxpm also needs:${missing%,}."
  if [ "$(uname -s)" = Darwin ]; then
    say "  Install them with: xcode-select --install && brew install cmake"
  else
    say "  e.g. sudo apt install build-essential git cmake   (Debian/Ubuntu)"
    say "       sudo pacman -S base-devel git cmake           (Arch)"
  fi
fi

say ""
say "Open a new terminal (or run: export PATH=\"$bin:\$PATH\"), then:"
say "  cxpm init hello && cd hello && cxpm run"
