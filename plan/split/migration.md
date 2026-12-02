# Split: migration

Seven phases. 1 to 4 happen in this repository, one workspace, the
tests green at each commit. 5 cuts. 6 and 7 are per repository.

Every phase ends on its check. A phase whose check fails is not left.

## 0. Ground

- Record the baseline: `cargo test --workspace`, `uv run pytest`,
  `just lint`, the `scripts/e2e-*.sh`, `scripts/bench.sh`. Kept in
  `temp/`; the numbers of `bench.sh` are the bound of phase 1.
- Fix or list what fails before anything moves.
- The owner creates the empty repositories `pcplpc/confetti`,
  `pcplpc/confetti-registry`.

Check: a baseline exists; every later failure is new.

## 1. The seam

`seam.md`. In `ptyrc-server`, one owner.

1. `Layer`, `Lx`, `Before` with defaults; `run` takes a layer; no
   behaviour changes.
2. New crate `rust/confetti-driver`, empty layer, linked by the CLI.
3. Move, one commit each, tests green: `auth` and the check; own
   objects; cut answers; host functions and their workers; the pop-up
   and held starts; `app.start {store}` and `app.enrol`; the pointer of
   an effect; the surface that follows its pane (or keep: README,
   15).
4. After the second move: the trait holds, or the fallback of
   `seam.md` is taken. Told to the owner.
5. Reduce `apps.rs` to the bare table.
6. `ptyrc-server/Cargo.toml` loses `ptyrc-store`, `ptyrc-probe`,
   `ptyrc-rules`.
7. Tests of the seam itself, with toy layers.

Check:

- `cargo tree -p ptyrc-server` names none of the three.
- `grep -rE 'grant|permission|manifest|token|store' rust/ptyrc-server/src`
  finds nothing of the app system.
- The whole suite passes unchanged in what it asserts.
- `bench.sh`: throughput and key latency within noise of phase 0.

## 2. Two programs

1. `ptyrc-cli`: `src/lib.rs` (verbs, `Common`, `Fail`, an entry that
   takes extra verbs) and a thin `main.rs`.
2. New crate `rust/confetti-cli`, bin `confetti`: the ptyrc verbs by
   the library, and `app`, `store`, `dev`, `manage`; `run` and `tmux
   attach` with the confetti layer, the hotkey, the four effects.
3. `ptyrc run`: no layer, no hotkey unless `--hotkey CMD`; `shapes` and
   `bigtext` only. `ptyrc manage`: the plain verbs.
4. `ptyrc-cli/Cargo.toml` loses `ptyrc-store`, `ptyrc-probe`, the four
   draw crates. Tests follow their code; those that span are split.
5. `python/ptyrc/_wire.py` and `ptyrc-proto` lose the automatic `auth`.
   `confetti-box` sends it as a call.
6. `plugins/client-apps/python` removed; `examples/` written
   (`architecture.md`, Examples) and run by a test.
7. `scripts/install.sh` split in two.
8. The git registry retired (`README.md`, 17). Removed: `registry/`
   but `API.md`; a registry named by `url` or `path` in `store.toml`
   (`sync.rs`, that part of `registry.rs`); `dev entry`, `dev
   registry-check`, `dev index`; their tests; the Registry section of
   `plan/store-model.md` marked superseded. Kept: `api`, the default
   `store.ptyrc.top`. The index of a server is cached as pointer files
   today (`registry.rs`): that format stays, as a cache, or is
   replaced; seen when the code is cut. Tests that used a directory
   registry as a fixture move to a local server or a canned index.

Check:

- `cargo tree -p ptyrc-cli` names no crate bound for confetti.
- `ptyrc` built alone drives vim: the e2e of frames, heat, render, tmux
  pass with it.
- `confetti` passes every test of the store, the apps, the menu.
- `ptyrc text -s NAME` reads a session started by `confetti run`.

## 3. The rename

`naming.md`. Mechanical: `git mv`, then the names in code, manifests,
SDK, template, tests, the 31 apps. One commit per row of the table
where it can be; the manifest name and the import module each alone.

Check:

- The suite passes.
- `grep -rI ptyrc` over the confetti-bound paths finds only: the
  `ptyrc-*` crates depended on, the kept environment, the socket
  directory, prose that names the library.
- `grep -rI confetti` over the ptyrc2-bound paths finds only prose and
  the example of a layer name.

## 4. Two trees in one

Arrange the repository as the two it will be, so the cut is a
directory each:

```
/            ptyrc2 as it will be
/confetti/   confetti as it will be: its own Cargo workspace, README,
             AGENTS.md, justfile, plan/, wiki/, doc/
```

- `confetti/Cargo.toml` names the ptyrc crates by `path = "../rust/..."`
  for now.
- Documents split (`architecture.md`, Documents). `plan/design.md`
  split by section, each half still binding for its side.
- `registry/API.md` is left where it is until the cut.

Check: each workspace builds and tests from its own root, with its own
`just test`. Nothing in `/` but `plan/split/` names a path under
`/confetti/`.

## 5. The cut

Outside this tree, on fresh clones. Nothing is pushed without the
owner's word, each repository in turn.

1. **ptyrc2**: tag `v2.1.0` on the last commit of phase 4.
2. **confetti**: fresh clone; `git filter-repo` keeping `confetti/` and
   the earlier paths of what it holds (`rust/ptyrc-{rules,store,probe,
   box}`, `sdk/`, `plugins/store-apps/`, the four draw crates,
   `GALLERY.md`), `confetti/` made the root. Then one commit: the
   `path` dependencies become `git = ".../ptyrc2", tag = "v2.1.0"`.
   Build, test, push.
3. **confetti-registry**: in the `registry-server` repository, files
   moved under `server/`; one `API.md`; units and variables renamed.
   Test, push. The deployed server: `DEPLOY.md` gains the step by step
   of the rename, each step with its check; done by the owner.
4. **ptyrc2**: one commit removes `confetti/` and `registry/`; README
   points to the two. Tag `v2.1.1`.

Check:

- Three fresh clones, each alone on a clean machine: build, test, lint.
- `confetti` builds with no sibling checkout.
- `confetti store ls -a` and `confetti dev push` against the deployed
  registry.

## 6. Living apart

- **Versions.** `ptyrc2` tags; `confetti` pins a tag. While a
  prototype, any tag may break; the tag's notes say what.
- **Development across both.** A sibling checkout and, in confetti,
  an uncommitted `[patch."https://github.com/pcplpc/ptyrc2"]` to its
  paths. Written in confetti's `AGENTS.md`.
- **CI**, each repository: build, test, lint. `confetti` also: once
  against its pinned tag, once against `ptyrc2` main, the second
  allowed to fail and told. `confetti-registry`: its tests; the
  client's tests in `confetti` run a server of a named tag.
- **The seam's contract**: a change to `Layer` or to the wire is made
  in ptyrc2 with its test, tagged, then taken by confetti.

Check: a change that needs both sides is made once, end to end, by
the written procedure.

## 7. Two faces

- **ptyrc2 README**: what it is in one sentence; a pilot script of ten
  lines; what is hard and done (the model, repair without flicker,
  frames, heat, placement); the crates one by one; the protocol; the
  embedding. No store, no gallery; one line: "apps on your terminal:
  confetti".
- **confetti README**: the pictures, the gallery, the store, how to
  write an app. "Built on ptyrc2."
- `wiki/`, `AGENTS.md` each side; `divergences.md` emptied or redone.
- `plan/split/` closed: what was done, what departed from this plan.

Check: a reader of the ptyrc2 README alone can drive a terminal from a
script and never meets the word store.

## Order and size

1 is the work; the rest follows from it. 2 depends on 1; 3 on 2; 4 on
3; 5 on 4. 6 and 7 may start with 4.

| phase | size | may be shared among agents |
|---|---|---|
| 1 | large | no: one owner of `driver.rs` |
| 2 | medium | by verb, after the library exists |
| 3 | medium | by row of the table |
| 4 | small, but for the documents | documents by side |
| 5 | small | no |
| 6, 7 | small | yes |
