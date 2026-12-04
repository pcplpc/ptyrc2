# Split: migration

Eight phases. 0 to 5 happen in this repository, one workspace, the
tests green at each commit. 6 cuts. 7 and 8 are per repository.

Every phase ends on its check. A phase whose check fails is not left.
The packages of each phase, their files and their sizes:
`packages.md`.

```
0 ground
1 the seam ------------+   beside it: confetti-side preparation (C),
2 two programs         |   the library's surface (R1, R3)
3 the rename           |
4 headless, recorder   |
5 two trees in one     +-- documents distilled (R4, R5)
6 the cut
7 living apart
8 release
```

## 0. Ground

- Record the baseline: `cargo test --workspace`, `uv run pytest`,
  `just lint`, `scripts/e2e-*.sh`, `scripts/bench.sh`, and the two
  suites outside them: `sdk/rust/tests` and the pytest of
  `registry-server`. Kept in `temp/`. The numbers of `bench.sh` are the
  bound of phase 1.
- Fix or list what fails before anything moves.
- Freeze `plan/design.md` and `wiki/for-agents/`: a line at the top of
  each says so; the rule that the wiki follows the code is suspended.
  The refactoring does not pay for 22 000 lines it will remove.
- Census: every test of `rust/ptyrc-cli/tests` and of Python is marked
  ptyrc2, confetti or both, in `plan/split/tests.md`.
- The owner: creates the empty repositories `pcplpc/confetti` and
  `pcplpc/confetti-registry`; commits or discards the pending changes
  of `registry-server`.

Check: a baseline exists; every later failure is new.

## 1. The seam

`seam.md`. Track S: one writer on `driver.rs`, nine packages in order.

1. Ground: `NOWHERE` to `ptyrc-core`, `METHODS` to `ptyrc-proto`.
2. `Layer`, `Lx`, `Req` with defaults; `run` takes a layer; one choke
   point for events; tests with toy layers. No behaviour changes.
3. The layer is built as `ptyrc-server/src/confetti/`, against the
   public trait. Moves, tests green at each: identity and the check;
   own objects and cut answers, together; host functions and their
   workers; starts, the pop-up, the store; the pointer of an effect;
   the surface that follows its pane.
4. **After the second move the trait is proven or not.** Told to the
   owner either way. If not, the plan stops there.
5. `apps.rs` reduced to the bare table. `src/confetti/` becomes
   `rust/confetti-driver` in one commit; `ptyrc-server/Cargo.toml`
   loses `ptyrc-store`, `ptyrc-probe`, `ptyrc-rules`.

Beside it, off `driver.rs`: the git registry retired; one constant for
the manifest name and one for the import module; the tier `shipped`
removed for the bundle of the installer; the tests against drift of `confetti-rules`; `ptyrc-cli`
made a library; the surface of `ptyrc-vt`, `ptyrc-proto`, `ptyrc-core`.

Check:

- `cargo tree -p ptyrc-server` names none of the three crates.
- `grep -rE 'PTYRC_TOKEN|Grants|Permission|Identity|Declared|Degree|manifest|ptyrc_(store|rules|probe)' rust/ptyrc-server/src`
  prints nothing.
- The whole suite passes, unchanged in what it asserts.
- The e2e scripts pass with no layer.
- `bench.sh`: throughput and key latency within noise of phase 0,
  measured after the second move and at the end.

## 2. Two programs

1. `ptyrc-cli`: a library (`Program`, `Verb`, `dispatch`) and a thin
   `main.rs`. New crate `rust/confetti-cli`, bin `confetti`: the ptyrc
   verbs by the library, and `app`, `store`, `dev`, `manage`.
2. `store`, `dev` and their tests go to `confetti-cli`.
3. `app`, the menu and the hotkey start store apps only: the eight call sites of `ptyrc-app` are rewritten on
   manifests.
4. `ptyrc run`: no layer, no hotkey unless asked, `shapes` and
   `bigtext` only, no `--app`. `ptyrc manage`: the plain verbs.
   `ptyrc-cli/Cargo.toml` loses every crate bound for confetti.
5. `python/ptyrc` and `ptyrc-proto` lose the automatic `auth`;
   `confetti-box` sends it as a call. The Python tests of the app
   system are ported to Rust in confetti.
6. `examples/` written and run by a test; then
   `plugins/client-apps/python` removed.
7. Scripts and `install.sh` split in two; confetti's installs the
   twelve preinstalled apps and writes their answers.

Check:

- `cargo tree -p ptyrc-cli` names no crate bound for confetti.
- `ptyrc` built alone drives vim: the e2e of frames, heat, render,
  tmux pass with it.
- `confetti` passes every test of the store, the apps, the menu.
- `ptyrc text -s NAME` reads a session started by `confetti run`.
- `git grep -n 'ptyrc-apps\?\b'` prints nothing outside `plan/`.

## 3. The rename

`naming.md`. Mechanical, but the rows share files: one script per row
is written and reviewed, then one agent applies them in order, the
suite green after each. The presets and the draw crates are merged in
the same phase.

Check:

- The suite passes.
- `git grep -I ptyrc` over the confetti-bound paths finds only: the
  `ptyrc-*` crates depended on, the kept environment, the socket
  directory, prose that names the library.
- `git grep -I confetti` over the ptyrc2-bound paths finds only prose
  and the example of a layer name.
- 7 crates on the ptyrc2 side, 7 on the confetti side and the SDK.

## 4. Headless and recorder

`architecture.md`, Headless and recorder. Done here, while one
workspace compiles both sides, and before the cut.

1. `ptyrc_server::Headless`, with `Lx` served outside the loop.
2. `confetti-box --headless` on it; `headless.rs` reduced to the
   report.
3. `ptyrc_server::record`, `ptyrc record`, `confetti dev record`;
   `record.py` reduced to the walk over the registry.

Check:

- Every app case and `sdk/rust/tests` give the report they gave.
- `confetti-box` names `Frames`, `Scene`, `Widgets`, `Vt` nowhere.
- The same tape recorded twice gives the same bytes.

## 5. Two trees in one

Arrange the repository as the two it will be, so that the cut is one
directory each:

```
/            ptyrc2 as it will be
/confetti/   confetti as it will be: its own Cargo workspace, README,
             AGENTS.md, justfile, doc/
```

- `confetti/Cargo.toml` names the ptyrc crates by `path = "../rust/..."`
  for now.
- The documents are distilled into the target set of `release.md`,
  each side its own. `plan/` and `wiki/` are still there, frozen.
- `registry/API.md` is left where it is until the cut.

Check: each workspace builds and tests from its own root, with its own
`just test`. Nothing in `/` but `plan/split/` names a path under
`/confetti/`.

## 6. The cut

Fresh history (`README.md`, 38): each repository starts from one
commit. This tree is not rewritten; it stays local, the archive. The
agents prepare under `temp/cut/` and push nothing. The owner pushes.

1. **ptyrc2**: the tree of phase 5 less `confetti/`, `registry/`,
   `wiki/` and `plan/` but `plan/intent.md`, copied to a new
   repository. One commit, tag `v0.2.1`. Built, tested, linted alone.
   The owner force-pushes it over `pcplpc/ptyrc2`, with the tag.
2. **confetti**: `confetti/` copied to a new repository as its root;
   the `path` dependencies become `git = ".../ptyrc2", tag = "v0.2.1"`.
   One commit, tag `v0.2.1`. Until ptyrc2 is pushed it is built with
   the `[patch]` of phase 7; after, with none. The owner pushes.
3. **confetti-registry**: the tree of `registry-server`, files under
   `server/`, one `API.md`, renamed, `deploy.sh`. One commit, tag
   `v0.2.1`. Tested. The owner pushes.
4. **The deployed server**, by the owner: `deploy.sh check HOST`, then
   `deploy.sh HOST`. It backs up, tears down what is there, installs
   under one user with no root, pushes the 29 apps, and asks the public
   address. Each step prints its check and stops when it fails. Run
   again, it gives the same store.
5. **The bundle**: the installer of confetti packs the twelve
   preinstalled apps at the revisions the store now lists
   (`README.md`, 45).

Check:

- Three fresh clones, each alone in a clean container: build, test,
  lint.
- `confetti` builds with no sibling checkout.
- `confetti store ls -a` lists 29 apps; an installed confetti starts
  `app cat` with no pop-up and no network.
- No commit of the three names `plan/sessions`, `handsoff` or `wiki/`.

## 7. Living apart

- **Versions.** `ptyrc2` tags; `confetti` pins a tag. Before `1.0.0`
  any tag may break; `CHANGELOG.md` says what.
- **Development across both.** A sibling checkout and, in confetti, an
  uncommitted `[patch."https://github.com/pcplpc/ptyrc2"]` to its
  paths. Written in confetti's `AGENTS.md`.
- **No CI.** `just check` in each repository: build, test, lint,
  `release-check`; run before each tag. In confetti, `just check-main`
  runs the same against a sibling checkout of `ptyrc2` main. The tests
  against drift (`seam.md`) are part of both. The tests of the
  registry's client run a server of a named tag.
- **The seam's contract**: a change to `Layer` or to the wire is made
  in ptyrc2 with its test, tagged, then taken by confetti.

Check: a change that needs both sides is made once, end to end, by the
written procedure.

## 8. Release

`release.md`: the surface, the documents, the faces, the check script.
Its early packages run from phase 1; its gate is here.

Check: `scripts/release-check.sh` passes in each repository; the four
newcomer tests pass, each by a fresh agent in a clean container; the owner has rewritten the two READMEs.
`plan/split/` is closed with thirty lines on what was done and what
departed from this plan, then removed.
