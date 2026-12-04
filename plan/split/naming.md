# Split: naming

The rule [decided]: what confetti owns is named confetti; what a plain
ptyrc session has keeps its name. Nothing is released: no alias, no
compatibility reading of an old name.

Occurrence counts and the risky rows: `temp/split-review/confetti.md`, 2.

## Keeps its name

- `ptyrc`, `ptyrc-python`; the crates `ptyrc-vt`, `ptyrc-core`,
  `ptyrc-proto`, `ptyrc-server`, `ptyrc-cli`; the package `ptyrc`.
- The wire: methods, events, error codes, `PROTOCOL`.
- `PTYRC_SESSION`, `PTYRC_SOCKET`, `PTYRC_APP`, `PTYRC_CLOCK_RATE`,
  `PTYRC_HOTKEY`, `PTYRC_HIDE_KEY`, `PTYRC_BIN`, `PTYRC_BENCH_FILL`.
- `$XDG_RUNTIME_DIR/ptyrc/<session>.sock`: a confetti session is found
  by `ptyrc ls`.
- The tmux option `@ptyrc`.
- The app `confetti`.

## Merged, in ptyrc2

| today | becomes |
|---|---|
| `plugins/tui-support/{tmux,vim,ranger,htop,glances,agent-tui}`, crates `ptyrc-tui-*` | `rust/ptyrc-presets`, a module each |
| `plugins/draw-ext/{shapes,bigtext}`, crates `ptyrc-draw-*` | `rust/ptyrc-draw`, a module each |

## Renamed, to confetti

| today | becomes |
|---|---|
| `ptyrc-rules`, `ptyrc-store`, `ptyrc-probe`, `ptyrc-box` | `confetti-rules`, `confetti-store`, `confetti-probe`, `confetti-box` |
| (new, from `ptyrc-server`) | `confetti-driver` |
| (new, from `ptyrc-cli`) | `confetti-cli`, bin `confetti` |
| `ptyrc-draw-{sand,rain,snow,borders}` | `rust/confetti-draw`, a module each |
| bin `ptyrc-box` | `confetti-box` |
| `sdk/rust/ptyrc-app` | `sdk/rust/confetti-app` |
| `ptyrc-app.toml` | `confetti-app.toml` |
| the import module `ptyrc` of a guest (`abi.rs`, `MODULE`) | `confetti`; ABI stays 1 |
| the script modules `ptyrc`, `ptyrc/deck`, `ptyrc/canvas`, `ptyrc/sight`; `ptyrc.d.ts` | `confetti`, `confetti/*`; `confetti.d.ts` |
| the markers `ptyrc:main` ... `ptyrc:unit` | `confetti:*` |
| `ptyrc-js.wasm`, `ptyrc-js.NOTICES`, `share/ptyrc/`, `sdk/js/interp/ptyrc.c` | `confetti-js.*`, `share/confetti/`, `confetti.c` |
| `plugins/store-apps/` | `apps/` |
| `PTYRC_TOKEN` | `CONFETTI_TOKEN` |
| `PTYRC_BOX`, `PTYRC_JS`, `PTYRC_STORE_APPS`, `PTYRC_HTTP`, `PTYRC_RUSTC`, `PTYRC_NO_DEFAULT_REGISTRY`, `PTYRC_REQUIRE_*`, `PTYRC_TEST_*`, `PTYRC_BLESS`, `PTYRC_SYNC`, `PTYRC_STORE_APP`, `PTYRC_PROFILE*`, `PTYRC_SPEED_SLACK` | `CONFETTI_*` |
| `PTYRC`, the program in `sdk/template/test.sh` and `record.py` | `CONFETTI` |
| `<data>/ptyrc/{apps,apps.lock,store.flock}` | under `<data>/confetti/` |
| `<state>/ptyrc/storage/` | `<state>/confetti/storage/` |
| `<config>/ptyrc/{permissions.toml,tokens.toml,favorites.json,store.toml}` | under `<config>/confetti/` |
| `<cache>/ptyrc/{registry,git,build}` | under `<cache>/confetti/` |
| `.ptyrc-build`, `.ptyrc-source`, `.ptyrc-new`, `refs/ptyrc/want`, `target/ptyrc/` | the same with `confetti` |
| `ptyrc store`, `ptyrc dev`, `ptyrc app`, the menu of `ptyrc manage` | `confetti store`, `dev`, `app`, `manage` |
| the default registry name `ptyrc`; the header `X-Ptyrc-Work` | `confetti`; `X-Confetti-Work`. The API stays version 1 [proposed] |
| `ptyrc-registry.service`, `ptyrc-builder.service`, `PTYRC_REGISTRY_*`, `PTYRC_BUILD_*`, `PTYRC_SOURCE_REV` | `confetti-registry.service`, `confetti-builder.service`, `CONFETTI_*` |
| the system user `ptyrc`, `/opt/ptyrc-registry`, `/var/lib/ptyrc-registry` | none: the registry lives in one user's home (`README.md`, 35) |
| the image `ptyrc-builder`, the containers `ptyrc-vet-*` | the same with `confetti` |

## Dropped

`ptyrc-apps`, `ptyrc-app` (the Python twins and their program);
`app.enrol`, the identity `native/`, `PTYRC_TOKEN` outside the runner;
the tier `shipped`, the origin `ptyrc/<name>`, `PTYRC_STORE_APPS`,
`<data>/ptyrc/shipped`, `<cache>/ptyrc/shipped`; `ptyrc run --app`.

## To make safe before the rename

Each is written in more than one place today, or matches too much.

- The manifest file name: a constant written four times, once in
  `registry-server/server.py`, and on the wire. One constant first.
- The import module name: repeated in `build.rs` and `hosted.rs`; the
  interpreter is rebuilt (clang).
- The lookup of shipped apps by ancestor (`shipped.rs:51-62`) is
  removed with the tier (`packages.md`, C3) before `plugins/store-apps`
  becomes `apps/`.
- 29 case files start with the prefix `ptyrc: `: blessed again, not
  edited.

## Notes

- The demo is the store app `confetti`, preinstalled, started by
  `confetti app confetti` [decided].
- The address of the store stays `store.ptyrc.top` [decided, for the
  time being].
- The deployed store is torn down and rebuilt (`README.md`, 34).
- `Cargo.toml` names `gitlab.com/plcp/ptyrc` as the repository: set to
  `github.com/pcplpc/ptyrc2` and `.../confetti`.
- "apps" has two places in confetti: `apps/` of the tree (sources) and
  `<data>/confetti/apps/` (installed). Kept; the documents say
  "installed" and, for the twelve, "preinstalled".
- A user's installed apps, answers and storage under the old
  directories are not carried over: a prototype. Said in the README.
