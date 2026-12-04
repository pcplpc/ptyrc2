# Architecture

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

How ptyrc2 is cut: the crates and their dependency graph, the processes
at run time, where state lives on disk, and the path of output and input
end to end. Each crate has its own pages; this page links to them rather
than repeating them.

Sources: `Cargo.toml`, `rust/*/Cargo.toml`, `plugins/*/*/Cargo.toml`,
`rust/*/src/lib.rs`, `rust/ptyrc-server/src/driver.rs`,
`rust/ptyrc-server/src/engine.rs`, `rust/ptyrc-server/src/store.rs`,
`rust/ptyrc-proto/src/session.rs`, `rust/ptyrc-store/src/install.rs`,
`rust/ptyrc-cli/src/main.rs`, `rust/ptyrc-cli/src/tmux.rs`,
`plan/design.md` (Layout, Rendering, Apps and the manager, Protocol, tmux).

## Workspaces

- One Cargo workspace at the root, `resolver = "3"`, members
  `rust/*`, `plugins/tui-support/*`, `plugins/draw-ext/*`. Shared
  package keys: version `2.0.0`, edition 2024, licence
  `GPL-3.0-or-later`. Workspace dependencies: `ptyrc-vt`, `ptyrc-core`,
  `ptyrc-proto`, `ptyrc-server` (paths), `serde`, `serde_json`,
  `smol_str`, `regex`.
- Outside the workspace (each with its own `[workspace]` table and
  `Cargo.lock`): `sdk/rust/ptyrc-app`, `sdk/rust/tests`
  (`ptyrc-app-tests`), `sdk/rust/examples/*`, and the Rust store apps
  `plugins/store-apps/{cat,flock,life,minimap,pond,shore,stars}`. They
  compile to `wasm32-unknown-unknown` guests ([[sdk-rust]],
  [[store-build]]).
- One uv workspace at the root: members `python/*` (package `ptyrc`)
  and `plugins/client-apps/python` (package `ptyrc-apps`)
  ([[python-client]]).

## Crate dependency graph

From the `[dependencies]` tables (dev-dependencies noted apart):

```
ptyrc-cli (bin `ptyrc`)
 ├─ ptyrc-server ─┬─ ptyrc-vt
 │                ├─ ptyrc-core ── ptyrc-vt
 │                ├─ ptyrc-proto
 │                ├─ ptyrc-rules ─┬─ ptyrc-core
 │                │               ├─ ptyrc-proto
 │                │               └─ ptyrc-vt
 │                ├─ ptyrc-store
 │                └─ ptyrc-probe
 ├─ ptyrc-proto, ptyrc-core, ptyrc-vt, ptyrc-store, ptyrc-probe
 ├─ ptyrc-tui-{vim,tmux,ranger,htop,glances,agent}   (tui-support)
 └─ ptyrc-draw-{shapes,bigtext,rain,snow,sand,borders} (draw-ext)

ptyrc-box (lib + bin `ptyrc-box`)
 ├─ ptyrc-core, ptyrc-vt, ptyrc-proto, ptyrc-rules
 └─ ptyrc-draw-{bigtext,borders,rain,sand,shapes,snow}

ptyrc-tui-*   -> ptyrc-core, ptyrc-vt (+ regex: vim, tmux, ranger, agent)
ptyrc-draw-*  -> ptyrc-core (+ ptyrc-vt: borders, rain, sand, snow)
ptyrc-store   -> (no ptyrc crate)
ptyrc-probe   -> (no ptyrc crate)
ptyrc-proto   -> (no ptyrc crate)
ptyrc-vt      -> (no ptyrc crate)
```

External dependencies:

| crate | external |
|---|---|
| `ptyrc-vt` | `unicode-width 0.2`, `smol_str` |
| `ptyrc-core` | `regex`, `serde`, `serde_json`; unix: `rustix` (fs) |
| `ptyrc-proto` | `serde`, `serde_json`, `rustix` (process, net) |
| `ptyrc-server` | `serde`, `serde_json`, `rustix` (termios, pty, process, event, fs, stdio, net), `libc`, `signal-hook` |
| `ptyrc-rules` | `serde_json` |
| `ptyrc-store` | `flate2` (rust backend), `regex`, `rustix`, `serde`, `serde_json`, `sha2`, `toml`; Linux: `landlock` |
| `ptyrc-probe` | `rustix` (fs, param, process), `serde_json` |
| `ptyrc-box` | `serde_json`, `signal-hook`, `wasmtime 49` (cranelift, no default features); Linux: `landlock`, `libc`, `seccompiler`; dev: `wat`, Linux `nix` |
| `ptyrc-cli` | `clap 4` (derive), `rustix`, `signal-hook`, `serde_json` |

Notes:

- `ptyrc-box` links the draw extensions (registered in
  `ptyrc-box/src/headless.rs`) but no tui-support preset: a headless run
  of a store app (`ptyrc dev test`) has effects but no per-program
  presets. A live store app draws through the driver, which has both.
- `ptyrc-tui-tmux` has `ptyrc-tui-vim` as a dev-dependency (tests of a
  vim inside tmux).
- Plugins are registered at start by `rust/ptyrc-cli/src/plugins.rs`
  (`plugins::engine(transparent, presets)`), the only place that names
  them ([[plugin-api]]).
- `[profile.dev.package.cranelift-codegen] opt-level = 3`: the script
  interpreter is compiled by cranelift at each start of a script app;
  20 s in a plain debug build ([[build-test-lint]]).

Responsibilities in one line each:

| crate | module map | pages |
|---|---|---|
| `ptyrc-vt` | `event`, `grid`, `palette`, `repair`, `sgr`, `vt`, `width` | [[vt-emulator]], [[vt-grid]], [[rendering-repair]] |
| `ptyrc-core` | `frames/{mod,ext,heat,screen,segment}`, `scene/{mod,compose,effect,grid,raster,spec}`, `widgets/{mod,border,rooms}`, `plugin`, `shape`, `types`, `zone` | [[core-types]], [[frames]], [[scene]], [[widgets]] |
| `ptyrc-proto` | `client`, `envelope`, `framing`, `session`, `suggest` | [[protocol-wire]] |
| `ptyrc-server` | `driver` (+ `driver/{asks,heir,hostfn,nozzle,own}`), `engine`, `screen`, `rpc`, `conn`, `apps`, `pty`, `host`, `hostio`, `keys`, `mouse`, `hotkey`, `grab`, `focus`, ... | [[server-overview]] |
| `ptyrc-rules` | `grants`, `lower`, `nozzle`, `surface` | [[rules]] |
| `ptyrc-box` | `abi`, `assets`, `core`, `engine`, `grants`, `headless`, `hostfn`, `live`, `manifest`, `nozzle`, `profile`, `runner`, `script`, `ticks` | [[box-overview]] |
| `ptyrc-store` | `build`, `git`, `hosted`, `http`, `index`, `install`, `manifest`, `options`, `origin`, `page`, `push`, `registry`, `review`, `shipped`, `sync`, `tar`, `tokens`, `tree` | [[store-overview]] |
| `ptyrc-probe` | `git`, `system` | [[probe]] |
| `ptyrc-cli` | `main`, `verbs`, `tools`, `replay`, `apps`, `plugins`, `store`, `storeapp`, `tmux`, `dev/*`, `manage/*` | [[cli]] |

## Processes at run time

| process | started by | talks over | notes |
|---|---|---|---|
| driver (`ptyrc run`) | the user, `ptyrc tmux attach`, a test (`--headless`) | pty (child), stdin/stdout (host), socket (clients) | one level-triggered `poll(2)` loop; blocking work on helper threads (`hostio.rs`, and spawns in `permissions.rs`, `store.rs`, `conn.rs`) ([[driver-loop]]) |
| wrapped program | the driver, on a new pty | pty | its exit status is the driver's |
| client / pilot | anyone | the socket | CLI verbs, `ptyrc-python`, scripts; one app-table entry per pid once it makes a non-`app.*` request |
| child app | the driver: `app.start`, `run --app`, the hotkey | the socket, with `PTYRC_TOKEN` | own process group; stdin, stdout null; stderr to a log file; SIGTERM to its group at session end ([[apps-table]]) |
| foreground app | `ptyrc app NAME` executes `ptyrc-app` after `app.enrol` | the socket | a client enrolled before it connects |
| store app runner | the driver, for `app.start {store}` | the socket, `auth {token}` | `ptyrc-box` running one WebAssembly guest under an OS profile (Landlock, seccomp) ([[box-overview]], [[server-hosted-apps]]) |
| manager | the hotkey `ctrl+t ctrl+t`: `ptyrc manage --overlay` (or the words of `$PTYRC_HOTKEY`) | the socket | a child app drawing a modal widget ([[manage]]) |
| tmux mode | `ptyrc tmux attach` | tmux client commands | replaces the tmux client of a session by `ptyrc tmux wrap` (hidden verb): a driver named `tmux-<session>` whose program is `tmux attach-session -t <id>` ([[tmux]]) |
| host-function workers | the driver | in-process threads | disk (`clock.*`, `storage.*`, `file.*`): one thread; `probe.*`: a pool, one lane per app (`hostio.rs`) |

The runner is found by `ptyrc-server/src/store.rs::runner()`:
`$PTYRC_BOX`, else `ptyrc-box` beside the running binary, else on
`PATH`. `ptyrc-box` finds the script interpreter with
`script::interpreter_path()`: `$PTYRC_JS`, else `ptyrc-js.wasm` beside
the program, else `../share/ptyrc/ptyrc-js.wasm`, else
`sdk/js/interp/target/ptyrc-js.wasm` when run from `target/<profile>/`
of a checkout.

Connection ownership: a connection belongs to the child whose process
group holds its peer (`getpgid` of the `SO_PEERCRED` pid at accept),
else to the client entry of its pid.

## Environment given to children

| variable | set for | meaning |
|---|---|---|
| `PTYRC_SESSION` | wrapped program, child apps | session name |
| `PTYRC_SOCKET` | wrapped program, child apps | socket path |
| `PTYRC_APP` | child apps | app id in the table |
| `PTYRC_TOKEN` | child apps | 128 bits of `/dev/urandom`, hex; one per run; presented by `auth` |

Constants: `ptyrc_proto::session::{ENV_SESSION, ENV_SOCKET, ENV_TOKEN}`.
Other variables read by the binaries are listed in [[build-test-lint]]
and on each crate's page.

## On disk

| path | what | owner page |
|---|---|---|
| `$XDG_RUNTIME_DIR/ptyrc/` (else `/tmp/ptyrc-<uid>/`) | socket directory, mode 0700, must be the user's and not a symlink | [[protocol-wire]] |
| `<sockdir>/<session>.sock` | session socket, mode 0600 (bound under umask 0177); `<session>` is `--name` or the driver pid | [[protocol-wire]] |
| `<sockdir>/<session>.app-<id>.log` | stderr of a child app, truncated at each run, removed with its entry | [[apps-table]] |
| `$XDG_CONFIG_HOME/ptyrc/` (else `~/.config/ptyrc/`) | `permissions.toml` (grants, written by the driver, 0600), `store.toml` (registries), `tokens.toml` (push tokens), `favorites.json` (manager) | [[permissions]], [[registry]], [[manage]] |
| `$XDG_DATA_HOME/ptyrc/` (else `~/.local/share/ptyrc/`) | `apps/<origin>/<commit>/` installed trees, `apps.lock`, `store.flock`, `shipped/` | [[store-install-sync]] |
| `$XDG_STATE_HOME/ptyrc/storage/<origin>/` | per-app storage of store apps | [[storage-files]] |
| `$XDG_CACHE_HOME/ptyrc/` | `registry/<name>/`, `git/<origin>.git`, `build/<origin>`, `shipped/<name>/` | [[store-install-sync]], [[store-build]] |
| `--record FILE`, `--host-log FILE` | tape, host stream; made mode 0600 | [[tapes-hands]] |
| `~/.local/bin` (`uv tool dir --bin`) | installed `ptyrc`, `ptyrc-box`, `ptyrc-app`, `ptyrc-python` | [[scripts]] |
| `<bin>/../share/ptyrc/ptyrc-js.wasm` | installed script interpreter | [[sdk-js]] |

XDG variables count only when absolute (`Dirs::from_env`,
`permissions.rs`). `Dirs::under(root)` puts all five under one root
(tests).

## Output path: child to host

```
child bytes ──pty──> Driver::read_burst (coalesce)
                       │
                       v
               Engine::on_burst  (ScreenEngine, screen.rs)
                 1. app Vt .feed(burst) -> VtEvents
                 2. unpaint rows leaving into host scrollback
                 3. emit the burst; host Vt .feed(burst)
                 4. Frames::update -> Widgets::tick -> Scene::tick
                    desired = Scene::compose(app grid, frames)
                 5. if app Vt in ground: repair(host Vt, desired)
                       │
                       v
               one write to the host (stdout), wrapped in CSI ? 2026 h/l
```

- Coalescing: after a read the driver keeps reading while the pty is
  readable, then polls up to `coalesce_ms` (default 1) for more, bounded
  by 8 ms and 1 MiB; a burst under 32 bytes goes at once (key echo).
- Two `Vt`: `app` (what the program means) and `host` (what the host
  shows; kept only while sprites are up). Invariant at each injection:
  `host` cursor, pen and modes equal `app`'s; `host.grid()` equals the
  desired grid.
- Timer ticks (animations, pool promotion) run steps 4 and 5 alone, and
  only when something changed (`Scene::dirty`, a burst, frames, size).
- `--transparent` uses the `PassThrough` engine: no model, no drawing,
  no coalescing.

Detail: [[rendering-repair]], [[screen-pipeline]], [[frames]],
[[scene]], [[layers-compose]].

## Input path: host to child

Bytes read from stdin (`Driver::pump_stdin`), in order:

1. Terminal replies: the first OSC 10/11 colour replies within 1 s are
   taken out (`replies`); `hands` decides whether the read was typed by
   the user (updates `active_at`, used by `-s auto`).
2. The permission pop-up, when up, takes every key
   (`driver/asks.rs::host_or_ask`); else `Driver::host_input`.
3. `grab::pieces` splits keys from bracketed pastes.
4. The hotkey (`hotkey.rs`): `ctrl+t ctrl+t` focuses the next asking
   widget, else runs the manager; `ctrl+t h` hides everything drawn
   (`veil.rs`, key from `$PTYRC_HIDE_KEY`).
5. Mouse reports (`Driver::sort_mouse`): a report on a sprite becomes a
   `mouse` event, a move a `hover` event; others are re-encoded as the
   program asked, or dropped.
6. A client grab (`input.grab`) takes its keys as `input` events.
7. Else a focused widget takes keys (`input` events with `widget`);
   its escape and close keys end the focus.
8. `Driver::forward_app`: an `input` event to subscribers,
   `Engine::on_input` (may veto), page keys and wheel notches to the
   frames as scroll hints (`paging.rs`), then the pty.

Clients inject with `input.send` (text, keys); it goes to the pty and is
not counted as user typing.

Detail: [[input-keys-mouse]], [[hotkey-focus-grab]], [[tapes-hands]].

## Request path

A client line on the socket -> `conn.rs` (non-blocking, line framed,
`ptyrc_proto::LineDecoder`, `MAX_LINE`) -> `Driver::dispatch` ->
permission check (`ptyrc-rules::grants`) -> app-table methods in the
driver, the rest in `Engine` (`rpc.rs`) -> answer cut to the app's degree
(`lower`) -> reply line; events fan out to subscribed connections.
Detail: [[protocol-wire]], [[rpc-methods]], [[permissions]].

## Divergences

- `plan/design.md`, Layout, marks `rust/ptyrc-box/` as `bin`; it is a
  library (`src/lib.rs`, `Runner`, `Host`, `Limits`) and a binary.
- The dependency sketch of `plan/design.md` omits that `ptyrc-cli`
  depends directly on `ptyrc-core` and `ptyrc-vt`, that `ptyrc-proto`
  depends on `rustix`, that `ptyrc-store` depends on `flate2`, `sha2`
  and `regex`, and that most plugins depend on `ptyrc-vt` as well as
  `ptyrc-core`.

## See also

- [[overview]] — the short picture
- [[repository-layout]] — where each directory sits
- [[server-overview]] — the driver's module map
- [[glossary]] — the terms used here
