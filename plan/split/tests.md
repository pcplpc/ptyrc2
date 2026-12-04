# Split: census of tests

Every test of this tree, marked by the repository it goes to. Counted
from the sources, 2026-12-04 (`#[test]`, `def test_`). The baseline
of phase 0 (pass, fail, time) is kept in `temp/`, not here.

Marks:

| mark | means |
|---|---|
| `ptyrc2` | goes to ptyrc2 |
| `confetti` | goes to confetti |
| `registry` | goes to confetti-registry |
| `both` | split, or one copy each; the row says which half goes where |
| `dropped` | leaves with what it tests: the Python twins (decision 4), the git registry (9), native apps (27) |

## `rust/ptyrc-cli/tests/`

26 test files, 162 tests; `common/mod.rs`, `catalog.json`, `tapes/`.

| file | lines | tests | mark | package | note |
|---|---|---|---|---|---|
| `driver.rs` | 855 | 15 | ptyrc2 | P3 | `bigtext` (`:530`, `:540`) stays |
| `tools.rs` | 619 | 9 | ptyrc2 | P3 | |
| `tapes.rs`, `tapes/` | 406 | 8 | ptyrc2 | P3 | tapes written by `scripts/record-tapes.sh` |
| `focus.rs` | 383 | 4 | ptyrc2 | P3 | hotkey by `$PTYRC_HOTKEY` |
| `close.rs` | 143 | 1 | ptyrc2 | P3 | |
| `hide.rs` | 141 | 1 | ptyrc2 | P3 | |
| `hotkey.rs` | 93 | 1 | ptyrc2 | P3 | add: no hotkey by default (32) |
| `store.rs` | 1060 | 18 | confetti | P1 | 5 tests on a `path` registry move to a canned index; 5 go or shrink (C1) |
| `hosted.rs` | 1280 | 9 | confetti | P1 | one `[[registry]] url` case dropped (C1) |
| `dev.rs` | 878 | 15 | confetti | P1 | |
| `devrust.rs` | 283 | 6 | confetti | P1 | |
| `cases.rs` | 283 | 4 | confetti | P1 | |
| `check.rs` | 94 | 1 | confetti | P1 | |
| `vet.rs` | 320 | 4 | confetti | P1 | |
| `storerust.rs` | 212 | 3 | confetti | P1 | |
| `store_apps.rs` | 524 | 6 | confetti | P1 | the harness of the 29 apps' cases |
| `storeapp.rs` | 2638 | 23 | confetti | P2 | `connect_as(.., token)` |
| `hostfn.rs` | 531 | 6 | confetti | P2 | |
| `popup.rs` | 377 | 5 | confetti | P2 | stand-in `ptyrc-app` |
| `deck.rs` | 183 | 1 | confetti | P2 | |
| `overlay.rs` | 189 | 1 | confetti | P2 | stand-in `ptyrc-app --catalog`: redone on a store app |
| `catalog.json` | 1 | - | confetti | P2 | fixture of `manage/menu/tests.rs`; printed by the twins, frozen after P6 |
| `errors.rs` | 476 | 8 | both | P3 | 7 ptyrc2; `widget_errors` loses `painting` (`:344`, `:366-373`); `manage_errors` (`:433`) follows plain `manage` (`--cmd`, bare `app.*`), its hint `start APP` changes |
| `manage.rs` | 531 | 3 | both | P3, P2 | `apps_are_started_paused_moved_restarted_stopped` (`:61`, `--cmd python3`) ptyrc2; `a_native_app_below_layout...` (`:367`), `a_native_app_raised_to_layout...` (`:463`): `declares`, `auth`: dropped (27), or redone on a store app in confetti |
| `app.rs` | 247 | 5 | both | P3, P2 | `python_found_and_session_wins_over_socket` (`:70`) ptyrc2; `run_with_apps_from_the_start` (`:93`) confetti (`--app` leaves `ptyrc run`, 32); `app_found_near_the_directory_then_in_path` (`:38`) and the two of `enrol` (`:173`, `:206`) dropped |
| `auto.rs` | 169 | 4 | both | P3, P2 | 3 ptyrc2; `an_app_keeps_the_session_chosen` (`:113`, stand-in `ptyrc-app`) confetti, or redone on `python` |
| `help.rs` | 63 | 1 | both | P0, P3 | walks every verb: one copy each |
| `common/mod.rs` | 215 | - | both | P0 | a copy each; `BIN` changed; ptyrc2's drops `PTYRC_STORE_APPS`, `PTYRC_NO_DEFAULT_REGISTRY` (`:49-50`) |

Totals: ptyrc2 7 files, 39 tests; confetti 14 files, 102 tests; both 5
files, 21 tests (13 ptyrc2, 2 confetti, 3 dropped, 2 dropped or
redone in confetti: `manage.rs` `:367`, `:463`; `help.rs` one copy
each), and `common/mod.rs`.

## Python

`pyproject.toml` `testpaths`: `python`, `plugins/client-apps/python`.
`registry-server` is outside it.

### `python/ptyrc/tests/`

13 files, 92 tests.

| file | lines | tests | mark | note |
|---|---|---|---|---|
| `conftest.py` | 108 | - | ptyrc2 | comment `:40` names `permissions.toml` |
| `test_draw.py` | 296 | 11 | ptyrc2 | `confetti`, `sparkle`, `shapes`, `bigtext`: all stay |
| `test_errors.py` | 70 | 4 | ptyrc2 | |
| `test_frames.py` | 131 | 6 | ptyrc2 | |
| `test_lifecycle.py` | 148 | 7 | ptyrc2 | |
| `test_screen.py` | 199 | 15 | ptyrc2 | |
| `test_shell.py` | 43 | 3 | ptyrc2 | |
| `test_tools.py` | 299 | 7 | ptyrc2 | |
| `test_ui.py` | 556 | 22 | ptyrc2 | |
| `test_widgets.py` | 110 | 6 | ptyrc2 | `:22` asserts the border `painting`: changes when `borders` leaves |
| `test_wire.py` | 99 | 3 | ptyrc2 | |
| `test_apps.py` | 162 | 3 | both | `test_app_lifecycle` (`:33`, bare table, `app_move`) ptyrc2; `test_a_child_presents_its_token` (`:92`), `test_a_no_in_the_file_is_denied` (`:136`) confetti, ported to Rust (P5) |
| `test_degrees.py` | 293 | 5 | confetti | ported to Rust (P5); reads `rust/ptyrc-rules/src/grants.rs` (`:19`) |

### `plugins/client-apps/python/tests/`

39 files, 520 tests. All leave with the twins (P6), but one ported.

| file | lines | tests | mark | note |
|---|---|---|---|---|
| `test_nozzle.py` | 240 | 5 | confetti | ported to Rust (P5): the driver side of `test_sand_bomb`, `test_sand_hover`; the three on `_cli.Nozzle` dropped |
| `test_reads.py` | 346 | 5 | dropped | each twin reads no more than it declares |
| `test_move.py` | 103 | 3 | dropped | `follow`, `Deck` on topic `move`; events given, no driver |
| `test_hover.py` | 163 | 3 | dropped | `Deck.on_hover`; the driver side is in `tools.rs` `hovers_go_to_a_listener...` |
| `test_interact.py` | 210 | 5 | dropped | `Deck.interact`; events given, no driver |
| `test_catalog.py` | 74 | 3 | dropped | `ptyrc-app --catalog`; source of `catalog.json` |
| `test_store_twins.py` | 17 | 1 | dropped | |
| `test_canvas.py` | 137 | 6 | dropped | `_canvas` |
| `conftest.py` | 154 | - | dropped | |
| the 30 app files | 12 718 | 489 | dropped | `test_apps` (69), `ask`, `bricks`, `bricks_look`, `cat_play`, `cat_soak`, `clock`, `fire`, `flock`, `gallery`, `git`, `globe`, `life`, `line`, `minimap`, `monitor`, `mouser`, `note`, `pace`, `pond`, `reef`, `shore`, `sky`, `snow`, `stars`, `strip`, `tank`, `timer`, `train`, `window` |

### `registry-server/`

Its own repository, ignored by this tree's git.

| file | lines | tests | mark | note |
|---|---|---|---|---|
| `test_server.py` | 1119 | 51 | registry | imports `server`, `builder` by bare name: run from its directory |

No Python test under `sdk/`, `scripts/` or `registry/`.

## Other Rust tests

Coarse: one line per crate. "src" counts tests inside `src/`.

| crate | src | `tests/` | mark | note |
|---|---|---|---|---|
| `ptyrc-vt` | 11 | 44 (`vt`, `repair`, `replay`, `throughput`) | ptyrc2 | |
| `ptyrc-core` | 245 | - | both | `zone.rs` (6) to `confetti-rules`; 239 ptyrc2 |
| `ptyrc-proto` | 15 | - | both | 13 ptyrc2; `a_token_is_of_its_socket` (`session.rs`), `a_token_is_presented_first` (`client.rs`) leave with the token (P4) |
| `ptyrc-server` | 143 | none | both | 90 ptyrc2. 52 confetti: `popup` 8, `permissions` 8, `storage` 6, `store` 5, `files` 5, `hostio` 4, `grants` 3, `driver/{hostfn 6, own 3, nozzle 2, heir 1}`, `apps.rs` `a_token_is_of_one_run_of_one_child`. Dropped: `apps.rs` `an_enrolled_process_is_bound_by_its_pid` |
| `ptyrc-cli` (src) | 58 | above | both | 7 ptyrc2: `replay` 2, `tools` 3, `manage/mod.rs` `a_log_reaches...`, `words_name_apps`. 50 confetti: `manage/menu` 25, `manage/ui` 5, `dev/cases` 4, `storeapp` 4, `favorites`, `overlay`, `catalog`, `tty` 2 each, `dev/app` 1, `manage/mod.rs` 3 on `ptyrc-app` argv (redone on manifests). Dropped: `a_native_app_hides_a_store_one` |
| `ptyrc-rules` | 33 | - | confetti | `confetti-rules` |
| `ptyrc-store` | 20 | 72 | confetti | C1: `index.rs` 5 of 6 go, `registry.rs` 2 rewritten; C3: `shipped.rs` (4) goes |
| `ptyrc-probe` | 0 | 35 | confetti | `git_repo.rs` holds the tree guards `tree_out_of_reach`, `tree_config_clean` |
| `ptyrc-box` | 46 | 77 (`hostile/` 24 over 27 `.wat`) | confetti | `headless.rs` 26 of the 46 (H2) |
| `plugins/tui-support/*` | 24 | 9 (`ranger` 8, `tmux` 1) | ptyrc2 | `ptyrc-presets` |
| `plugins/draw-ext/{shapes,bigtext}` | 7 | - | ptyrc2 | `ptyrc-draw` |
| `plugins/draw-ext/{sand,rain,snow,borders}` | 59 | - | confetti | `confetti-draw` |
| `sdk/rust/ptyrc-app` | 39 | - | confetti | |
| `sdk/rust/tests` | - | 9 | confetti | own workspace; outside `cargo test --workspace` |
| `plugins/store-apps/*` | 584 in 112 files | 403 cases (`.args`) in 29 trees; 30 `*tests.js` | confetti | run by `store_apps.rs`; Rust apps by `cargo test` there |
| `sdk/template/`, `sdk/js/examples/*` | - | `test.sh`, cases, `tests.js` | confetti | |
| `registry/ci/{check,merge}.sh` | - | - | dropped | the git registry (C1) |

## Scripts

| script | lines | mark | note |
|---|---|---|---|
| `e2e-frames.sh` | 585 | ptyrc2 | |
| `e2e-heat.sh` | 89 | ptyrc2 | |
| `e2e-tuis.sh` | 395 | ptyrc2 | |
| `e2e-render.sh` | 737 | both | ptyrc2 but two cases: `s_effects` (`:469-523`, `sand`) and the `sand`, `rain`, `snow` rows of `s_flicker` (`:648`, `:656`): confetti, or redone on `confetti`, `sparkle` |
| `e2e-tmux-attach.sh` | 250 | both | ptyrc2 but the `--app` cases (`:123-146`, `:222-235`: `clock`, `fishes`, `pgrep ptyrc-app`): `--app` leaves `ptyrc tmux attach` (32); confetti's, on store apps |
| `e2e-manage.sh` | 131 | confetti | needs `ptyrc-app` (`:26`); `permissions.toml` keys `native/NAME`: rewritten |
| `lib-e2e.sh` | 61 | both | sourced by `lib-demo.sh`: a copy each |
| `bench.sh` | 169 | ptyrc2 | effect `confetti` is core |
| `record-tapes.sh` | 136 | ptyrc2 | writes `rust/ptyrc-cli/tests/tapes/` |
| `click-sprite.py`, `grab-sprite.py`, `modal-shot.py` | 39, 47, 37 | ptyrc2 | pilot scripts, not tests; the first two to `examples/` |
| `demo-apps.sh`, `demo-frames.sh`, `lib-demo.sh` | 81, 100, 67 | confetti | demos, not tests |
| `install.sh` | 161 | both | not a test; one each (P6) |

## Against the plan

| plan | census |
|---|---|
| P1: nine test files | nine: `store`, `hosted`, `dev`, `devrust`, `cases`, `check`, `vet`, `storerust`, `store_apps` |
| P2: "their tests" | five and a fixture: `storeapp`, `hostfn`, `popup`, `deck`, `overlay`, `catalog.json`; with P1, the 14 of `architecture.md` |
| P3: seven plain files | seven: `driver`, `tools`, `tapes`, `focus`, `close`, `hide`, `hotkey` |
| P3: five that span | five: `errors`, `manage`, `app`, `auto`, `help`; and `common/mod.rs`, copied by P0 |
| review: `driver.rs` 12 tests | 15 |
| review: the confetti halves of `app.rs`, `manage.rs` move | after 27 and 32, of their 6 confetti-side tests one moves (`run_with_apps_from_the_start`), three are dropped (`app_found...`, the two of `enrol`), two are dropped unless redone on a store app (`manage.rs`) |
| P5: "remove `test_apps.py`" | its first test is plain and stays: remove two tests, not the file |
| P5: "degrees, token, nozzle" | the second test of `test_apps.py` is a `no` in `permissions.toml`, not the token; `test_nozzle.py` is under `plugins/client-apps`, removed by P6: P5 before P6 |
| `release.md`, `architecture.md`: `e2e-render` loses its `sand` case | two cases: `s_flicker` also draws `sand`, `rain`, `snow` |
| — | `borders` leaving breaks `errors.rs:344` and `test_widgets.py:22` (`painting`) on the ptyrc2 side |
| — | ptyrc2 keeps no test that runs `git`: the seven are confetti's, as are the tree guards of `AGENTS.md` (`ptyrc-probe/tests/git_repo.rs`) |
