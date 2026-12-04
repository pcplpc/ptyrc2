# ptyrc2 — reference for agents

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

A knowledge base on what ptyrc2 is, what it does and how: one page per
topic, written from the code. Start with [[overview]], then
[[architecture]] and [[glossary]]; before changing anything, read
[[conventions]].

## Rules of this wiki

- One file per topic: `wiki/for-agents/<slug>.md`.
- Links: `[[slug]]`, `[[slug|label]]`, `[[slug#Heading|label]]`. The
  target is a file of this directory without `.md`; an anchor is the
  text of a heading of the target, verbatim (backticks included).
  `[[...]]` inside code is not a link (TOML arrays of tables).
- The code is the truth. Each page lists its `Sources:`; where a
  document (`plan/design.md`, a README) disagrees with the code, the
  page describes the code and says so under `## Divergences`. The
  summary is [[divergences]].
- Pages cite files and symbols, not line numbers.
- When code changes, change the page in the same commit. A new topic is
  a new page, linked from here and from its neighbours.

## Where to start, by task

| task | read |
|---|---|
| Understand the project | [[overview]], [[architecture]], [[glossary]], [[repository-layout]] |
| Change anything | [[conventions]], [[build-test-lint]], [[testing]] |
| Write a store app | [[writing-an-app]], [[sdk-overview]], [[app-manifest]], [[app-options]], [[app-template]] |
| Write a Python client or app | [[python-client]], [[python-pilot]], [[client-apps-python]] |
| Drive a session from a script | [[cli]], [[cli-verbs-tools]], [[python-tools]], [[tapes-hands]] |
| Add or change an RPC method | [[rpc-methods]], [[rpc-events]], [[protocol-wire]], [[rules]], [[permissions]] |
| Touch rendering | [[rendering-repair]], [[screen-pipeline]], [[vt-emulator]], [[layers-compose]] |
| Touch frame detection | [[frames]], [[frames-raw-extended]], [[frames-dynamic]], [[tui-support]] |
| Add a widget feature | [[widgets]], [[widget-borders-layout]], [[modal-ask-focus]], [[python-ui-widgets]] |
| Add a preset or a draw extension | [[plugin-api]], [[tui-support]], [[draw-ext]] |
| Work on the sandbox | [[box-overview]], [[box-engine]], [[host-functions]], [[box-profile-assets]] |
| Work on the store | [[store-overview]], [[store-install-sync]], [[store-build]], [[registry]], [[cli-store]] |
| Understand an error or exit status | [[errors]] |

## Pages

### Foundations

- [[overview]] — what ptyrc2 is, the pieces, the run-time picture
- [[architecture]] — crates, dependency graph, processes, paths on disk, data flow
- [[repository-layout]] — every top-level entry; where a change goes
- [[glossary]] — the vocabulary, each term linked to its page
- [[conventions]] — coding rules, licence headers, git rules for agents sharing the tree
- [[build-test-lint]] — toolchain, commands, profiles, environment variables
- [[testing]] — where each kind of test lives and how to run a narrow subset
- [[scripts]] — `scripts/`: install, demos, end-to-end, bench, tapes
- [[plan-documents]] — `plan/`: what each document is authoritative for
- [[divergences]] — where documents and code disagree, in one list

### Terminal emulator (`ptyrc-vt`)

- [[vt-emulator]] — `Vt`: parser, sequences handled, modes, events
- [[vt-grid]] — grid, cells, styles, width, palette
- [[rendering-repair]] — pass-through rendering and the repair painter

### Core (`ptyrc-core`)

- [[core-types]] — ids, frame selectors, the `Surfaces` trait, `shape`
- [[frames]] — the `Frames` API, configuration, events, pool and gating
- [[frames-raw-extended]] — raw frame, extended buffer, scroll detection, islands
- [[frames-dynamic]] — segmentation of the screen into panes, identity, monitors
- [[heatmap]] — per-cell activity, idle, calm placement
- [[time-zones]] — `zone.rs`: TZif and POSIX TZ reader (not screen regions)
- [[plugin-api]] — `TuiSupport` and `DrawExt` contracts, registration
- [[scene]] — sprites, the tick, anchors, wake-ups
- [[scene-spec]] — wire form of sprites, field by field
- [[effects]] — the `Effect` trait, timing, `confetti`, `sparkle`
- [[layers-compose]] — layers, rasterisation, composition over the app's screen
- [[widgets]] — widget model, state machine, wire types, events
- [[widget-borders-layout]] — borders, titles, rooms, layout
- [[modal-ask-focus]] — modal widgets, asking, focus (core side)

### Driver (`ptyrc-server`, `ptyrc-proto`)

- [[server-overview]] — module map, threads, `unsafe`, exit statuses
- [[driver-loop]] — configuration, state, one iteration of the loop, signals
- [[screen-pipeline]] — from the program's bytes to the host terminal
- [[pty-host-io]] — pty spawn, raw mode, host modes, host colours, worker lanes
- [[input-keys-mouse]] — key names and encodings, mouse protocols
- [[hotkey-focus-grab]] — hotkey, grab, focus keys, pop-up, veil
- [[protocol-wire]] — socket, framing, envelope, `hello`, session selection
- [[rpc-methods]] — every method: params, result, errors, gate
- [[rpc-events]] — every topic and payload
- [[apps-table]] — the app table and app lifecycle
- [[permissions]] — identities, permissions, grants, the pop-up flow
- [[storage-files]] — per-app storage and file handles
- [[tapes-hands]] — tape format, replay, telling the user's keys apart
- [[server-hosted-apps]] — how the driver starts and serves store apps

### CLI (`ptyrc-cli`)

- [[cli]] — command tree, session selection, `run`, `app`, `python`
- [[cli-verbs-tools]] — the one-shot verbs, `attach`, `shot`, `replay`
- [[manage]] — `ptyrc manage`: the menu, overlay and tty fronts
- [[tmux]] — `ptyrc tmux`: attach, wrap, detach, restart
- [[cli-dev]] — `ptyrc dev`: the tools of an app author
- [[cli-store]] — `ptyrc store` and `ptyrc app` on a store app
- [[errors]] — error model, codes, exit statuses

### Store (`ptyrc-store`, `registry/`)

- [[store-overview]] — the model, module map, flows, errors
- [[app-manifest]] — `ptyrc-app.toml`, every key
- [[app-options]] — option types, command-line grammar, `init`
- [[store-build]] — tree check, the Rust build, the archive format
- [[store-install-sync]] — origins, git hardening, on-disk layout, sync
- [[registry]] — pointers, tiers, review, the registry server API

### Sandbox (`ptyrc-box`, `ptyrc-rules`)

- [[box-overview]] — what the runner is, process model, modes
- [[box-engine]] — WebAssembly engine, limits, runner, ticks, script apps
- [[host-functions]] — guest ABI and every host function
- [[box-headless]] — headless runs, the runner's CLI, report format
- [[box-profile-assets]] — Landlock and seccomp profile, assets, errors
- [[rules]] — permissions, gates, lowering, nozzle, surface

### SDK (`sdk/`)

- [[sdk-overview]] — what an app is, the two tiers, the app protocol
- [[sdk-rust]] — the `ptyrc-app` crate
- [[sdk-js]] — the QuickJS interpreter and the `"ptyrc"` module
- [[sdk-deck-canvas-sight]] — the helper layers, Rust and JS side by side
- [[app-template]] — what `ptyrc dev new` writes; the test case format
- [[writing-an-app]] — an ordered walk-through

### Python

- [[python-client]] — package, connection, shell, clock
- [[python-pilot]] — `Pilot`, `Frame`, `Sprite`
- [[python-ui-widgets]] — `Widget` and `ptyrc.ui`
- [[python-tools]] — locators, clicks, grabs, replays
- [[client-apps-python]] — `ptyrc_apps`: helpers, catalog, every app

### Plugins and apps

- [[tui-support]] — presets per program; how to add one
- [[draw-ext]] — shapes, bigtext, borders, rain, sand, snow
- [[probe]] — `ptyrc-probe`: system and git probes
- [[store-apps]] — the shipped store apps, `_shared`, twins
- [[gallery]] — `GALLERY.md` and `doc/` media
