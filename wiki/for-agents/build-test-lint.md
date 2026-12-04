# Build, test, lint

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

The toolchain, the commands that build, test, lint and format the
project, the Cargo profiles, the environment variables that steer
builds and tests, and the full check a session runs at its end.

Sources: `justfile`, `Cargo.toml`, `.cargo/config.toml`,
`pyproject.toml`, `scripts/install.sh`, `sdk/js/interp/build.sh`,
`rust/ptyrc-store/src/build.rs`, `rust/ptyrc-box/src/script.rs`,
`plan/sessions/22112026-01-migration/full.sh`, `AGENTS.md`, `README.md`.

## Toolchain

| tool | needed for | notes |
|---|---|---|
| Rust (cargo, rustc) | everything Rust | edition 2024: Rust 1.85 or later (`sdk/rust/ptyrc-app` declares `rust-version = "1.85"`); no `rust-toolchain` file |
| `uv` | Python workspace, install | Python >= 3.13 |
| `just` | optional recipe runner | `justfile` |
| `clang`, `wasm-ld` (LLVM 19+), `curl`, `tar`, `sha256sum`, `patch` | the script interpreter `ptyrc-js.wasm` | `sdk/js/interp/build.sh`; uses `#embed`; fetches QuickJS-ng and wasi pieces into `sdk/js/interp/target/cache/`, checked by SHA-256 |
| `rustc` with target `wasm32-unknown-unknown` | Rust store apps | `ptyrc_store::build::TARGET`; `PTYRC_RUSTC` names another `rustc` |
| `tmux` | e2e scripts, tmux tests | scripts skip when absent |
| `vim`, `less`, `htop`, `ranger`, `glances`, `man`, `opencode` | e2e scripts, tape recording | each scenario skips when its program is absent |
| `git` | store fetch, probes, their tests | — |

## Commands

| goal | command | `just` |
|---|---|---|
| list recipes | — | `just` |
| check cargo and uv exist | — | `just check` |
| build release binary and venv | `cargo build --release && uv sync` | `just build` |
| run from source | `./target/release/ptyrc run CMD` | `just run CMD` |
| all tests | `cargo test --workspace && uv run pytest` | `just test` |
| lint | `cargo clippy --workspace --all-targets; cargo fmt --check; uv run ruff check; uv run ruff format --check` | `just lint` |
| format | `cargo fmt; uv run ruff format` | `just fmt` |
| install | `scripts/install.sh [--light]` | `just install [--light]` |
| uninstall | `scripts/install.sh --uninstall` | `just uninstall` |
| script interpreter | `sdk/js/interp/build.sh` -> `sdk/js/interp/target/ptyrc-js.wasm` | — |
| one crate | `cargo build -p ptyrc-server`, `cargo test -p ptyrc-core` | — |
| binaries only | `cargo build --release -p ptyrc-cli -p ptyrc-box` | — |

In a tree shared with other agents: build and test with `-p CRATE`,
format only your files (`rustfmt --edition 2024 FILE`), and do not run
the workspace-wide commands until a final check ([[conventions]]).

Outside the root workspace (own `Cargo.lock`, run from their directory):

```sh
(cd sdk/rust/ptyrc-app && cargo test)
(cd sdk/rust/tests && cargo test)       # Rust guests built and run headless
sh sdk/js/examples/NAME/test.sh         # an example's cases (needs `ptyrc` on PATH or $PTYRC)
sh sdk/rust/examples/NAME/test.sh
(cd plugins/store-apps/NAME && cargo test)   # a Rust store app's unit tests
```

Selection inside a run: [[testing]].

## Profiles

| profile | settings |
|---|---|
| `release` | `opt-level = 3`, `lto = "thin"` |
| `dev`, package `cranelift-codegen` | `opt-level = 3`: cranelift compiles the script interpreter at each start of a script app; 20 s in a plain debug build |

Which binary the tools use:

- e2e and demo scripts: `$PTYRC_BIN`, else `target/release/ptyrc`, else
  `target/debug/ptyrc` (per script; see [[scripts]]).
- Python tests: `target/debug/ptyrc`, built by the conftest with
  `cargo build -q -p ptyrc-cli` when missing; exported as `PTYRC_BIN`.
- Rust integration tests: `env!("CARGO_BIN_EXE_ptyrc")`.
- The driver finds `ptyrc-box` via `$PTYRC_BOX`, beside itself, then
  `PATH`; `ptyrc-box` finds `ptyrc-js.wasm` via `$PTYRC_JS`, beside
  itself, `../share/ptyrc/`, then `sdk/js/interp/target/` of the
  checkout.
- `scripts/bench.sh` needs a release build.

## Install

`scripts/install.sh` (also `just install`), in four steps: `cargo build
--release --locked -p ptyrc-cli -p ptyrc-box`, copied into `uv tool dir
--bin` (default `~/.local/bin`) by rename; `uv tool install --force
--reinstall` of `plugins/client-apps/python` with `python/ptyrc`
(`ptyrc-app`, `ptyrc-python`); `sdk/js/interp/build.sh` and copy of
`ptyrc-js.wasm` and `ptyrc-js.NOTICES` into `<bin>/../share/ptyrc/`;
a check that each program exists. `--light`: no `ptyrc-box`, no
interpreter (and removes earlier ones). `--uninstall`: removes them.
Detail: [[scripts]].

## Environment variables

Builds and tests:

| variable | read by | effect |
|---|---|---|
| `GIT_CEILING_DIRECTORIES` | git, set by `.cargo/config.toml` | `target` (relative): git under `target/` stops there |
| `CARGO_TARGET_DIR` | cargo, `install.sh` | other build directory |
| `PTYRC_BIN` | scripts, Python tests | the `ptyrc` binary to run |
| `PTYRC_BOX` | driver (`store.rs`), `dev` verbs, `tests/store_apps.rs` | the runner binary |
| `PTYRC_JS` | `ptyrc-box` (`script.rs`) | path of `ptyrc-js.wasm` |
| `PTYRC_RUSTC` | `ptyrc-store` (`build.rs`) | the `rustc` used to build Rust apps |
| `PTYRC_REQUIRE_JS=1` | script-app tests (`ptyrc-box`, `ptyrc-cli`, `sdk/rust/tests`) | fail instead of skip when the interpreter is missing |
| `PTYRC_REQUIRE_RUSTC=1` | Rust-app tests (`ptyrc-store`, `store_apps`) | fail instead of skip when `rustc` or its wasm target is missing |
| `PTYRC_BLESS=1` | `tests/store_apps.rs`, `sdk/template/test.sh` | rewrite each `CASE.txt` from the run |
| `PTYRC_SYNC=1` | `tests/store_apps.rs` | rewrite each app's copies of `_shared/` |
| `PTYRC_STORE_APP=NAME` | `tests/store_apps.rs` | run one tree only |
| `PTYRC_SPEED_SLACK` | `ptyrc-box/tests/live.rs` | factor on the speed bound, for a loaded machine |
| `PTYRC_PROFILE_CASE` | `ptyrc-box/tests/profile.rs` | internal: the test binary re-run on one case |
| `PTYRC_TEST_GIT_ROOT` | `ptyrc-cli` (`store.rs`) | https origins map to local repositories under it |
| `PTYRC_TEST_DEFAULT_REGISTRY` | `ptyrc-store`, debug builds | URL replacing the default registry |
| `PTYRC_NO_DEFAULT_REGISTRY` | `ptyrc-store` | no default registry (tests) |
| `PTYRC_HTTP=curl\|python` | `ptyrc-store` (`http.rs`) | HTTP transport |
| `PTYRC_CLOCK_RATE` | `ptyrc.clock`, the driver (`driver.rs`, `Clock`), `ptyrc-box` | session time = real time x rate (finite, > 0; default 1); Python tests set 5 |
| `PTYRC_BENCH_FILL` | `ptyrc-server/src/screen_tests.rs` | variant of an ignored measure |
| `BENCH_ONLY=latency\|frames` | `scripts/bench.sh` | part of the bench |
| `E2E_RUN_ARGS` | `scripts/lib-e2e.sh` | extra words for `ptyrc run` |

Run time (for reference; each crate page has the detail):
`PTYRC_SESSION`, `PTYRC_SOCKET`, `PTYRC_APP`, `PTYRC_TOKEN`,
`PTYRC_HOTKEY` (command of the hotkey), `PTYRC_HIDE_KEY`,
`PTYRC_PROFILE=full` (`ptyrc-box`: refuse to start without the whole OS
profile), `PTYRC_STORE_APPS` (root of shipped apps), `XDG_*`
([[architecture]]).

## Full check

The end-of-session check (`plan/sessions/22112026-01-migration/full.sh`)
is the closest thing to CI. Run it only on a quiet machine:

```sh
sdk/js/interp/build.sh
cargo build --workspace
cargo build --release -p ptyrc-cli -p ptyrc-box
PTYRC_REQUIRE_JS=1 PTYRC_REQUIRE_RUSTC=1 cargo test --workspace --no-fail-fast
cargo clippy --workspace --all-targets
cargo fmt --check
uv run pytest -q
uv run ruff check
(cd sdk/rust/tests && cargo test); (cd sdk/rust/ptyrc-app && cargo test)
for t in sdk/*/examples/*/test.sh; do sh "$t"; done
```

There is no hosted CI for this repository. `registry/ci/check.sh` and
`merge.sh` are the registry's pull-request checks, not the project's
([[registry]]).

## See also

- [[testing]] — what each suite covers and how to narrow it
- [[scripts]] — install, e2e, bench
- [[conventions]] — rules for shared builds and commits
- [[sdk-js]] — the interpreter build
