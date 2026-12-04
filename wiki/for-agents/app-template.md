# App template and test cases

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

`sdk/template/` is what `ptyrc dev new` writes: a runnable app (a
16-cell clock in the top right corner) in either tier, its protocol
reference, its agent guide, a test runner and two golden test cases.
The files are embedded in the `ptyrc` binary at build time
(`include_str!` in `rust/ptyrc-cli/src/dev/new.rs`), so editing the
template means rebuilding `ptyrc`. This page also defines the test
case format (`*.args`, `*.txt`) used by every app.

Sources: `sdk/template/**`, `rust/ptyrc-cli/src/dev/new.rs`,
`rust/ptyrc-cli/src/dev/cases.rs`, `rust/ptyrc-cli/src/dev/app.rs`,
`rust/ptyrc-cli/src/dev.rs`, `plugins/store-apps/README.md` (A case),
`sdk/js/examples/*`, `sdk/rust/examples/*`

## `ptyrc dev new NAME [--rust]`

- `NAME` is a directory; its last component is the app id: lowercase
  ASCII letters, digits, `-`, a letter first, at most 64 bytes
  (`is_id`). Else usage error "not an app id".
- The directory must be absent or empty (else usage error).
- Writes the files below, replacing `{{id}}` everywhere; `test.sh` mode
  0755. A write failure exits with status 4.
- Rust only: also `vendor/ptyrc-app/Cargo.toml` from the crate's
  `Cargo.toml` with its `[workspace]` line removed (the vendored crate
  joins the app's workspace).
- Runs `git init --quiet NAME`; failure is a warning only.
- Prints `NAME: a script app, N files` (or `a Rust app`) and `next: cd
  NAME && ./test.sh; read AGENTS.md`.

CLI flags and exit codes: [[cli-dev]].

## Files written

| path | from | tier |
|---|---|---|
| `LICENSE.txt` | the repository's `LICENSE.txt` (GPL-3.0) | both |
| `test.sh` | `sdk/template/test.sh` | both |
| `tests/clock.args`, `tests/clock.txt`, `tests/label.args`, `tests/label.txt` | `sdk/template/tests/` | both |
| `PROTOCOL.md` | `sdk/template/PROTOCOL.md` | both |
| `ptyrc-app.toml` | `sdk/template/script/ptyrc-app.toml` | script |
| `app.js` | `sdk/template/script/app.js` | script |
| `ptyrc.d.ts` | `sdk/js/ptyrc.d.ts` | script |
| `tests.js` | `sdk/template/script/tests.js` | script |
| `AGENTS.md` | `sdk/template/script/AGENTS.md` | script |
| `ptyrc-app.toml` | `sdk/template/rust/ptyrc-app.toml` | Rust |
| `Cargo.toml` | `sdk/template/rust/Cargo.toml.in` | Rust |
| `src/lib.rs` | `sdk/template/rust/src/lib.rs` | Rust |
| `AGENTS.md` | `sdk/template/rust/AGENTS.md` | Rust |
| `.gitignore` | `sdk/template/rust/gitignore` (`/target/`) | Rust |
| `vendor/ptyrc-app/README.md`, `src/{lib,canvas,deck,dice,ffi,host,json,sight,native}.rs`, `Cargo.toml` | `sdk/rust/ptyrc-app/` | Rust |

Both manifests: `id = "{{id}}"`, `version = "0.1.0"`, `summary =
"TODO: ..."` (a `TODO` summary is a note of `dev check` and refused by
install), `license = "GPL-3.0-or-later"`, `api = 1`, the entry
(`script = "app.js"`, or `rust = "src/lib.rs"` + `rustc = "1.88"`),
`surface = "frame"`, one option `label = { type = "string", default =
"t", doc = "shown before the time" }`, and commented `[permissions]`,
`[limits]` examples. See [[app-manifest]].

`Cargo.toml.in`: `[package] name = "{{id}}"`, edition 2024, an empty
`[workspace]`, `[lib] crate-type = ["cdylib"]`, `ptyrc-app = { path =
"vendor/ptyrc-app" }`, a release profile mirroring the store's flags
(`opt-level = "s"`, `lto`, `codegen-units = 1`, `panic = "abort"`,
`strip`). The store never reads it; `dev check` warns when
`vendor/ptyrc-app` differs from ptyrc's own copy.

## The template app

Script (`app.js`): `init` reads `args.label`, makes `new Canvas(16,
1)`, `period(100)`, draws at 0; `tick(now)` draws `` `${label} =
${(now/1000).toFixed(1)} s` `` right-aligned in bold palette 11 and
`present({anchor: {at: [-1, 0], space: "view"}})`: the canvas's right
edge on the view's last column, behind the text. `tests.js`: one
`test_sum`.

Rust (`src/lib.rs`): the same with `Canvas::new(16, 1)`, `Cell { fg:
Color::Palette(11), attrs: attr::BOLD, .. }`, a pure `shown(label,
now_ms)` and a native `#[test] fn shown()`.

The two produce the same reports, so the cases are shared:

```
# tests/clock.args
# The clock in the top right corner at 0, 0.5 s and 1 s.
--size 40x4 --for 1s --at 0,500,1000
```
```
# tests/clock.txt
--- 0 ms
                               t = 0.0 s
--- 500 ms
...
```

`tests/label.args`: `--size 20x2 --for 2s --at 2s --label now`.

## `AGENTS.md` (in each new app)

A compact guide for an agent working in the app: file table, API
cheat sheet, rules (sandbox, limits, determinism, behind-the-text
default, Rust build rules), commands, the case format and the report
vocabulary. The script version adds an Errors section (uncaught error
format; catch `denied` from an act in `init` such as `input.grab`).
It is the per-app summary of [[sdk-rust]] / [[sdk-js]].

## `test.sh`

```
./test.sh            # cases, then unit tests; status 1 when one fails
./test.sh --update   # same, blessing every CASE.txt (or PTYRC_BLESS=1)
```

1. `$PTYRC dev test . --cases [--bless]` (`PTYRC` defaults to
   `ptyrc`).
2. If `tests.js` exists: `ptyrc dev test . --unit`.
3. If `Cargo.toml` exists: `cargo test --quiet`, or `cargo test
   SKIPPED: no cargo` on stderr when cargo is missing.

The examples' `test.sh` files are shorter variants (no `PTYRC_BLESS`;
the Rust ones always run `cargo test -q`).

## Test cases

A case is a pair in `tests/`:

- `CASE.args`: the words after `ptyrc dev test .`, run with the app
  tree as working directory (paths relative to it). Words split on
  white space; `#` to end of line is a comment; no quoting (write JSON
  without spaces). By convention the first comment line says what the
  case checks (in shipped apps: the Python test it carries).
- `CASE.txt`: the expected stdout of that run, compared whole.

`ptyrc dev test DIR --cases [NAME...] [--bless]`
(`rust/ptyrc-cli/src/dev/cases.rs`):

- Cases: `tests/*.args`, sorted; names select (`NAME`, `NAME.args`,
  `tests/NAME.args`); unknown name: usage error listing the cases. No
  case at all: status 1 "no case".
- A Rust app is built once first (`app::built`), then every case runs
  in parallel threads, each a child `ptyrc dev test . WORDS`. Cases
  must therefore not depend on each other (one writing storage another
  reads).
- Output a line each: `ok   tests/NAME`, `wrote tests/NAME.txt`
  (bless), `FAIL tests/NAME: no tests/NAME.txt (--bless writes it)`,
  `FAIL ...: ptyrc dev test ended with status N` plus its output, or
  `FAIL ...: the report differs from tests/NAME.txt (--bless if meant)`
  plus a diff (`-` expected, `+` got, two lines of context, `@@`
  between hunks). Status 1 when any fails.
- A non-zero status fails the case unless the report itself states it:
  a line `ended: exit: N`, or `result: VALUE (status N)`. That is how a
  case asserts an `init` refusal (`exit(2)`).
- A value refused by the launcher (status 2, empty stdout, stderr
  first line `ptyrc: --NAME: WHY` or `ptyrc: NAME: WHY` for `[args]`,
  not "no such option") becomes the report: that one line. So manifest
  bounds (`min`, `max`, `choices`) are testable as cases.
- Options of the app that share a name with a `dev test` flag
  (`--size`, `--at`, `--zone`, ...) go after `--`; before it the flag
  is `dev test`'s (a note on stderr says so).

### The report (what `CASE.txt` holds)

| line | meaning |
|---|---|
| `--- T ms` then the screen rows | the composed screen at each `--at` time (default: the end) |
| `refused at T ms: METHOD (CODE)` | a request answered with an error code |
| `lowered at T ms: METHOD, to the degree D[, N times]` | a reading cut to a lower degree |
| `dropped at T ms: ...` | a key or event that reached nobody |
| `typed at T ms: KEY...` | an `input.send` (nothing reaches the screen) |
| `refused: NAME, declared and answered no` / `lowered: NAME, ...` | a permission not held |
| `limit met: NAME` | a runner limit hit |
| `note: ...` | e.g. a widget hidden at a screen shown; inverse/underline cells not shown without `--styles` |
| `result: VALUE (status N)` | `app.result` |
| `storage:` / `files:` | keys and files written (`KEY = "VALUE"`, `KEY removed`, `(given, not written)`; values cut past 60 chars) |
| `ended: ...` | `exit: N`, `trap`, `time`, `memory`, ... |

Example (`sdk/rust/examples/tally/tests/denied.txt`):

```
--- 1000 ms
run 1 (not kept) · 1970-01-01 00:00:01 UTC
refused at 0 ms: storage.get (denied)
refused at 0 ms: storage.set (denied)
lowered at 0 ms: clock.now, to the degree none, 2 times
refused: storage, declared and answered no
lowered: clock, declared and answered no
result: {"runs":1} (status 0)
```

Full flag list and headless semantics: PROTOCOL.md (Headless),
[[box-headless]], [[cli-dev]]. The flags most used in cases:

| flag | |
|---|---|
| `--size CxR` (80x24), `--for T` (1s), `--at T,...` | screen, duration, times shown; `T` as `1500` or `1.5s` |
| `--seed N` (1) | `random`, `Math.random` |
| `--screen [T:]FILE`, `--tape FILE` | a text or a recording under the app |
| `--deny NAME,...` | permissions declared but answered no |
| `--key T:NAME`, `--paste T:TEXT`, `--focus T:TAG` | keyboard |
| `--pointer T:X,Y`, `--press`, `--release`, `--click T:X,Y` | mouse, in screen cells |
| `--event T:TOPIC:JSON`, `--resize T:CxR` | events no hand gives |
| `--clock ISO` (`2000-01-01T00:00:00Z`), `--zone NAME` (UTC) | wall clock |
| `--storage DIR`, `--storage-out DIR` | storage in/out, a file per key |
| `--file NAME=PATH` (`ARG#N` for `[args]`), `--NAME PATH` | file options |
| `--probe git=FILE.json`, `system=FILE.json` | probe answers (`ptyrc dev probe`) |
| `--styles`, `--json` | style grid / JSON report |
| `--timing` | wall time per tick/event; never in a case |

Determinism: the scene steps on its own clock, so the screen at `T`
does not depend on which other times `--at` lists.

## Unit tests

- Script: `tests.js` exports `test_*`; `ptyrc dev test --unit [FILE]`
  ([[sdk-js#Unit tests|sdk-js]]). Several files: re-export
  them from `tests.js`.
- Rust: `#[cfg(test)]` in `src/`, `cargo test` (native;
  `native::serve` fakes the host, [[sdk-rust#Native mode|sdk-rust]]).

## Examples as models

| | Rust `sdk/rust/examples/` | JS `sdk/js/examples/` |
|---|---|---|
| deck app | `clockface` | `clockface` (+ unit tests of faces) |
| canvas + sight | — | `dots` (unit tests of `"ptyrc/canvas"`, `"ptyrc/sight"`) |
| effect | `sand`, `confetti` | `sand`, `confetti` |
| screen shape + grab | `snake` | `snake` |
| storage, clock, result | `tally` | `tally` |

Twins (`sand`, `snake`, `clockface`, `tally`) have byte-identical
`tests/` files, checked by `examples()` in
`rust/ptyrc-cli/tests/dev.rs`. Larger worked examples:
`plugins/store-apps/clock` (script, deck, wall clock, refusals as
cases) and `plugins/store-apps/cat` (Rust, `Sight` with `words`,
`idle` with `snapshot`, seeded draws) ([[store-apps]]).

## Tests of the template itself

`rust/ptyrc-cli/tests/dev.rs`: `dev new`, `check`, `test`, `run` on
the template in both tiers; every example passes `dev check`, `dev
test` and `dev test --unit`.

## See also

- [[writing-an-app]] — the ordered walk-through using this template
- [[cli-dev]] — every `ptyrc dev` subcommand and flag
- [[box-headless]] — the headless runner behind `dev test`
- [[app-manifest]], [[app-options]] — the manifest written here
- [[sdk-overview]] — the app model
- [[store-apps]] — the shipped apps and their harness
