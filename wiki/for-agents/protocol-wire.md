# Protocol: the wire

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

How a client talks to a driver: the socket, the framing, the three message shapes, the handshake, sessions, error objects. The crate `ptyrc-proto` holds the shared definitions and a blocking Rust client; the driver's side is `ptyrc-server/src/conn.rs` and the dispatch in `driver.rs`.

Sources: `rust/ptyrc-proto/src/{lib,framing,envelope,session,client,suggest}.rs`, `rust/ptyrc-server/src/conn.rs`, `rust/ptyrc-server/src/driver.rs` (`bind_session`, `accept`, `pump_conn`, `dispatch`, `dispatch_checked`, `answer`, `batch`, `apply`, `emit`, `finish`), `rust/ptyrc-server/src/hints.rs`, `plan/design.md` ("Protocol").

## Transport

- Unix stream socket, one per session: `<runtime dir>/<session>.sock`.
- Runtime dir (`session::runtime_dir()`): `$XDG_RUNTIME_DIR/ptyrc` when the variable is set and non-empty, else `/tmp/ptyrc-<uid>`.
- The driver (`driver::bind_session`) creates the directory mode 0700 (`session::ensure_runtime_dir()`; an existing one of this user with group/other bits is chmod'ed to 0700; one that is not a directory of this user, or a symlink, is refused). It binds the socket under umask 0177 (mode 0600 from the first instant), then chmods 0600, sets it non-blocking.
- Session name: `Config::name`, else the driver pid. `session::valid_name()`: `[A-Za-z0-9._-]{1,64}`, not starting with `.`, not `auto`. An existing socket with a live listener refuses the start ("already running"); a stale one is removed.
- At accept (`Driver::accept`) the peer is read with `SO_PEERCRED`: not this uid and not root, or already `MAX_CONNS` = 256 connections: the stream is dropped silently.
- A client (`session::connect()`) checks the listener's uid with `SO_PEERCRED` and refuses another user's socket (`PermissionDenied`), wherever the path came from.
- On exit (`Driver::finish`) the socket file is removed.

## Framing

`framing.rs`. UTF-8 JSON, one object per line.

| item | value |
|---|---|
| terminator | `\n`; a trailing `\r` is stripped; empty lines are skipped |
| `MAX_LINE` | `16 << 20` bytes (16 MiB), newline excluded |
| encoder | `encode(&Value) -> Vec<u8>`: `serde_json::to_vec` + `\n` (serde escapes any newline inside strings) |
| decoder | `LineDecoder::{new, push(&[u8]), next_line() -> Result<Option<Vec<u8>>, FrameError>, pending()}`; incremental, rescans only new bytes |
| error | `FrameError::TooLong`: unrecoverable, the stream cannot be resynchronised |

Driver side (`Conn`): a line over `MAX_LINE` is answered once `{"id":null,"error":{"code":"bad-request","message":"line too long","hint":"a request is one line of at most 16 MiB"}}`, then the connection is closed. Reads and writes are non-blocking; output is queued in `Conn::out`. A client that does not read is closed once `MAX_QUEUED` = 64 MiB is queued. At driver exit each queue is drained blocking for at most 200 ms (`Conn::drain_blocking`).

## Messages

`envelope.rs`. Three shapes, distinguished by members:

| direction | shape | Rust |
|---|---|---|
| client to server | `{"id": ANY, "method": STR, "params": ANY}` | `Request` (`id`, `params` default `null`) |
| server to client, answer | `{"id": ANY, "result": ANY}` or `{"id": ANY, "error": ERROR}` | `envelope::response(id, Result)` |
| server to client, unsolicited | `{"event": STR, "data": ANY}` | `Event`, `envelope::event(topic, data)` |

- `id` is any JSON value, echoed as given; `null` when absent. The server never interprets it. Ids need not be unique; the Rust `Client` uses integers from 1.
- `params` `null` or absent is read as `{}` by every handler (`rpc::parse`).
- `Incoming::from_value()` classifies a line: a member `event` makes an event; else `id` plus `error` or `result` makes a response; else `None` (a protocol error for `Client`).
- A request line that is not JSON, or lacks a string `method`: `bad-request`, the `id` recovered from the line when it parses as an object, else `null`; the connection stays open.
- Answers come in request order per connection except for pending requests (below). Events may arrive between a request and its answer.

### Pending answers

A handler may answer later (`engine::Reply::Pending`, completed with `Ctx::complete(token, result)`): `screen.wait`, `tape.seek` and `tape.step` (answered at the next pause of the tape), host functions run on the worker (`clock.*` when held, `storage.*`, `file.*`, `probe.*` when held), and `app.*` starts held by the permission pop-up. The driver keeps `pending: Token -> (ConnId, id)`. A client that disconnects loses its pending requests silently. At driver exit every pending request is answered `gone` ("the app exited"). In a replay, a seek back answers the requests the old engine held `not-usable` ("the tape was rewound").

### Batch

`batch {calls: [{method, params}, ...]}` runs each call through the same dispatch (`in_batch = true`), in order, and answers `{"results": [{"result": ...} | {"error": ...}, ...]}`; the whole shows in one repaint. Refused inside a batch with `bad-request`: `batch` itself, `auth`, any request that would be pending (`screen.wait`, held `clock.*`, `storage.*`, `file.*`, held `probe.*`, an `app.*` start that needs the pop-up, `app.permissions`). `tape.*` moves in a batch answer `{}` at once. Each call is checked against the app's grants one by one ([[permissions]]).

## Handshake and session

1. Connect. The server sends `{"event":"hello","data":HELLO}` at once, before any request.
2. Optionally `auth {token}` as the first request (see [[permissions#Who asks|permissions]]); later, twice, or in a batch: `bad-request`. A token not known: `denied`, then the connection is closed.
3. Requests, `subscribe`, events, until either side closes.
4. At the app's exit: `exit {status}` to subscribers, pending answers `gone`, connections drained and closed.

HELLO (`Driver::hello`):

| member | value |
|---|---|
| `protocol` | `PROTOCOL` = 1 |
| `server` | `SERVER` = `"ptyrc/<crate version>"` |
| `session` | session name |
| `pid` | pid of the wrapped program; 0 in a replay |
| `driver_pid` | pid of the driver |
| `argv` | the wrapped command |
| `size` | `[cols, rows]` |
| `headless` | bool; a replay is headless |
| `active_at` | Unix ms of the last key, paste or mouse report the user made on the host keyboard; `null`: never (always null headless). See [[tapes-hands#Hands of the user]] |
| `host_colors` | `{"fg":"#rrggbb","bg":"#rrggbb","from":{"fg","bg"}}`, `from` one of `host`, `option`, `client`, `default` |

A connection that the driver attributes at accept to a child holding less than `text` gets a cut hello (`lower::hello`: `protocol`, `server`, `size`, `headless`; `host_colors` from `shape`), token or not ([[permissions#The cut answers]]).

Versioning: a single integer `protocol`, currently 1, sent in `hello`. No negotiation; a client decides what to do with another value. Additions are made by new members and methods; readers ignore unknown members.

## Errors

`RpcError { code: ErrorCode, message: String, hint: Option<String> }`, serialised `{"code","message"[,"hint"]}`; `hint` omitted when none.

| code | meaning | CLI exit (`RpcError::exit_status`) |
|---|---|---|
| `bad-request` | not a request, not allowed here (in a batch, not a replay, no table, no successor...) | 2 |
| `unknown-method` | no such method | 2 |
| `bad-params` | a param missing, of a wrong type, out of range, an unknown member | 2 |
| `no-frame` | no such frame | 4 |
| `no-sprite` | no such sprite, widget, or app id | 4 |
| `not-usable` | the object exists but cannot do this now (state, limits, size) | 4 |
| `timeout` | defined; not sent by the Rust server (see Divergences) | 4 |
| `gone` | the app exited, the app left the table | 5 |
| `denied` | a permission or a closed method ([[permissions]]) | 4 |
| `cancelled` | the user pressed esc on the driver's pop-up | 4 |
| `no-file` | no such file handle, asset or child | 4 |
| `internal` | a bug or an I/O failure inside the driver | 5 |

`ClientError::exit_status`: 3 no session (`Select`), the code's status for `Rpc`, 5 for `Io`, `Protocol`, `Closed`. See [[errors]].

Hints are written by the driver (`ptyrc-server/src/hints.rs`: `explain`, `unknown_method`, `widget`, `words`) so that every client shows the same words: valid values (frames, colours, anchors, topics, borders...) and the nearest one. For an app that holds less than `text`, hints of `no-frame` and `no-sprite` are dropped (`lower::scrub`): they would list what the app may not read.

## Suggest

`suggest.rs`, used for hints.

- `distance(a, b)`: optimal string alignment distance (insert, delete, substitute, transpose neighbours).
- `nearest(word, candidates)`: case-insensitive; a candidate that starts with `word` (`word` at least 2 bytes) counts as distance 1; accepted when distance `<= max(1, chars(word) / 3)`; first best wins.
- `did_you_mean(word, candidates)`: `"did you mean X? "` or `""` (note the trailing space; callers concatenate a list after it).

Used by: unknown method (`hints::unknown_method`, over `hints::METHODS`), unknown `app.*` (over the nine table methods), unknown topic (`TOPICS`), mouse buttons and modifiers of `input.click`, session names (`SelectError::NotFound`).

## Session selection (client side)

`session.rs`. Environment set by the driver for its wrapped program and child apps: `PTYRC_SESSION` (`ENV_SESSION`), `PTYRC_SOCKET` (`ENV_SOCKET`); for child apps also `PTYRC_APP`, `PTYRC_TOKEN` ([[apps-table]]).

`select(explicit)`:

1. `explicit`, else `$PTYRC_SESSION` (non-empty). `auto`: `auto()`. An invalid name: `BadName`. Connect to its socket: refused connection removes the stale socket and gives `Dead`; other failures give `NotFound(name, live)`.
2. Else the session named by the tmux option `@ptyrc` of this process's pane (`tmux display-message -p -t $TMUX_PANE '#{@ptyrc}'`, only when `$TMUX` is set), if live.
3. Else the only live session; none: `SelectError::None`; several: `Ambiguous`.

Every path first checks `trusted_dir()`: a runtime dir that is not a directory of this user or has mode bits for others gives `Unsafe` (no session is used there).

`list()`: live sessions sorted by name; entries `<valid name>.sock` that are sockets; a refused connect removes the file. `auto()`: among live sessions, the one with the greatest `active_at` (read from each `hello`, 500 ms read timeout); ties: the last by name; none typed in: the only one, else `Untouched`.

`SelectError` variants and hints: `None`, `BadName`, `NotFound`, `Dead`, `Ambiguous`, `Untouched`, `Unsafe`; `SelectError::hint()` names the command to try.

Token discovery: `token_for(path)` returns `$PTYRC_TOKEN` only when `path` is (or canonicalises to) `$PTYRC_SOCKET`: a token is of one session.

## The Rust client

`client.rs`, blocking, one connection.

- `Client::connect(path)`: `session::connect`, read `hello` within 5 s (else `Protocol("hello timed out")`; another first message: `Protocol("no hello")`), then `auth` with `token_for(path)` when present.
- `Client::connect_as(path, token)`, `Client::connect_session(explicit)`.
- `hello() -> &Value`, `call(method, params) -> Result<Value, ClientError>` (events read meanwhile are queued; responses with another id are dropped), `subscribe(&[&str])`, `next_event(Option<Duration>)`.
- `ClientError`: `Select`, `Io`, `Protocol`, `Rpc(RpcError)`, `Closed`; `hint()`, `exit_status()`.

The Python counterpart is `python/ptyrc/src/ptyrc/_wire.py` ([[python-client]]); the store app's view is `sdk/template/PROTOCOL.md` ([[sdk-overview]]).

## Session time

Durations on the wire (`timeout_ms`, `ttl_ms`, `stable_ms`, `ms`...) are session time: real time multiplied by `$PTYRC_CLOCK_RATE` (default 1), read by the driver at start. In a replay, the tape clock ([[tapes-hands]]). `clock.*` answers wall time, never scaled.

## Tests

- `rust/ptyrc-proto/src/{framing,envelope,client,session,suggest}.rs` unit tests: split lines, long lines, kebab codes, classification, a fake server.
- `rust/ptyrc-server/src/conn.rs`: a line too long is answered then closed.
- `rust/ptyrc-cli/tests/driver.rs`, `errors.rs`, `auto.rs` (session choice); `python/ptyrc/tests/test_wire.py`, `test_errors.py`.

## Divergences

- `ErrorCode::Timeout` exists and `plan/design.md` lists `timeout`, but no Rust server path sends it: an expired `screen.wait` answers `{"matched": false}`. The Python client raises `PtyrcError("timeout", ...)` locally (no hello, no reply in time).
- `plan/design.md`'s `hello` example omits `driver_pid`, `headless`, `active_at`, `host_colors`, which the code sends in `hello` itself (the design lists some of them under `session.info`).

## See also

- [[rpc-methods]] — every method on this wire
- [[rpc-events]] — every event and its payload
- [[permissions]] — `auth`, the check, cut answers
- [[driver-loop]] — the loop that polls the listener and connections
- [[python-client]] — `_wire.py`, the Python side
- [[errors]] — error messages and exit codes across CLI and protocol
