# Split: release ready

The package that makes the three repositories fit to show and to keep.
It runs beside the split from the first day, and holds the last gate.

Evidence: `temp/split-review/library.md` (the code), `temp/split-review/docs.md` (the
documents, the CLI, the faces).

## Three metrics

1. **Readable.** Short, sober documents that keep to the essential.
   APIs and comments without the residue of the agents that wrote them.
2. **Maintainable by hand.** One person, without an agent, finds where
   a thing is, changes it, and knows what else must change.
3. **Attractive.** Between a slick tool for terminal people and a
   sober professional one: it shows, it is exact, it does not sell.

## What is wrong today

Not what was expected. Over the whole tree there is one marketing
word, no emoji, no `TODO`. A sober pass was made already. What remains:

| kind | is | measure |
|---|---|---|
| volume | 42 800 lines of prose; the owner wrote 302 | target about 5 900 |
| repetition | each contract is written three to five times (CLI, permissions, manifest, API of the registry) | one home per fact |
| over-compression | sentences with no verb, a pronoun for a subject: "one that moves by itself told" (`driver.rs:2276`). The reader must know the system already. | about one comment in five |
| process residue | `plan/` cited from code (41 places), `twin` (582), sessions, waves, "the owner decides" | zero |
| prose that restates code | maps of modules, lists of fields; they rot at the first rename | removed with the wiki |
| accidental surface | about 680 `pub` items and 550 `pub` fields; a user needs a few dozen. 190 items and 345 fields have no doc line. | a listed API per crate |
| size | `driver.rs` 3 353 lines with one `impl` of 2 800; `Frames::observe` 484 lines; three test files over 2 000; `headless.rs` 3 926 | no file over 1 000, no function over 150 |
| vocabulary | `app` and `Token` mean two things each; preset, support and plugin are one thing; `colour` in comments, `color` in every name | one word per thing |
| CLI | regular on the whole; 15 irregularities: three notations for keys, three for time, flags that differ between verbs | one notation each |
| faces | every picture shows an app; none shows a script driving a terminal | one new recording |

## Style

For every line written from now on, by any package.

1. A sentence has a verb and names its subject. The clipped form
   ("X: Y; Z") is for tables, `--help` and reference lists.
2. A comment says what the code cannot: why, the invariant, the trap.
   It does not restate the line below it.
3. A public item has one doc line that starts with a verb or names
   what the item is. A front page of a crate has a paragraph and one
   example that is also its doctest.
4. Nothing cites `plan/`, a decision number, a session, a date of
   work, a twin, an agent or "the owner".
5. A term is defined once, in the glossary of `ARCHITECTURE.md`: at
   most 15 terms. "Program" is what is wrapped; "client" is what
   connects; "app" is an entry of the table and, in confetti, what the
   store installs; "preset" is support for one TUI. Comments spell
   `color`, as the names do.
6. A README opens with one sentence, a command and a picture; the
   first code block is within 25 lines. A command, then what it does,
   then what you see.
7. No superlative; no adjective that a benchmark would not back. A
   hard thing done is stated as a fact, with its number: "repairs the
   screen without flicker at N MB/s". No emoji; three badges at most.
8. The status line stays honest: "This is a prototype, come back
   later for stability."
9. Second person, present tense; steps in the imperative. Every code
   block runs as pasted, and a test runs it.
10. Dry humour is the owner's. Agents do not write jokes.
11. 80 columns. A document over its budget is cut, not split.

The model texts already in the tree: the owner's `README.md`;
`python/ptyrc/README.md:1-25`; the error and hint of `ptyrc attach`;
`registry/API.md:3-7`; the `justfile`.

## Documents

One home per fact: flags in `--help`; items in rustdoc; the wire in
one file; the HTTP API in one file. The README shows.

| repository | file | for | lines |
|---|---|---|---|
| ptyrc2 | `README.md` | user | 150 |
| | `doc/guide.md`: drive a terminal from the shell and from Python | user | 250 |
| | `doc/protocol.md`: the wire, methods, events, errors | embedder | 600 |
| | `doc/embedding.md`: `run`, `Layer`, `Headless`, presets, draw extensions | embedder | 150 |
| | `ARCHITECTURE.md`: the crates, the run-time picture, repair, frames, heat; the rules that bind; the glossary | maintainer | 300 |
| | `rust/*/README.md`, `python/ptyrc/README.md` | embedder | 40 each; 150 |
| | `AGENTS.md`, `CONTRIBUTING.md`, `CHANGELOG.md`, `plan/intent.md` | | 60, 20, -, kept |
| confetti | `README.md`, `GALLERY.md` | user | 150, 200 |
| | `doc/writing-an-app.md` | app author | 250 |
| | `doc/permissions.md`: what an app may do, what the pop-up asks | user | 150 |
| | `sdk/template/PROTOCOL.md`: the one reference of the app side | app author | 450 |
| | `doc/abi.md`: guest ABI 1, limits, profile | maintainer | 250 |
| | `ARCHITECTURE.md`: the layer, rules, box, store, probe; glossary | maintainer | 300 |
| | SDK, crate and `apps/` READMEs; `AGENTS.md`, `CONTRIBUTING.md`, `CHANGELOG.md` | | as budgeted in `temp/split-review/docs.md`, 3 |
| registry | `README.md`, `API.md` | operator, client author | 150, 220 |
| | `DEPLOY.md`: what `deploy.sh` needs and does, the two steps of root, the way back | the owner | 300 |

About 2 300, 2 900 and 1 600 lines. Today: 42 800.

Removed at the cut, kept by the old tree (`README.md`, 38):
`wiki/for-agents/`, `plan/design.md`, `store-model.md`, `followups.md`,
`notes-app-permissions.md`, `widget-ideas.md`, `interview.md`,
`sessions/`, `handsoff/`. Before that: the rules of `interview.md` and
`design.md` that still bind become one line each in `ARCHITECTURE.md`;
the open entries of `ideas.md` become a `TODO.md` of at most 100 lines
per repository.

## Checks

One script per repository, `scripts/release-check.sh`, run by
`just lint`. It prints a count per line from R0 on, and fails on any
line from the gate on.

**Readable**

- Tracked `*.md`, less the licence, `DEPLOY.md`, templates and
  fixtures: at most 2 500 lines in ptyrc2, 3 000 in confetti, 500 in
  the registry. Each file within its budget.
- `git grep` prints nothing for: `plan/(design|store-model|interview|ideas|followups)`,
  `[Dd]ecision [0-9]`, wikilinks, `\b[Tt]wins?\b` outside the apps,
  `\[(decided|proposed|TBD)\]`, `the owner`, `gitlab\.com/plcp`,
  `(wave|gap) [0-9]+|handoff|this session`.
- In ptyrc2's README and `doc/`: `store|permission|manifest|sandbox`
  appear in the one line that names confetti. In confetti:
  `\bptyrc (store|dev|app|manage)\b` appears nowhere.
- Every relative link and picture resolves; every file of `doc/` is
  referenced.
- `--help`: one notation for keys, one for time; every positional has
  help; `ptyrc --help` fits 60 lines; a snapshot test pins the help of
  every verb.

**Maintainable**

- `#![warn(missing_docs)]` in every library crate of ptyrc2, clippy
  clean. `#![forbid(unsafe_code)]` in `vt`, `core`, `proto`, `presets`,
  `draw`; two `unsafe` sites in `server`, each under a `SAFETY` line.
- No `pub use ...::*`. The public API of each ptyrc2 crate is a
  committed list, `api/<crate>.txt`, compared by a test: a change of
  the surface is a diff the maintainer sees.
- No source file over 1 000 lines, no test file over 1 500, no
  function over 150 lines. Splits are moves: no behaviour changes in a
  commit that splits.
- A test compares the methods, topics and error codes of
  `doc/protocol.md` with `ptyrc_proto`. A change of the wire touches
  one document.
- `git grep -wiE 'grants?|permissions?|tokens?|manifest|sandbox|identity|declares'`
  over ptyrc2 prints an allow-list written in the script.
- The rejected words of the vocabulary appear in no comment.
- `cargo doc --no-deps` without warning; `cargo test --doc` runs one
  example per crate.
- Every crate: `description`, `repository`, `license`, `readme`,
  `keywords`, `rust-version`; `cargo package --list` succeeds. Python:
  `py.typed`, `uv build` of `python/ptyrc` alone.
- `TODO`, `FIXME`: none.

**Attractive**

- README: at most 150 lines, 4 pictures and 3 badges; the first code
  block within 25 lines; every fenced block run by a test.
- ptyrc2 has a picture of its own subject: a script drives vim.
- Four newcomer tests, each done by a fresh agent with the named
  document alone, in a clean Linux container, timed after the build.
  A person's run is noted when there is one:
  - ptyrc2, from the README alone: a script opens vim, types, and
    asserts on the screen. 10 minutes.
  - confetti, from the README alone: confetti over vim, one store app
    installed and started. 5 minutes.
  - confetti, from `doc/writing-an-app.md` alone: `dev new`, a visible
    change, `dev test` green. 20 minutes.
  - registry, from its README: a local server answers `GET /v1/apps`.
    10 minutes.
- The owner has rewritten the two READMEs.

## Packages

Rules and hand-back as in `packages.md`. Paths are given as they are
today; after phase 3 they carry their new names.

| id | package | owns | when | size |
|---|---|---|---|---|
| R0 | `scripts/release-check.sh` printing every count of Checks; Style copied into `AGENTS.md` | the script, `AGENTS.md` | with G0 | S |
| R1 | Surface of `ptyrc-vt`, `ptyrc-proto`, `ptyrc-core`: a facade per crate, no glob, no public module by accident, `missing_docs`, `forbid(unsafe_code)`, `api/<crate>.txt` and its test | `lib.rs` and the doc lines of the three crates | beside track S; `core` after R3 | M |
| R3 | `ptyrc-core` cut to size, moves only: `frames/mod.rs`, `widgets/mod.rs`, `scene/mod.rs`, `Frames::observe`, the three test files; the duplicates (row text, base64, row hash) made one | `rust/ptyrc-core`, alone | beside track S | L |
| R2 | Public face of `ptyrc-server` and `ptyrc-cli`: what is `pub`, `missing_docs`, the API lists; what is left of `driver.rs` cut by subject (connections, requests, events, input, table) | `rust/ptyrc-server`, `rust/ptyrc-cli/src/lib.rs` | after S8 and P3 | L |
| R4 | ptyrc2's documents: `doc/protocol.md` and its test, `doc/guide.md`, `doc/embedding.md`, `ARCHITECTURE.md`, crate READMEs with their doctest | `doc/`, `ARCHITECTURE.md`, `rust/*/README.md` | phase 5 | L |
| R5 | confetti's documents, the same way; `headless.rs`, `options.rs`, `lower.rs`, `deck.rs` and the test files over size cut, moves only | `confetti/doc/`, `confetti/ARCHITECTURE.md`, SDK and `apps/` READMEs | phase 5 | L |
| R6 | Comments and vocabulary: every comment that needs a second reading is rewritten as a sentence; the pointers to `plan/` are replaced by the fact or removed; one word per thing. One crate per commit, no code change. | comments of every crate, each side | after R2, R3, R5; last on the code | M, twice |
| R7 | The CLI as a face: one notation for keys and for time; `--detach`/`--escape`, `-a`, `-t`, `--name`/`-s` made regular; exit status 3 with one meaning; leftovers removed; the snapshot test of `--help` | `rust/ptyrc-cli`, `rust/confetti-cli`, help strings only | after P1 to P3; before the first tag | M |
| R8 | Packaging: manifests, one repository URL, `cargo package --list`, `uv build`, `CHANGELOG.md`, `CONTRIBUTING.md`, `AGENTS.md` each side, `TODO.md` from `ideas.md` | manifests, root files | phase 5 | S |
| R9 | Faces: for each README an outline, a sheet of facts (commands, pictures, links, the benchmark numbers) and a draft; the list of typos of `README.md` and `GALLERY.md`; the recording of `examples/autopilot.py`; the pictures sorted between the two. Then the owner rewrites. | `doc/*.gif`, drafts under `temp/faces/` | phase 5; the owner after | S, and a day of the owner |
| R10 | The gate: `release-check` failing on every line in three repositories; the four newcomer tests; `plan/` and `wiki/` removed; `plan/split/` closed | | phase 8 | S |

The documents of the registry (`README.md`, `API.md`, `DEPLOY.md`)
belong to T3 of `packages.md` and pass the same checks.

Order within the track: R0; R1 and R3 beside the seam; R2 and R7 once
the two programs exist; R4, R5, R8, R9 on the two trees; R6; R10.

## What this package does not do

- It does not rename wire methods, crates or the pilot's functions:
  the rename is `naming.md`, and the wire is left as it is.
- It does not rewrite code for taste. Splits are moves; a behaviour
  change belongs to another package.
- It does not write the READMEs in the owner's place.
