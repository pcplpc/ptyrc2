# Split: architecture

The target: what each repository is, what it holds, what it promises,
and where every path of today goes. Decisions and their marks:
`README.md`.

## The picture

```
confetti-registry    Python. HTTP API version 1. Runs `confetti dev vet`
        ^            and `confetti dev record` on what is pushed.
        | HTTP
confetti             bin `confetti`: every ptyrc verb, and app, store,
        |            dev, manage. The layer, the sandbox, the store
        |            client, the SDK, 29 apps (12 preinstalled).
        | crates, by tag
ptyrc2               bin `ptyrc`. Terminal model, frames, scene, driver,
                     protocol, headless session, Python pilot.
```

Nothing in `ptyrc2` names anything of `confetti`. Today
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
rust/ptyrc-proto/     wire envelope, framing, session choice, client,
                      the lists METHODS, TOPICS, error codes
rust/ptyrc-server/    the driver; the seam (`Layer`); headless; record
rust/ptyrc-cli/       lib and bin `ptyrc`
rust/ptyrc-presets/   tmux, vim, ranger, htop, glances, agent-tui:
                      a module each
rust/ptyrc-draw/      shapes, bigtext: a module each
python/ptyrc/         pilot library, `ptyrc.ui`, `ptyrc-python`
examples/             pilot scripts
scripts/              install, bench, e2e, tapes, release-check
doc/                  guide, protocol, embedding, pictures
```

Dependencies: `cli -> server, presets, draw`; `server -> core, proto`;
`presets, draw -> core`; `core -> vt`; `proto`, `vt` and `python/ptyrc`
depend on nothing of ours.

### What it promises

Each line is a contract, with one reference document (`release.md`).

| contract | is | reference |
|---|---|---|
| the wire | `screen.*`, `frame.*`, `draw.*`, `widget.*`, `input.*`, `layer.*`, `session.*`, `tape.*`, `debug.*`, the bare `app.*`, events. About 57 methods of today's 73. Versioned (`PROTOCOL`). | `doc/protocol.md`, checked against `ptyrc_proto::METHODS` by a test |
| the pilot | `import ptyrc`, stdlib only | docstrings; `python/ptyrc/README.md` |
| the CLI | `run`, `ls`, `call`, `send`, `keys`, `text`, `find`, `cursor`, `wait`, `frames`, `widgets`, `heat`, `idle`, `draw`, `show`, `attach`, `grab`, `focus`, `click`, `shot`, `snap`, `replay`, `tape`, `python`, `tmux`, `debug`, `events`, and the plain `manage` | `--help`, pinned by a snapshot test |
| the crates | see below | rustdoc; `api/<crate>.txt`, compared by a test |

Public API of the crates [proposed]. Today about 680 items are `pub`,
most by accident (`temp/split-review/library.md`, 1).

| crate | a user needs |
|---|---|
| `ptyrc-vt` | `Vt`, `Grid`, `Cell`, `Style`, `Attrs`, `Color`, `Rect`, `char_width`, the repair painter. One path per type; no public module. |
| `ptyrc-core` | `Frames`, `Scene`, `Widgets` and their configuration and value types; the plugin traits (`DrawExt`, `Effect`, the preset trait). No glob re-export. |
| `ptyrc-proto` | `Client`, the envelope, `RpcError`, `ErrorCode`, `PROTOCOL`, `METHODS`, `TOPICS`, the session lookup |
| `ptyrc-server` | `run`, `Config`, `Exit`, `ScreenEngine`, `Layer` and `Lx`, `Headless`, `record`. The `Engine` trait is named but not for implementing outside the crate: 32 hooks, and every implementor is ours. |
| `ptyrc-cli` | `Program`, `Verb`, `Common`, `Fail`, `dispatch`, `exit`, `manage::Plain` (`temp/split-review/programs.md`, 1) |
| `ptyrc-presets`, `ptyrc-draw` | one constructor per preset or extension, and `all()` |

What ptyrc2 does not know: an identity, a permission, a token, a
manifest, a store, a sandbox, a time zone. Trust is the socket.

### The plain session

- The process table is bare: children the driver started and clients
  that connected. Under confetti a bare start is passed as it is. `app.list`, `start {argv, name}`, `stop`, `pause`,
  `resume`, `restart`, `forget`, `move` (told to subscribers, nothing
  more). An entry is a process. Fields that leave: `seam.md`.
- `auth`, `app.enrol`, `app.permissions`, `clock.*`, `storage.*`,
  `file.*`, `probe.*` answer `unknown-method`; the hint names confetti.
- Any client may draw any look and pass `owners` on a read: nothing is
  reserved where nothing is checked.
- `hello` names the layer when there is one: `"layer": "confetti"`.

### Headless and recorder

[decided: 11.] Today `ptyrc-box/src/headless.rs` (3 000 lines) is a
second driver written by hand, with 14 comments that cite the
`ptyrc-server` function they copy. It runs an app with no session, the
clock an argument, for `dev test`. `registry-server/record.py` (447
lines) records an app as a GIF by running a real session over vim and
taking `ptyrc shot --svg` at wall-clock intervals.

Target:

- `ptyrc_server::Headless`: the driver's screen side with no pty and no
  socket. It takes a `ScreenEngine`, an optional `Layer`, a screen
  (empty, a text, a tape) and a clock; it answers the protocol in
  process. The same input gives the same output. It is a feature of
  the library in its own right: a test of a pilot script needs it too.
- `ptyrc_server::record`, beside it: it steps a headless session by a
  fixed clock and returns the frames (cells, or the SVG of
  `ptyrc shot`). No wall time, no load, no "wait for the first draw".
  `ptyrc record TAPE` exposes it for a tape.
- `confetti-box --headless` builds a `Headless` with the confetti
  layer and loses most of `headless.rs`; what stays is the report.
- `confetti dev record APP` records an app headless (the arguments of
  the manifest, `--demo`). The registry calls it as it calls `dev vet`;
  `record.py` keeps the walk over the registry and nothing else.
- The GIF is made as today, by `rsvg-convert` and Pillow, from the
  frames of `record` [decided: 36].

This needs the layer to run without the driver's loop: `Lx` must be
served by `Headless` as well as by `Driver`. It is the second user of
the seam, and its test.

### Examples

[proposed] One file each, `ptyrc` and the stdlib only, each run by a
test:

- `examples/autopilot.py`: run a program, wait for text, type, read,
  assert. The selenium case; also the picture of the README.
- `examples/clock.py`: a widget placed by the driver.
- `examples/marks.py`: sprites anchored to words, following them as
  the buffer scrolls.
- `examples/ask.py`: a `ptyrc.ui` dialogue.
- `rust/ptyrc-server/examples/embed.rs`: `run` with an engine and a
  `Layer` of a few lines. (A virtual workspace root builds no example.)

## confetti

The confetti terminal: a ptyrc driver with an app system on it.

```
rust/confetti-driver/  the `Layer`: identities, tokens, the check, cut
                       answers, own objects, pop-up, host functions,
                       storage, files, starts from the store, the
                       surface that follows its pane
rust/confetti-rules/   grants, lower, nozzle, surface; zone
rust/confetti-store/   manifest, fetch, check, build, install, the
                       client of the registry
rust/confetti-probe/   `probe.git`, `probe.system`
rust/confetti-box/     the runner: WebAssembly, ABI 1, limits, profile
rust/confetti-draw/    sand, rain, snow, borders: a module each
rust/confetti-cli/     bin `confetti`
sdk/js/ sdk/rust/confetti-app/ sdk/template/
apps/<name>/           the sources of the 29 apps; each is pushed to
                       the store, twelve are preinstalled
scripts/               install, demos, e2e of the menu
doc/                   writing an app, permissions, ABI, pictures
```

Dependencies across the line, the whole pin:

| crate | uses of ptyrc2 |
|---|---|
| `confetti-cli` | `ptyrc-cli` (lib), `ptyrc-server::run` |
| `confetti-driver` | `ptyrc-server::{Layer, Lx}`, `ptyrc-proto` |
| `confetti-rules` | six items: `FrameId`, `RAW`, `char_width`, `RpcError`, `ErrorCode`, `METHODS`/`TOPICS` |
| `confetti-box` | `ptyrc-proto::Client`; `ptyrc-server::Headless`; until H2, 45 methods of `Frames`, `Scene`, `Widgets`, `Vt` |
| `confetti-draw` | the plugin traits of `ptyrc-core` |
| `confetti-store`, `confetti-probe`, `sdk/`, `apps/` | nothing |

`confetti-rules` holds knowledge of the wire, method by method. It
fails closed: an unknown method is denied. Against drift it compares
itself with `ptyrc_proto::METHODS`, cuts the sample answers that ptyrc2
ships, and refuses a `PROTOCOL` it does not know (`seam.md`, Drift).

An app is a store app, in the sandbox; there is no native app
(`README.md`, 27). The twelve preinstalled apps are installed store
apps, their permissions answered by the installer: no tier `shipped`,
no origin of their own. A pilot script is a plain client with the whole
session.

A user of confetti reads only the word `confetti`: one binary, one set
of documents. That it is built on ptyrc2 is one line of the README.

## confetti-registry

```
server/     server.py, builder.py, record.py, test_server.py,
            Containerfile, units, nginx example
API.md      the one copy; `confetti-store` implements its client
deploy.sh   from the owner's machine, over ssh: tear down, install,
            push the 29 apps; each step with its check
DEPLOY.md   what the script needs and does; the two steps of root
```

- No root: one user's home, rootless podman, `systemd --user` units.
  The nginx on port 443 is not the script's.
- No shared code. An operational dependency: the builder image
  installs `confetti` from a named tag and runs `confetti dev vet` and
  `confetti dev record`.
- `registry/API.md` here and `registry-server/API.md` are identical
  today; after the cut there is one. `confetti` cites it by version,
  and the tests of its client run against a server of a named tag.
- The git registry is retired: `registry/apps`, `MAINTAINERS`, `ci/`
  and `registry/README.md` are removed, not moved.

## Where each path goes

| today | goes to |
|---|---|
| `rust/ptyrc-vt`, `ptyrc-core`, `ptyrc-proto` | ptyrc2, in place; `core/src/zone.rs` to `confetti-rules`; the token leaves `proto` |
| `rust/ptyrc-server` | ptyrc2, less what `seam.md` lists |
| `rust/ptyrc-server/src/{grants,lower,permissions,popup,storage,files,store,hostio}.rs`, `driver/{asks,hostfn,own,nozzle,heir}.rs` | confetti, `confetti-driver` |
| `rust/ptyrc-rules`, `ptyrc-store`, `ptyrc-probe`, `ptyrc-box` | confetti, renamed |
| `rust/ptyrc-cli/src/{main,verbs,tools,replay,tmux,plugins}.rs` | ptyrc2 |
| `rust/ptyrc-cli/src/apps.rs` | split: `python` ptyrc2; `app` confetti |
| `rust/ptyrc-cli/src/{store,storeapp}.rs`, `dev/` | confetti |
| `rust/ptyrc-cli/src/manage/` | plain verbs ptyrc2; `menu`, `ui`, `catalog`, `favorites`, `overlay`, `tty` confetti |
| `rust/ptyrc-cli/tests/` | 7 files ptyrc2, 14 confetti, 5 split (`temp/split-review/programs.md`, 3) |
| `plugins/tui-support/*` | ptyrc2, `rust/ptyrc-presets` |
| `plugins/draw-ext/{shapes,bigtext}` | ptyrc2, `rust/ptyrc-draw` |
| `plugins/draw-ext/{sand,rain,snow,borders}` | confetti, `rust/confetti-draw` |
| `plugins/store-apps/*` | confetti, `apps/` |
| `plugins/client-apps/python` | dropped; `click-sprite`, `grab-sprite` to `examples/` as they are |
| `python/ptyrc` | ptyrc2; loses `auth`, `identity`, `declares` (about 40 lines); the tests of the app system are ported to Rust in confetti |
| `sdk/` | confetti |
| `registry/API.md` | confetti-registry (identical to its own copy) |
| `registry/` otherwise | removed |
| `registry-server/` (its own repository, ignored here) | confetti-registry, continued |
| `scripts/{bench,e2e-frames,e2e-heat,e2e-render,e2e-tmux-attach,e2e-tuis,lib-e2e,record-tapes}.sh`, `scripts/*.py` | ptyrc2; `e2e-render` loses its `sand` case, `e2e-tmux-attach` its twins |
| `scripts/{install,demo-apps,demo-frames,e2e-manage,lib-demo}.sh` | confetti; ptyrc2 gets an `install.sh` of its own; confetti's installs the twelve preinstalled apps and writes their answers |
| `GALLERY.md`, the app pictures of `doc/`, `main.gif`, `confetti-all.gif`, `tutorial.gif`, `monitor-2.gif` | confetti |
| `doc/interact.gif` | ptyrc2, with one new recording of `examples/autopilot.py` |
| `README.md`, `AGENTS.md`, `justfile`, `Cargo.toml`, `pyproject.toml` | one each, rewritten |
| `LICENSE.txt` | a copy each |
| `plan/intent.md` | ptyrc2, kept: the owner's brief |
| `plan/` otherwise, `wiki/for-agents/` | distilled, then removed at the cut (`release.md`, Documents) |
| `rust/ptyrc-store/src/shipped.rs`, the tier `shipped` | removed; the bundle of the installer in its place |
