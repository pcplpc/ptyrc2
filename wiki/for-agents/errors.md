# Errors

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

How failures are typed, carried and shown across ptyrc2: the protocol
error (`RpcError`), the client error (`ClientError`), the session
selection error (`SelectError`), the driver start error (`RunError`),
the store error (`ptyrc_store::Error`), the CLI's `Fail`, and the exit
statuses. The rule everywhere: a message says what failed, a hint says
what to try (valid values, the nearest one); no panic, no errno number.

Sources: `rust/ptyrc-cli/src/main.rs` (`Fail`),
`rust/ptyrc-proto/src/{envelope,client,session,suggest,framing}.rs`,
`rust/ptyrc-server/src/{start,hints,keys}.rs`,
`rust/ptyrc-store/src/error.rs`, `rust/ptyrc-box/src/error.rs`,
`python/ptyrc/src/ptyrc/_wire.py`, `rust/ptyrc-cli/tests/errors.rs`,
`plan/design.md` ("CLI", "Errors").

## Rendering

`main()` prints a `Fail` on stderr:

```
ptyrc: <message>
  <hint>            (only when the hint is non-empty)
```

and exits with `Fail::status`. Examples (from `tests/errors.rs`):

```
$ ptyrc run --headless -- sleeep
ptyrc: sleeep: command not found in PATH
  did you mean sleep?
$ ptyrc text -f activ
ptyrc: no-frame: no such frame: activ
  did you mean active? frames: 0; names: raw, active, largest, quietest, idle
$ ptyrc -s alpah text
ptyrc: no such session: alpah
  did you mean alpha? running: alpha
```

An `RpcError` renders as `CODE: message` (`Display`), so driver
refusals carry their kebab-case code in the message.

Not this format:

- clap's own parse errors (`error: ...`, usage block), exit 2;
  `--help`/`--version` exit 0.
- Verbs that report several problems themselves (`dev check`, `dev
  vet`, `dev push`, `store update`, `replay --check`) print one
  `ptyrc: ...` line (+ hint) per problem and return a status.
- `ptyrc: note: ...` and `ptyrc: warning: ...` lines are informative;
  status unaffected.
- Output to a terminal that comes from apps or registries (logs,
  names, results, registry text) is reduced to glyphs or stripped of
  control characters (`ptyrc_vt::glyphs_only`, `store::plain`).

## Exit statuses

| status | meaning | sources |
|---|---|---|
| 0 | done | |
| 1 | a negative answer | `find` no match (silent), `idle` busy, `wait` timeout, `click --text` no match, `focus` nobody asks, `replay --check` differs, `manage` early end / not ended in 5 s, `dev check`/`vet`/`push`/`test --cases`/`--unit` problems, untested install declined, `ptyrc app` waited without result |
| 2 | usage, or a request that is wrong | clap, `Fail::usage`, `From<String>`, `RpcError` `bad-request`/`unknown-method`/`bad-params` (key, colour, anchor, layer, JSON...), `RunErrorKind::Usage` (e.g. `run --name a/b`), most `ptyrc_store::Error` kinds, several apps of one name |
| 3 | no session to talk to | any `SelectError`; `RunErrorKind::Session` (name taken, no socket directory); `tmux` session or client not found; also `dev push --dry-run` not latest (`NOT_LATEST`) and `dev vet` not vetted (`CANNOT`) |
| 4 | names what is not there / not usable | `RpcError` `no-frame`, `no-sprite`, `not-usable`, `timeout`, `denied`, `cancelled`, `no-file`; no such app/widget; store app not installed; `log` of an app without log; missing directory |
| 5 | connection or system | `ClientError::Io`/`Protocol`/`Closed`, `RpcError` `gone`/`internal`, `std::io::Error`, `RunErrorKind::Io`, store `Fetch`/`Io`, `store sync` failure, tmux failures |
| 126 | program there but cannot run | `run` (`NotExecutable`), `app`/`python` exec failure |
| 127 | program not there | `run` (`NotFound`), `ptyrc-app`/`ptyrc-python`/`ptyrc-box`/`git` not found, `tmux wrap` exec |
| other | the wrapped program's | `run`, `replay`, `tmux wrap`: the program's status (128 + N on signal N, per design); `dev test`/`--unit`: `ptyrc-box`'s; `ptyrc app` of a store app: the app's |

Statuses 3 and 4 are reused by `dev push --dry-run` and `dev vet` with
command-specific meanings ([[cli-dev]]).

## `Fail` (CLI)

```rust
pub struct Fail { pub status: u8, pub message: String, pub hint: Option<String> }
Fail::usage(message, hint) -> Fail        // status 2
impl From<String>, From<&str>             // status 2, no hint
impl From<std::io::Error>                 // status 5
impl From<ClientError>                    // e.exit_status(), e.hint()
impl From<ptyrc_server::RunError>         // e.exit_status(), e.hint
impl From<ptyrc_store::Error>             // Fetch | Io → 5, else 2   (store.rs)
```

`json_arg(what, text)`: invalid JSON → `Fail::usage("WHAT is not JSON:
...", "quote it for the shell, as in '{\"r\": 4}'; got: TEXT")`.

`store::io_text(e)` strips ` (os error N)` from an `io::Error`;
`start::describe` does the same in the server.

## Protocol errors (`ptyrc-proto::envelope`)

A response is `{"id", "result"}` or `{"id", "error": {"code",
"message", "hint"?}}` ([[protocol-wire]]).

`ErrorCode` (serde kebab-case) and CLI status (`RpcError::exit_status`):

| code | meaning | status |
|---|---|---|
| `bad-request` | not a request | 2 |
| `unknown-method` | method unknown | 2 |
| `bad-params` | params refused | 2 |
| `no-frame` | frame not found | 4 |
| `no-sprite` | sprite not found | 4 |
| `not-usable` | frame not usable | 4 |
| `timeout` | timed out | 4 |
| `denied` | permission not held | 4 |
| `cancelled` | the user pressed esc on the driver's pop-up | 4 |
| `no-file` | no such file handle, asset or child | 4 |
| `gone` | the subject has ended | 5 |
| `internal` | driver bug | 5 |

```rust
RpcError::new(code, message) / ::bad_params(m) / ::unknown_method(method)
RpcError::with_hint(hint)
```

Per-method codes: [[rpc-methods]].

## Hints

From the driver, `ptyrc-server::hints`.

One pass over engine errors so every client (CLI, Python pilot, apps)
reads the same hint. `hints::explain(engine, error)` adds a hint when
there is none:

- `no-frame`: `did you mean NAME? frames: ID (KEY), ...; names: raw,
  active, largest, quietest, idle`;
- `no-sprite`: `sprites: IDS` or `no sprite is up`;
- `not-usable`: `frames on screen: frame.list (ptyrc frames)`;
- `bad-params` (`bad_params`): bad colour (names, `bright-<name>`,
  0..255, `#rrggbb`), bad layer (`wallpaper, back, front, hud`, declared
  layers, integers ≠ 0), bad border (presets), bad anchor (the anchor
  forms), unknown draw extension / function / effect (lists with nearest);
  serde messages such as `untagged enum Anchor` are rewritten to `bad
  anchor`.
- `unknown_method`: `did you mean M? methods are listed in
  plan/design.md, "Protocol"`.
- Widgets, topics, mouse buttons and modifiers: nearest-name hints in
  `hints.rs` and `driver.rs`.

Keys (`keys::KeyError {message, hint}`): `not a key: W`, hint `did you
mean NAME? text goes through `text` (ptyrc send)` or the list of key
names.

## Nearest word (`ptyrc-proto::suggest`)

```rust
pub fn distance(a: &str, b: &str) -> usize          // Damerau (adjacent transpositions)
pub fn nearest<'a>(word, candidates) -> Option<&'a str>
pub fn did_you_mean<'a>(word, candidates) -> String // "did you mean X? " or ""
```

`nearest`: case ignored; limit `max(1, len/3)` edits; a candidate that
starts with the word (word ≥ 2 chars) counts as distance 1; ties keep
the first. `did_you_mean` ends with a space so it prefixes the rest of a
hint. Used by session selection, the driver hints, `RunError`
(`similar_command` over `$PATH`, names within 2 edits and 2 chars of
length), the box (`headless.rs`, `assets.rs`).

## Client errors (`ptyrc-proto::client`)

```rust
pub enum ClientError { Select(SelectError), Io(io::Error), Protocol(String), Rpc(RpcError), Closed }
```

| variant | display | hint | status |
|---|---|---|---|
| `Select(e)` | `e` | `e.hint()` | 3 |
| `Io(e)` | `connection: E` | — | 5 |
| `Protocol(s)` | `protocol: S` (`no hello`, `hello timed out` (5 s), bad JSON, `neither response nor event`, line too long) | — | 5 |
| `Rpc(e)` | `CODE: message` | `e.hint` | per code |
| `Closed` | `connection closed by the driver` | `the session ended; list sessions: ptyrc ls` | 5 |

`FrameError::TooLong` (a line over `MAX_LINE`) becomes `Protocol`.
Streaming verbs (`events`, `frames -w`, `show`, `attach`...) treat
`Closed` as a normal end (status 0).

## Session selection errors (`SelectError`)

| variant | message | hint |
|---|---|---|
| `None` | `no session` | `start one: ptyrc run -- CMD` |
| `BadName(n)` | `bad session name: N` | `a name is made of letters, digits, '.', '_', '-'; list sessions: ptyrc ls` |
| `NotFound(n, live)` | `no such session: N` | `did you mean X? running: A, B`, or `no session is running; start it: ptyrc run --name N -- CMD` |
| `Dead(n)` | `session N is dead: its driver is gone, the stale socket was removed` | `start it again: ptyrc run --name N -- CMD` |
| `Ambiguous(names)` | `K sessions, none chosen` | `pick one with -s NAME or PTYRC_SESSION: A, B` |
| `Untouched(names)` | `K sessions, the user typed in none: auto has no choice` | `pick one with -s NAME: A, B` |
| `Unsafe(why)` | `socket directory DIR: not a directory of ours` / `open to other users` | `the socket directory must be yours, mode 0700; remove it, or set XDG_RUNTIME_DIR` |

All exit 3. Selection rules: [[cli#Session selection]].

## RunError

In `ptyrc-server::start`.

```rust
pub enum RunErrorKind { Usage, Session, Io, NotExecutable, NotFound }
pub struct RunError { pub kind, pub message: String, pub hint: Option<String> }
RunError::exit_status(): Usage 2, Session 3, Io 5, NotExecutable 126, NotFound 127
```

`check_command(program)` (as `execvp` would search) produces:

| case | kind | message | hint |
|---|---|---|---|
| empty | Usage | `the command is empty` | `ptyrc run -- CMD [ARG...]` |
| path, missing | NotFound | `P: no such file` | `the directory D does not exist` / `check the path` |
| a directory | NotExecutable | `P: is a directory` | `give a program to run, or none for your shell` |
| no x bit | NotExecutable | `P: not executable` | `chmod +x P` |
| bad `#!` | NotExecutable | `P: its interpreter is missing` | about the `#!` line |
| not a binary nor script | NotExecutable | `P: not a program: neither a binary nor a script with a `#!` line` | |
| not in PATH | NotFound | `P: command not found in PATH` | `did you mean X?`, or `a file of that name is here: ./P` |

Other `RunError`s: bad session name (Usage), `session N is already
running` (Session, hint `ptyrc -s N ...`), `no socket directory DIR`
(Session). A failed start leaves no socket behind. [[pty-host-io]].

## Store errors (`ptyrc_store::Error`)

```rust
pub struct Error { pub kind: ErrorKind, pub message: String, pub hint: Option<String> }
pub enum ErrorKind { Manifest, Origin, Tree, Fetch, Install, Registry, Unsupported, Build, Toolchain, Io, Usage }
```

`Display`: `message (hint: HINT)`. CLI status: `Fetch`, `Io` → 5;
others → 2; the CLI overrides to 4 for `not installed`. `dev vet`
classifies `Io` and `Toolchain` as the builder's (3), the rest as the
app's (1). [[store-overview]].

## Box errors (`ptyrc-box::error::Error`)

How a guest ends badly; `name()` is logged and tested: `Module`
`bad-module`, `Import` `bad-import`, `Export` `bad-export`, `Memory`
`memory`, `Time(phase)` `time`, `Pointer` `bad-pointer`, `Stack`
`stack`, `Trap` `trap`, `Exit(code)` `exit`, `Host` `gone`.
[[box-profile-assets]].

## Python

`ptyrc.PtyrcError(code, message, hint)` (`_wire.py`): built from the
`error` member (`from_wire`; missing code → `internal`); `str()` is
`code: message` plus `\n  hint`. Transport failure uses code `gone`.
[[python-client]].

## Other error types (owned elsewhere)

`ptyrc_core::scene::SceneError`, `ptyrc_core::widgets::WidgetError`,
`ptyrc_core::shape::WordError`, `ptyrc_box::core::CallError`, the SDK's
`ptyrc_app::Error` — mapped to `RpcError` codes by the driver or the
box. See [[scene-spec]], [[widgets]], [[host-functions]], [[sdk-rust]].

## Tests

`rust/ptyrc-cli/tests/errors.rs`: `run` of commands that cannot run,
session names, no/several/dead sessions, bad frame/key/colour/anchor/
JSON, widget errors, `wait` timeout and usage, a session ending under a
client, `manage` errors. Each asserts status, message and a hint
fragment (`Out::fails(status, message, hint)`), and that no `os error`
leaks. `cargo test -p ptyrc-cli --test errors`.

## Divergences

- `plan/design.md` "Errors" table lists 126/127 for `run` only; `app`,
  `python`, `run --app`, `tmux`, `dev` (`ptyrc-box`, `git`) also use
  127, `app`/`python` 126.
- The design table does not mention that `dev push --dry-run` uses 3
  for "not the latest" and `dev vet` 3 for "not vetted here"; both are
  stated in the design's `dev` paragraphs, not in the table.
- `ErrorCode::Timeout`, `Denied`, `Cancelled`, `NoFile` map to status 4
  (`RpcError::exit_status` default arm); the design table does not list
  them.

## See also

- [[cli]] — where `Fail` is printed
- [[protocol-wire]] — the error member on the wire
- [[rpc-methods]] — codes per method
- [[permissions]] — `denied`, `cancelled`
