# Conventions

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

The rules code and commits in this repository follow: licence headers,
naming, Rust and Python style, documentation style, error messages, and
the git rules for agents sharing one working tree. `AGENTS.md` is the
binding source; the session rules under `plan/sessions/*/rules.md` add
the working practice of multi-agent sessions.

Sources: `AGENTS.md`, `plan/design.md` (Vocabulary, Errors),
`plan/interview.md`, `plan/sessions/20112026-01-store/rules.md`,
`plan/sessions/22112026-01-migration/rules.md`,
`plan/sessions/23112026-01-polish/rules.md`,
`plan/handsoff/20261123T160747Z-next-steps.md`, `.cargo/config.toml`,
`pyproject.toml`, `git log`.

## General

- Work only inside the repository. Scratch files go in `temp/`
  (ignored). Never delete files outside it.
- Licence: GPL-3.0-or-later. The first line of every source file:
  `// SPDX-License-Identifier: GPL-3.0-or-later` (Rust, JS, C) or
  `# SPDX-License-Identifier: GPL-3.0-or-later` (Python, shell, store
  manifests). A shebang, when present, comes first. `Cargo.toml` and
  `pyproject.toml` files carry no header.
- Never write the name of a coding-assistant product in code, tests or
  docs: use `agent`, `Agent`, `AGENT`. The preset for coding-agent TUIs
  is `agent-tui` (crate `ptyrc-tui-agent`).
- Coordinates are 0-based, `x` right, `y` down, everywhere (API, CLI,
  wire).
- The core is app-agnostic: nothing under `rust/` names a program.
  Per-program knowledge lives in `plugins/tui-support/`. Exception,
  decided with the owner: `ptyrc tmux` (`ptyrc-cli/src/tmux.rs`,
  `ptyrc-tui-tmux::server`, `ptyrc-proto::session`, `ptyrc._wire`
  reading `@ptyrc`).
- `temp/ptyrc/` is the owner's first version (Python): take from it
  freely.
- Ideas go to `plan/ideas.md`; behaviour changes update the paragraph of
  `plan/design.md` (or the crate README) that states it, in the same
  style ([[plan-documents]]).

## Rust

- Edition 2024, one workspace at the root ([[architecture]]).
- No `unsafe` outside `ptyrc-server` (`pty.rs`, `host.rs` today). The
  FFI of the guest crates (`sdk/rust/ptyrc-app`, store apps) is
  accepted. No async runtime: blocking I/O, `poll(2)`, threads.
- No clock in `ptyrc-vt` and `ptyrc-core`: time is an argument
  (`now: Duration`). The same holds for the pure modules of other
  crates (`ptyrc-rules`, `ptyrc-server::apps`, `veil`, `popup`,
  `ptyrc-probe` parsers), as stated in their module headers.
- A new dependency goes in the crate's own `Cargo.toml` (shared versions
  may be referenced as `.workspace = true`).
- Module headers: a `//!` paragraph saying what the module is, often
  citing the `plan/design.md` section.
- `cargo fmt` (default rustfmt settings); `cargo clippy --workspace
  --all-targets` clean. In a shared tree, format only your own files:
  `rustfmt --edition 2024 FILE`.
- Errors carry a message and an optional hint (`RpcError::with_hint`,
  `ptyrc_store::Error::with_hint`); no panic on user input.

## Python

- Python >= 3.13; uv workspace; `src/` layout; hatchling build backend.
- `python/ptyrc` uses the standard library only.
- `from __future__ import annotations` at the top of every module; a
  sorted `__all__` per module.
- ruff: line length 88, target `py313`; `uv run ruff check`,
  `uv run ruff format`.
- A test that times what the driver or an app does measures with
  `ptyrc.clock`; apps under test take a `--seed` ([[testing]]).

## Documentation and messages

- Exact and minimal. Plain, sober, precise; no filler. Present tense.
- CLI errors on stderr: `ptyrc: <what failed>`, then one indented line
  saying what to try. No panic, no errno number. Exit statuses are fixed
  (0, 1 negative answer, 2 usage, 3 no session, 4 not there, 5
  connection/system, 126, 127) ([[errors]], [[cli]]).
- Help text fits 80 columns: one line a verb or option, notes after
  (`rust/ptyrc-cli/tests/help.rs`).

## Commit messages

- Small commits, terse subjects in the style of `git log`: a scope,
  a colon, what changed: `ptyrc-vt: DECSTBM`,
  `ptyrc-box: paused after ten late in a row, for 1 s, then resumed`,
  `store-apps: minimap: --demo, ...`, `ptyrc-apps: bricks: ...`.
- No co-authorship trailers, no session links, no other trailers.
- Commit as you go: a slice that works is committed before the next.

## Git rules for agents sharing the tree

Several agents work in the same working tree at once, uncommitted work
included. In substance, from `AGENTS.md` and the session rules:

- Commit only your own paths: `git add <your paths>`, check with
  `git diff --cached --name-only` that only yours are staged, then
  `git commit -m "..."`.
- Never `git commit -- <path>`, never `git add -A`, never `git stash`,
  never `git checkout .` or `git restore .`, never rewrite history,
  never push.
- Never commit `Cargo.lock`, `uv.lock` or the root files (`README.md`,
  `Cargo.toml`, `pyproject.toml`, `AGENTS.md`, `.cargo/config.toml`,
  `justfile`): tell the owner or the pilot agent instead.
- A shared file holding another agent's hunks (`plan/design.md` above
  all): write your version as a blob (`git hash-object -w FILE` of a
  copy holding only your hunks), stage it with `git update-index
  --cacheinfo MODE,BLOB,PATH`, then a plain `git commit`. `git add`
  would take the other agent's hunks.
- Retry if the index is locked.
- `.git/` is the owner's: no `git config`, `git remote`, hook, branch
  or ref change on it but by commit. A worktree, if needed, only under
  `temp/` and removed at the end.
- To run old code, use `git show HEAD:path` or a worktree, not a stash.
- Keep a scratch copy of uncommitted work before any commit: a
  pre-commit hook once stashed unstaged files and lost one
  (`plan/handsoff/20261123T160747Z-next-steps.md`). No hook is
  installed in `.git/hooks` now; an agent's own tooling may run one.

Test fixtures and git:

- A test that runs `git` works in its own repository under
  `CARGO_TARGET_TMPDIR`, a directory per process, with `GIT_DIR` and kin
  removed from the environment.
- `.cargo/config.toml` sets `GIT_CEILING_DIRECTORIES = "target"`
  (relative to the root): a `git` started under `target/` never walks up
  to this tree's `.git`.
- `tree_out_of_reach` and `tree_config_clean`
  (`rust/ptyrc-probe/tests/git_repo.rs`) fail if a fixture reached the
  tree or changed its config.

## Shared-machine practice

- Build and test with `-p CRATE`; the whole workspace only for a final
  check. Do not run the full suites while others measure.
- Timing tests (`ptyrc-box` live and script tests, `--timing` runs,
  benchmarks) fail under load. Take `flock temp/timing.lock CMD` around
  a measure and check `/proc/loadavg` is under 4 first; do not hold the
  lock for a build. `PTYRC_SPEED_SLACK` scales the speed bound of
  `rust/ptyrc-box/tests/live.rs`.
- A flaky test is compared against a worktree at the base commit, with
  its own `CARGO_TARGET_DIR`, before it is called a regression.

## Divergences

- `AGENTS.md` allows `unsafe` in "one module of `ptyrc-box` (the cache
  of the compiled interpreter)"; `rust/ptyrc-box/src` contains no
  `unsafe` today.
- `plan/sessions/20112026-01-store/rules.md` prescribes
  `git add PATHS && git commit -m "..." -- PATHS`; `AGENTS.md` and later
  rules forbid `git commit -- <path>`. `AGENTS.md` holds.
- `rust/ptyrc-cli/src/manage/tests.rs` is a 1-byte file without the SPDX
  header.

## See also

- [[build-test-lint]] — the commands these rules refer to
- [[testing]] — where tests go
- [[plan-documents]] — the session rules and handoffs quoted here
- [[errors]] — the error model in full
