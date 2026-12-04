#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Build and install `ptyrc`, `ptyrc-box` (the runner of store apps),
# `ptyrc-app` and `ptyrc-python` into uv's directory of tools
# (`uv tool dir --bin`, ~/.local/bin by default), and the script
# interpreter of store apps, `ptyrc-js.wasm`, where ptyrc-box looks for
# it: `../share/ptyrc/` from there (beside it when that is not `bin`).
# The interpreter needs clang and wasm-ld (sdk/js/README.md); without
# them the rest is installed and the store's script apps do not run.
# Then the preinstalled apps, from their trees in plugins/store-apps/,
# as store apps of the first registry server (`ptyrc store preinstall`):
# `store update` and `store rm` treat them as any other. Their declared
# permissions are answered yes; an answer given before is kept.
# Run again after a pull: everything is rebuilt and replaced.
#
# --light installs neither ptyrc-box nor ptyrc-js.wasm nor the apps, and
# removes the first two of an earlier install: the store's apps do not run.
#
#   scripts/install.sh              install
#   scripts/install.sh --light      install without the runner of store apps
#   scripts/install.sh --uninstall  remove what it installed
set -eu

cd "$(dirname "$0")/.."

say() { printf '%s\n' "$*"; }
die() { say "install: $*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || die "$1 missing: $2"; }

need uv "https://docs.astral.sh/uv/"
bin=$(uv tool dir --bin)
case "$bin" in
*/bin) share="${bin%/bin}/share/ptyrc" ;;
*) share="$bin" ;;
esac

if [ "${1:-}" = "--uninstall" ]; then
    uv tool uninstall ptyrc-apps 2>/dev/null || true
    rm -f "$bin/ptyrc" "$bin/ptyrc-box"
    rm -f "$share/ptyrc-js.wasm" "$share/ptyrc-js.NOTICES"
    # Where `cargo install` put it, before.
    if command -v cargo >/dev/null 2>&1; then
        cargo uninstall ptyrc-cli 2>/dev/null || true
    fi
    say "removed ptyrc, ptyrc-box, ptyrc-app and ptyrc-python from $bin"
    say "the store apps stay installed: ptyrc store rm ID removes one"
    exit 0
fi
light=
if [ "${1:-}" = "--light" ]; then
    light=yes
    shift
fi
[ $# -eq 0 ] || die "unknown argument: $1 (only --light, --uninstall)"

need cargo "https://rustup.rs"

if [ -n "$light" ]; then
    steps=3
    programs="ptyrc"
    packages="-p ptyrc-cli"
else
    steps=5
    programs="ptyrc ptyrc-box"
    packages="-p ptyrc-cli -p ptyrc-box"
fi

say "== 1/$steps $(echo "$programs" | sed 's/ /, /g'): cargo build --release"
# shellcheck disable=SC2086 # split on purpose
cargo build --release --locked $packages
built="${CARGO_TARGET_DIR:-target}/release"
mkdir -p "$bin"
for program in $programs; do
    [ -x "$built/$program" ] || die "$built/$program: not built"
    # A new file, then renamed: a running one keeps the old.
    cp "$built/$program" "$bin/.$program.new"
    chmod 755 "$bin/.$program.new"
    mv -f "$bin/.$program.new" "$bin/$program"
done

say "== 2/$steps ptyrc-app, ptyrc-python: uv tool install"
# --force --reinstall: rebuilt from this tree, the version unchanged.
uv tool install --quiet --force --reinstall --python ">=3.13" \
    --with ./python/ptyrc --with-executables-from ptyrc \
    ./plugins/client-apps/python

js=
missing=
if [ -n "$light" ]; then
    # Those of an earlier, full install.
    rm -f "$bin/ptyrc-box" "$share/ptyrc-js.wasm" "$share/ptyrc-js.NOTICES"
else
    say "== 3/$steps ptyrc-js.wasm, the interpreter of store apps: sdk/js/interp/build.sh"
    for tool in clang wasm-ld curl tar sha256sum patch; do
        command -v "$tool" >/dev/null 2>&1 || missing="$missing $tool"
    done
fi
if [ -n "$light" ]; then
    :
elif [ -n "$missing" ]; then
    say "skipped: missing$missing"
elif sdk/js/interp/build.sh >/dev/null; then
    mkdir -p "$share"
    cp sdk/js/interp/target/ptyrc-js.wasm "$share/.ptyrc-js.wasm.new"
    mv -f "$share/.ptyrc-js.wasm.new" "$share/ptyrc-js.wasm"
    cp sdk/js/interp/NOTICES "$share/ptyrc-js.NOTICES"
    js=yes
else
    say "failed: see above (clang and wasm-ld of LLVM 19 or later)"
fi

# The twelve preinstalled apps: `install::PREINSTALLED`, held to this
# line by a test (rust/ptyrc-cli/tests/store_apps.rs).
preinstalled="ask cat confetti fishes flock life note rain sand stars train window"
apps=
if [ -z "$light" ]; then
    say "== 4/$steps the preinstalled apps: ptyrc store preinstall"
    trees=
    for app in $preinstalled; do
        trees="$trees plugins/store-apps/$app"
    done
    # shellcheck disable=SC2086 # split on purpose
    if "$bin/ptyrc" store preinstall $trees; then
        apps=yes
    else
        say "failed: see above"
    fi
fi

say "== $steps/$steps check"
for program in $programs ptyrc-app ptyrc-python; do
    [ -x "$bin/$program" ] || die "$bin/$program: not installed"
done
say "installed in $bin:"
box=
[ -n "$light" ] || box=" ptyrc-box,"
say "  ptyrc ($("$bin/ptyrc" --version)),$box ptyrc-app, ptyrc-python"
if [ -n "$light" ]; then
    say "not installed: ptyrc-box, ptyrc-js.wasm; the apps of the store"
    say "  (\`ptyrc store add\`) will not run. Run again without --light for those."
elif [ -n "$js" ]; then
    say "installed in $share: ptyrc-js.wasm"
else
    say
    say "warning: ptyrc-js.wasm is not installed: the script apps of the"
    say "  store (\`ptyrc store add\`) will not run. Install clang and lld"
    say "  (LLVM 19 or later), then run this again. The rest works."
fi
if [ -z "$light" ] && [ -z "$apps" ]; then
    say
    say "warning: some preinstalled apps are not installed (above);"
    say "  ptyrc store ls lists those that are. Run this again once fixed."
fi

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
