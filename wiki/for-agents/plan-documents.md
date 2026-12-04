# Plan documents

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

A map of `plan/`: what each document is, what it is authoritative for,
and how the documents relate to the code and to each other. Read it to
know which file settles a question and which is only history.

Sources: `plan/*.md`, `plan/handsoff/`, `plan/sessions/` (listing),
`plan/.gitignore`, `AGENTS.md`.

## Order of authority

1. **The code** — what exists. This wiki describes the code; where a
   document disagrees, the code is the fact and the document is stale
   (each page lists such cases under "Divergences").
2. **`plan/design.md`** — the binding contract: names are binding,
   signatures may grow. A behaviour change updates the paragraph that
   states it.
3. **`plan/interview.md`** (and `plan/sessions/19112026-01-wrap-up/answers.md`)
   — the owner's decisions; not reopened by agents.
4. **`plan/store-model.md`** — the reasons and plan behind the store,
   sandbox and permissions; `design.md` holds what exists.
5. **`plan/followups.md`** — what is left open, as of 2026-11-23.
6. **`plan/ideas.md`, `plan/widget-ideas.md`,
   `plan/notes-app-permissions.md`** — backlog and notes; not
   commitments.
7. **`plan/handsoff/`, `plan/sessions/`** — history of agent sessions.

`AGENTS.md` (root) points agents to `intent.md`, `design.md` and
`interview.md` first.

## Documents

| file | lines | what it is | authoritative for |
|---|---|---|---|
| `intent.md` | ~140 | the owner's brief of 2026-11-12, verbatim, then a digest: goals, concepts (raw, extended, dynamic frame; heatmap; candidate pool; magic draw), constraints, layout, what was inherited from ptyrc 1 | why the project exists; the original concepts |
| `design.md` | ~3000 | the contract shared by all packages | names, behaviour, protocol, CLI, error statuses, tests list |
| `interview.md` | ~340 | decisions taken with the owner, dated, by session | product decisions (rendering by repair, plugins as Rust crates, apps and manager, `-s auto`, `screen.shape`, migration, clean slate, after the migration) |
| `store-model.md` | ~1240 | plan of the store model (2026-11-17/18): threat, decisions, why WebAssembly, model, tiers of authoring, permissions, manifest, install, registry, migration, code, tests, milestones, TBD | the reasons for the sandbox and permission design; milestone status |
| `notes-app-permissions.md` | ~140 | first notes on app permissions (2026-11-15); superseded where `store-model.md` differs | the problem statement; what each shipped app asks |
| `followups.md` | ~160 | everything left open by the sessions of 2026-11-20 to 23: for the owner to decide, left to do, not found, closed, of note | open questions and pending work |
| `ideas.md` | ~750 | backlog by session and theme; `[owner]` marks the owner's | ideas not yet taken; `KNOWN` defects of real TUIs ("Real TUIs" section, which `scripts/e2e-tuis.sh` marks `KNOWN`) |
| `widget-ideas.md` | ~400 | widget brainstorm (2026-11-13) with the owner's verdicts | which widget apps were wanted |

### `design.md` sections

`Layout`, `Vocabulary`, `Rendering: pass-through and repair`,
`ptyrc-vt`, `ptyrc-core: frames` (raw, extended, dynamic frame,
heatmap, placement, pool and gating), `ptyrc-core: scene` (effects,
layers), `ptyrc-core: widgets` (declared/shown/set, borders, layout,
modal, asking and focus, hidden owners, events), `Apps and the manager`
(table, methods, pause, move, hotkey, modal widgets, `ptyrc manage`),
`Plugins`, `Tools` (tapes, hands), `Protocol` (permissions, and the
method reference), `CLI` (tmux, errors), `Python` (`ptyrc.ui`),
`Tests`. Grep it; do not read it whole. Each wiki page cites the
sections it derives from ([[glossary]] for the vocabulary).

### `interview.md` sections

Dated entries: first session (rendering, cursor trail, ideas file, git,
plugins), later sessions (confetti flags, apps, flower, fishes, snake,
bricks, blocks), widgets (2026-11-13), manager, interactive widgets and
`-s auto` (2026-11-17), `screen.shape` (2026-11-18), "Before the
migration" (2026-11-20), "Clean slate" (2026-11-21), "After the
migration" (2026-11-23).

### `followups.md`, "For the owner to decide" (as of 2026-11-23)

Among others: whether to remove the Python twins of the migrated apps
(`ptyrc app NAME` starts the twin; the store app is `ptyrc app
ptyrc/NAME`); `Cargo.lock` modified and not committed; the pre-commit
hook that stashes unstaged files; tint sprites with no layer; anchors
shown by `draw.list` below `shape`; `minimap` at scale
(`FrameConfig::max_lines` 50,000). Read the file for the full list.

## `handsoff/`

`YYYYMMDDTHHMMSSZ-next-steps.md`: a handoff written at the end of a
session for the next one. Nine files, 2026-11-12 to 2026-11-23. The
later ones are titled by phase ("before the migration of the apps",
"the migration of the apps", "after the migration", "after the polish
of the migrated apps"). Content: the state at the end (commits, what
passed, what was not run), what the session learned about piloting
agents, what is left. The latest, `20261123T160747Z-next-steps.md`,
is the starting point of any new session; `followups.md` consolidates
the open items of the last four.

## `sessions/`

Working directories of multi-agent sessions, named `DDMMYYYY-NN-topic`:
`19112026-01-wrap-up`, `20112026-01-store`, `20112026-02-ready`,
`20112026-03-prep`, `22112026-01-migration`, `23112026-01-polish`.

`plan/.gitignore` holds `sessions`: new files there are not tracked;
files committed before the rule stay tracked (most of the first five
directories); `23112026-01-polish/` is untracked. Kinds of content:

- `rules.md` — rules binding every agent of the session (they chain:
  each names the earlier ones). Git and build practice summarised in
  [[conventions]].
- `handover.md`, `report.md`, `questions.md`, `answers.md`,
  `todolist.md` — session coordination; `19112026-01-wrap-up/answers.md`
  holds owner decisions.
- `final.txt` — output of the end-of-session full check; `full.sh` —
  the script that made it ([[build-test-lint]]).
- `audit/` (`migration-plan.md`, `catalog.json`, `check.txt`),
  `manifest/drafts/NAME/` — the migration plan of the Python apps to
  store apps and draft manifests.
- Per-agent scratch directories (`cat-1`, `decks-train`, `wave1-fishes`,
  ...) with `env.sh`, timing scripts, and `twin.py`: the generators of
  the twin hashes (`twin.js`, `twin.json`, `world.txt`) the store apps
  test against ([[testing]], [[store-apps]]).
- `twins-removal.md` — what removing the Python twins would consist of.
- `proof/`, `design/`, `briefs-old/`, `sdk-js/` — evidence and drafts.

These are history: useful to find why something was done, not a
description of the present code.

## Other plan-like documents outside `plan/`

- `rust/ptyrc-box/README.md` — the ABI of store apps and the box CLI.
- `rust/ptyrc-store/README.md`, `BUILD-PROFILE.md` — store API, build
  sandbox.
- `rust/ptyrc-rules/README.md`, `rust/ptyrc-probe/README.md`.
- `sdk/template/PROTOCOL.md` — the app protocol as an app author sees it
  (held to the code by `ptyrc-box/tests/protocol.rs`).
- `plugins/store-apps/README.md` — guide for shipped store apps and the
  harness.
- `registry/README.md`, `registry/API.md` — the registry and its server
  API.

## See also

- [[conventions]] — the rules distilled from `AGENTS.md` and the session rules
- [[overview]] — the project as the intent describes it
- [[glossary]] — the vocabulary of `design.md`
