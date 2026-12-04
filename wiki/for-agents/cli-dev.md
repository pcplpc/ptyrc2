# ptyrc dev

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

`ptyrc dev` holds the tools of a store-app author (new, check, test,
run, entry, push, build, vet, probe) and of a registry's CI (index,
registry-check). It works on an app tree (a directory holding
`ptyrc-app.toml`, [[app-manifest]]); the store logic lives in
`ptyrc-store` ([[store-overview]]) and apps run in `ptyrc-box`
([[box-headless]]). `dev` is a *local* verb: `-s auto` is not resolved
up front, and only `dev run` talks to a session.

Sources: `rust/ptyrc-cli/src/dev.rs`,
`rust/ptyrc-cli/src/dev/{new,app,cases,probe,push,registry,vet}.rs`,
`rust/ptyrc-cli/tests/{dev,devrust,cases,check,vet,hosted,store_apps}.rs`,
`plan/design.md` ("CLI"), `plan/store-model.md` ("Tools", "Registry").

## Command tree

| verb | arguments | what |
|---|---|---|
| `new NAME [--rust]` | NAME: directory to create; its last part is the id | write a new app from `sdk/template/`, `git init` |
| `check [DIR]` | DIR default `.` | check as the install does |
| `test [DIR] [FLAGS] [OPTION...] [-- OPTION...]` | see below | run headless in `ptyrc-box`, print screens |
| `test [DIR] --unit [FILE]` | FILE default `tests.js` | unit tests of a script app |
| `test [DIR] --cases [NAME...] [--bless]` | | `tests/*.args` against `tests/*.txt` |
| `run [--untimed] [DIR] [OPTION...]` | | run the app in a live session; restart on change |
| `entry [DIR] [--remote NAME]` | | print a registry pointer file for the app at HEAD |
| `push [DIR...] [--git [--remote NAME]] [--registry NAME] [--description TEXT] [--token TOKEN] [--show-token] [--dry-run]` | | publish to a registry server |
| `build [DIR] --out FILE [--force]` | | build a Rust app's module as the store does |
| `vet [DIR] [--out FILE] [--force]` | | what a registry's builder runs |
| `probe git [DIR] [--parts P,...] [--log N]` | | `probe.git` answer now, JSON |
| `probe system [--parts P,...] [--top N]` | | `probe.system` answer now, JSON |
| `index DIR [--out FILE] [--html FILE] [--title T]` | | build a registry's `index.json` (and page) |
| `registry-check BASE HEAD --author NAME [--maintainers FILE] [--repo DIR]` | | review a registry change |

Examples:

```
ptyrc dev new clockx && cd clockx && ./test.sh
ptyrc dev check
ptyrc dev test . --size 40x10 --for 2s --at 1s,2s -- --rate 3
ptyrc dev test --cases
ptyrc dev run --untimed . --rate 3
ptyrc dev push --dry-run
ptyrc dev vet . --out /tmp/app.wasm
ptyrc dev probe git . --parts head,log --log 5
```

`split_dir(dir, words)`: a first positional that starts with `-` or
contains `=` is an option, not DIR; a leading `--` is dropped. `is_dir`:
DIR missing → status 4; not a directory → status 2.

## `dev new`

`dev/new.rs`. The last path component must be an app id: lowercase
letters, digits, `-`, a letter first, at most 64 (`is_id`), else status
2. The directory must be absent or empty (else 2). Files are compiled
into the binary (`include_str!`), `{{id}}` substituted:

- common: `LICENSE.txt`, `test.sh` (mode 0755), `tests/clock.{args,txt}`,
  `tests/label.{args,txt}`, `PROTOCOL.md`;
- script: `ptyrc-app.toml`, `app.js`, `ptyrc.d.ts`, `tests.js`,
  `AGENTS.md`;
- `--rust`: `ptyrc-app.toml`, `Cargo.toml`, `src/lib.rs`, `AGENTS.md`,
  `.gitignore`, `vendor/ptyrc-app/...` (the SDK crate vendored, its
  `[workspace]` line removed).

Then `git init --quiet DIR` (failure is a stderr note). Prints `DIR: a
script app, N files` and `next: cd DIR && ./test.sh; read AGENTS.md`.
Write error → status 4. Templates: [[app-template]].

## `dev check`

`check(dir)`: `ptyrc_store::check_all(DirTree)` ([[store-build]]);
for a Rust app `build::sources` (the source rule) and, if clean,
`app::build_checked` (a real build). Also:

- `manifest::todos`: a text left `TODO` is a note here (the install
  refuses it);
- `draws`: each `[app] random` draw must parse as `ptyrc app` reads it
  (`options::read` + `options::resolve`); a bad draw is a problem; the
  implicit bare draw `[[]]` that does not parse is a note.

OK: `ok: ID VERSION: N files, B bytes; asks P1, P2 (with --opt)` on
stdout, notes and `built PATH, N bytes` on stderr, status 0. Problems:
each `ptyrc: MESSAGE` + hint, then `ptyrc: DIR: N problems`, status 1.

## `dev test`

Runs `ptyrc-box --headless` on the app ([[box-headless]]). Found by
`runner()`: `$PTYRC_BOX` if a file; else `ptyrc-box` beside the `ptyrc`
executable; else on `PATH`; else status 127.

Flags of `dev test` (clap): `--size CxR` (default 80x24), `--for T`
(session time, default 1s; `1500` or `1.5s`), `--at T,...` (screens
shown; default the end), `--seed N` (default 1), `--tape FILE`
(conflicts with `--screen`, `--size`), `--screen [T:]FILE` (repeatable),
`--styles`, `--timing` (a slow tick: status 1), `--storage-out DIR`,
`--unit [FILE]`, `--cases [NAME...]`, `--bless`, `--arg NAME=VALUE`,
`--deny NAME,...`, `--event T:TOPIC:JSON`, `--key T:KEY`.

Options of the app follow; they are read as `ptyrc app` reads them
([[app-options]]): `--NAME VALUE`, `--NAME=VALUE`, `--NAME`/`--no-NAME`
for booleans, or `NAME=VALUE`.

Word scan of the trailing options (`dev.rs`): before a `--`, the words
`--json --styles --timing --arg --storage-out --deny --file` and the
`ptyrc-box` flags `--size --for --at --seed --tape --screen --event
--key --clock --zone --storage --probe --pointer --click --press
--release --focus --paste --resize` are taken as `dev test`'s even after
an app option; the rest are the app's. After `--` everything is the
app's (the `--` position is recovered from `std::env::args_os`). A
one-value flag (`--size --for --at --seed --tape --clock --zone
--storage`) given twice → status 2. An app option whose name equals a
`TEST_FLAGS` entry, given before `--`, is taken by `dev test`; a note
says so (`app::shadowed`).

`app::test`:

1. Manifest read; `--file NAME=PATH` → `--NAME PATH` (`ARG#N` targets
   the Nth `[args]` value) (`file_words`).
2. `read_args`: options parsed and resolved; `init` gets the manifest
   defaults filled in. `--seed` both as flag and launcher option → 2.
3. `grants`: `--grant` = permissions the run asks (`Resolved::asked`:
   an option-tied permission only with its option) plus `limit-*` of
   `[limits]`; `--deny` (each must be a known permission, else 2;
   undeclared → note); `--words`, `--user-word`, `--user-regex`,
   `--user-pattern`; launcher `--front`/`--back`, `--prefer`,
   `--alpha`, `--border`, `--seed`; file handles.
4. `ptyrc-box --headless --manifest JSON --surface S <guest> INIT_JSON
   FLAGS GRANTS [--storage-out TMP]`, stdin null. `<guest>`:
   `--script APP.js` or the built module.
5. `--storage-out DIR`: the runner writes a JSON map to a temp file;
   DIR then holds one file per key, stale key files removed.

Exit status: the runner's ([[box-headless]] for its report format).

`--unit [FILE]` (script apps only; Rust → status 2, use `cargo test`):
`ptyrc-box --unit FILE [--assets DIR] --manifest JSON --script
APP.js`. Each `test_*` export in name order; `ok NAME`/`FAIL NAME`;
status 1 if one fails.

### Cases

`dev/cases.rs`. `--cases [NAME...] [--bless]`: no other flag or option
(else status 2). Cases are `tests/*.args`, sorted; NAME may be `NAME`,
`NAME.args` or `tests/NAME.args`. An `.args` file is split on white
space, `#` starts a comment, no quoting (`words`).

`all()`: a Rust app is built once (`app::built`); then each case runs
in parallel threads as `ptyrc dev test . WORDS` in the tree (same
binary); its stdout is compared with `tests/CASE.txt`:

| outcome | line |
|---|---|
| same | `ok   tests/CASE` |
| blessed | `wrote tests/CASE.txt` |
| no `.txt` | `FAIL tests/CASE: no tests/CASE.txt (--bless writes it)` |
| run failed | `FAIL tests/CASE: ptyrc dev test ended with status N` + stderr |
| differs | `FAIL ...: the report differs from tests/CASE.txt (--bless if meant)` + diff |

A non-zero run is still a valid report when the report states its
status (`ended: exit: N`, `result: V (status N)`), or when it is a
launcher refusal (status 2, empty stdout, stderr `ptyrc: --NAME: WHY`):
that line is the report. Diff: hunks with 2 context lines, ` ` kept,
`-` expected, `+` got. Status 1 if a case fails.

`tests/store_apps.rs` runs `--cases` on every tree of
`plugins/store-apps/`; `PTYRC_BLESS=1` blesses ([[store-apps]]).

## `dev run`

`app::run(common, dir, words, untimed)`: the app in a live session,
restarted on change. Session socket: `$PTYRC_SOCKET` when no `-s`, else
`session::select` (failure: status 3).

Loop:

1. Manifest and options read; `--manifest` gets `granted` = all
   permissions declared (and limits) and `frame` = `frame.get` of
   `--frame`, else `[app] frame`, else `active`.
2. `ptyrc-box [--untimed] [--seed N] --manifest JSON <guest> INIT_JSON`
   with `PTYRC_SOCKET` set, `PTYRC_TOKEN` removed. Prints `ptyrc:
   starting ID VERSION`. A start failure is printed and waits for a
   change.
3. Polls the tree every 300 ms (`snapshot`: mtime and size of files,
   skipping `.git`, `node_modules`, directories with `CACHEDIR.TAG`).
   A change: `ptyrc: PATH changed: starting again`, the runner stopped
   (SIGTERM, guest `stop` 500 ms, killed after 1 s), restarted. App
   exit: `ptyrc: the app ended (STATUS); waiting for a change`.
4. SIGINT or SIGTERM: stop the runner, `ptyrc: stopped`, status 0.

`--untimed`: no call is late and the app is never paused (must come
before DIR).

## Building Rust apps

`app::build_checked(dir, tree, checked)`: the store's build
(`build::build`, `rustc` alone, ptyrc's own `ptyrc-app`) in
`DIR/target/ptyrc/work/`, under the OS profile where one exists (else
unconfined, said). Module `DIR/target/ptyrc/app.wasm` (by rename) with
`app.stamp` (hash of tree files, `ptyrc-app`, `rustc`, this program):
not rebuilt while unchanged. Lock `target/ptyrc/app.lock`: two builds
at once in a tree build once. [[store-build]].

`dev build [DIR] --out FILE [--force]` (`push::build_out`): checked,
then built in a fresh temp directory; a script app → status 2;
`--force` builds without an OS profile. Prints `ptyrc: wrote FILE, N
bytes`.

## `dev entry`

Prints the pointer file a git registry would hold for HEAD:

```
# <registry path of the origin>
origin = "https://host/owner/repo"
manifest = "sub/dir/ptyrc-app.toml"

[[version]]
commit = "<HEAD>"
tier = "untested"
```

Remote: `--remote`, else `origin`, else the only one (none or several →
2). `https_url` maps `https://`, `http://`, `ssh://`, `git+ssh://`,
`git://`, `user@host:path` to `https://host/path` (lowercase host,
port and `.git` dropped). No manifest → 4; `git` missing → 127; a git
failure → 2. Uncommitted tracked changes: a stderr note. Pointer format:
[[registry]].

## `dev push`

`dev/push.rs`; protocol in `registry/API.md` ([[registry]]).

For each DIR (default `.`) in turn:

1. `checked(dir, todo=true)`: `dev check`'s checks, `TODO` refused,
   every file text (UTF-8, no NUL), a Rust app built when `rustc` is
   available.
2. Archive mode (default): `pack_used` packs the files the app uses
   (`tree::used`; the others listed `left out: ...`) as `.tar.gz`, `POST
   /v1/push/tar`. `--git`: HEAD of the repository, clean and present on
   its remote (`--remote`, default `origin`), `POST /v1/push/git`.
3. Server: `--registry NAME`, else the first registry with `api` in
   `store.toml` ([[store-install-sync]]).
4. Token: `--token`, else `tokens.toml` (`<config>/ptyrc/tokens.toml`,
   `["HOST"] NAME = "TOKEN"`, mode 0600). The first push of a name
   answers a token, written there (`keep_token`); `--show-token` prints
   it. A 401 is said plainly (`refused`).
5. Prints a line naming the revision, tier and size (`; listed
   already` when not created), then `others install it: ptyrc store
   add ID`.

`--description` (≤ `MAX_DESCRIPTION` = 64 chars; default the summary)
and `--token` need a single DIR (status 2). After pushes, the target
registry copy is re-synced once.

`--dry-run`: nothing sent; the registry copy is synced if older than
its max age, and the revision is compared: latest, listed but older or
yanked, not listed (with/without token), new name, registry not read.

Status: worst of the apps (`worse`): problems 1, usage 2, I/O 5 rank
before `NOT_LATEST` = 3 (dry run: not the latest, or registry unread).
0 when each is the latest or there is no registry server. `--json`: an
array, one object per DIR (`dir kind id version rev size left_out sent`;
dry run `registry: {listed latest token error}`; pushed `tier created`,
`token` with `--show-token`).

## `dev vet`

`dev/vet.rs`: what a registry server's builder runs on an archive. The
status is a contract: 1 evicts the archive, so 1 means the app's fault
only.

Checks: `check_all`, `TODO` texts, `[app] random` draws, text-only
files (`tree::text_only`), Rust source rule, a Rust build (needs `--out
FILE`, else status 2), unused files (`tree::unused`). Errors of kind
`Io` or `Toolchain` (no `rustc`, no target, no profile without
`--force`) are the builder's: status 3 `not vetted: ...`
(`CANNOT`). OK: `ok: ID VERSION: vetted[; FILE, N bytes]`, status 0.
Problems: listed, status 1.

## `dev probe`

`dev/probe.rs`: the answer of the driver's probe ([[probe]]) now, as
pretty JSON, a fixture for `dev test --probe git=FILE.json` or
`system=FILE.json`.

- `git [DIR]`: `git::probe` of the repository holding DIR, `days` in
  UTC (offset 0). `--parts a,b`, `--log N` (default 30).
- `system`: two samples `system::SAMPLE` + 50 ms apart, so shares are
  not zero. `--parts`, `--top N` (default 5).
- DIR or `--log` with `system`, `--top` with `git` → status 2.

## Registry CI: `dev index`, `dev registry-check`

- `index DIR [--out F] [--html F] [--title T]` (title default `ptyrc
  store`): DIR must hold `apps/` (else 4). `index::build` fetches each
  origin; per-version errors are warnings. JSON to `--out` or stdout;
  `--html` renders the page (`page::render`).
- `registry-check BASE HEAD --author NAME [--maintainers F] [--repo
  DIR]`: opens the registry repository (`.git` or bare), reads both
  trees, runs `review` (each changed pointer's commits fetched and
  checked; tier changes by maintainers only; maintainers file lines
  `NAME [tested|approved]`). Status 1 on a problem; `--json` lists them.

Details: [[registry]].

## Tests

- `tests/dev.rs` (`new`, `test`, `run`, the `sdk/` examples; script
  apps need the interpreter module, Rust apps the `wasm32-unknown-unknown`
  target; otherwise skipped with a message).
- `tests/devrust.rs` (one build for cases, concurrent runs; skipped
  without rustc unless `PTYRC_REQUIRE_RUSTC=1`).
- `tests/cases.rs` (`--cases`, `--bless`; `PTYRC_REQUIRE_JS=1` makes a
  missing interpreter a failure).
- `tests/check.rs`, `tests/vet.rs` (status contract; no `HOME`).
- `tests/hosted.rs` (`push`, `build`, stub registry server on
  127.0.0.1; needs `curl`).
- `tests/store_apps.rs` (every shipped store app: check, vet, cases).

## See also

- [[writing-an-app]] — the author's walk-through
- [[app-manifest]], [[app-options]] — what `check` and `test` read
- [[box-headless]] — the runner and its report
- [[registry]] — push protocol, pointer files, review
- [[cli-store]] — installing what was pushed
