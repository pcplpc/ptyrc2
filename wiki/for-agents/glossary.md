# Glossary

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

The project's vocabulary, as the code and `plan/design.md` use it. One or
two lines a term, with the page that covers it. Names are binding
(`plan/design.md`: "Names in this file are binding").

Sources: `plan/design.md` (Vocabulary and every section),
`plan/store-model.md`, `rust/*/src/lib.rs` and module headers,
`rust/ptyrc-rules/src/grants.rs`, `registry/README.md`,
`plugins/store-apps/README.md`.

Coordinates are 0-based everywhere: `x` (column) to the right, `y` (row)
downwards; API, CLI and wire alike.

## A–C

- **`active_at`** — in the `hello`: when the user last typed or used the
  mouse on the driver's host keyboard (ms since epoch, or null). Feeds
  `auto`. [[protocol-wire]]
- **active (frame name)** — the pane holding the cursor. [[frames]]
- **agent-tui** — the preset for the family of coding-agent TUIs (prompt
  box between rules, streaming transcript); crate `ptyrc-tui-agent`.
  [[tui-support]]
- **alpha** — sprite opacity 0..1, mixed with the host colours.
  [[layers-compose]]
- **anchor** — where a sprite is attached: `{"at":[x,y],"space":"frame"|"view"}`,
  next to text, at a placed spot, or following the cursor. [[scene-spec]]
- **app** — (1) in `plan/design.md` Vocabulary: the wrapped program;
  (2) since "Apps and the manager": a client program of the session
  (child, client or foreground), the sense used by `app.*` methods and
  `ptyrc app`. Context decides; prefer "wrapped program" for (1).
  [[apps-table]]
- **app table** — the driver's list of apps (`ptyrc-server/src/apps.rs`):
  id, kind, state, runs, sprites, widgets, frames. [[apps-table]]
- **ABI 1** — the WebAssembly guest interface of store apps: imports,
  exports, canvases. [[host-functions]]
- **ask** — `widget.ask`: a widget requests the keyboard; the user grants
  it with the hotkey. Also the `ask` client app. [[modal-ask-focus]]
- **asks (pop-up)** — the driver's own permission prompt for a starting
  app (`popup.rs`, `driver/asks.rs`). [[permissions]]
- **auth** — first request of a child's connection: `auth {token}`, binds
  the connection to the app's identity and grants. [[permissions]]
- **auto** — session name meaning "the session the user typed in last"
  (`-s auto`, `PTYRC_SESSION=auto`). [[protocol-wire]]
- **backdrop** — the background a cell shows (`Cell::backdrop`); a
  frame's backdrop is the one most of its cells have. [[heatmap]]
- **bar** — a row covered by one non-default backdrop (status line, tab
  bar); a separator for segmentation. [[frames-dynamic]]
- **batch** — one request carrying several requests. [[rpc-methods]]
- **bless** — rewrite expected outputs from a run: `dev test --cases
  --bless`, `PTYRC_BLESS=1`, `./test.sh --update`. [[testing]]
- **blend** — `normal` or `tint` (colour only, keeps the glyph below).
  [[layers-compose]]
- **border preset** — named widget border (`plain`, `alert`, ... and the
  `borders` draw-ext: `painting`, `baroque`, `mat`, `sketch`).
  [[widget-borders-layout]]
- **box** — `ptyrc-box`, the sandboxed runner of one WebAssembly store
  app. [[box-overview]]
- **burst** — the program output coalesced by the driver into one host
  write. [[screen-pipeline]]
- **candidate / pool** — frames and panes wait for stability before they
  become usable; drawing stops on what changed. [[frames]]
- **canvas** — (1) the cell area an effect renders into
  (`Canvas::draw`, `put_faded`); (2) a guest's cell buffer under ABI 1,
  sent as `content.grid`; (3) the SDK `Canvas` helper. [[effects]],
  [[sdk-deck-canvas-sight]]
- **case** — a headless test of an app: `tests/NAME.args` run and
  compared with `tests/NAME.txt` (and `.screen` input). [[app-template]]
- **child** — app kind: a program the driver started (`app.start`,
  `--app`, hotkey). [[apps-table]]
- **chrome** — rows or columns of a pane that do not scroll with its
  content (title, status); learned or declared by a preset.
  [[frames-raw-extended]]
- **class (heat)** — per cell: `hot` `h`, `text` `t`, `panel` `p`,
  `free` `.`. [[heatmap]]
- **client** — (1) anything speaking the protocol on the socket (=
  pilot); (2) app kind: a connected process the driver did not start.
  [[apps-table]]
- **coalesce** — keep reading the pty up to `coalesce_ms` (default 1,
  bounds 8 ms and 1 MiB) before writing. [[driver-loop]]
- **compose** — build the desired grid: app grid plus sprites by
  `(layer, z, id)` (`scene/compose.rs`, `Composer`). [[layers-compose]]

## D–F

- **deck** — SDK layer that declares widgets with variants and keeps
  them drawn (`ptyrc/deck`, `ptyrc_app::deck`). [[sdk-deck-canvas-sight]]
- **degree** — how much of the screen an app may read, a ladder:
  `none` < `layout` < `shape` < `words` < `text`
  (`ptyrc_rules::grants::Degree`). [[permissions]], [[rules]]
- **declares** — the permissions an app states at `app.start`.
  [[permissions]]
- **draw extension (DrawExt)** — plugin trait: named draw functions,
  effects, border presets. [[plugin-api]], [[draw-ext]]
- **driver / server** — `ptyrc run`: owns the pty of the wrapped program,
  sits between it and the host, serves the socket. [[server-overview]]
- **dynamic frame** — segmentation of the screen into panes, each with
  an extended frame; recognises pane sets again. [[frames-dynamic]]
- **effect** — a native generator owning a sprite's cells, run in the
  driver (`Effect` trait: `render`, `tune`, `period` 50 ms). [[effects]]
- **engine** — `ptyrc_server::Engine`: what the driver delegates drawing
  and method answers to; `ScreenEngine` or `PassThrough`.
  [[server-overview]]
- **enrol** — `app.enrol`: register a foreground app before it connects
  (`ptyrc app NAME`). [[apps-table]]
- **entry** — a registry listing line made by `ptyrc dev entry`.
  [[registry]]
- **event / topic** — server-pushed JSON line for a subscribed topic
  (`frames`, `text`, `cursor`, `input`, `mouse`, `hover`, `move`,
  `widgets`, `colors`, ...; `ptyrc_proto::TOPICS`). [[protocol-wire]]
- **extended frame** — a frame larger than its view: sparse buffer of
  remembered lines addressed by `i64` frame rows; detects scrolls.
  [[frames-raw-extended]]
- **feed** — scroll inferred from the emulator's scroll count when no
  rows align (pager page down). [[frames-raw-extended]]
- **foreground** — app kind: a client enrolled by `app.enrol`.
  [[apps-table]]
- **frame** — a drawable surface with its own coordinate space; ids from
  0. [[frames]]
- **frame key** — a preset's stable name for a pane's content
  (`tmux:in:0/htop:processes`), used to recognise it again.
  [[tui-support]]
- **frame names** — `raw`, `active`, `largest`, `quietest`, `idle`,
  resolved when a sprite is added. [[scene-spec]]
- **free** — heat class `.`: no foreground, the frame's backdrop; also
  the share of static, inkless cells. [[heatmap]]

## G–L

- **gating** — a sprite is drawn only on a usable frame; a structural
  change hides it until stable. [[frames]]
- **grab** — `input.grab`: a client takes named keys before the program;
  they arrive as `input` events. [[hotkey-focus-grab]]
- **grants** — the permissions an app holds this run
  (`grants::Grants`). [[permissions]]
- **grid** — `cols x rows` cells (`ptyrc_vt::Grid`). [[vt-grid]]
- **ground** — the emulator's parser state outside any escape or UTF-8
  sequence; the only point where the driver injects. [[rendering-repair]]
- **guest** — the WebAssembly module of a store app. [[box-engine]]
- **handoff** — (1) `session.handoff`, used by `ptyrc tmux detach`;
  (2) a `plan/handsoff/*-next-steps.md` document. [[tmux]],
  [[plan-documents]]
- **hands** — what of a host read was typed by the user versus answered
  by the terminal (`hands.rs`). [[tapes-hands]]
- **headless** — `ptyrc run --headless --size CxR`: no host terminal;
  host stream discarded or written to `--host-log`. Also `ptyrc-box
  --headless`. [[driver-loop]], [[box-headless]]
- **heatmap** — per frame, per cell EWMAs of activity and occupancy, and
  stillness; gives `safe`, classes, idle. [[heatmap]]
- **heir** — the pane that takes the place of a store app's frame; its
  sprites and widgets move there (`driver/heir.rs`).
  [[server-hosted-apps]]
- **hide key** — `ctrl+t` then `h` (`$PTYRC_HIDE_KEY`): hides all that
  apps drew (`veil.rs`). [[hotkey-focus-grab]]
- **hint** — (1) the indented "what to try" line of an error
  (`hints.rs`); (2) a view hint from a preset or page keys.
  [[errors]], [[frames-raw-extended]]
- **host** — the real terminal the driver writes to. [[pty-host-io]]
- **host colours** — default fg/bg asked of the host (OSC 10/11);
  fallback `#e5e5e5` on `#000000`. [[pty-host-io]]
- **host function** — a call a store app makes to its host (`clock.*`,
  `storage.*`, `file.*`, `probe.*`, `app.result`). [[host-functions]]
- **hotkey** — `ctrl+t ctrl+t` on the host keyboard: focus the next
  asking widget, else run the manager. [[hotkey-focus-grab]]
- **HUD** — a sprite anchored in view space: stays put when the content
  scrolls. [[scene-spec]]
- **identity** — an app's permission key: `native/NAME` for a native
  child, the origin for a store app (`grants::Identity`). [[permissions]]
- **idle** — heat score: share of view cells not hot and still ≥ 10 s;
  idle when ≥ 0.8. Also a frame name. [[heatmap]]
- **ink** — a cell has foreground (`Cell::has_ink`). [[vt-grid]]
- **island** — a disconnected region of an extended frame's buffer,
  allocated on a jump, merged when it meets another. [[frames-raw-extended]]
- **KNOWN** — e2e verdict for a defect recorded in `plan/ideas.md`
  ("Real TUIs"); `FIXED` when it no longer shows. [[scripts]]
- **layer** — paint band: the program is 0; names `wallpaper` -100,
  `back` -1, `front` 1, `hud` 100; `layer.define` adds names.
  [[layers-compose]]
- **limits** — memory and time limits of a guest (`limit-memory`,
  `limit-time`). [[box-engine]]

## M–P

- **manager** — `ptyrc manage`: the menu of the session's apps, run by
  the hotkey as `ptyrc manage --overlay` in a modal widget. [[manage]]
- **manifest** — `ptyrc-app.toml` of a store app. [[app-manifest]]
- **modal** — a widget over the screen that blacks out the rest.
  [[modal-ask-focus]]
- **monitor** — a pane rewritten in place (`htop`, `watch`): edits, no
  scroll, no new island; `Tuning.monitor`. [[frames-dynamic]]
- **motion** — sprite velocity and acceleration in cells/s; moving
  sprites step 30 times a second. [[scene-spec]]
- **native app** — a client app of `ptyrc-apps` (Python), identity
  `native/NAME`; opposed to store apps. [[client-apps-python]]
- **nozzle** — the pointer told to an effect (`hover`, `bomb`) by the
  driver (`ptyrc-rules::nozzle`, `driver/nozzle.rs`). [[rules]]
- **origin** — a store app's identity: `host/owner/repo[#path]`;
  `ptyrc/NAME` for shipped apps. [[store-install-sync]]
- **OS profile** — Landlock and seccomp restrictions applied by
  `ptyrc-box` (`profile.rs`). [[box-profile-assets]]
- **pane** — a rectangle found by segmentation, with its own extended
  frame. [[frames-dynamic]]
- **panel** — heat class `p`: no foreground, a backdrop other than the
  frame's; for segmentation, a rectangle of one backdrop. [[heatmap]]
- **PassThrough** — the engine of `--transparent`: does nothing.
  [[server-overview]]
- **permission** — one named right (`layout`, `shape`, `words`, `text`,
  `front-widget`, `front`, `screen-wide`, `keys-*`, `pointer`,
  `clicks`, `clicks-grab`, `clock`, `storage`, `files`, `files-write`,
  `probe-git`, `probe-system`, `limit-memory`, `limit-time`).
  [[permissions]]
- **pilot** — a client of the socket; also `ptyrc.Pilot` in Python.
  [[python-pilot]]
- **placement** — choose a `w x h` rect with the best mean `safe` plus a
  `prefer` bias; moves only when better for `replace_ms` (2000).
  [[heatmap]]
- **prefer** — one of nine positions or `any`. [[heatmap]]
- **preset (TuiSupport)** — per-program plugin: `detect`, `chrome`,
  `view_hint`, `frame_key`, `segment`, `tuning`. [[tui-support]],
  [[plugin-api]]
- **probe** — `probe.git`, `probe.system`: machine facts for store
  apps (`ptyrc-probe`). [[probe]]

## Q–S

- **quietest** — frame name: least mean activity. [[scene-spec]]
- **raw frame** — frame 0, the whole screen, always present. [[frames]]
- **registry** — a git repository (or server) of pointers to store apps,
  with tiers. [[registry]]
- **repair** — paint only cells where the host differs from the desired
  grid, then restore cursor, pen and modes (`ptyrc_vt::repair`).
  [[rendering-repair]]
- **replay** — play a tape through a driver (`ptyrc replay`).
  [[tapes-hands]]
- **room** — a maximal rectangle of open cells for widget layout
  (`widgets/rooms.rs`). [[widget-borders-layout]]
- **runner** — `ptyrc_box::Runner`, the guest executor. [[box-engine]]
- **safe** — `(1 - activity) * (1 - occupancy)` per cell, exposed as a
  digit 0..9. [[heatmap]]
- **scene** — the sprites, animations, effects and their composition
  (`ptyrc_core::scene::Scene`). [[scene]]
- **segment** — cut a rectangle into panes by separators, bars, boxes,
  panels; guillotine recursion (`frames/segment.rs`). [[frames-dynamic]]
- **session** — one driver, named by `--name` or its pid; reachable at
  `<sockdir>/<session>.sock`. [[protocol-wire]]
- **shape** — `screen.shape`: `#` per inked cell, chosen words as shown
  (`ptyrc_core::shape`); also the `shape` degree. [[core-types]]
- **shipped app** — a store app of `plugins/store-apps/`, origin
  `ptyrc/NAME`, tier `shipped`. [[store-apps]]
- **Sight** — app helper that keeps a frame's text, cursor and info
  current from events. [[sdk-deck-canvas-sight]]
- **snap / `.snap`** — a JSON snapshot of what is shown and the frames
  (`ptyrc snap`, `replay --snap`); `.snap` files hold expected snapshots
  of tapes. [[tapes-hands]]
- **sprite** — a drawing owned by a client, attached to a frame by an
  anchor. [[scene]]
- **store app** — a sandboxed app (JS script or Rust to wasm) run by
  `ptyrc-box`, installed by `ptyrc store`. [[store-overview]]
- **surface** — where a store app may draw: `[app] surface` `widget`,
  `frame` or `screen`; draws are clipped, never refused
  (`ptyrc-rules::surface`). [[rules]]
- **synchronized update** — `CSI ? 2026 h` ... `l` around a burst and
  its repair. [[rendering-repair]]

## T–Z

- **tag / variant** — a widget's tag names the information; variants are
  the sizes it can be shown in. [[widgets]]
- **tape** — a session recorded as JSON lines of bursts with times
  (`--record`, `record.rs`); `.tape` files. [[tapes-hands]]
- **text (degree)** — the top degree: full text of the screen.
  [[permissions]]
- **tick** — timer-driven pass: frames, widgets and scene advance without
  output. [[driver-loop]]
- **tier** — (1) authoring tier: script (JS on the QuickJS guest) or Rust;
  (2) registry tier: `untested`, `tested`, `approved` (and `shipped`
  locally). [[sdk-overview]], [[registry]]
- **tint** — blend mode that changes colours, not glyphs.
  [[layers-compose]]
- **token** — `PTYRC_TOKEN`, 128 random bits hex per child run,
  presented by `auth`. [[permissions]]
- **transparent** — `ptyrc run --transparent`: `PassThrough` engine, no
  model, no coalescing. [[driver-loop]]
- **Tuning** — per-pane parameters a preset returns. [[tui-support]]
- **twin** — the Python client app a store app was ported from; tests
  compare against hashes of the twin's scenes (`twin.js`, made by
  `plan/sessions/22112026-01-migration/*/twin.py`). [[store-apps]]
- **untimed** — `ptyrc-box --untimed`, `dev run --untimed`: no call is
  late, never paused. [[box-engine]]
- **usable** — a frame past its stability wait; sprites draw only on
  usable frames. [[frames]]
- **veil** — the hidden state of everything apps drew (`veil.rs`).
  [[hotkey-focus-grab]]
- **vet** — `ptyrc dev vet`: the registry builder's check of an app
  tree. [[cli-dev]]
- **view** — the screen rectangle showing part of a frame; `origin` is
  the frame position of its top-left cell. [[frames-raw-extended]]
- **Vt** — `ptyrc_vt::Vt`, the emulator; the driver holds two (`app`,
  `host`). [[vt-emulator]]
- **widget** — a small window a client keeps on screen (content in a
  border); the driver chooses where and in which variant. [[widgets]]
- **words** — degree between `shape` and `text`: the cells of declared
  words. [[permissions]]
- **wrapped program** — the program run under the driver's pty.
  [[driver-loop]]
- **yanked** — registry flag withdrawing a version or app. [[registry]]
- **z** — order inside a layer; paint order `(layer, z, id)`.
  [[layers-compose]]
- **zone** — a time zone: `ptyrc_core::zone` reads TZif files and POSIX
  TZ rules; used by the clock host functions. Not a screen region.
  [[time-zones]]

## Divergences

- `plan/design.md`, Vocabulary, defines **app** as the wrapped program;
  the rest of the design and the code (`apps.rs`, `app.*` methods,
  `ptyrc app`) use it for client programs.

## See also

- [[overview]] — the pieces these terms name
- [[architecture]] — how they connect
- [[plan-documents]] — where the binding definitions live
