# CLI

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

`ptyrc` is the one binary of ptyrc2 (crate `rust/ptyrc-cli`). It starts
drivers (`run`, `replay`, `tmux`), talks to a running driver over its
Unix socket (every client verb), launches apps (`app`, `python`,
`manage`), and holds the tools of the store and of app authors (`store`,
`dev`). This page is the command tree, global options, session
selection, `run`, `app`, `python` and the environment. Details of the
verb families are on their own pages.

Sources: `rust/ptyrc-cli/src/main.rs`, `rust/ptyrc-cli/src/apps.rs`,
`rust/ptyrc-cli/src/plugins.rs`, `rust/ptyrc-proto/src/session.rs`,
`rust/ptyrc-proto/src/client.rs`, `plan/design.md` ("CLI").

## Module map

| file | content |
|---|---|
| `main.rs` | clap tree (`Cli`, `Common`, `Verb`, `Run`), `Fail`, `main()`, `run()`, `verb_run`, `verb_ls`, `verb_events`, `connect`, `call`, `print_json`, `json_arg`, `hotkey_command`, `hide_key`, `resolve_auto`, `tell_auto` |
| `verbs.rs` | screen/frame/scene verbs: `text find cursor wait frames widgets heat idle draw show debug` ([[cli-verbs-tools]]) |
| `tools.rs` | `attach grab focus click shot` ([[cli-verbs-tools]]) |
| `replay.rs` | `replay tape snap` ([[cli-verbs-tools#Replay and tapes]]) |
| `apps.rs` | `app`, `python`: find and `exec` the Python programs |
| `plugins.rs` | what is linked in: presets, draw extensions, the engine |
| `storeapp.rs` | store apps for `app` and `manage` ([[cli-store]]) |
| `store.rs` | `store ...` ([[cli-store]]) |
| `manage/` | `manage ...` and the menu ([[manage]]) |
| `tmux.rs` | `tmux ...` ([[tmux]]) |
| `dev.rs`, `dev/` | `dev ...` ([[cli-dev]]) |

## Command tree

Global options, accepted before or after the verb (`global = true`):

| option | meaning |
|---|---|
| `-s, --session NAME` | session to talk to, or `auto`; default `$PTYRC_SESSION`, then the rules of [Session selection](#session-selection) |
| `--json` | machine output where a human form exists |
| `-h, --help`, `-V, --version` | clap's; exit 0 |

Every verb, its page, one example:

| verb | what | example |
|---|---|---|
| `run [OPTIONS] [--] [CMD...]` | start a driver wrapping CMD | `ptyrc run --name w vim` |
| `ls` | list live sessions | `ptyrc ls` |
| `call METHOD [JSON]` | one raw request, result printed | `ptyrc call screen.text '{"frame":"active"}'` |
| `send [--paste] TEXT...` | type text (words joined by spaces) | `ptyrc send ls -la` |
| `keys KEY...` | press keys | `ptyrc keys ctrl+c enter` |
| `text` | screen as text | `ptyrc text -f active --ansi` |
| `find` | search the screen; 1 without a match | `ptyrc find -E 'err(or)?'` |
| `cursor` | cursor position | `ptyrc cursor` |
| `wait` | wait for text / stability / idle | `ptyrc wait '\$ ' -E --timeout 3000` |
| `frames` | list frames | `ptyrc frames --watch` |
| `widgets` | list widgets | `ptyrc widgets` |
| `heat [-f F] [-c]` | heatmap of a frame | `ptyrc heat -c` |
| `idle [-f F]` | static share; 0 idle, 1 busy | `ptyrc idle -f active` |
| `draw text\|ext\|effect\|exts\|rm\|ls\|clear` | sprites | `ptyrc draw text --auto top-right hi` |
| `show` | mirror the screen here | `ptyrc show` |
| `attach` | screen here, keyboard there | `ptyrc attach --resize` |
| `grab [KEY...]` | take host keys, print them | `ptyrc grab up down` |
| `focus [ID\|TAG] \| --none` | focus a widget that asks | `ptyrc focus` |
| `click` | click a cell or text | `ptyrc click --text OK` |
| `shot` | SVG/HTML/ANSI picture | `ptyrc shot -o s.svg` |
| `snap` | shown text and frames as JSON | `ptyrc snap` |
| `replay FILE` | a tape as a session | `ptyrc replay t.tape --step` |
| `tape [VERB]` | clock of a replay | `ptyrc tape seek end` |
| `app [NAME [ARGS...]]` | run an app | `ptyrc app bricks -a` |
| `store VERB` | store apps ([[cli-store]]) | `ptyrc store add clock` |
| `dev VERB` | app authors ([[cli-dev]]) | `ptyrc dev new myapp` |
| `python [FILE [ARG...]]` | Python with `pilot` | `ptyrc python s.py` |
| `manage [--overlay] [VERB]` | the session's apps ([[manage]]) | `ptyrc manage ls` |
| `tmux attach\|detach\|restart` | ptyrc under tmux ([[tmux]]) | `ptyrc tmux attach` |
| `debug overlay [frames\|heat\|off]`, `debug dump` | debug | `ptyrc debug dump` |
| `events [TOPIC...] [--snapshot]` | events, one JSON per line | `ptyrc events frames exit` |

`ptyrc --help` ends with `START_HERE` (run, app, `ctrl+t ctrl+t`, `store
ls -a`, `store add`). Each verb's help fits 80 columns
(`tests/help.rs`).

## Dispatch

`main()`:

1. `Cli::parse()`. A clap usage error prints clap's own message
   (`error: ...`) and exits 2.
2. Verbs other than `run`, `replay`, `tmux` restore the default
   `SIGPIPE` (`ptyrc_server::host::default_sigpipe`): `ptyrc text | head`
   ends quietly.
3. `run(cli)`. For every verb but `store`, `dev`, `run`, `replay`, `ls`:
   `resolve_auto` replaces `-s auto` by a concrete name once, so the
   verb and any program it executes keep that session.
4. `Err(Fail)` is printed `ptyrc: MESSAGE`, then `  HINT` when not empty,
   and the process exits with `Fail::status` ([[errors]]).

`connect(common)` = `Client::connect_session(common.session)`; `call`
opens a fresh connection for one request. `print_json(value, pretty)`:
pretty for `call`, `snap`, `debug dump` without `--json`; compact
otherwise.

## Session selection

Sockets live in the runtime directory
(`ptyrc_proto::session::runtime_dir`):

- `$XDG_RUNTIME_DIR/ptyrc` when `XDG_RUNTIME_DIR` is set and non-empty;
- else `/tmp/ptyrc-<uid>`.

The socket of session `NAME` is `<dir>/NAME.sock`. A name matches
`[A-Za-z0-9._-]+`, does not start with `.`, and is not `auto`
(`session::valid_name`).

Trust: a client takes the directory only if it is a real directory (not
a symlink), owned by the user, mode `0700` at most (`trusted_dir`);
otherwise `SelectError::Unsafe`. A connection checks the peer uid
(`SO_PEERCRED`): a listener of another user is refused
(`PermissionDenied`). `ensure_runtime_dir` (driver side) creates it
`0700` and tightens an open one.

`session::select(explicit)` decides, in order:

1. `explicit` (`-s`), else `$PTYRC_SESSION` (non-empty).
   - `auto`: `session::auto()` (below).
   - invalid name: `BadName`.
   - connect succeeds: that session.
   - `ConnectionRefused`: the stale socket is removed, `Dead(name)`.
   - otherwise `NotFound(name, live)` (hint: did-you-mean among live).
2. The tmux session of this pane: with `$TMUX` and `$TMUX_PANE` set,
   `tmux display-message -p -t $TMUX_PANE '#{@ptyrc}'`; a valid, live
   name wins ([[tmux]]).
3. The live sessions (`session::list`: sockets in the directory that
   accept a connection; refused ones are deleted): 0 → `None`, 1 → it,
   more → `Ambiguous(names)`.

`session::auto()`: among live sessions, the one whose `hello.active_at`
(ms since epoch of the last host keystroke) is greatest; ties: last by
name. No session typed in: the only live one, else `Untouched(names)`.
Headless sessions and replays are never typed in. `tell_auto` prints
`ptyrc: session NAME (auto: typed in 3s ago)` on stderr when stderr is a
terminal and there were several.

`$PTYRC_SOCKET` is not read by `select`. It is read only by:
`Client::connect` (to present `$PTYRC_TOKEN` when the path equals
`$PTYRC_SOCKET`, `session::token_for`), `ptyrc app` (a set
`PTYRC_SOCKET` suppresses the `auto` choice), and `ptyrc dev run`
(used as the socket when no `-s`). The Python client
(`python/ptyrc/src/ptyrc/_wire.py`) does read it first, which is why
`app`/`python` remove it when they pass a session ([[python-client]]).

`ptyrc ls` lists `session::list()`, connects to each and prints its
`hello`: columns `SESSION PID SIZE ACTIVE COMMAND`; `*` marks the one
`-s auto` would take; `ACTIVE` is the age (`3s`, `12m`, `5h`, `2d`) or
`-`. `--json`: the array of `hello` objects. No session: `ptyrc: no
session` on stderr, status 0.

## `ptyrc run`

```
ptyrc run [--name N] [--headless [--host-log FILE]] [--size CxR]
          [--transparent] [--host-fg #rrggbb] [--host-bg #rrggbb]
          [--no-presets] [--coalesce-ms MS] [--record FILE [--record-input]]
          [--no-hotkey] [--app APP]... [--] [CMD [ARG...]]
```

| flag | default | effect (`ptyrc_server::Config` field) |
|---|---|---|
| `--name N` | driver pid | `name` |
| `--headless` | off | `headless`: no host terminal |
| `--size CxR` | host size; `80x24` headless | `size`; parsed by `parse_size`, both > 0 |
| `--host-log FILE` | none; requires `--headless` | `host_log`: append what the host would receive |
| `--transparent` | off | `transparent`; engine `PassThrough`; forces `coalesce_ms = 0`, `ask_host_colors = false`, `presets = false`, no hotkey, no hide key; `--app` refused (status 2) |
| `--host-fg`, `--host-bg` | asked of the host | `host_fg`, `host_bg`; `parse_rgb`: `#rrggbb` or `rrggbb` |
| `--no-presets` | presets on | `presets = false`: generic heuristics only |
| `--coalesce-ms MS` | `1` | quiet time ending a burst of output |
| `--record FILE` | none | `record`: write a tape ([[tapes-hands]]) |
| `--record-input` | off; requires `--record` | also record typed input |
| `--no-hotkey` (alias `--no-demo`) | hotkey on | `hotkey = None` |
| `--app APP` | none; repeatable | child app `ptyrc-app WORDS(APP)` started once the program runs |
| `CMD...` | `$SHELL`, else `/bin/sh` | `argv` |

Rules:

- `CMD` is `trailing_var_arg`: options of `run` come first; use `--`
  before a program starting with `-`.
- `--app`: `ptyrc-app` is found by `apps::program` (else status 127,
  nothing runs); each APP is split on whitespace; `manage::declares`
  asks `ptyrc-app --declares` (2 s at most) so `app.start` gets the
  declaration ([[manage#Starting an app]]).
- `hotkey` = `hotkey_command()`: the words of `$PTYRC_HOTKEY`, else
  `[current_exe, "manage", "--overlay"]` ([[manage#Hotkey]]).
- `hide` = `hide_key()`: `$PTYRC_HIDE_KEY` empty → none; one ASCII
  letter or digit → that key; unset or anything else → `h`.
- `handoff = false` (only `tmux wrap` sets it).
- Engine: `plugins::engine(transparent, !no_presets)`: `PassThrough`,
  or `ScreenEngine::new(presets, draw_ext())`. Presets in precedence
  order: tmux, vim, ranger, htop, glances, agent-tui ([[tui-support]]).
  Draw extensions: shapes, bigtext, sand, rain, snow, borders
  ([[draw-ext]]).
- Exit status: the wrapped program's (`exit.status` clamped to 0..255;
  128 + N when killed by signal N), or a `RunError` status
  ([[errors#RunError]]): 2 usage (bad `--name`), 3 name taken / no
  socket directory, 5 I/O, 126 not executable, 127 not found.

The driver sets for the wrapped program and the apps it starts
`PTYRC_SESSION=<name>` and `PTYRC_SOCKET=<path>`; apps it starts with a
token also get `PTYRC_TOKEN` ([[driver-loop]], [[permissions]]).

## `ptyrc app`

`ptyrc app [NAME [ARGS...]]`. Help flag disabled: every word, `--help`
included, is the app's. `apps::app`:

1. Session: `-s` (after `auto` resolution); else `typed_in`: when NAME
   is given, `$PTYRC_SOCKET` is unset or empty, and `select(None)` is
   `Ambiguous`, the `auto` choice (told on stderr).
2. Store app: NAME not starting with `-` and `manage::store_app(NAME)`
   finds one → `storeapp::run` ([[cli-store#`ptyrc app` on a store app]]).
   `store_app` takes an installed or shipped store app when NAME is an
   origin (contains `/` or `:`), or an id no native app has (native
   names come from `ptyrc-app --catalog`).
3. A native app hiding a store app of the same id: `ptyrc: note: NAME:
   the native app; the store app NAME (ORIGIN) goes by its origin: ptyrc
   app ORIGIN`.
4. Enrolment (`enrol`): with a NAME, no `--help`/`-h`, `ptyrc-app`
   found, a session selectable, and `ptyrc-app --declares NAME ARGS`
   answering a JSON object within 2 s: `app.enrol {name, argv,
   declares}` on the session (the permission pop-up first when needed).
   On a token: `exec ptyrc-app ARGS` with `PTYRC_SOCKET=<path>`,
   `PTYRC_TOKEN=<token>`, `PTYRC_SESSION` removed. `unknown-method` or
   `bad-request` (older driver, replay, transparent) → fall through;
   another error (e.g. `cancelled`) → that error.
5. Otherwise `exec ptyrc-app ARGS`; with a session,
   `PTYRC_SESSION=<name>` and `PTYRC_SOCKET` removed.

`ptyrc app` alone lists the apps (`ptyrc-app` does). The app catalog and
the Python apps: [[client-apps-python]].

## `ptyrc python`

`ptyrc python [FILE [ARG...]]` executes `ptyrc-python` with the words
as given (help flag disabled); with `-s`, `PTYRC_SESSION` set and
`PTYRC_SOCKET` removed. No `auto` choice, no enrolment. A console with
`pilot` connected, or FILE run as `__main__` ([[python-client]],
[[python-pilot]]).

## Finding `ptyrc-app` and `ptyrc-python`

`apps::find(program)`, first hit wins:

1. each directory of `$PATH`;
2. `.venv/bin/PROGRAM` or `venv/bin/PROGRAM` in the current directory or
   any ancestor;
3. the same in the ancestors of the canonical `ptyrc` executable's
   directory (a source tree).

Not found: status 127, `PROGRAM: not found`, hint naming the places.
`exec` failing: 127 for `NotFound`, else 126 (`apps::exec_failed`).

## `ptyrc events`

`ptyrc events [TOPIC...] [--snapshot]`: `subscribe {topics, snapshot}`,
then one compact JSON `{"event", "data"}` per line until `exit` (printed)
or the connection closes (status 0). No topic: `TOPICS` minus `mouse`,
`hover`, `move`: `screen cursor frames text idle draw input size colors
widgets apps exit`. Asking `mouse` makes the driver ask the host for
mouse reports ([[rpc-methods]], [[input-keys-mouse]]).

## `ptyrc call`, `send`, `keys`, `debug`

- `call METHOD [JSON]`: params default `{}`; JSON not parsable → status
  2 with a quoting hint (`json_arg`). Result pretty-printed (compact with
  `--json`).
- `send TEXT...`: `input.send {text: words joined by " ", paste}`.
  `--paste` sends as a paste (bracketed when the app enabled mode 2004).
- `keys KEY...`: `input.send {keys}`. A word naming no key is typed as
  text, unless plainly meant as a key (`keys::encode_key`): another case
  of a key name (`Enter`), an alias (`return`, `escape`, `pgdn`), `fN`
  out of range, a modifier prefix (`ctrl+`, `alt-`, `meta+`, ...) on a
  non-key. Those are status 2 `not a key: W`, hint `did you mean ...?`
  or the key list ([[input-keys-mouse]]).
- `debug overlay [frames|heat|off]` (default `frames`): `debug.overlay
  {what}`. `debug dump`: `debug.dump`, pretty JSON.

## Environment variables

| variable | read by | meaning |
|---|---|---|
| `PTYRC_SESSION` | `session::select`; set by the driver and by `app`/`python` | session name (or `auto`) |
| `PTYRC_SOCKET` | token check, `app`, `dev run`, Python client; set by the driver | socket path |
| `PTYRC_TOKEN` | `Client::connect` (`auth` first); set by driver/`app` enrolment | app token, valid for its socket only |
| `XDG_RUNTIME_DIR` | `runtime_dir` | socket directory base |
| `TMUX`, `TMUX_PANE` | `select`, `tmux` verbs | tmux pane lookup |
| `PTYRC_HOTKEY` | `hotkey_command` | words run on ctrl+t ctrl+t |
| `PTYRC_HIDE_KEY` | `hide_key` | key after ctrl+t that hides all |
| `SHELL` | `verb_run` | default program |
| `PATH` | `apps::find`, `RunError` hints | program lookup |
| `XDG_CONFIG_HOME`, `HOME` | favorites, store dirs | [[manage#Favorites]], [[store-overview]] |
| `PTYRC_BOX` | `dev test`/`dev run`, driver | path of `ptyrc-box` ([[cli-dev]]) |
| `PTYRC_CLOCK_RATE` | driver | session clock speed (tests) |
| `PTYRC_HTTP`, `PTYRC_NO_DEFAULT_REGISTRY` | store | [[registry]] |
| `PTYRC_TEST_GIT_ROOT`, `PTYRC_TEST_DEFAULT_REGISTRY` | debug builds, tests | [[cli-store#Tests]] |

## Tests

`rust/ptyrc-cli/tests/`, one integration file per area; harness
`tests/common/mod.rs` (`Sandbox`: private `XDG_RUNTIME_DIR`,
`PTYRC_SESSION`/`PTYRC_SOCKET` removed; `HostPty` drives the binary in
a pty). Relevant here: `driver.rs` (end to end), `auto.rs` (`-s auto`),
`app.rs` (`app`, `python`), `errors.rs`, `help.rs`, `hotkey.rs`,
`hide.rs`. Run one: `cargo test -p ptyrc-cli --test auto`
([[build-test-lint]], [[testing]]).

## Divergences

- `plan/design.md` CLI synopsis: `store ls` without `-a`/`-r NAME`;
  `store add`/`update` without `-v/--verbose`. The code has them
  ([[cli-store]]).
- The doc comment of `Fail` and the design table give 126/127 as
  `run`'s only; `app`, `python`, `run --app`, `tmux`, `dev` also exit
  127 (program not found) and `app`/`python` 126 ([[errors]]).

## See also

- [[cli-verbs-tools]] — the client verbs in detail
- [[manage]] — `ptyrc manage` and the hotkey menu
- [[tmux]] — `ptyrc tmux`
- [[cli-dev]], [[cli-store]] — author and store commands
- [[errors]] — `Fail`, statuses, hints
- [[protocol-wire]] — the socket protocol the client speaks
- [[rpc-methods]] — the methods each verb calls
