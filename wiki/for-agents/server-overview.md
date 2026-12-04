# ptyrc-server overview

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

`ptyrc-server` is the driver: one process that owns the pty of the
wrapped program, sits between it and the host terminal, and serves the
JSON protocol on a Unix socket. The loop is plumbing; what is drawn and
what most methods answer belongs to an `Engine`. This page maps the
crate's modules, its public surface, its threads and its `unsafe`.

Sources: `rust/ptyrc-server/src/lib.rs`, `rust/ptyrc-server/Cargo.toml`,
`rust/ptyrc-server/src/driver.rs`, `rust/ptyrc-server/src/engine.rs`,
`rust/ptyrc-server/src/start.rs`, `rust/ptyrc-server/src/host.rs`,
`rust/ptyrc-server/src/pty.rs`

## Place in the workspace

Dependencies (`Cargo.toml`): `ptyrc-vt`, `ptyrc-core`, `ptyrc-proto`,
`ptyrc-store`, `ptyrc-probe`, `ptyrc-rules`, `serde`, `serde_json`,
`rustix` (features `termios pty process event fs stdio net`), `libc`,
`signal-hook`. No async runtime. See [[architecture]] for the crate
graph.

The CLI (`ptyrc run`, `ptyrc tmux wrap`, `ptyrc replay`) builds a
`Config` and an engine (`ScreenEngine`, or `PassThrough` for
`--transparent`) and calls `ptyrc_server::run` or `ptyrc_server::replay`
([[cli]]).

## Public surface (`lib.rs`)

| Item | From | Meaning |
|------|------|---------|
| `Config`, `Exit`, `run`, `replay` | `driver` | Start a session; see [[driver-loop]] |
| `Engine`, `Ctx`, `ConnId`, `Token`, `Reply`, `SessionInfo`, `Owned`, `PassThrough` | `engine` | The hook trait the loop drives |
| `ScreenEngine` | `screen` | The real engine; see [[screen-pipeline]] |
| `Replay` | `player` | A tape to replay ([[tapes-hands]]) |
| `Tape` | `record` | Tape file reader/writer ([[tapes-hands]]) |
| `RunError`, `RunErrorKind` | `start` | Start failures and their exit status ([[pty-host-io]]) |
| `key_len`, `key_name` (= `grab::name`) | `grab` | Key splitting and naming ([[input-keys-mouse]]) |

Public modules: `driver`, `engine`, `focus`, `host`, `hostcolors`,
`keys`, `mouse`, `player`, `pty`, `record`, `screen`, `start`, `veil`.
The rest are private.

```
run(cfg: Config, engine: Box<dyn Engine>) -> Result<Exit, RunError>
replay(cfg: Config, replay: Replay,
       factory: Box<dyn FnMut() -> Box<dyn Engine>>) -> Result<i32, RunError>
```

## Module map

| Module | Responsibility | Page |
|--------|----------------|------|
| `driver.rs` | The event loop: pty, host keyboard, signals, socket, timers; dispatch of requests; input routing | [[driver-loop]] |
| `driver/asks.rs` | The permission pop-up queue: `start_apps`, `show_ask`, `host_or_ask` | [[server-hosted-apps]], [[hotkey-focus-grab#Pop-up (`popup.rs`, `driver/asks.rs`)|pop-up]] |
| `driver/hostfn.rs` | Host functions (`clock.*`, `storage.*`, `file.*`, `probe.*`) answered by the driver through `hostio` | [[server-hosted-apps]] |
| `driver/nozzle.rs` | Effects told the pointer: host mouse fed to effects | [[server-hosted-apps]] |
| `driver/own.rs` | What a narrowed app sees of its own: params and answers rewritten | [[server-hosted-apps]] |
| `driver/heir.rs` | Surfaces that follow their pane (`follow_panes`) | [[server-hosted-apps]] |
| `engine.rs` | `Engine` trait, `Ctx`, `Effects`, `PassThrough`, `Modal` | [[server-hosted-apps]], [[driver-loop#Engine hooks|hooks]] |
| `screen.rs` | `ScreenEngine`: two `Vt`, frames, scene, widgets; the burst pipeline | [[screen-pipeline]] |
| `screen_tests.rs` | Unit tests of `ScreenEngine` (test only) | [[screen-pipeline#Tests|tests]] |
| `glyph_tests.rs` | Drawn text reaches the host as glyphs only (test only) | [[screen-pipeline#Tests|tests]] |
| `rpc.rs` | Engine-side protocol methods (`screen.*`, `frame.*`, `draw.*`, `widget.*`, `debug.*`) | [[rpc-methods]] |
| `hints.rs` | Hints for errors: method names, frames, colours, layers, borders | [[input-keys-mouse#hints.rs|hints]], [[errors]] |
| `pty.rs` | Open a pty, spawn the program on it, window size | [[pty-host-io]] |
| `host.rs` | Host terminal: raw mode, restore, the one write path | [[pty-host-io]] |
| `hostio.rs` | Worker threads for blocking host functions | [[pty-host-io#hostio.rs|hostio]] |
| `start.rs` | Command checks, `RunError`, private files | [[pty-host-io#start.rs|start]] |
| `hostcolors.rs` | OSC 10/11 queries and replies; `session.colors` | [[pty-host-io#hostcolors.rs|hostcolors]] |
| `keys.rs` | Key names to bytes (`input.send`), base64 | [[input-keys-mouse]] |
| `mouse.rs` | Mouse reports: parse, encode, host mouse modes, gestures | [[input-keys-mouse]] |
| `paging.rs` | Page keys and wheel notches among typed bytes | [[input-keys-mouse]] |
| `grab.rs` | Key splitting, naming, `input.grab`, bracketed paste pieces | [[input-keys-mouse]], [[hotkey-focus-grab]] |
| `hotkey.rs` | ctrl+t ctrl+t and ctrl+t h sorter | [[hotkey-focus-grab]] |
| `focus.rs` | Widget focus: escape and close keys, `widget.ask/release/focus/blur` | [[hotkey-focus-grab]] |
| `popup.rs` | The permission pop-up screen (pure) | [[hotkey-focus-grab]] |
| `veil.rs` | The key that hides all (pure) | [[hotkey-focus-grab]] |
| `apps.rs` | The app table: start, stop, pause, move, reap | [[apps-table]] |
| `conn.rs` | One client connection: line framing, send queue | [[protocol-wire]] |
| `permissions.rs` | Declared permissions, resolution against the answers file | [[permissions]] |
| `grants.rs` | Identity, grants, verdicts per method and topic | [[permissions]] |
| `lower.rs` | Re-export of `ptyrc-rules` lowering (answers cut to a degree) | [[server-hosted-apps]], [[rules]] |
| `storage.rs` | `storage.*` of apps | [[storage-files]] |
| `files.rs` | `file.*` of apps | [[storage-files]] |
| `store.rs` | Store apps started by the driver | [[storage-files]] |
| `record.rs` | Tape recorder and format | [[tapes-hands]] |
| `player.rs` | Tape player (replay) | [[tapes-hands]] |
| `hands.rs` | Sorts what the user types from what the host answers (`active_at`) | [[tapes-hands]] |

## Processes and threads

- One driver process per session. The wrapped program is its child,
  session leader of its own pty ([[pty-host-io]]).
- Child apps (`app.start`, the hotkey's manager, `Config::apps`) are
  further children, managed by `apps.rs` ([[apps-table]]).
- Threads of the driver: the main thread runs the loop; `hostio`
  starts one disk worker (`ptyrc-hostio`) and `POOL` = 4 probe workers
  (`ptyrc-probe`). `signal-hook` installs handlers, no thread. Nothing
  else blocks the loop except `Host::write` (it waits for room on a
  non-blocking stdout) and `terminate` (up to 300 ms).

## Session socket and environment

- Socket: `ptyrc_proto::session::socket_path(name)` =
  `$XDG_RUNTIME_DIR/ptyrc/<name>.sock`, else
  `/tmp/ptyrc-<uid>/<name>.sock`. Directory mode 0700, socket mode
  0600 from its creation (umask 0177 around `bind`). Details in
  [[driver-loop#Start]].
- Name: `Config::name`, else the driver pid. `auto` is refused; valid
  names are `[A-Za-z0-9._-]`, at most 64 bytes, not starting with `.`.
- The program gets `PTYRC_SESSION=<name>`, `PTYRC_SOCKET=<path>`, and
  `TERM=xterm-256color` if the driver has no `TERM`. Child apps get
  the same two plus `PTYRC_TOKEN` (set by `apps.rs`), not the `TERM`
  default.
- Read by the driver: `PTYRC_CLOCK_RATE` (session clock rate, default
  1), `XDG_RUNTIME_DIR`, `TERM`, `TZ`/`TZDIR` (hostio), `PATH`
  (command check). Read by the CLI to build `Config`: `PTYRC_HOTKEY`,
  `PTYRC_HIDE_KEY` ([[hotkey-focus-grab]]).

## `unsafe`

The only crate besides one module of `ptyrc-box` where `unsafe` is
allowed ([[conventions]]). Two blocks, both with a `SAFETY` comment:

| Where | What | Why it is sound |
|-------|------|-----------------|
| `pty::spawn` | `Command::pre_exec` closure: `setsid()`, `ioctl_tiocsctty(stdin)` | Runs between fork and exec; two async-signal-safe syscalls, no allocation. Makes the program session leader with the pty as controlling terminal. |
| `host::default_sigpipe` | `libc::signal(SIGPIPE, SIG_DFL)` | Restores a default disposition, installs no handler; to be called before any thread starts. Used by clients whose output pipe closes. |

## Exit statuses

`RunError::exit_status`: `Usage` 2, `Session` 3, `Io` 5,
`NotExecutable` 126, `NotFound` 127. A session that ran returns the
program's status, 128 + signal if it was killed, 128 + signal if the
driver got SIGTERM/SIGHUP/SIGINT, 1 after a driver I/O error.

## Tests

- Unit tests sit in each module (`#[cfg(test)] mod tests`), plus
  `screen_tests.rs` and `glyph_tests.rs`.
- End-to-end tests of the driver run the `ptyrc` binary:
  `rust/ptyrc-cli/tests/driver.rs`, `hotkey.rs`, `hide.rs`,
  `focus.rs`, `popup.rs`, `overlay.rs`, `hostfn.rs`, `tapes.rs`.
- Run with `cargo test -p ptyrc-server` and `cargo test -p ptyrc-cli
  --test driver` ([[build-test-lint]], [[testing]]).

## See also

- [[driver-loop]] — the loop, its state and timers
- [[screen-pipeline]] — from child output to the host terminal
- [[pty-host-io]] — pty, host terminal, workers, colours
- [[input-keys-mouse]] — key and mouse codecs
- [[hotkey-focus-grab]] — who gets the keyboard
- [[server-hosted-apps]] — engine.rs and the driver submodules
- [[rendering-repair]] — the vt side of repair
