# Testing

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

The test strategy and a map of every test location: Rust unit and
integration tests per crate, tapes and snapshots, Python tests, the
shell end-to-end checks, SDK and template cases, the store-app harness
and the twins. With the commands that run a narrow subset.

Sources: `plan/design.md` (Tests), `rust/*/tests/*.rs` module headers,
`rust/*/src/**/tests*.rs`, `pyproject.toml`,
`python/ptyrc/tests/conftest.py`,
`plugins/client-apps/python/tests/conftest.py`,
`rust/ptyrc-cli/tests/store_apps.rs`, `plugins/store-apps/README.md`,
`sdk/template/test.sh`, `scripts/*.sh`.

## Strategy

- Deterministic core: `ptyrc-vt` and `ptyrc-core` take time as an
  argument; frames, heat, scene and widgets are tested on simulated
  sequences of screens with chosen `now` values.
- Headless drivers: `ptyrc run --headless --size CxR` has no host; tests
  read the screen over the socket, or feed the host log to a `Vt` that
  stands for the host.
- Real hosts where it matters: tests on a pty (`tests/hotkey.rs`,
  `overlay.rs`, `tools.rs`), and shell scripts with tmux as the host
  terminal (`tmux capture-pane` is the verdict).
- Recorded sessions: tapes of real programs replayed against `.snap`
  snapshots; raw byte fixtures compared with what tmux showed.
- Apps: headless cases (`.args` -> `.txt`) for every store app and SDK
  example; Python apps run on headless sessions with a `--seed`.
- Timing tests are bounded by wall time and fail under load; they are
  either `#[ignore]` (measures) or need a quiet machine ([[conventions]]).

## Rust: per crate

`cargo test -p CRATE` runs a crate's unit and integration tests. Unit
tests sit in `#[cfg(test)]` modules or in `tests.rs` files declared from
the module.

| crate | unit tests | integration tests (`tests/`) |
|---|---|---|
| `ptyrc-vt` | 4 modules | `vt.rs` emulator feature by feature; `repair.rs` the repair property; `replay.rs` recorded output of real programs (`fixtures/{less,tmux,vim}.raw` vs `.txt`, what tmux showed, 60x16); `throughput.rs` (ignored measures) |
| `ptyrc-core` | `frames/tests.rs` (sessions as sequences of screens), `frames/tests_heat.rs`, `scene/tests.rs`, `widgets/tests.rs` (rooms vs brute force, ranking, modals, hidden owners, ...), plus inline modules | — |
| `ptyrc-proto` | 5 modules (framing, envelope, session, client on temp sockets) | — |
| `ptyrc-rules` | 4 modules | — |
| `ptyrc-server` | 26 modules; `screen_tests.rs` (headless engine end to end), `glyph_tests.rs`, `storage.rs`, `files.rs`, `permissions.rs`, ... | — |
| `ptyrc-probe` | — | `git_parse.rs`, `git_repo.rs` (real repositories; holds `tree_out_of_reach`, `tree_config_clean`), `system.rs` |
| `ptyrc-store` | 5 modules | `build.rs` (rustc builds, hostile sources), `fetch.rs`, `hosted.rs` (stub server on 127.0.0.1, curl and python3), `index.rs`, `install.rs`, `manifest.rs`, `registry.rs`, `shipped.rs`, `tar.rs`; helpers `common/mod.rs` |
| `ptyrc-box` | 10 modules | `abi.rs`, `cli.rs`, `live.rs` (ignored by default: needs the `ptyrc` binary), `profile.rs` (OS profile; each case re-runs the test binary), `protocol.rs` (`sdk/template/PROTOCOL.md` held to the rules tables), `script.rs` (interpreter), `ticks.rs`; `hostile/` (`main.rs` + 26 `.wat` guests: loops, floods, bad pointers, bad imports, memory growth) |
| `ptyrc-cli` | `manage/menu/tests.rs`, `manage/ui/tests.rs`, inline modules | see below |
| `ptyrc-tui-*` | inline modules | `ranger/tests/screens.rs` (`screens/*.ans`, ranger 1.9.4 80x16 captured with `ptyrc text --ansi`); `tmux/tests/compose.rs` (vim splits inside tmux) |
| `ptyrc-draw-*` | `src/tests.rs` (rain, sand, snow) or inline | — |

`ptyrc-cli/tests/` (each drives the built `ptyrc` binary,
`env!("CARGO_BIN_EXE_ptyrc")`; helpers in `common/mod.rs`):

| file | covers |
|---|---|
| `driver.rs` | end to end, headless and hosted in a pty |
| `errors.rs` | every CLI error: message, hint, exit status |
| `help.rs` | every help fits 80 columns |
| `auto.rs` | `-s auto` |
| `app.rs` | `ptyrc app`, `ptyrc python` finding their programs |
| `manage.rs`, `overlay.rs` | `ptyrc manage` verbs; the menu by the hotkey on a host pty |
| `hotkey.rs`, `focus.rs`, `close.rs`, `hide.rs`, `popup.rs` | hotkey, widget focus, close key, hide key, permission pop-up |
| `tools.rs` | grab, click, host mouse, shot, attach on a pty |
| `tapes.rs` | record, replay, and `tapes/{htop,less,ranger,tmux,vim}.tape` held to their `.snap` |
| `hostfn.rs` | host functions through a session |
| `check.rs`, `cases.rs`, `dev.rs`, `devrust.rs`, `vet.rs` | `ptyrc dev check`, `dev test --cases`, `dev new/test/run`, Rust app builds, `dev vet` exit contract |
| `store.rs`, `storeapp.rs`, `storerust.rs`, `hosted.rs`, `deck.rs` | store against local bare repositories, a store app end to end (script and Rust), a stubbed registry server, the JS deck |
| `store_apps.rs` | the harness of all shipped store apps (below) |
| `catalog.json` | data for the catalog tests |

Narrow runs:

```sh
cargo test -p ptyrc-core                          # one crate
cargo test -p ptyrc-core widgets::                # tests whose path matches
cargo test -p ptyrc-cli --test errors             # one integration file
cargo test -p ptyrc-cli --test tapes vim          # one test by name filter
cargo test -p ptyrc-vt --release --test throughput -- --ignored --nocapture
cargo test -p ptyrc-cli screens -- --ignored --nocapture   # print manager screens
cargo test -p ptyrc-draw-sand show -- --ignored --nocapture
```

Ignored tests are measures or printers: `ptyrc-vt/tests/throughput.rs`,
`ptyrc-box/tests/live.rs` (needs a binary), `ptyrc-box/tests/script.rs`
(one measure), `ptyrc-core` timing tests (`scene/tests.rs`,
`frames/tests_heat.rs`, `widgets/tests.rs`), `ptyrc-server/src/screen_tests.rs`
(release measures), the `show`/`bench` tests of `rain`, `sand`, `snow`,
`ptyrc-store/tests/build.rs` (run from another test with `PTYRC_RUSTC`
set), and the screen printers of `manage/menu/tests.rs`.

Skips: script-app tests pass with a note when
`sdk/js/interp/target/ptyrc-js.wasm` is missing, unless
`PTYRC_REQUIRE_JS=1`; Rust-app tests skip without `rustc` and its
`wasm32-unknown-unknown` target, unless `PTYRC_REQUIRE_RUSTC=1`
([[build-test-lint]]).

## Tapes and snapshots

- `rust/ptyrc-cli/tests/tapes/NAME.tape`: a headless session recorded
  with keys every 2.5 s (JSON lines, `record.rs` format).
- `NAME.snap`: snapshots taken 0.1 s before each key and 2.5 s after the
  last; `tests/tapes.rs` replays the tape and compares frames.
- Written by `scripts/record-tapes.sh [NAME...]` (record again) or
  `--snap [NAME...]` (keep tapes, rewrite snapshots). Read the diff of a
  `.snap` before committing it. Tapes contain no user name, host name or
  `/home` path (`scrub`).
- `ptyrc replay FILE --check SNAPS` is the same comparison from the CLI
  ([[tapes-hands]]).

## Python

- `uv run pytest` from the root: `testpaths = ["python",
  "plugins/client-apps/python"]`; options `-p no:cacheprovider
  --import-mode=importlib --strict-markers -n auto --dist worksteal`
  (pytest-xdist).
- `python/ptyrc/tests/`: `test_wire.py`, `test_lifecycle.py`,
  `test_screen.py`, `test_frames.py`, `test_draw.py`, `test_widgets.py`,
  `test_ui.py`, `test_tools.py`, `test_shell.py`, `test_apps.py`,
  `test_errors.py`, `test_degrees.py`; helpers `tests_support.py`
  (`until`).
- `plugins/client-apps/python/tests/`: one `test_<app>.py` per client
  app, plus `test_catalog.py`, `test_reads.py` (what each app reads),
  `test_store_twins.py` (each app has a store tree), `test_nozzle.py`,
  `test_hover.py`, `test_move.py`, `test_ask.py`.
- Fixtures (`conftest.py`): build `target/debug/ptyrc` with `cargo build
  -q -p ptyrc-cli` if missing; export `PTYRC_BIN`; private
  `XDG_RUNTIME_DIR` and `XDG_CONFIG_HOME` in temp dirs (sockets and
  `permissions.toml` away from the user's); unset `PTYRC_SESSION`,
  `PTYRC_SOCKET`; `spawn(argv, size=(80, 24))` gives a `Pilot` on a
  headless driver.
- Session time runs at 5x real time (`PTYRC_CLOCK_RATE=5`, set by both
  conftests); `@pytest.mark.realtime` sets rate 1 for a test;
  `PTYRC_CLOCK_RATE=1 uv run pytest` runs everything at real time.
- Narrow: `uv run pytest -n0 python/ptyrc/tests/test_frames.py -k scroll`
  (`-n0`: one process).

## Shell end-to-end checks

In `scripts/`, each running the driver inside a detached tmux that
stands for the host; output `PASS`/`FAIL`/`SKIP` per check (plus
`KNOWN`/`FIXED` in `e2e-tuis.sh`), exit 1 on failure. Each takes
scenario names to narrow:

| script | scenarios |
|---|---|
| `e2e-frames.sh` | `vim vim-nu vim-nowrap vim-splits tmux shell pager pages pages-status pages-share man more agent monitor monitor-generic monitor-slow resize` |
| `e2e-tuis.sh` | `htop less man tmux ranger nested glances opencode` |
| `e2e-render.sh` | `vim shell tmux resize exit client cursor effects flicker colors` (functions `s_*`) |
| `e2e-heat.sh` | `shell vim monitor` |
| `e2e-tmux-attach.sh` | `swap apps leave typed fallback outside restart` |
| `e2e-manage.sh` | none; `--show` prints screens |

`demo-apps.sh --check` and `demo-frames.sh --check` are self-tests of
the demos. Detail: [[scripts]].

## Apps: cases, unit tests, harness

- **Case**: `tests/NAME.args` (words for `ptyrc dev test`: size, times,
  keys, events, options; `#` comments) run headless, its report compared
  with `tests/NAME.txt`; a `.screen` file is a screen given as input.
  `ptyrc dev test DIR --cases [NAME...] [--bless]` ([[app-template]],
  [[cli-dev]]).
- **Unit tests**: `tests.js` run by `ptyrc dev test DIR --unit`; a Rust
  app's own `cargo test`.
- `sdk/template/test.sh` (copied into every new app) and
  `sdk/{js,rust}/examples/*/test.sh`: cases, then unit tests; `--update`
  or `PTYRC_BLESS=1` blesses; `$PTYRC` names the binary.
- `sdk/rust/tests/` (own workspace): the Rust examples built as the
  store builds them and run headless (`clockface.rs`, `confetti.rs`),
  host functions and `sprite()` of both SDKs (`host.rs`, `sprite.rs`).
  Run with `(cd sdk/rust/tests && cargo test)`.
- **Store-app harness**: `cargo test -p ptyrc-cli --test store_apps`.
  Per tree of `plugins/store-apps/`: `dev check`; `dev vet`; id equals
  directory; `LICENSE.txt` equals the repository's; each `random` draw
  read by its options; cases; `--unit` when `tests.js` exists; a Rust
  app's `cargo test`; each copy of `_shared/js/` and `_shared/rust/`
  byte-identical. `_shared/js/*.tests.js` run once; `_shared/rust/`
  unit tests once, natively. `PTYRC_STORE_APP=NAME` one tree;
  `PTYRC_BLESS=1` rewrite cases; `PTYRC_SYNC=1` rewrite `_shared`
  copies. [[store-apps]]
- **Twins**: a store app ported from a Python client app keeps that app
  as its twin. `twin.js` (or `src/twin.json`, `src/world.txt`) holds
  hashes or states of the twin's scenes, generated by
  `plan/sessions/22112026-01-migration/<family>/twin.py`; the app's unit
  tests compare against them. `plugins/client-apps/python/tests/test_store_twins.py`
  checks every Python app has a store tree (plus `tank`). The twins are
  not to be edited or removed (owner's decision pending, see
  [[plan-documents]]).
- `ptyrc dev test --timing`: wall time of ticks and events against the
  manifest's `tick-ms`; run alone on a quiet machine, never in a case.

## Divergences

- `plan/design.md`, Tests, names `scripts/e2e-tmux.sh`; no such script
  exists. Its role is covered by `scripts/e2e-render.sh` and the other
  e2e scripts.

## See also

- [[build-test-lint]] — commands, environment, the full check
- [[scripts]] — the e2e and recording scripts in detail
- [[tapes-hands]] — tape format and replay
- [[app-template]] — cases and `test.sh`
- [[store-apps]] — the shipped apps and their harness
