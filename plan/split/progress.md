# Split: progress

State at the end of the session of 2026-12-04. For the manager who
continues. Where this file and the plan differ on what is done, this
file holds.

Not split. One repository, one workspace, phase 1 of 8
(`migration.md`). `main` is at `c43bf9a`, 36 commits after the plan.

## Done, on main

| package | commits | note |
|---|---|---|
| G0 | 83dbae7, 8d913ee, 127c819 | baseline in `temp/split/baseline/SUMMARY.md`; census in `tests.md` |
| S0 | 243426b, 63d0d8a, 8678d90 | `ptyrc_core::NOWHERE`, `ptyrc_proto::METHODS`, `ptyrc_server::named_keys` |
| S1 | b4523d7 | `Layer`, `Lx`, toy layers in `rust/ptyrc-server/tests/layer.rs` |
| S2 | b7295fa | `src/confetti/{mod,identity,check}.rs` |
| S3 | dc5694e | `src/confetti/{own,cut}.rs`; `lower.rs` gone |
| C1 | fdc2ec7 (part), 3c142ca | git registry retired |
| C2 | 7e4a913 | `ptyrc_store::manifest::MANIFEST`, `ptyrc_store::build::IMPORT` |
| C3 | a895f87, cffb255 | tier `shipped` gone; `ptyrc store preinstall`; `install.sh` step 4 |
| P0 | 591e405, 14f12fd | `ptyrc-cli` a library; `rust/confetti-cli`, bin `confetti` |
| R3 | ec64698 .. c43bf9a (14) | `ptyrc-core` cut to size |
| owner, 2026-12-04 | f409e38, 42e22f8 | presets `ranger` and opencode (opentui panel) dropped: five presets remain |
| owner, 2026-12-04 | b831f18 | `tank`: `rows()` made cheap, test split; pushed to the store |

Pushed to the store: `train` (7ebbc9933558), `tank` (191608f8a099).

`243426b` to `3c142ca` do not build alone: two commits took in
another agent's staged deletions.

## Open: G2

S3's verdict: the trait is proven, with reservations. The
verification below passed and supports go. The owner has not said go.
No seam package starts before that.

- 17 hooks (no `on_keys` yet), 23 `Lx` calls. To add in S5: `on_keys`,
  `modal`, `can_ask`, `spawn`, `restart`.
- Bridges on `Lx`: `auth`, `identity` (S5), `start` (S5, S7).
- `confetti/cut.rs` copies the host-method list (`is_host`): S4.
- `asks::reply` skips `after`: a held `app.*` of a narrowed app keeps
  its cut entry until the connection closes: S5.
- `grants.rs` still re-exports `confetti::identity::Identity`: gone by
  S8.
- Not pure moves in S3: heir `rehome` picks sprites by owner from
  `draw.list`; a hover leave is tracked per connection (one extra leave
  possible after a pause mid-hover); `unscrolled` no longer limits
  origins at completion.

## Verification of main: passed

Run on 2026-12-04 at `c43bf9a` (S3, P0, R3 and the preset removal
together), by `temp/split/checks/g2/run.sh`, no agent running. Raw
result: `temp/split/checks/g2/summary.txt`.

- Rust: 1026 pass, 3 fail, 23 ignored, load falling from 15. The three
  (`ptyrc-box` `hostile`, `ptyrc-cli` `deck` and `dev examples`) are
  known timing tests; each passed rerun alone at load 4 to 9.
- Python: 1177 pass.
- e2e: frames 102, heat 10, render 10, tmux-attach 48, manage 27,
  tuis 60; all pass.
- Bench, engine, the pre-seam binary (`temp/split/bench-old/ptyrc`)
  against the new, alternating, five rounds, load 3 to 18. Median of
  the five: key latency 381 µs before, 374 µs after; throughput 35.4
  MiB/s before, 53.6 after. No regression. The load was not low: the
  absolute numbers are noisy, the comparison holds.

This is the bench phase 1 asks for. On a new machine, run `run.sh`
again first.

## Open: for the owner

1. G2: go or stop.
2. The survey of removals (its table is in the session, not in a
   file). Recommended now, before S4: the `git` app and the git probe;
   the `monitor` app and the system probe (with it the crate
   `ptyrc-probe`); the `pace` app with `storage` and `keys-read`; the
   five permissions no app declares (`layout`, `screen-wide`, `clicks`,
   `limit-memory`, `limit-time`); the preset `glances`;
   `scripts/modal-shot.py` and the unused `regex` of agent-tui. To
   decide before S5: the run-time pop-up, or a refusal with a hint. At
   the cut: `ptyrc tmux attach/detach/restart`, the SDK examples but
   one each, `tank` and `globe`.
3. Whether 42e22f8 (the opentui panel) stays removed.
4. G1: the empty repositories `pcplpc/confetti` and
   `pcplpc/confetti-registry`. Needed at the cut only.

## Owed

- `plan/split/{README,architecture,naming,tests}.md` still say six
  presets; amend with the owner's answers to 2.
- `ptyrc-core`: `classify` (217 lines, `frames/ext/observe.rs`) and the
  test `kept_compose_equals_whole` (221 lines) are over the limit.
- Stale comments on shipped apps: `ptyrc-server/src/grants.rs:16`,
  `store.rs:232` (S5). `ptyrc-server/src/store.rs:18` keeps its own
  `MANIFEST`.
- `PTYRC_REQUIRE_STORE=1` is not set by `just check`.
- R0 (`scripts/release-check.sh`) was not done with G0.
- About 20 messages of `ptyrc-cli` say "ptyrc" under `confetti` (P3).

## Next

After G2: S4, then S5, S6, S7, S8, one writer in `rust/ptyrc-server`.
Beside it: C4 (after S3; the gate test is in `confetti/check.rs`), R1,
N1. P1 to P6 wait for S8.

## How the work was run

- The machine: 14 GB of memory, 16 cores, shared with other projects.
  Load between 2 and 220. Three agents at once ran it out of memory:
  two at most. The disk had 41 GB free at the end.
- Timing tests fail under load, each seen to pass alone:
  `ptyrc-cli` `dev examples`, `store_apps every_tree`,
  `storeapp a_store_app_from_a_repository_to_the_screen`,
  `focus keys_typed_as_on_the_host`, `deck a_deck_app_in_a_session`;
  `ptyrc-box` `timing_fails_a_slow_tick`, `hostile`; pytest `stars`,
  `test_sand_bomb`. The `pace` app's `test_twin_*` run near the 10 s
  bound.
- The owner's tmux server breaks the e2e: run them with
  `env -u TMUX TMUX_TMPDIR=$PWD/temp/split/tmux scripts/e2e-X.sh`.
- `bench.sh` takes the binary by `PTYRC_BIN`. Compare old and new
  alternating, at low load; one run proves nothing.
- The seam agent works in the main tree. A side package works in a
  detached worktree with its own `target/`
  (`CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0`), and the manager
  cherry-picks its commits and commits `Cargo.lock`. Two worktrees
  exist: `temp/split/wt-c3` (37d4f99), `temp/split/wt-b` (fc5821b);
  both are merged, either may be moved to `main` and used again. A
  fresh worktree needs `sdk/js/interp/target/ptyrc-js.wasm` copied from
  the main tree.
- In the shared tree an agent stages at the moment of commit only, and
  reads `git diff --cached --name-only` as a separate command before
  it commits.
- An agent near 250k tokens is not resumed: a fresh one finishes from
  its hand-back. Paused hand-backs: `temp/split/handback/`.
