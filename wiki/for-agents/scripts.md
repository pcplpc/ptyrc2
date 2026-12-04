# Scripts

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

Every file of `scripts/`: install, demos, end-to-end checks, the
benchmark, tape recording, and three small Python pilots. What each
does, its arguments, the binary it runs and what it needs.

Sources: `scripts/*`, `justfile`, `plan/design.md` (Tests).

## Summary

| script | kind | arguments | binary default |
|---|---|---|---|
| `install.sh` | install | `[--light \| --uninstall]` | builds release |
| `lib-e2e.sh` | library (source it) | — | `$PTYRC_BIN`, else `target/debug/ptyrc` |
| `lib-demo.sh` | library (source it) | — | via `lib-e2e.sh` |
| `e2e-frames.sh` | e2e | `[SCENARIO...]` | via `lib-e2e.sh` |
| `e2e-tuis.sh` | e2e | `[APP...]` | via `lib-e2e.sh` |
| `e2e-heat.sh` | e2e | `[SCENARIO...]` | via `lib-e2e.sh` |
| `e2e-render.sh` | e2e | `[SCENARIO...]` | `$PTYRC_BIN`, else `target/release/ptyrc`, else `target/debug/ptyrc` |
| `e2e-tmux-attach.sh` | e2e | `[SCENARIO...]` | `$PTYRC_BIN`, else `target/debug/ptyrc` |
| `e2e-manage.sh` | e2e | `[--show]` | `$PTYRC_BIN`, else `target/debug/ptyrc` |
| `demo-apps.sh` | demo | `[snake \| bricks \| snow] [--check]` | via `lib-demo.sh` |
| `demo-frames.sh` | demo | `[--check]` | via `lib-demo.sh` |
| `bench.sh` | benchmark | `[MEGABYTES]` (default 50); `BENCH_ONLY` | `$PTYRC_BIN`, else `target/release/ptyrc` |
| `record-tapes.sh` | fixtures | `[--snap] [NAME...]` | `$PTYRC_BIN`, else `target/debug/ptyrc` |
| `click-sprite.py` | example pilot | — | session discovery (`Pilot(None)`: `PTYRC_SESSION`, tmux, the only one) |
| `grab-sprite.py` | example pilot | — | same |
| `modal-shot.py` | example pilot | — | spawns its own headless driver |

All shell scripts `cd` to the repository root first. Scratch output goes
under `temp/` (e.g. `temp/e2e-render.<pid>`, `temp/bench.<pid>`) or a
`mktemp -d` directory. None writes outside the repository except tmux
sessions and sockets, which they kill on exit.

## install.sh

POSIX `sh`. Installs into `uv tool dir --bin` (`~/.local/bin` by
default); `share` is `<bin>/../share/ptyrc` when `<bin>` ends in `/bin`,
else `<bin>` itself.

1. `cargo build --release --locked -p ptyrc-cli -p ptyrc-box`; each
   program copied to `<bin>/.<name>.new`, mode 755, renamed over the old
   (a running copy keeps the old inode).
2. `uv tool install --quiet --force --reinstall --python ">=3.13" --with
   ./python/ptyrc --with-executables-from ptyrc
   ./plugins/client-apps/python`: installs `ptyrc-app` and
   `ptyrc-python`.
3. `sdk/js/interp/build.sh`, then `ptyrc-js.wasm` and
   `ptyrc-js.NOTICES` into `share`. Skipped with a warning when any of
   `clang wasm-ld curl tar sha256sum patch` is missing: script store apps
   then do not run.
4. Checks every program exists; prints the version; warns about an older
   `cargo install` copy in `~/.cargo/bin` and about `PATH`.

`--light`: builds only `ptyrc-cli`, skips step 3, and removes an earlier
`ptyrc-box` and interpreter (store apps then do not run).
`--uninstall`: `uv tool uninstall ptyrc-apps`, removes `ptyrc`,
`ptyrc-box` and the interpreter files, and `cargo uninstall ptyrc-cli`
if cargo exists. Any other argument: error.

`just install [--light]` and `just uninstall` call it.

## lib-e2e.sh

Bash helpers; the driver runs inside a detached tmux session that stands
for the host terminal.

| helper | does |
|---|---|
| `e2e_start TAG COLSxROWS CMD...` | `tmux new-session -d -s ptyrc-<tag>-<pid> -x C -y R "ptyrc run --name <tag>-<pid> $E2E_RUN_ARGS -- CMD"`; waits until `ptyrc -s NAME cursor` answers; sets `E2E_HOST`, `E2E_NAME` |
| `e2e_host [-e]` | `tmux capture-pane -p` of the host (`-e`: with escapes) |
| `e2e_keys KEY...`, `e2e_send TEXT` | `ptyrc keys`, `ptyrc send` on the session |
| `e2e_wait ARGS...` | `ptyrc wait` on the session |
| `e2e_p VERB ARGS...` | any client verb with `-s $E2E_NAME` |
| `e2e_stop` | kill the current host session |

Every session started is killed on exit. `E2E_RUN_ARGS` passes words to
`ptyrc run` (`E2E_RUN_ARGS=--no-presets`).

## lib-demo.sh

Sources `lib-e2e.sh`. Adds `demo_app NAME ARGS...` (start a client app),
`demo_stop_apps`, `demo_json VERB... EXPR` (a Python expression over a
verb's JSON, bound to `d`), `demo_until SECONDS CMD...`, `demo_ok TEXT
CMD...` (one self-test line), `demo_show` (attach the terminal until the
demo ends).

## End-to-end checks

Each prints `PASS`, `FAIL` or `SKIP` per check and exits 1 when a check
failed; a scenario whose program is missing is skipped; no tmux: skip
all.

- `e2e-frames.sh` — frames against real programs (vim, tmux, a shell,
  pagers, man, more, a stand-in agent TUI, monitors, resize). Scenarios:
  `vim vim-nu vim-nowrap vim-splits tmux shell pager pages pages-status
  pages-share man more agent monitor monitor-generic monitor-slow
  resize`. [[frames]]
- `e2e-tuis.sh` — real TUIs: per app, the screen read equals what the
  host shows, frames settle and do not flap, a sprite appears and leaves
  nothing, the exit is clean. Apps: `htop less man tmux ranger nested
  glances opencode` (`nested`: htop and ranger in tmux panes; opencode is
  opened, typed in and closed, nothing submitted). Extra verdicts:
  `KNOWN` (defect recorded in `plan/ideas.md`, "Real TUIs"), `FIXED`.
  [[tui-support]]
- `e2e-render.sh` — what tmux shows is compared, text and styles, with
  the driver's model of the host and with the app screen plus sprites.
  Scenarios `vim shell tmux resize exit client cursor effects flicker
  colors` (functions `s_<name>`); work dir `temp/e2e-render.<pid>`.
  [[rendering-repair]]
- `e2e-heat.sh` — heat classes and idle on `shell vim monitor`.
  [[heatmap]]
- `e2e-tmux-attach.sh` — `ptyrc tmux attach`, `detach`, `restart` on two
  private tmux servers (`host` for the terminal; a client of `in` runs in
  its pane and is swapped). Scenarios `swap apps leave typed fallback
  outside restart`. [[tmux]]
- `e2e-manage.sh [--show]` — the `ptyrc manage` menu under `ptyrc tmux
  attach`: ctrl+t twice, a start, the frames, a live move, a pause, the
  way out, with the real `ptyrc-app`; `--show` prints the screens.
  [[manage]]

## Demos

- `demo-apps.sh` — client apps on a scrolling vim buffer: a flower next
  to its word, fishes, a clock, a cat, marks, rain, confetti. Variants:
  `snake` (instead of fishes), `bricks`, `snow` (instead of rain and
  fishes). Interactive: scroll with `^E ^Y ^D ^U`, `:q` ends.
  `--check`: detached self-test.
- `demo-frames.sh` — dynamic frames over tmux: window 0 vim (fishes), a
  noisy pane (clock), an idle shell (sand after 10 s still); window 1
  two vim splits; window 2 (with ranger) ranger beside a shell with a mark
  that follows a row. `^B n` switches windows, `^B d` ends. `--check`:
  detached self-test.

## bench.sh

Cost of the driver: throughput of a flood and key-echo latency at
120x40, for no driver, `--transparent`, the screen engine, the engine
with `--no-presets`, and the engine with sprites. Then one
`Frames::update` at 200x60 (`cargo test --release -q -p ptyrc-core
cost_200x60 -- --ignored --nocapture`: scan, heat, update, tick, best of
five). `BENCH_ONLY=latency` skips the flood; `BENCH_ONLY=frames` runs
only the update. Needs `cargo build --release -p ptyrc-cli`. Run on a
quiet machine, under `flock temp/timing.lock` ([[conventions]]).

## record-tapes.sh

Records `rust/ptyrc-cli/tests/tapes/NAME.tape` and its `NAME.snap` for
`less tmux vim htop ranger` (all when none named; a missing program is
skipped). Each tape: `ptyrc run --headless --size ... --record FILE
--record-input` in a clean environment (`env -i`, `HOME` a temp dir,
`TERM=xterm-256color`), keys sent with `ptyrc keys` every 2.5 s.
Snapshots 0.1 s before each key and 2.5 s after the last. `scrub`
replaces the user and host names by words of the same length.
`--snap [NAME...]` keeps the tapes and rewrites the snapshots. Read the
`.snap` diff before committing. [[testing]], [[tapes-hands]]

## Python pilots

Run while a driver runs (`ptyrc run -- vim FILE` in another terminal),
with `uv run` or `PYTHONPATH` giving `ptyrc`:

- `click-sprite.py` — a sprite that counts the clicks it gets; listening
  to `mouse` makes the driver ask the host for mouse reports; a right
  click ends.
- `grab-sprite.py` — `input.grab` of the four arrows; each press moves a
  sprite in frame cells of the pane holding the cursor; `ctrl+t` gives
  the arrows back and ends.
- `modal-shot.py` — spawns a headless 80x24 driver, fills the screen,
  shows a modal `alert` widget (`pilot.widget("manage", sizes,
  modal=True, border="alert", prefer="center", fill=1.0)`) and prints
  what the host shows. Has no shebang.

See [[python-pilot]] for the API they use.

## See also

- [[testing]] — where these checks sit among the other tests
- [[build-test-lint]] — the commands and environment variables
- [[tmux]] — the verbs `e2e-tmux-attach.sh` exercises
