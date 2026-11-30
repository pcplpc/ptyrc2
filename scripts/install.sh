#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Build and install `ptyrc`, `ptyrc-app` and `ptyrc-python` into uv's
# directory of tools (`uv tool dir --bin`, ~/.local/bin by default).
# Run again after a pull: everything is rebuilt and replaced.
#
#   scripts/install.sh              install
#   scripts/install.sh --uninstall  remove what it installed
set -eu

cd "$(dirname "$0")/.."

say() { printf '%s\n' "$*"; }
die() { say "install: $*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || die "$1 missing: $2"; }

need uv "https://docs.astral.sh/uv/"
bin=$(uv tool dir --bin)

if [ "${1:-}" = "--uninstall" ]; then
    uv tool uninstall ptyrc-apps 2>/dev/null || true
    rm -f "$bin/ptyrc"
    # Where `cargo install` put it, before.
    if command -v cargo >/dev/null 2>&1; then
        cargo uninstall ptyrc-cli 2>/dev/null || true
    fi
    say "removed ptyrc, ptyrc-app and ptyrc-python"
    exit 0
fi
[ $# -eq 0 ] || die "unknown argument: $1 (only --uninstall)"

need cargo "https://rustup.rs"

say "== 1/3 ptyrc: cargo build --release"
cargo build --release --locked -p ptyrc-cli
built="${CARGO_TARGET_DIR:-target}/release/ptyrc"
[ -x "$built" ] || die "$built: not built"
mkdir -p "$bin"
# A new file, then renamed: a running ptyrc keeps the old one.
cp "$built" "$bin/.ptyrc.new"
chmod 755 "$bin/.ptyrc.new"
mv -f "$bin/.ptyrc.new" "$bin/ptyrc"

say "== 2/3 ptyrc-app, ptyrc-python: uv tool install"
# --force --reinstall: rebuilt from this tree, the version unchanged.
uv tool install --quiet --force --reinstall --python ">=3.13" \
    --with ./python/ptyrc --with-executables-from ptyrc \
    ./plugins/client-apps/python

say "== 3/3 check"
for program in ptyrc ptyrc-app ptyrc-python; do
    [ -x "$bin/$program" ] || die "$bin/$program: not installed"
done
say "installed in $bin: ptyrc ($("$bin/ptyrc" --version)), ptyrc-app, ptyrc-python"

# An older `cargo install` left a copy: told when PATH can reach it.
old="${CARGO_HOME:-$HOME/.cargo}/bin"
case ":$PATH:" in
*":$old:"*)
    if [ -e "$old/ptyrc" ] && [ "$old" != "$bin" ]; then
        say
        say "note: $old/ptyrc is an older copy; remove it:"
        say "  cargo uninstall ptyrc-cli"
    fi
    ;;
esac

case ":$PATH:" in
*":$bin:"*)
    found=$(command -v ptyrc || true)
    if [ "$found" != "$bin/ptyrc" ] && [ -n "$found" ]; then
        say
        say "note: \`ptyrc\` is $found in this shell, not $bin/ptyrc"
    fi
    say
    say "try: ptyrc run vim    then, from another terminal: ptyrc app bricks"
    ;;
*)
    say
    say "$bin is not in your PATH. Add it:"
    case "$(basename "${SHELL:-sh}")" in
    fish) say "  fish_add_path $bin" ;;
    zsh) say "  echo 'export PATH=\"$bin:\$PATH\"' >> ~/.zshrc" ;;
    bash) say "  echo 'export PATH=\"$bin:\$PATH\"' >> ~/.bashrc" ;;
    *) say "  export PATH=\"$bin:\$PATH\"    (in your shell's startup file)" ;;
    esac
    say "or let uv do it: uv tool update-shell"
    say "then open a new terminal and try: ptyrc run vim"
    ;;
esac
