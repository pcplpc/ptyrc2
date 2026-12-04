# Driver loop

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

`driver.rs` runs a session: it starts the program on a pty, binds the
session socket, and loops on a level-triggered `poll(2)` over the pty,
the host keyboard, a signal pipe, the listener, the host-function
workers and every connection, with one computed deadline. It routes
keyboard bytes, answers or forwards requests, and writes every byte the
host receives through one path.

Sources: `rust/ptyrc-server/src/driver.rs`,
`rust/ptyrc-server/src/engine.rs`, `rust/ptyrc-server/src/driver/asks.rs`,
`rust/ptyrc-server/src/driver/heir.rs`,
`rust/ptyrc-server/src/driver/nozzle.rs`,
`rust/ptyrc-server/src/driver/hostfn.rs`, `plan/design.md`
("Rendering: pass-through and repair")

## Entry points

```
pub fn run(cfg: Config, engine: Box<dyn Engine>) -> Result<Exit, RunError>
pub fn replay(cfg: Config, replay: Replay,
              factory: Box<dyn FnMut() -> Box<dyn Engine>>) -> Result<i32, RunError>
```

`run`: `Driver::start` → `serve` → `finish`. `Exit { status, handoff }`:
`handoff` is true when the session ended by `session.handoff`.
`replay`: `Driver::start_replay` (no pty, headless, clock of the tape);
`factory` makes the engine at start and at each rewind ([[tapes-hands]]).

## Config

| Field | Default | Meaning |
|-------|---------|---------|
| `argv` | empty | Program and arguments; empty → `Usage` "no command" |
| `name` | `None` | Session name; driver pid when absent |
| `headless` | false | No host terminal |
| `size` | `None` | `(cols, rows)`; headless default 80x24; with a host, used only if the host has no size |
| `host_log` | `None` | Headless: append host stream to this file (mode 0600) |
| `coalesce_ms` | 1 | Quiet time ending a burst; 0: none (CLI sets 0 for `--transparent`) |
| `host_fg`, `host_bg` | `None` | Host default colours; absent ones are asked |
| `ask_host_colors` | true | Send OSC 10/11 queries (CLI: false for `--transparent`) |
| `record` | `None` | Tape path |
| `record_input` | false | Record typed bytes too |
| `presets` | true | Written in the tape header |
| `hotkey` | `None` | Command run by ctrl+t ctrl+t as child app `manage` |
| `hide` | `Some(b'h')` | Key after ctrl+t that hides all |
| `apps` | empty | `(argv, declares)` started as child apps after start |
| `transparent` | false | No app table (`app.*` refused), no hotkey |
| `handoff` | false | `session.handoff` is served |

## Constants

| Name | Value | Use |
|------|-------|-----|
| `BURST_MAX_BYTES` | 1 MiB (`1 << 20`) | Burst size cap |
| `BURST_MIN_WAIT` | 32 bytes | A burst smaller than this is not held for the quiet time |
| `BURST_MAX_TIME` | 8 ms | Burst time cap |
| `PTY_QUEUE_HIGH` | 1 MiB | Host keyboard not polled while this much waits for the program |
| `DEFAULT_SIZE` | 80x24 | No size known |
| `PARTIAL_KEY` | 25 ms | Wait for the rest of an unfinished key |
| `MAX_CONNS` | 256 | Connections; one more is closed at accept |
| `HOST_COLORS_WAIT` | 1000 ms | Wait for OSC 10/11 replies |
| `HANDOFF_WAIT` | 1000 ms | After SIGHUP of a handoff, then SIGKILL (repeated each 1000 ms) |
| `terminate` grace | 300 ms, polled every 10 ms | SIGHUP then SIGKILL on a fatal signal |
| `finish` drain | 200 ms per connection | Blocking flush of answers at exit |
| `drain_pty` | 64 bursts | Output read after the child exited |

Timers in other modules: `hotkey::WINDOW` 350 ms, `screen::IDLE_PERIOD`
250 ms, `IDLE_STEP` 20 ms, `DEBUG_PERIOD` 400 ms, anti-spin 10 ms
(`ScreenEngine::next_wake`).

## Clock

`Clock` (private): `start: Instant`, `rate` from `$PTYRC_CLOCK_RATE`
(finite, > 0; default 1). `elapsed()` = real time × rate; `real(d)` =
`d / rate`. All session deadlines are in session time and converted to
real time for `poll`. Programs in the pty keep real time. In a replay,
`Driver::now()` is the tape's time (`Player::now`).

Pitfall: under `PTYRC_CLOCK_RATE`, every driver timeout (350 ms hotkey
window, 25 ms partial key, 1 s colour wait) shrinks by the same factor.

## State (`struct Driver`)

Grouped by role; all fields private.

- Session: `cfg`, `info: SessionInfo` (name, socket, argv, pid, cols,
  rows, headless), `clock`, `exit_status`, `handoff`, `handoff_kill`.
- Program: `pty: Option<Pty>` (`None` in a replay), `pty_eof`,
  `pty_queue: Vec<u8>` (bytes waiting to be typed), `recorder`,
  `player`.
- Host: `host: Host`, `stdin_open`, `colors: Known`, `replies:
  Replies`, `replies_until`, `host_mouse: HostMouse`, `active_at`
  (unix ms of last user key or mouse), `hands`.
- Keyboard routing: `grab: Option<Grab>`, `hotkey: Option<Hotkey>`,
  `hotkey_app`, `partial: Option<(Vec<u8>, Duration)>`, `pasting`,
  `drop_release`, `typed_by_client`, `veil`.
- Mouse: `hovered`, `hover_heard`, `mouse_held`, `nozzles`,
  `pointable`.
- Clients: `signals`, `listener`, `conns: BTreeMap<ConnId, Conn>`,
  `topics` (union heard), `pending: HashMap<Token, (ConnId, id)>`,
  `cuts`, `after` (messages sent after the current answer),
  `next_conn` (from 1), `next_token` (from 1).
- Apps: `apps: Option<Apps>` (`None` when transparent or replaying),
  `asks: VecDeque<Asking>` (pop-up queue), `given`, `drawn`, `follow`,
  `writes` (storage rate), `hostio`.
- `repaint: bool`: run `on_tick` before the next sleep.
- `factory`: engine maker of a replay.

## Start

`Driver::start(cfg)`:

1. `start::check_command(argv[0])` ([[pty-host-io#start.rs|start]]).
2. `bind_session`: name check; `session::ensure_runtime_dir()`; a
   socket file already there → `Session` error "already running" if a
   driver answers (`session::is_live`), else removed; `umask(0o177)`
   around `UnixListener::bind`, then `chmod 0600`, non-blocking.
3. From here any failure removes the socket. `Signals::install()`;
   `Host::headless(log)` or `Host::terminal()` (raw mode).
4. Size: headless → `cfg.size` or 80x24; else host size, else
   `cfg.size`, else 80x24.
5. Child env: `PTYRC_SESSION`, `PTYRC_SOCKET`. `Hotkey::new(cfg.hide)`
   if (`hotkey` or `hide`) and not `transparent`. `Apps::new(env, socket)`
   unless transparent (env cloned before `TERM` is added). `TERM=
   xterm-256color` if unset.
6. `Recorder::create` if `record`; `pty::spawn(argv, env, cols, rows)`
   (exec failures through `start::exec_error`).
7. `Hostio::spawn(State::from_env(), State::from_env())`; failure is
   tolerated (`hostio: None`).
8. `stdin_open = host.interactive || !headless`.

`Signals` registers SIGWINCH, SIGCHLD, SIGTERM, SIGHUP, SIGINT: each
sets an `AtomicBool` and writes to a non-blocking `UnixStream` pair
(`signal_hook::low_level::pipe`); the loop polls the read end.

## serve: before the loop

1. `engine.on_start`, then `engine.on_host_colors(colors)`.
2. `ask_host_colors()`: OSC 10 / OSC 11 for colours whose source is
   `Default` ([[pty-host-io#hostcolors.rs|hostcolors]]).
3. `start_apps()`: each `cfg.apps` entry goes through the pop-up check
   (`ask_first`) or `app.start` directly; then `show_ask`.

## One iteration

```
 loop {
   [replay] rewound? -> rewind(engine)           new engine, state reset
   [replay] play_tape: feed records due          on_burst / resize / colours
   now = now()
   repaint || next_wake <= now ? -> on_tick(now, out); host.write(out); follow_panes
   exit_status set && (pty_eof || drain_pty) ? -> return status
   expired timers (each checked against now):
     replies_until   -> give up colours; held bytes -> host_input
     handoff_kill    -> SIGKILL app group; rearm +1 s
     partial         -> host_keys(&[], hold=false)
     hotkey.due      -> held ctrl+t flushed -> forward_input
     apps.due        -> apps.tick(now)
   timeout = 0 if repaint
           | replay: min(engine wake, tape due) via player clock
           | min(next_wake, replies_until, hotkey due, handoff_kill,
                 apps.due, partial) - now, scaled to real time
           | None (block)
   ready = wait(timeout)                         poll(2)
   [replay paused] on_stall
   signal pipe readable -> drain
   SIGTERM/SIGHUP/SIGINT -> return terminate(sig)  (128 + sig)
   SIGWINCH  -> resize_from_host
   SIGCHLD or pty_eof -> reap (program, then apps.reap)
   pty readable  -> pump_pty          read_burst -> on_burst -> host.write
   stdin readable -> pump_stdin        colour replies -> host_or_ask
   pty writable or queue non-empty -> flush_pty
   listener readable -> accept
   hostio readable -> host_done        complete pending host functions
   conns readable -> pump_conn (each)  parse, dispatch, respond
   conns writable -> conn.flush
   reap_conns; follow_panes; feed_nozzles; flush_apps
 }
```

`wait` builds the poll set each time:

| Source | Events | Condition |
|--------|--------|-----------|
| pty master | IN, plus OUT if `pty_queue` non-empty | `pty` present and not `pty_eof` |
| stdin | IN | `stdin_open` and `pty_queue.len() < PTY_QUEUE_HIGH` |
| signal pipe | IN | always |
| listener | IN | always |
| hostio wake socket | IN | `hostio` started |
| each connection | IN, plus OUT if `conn.wants_write()` | always |

HUP and ERR count as readable. `EINTR` returns with `signal = true`.

Order matters: the tick runs at the top, before blocking; work found by
`poll` that sets `repaint` (a request, `subscribe`, an effect) makes the
next timeout zero, so its tick runs at the start of the next iteration.

## Engine hooks

The loop calls `Engine` methods through the `hook!` macro: it builds a
`Ctx { info, topics, now, fx }`, runs the body, then `apply(fx)`:
`fx.pty_input` appended to `pty_queue`, `fx.repaint` OR-ed into
`repaint`, `fx.events` emitted by topic, `fx.direct` sent to one
connection, `fx.completions` answer pending tokens (cut to the app's
degree when recorded in `cuts`).

| Hook | Called from | Output |
|------|-------------|--------|
| `on_start` | `serve`, `rewind` | — |
| `on_host_colors` | `serve`, `rewind`, `colors_changed` | — |
| `on_burst(burst, now, out)` | `pump_pty`, `play_tape` | bytes for the host |
| `on_tick(now, out)` | top of loop | bytes for the host |
| `next_wake(now)` | timeout computation | absolute session time |
| `on_resize(cols, rows, now, out)` | `resize` | bytes for the host |
| `on_exit(out)` | `finish` | bytes for the host |
| `on_input(bytes)` | `forward_app` | false keeps bytes from the program |
| `on_paged(dy, at, now)` | `paged` | — |
| `handle(conn, token, method, params)` | `answer` fallback | `Reply::{Ok, Err, Pending}` |
| `on_disconnect(conn)` | `reap_conns` | — |
| `focus`, `focus_next`, `focus_escape`, `focus_close` | keyboard routing | see [[hotkey-focus-grab]] |
| `modal(Option<Modal>)`, `veil(Veil)` | pop-up, hide key | — |
| `mouse_mode`, `app_cursor_keys`, `bracketed_paste` | input encoding | program's modes |
| `sprite_at`, `canvas_at`, `view_of`, `placed_widgets` | mouse, own/heir | — |
| `snapshot`, `resume_events` | `subscribe {snapshot}`, resume | event data |
| `hide_owner`, `move_widgets`, `owned` | apps pause/move | — |
| `stall_wake`, `on_stall` | paused replay | real-time deadlines |
| `session_extras` | `session.info` | extra members |

Every hook has a pass-through default; `PassThrough` uses them all
(`on_burst` copies the burst to `out`). Details: [[server-hosted-apps]].

## Output from the program

`read_burst`: read up to 64 KiB at a time from the non-blocking master
until `BURST_MAX_BYTES`; stop once `BURST_MAX_TIME` has passed since
the first read. On `EAGAIN`: if the burst is under `BURST_MIN_WAIT` or
no time is left, stop; else poll the master up to
`min(coalesce_ms, time left)` and continue if readable. `read` of 0 or
any error but `EINTR`/`EAGAIN` (EIO when the slave side closed) sets
`pty_eof`.

`pump_pty`: record the burst, `on_burst`, then if the burst holds
`ESC [ ?` append `host_mouse.sequence()` (the program may have changed
the host's mouse modes; a client's wish is restored), then one
`host.write`. See [[screen-pipeline]].

## Input to the program

`pty_queue` collects bytes from the keyboard path, `input.send`,
`input.click` and `Ctx::write_pty`. `flush_pty` writes as much as the
master takes (stop on `EAGAIN`; on another error the queue is dropped),
records what was written (`record_input`), and drains it. The host
keyboard is not polled while the queue holds 1 MiB or more:
back-pressure from a program that does not read.

Keyboard path (detailed in [[hotkey-focus-grab]]):

```
stdin -> pump_stdin -> Replies::feed (OSC 10/11 replies out)
      -> hands.touch (active_at)
      -> host_or_ask   (pop-up shown: keys are the pop-up's)
      -> host_input -> host_keys (partial key held 25 ms if focus/paste)
      -> grab::pieces  (bracketed paste split)
          Keys  -> host_typed -> Hotkey::parts (pair, hide, keys)
                               -> forward_input
          Paste -> host_paste
forward_input: sort_mouse (if host mouse on) -> grab | focus | as is
            -> forward_app -> event `input` {bytes} -> on_input
            -> paged -> pty_queue
```

## Requests

`accept`: loop on `accept()`; refuse peers whose `SO_PEERCRED` uid is
neither ours nor root, and any beyond `MAX_CONNS`. Each new connection
gets `ConnId(next_conn)`, is attached to the app table by peer pid
(`apps.attach`), and is sent event `hello` (cut by `lower::hello` for
an app holding less than `text`). A connection of a paused app starts
paused and hidden.

`hello` / `session.info` members: `protocol`, `server`, `session`,
`pid`, `driver_pid`, `argv`, `size`, `headless`, `active_at`,
`host_colors`; `session.info` adds `exited`, `grabbed`, `handoff`,
the engine's extras (`alt_screen`, `title`, `focus`, `modes`) and
`tape` in a replay.

`pump_conn`: each line is a `Request {id, method, params}`; a parse
error answers `BadRequest`. `dispatch` → `dispatch_checked` (attach a
client to the table on its first non-`app.*` request, `auth`, verdict,
host functions, own-rewrites) → `answer`. Methods answered by the
driver itself:

| Method | Handler |
|--------|---------|
| `session.info`, `session.resize`, `session.colors`, `session.handoff` | driver |
| `subscribe` | driver (topics, snapshot, host mouse) |
| `input.send`, `input.click`, `input.grab`, `input.release` | driver ([[input-keys-mouse]], [[hotkey-focus-grab]]) |
| `widget.ask` with `escape:false` and no hotkey | refused here |
| `widget.focus` under a grab | refused here |
| `tape.*` | driver (replay) |
| `app.*` | pop-up check, then `app_call` ([[apps-table]]) |
| `batch` | driver; not nested |
| host functions | `hostfn` ([[server-hosted-apps]]) |
| everything else | `engine.handle` with a fresh token |

`Reply::Pending` stores `pending[token] = (conn, id)`; the answer comes
later through `Ctx::complete`. Pending is refused inside a batch. An
`auth` denied closes the connection after the answer. Methods in full:
[[rpc-methods]]; envelope: [[protocol-wire]].

Topics: `topics` is the union of what connections subscribed, less
what their app may not hear (`ear`), plus `frames` when a surface
follows a pane and `hover`/`mouse` when an effect follows the pointer
(`refresh_topics`). `emit` sends to subscribers not paused, cut per
app degree. Changing `topics` calls `sync_host_mouse`.

## Resize

SIGWINCH → `resize_from_host` → `resize(cols, rows)` if the size
differs: `pty::set_winsize` (the kernel signals SIGWINCH to the
program), record, `show_ask` (pop-up re-rendered), `on_resize`, event
`size {size:[cols,rows]}`, one host write. `session.resize {size}` is
headless only (1..=4096 each), else `BadRequest`.

## Program exit and shutdown

- SIGCHLD or `pty_eof` → `reap`: `try_wait` on the program; status =
  code, or 128 + signal. Then `apps.reap`.
- Once `exit_status` is set, the loop returns as soon as `pty_eof` or
  `drain_pty` (up to 64 more bursts) reports nothing left. Output
  written just before exit is not lost.
- SIGTERM, SIGHUP, SIGINT to the driver: `terminate`: SIGHUP to the
  program's process group, wait up to 300 ms, then SIGKILL and `wait`;
  status 128 + signal. (In raw mode ctrl+c is a byte to the program,
  not SIGINT to the driver.)
- `session.handoff {hangup}` (only with `cfg.handoff`): mark handoff;
  unless `hangup: false`, SIGHUP the group and SIGKILL after 1 s.
- `finish(status)`: `apps.finish()` (children terminated); tape exit
  record; `HOST_OFF` if the host mouse was asked; `on_exit` (CAN if
  inside a sequence, sprites unpainted, open synchronized update
  closed); event `exit {status}`; pending requests answered `Gone`
  "the app exited"; each connection flushed for up to 200 ms; socket
  removed; `host::restore()` (termios). An I/O error of the loop ends
  with status 1.

## Pitfalls

- Never write to stdout except through `Host::write`; the `host` model
  of `ScreenEngine` must see every byte ([[screen-pipeline]]).
- A hook's effects apply after the hook returns; a hook cannot observe
  its own emitted events or queued pty bytes.
- `pending` is keyed by the token allocated last
  (`Token(next_token - 1)`) when `answer` returns `None`; code that
  allocates a token between must keep that order.
- `apps` is `None` both when transparent and in a replay; code paths
  that assume a table must handle both.
- The poll set excludes stdin under keyboard back-pressure: a test
  that floods the program without reading it stops host input.

## Tests

`rust/ptyrc-cli/tests/driver.rs` (`headless_echo_and_exit`,
`exit_status_is_the_apps`, `output_before_exit_is_not_lost`,
`app_environment`, `sigterm_cleans_up`, `handoff_needs_a_successor`,
`a_paste_does_not_end_before_its_end`, ...). Engine-level behaviour:
`rust/ptyrc-server/src/screen_tests.rs` ([[screen-pipeline#Tests|tests]]).

## Divergences

- `plan/design.md` says `--transparent` does not coalesce; the driver
  coalesces per `coalesce_ms`, and it is the CLI that sets it to 0.

## See also

- [[server-overview]] — module map
- [[screen-pipeline]] — what `on_burst`/`on_tick` write
- [[pty-host-io]] — pty, host, hostio, colours
- [[hotkey-focus-grab]] — keyboard routing in detail
- [[input-keys-mouse]] — codecs
- [[apps-table]] — the app table the loop ticks and reaps
- [[server-hosted-apps]] — engine.rs and driver submodules
- [[rpc-methods]] — all protocol methods
- [[tapes-hands]] — recorder, player, replay
