# Pty and host I/O

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

The driver's system edges: the pty of the program (`pty.rs`), the host
terminal (`host.rs`), start-time checks and errors (`start.rs`), the
worker threads for host functions that may block (`hostio.rs`), and the
host's default colours (`hostcolors.rs`).

Sources: `rust/ptyrc-server/src/pty.rs`, `rust/ptyrc-server/src/host.rs`,
`rust/ptyrc-server/src/start.rs`, `rust/ptyrc-server/src/hostio.rs`,
`rust/ptyrc-server/src/hostcolors.rs`,
`rust/ptyrc-server/src/driver.rs`, `rust/ptyrc-proto/src/session.rs`

## pty.rs

```
pub struct Pty { pub master: OwnedFd, pub child: Child }
pub fn spawn(argv: &[String], env: &[(String, String)], cols: u16, rows: u16) -> io::Result<Pty>
pub fn set_winsize(fd: impl AsFd, cols: u16, rows: u16) -> io::Result<()>
pub fn winsize(fd: impl AsFd) -> Option<(u16, u16)>
```

`spawn`:

1. `openpt(RDWR | NOCTTY | CLOEXEC)`, `grantpt`, `unlockpt`, `ptsname`.
2. Open the slave with `O_NOCTTY` (std adds `O_CLOEXEC`); set the window
   size on the master.
3. `Command`: args, `env` added to the inherited environment, the slave
   as stdin, stdout, stderr.
4. `pre_exec` (the one `unsafe` of this file): `setsid()`, then
   `TIOCSCTTY` on stdin: the program is session leader, the pty its
   controlling terminal. Both calls are async-signal-safe and do not
   allocate.
5. Spawn; set the master `O_NONBLOCK`.

`winsize` returns `None` for a non-terminal or a zero size.
`set_winsize` on the master makes the kernel send SIGWINCH to the
foreground process group.

Signals to the program go to its process group (`kill_process_group`
on the program's pid, which is the group id since `setsid`).

## host.rs

```
pub struct Host { pub interactive: bool, headless: bool, log: Option<File> }
impl Host {
    pub fn terminal() -> io::Result<Host>
    pub fn headless(log: Option<File>) -> Host
    pub fn size(&self) -> Option<(u16, u16)>
    pub fn write(&mut self, bytes: &[u8]) -> io::Result<()>
}
pub fn restore()
pub fn default_sigpipe()
```

- `terminal()`: if stdin is a tty: save its termios in the static
  `SAVED: Mutex<Option<Termios>>`, install a panic hook that calls
  `restore()` then the previous hook, and set raw mode
  (`Termios::make_raw`, `TCSADRAIN`). `interactive = isatty(stdin)`.
- `headless(log)`: output dropped, or appended to `log`.
- `size()`: `None` headless; else window size of stdout, else stdin.
- `write`: the one path to the host. Writes all bytes in order to
  stdout; on `EAGAIN` (someone set the terminal non-blocking) polls for
  `POLLOUT` and retries; `EINTR` retried; 0 → `WriteZero`.
- `restore()`: take the saved termios and set it back (`TCSADRAIN`).
  Idempotent. Called by `Drop for Host` (interactive), by the panic
  hook, and at the end of `Driver::finish`.
- `default_sigpipe()`: `SIGPIPE` to `SIG_DFL` (`unsafe`, no handler
  installed); for clients, before any thread starts.

### Terminal modes on the host

| Mode | Set by | Restored by |
|------|--------|-------------|
| Raw termios | `Host::terminal` | `host::restore` (exit, panic, Drop) |
| Mouse `?1002h ?1006h` (`HOST_ON`) or `?1003h ?1006h` (`HOST_HOVER`) | `sync_host_mouse`, only while a client listens to `mouse`/`hover` and the host is interactive | `HostMouse::leave(Off)`: `HOST_OFF` then the program's own modes; `HOST_OFF` at `finish` |
| Synchronized update `?2026h/l` | `ScreenEngine` around repairs | closed by the engine; `on_exit` closes any open one |
| OSC 10 / OSC 11 queries | `ask_host` | — (queries) |

The driver does not switch to the alternate screen, hide the cursor,
or enable bracketed paste, focus reports or a keyboard protocol on the
host: those come from the program's own bytes, passed through, and are
the program's to undo. At exit the driver writes CAN if the host is
inside a sequence and closes an open synchronized update
([[screen-pipeline#on_exit]]); it does not reset modes the program left
set.

`HOST_OFF` = `ESC[?1002l ESC[?1003l ESC[?1000l ESC[?9l ESC[?1006l`.

## start.rs

```
pub enum RunErrorKind { Usage, Session, Io, NotExecutable, NotFound }
pub struct RunError { pub kind, pub message: String, pub hint: Option<String> }
pub fn check_command(program: &str) -> Result<(), RunError>
pub fn exec_error(program: &str, e: &io::Error) -> RunError
pub(crate) fn private_file(path: &Path, append: bool) -> io::Result<File>
pub(crate) fn describe(e: &io::Error) -> String
```

| Kind | Exit status | Cases |
|------|-------------|-------|
| `Usage` | 2 | no command, empty command, bad or `auto` session name, tape not creatable |
| `Session` | 3 | name taken (live socket), no runtime dir, bind failed |
| `Io` | 5 | other system errors (`From<io::Error>`) |
| `NotExecutable` | 126 | a directory, no exec bit, `ENOEXEC`, missing interpreter (`ENOENT` at exec), `EACCES` |
| `NotFound` | 127 | not in `PATH`, path does not exist |

`check_command` mirrors `execvp`: a name with `/` is checked as a path
(hint names a missing parent directory); else `PATH` is searched; the
hint suggests `./name` when a local file exists, or the nearest command
of `PATH` (edit distance ≤ 2, `suggest::nearest`). `describe` strips the
`(os error N)` tail. `private_file` creates with mode 0600 (truncate or
append) and chmods an existing own regular file open to others back to
0600: used for tapes and `--host-log`.

## Session socket

`session::runtime_dir()` = `$XDG_RUNTIME_DIR/ptyrc` (non-empty), else
`/tmp/ptyrc-<uid>`; `ensure_runtime_dir` creates it 0700 and closes an
open one. Socket `<dir>/<name>.sock`, mode 0600 from bind. Peers are
checked by `SO_PEERCRED`: same uid or root. Environment given to the
program: `PTYRC_SESSION`, `PTYRC_SOCKET`; child apps also
`PTYRC_TOKEN`. See [[driver-loop#Start]], [[protocol-wire]].

## hostio.rs

Host functions that may block run off the loop, answered later through
the pending-token mechanism.

| Constant | Value | Meaning |
|----------|-------|---------|
| `QUEUE` | 64 | Jobs queued per lane; more → `not-usable` "host busy" |
| `POOL` | 4 | Probe threads |
| `ZONES_KEPT` | 64 | Parsed time zones cached (cleared when full) |

- Lanes: `Lane::Disk` (one thread `ptyrc-hostio`, a bounded
  `sync_channel(QUEUE)`, in order: `clock.*`, `storage.*`, `file.*`)
  and `Lane::Probe(app)` (`probe.*`), one lane per app on a pool of
  `POOL` threads `ptyrc-probe`: one job of an app at a time, apps in
  turn (`ready` queue), so one app's hung `git` holds one thread.
- `State`: `tzdir` (`zone::database()`), `tz` (`$TZ`), `localtime`
  (`/etc/localtime`), zone cache, `storage` root, per-app `Probes`
  (system sampler, last `probe.git`), `git` (`git` of `PATH`). Each
  probe lane gets a fresh state (`State::like`).
- `type Job = Box<dyn FnOnce(&mut State) -> Result<Value, RpcError> + Send>`.
- `Hostio::spawn(disk, probe)`, `submit(lane, token, job)`,
  `forget(app)` (drop a lane now if idle, else after its queue),
  `fd()` (readable when answers wait), `drain()` (answers ready).
- Wake: workers send `(Token, Result)` on an mpsc channel and write one
  byte to a non-blocking socket pair; the loop polls the other end and
  calls `host_done` ([[server-hosted-apps]]).
- `Drop`: marks the pool closed and wakes all probe threads; the disk
  worker ends when its sender drops.
- `State::wall_ms()`: the wall clock, never scaled by
  `PTYRC_CLOCK_RATE`.

Tests (in module): `in_order_and_woken`,
`a_full_queue_is_refused_and_a_lane_held_stalls_not_the_others`,
`a_lane_an_app_its_state_its_own_one_job_at_a_time`.

## hostcolors.rs

```
pub const QUERY_FG: &[u8] = b"\x1b]10;?\x1b\\";
pub const QUERY_BG: &[u8] = b"\x1b]11;?\x1b\\";
pub enum Source { Default, Option, Host, Client }
pub struct Known { pub colors: HostColors, pub from: [Source; 2] }   // [0] fg, [1] bg
pub struct Change { pub colors: [Option<Rgb>; 2], pub ask: bool }
pub struct Replies { want: [bool; 2], held: Vec<u8> }
pub struct Fed { pub forward: Vec<u8>, pub colors: [Option<Rgb>; 2] }
```

- Defaults (`HostColors::default`): fg `#e5e5e5`, bg `#000000`.
  `Known::new(fg, bg)`: given ones are `Option`, others `Default`.
- `Known::json()`: `{"fg": "#rrggbb", "bg": "#rrggbb", "from": {"fg":
  name, "bg": name}}`; names `default`, `option`, `host`, `client`.
- Asking (`Driver::ask_host`): only if `cfg.ask_host_colors`, the host
  is interactive, stdout is a tty, and a colour is wanted.
  `replies.expect(fg, bg)`, deadline now + 1000 ms, write the queries.
  At start only `Default` colours are asked.
- `Replies::feed(bytes)`: fast path when nothing is awaited and no
  `ESC ] 1` is present. Else parse each `ESC ] 1 {0|1} ; spec (BEL |
  ESC \)`; spec printable, at most `REPLY_MAX` = 48 bytes, parsed by
  `ptyrc_vt::palette::parse_color_spec`. An awaited reply is taken out;
  an unawaited one (the program asked) is read for its colour and left
  in `forward`. A partial reply at the end of a read is held while a
  reply is awaited.
- Timeout: at the deadline `give_up()` returns held bytes, which go on
  to the keyboard path; defaults stand.
- Every colour read updates `Known` (source `Host`) even from a reply
  the program asked for. A change → `colors_changed`: tape record,
  `on_host_colors`, event `colors` (same object as `json()`), one
  repaint (alpha mixes recomputed).
- `session.colors {fg, bg, ask}` (`Change::parse`): a colour is
  `#rrggbb`, a name or `0..255` (`ColorSpec`), `default` refused;
  unknown member refused. Sets with source `Client`; `ask` re-asks the
  host for those not given. Answer: `json()` plus `asked: bool`.

Tests (in module and `screen_tests.rs`):
`host_colours_set_at_run_time_remix_in_one_repaint`.

## Pitfalls

- Raw mode clears `ISIG`: ctrl+c, ctrl+z reach the program as bytes;
  only external signals reach the driver.
- A panic restores termios through the hook, but a `SIGKILL` of the
  driver leaves the host raw.
- Colour replies are taken from the keyboard stream: during the first
  second, bytes resembling `ESC ] 1` are held until complete.
- `TERM` default applies to the program only, not to child apps.

## See also

- [[driver-loop]] — when each of these is called
- [[screen-pipeline]] — bytes written to the host
- [[server-hosted-apps]] — host functions over `hostio`
- [[storage-files]] — `storage.*`, `file.*` jobs
- [[probe]] — `probe.*` jobs
- [[protocol-wire]] — session discovery and sockets
