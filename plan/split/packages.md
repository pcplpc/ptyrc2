# Split: work packages

The work of `migration.md`, cut for teams of agents. A package has one
owner, a set of paths that are its own while it runs, a check, and a
size (S: a session; M: two or three; L: more, or risky).

The release-ready packages (track R) are in `release.md`.

## Rules for every package

- Read `AGENTS.md`, `plan/split/README.md`, the file of this plan that
  the package cites, and the section of `temp/split-review/` behind it.
- Touch the paths the package owns. A needed change elsewhere is asked
  of its owner, or noted in the hand-back.
- The suite is green at each commit. A test is moved or split, never
  weakened; a changed assertion is named in the commit message.
- No new prose in `wiki/` or `plan/design.md`: they are frozen.
- New comments and documents follow `release.md`, Style, from the
  first line. The release track does not clean up after this one.
- Hand-back: what was done, what was not, what departed from the plan
  and why, what the next package must know. Twenty lines.

## Tracks

| track | is | writers |
|---|---|---|
| G | gates: ground, the owner's steps, the cut | the manager, the owner |
| S | the seam | one at a time, in order |
| C | preparation of the confetti side | parallel |
| P | the two programs | P0 alone, then parallel |
| N | the rename | scripts in parallel, one applier |
| H | headless and recorder | in order |
| T | two trees, the cut, the registry | in order |
| R | release ready (`release.md`) | parallel, but one writer on `ptyrc-core` |

```
G0 -+- S0 - S1 - S2 - S3 - S4..S7 - S8 -+- P1..P6 - N2 -+- H1 - H2 - H3
    |        \                          |               |
    |         P0 -----------------------+               +- T1 - T2 - T3
    +- C1 C2 C3 C4 ------------- N1 ----+
    +- R1 R3 (off driver.rs) ... R2 R4 R5 ... R6 R7 R8 R9
```

## G: gates

| id | package | who | check |
|---|---|---|---|
| G0 | Ground: baseline of every suite and of `bench.sh`; `plan/split/tests.md`, the census of tests; freeze line on `design.md` and the wiki | one agent | `migration.md`, 0 |
| G1 | The empty repositories `pcplpc/confetti` and `pcplpc/confetti-registry` created. (The pending `registry-server` changes: done.) | the owner | they exist |
| G2 | The trait is proven: read the hand-back of S3 | the owner | go, or stop |
| G3 | The cut is pushed: `ptyrc2` by force over the old history, the two others new | the owner | `migration.md`, 6 |

## S: the seam

One writer on `rust/ptyrc-server/src/driver.rs` from S1 to S8. Source:
`seam.md`, `temp/split-review/seam.md` (the gaps G1 to G14, section 7).

| id | package | owns | check | size |
|---|---|---|---|---|
| S0 | `NOWHERE` to `ptyrc-core`; `METHODS` to `ptyrc-proto`; named keys exported from `grab` | `rpc.rs`, `hints.rs`, `grab.rs`, `ptyrc-rules/src/lower.rs`, `ptyrc-proto` | suite | S |
| S1 | The trait: `layer.rs`, `Lx`; engine and layer threaded through `emit`, `respond`, `accept`, host input, `wait`; one choke point for events; the queue rule of `Lx::call`; toy layers | `layer.rs`, `driver.rs`, `tests/layer.rs` | suite unchanged; five toy layers; bench | L |
| S2 | Identity: `auth`, the check, `hears` and `on_event`, `hello` | `src/confetti/{identity,check}.rs`, `grants.rs`, `driver.rs` | suite | M |
| S3 | Own objects and cut answers, one move | `own.rs`, `lower.rs`, `driver.rs` | suite; bench; **G2** | L |
| S4 | Host functions and their workers | `hostfn.rs`, `hostio.rs`, `storage.rs`, `files.rs` | suite | M |
| S5 | Starts: the pop-up, `app.start {store}`, `app.permissions`; the environment of an entry; removed: `app.enrol`, `declares` on an argv, the identity `native/`, `foreground`, the declared apps of `Config::apps` | `asks.rs`, `popup.rs`, `permissions.rs`, `store.rs`, `apps.rs`, `driver.rs` | suite | L |
| S6 | The pointer of an effect | `nozzle.rs` | suite | S |
| S7 | The surface that follows its pane; the bare `app.move` | `heir.rs`, `driver.rs` | suite | M |
| S8 | The bare table; `src/confetti/` becomes `rust/confetti-driver`; `Cargo.toml` loses three crates; the e2e scripts with no layer | `apps.rs`, `Cargo.toml`, the one site of `ptyrc-cli` that builds the layer | `migration.md`, 1 | M |

S4, S6 and S7 are independent once S3 is in; they stay serial because
each edits `driver.rs`.

## C: preparation of the confetti side

None touches `ptyrc-server`. All may start after G0. Source:
`temp/split-review/confetti.md`.

| id | package | owns | check | size |
|---|---|---|---|---|
| C1 | The git registry retired: `review.rs`, `page.rs`, `index::build`, the git arm of `sync.rs`, the keys `url` and `path`, `dev entry`, `dev index`, `dev registry-check`, `registry/` but `API.md`. The five tier tests use a canned index. | `rust/ptyrc-store`, `rust/ptyrc-cli/src/dev/registry.rs`, the `registry` parts of `dev.rs` and `store.rs`, `registry/` | suite; `store ls -a` against the default server | M |
| C2 | One constant for the manifest file name, one for the import module | `ptyrc-store`, `ptyrc-box` | suite; each literal appears once | S |
| C3 | The tier `shipped` removed. The installer carries the twelve preinstalled apps, installs them by the ordinary path with the store's origin, and writes their answers. The suite reads the trees of `apps/` directly. | `ptyrc-store/src/{shipped,install}.rs`, `scripts/install.sh`, the tests that name `shipped` | an installed binary with no source tree starts `app cat` with no pop-up; `store rm cat` removes it; the bundle equals what the store lists | M |
| C4 | Against drift: the gate test compares with `ptyrc_proto::METHODS`; sample answers shipped by ptyrc2 and cut at each degree; audit of `Cut::Mark` (after S0) | `ptyrc-rules`, fixtures under `rust/ptyrc-server/tests/` | new tests | M |

## P: two programs

Source: `temp/split-review/programs.md`. P0 starts when S1 is in; P1 to P6 start
when S8 and P0 are in.

| id | package | owns | check | size |
|---|---|---|---|---|
| P0 | `ptyrc-cli` as a library: `Program`, `Verb`, `Common`, `Fail`, `dispatch`, `exit`, a thin `main.rs`; skeleton of `rust/confetti-cli` | `rust/ptyrc-cli/src/{lib,main}.rs`, `rust/confetti-cli` | suite; `confetti --help` lists every verb | M |
| P1 | `store`, `dev` and their nine test files to `confetti-cli` | `src/{store,storeapp}.rs`, `src/dev/`, their tests | suite | L |
| P2 | `app`, the menu, the hotkey on store apps only; no `ptyrc-app`, no `--cmd` | `src/apps.rs`, `src/manage/{menu,ui,catalog,favorites,overlay,tty}`, their tests | suite; the menu starts each of the 29 apps, installed | L |
| P3 | Plain ptyrc: `run` and `tmux attach` with no `--app`, `manage`, `tmux`; Cargo dependencies; the seven plain test files and the plain half of the five that span | `src/{verbs,tools,replay,tmux,plugins}.rs`, `src/manage/mod.rs`, `Cargo.toml`, tests | `migration.md`, 2, first two checks | M |
| P4 | The token leaves the pilot and `ptyrc-proto`; `confetti-box` calls `auth`; `py.typed`; docstrings on the 56 bare names | `python/ptyrc`, `ptyrc-proto/src/{session,client}.rs`, `ptyrc-box/src/main.rs` | suite; C2 of `release.md` | S |
| P5 | The Python tests of the app system ported to Rust: degrees, token, nozzle | `rust/confetti-cli/tests/`, then `python/ptyrc/tests/{test_apps,test_degrees}.py` removed | the ported tests assert what the old ones did | M |
| P6 | `examples/` written and run by a test; then `plugins/client-apps/python` and its lines of `pyproject.toml` removed; scripts, the two `install.sh`, the justfile | `examples/`, `plugins/client-apps`, `scripts/`, `justfile`, `pyproject.toml` | `migration.md`, 2, last check; `just install` each side | M |

P6 removes the twins last: P2, P3 and P5 must be in.

## N: the rename

Source: `naming.md`, `temp/split-review/confetti.md`, 2.

| id | package | owns | check | size |
|---|---|---|---|---|
| N1 | One script per row of `naming.md`, each with a dry run and the grep that proves it; the merge of the presets and of the draw crates as two more. Written in parallel, reviewed, not applied. | `temp/rename/` | each dry run reviewed | M |
| N2 | One agent applies them in order, the suite green after each; case files blessed; the interpreter rebuilt | the whole tree, alone | `migration.md`, 3 | M |

Nothing else runs during N2.

## H: headless and recorder

Source: `architecture.md`, Headless and recorder; `temp/split-review/confetti.md`,
1.3. After S8; best before T1.

| id | package | owns | check | size |
|---|---|---|---|---|
| H1 | `ptyrc_server::Headless`: the screen side with no pty and no socket; `Lx` served outside the loop; its tests | `rust/ptyrc-server/src/headless.rs`, `layer.rs` | a toy layer behaves the same in both; determinism test | L |
| H2 | `confetti-box --headless` on it; `headless.rs` reduced to the report, in files under 1 000 lines | `rust/confetti-box` | every app case and `sdk/rust/tests` unchanged | L |
| H3 | `ptyrc_server::record`, `ptyrc record`, `confetti dev record`; `record.py` reduced to the walk and the encoding (`rsvg-convert`, Pillow) | `rust/ptyrc-server/src/record.rs`, one verb each side, `registry-server/record.py` | the same tape twice gives the same bytes; a GIF of each of the 29 apps | M |

## T: two trees, the cut, the registry

| id | package | owns | check | size |
|---|---|---|---|---|
| T1 | Two trees in one: `/confetti/` with its workspace, justfile, `AGENTS.md` | root manifests, `confetti/` | `migration.md`, 5 | M |
| T2 | The cut: three trees copied out, one commit each, built and tested alone. Nothing is pushed; the owner pushes (G3). | `temp/cut/` | `migration.md`, 6 | M |
| T3 | The registry: files under `server/`, one `API.md`, the rename, no root (`systemd --user`, rootless podman, one home); `deploy.sh HOST` with `check`, `--dry-run`, each step with its check: back up, tear down, install, push the 29 apps, ask the public address; `DEPLOY.md` for what the script needs and the two steps of root. The owner is new to operations. | `registry-server/` | its pytest; `deploy.sh` run twice in a row on a spare machine or container gives the same store | L |
| T4 | Living apart: `just check` each side, the `[patch]` procedure, one change made across both by it | `justfile`, `AGENTS.md` each side | `migration.md`, 7 | S |

## Teams

A proposal for four teams, each a pilot and its agents.

| team | first | then |
|---|---|---|
| Seam | S0 to S8, nothing else | H1 |
| Confetti | C1 to C4 | P1, P2, P5, H2, H3 |
| Library | P0; R1, R3 of `release.md` | P3, P4, P6 |
| Release | G0; `release.md` R0 | N1, R2, R4 to R9, T3 |

N2, T1 and T2 are done by the manager with one agent, all teams idle.

Load: the suites are sensitive to it. At most two agents run tests at
once on one machine; read-only work is not counted.
