# Split: architecture

What each repository holds, and where every path of today goes.
Decisions and their marks: `README.md`.

## Direction

```
confetti-registry        (Python; HTTP API, version 1)
        ^
        | HTTP
confetti-cli  -> confetti-driver, confetti-store, ptyrc-cli (lib)
confetti-driver -> ptyrc-server (the seam), confetti-rules,
                   confetti-store, confetti-probe
confetti-box  -> ptyrc-core, ptyrc-vt, ptyrc-proto, confetti-rules,
                 draw plugins of both
confetti-rules -> ptyrc-core, ptyrc-vt, ptyrc-proto
confetti-store, confetti-probe -> (no ptyrc crate)
------------------------------------------------------- repository line
ptyrc-cli    -> ptyrc-server, ptyrc-proto, ptyrc-core, ptyrc-vt,
                tui-support, draw-ext (shapes, bigtext)
ptyrc-server -> ptyrc-core, ptyrc-vt, ptyrc-proto
ptyrc-core   -> ptyrc-vt
ptyrc-proto, ptyrc-vt -> (no ptyrc crate)
python/ptyrc -> (stdlib)
```

Nothing below the line names anything above it. Today
`ptyrc-server -> ptyrc-store, ptyrc-probe, ptyrc-rules` breaks this:
`seam.md`.

## ptyrc2

A library that does hard things: an exact terminal model, repair
without flicker, frames that survive scrolling and pane changes, a
scene drawn in the driver, a protocol to read, draw and type. The
programs are thin over it.

```
rust/ptyrc-vt/        terminal model, repair painter
rust/ptyrc-core/      frames, heatmap, placement, scene, widgets,
                      plugin traits
rust/ptyrc-proto/     wire envelope, framing, session choice, client
rust/ptyrc-server/    the driver; the seam (`Layer`)
rust/ptyrc-cli/       lib and bin `ptyrc`
plugins/tui-support/  tmux, vim, ranger, htop, glances, agent-tui
plugins/draw-ext/     shapes, bigtext
python/ptyrc/         pilot library, `ptyrc.ui`, `ptyrc-python`
examples/             pilot scripts; a driver embedded in 30 lines
scripts/              bench, e2e of frames, heat, render, tmux
doc/ wiki/ plan/      its own share
```

What it offers, each a contract:

- **The wire protocol**: `screen.*`, `frame.*`, `draw.*`, `widget.*`,
  `input.*`, `layer.*`, `session.*`, `tape.*`, `debug.*`, events; the
  bare `app.*`. Versioned (`PROTOCOL`).
- **The crates**: `ptyrc-vt` and `ptyrc-core` alone (a terminal model
  and frames without a driver); `ptyrc-server` embedded (`run`,
  `Config`, `Engine`, `Layer`); `ptyrc-proto` for a Rust client.
- **The pilot**: `import ptyrc`, stdlib only.
- **The CLI**: `run`, `ls`, `call`, `send`, `keys`, `text`, `find`,
  `cursor`, `wait`, `frames`, `widgets`, `heat`, `idle`, `draw`,
  `show`, `attach`, `grab`, `focus`, `click`, `shot`, `snap`, `replay`,
  `tape`, `python`, `tmux`, `debug`, `events`; the plain verbs of the
  process table.

What it does not know: an identity, a permission, a manifest, a store,
a sandbox. Trust is the socket (`plan/design.md`, Protocol).

Examples [proposed]: one file each, `ptyrc` and the stdlib only.

- `autopilot.py`: run a program, wait for text, type, read, assert.
  The selenium case.
- `clock.py`: a widget placed by the driver ("6x18, prefer top-right").
- `flower.py`: a sprite anchored to a word, following it as the buffer
  scrolls.
- `embed.rs`: `ptyrc_server::run` with an engine and a `Layer` of a
  few lines.

## confetti

The confetti terminal: a ptyrc driver with an app system on it.

```
rust/confetti-driver/  the `Layer`: identities, tokens, the check,
                       cut answers, own objects, pop-up, host
                       functions, storage, files, `app.start {store}`
rust/confetti-rules/   grants, lower, nozzle, surface
rust/confetti-store/   manifest, fetch, check, build, install, registry
                       client
rust/confetti-probe/   `probe.git`, `probe.system`
rust/confetti-box/     the runner: WebAssembly, ABI 1, limits, profile
rust/confetti-cli/     bin `confetti`: the ptyrc verbs, and `app`,
                       `store`, `dev`, `manage` (the menu)
plugins/draw-ext/      sand, rain, snow, borders
sdk/js/ sdk/rust/confetti-app/ sdk/template/
apps/<name>/           the shipped apps, origin `confetti/<name>`
scripts/               install, demos, tapes, e2e of the menu
doc/ wiki/ plan/       its own share
```

## confetti-registry

```
server/     server.py, builder.py, record.py, test_server.py,
            Containerfile, units, nginx example, DEPLOY.md
API.md      the one copy; `confetti-store` implements its client
```

The git registry is retired (`README.md`, 17): `registry/apps`,
`MAINTAINERS`, `ci/` and `registry/README.md` are removed, not moved.

`registry/API.md` and `registry-server/API.md` are identical today.
After the cut the copy here is the contract; `confetti` cites it by
version, and its tests of the client run against a server of a named
tag.

## Where each path goes

| today | goes to |
|---|---|
| `rust/ptyrc-vt`, `ptyrc-core`, `ptyrc-proto` | ptyrc2, in place |
| `rust/ptyrc-server` | ptyrc2, less what `seam.md` lists |
| `rust/ptyrc-server/src/{grants,lower,permissions,popup,storage,files,store,hostio}.rs`, `driver/{asks,hostfn,own,nozzle}.rs` | confetti, `confetti-driver` |
| `rust/ptyrc-server/src/driver/heir.rs` | settled in phase 1 (`README.md`, 15) |
| `rust/ptyrc-rules`, `ptyrc-store`, `ptyrc-probe`, `ptyrc-box` | confetti, renamed |
| `rust/ptyrc-cli/src/{main,verbs,tools,replay,tmux,plugins}.rs` | ptyrc2 |
| `rust/ptyrc-cli/src/apps.rs` | split: `python` ptyrc2; `app` confetti |
| `rust/ptyrc-cli/src/{store,storeapp}.rs`, `dev/` | confetti |
| `rust/ptyrc-cli/src/manage/` | plain verbs ptyrc2; `menu`, `ui`, `catalog`, `favorites`, `overlay`, `tty` confetti |
| `rust/ptyrc-cli/tests/` | each with the code it runs; those that span are split in phase 2 |
| `plugins/tui-support/*` | ptyrc2 |
| `plugins/draw-ext/{shapes,bigtext}` | ptyrc2 |
| `plugins/draw-ext/{sand,rain,snow,borders}` | confetti |
| `plugins/store-apps/*` | confetti, `apps/` |
| `plugins/client-apps/python` | dropped; two or three rewritten in `ptyrc2/examples/` |
| `python/ptyrc` | ptyrc2; `_wire.py` loses `auth` |
| `sdk/` | confetti |
| `registry/API.md` | confetti-registry (identical to its own copy) |
| `registry/` otherwise | removed |
| `registry-server/` (its own repository, ignored here) | confetti-registry, continued |
| `scripts/{bench,e2e-frames,e2e-heat,e2e-render,e2e-tmux-attach,e2e-tuis,lib-e2e}.sh` | ptyrc2 |
| `scripts/{install,demo-apps,demo-frames,e2e-manage,record-tapes,lib-demo}.sh`, `*.py` | confetti; ptyrc2 gets an `install.sh` of its own |
| `GALLERY.md`, the app pictures of `doc/` | confetti |
| `doc/{main,interact,tutorial,monitor-2}.gif` | [TBD] per README, phase 7 |
| `README.md`, `AGENTS.md`, `justfile`, `Cargo.toml`, `pyproject.toml` | one each, rewritten |
| `LICENSE.txt` | a copy each |

### Documents

- `plan/intent.md`, `plan/interview.md`: ptyrc2. confetti cites them.
- `plan/design.md`: split by section. To confetti: Apps and the
  manager but the bare table; Permissions; Store apps; Host functions;
  the `store`, `dev`, `app`, `manage` parts of CLI. The rest stays.
- `plan/store-model.md`, `notes-app-permissions.md`, `widget-ideas.md`:
  confetti.
- `plan/ideas.md`, `followups.md`: split by entry.
- `plan/sessions/`, `plan/handsoff/`: history. Kept in ptyrc2, not
  split.
- `plan/split/`: ptyrc2, until done.
- `wiki/for-agents/`: 77 pages, each to the side of its subject
  (`store-*`, `box-*`, `sdk-*`, `app-*`, `permissions`, `rules`,
  `probe`, `host-functions`, `storage-files`, `registry`, `gallery`,
  `manage`, `cli-store`, `cli-dev`, `writing-an-app`,
  `server-hosted-apps`, `client-apps-python`: confetti; the rest:
  ptyrc2). `architecture`, `overview`, `index`, `glossary`,
  `repository-layout`, `divergences`: rewritten each side.
