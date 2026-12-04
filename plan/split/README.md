# Plan: the split

Planned with the owner, 2026-12-02. Second draft the same day, after a
review of the first against the code (`temp/split-review/`). The owner
was interviewed on it the same day: decisions 27 to 43.

One repository becomes three.

| repository | is | for |
|---|---|---|
| `pcplpc/ptyrc2` | the library: terminal model, frames, scene, driver, protocol, pilot | whoever drives a terminal |
| `pcplpc/confetti` | the confetti terminal: apps, permissions, sandbox, store client, SDK | whoever wants apps on their terminal |
| `pcplpc/confetti-registry` | the server side of the store | whoever hosts a store |

`ptyrc2` is used without `confetti`. `confetti` is built on `ptyrc2`.
`confetti-registry` shares no code with either; it speaks HTTP and runs
the `confetti` binary to vet and record apps.

## Files

| file | holds |
|---|---|
| `architecture.md` | the target: what each repository is, holds and promises |
| `seam.md` | the cut through `ptyrc-server`, the one hard part |
| `naming.md` | the rename |
| `migration.md` | the phases, each with its check |
| `packages.md` | the work packages, for the teams |
| `release.md` | the release-ready package: its three metrics and their checks |
| `temp/split-review/` | the five reviews of 2026-12-02: evidence with `file:line`. Not in git, not maintained. Where a review and this plan differ, the plan holds |

Marks: **[decided]** by the owner; **[proposed]** the plan's choice,
the owner's to overturn; **[TBD]** left open.

## Decided

2026-12-02, first draft:

1. **Embed and seam.** `confetti` is its own binary and links the
   `ptyrc2` crates. `ptyrc-server` gains a public extension seam, and
   the app system leaves it. `ptyrc run` is a plain driver: whoever
   reaches the socket has the session, as with tmux.
2. **Stay in ptyrc2**: widgets, focus, key grab; a bare process table
   (`app.start`, `stop`, `pause`, `list`, with no token and no
   permission); the Python toolkit `ptyrc.ui`.
3. **Go to confetti**: the effects `sand`, `rain`, `snow` and the
   border presets (`borders`). `shapes` and `bigtext` stay.
4. **The apps**: the 29 store apps go to `confetti/apps/` (29). Their
   Python twins (`plugins/client-apps/python`) are dropped; a few are
   rewritten as plain pilot scripts in `ptyrc2/examples/`.
5. **Full rename** on the confetti side: binary, crates, manifest,
   environment, SDK module. The wire protocol, `PTYRC_SESSION` and
   `PTYRC_SOCKET` keep their names. The demo app stays `confetti`.
6. **The domain** stays `store.ptyrc.top` for the time being.
7. **Publishing** on crates.io and PyPI: later. Until then, tags.
8. **Licence**: GPL-3.0-or-later for everything, the library included.
9. **One registry: the hosted one.** The git registry (`registry/apps`,
   `MAINTAINERS`, `ci/`) is retired. An app installed from a git URL
   needs no registry and is unchanged.

2026-12-02, second draft:

10. **Old documents: distil and drop.** `plan/design.md` and
    `wiki/for-agents/` are frozen now. Each repository gets a short
    `ARCHITECTURE.md` and one reference per contract (`release.md`).
    The wiki and the old plan are removed at the cut; this tree keeps
    them (38). From then on the contract is the
    tests and the reference files, not `design.md`.
11. **Headless belongs to ptyrc2.** The second driver inside the
    sandbox runner (`ptyrc-box/src/headless.rs`) is replaced by a
    headless session that `ptyrc2` offers as a library feature.
    The recorder of the registry (`registry-server/record.py`) moves
    beside it. Done once the seam exists; the split does not wait for
    it (`architecture.md`, Headless and recorder).
12. **Seven crates in ptyrc2.** The six TUI presets become one crate,
    `ptyrc-presets`; `shapes` and `bigtext` become `ptyrc-draw`.
13. **The two READMEs are the owner's.** Agents deliver an outline,
    the facts and a draft; the owner rewrites them.

2026-12-02, interview on the second draft. These replace the proposals
19, 21, 22, 24 and 25, and amend 4 and 10.

27. **An app is a store app.** The model is a phone's store: an app is
    installed from the store and runs in the sandbox. Native apps are
    removed: no `native/` identity, no `declares` on an argv, no token
    for a program outside the sandbox, no `app.enrol`, no `foreground`.
    The token stays for the runner alone (`confetti-box` calls `auth`).
28. **Pilot scripts stay.** A script is a plain client of the socket,
    with the whole session, under `ptyrc run` and under `confetti run`
    alike. What is to be shared with others is made into an app.
29. **Twelve apps are preinstalled**: `ask`, `cat`, `confetti`,
    `fishes`, `flock`, `life`, `note`, `rain`, `sand`, `stars`, `train`,
    `window`. The installer carries them at the revisions pushed to the
    store and installs them by the ordinary path, with the store's
    origin: `store update` and `store rm` treat them as any other. The
    tier `shipped` and its lookup are removed. The other 17 are on the
    store only. The sources of all 29 stay in `confetti/apps/`.
30. **Their permissions are answered at install.** The installer writes
    the answers of the twelve; the driver has no special case.
31. **The bare table stays in ptyrc2** (2 holds). Under confetti a bare
    `app.start {argv}` from a client is passed: it starts a plain child
    with the session, as the client has.
32. **`ptyrc run` starts nothing beside its program.** `--app` is
    removed from `ptyrc run` and `ptyrc tmux attach`, with no `--with`
    in its place. `--app NAME` is confetti's. The hotkey is a mechanism,
    off by default (`--hotkey CMD`, `$PTYRC_HOTKEY`); `confetti run`
    sets it to its menu.
33. **Version 0.2.1** for the three repositories, every crate, the
    Python package and the 29 apps. The first tag is `v0.2.1`. No
    stability is promised before `1.0.0`.
34. **The store is torn down and rebuilt** by one script run from the
    owner's machine over ssh (`deploy.sh`). Everything deployed is the
    owner's; nothing is migrated.
35. **The registry runs without root**, in the home of one user:
    rootless podman, `systemd --user` units. Root is needed twice, once
    each: `loginctl enable-linger`, and the nginx that holds port 443
    and the certificate, which the script never touches.
36. **The recorder keeps its encoder.** Rust produces the frames at
    fixed steps of the clock; `rsvg-convert` and Pillow make the GIF.
37. **Headless and recorder are done before the cut.**
38. **Fresh history for the three.** Each repository starts from one
    commit. This tree, with its history, is the archive and stays
    local. The owner force-pushes `pcplpc/ptyrc2` when the work is done.
    No `filter-repo`, no public tag `archive/monolith`.
39. **The reviews stay out of git**: `temp/split-review/`.
40. **Newcomer tests**: a fresh agent in a clean container, with the
    README alone, is the gate. A person's run is noted when there is one.
41. **No CI.** `just check` in each repository, run before each tag.
42. **If the trait is not proven at G2, the work stops** and returns to
    the owner. No fallback is designed in advance.
43. **The work starts in another session**, after the owner has read
    this plan again.

Done 2026-12-02: the pending changes of `registry-server` are committed
(`3560dde`), the stale tarball removed.

## Proposed

Not questioned in the interview; still the owner's to overturn.

14. **Split in place first.** The seam, the second binary and the
    rename are made in this repository, one workspace, behind the test
    suite. The repositories are cut last, when the dependency direction
    already holds. A cut is then a copy of files.
15. **`confetti` is a superset.** `ptyrc-cli` becomes a library and a
    thin binary; `confetti` has every `ptyrc` verb and adds its own. A
    confetti user installs one program. A confetti session is a ptyrc
    session: `ptyrc text -s NAME` reads it.
16. **The widened trait, not the fallback.** The seam is one trait of
    17 hooks (`seam.md`). The fallback of the first draft (a scope
    enforced by the driver) is rejected: it would keep the permission
    model in ptyrc2. `Layer` is public and marked unstable until
    confetti has lived on it across one tag.
17. **Build the layer in the crate, move it last.** The layer is
    written as `ptyrc-server/src/confetti/` against the public trait,
    and becomes `rust/confetti-driver` in one commit at the end.
18. **Dependency by git tag.** `confetti` names the `ptyrc2` crates by
    `git` and `tag`, never by a branch. A sibling checkout overrides
    it for development (`[patch]`, not committed).
20. **Confetti is Rust and JavaScript only.** `ptyrc-apps` and
    `ptyrc-app` go with the twins. The Python tests of the app system
    (degrees, token, nozzle) are ported to Rust; `ptyrc python` stays
    in ptyrc2.
23. **Time zones leave the core.** `ptyrc_core::zone` is used by host
    functions only; it goes to `confetti-rules`.
26. **No rename of wire methods.** Flags of the CLI are made regular
    before the first tag (`release.md`, R7); the wire is left as it is.
44. **A checkout has no installed app.** With the tier `shipped` gone,
    `confetti app NAME` finds installed apps only. In a checkout an app
    is run from its tree (`confetti dev run apps/NAME`), and the suite
    reads the trees directly. `just install` installs the twelve.
45. **The bundle follows the store.** At a release the 29 apps are
    pushed first; the installer then packs the twelve at the revisions
    the store lists, and a test compares the two.

Smaller choices, each with its default, are in the tables "for the
owner" of the five reviews. The plan takes every default but where a
line above says otherwise. The owner accepted them as a whole in the
interview, these four named: local data of the old names is not carried
over; the limits of size are a gate; `wiki/` and `plan/` are removed;
`color` in prose, `Deck` and the flower dropped.

## Open

Nothing.

## Risks

- **The seam is wide.** 17 hooks and about 20 calls: a middleware, not
  a narrow trait. Packages S2 and S3 prove it; if they fail, the plan
  stops and returns to the owner.
- **The plain path is untested until the two programs exist.** Until
  then every test links the layer. The toy layers of S1 and the e2e
  scripts with no layer (S8) are the cover.
- **Two repositories, one protocol.** A change of the wire or of the
  seam is two commits and a tag. Kept low by 18 and by the checks of
  `migration.md`, phase 6.
- **Several agents share this tree.** One writer at a time on
  `driver.rs` (track S), on the rename (N2), on `ptyrc-core` (R3).
