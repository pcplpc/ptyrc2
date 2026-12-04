# Python client: package, connection, shell, clock

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

`python/ptyrc` is the reference client ("pilot") of a ptyrc driver: a
blocking, thread-safe, stdlib-only library that finds a session socket,
speaks the line-delimited JSON protocol and wraps every RPC method in a
Python call. This page covers the package map, socket discovery, the
connection layer (`_wire.py`), the `ptyrc python` console (`shell.py`)
and session time (`clock.py`). The `Pilot` API is on [[python-pilot]].

Sources: `python/ptyrc/pyproject.toml`, `python/ptyrc/README.md`,
`python/ptyrc/src/ptyrc/{__init__,_wire,shell,clock}.py`,
`python/ptyrc/tests/{conftest,tests_support,test_wire,test_lifecycle,test_shell}.py`,
`pyproject.toml` (root), `rust/ptyrc-cli/src/apps.rs`,
`plan/design.md` (section "Python").

## Package map

| module | public names | role |
|---|---|---|
| `__init__.py` | re-exports, see below | the import surface |
| `_wire.py` | `Connection`, `PtyrcError`, `live_sessions`, `runtime_dir`, `socket_path` | socket discovery, framing, request/reply routing, event queue |
| `pilot.py` | `Pilot`, `Frame`, `Sprite`, `Match`, `Cursor`, `find_binary`, `sprite_spec` | the client API ([[python-pilot]]) |
| `widgets.py` | `Widget`, `Widgets` (mixin of `Pilot`), `widget_content` | widget calls ([[python-ui-widgets]]) |
| `ui.py` | `Model`, `Choice`, `Line`, `Text`, `Form`, `Dialog`, `ask`, `Keys`, `Editor`, `Listing`, `cells`, `cut`, `fit`, `foot`, `run`, `wrap`, `DONE`, `CANCEL` | interactive widgets toolkit ([[python-ui-widgets]]) |
| `tools.py` | `Locator`, `Tape`, `Tools` (mixin of `Pilot`), `frame_locator` | locators, clicks, grabs, app table, replays ([[python-tools]]) |
| `clock.py` | `monotonic`, `rate`, `real`, `set_rate`, `sleep` | session time |
| `shell.py` | `main` | `ptyrc-python` console / script runner |

`ptyrc/__init__.py` exports (`__all__`, sorted): `Cursor`, `Frame`,
`Locator`, `Match`, `Pilot`, `PtyrcError`, `Sprite`, `Tape`, `Widget`,
`clock`, `find_binary`, `live_sessions`, `runtime_dir`, `socket_path`,
`sprite_spec`, `ui`, `widget_content`.

`Pilot` is `class Pilot(Tools, Widgets)`: the mixins hold the tool and
widget methods and use `Pilot.call` / `Pilot._request`.

### Packaging and rules

- Distribution `ptyrc` 2.0.0, `requires-python >= 3.13`,
  `dependencies = []`, hatchling, `src/` layout. Script entry point:
  `ptyrc-python = "ptyrc.shell:main"`.
- **Stdlib only** in `python/ptyrc` (AGENTS.md). Modules used: `json`,
  `socket`, `struct`, `threading`, `queue`, `subprocess`, `base64`,
  `unicodedata`, `re`, `code`, `runpy`, `readline` (optional).
- `from __future__ import annotations` and a sorted `__all__` in every
  module ([[conventions]]).
- The root `pyproject.toml` is a virtual uv workspace: members
  `python/*` and `plugins/client-apps/python`; dev group `pytest>=8`,
  `pytest-xdist>=3.8`, `ruff>=0.6`, `ptyrc`, `ptyrc-apps`. Pytest
  options: `-p no:cacheprovider --import-mode=importlib --strict-markers
  -n auto --dist worksteal`, `testpaths = ["python",
  "plugins/client-apps/python"]`. Ruff: line length 88, target py313.
  See [[build-test-lint]].

## Environment variables

| variable | read by | meaning |
|---|---|---|
| `XDG_RUNTIME_DIR` | `runtime_dir()` | socket directory is `$XDG_RUNTIME_DIR/ptyrc`; unset: `/tmp/ptyrc-<uid>` |
| `PTYRC_SOCKET` | `socket_path()`, `_token_for()` | socket path, wins over everything when no session is passed |
| `PTYRC_SESSION` | `socket_path()` | session name (or `auto`) |
| `PTYRC_TOKEN` | `_token_for()` | app token, presented with `auth` only on the socket `PTYRC_SOCKET` names |
| `TMUX`, `TMUX_PANE` | `_of_tmux()` | the tmux session's `@ptyrc` option names the ptyrc session |
| `PTYRC_BIN` | `find_binary()` | path of the `ptyrc` binary (used by `spawn`, `replay`, `show`, `attach`) |
| `PTYRC_CLOCK_RATE` | `clock` (at import) | session seconds per real second, default 1 |

The driver sets `PTYRC_SOCKET` and `PTYRC_TOKEN` for the apps it
starts ([[apps-table]], [[permissions]]).

## Socket discovery

`runtime_dir() -> Path`: `$XDG_RUNTIME_DIR/ptyrc`, else
`/tmp/ptyrc-<uid>`. A session `NAME` listens on `<runtime_dir>/NAME.sock`.

`_trusted_dir()`: the directory is accepted only if `lstat` shows a
directory owned by the current uid with no group/other bits
(`mode & 0o077 == 0`). Otherwise `PtyrcError("gone", "socket directory
…: not a directory of ours" | "open to other users", hint "…mode 0700…")`.
Absent: `None` (no sessions).

`_connect(path, timeout)`: `AF_UNIX` stream socket, then
`SO_PEERCRED`; a listener of another uid raises `PermissionError`
(closed socket). Every connection, probes included, goes through it.

`live_sessions() -> list[str]`: stems of `*.sock` in the trusted
directory, sorted, that accept a connection within 0.5 s. Raises
`PtyrcError` for an untrusted directory.

`socket_path(session=None) -> Path`, in order:

1. `session is None` and `PTYRC_SOCKET` set: that path, unchecked.
2. `session` from the argument, else `PTYRC_SESSION`.
3. `_trusted_dir()` is checked.
4. `session == "auto"`: `_auto()`.
5. A named session: its socket if alive, else `PtyrcError("gone", "no
   such session: NAME")`, hint the live names or `ptyrc run --name
   NAME -- CMD`.
6. No name: the session named by `tmux display-message -p -t
   $TMUX_PANE '#{@ptyrc}'` (5 s timeout; name must match
   `[A-Za-z0-9_-][A-Za-z0-9._-]*`), if its socket is alive.
7. Exactly one live session: it. None: `gone` "no session". Several:
   `bad-request` "N sessions, none chosen", hint lists them.

`_auto()`: connects to each live session, reads `active_at` from the
`hello` event (ms since the epoch, last keystroke on the host keyboard)
and picks the latest, ties broken by the greater name. No session with
`active_at`: the only live one, else `bad-request`. The Rust CLI has
the same rule (`ptyrc_proto::session::auto`, [[protocol-wire]]).

## `_wire.Connection`

```
Connection(path, timeout=5.0, token=None)
  .hello: dict         # data of the hello event
  .identity: str|None  # "native/NAME" after auth, else None
  .events: SimpleQueue # {"event", "data"} dicts, None = closed
  .closed: bool
  .call(method, params=None, timeout=30.0) -> result
  .close()
```

Wire format (details: [[protocol-wire]]): one JSON object per line,
UTF-8, `\n`-terminated. Requests are written compact
(`separators=(",", ":")`, `ensure_ascii=False`):
`{"id": N, "method": M, "params": {...}}`, `id` counting from 1 per
connection. Replies: `{"id", "result"}` or `{"id", "error": {"code",
"message", "hint"?}}`. Events: `{"event": TOPIC, "data": ...}`.

Construction:

1. `_connect(path, timeout)`; an `OSError` becomes `PtyrcError("gone",
   "PATH: …")`. The socket then goes blocking (`settimeout(None)`).
2. A daemon reader thread starts (`_read_loop`).
3. Waits up to `timeout` for the first `hello` event: none →
   `PtyrcError("timeout", "no hello")`; connection closed first →
   `gone`. `hello["protocol"] != 1` (`PROTOCOL`) → `bad-request`.
4. Token: the argument, else `_token_for(path)`: `PTYRC_TOKEN` only when
   `os.path.samefile(path, $PTYRC_SOCKET)` (a token belongs to one
   session). With a token: `call("auth", {"token"})`, `identity` from
   the result; a refusal closes the connection and re-raises.

Reader thread: reads 64 KiB chunks, joins partial lines, splits on
`\n`, skips blank lines. Routing:

- `"event"` key: the first `hello` goes to the hello queue, every other
  event (a later `hello` too) to `events`.
- `"id"` null/absent: a line the driver could not parse; it fails every
  pending call with that message (the sender is among them).
- else: handed to the waiter registered under that id; unknown ids are
  dropped.

On EOF, `OSError` or invalid JSON (`ValueError`): `closed = True`,
every pending call gets `None` (→ `gone`), the hello queue and
`events` get `None`.

`call(method, params, timeout)`:

- Raises `PtyrcError("gone", "connection closed")` if already closed.
- Registers a waiter, sends under a send lock (thread-safe: any thread
  may call).
- A send `OSError`: waits up to `min(timeout, 1)` s for a reply that
  explains it (the driver may have refused the line and closed), else
  `gone`.
- No reply in `timeout` s: `PtyrcError("timeout", "no reply to M")`.
  The waiter is always unregistered, interrupts included.
- `None` → `gone`; `"error"` → `PtyrcError.from_wire`; else `result`.

`close()`: marks closed, `shutdown(SHUT_RDWR)`, closes. The reader then
ends and pushes the `None` sentinels.

### `PtyrcError`

`PtyrcError(code, message="", hint=None)`, an `Exception`; attributes
`code`, `message`, `hint`. `str()` is `"code: message"` plus
`"\n  hint"` when there is one. `from_wire(err)`: from a reply's `error`
member, missing code → `"internal"`.

Codes the client itself produces: `gone` (no socket, closed
connection, driver exited), `timeout` (no hello, no reply, driver did
not start), `bad-request` (ambiguous session, protocol mismatch, name
taken). The others come from the driver ([[rpc-methods]], [[errors]]):
e.g. `bad-params`, `no-frame`, `no-sprite`, `not-usable`,
`unknown-method`. Timeouts of `wait_for`, `wait_idle` and
`Locator.wait` are the builtin `TimeoutError`, not `PtyrcError`.

## `clock.py`: session time

Session time is real time multiplied by `PTYRC_CLOCK_RATE` (parsed as
float; non-numeric, `<= 0` or infinite → 1). The driver reads the same
variable at start, so pilot and driver agree; tests set it to 5 to
shorten waits. Programs in the pty keep real time.

| function | semantics |
|---|---|
| `rate() -> float` | session seconds per real second |
| `set_rate(value)` | new rate from now on; `monotonic()` stays continuous. A driver started later needs the env var to match |
| `monotonic() -> float` | session seconds, monotonic |
| `real(seconds) -> float` | real seconds that `seconds` of session time take (`seconds / rate`) |
| `sleep(seconds)` | sleeps `max(0, seconds) / rate` real seconds |

Where the library uses it: `Pilot.event(timeout)` converts the timeout
with `real()`; `wait_for` / `wait_idle` give the socket
`real(timeout) + 5` s while sending `timeout_ms` in session ms to the
driver; `ui.ask(timeout=)` counts with `clock.monotonic()`. The client
apps use it for every tick ([[client-apps-python]]).

## `shell.py`: `ptyrc python`

```
ptyrc-python                  interactive console
ptyrc-python FILE [ARGS...]   run FILE with `pilot` defined
ptyrc-python -h | --help      the module docstring
```

`main(argv=None) -> int`:

1. `Pilot()` (discovery as above). `PtyrcError` → prints
   `ptyrc: MESSAGE` and the hint on stderr, returns 3.
2. Namespace `{"pilot": pilot, "ptyrc": ptyrc}`.
3. With arguments: `sys.argv = args`, `runpy.run_path(FILE,
   init_globals=namespace, run_name="__main__")`, returns 0 (an
   exception in the script propagates).
4. Without: tab completion through `readline` + `rlcompleter` when
   importable, then `code.interact` with banner `Connected to "ARGV"`
   (the wrapped program's argv), empty exit message.
5. `pilot.close()` in every case.

`ptyrc python [ARGS]` (Rust, `rust/ptyrc-cli/src/apps.rs`,
`apps::python`) `exec`s `ptyrc-python ARGS` (same pid). `--session S`
of the CLI becomes `PTYRC_SESSION=S` and removes `PTYRC_SOCKET`.
The program is found by `apps::find`: `PATH`, then `.venv/bin` or
`venv/bin` in the current directory or any parent, then the same above
the `ptyrc` executable's directory. Not found: status 127, hint
"install ptyrc and ptyrc-apps, or `uv sync` in the source tree". See
[[cli]], [[cli-verbs-tools]].

## Minimal usage

```python
from ptyrc import Pilot

with Pilot() as pilot:                 # discovery as above
    print("\n".join(pilot.text()))
    pilot.draw(["hello"], auto="top-right", fg="yellow")
```

Sprites, subscriptions, grabs and widgets of a connection die with it
unless drawn with `persist=True` ([[python-pilot]]).

## Tests

- `python/ptyrc/tests/`, run with `uv run pytest python/ptyrc` (do not
  run them on a shared, loaded machine: timing tests).
- `conftest.py`: sets `PTYRC_CLOCK_RATE=5` before importing `ptyrc`;
  session fixture `_driver_env` builds `target/debug/ptyrc` with
  `cargo build -q -p ptyrc-cli` if missing, points `PTYRC_BIN` at it,
  puts `XDG_RUNTIME_DIR` and `XDG_CONFIG_HOME` in fresh temp dirs
  (short paths: a socket path is at most 107 bytes; the drivers read
  `permissions.toml` there), removes `PTYRC_SESSION` / `PTYRC_SOCKET`.
  Fixtures `spawn(argv, **kw)` (a `Pilot.spawn` with
  `TERM=xterm-256color`, closed after the test) and `shell` (a bare
  `sh` with a `$ ` prompt).
- `tests_support.py`: `until(check, timeout=4.0)`, `pid_alive(pid)`.
- `test_wire.py`: replies split across chunks among events, a request
  cut by the driver, an unreadable request failing the call.
- `test_lifecycle.py`: spawn/connect/close, app exit ends the session,
  no session, environment naming, socket owned by the user, open
  socket directory refused, `auto`.
- `test_shell.py`: script mode and console mode.

## Divergences

- `plan/design.md` mentions `Pilot.spawn(argv, headless=True)`; the
  code has no `headless` parameter: `spawn` always runs `ptyrc run
  --headless`.
- `shell.py`'s docstring lists the session as `$PTYRC_SESSION`, tmux,
  the only live one; `PTYRC_SOCKET`, when set, wins before all of
  them (`socket_path`).

## See also

- [[python-pilot]] — the `Pilot`, `Frame`, `Sprite` API on this connection
- [[python-tools]] — locators, clicks, grabs, app table, replays
- [[python-ui-widgets]] — widgets and the `ptyrc.ui` toolkit
- [[client-apps-python]] — the apps built on this package
- [[protocol-wire]] — framing, envelope and session discovery, Rust side
- [[rpc-methods]] — every method the client calls
- [[cli]] — `ptyrc python`, `ptyrc app`
