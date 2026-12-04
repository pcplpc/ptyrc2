# Repository layout

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

Every top-level entry of the repository, tracked or not, what lives in
it and who reads it. Use it to find where a change goes.

Sources: `git ls-files`, `.gitignore`, `plan/.gitignore`,
`sdk/.gitignore`, `registry/.gitignore`, `Cargo.toml`, `pyproject.toml`,
`plan/design.md` (Layout), `AGENTS.md`.

## Root files

| file | role |
|---|---|
| `AGENTS.md` | binding rules for agents: licence, coordinates, Rust, Python, git ([[conventions]]) |
| `README.md` | user-facing introduction; written by the owner |
| `GALLERY.md` | the shipped apps with GIFs from `doc/` ([[gallery]]) |
| `LICENSE.txt` | GPL-3.0 text |
| `Cargo.toml` | Cargo workspace root, release profile, cranelift opt-level |
| `Cargo.lock` | Cargo lock file; the owner's: agents do not commit it |
| `pyproject.toml` | uv workspace root (no package of its own), pytest and ruff settings |
| `uv.lock` | uv lock file; the owner's |
| `justfile` | `just` recipes: install, build, run, test, lint, fmt ([[build-test-lint]]) |
| `.gitignore` | ignores `*.tar.gz`, `old`, `.c*d*`, `temp/`, `registry-server`, `git-identity.source`, `target/`, Python caches, `.venv/`, `dist/`, `*.swp`, `*~` |
| `.cargo/config.toml` | `[env] GIT_CEILING_DIRECTORIES = "target"` (relative): `git` started under `target/` stops there ([[conventions]]) |

The root files are the owner's: session rules forbid agents to edit or
commit them (`plan/sessions/*/rules.md`, [[conventions]]).

## Tracked directories

```
rust/                 Cargo crates of ptyrc itself
  ptyrc-vt/           terminal emulator, repair painter      [[vt-emulator]]
  ptyrc-core/         frames, heatmap, scene, widgets        [[frames]] [[scene]] [[widgets]]
  ptyrc-proto/        wire protocol, sessions, client        [[protocol-wire]]
  ptyrc-server/       the driver                              [[server-overview]]
  ptyrc-rules/        permission rules (pure)                 [[rules]]
  ptyrc-box/          store-app runner (wasmtime)             [[box-overview]]
  ptyrc-store/        store: manifest, build, install, registry [[store-overview]]
  ptyrc-probe/        git and system probes                   [[probe]]
  ptyrc-cli/          the `ptyrc` binary                      [[cli]]
plugins/
  tui-support/<name>/ crate ptyrc-tui-<name>: presets         [[tui-support]]
                      (agent-tui, glances, htop, ranger, tmux, vim)
  draw-ext/<name>/    crate ptyrc-draw-<name>: draw functions [[draw-ext]]
                      (bigtext, borders, rain, sand, shapes, snow)
  client-apps/python/ package ptyrc-apps (module ptyrc_apps)  [[client-apps-python]]
  store-apps/<name>/  shipped store apps, origin ptyrc/<name> [[store-apps]]
  store-apps/_shared/ js/ and rust/ modules copied into apps
python/ptyrc/         package ptyrc: Pilot, ui, widgets, tools [[python-client]]
sdk/
  js/                 script tier: interp/ (QuickJS build), ptyrc.d.ts, examples/ [[sdk-js]]
  rust/               Rust tier: ptyrc-app/, tests/, examples/ [[sdk-rust]]
  template/           what `ptyrc dev new` writes; PROTOCOL.md [[app-template]]
registry/             the store registry (pointers), until split out [[registry]]
  API.md, README.md, MAINTAINERS, apps/<host>/<owner>/<repo>, ci/{check,merge}.sh
scripts/              install, demos, e2e checks, bench, tape recording [[scripts]]
doc/                  GIFs and a screenshot for README.md and GALLERY.md
plan/                 intent, design, interview, ideas, handoffs, sessions [[plan-documents]]
```

Inside a Rust crate: `src/` (unit tests in `#[cfg(test)]` modules or
`tests.rs` files beside), `tests/` (integration tests, `tests/common/`
helpers), optionally `README.md` (`ptyrc-box`, `ptyrc-store`,
`ptyrc-rules`, `ptyrc-probe`) and `BUILD-PROFILE.md` (`ptyrc-store`).
Map: [[testing]].

Inside a store app `plugins/store-apps/<name>/`: `ptyrc-app.toml`
(manifest), `LICENSE.txt`, a script (`app.js`, modules, `tests.js`,
sometimes `twin.js`) or a Rust crate (`Cargo.toml`, `src/`), and
`tests/<case>.args` / `tests/<case>.txt` (and `.screen`). See
[[store-apps]], [[app-manifest]].

Inside a Python package: `src/<module>/`, `tests/`, `pyproject.toml`
(hatchling), `README.md`.

## Untracked, ignored

| path | what |
|---|---|
| `target/` | Cargo build output; `target/debug/ptyrc`, `target/release/ptyrc` are what scripts and tests run |
| `temp/` | scratch for agents and scripts; `temp/ptyrc/` is the owner's first version (Python), "take from it freely" (`AGENTS.md`); e2e scripts write `temp/e2e-*` there |
| `.venv/`, `.pytest_cache/`, `.ruff_cache/`, `__pycache__/` | Python tooling |
| `sdk/js/interp/target/` | built interpreter `ptyrc-js.wasm` and its fetch cache (`sdk/.gitignore`: `target/`, `*.wasm`) |
| `plan/sessions/` (new files) | `plan/.gitignore` holds `sessions`: files added there now stay untracked; those committed before stay tracked |
| `registry/site/` | generated registry page (`registry/.gitignore`) |
| `old/` | earlier GIFs and outputs |
| `registry-server/`, `registry-server.tar.gz` | the registry HTTP server (`server.py`, `builder.py`, `API.md`, `DEPLOY.md`, systemd units, `Containerfile`); kept out of git |
| `git-identity.source` | the owner's git identity; do not read into commits |
| dot-directories matching `.c*d*` | agent tooling directories |
| `wiki/` | this knowledge base |

## Where a change goes

| change | place |
|---|---|
| knowledge of a specific program (vim, tmux, a TUI) | a preset in `plugins/tui-support/<name>/`, registered in `rust/ptyrc-cli/src/plugins.rs`; never in `rust/` ([[tui-support]]) |
| a draw function or a native effect | `plugins/draw-ext/<name>/`; register in `rust/ptyrc-cli/src/plugins.rs` and, for headless store-app runs, in `rust/ptyrc-box/src/headless.rs` ([[draw-ext]]) |
| a protocol method | `ptyrc-server/src/rpc.rs` (engine) or `driver.rs` (app table), the permission table in `ptyrc-rules::grants`, the Python mirror in `python/ptyrc`, `plan/design.md` ([[rpc-methods]]) |
| a CLI verb | `rust/ptyrc-cli/src/main.rs` + `verbs.rs`/`tools.rs`/...; errors tested in `tests/errors.rs` ([[cli]]) |
| a native client app (Python) | `plugins/client-apps/python/src/ptyrc_apps/` + `_catalog.py` ([[client-apps-python]]) |
| a shipped store app | `plugins/store-apps/<name>/` ([[store-apps]], [[writing-an-app]]) |
| a host function for store apps | `ptyrc-box/src/hostfn.rs` (headless) and `ptyrc-server/src/driver/hostfn.rs` (live) ([[host-functions]]) |
| an idea, not a commitment | `plan/ideas.md` ([[plan-documents]]) |

## See also

- [[architecture]] — how the directories connect at build and run time
- [[plan-documents]] — what each file in `plan/` is for
- [[testing]] — where the tests of each directory are
