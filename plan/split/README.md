# Plan: the split

Planned with the owner, 2026-12-02. One repository becomes three.

| repository | is | for |
|---|---|---|
| `pcplpc/ptyrc2` | the library: terminal model, frames, scene, driver, protocol, pilot | whoever drives a terminal |
| `pcplpc/confetti` | the confetti terminal: apps, permissions, sandbox, store client, SDK | whoever wants apps on their terminal |
| `pcplpc/confetti-registry` | the store's server side | whoever hosts a store |

`ptyrc2` is used without `confetti`. `confetti` is built on `ptyrc2`.
`confetti-registry` shares no code with either: an HTTP API.

Files:

- `architecture.md`: the three repositories, what goes where.
- `seam.md`: the cut through `ptyrc-server`, the one hard part.
- `naming.md`: the rename.
- `migration.md`: the phases, each with its check.

Marks, as in `plan/store-model.md`: **[decided]** by the owner;
**[proposed]** the plan's choice, the owner's to overturn; **[TBD]**
left open.

## Decided

2026-12-02:

1. **Embed and seam.** `confetti` is its own binary linking the
   `ptyrc2` crates. `ptyrc-server` gains a public extension seam; the
   app system leaves it. `ptyrc run` is a plain driver: whoever reaches
   the socket has the session, as tmux.
2. **Stay in ptyrc2**: widgets, focus, key grab; a bare process table
   (`app.start`, `stop`, `pause`, `list`: no token, no permission); the
   Python toolkit `ptyrc.ui`.
3. **Go to confetti**: the effects `sand`, `rain`, `snow` and the
   border presets (`borders`). `shapes` and `bigtext` stay.
4. **Shipped apps**: the 31 store apps go to `confetti/apps/`. Their
   Python twins (`plugins/client-apps/python`) are dropped, but for one
   or two rewritten as barebone pilot scripts in `ptyrc2/examples/`.
5. **Full rename** on the confetti side: binary, crates, manifest,
   environment, SDK module. The wire protocol, `PTYRC_SESSION` and
   `PTYRC_SOCKET` stay. The demo app stays `confetti`.

## Proposed

6. **Split in place first.** The seam, the second binary and the rename
   are made in this repository, behind the test suite, one workspace.
   The repositories are cut last, when the dependency direction already
   holds. A cut is then a move of files, not a refactoring.
7. **`confetti` is a superset.** `ptyrc-cli` becomes a library and a
   thin binary; `confetti` has every `ptyrc` verb and adds its own. A
   confetti user installs one program. A confetti session is a ptyrc
   session: `ptyrc text -s NAME` reads it.
8. **Dependency by git tag.** `confetti` names the `ptyrc2` crates by
   `git` and `tag`, never a branch. A sibling checkout overrides it for
   development (`[patch]`, not committed).
9. **History.** `ptyrc2` keeps its history. `confetti` is made by
   `git filter-repo` on a fresh clone, keeping the paths that move.
   `confetti-registry` continues the existing `registry-server`
   repository (9 commits). Nothing is rewritten in this tree.
10. **Confetti is Rust and JavaScript only.** No Python package:
    `ptyrc-apps` and `ptyrc-app` go with the twins. `ptyrc python`
    stays in ptyrc2.
11. **`ptyrc run` has no hotkey by default.** The mechanism stays
    (`--hotkey CMD`); `confetti run` sets it to its menu.

## Decided since

2026-12-02, after the first draft:

12. **The domain** stays `store.ptyrc.top` for the time being.
13. **Publishing** on crates.io and PyPI: yes, later. Until then: tags.
    The crate names are not checked for availability.
14. **Licence**: GPL-3.0-or-later, everything, the library included.
15. **Move** (`app.move`, the surface that follows its pane,
    `heir.rs`): left to whoever does phase 1. It stays with the
    process table if it can be told without `grants::Surface`; else it
    goes to confetti.
16. The shipped demo is `confetti/confetti`, started by `confetti app
    confetti`.

17. **One registry: the hosted one.** The git registry (a repository
    of pointer files, tiers by pull request: `registry/apps`,
    `MAINTAINERS`, `ci/`) is retired. `store.ptyrc.top` is the default,
    as it is today (`registry.rs`, `DEFAULT_API`). An app installed
    from a git URL needs no registry and is unchanged; so is a `git`
    app listed on the server (`POST /v1/push/git`).

## Open

- **`plan/design.md`**: binding, 2975 lines, both sides in one file.
  Split by section at the cut (`architecture.md`, Documents).

## Risks

- **The seam is wide.** The app system reads and rewrites requests,
  answers and events, holds starts behind a pop-up, takes the host
  keyboard, follows the pointer and the frames (`seam.md`). A narrow
  trait may not carry it; the fallback is in `seam.md`, Fallback.
- **Two repositories, one protocol.** A change of the wire or of the
  seam is now two commits and a tag. Cost accepted for the boundary;
  kept low by 8 and by the checks of `migration.md`, phase 6.
- **Several agents share this tree.** Phase 1 rewrites `driver.rs`:
  one owner at a time, other work on the driver paused.
