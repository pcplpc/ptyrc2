# tmux mode

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

`ptyrc tmux` puts a ptyrc driver under a tmux session that is already
running, without restarting it: the tmux client on the user's terminal
is replaced by a driver whose wrapped program is a new tmux client of
the same session. Windows, panes and size stay; the screen is redrawn
once. `detach` removes the driver (a plain client takes its place);
`restart` replaces it by a fresh driver of the current binary. The tmux
preset crate also recognises tmux on screen and keys its frames.

Sources: `rust/ptyrc-cli/src/tmux.rs`,
`plugins/tui-support/tmux/src/{lib,server}.rs`,
`rust/ptyrc-proto/src/session.rs` (`of_tmux`),
`python/ptyrc/src/ptyrc/_wire.py` (`@ptyrc`),
`scripts/e2e-tmux-attach.sh`, `scripts/e2e-manage.sh`,
`plan/design.md` ("CLI", "tmux").

## Command line

```
ptyrc tmux attach  [-t SESSION] [-L NAME | -S PATH] [--app APP]...
ptyrc tmux detach  [-t SESSION] [-L NAME | -S PATH]
ptyrc tmux restart [-t SESSION] [-L NAME | -S PATH] [--app APP]...
ptyrc tmux wrap -t ID [-S SOCKET] [--program PATH] [--app APP]...   (hidden)
```

| flag | meaning |
|---|---|
| `-t, --target SESSION` | tmux target (session, window or pane); default: the session of `$TMUX_PANE` when inside that server, else the one tmux takes as current |
| `-L NAME` | server by socket name (`tmux -L`); conflicts with `-S` |
| `-S PATH` | server by socket path (`tmux -S`) |
| `--app APP` | `ptyrc-app` with the words of APP as a child app; repeatable |
| `-s NAME` (global) | `detach`/`restart`: the ptyrc session (driver) to end |
| `--json` (global) | `attach`: `{"session", "tmux", "already"}`; `detach`: `{"session": NAME\|null}` |

Examples: `ptyrc tmux attach`, `ptyrc tmux attach -t work --app "clock
-a"`, `ptyrc tmux detach`, `ptyrc tmux restart` (after a rebuild).

Server choice (`Target::server`): `-S` → `Server::at`; `-L` →
`Server::named`; else the server of `$TMUX` (`Server::enclosing`, its
first comma field), and the process counts as *inside*; else
`Server::default_server` (plain `tmux`).

## The tmux server API (`ptyrc_tui_tmux::server`)

Everything goes through the `tmux` program, stdin null.

| item | meaning |
|---|---|
| `OPTION = "@ptyrc"` | session user option: the ptyrc session name over it |
| `OPTION_ERROR = "@ptyrc-error"` | why a wrap did not start |
| `Server { select }` | `-S path`, `-L name`, or nothing |
| `Session { id, name }` | `id` is `$N`, stable through renames |
| `Client { tty, pid, activity }` | a client with a terminal |
| `Server::socket()` | `display-message -p '#{socket_path}'` |
| `Server::session(target)` | `display-message -p [-t T] '#{session_id}\t#{session_name}'` |
| `Server::clients(session)` | `list-clients -F '#{client_control_mode}\t#{client_activity}\t#{client_pid}\t#{client_tty}' [-t ID]`; control-mode clients dropped; most recently active first |
| `Server::option`, `set_option`, `unset_option` | `show-options -qv`, `set-option`, `set-option -u` on `-t ID` |
| `Server::swap(tty, argv)` | `detach-client -t TTY -E 'exec ARGV...'`: tmux detaches that client and runs the command in its place, on its terminal, with its environment |
| `Server::attach_argv(session)` | `tmux [SELECT] attach-session -t ID` |
| `quote(word)` | `sh` quoting; `[A-Za-z0-9_-./=:,@%+]` unquoted |
| `session_name(name)` | `tmux-` + first 48 chars, others than `[A-Za-z0-9._-]` → `_` |

## `attach`, step by step

1. With `--app`, `ptyrc-app` must be found (`apps::program`), else
   status 127 and nothing is replaced. Without `--app` it is looked up
   anyway and passed on if found.
2. `find_session`: server and session. Failure → status 3 `tmux: ...`,
   hint `tmux ls`.
3. Already attached: `@ptyrc` names a live ptyrc session
   (`driver_of`). Print `ptyrc session NAME, as before`, start the
   `--app` apps on it, status 0. One driver per tmux session.
4. `server.clients(session)`. Error → status 5.
5. No client:
   - inside a pane of that server, or stdin not a terminal → status 3
     `no client is attached to tmux session S`, hint: run it from a
     terminal outside tmux;
   - else `wrap` runs in this process (this terminal becomes the
     client).
6. Otherwise the most recently active client is replaced:
   `@ptyrc-error` unset; `swap(client.tty, [current_exe, "tmux",
   "wrap", "-t", ID, "-S", SOCKET, "--program", PTYRC_APP])`.
7. Wait `SWAP_WAIT` (5 s, 10 ms polls) for `@ptyrc` naming a live
   session, or for `@ptyrc-error`.
   - ready: print `ptyrc session NAME; to remove it: ptyrc tmux detach`,
     start the `--app` apps, status 0;
   - `@ptyrc-error`: unset it, status 5 with its text, hint `the tmux
     client is plain, as before`;
   - timeout: status 5 `the driver did not start`.

`start_apps`: for each APP, `manage::start` with `[ptyrc-app,
words...]` (declares asked, 400 ms early-end watch). An app that ends
at once with an error: status 1 `app `APP` ended at once`, hint its
last log line (else `try it: ptyrc -s NAME app APP`). The session stays
attached.

## `wrap` (hidden; the process tmux runs in the client's place)

1. Server from `-S` or default; `session(-t ID)` (status 3 on failure).
2. `plain = attach_argv(session)`.
3. `@ptyrc` already names a live driver → `exec plain`.
4. `name = free_name(session)`: `tmux-<name>`, then `-2`, `-3`, … until
   no live session has it.
5. `ptyrc_server::Config { argv: plain, name, hotkey:
   hotkey_command(), hide: hide_key(), apps: --app (with declares),
   handoff: true, ..Default }` — the defaults of `ptyrc run`.
6. `set_option @ptyrc NAME`; `ptyrc_server::run(config,
   engine(false, presets=true))`.
7. After the driver returns, `@ptyrc` is unset if it still names NAME.
   - normal end without handoff (tmux detached the client, `prefix d`,
     or the session was killed): exit with its status; nothing replaces
     it.
   - handoff: `exec plain` (a plain client in place, same pid).
   - start failure: `@ptyrc-error` set to the message, `exec plain`.
     The terminal is never left without a client by a failure of ptyrc.
   - `exec` failing: status 127.

## `detach`

1. Driver name: `-s`, else `@ptyrc` of the session (`find_session`).
   None: `ptyrc: not attached: nothing to do`, status 0.
2. `leave(name)`: connect; find the tmux client whose pid is the
   driver's `hello.pid`; `session.handoff {hangup: client absent}`;
   then `swap(client.tty, ["true"])` so the client leaves through tmux
   silently (on swap failure, a plain `session.handoff {}`).
3. Wait up to 5 s for the socket to stop answering; else status 5
   `session NAME did not end`.

The driver ends and executes the plain `tmux attach-session` in its
place (`wrap` step 7).

## `restart`

1. Old driver: `-s`, else `@ptyrc`.
2. If any: `children(old)` = `app.list` entries of kind `child`, not
   exited, non-empty `argv` different from `hotkey_command()`, as
   `(argv, name)`; `leave(old)`; wait for the plain client to appear.
3. `attach(args)`: a new driver from the binary running the verb (after
   a build: the new one), under the same client pid.
4. The carried apps are started again on the new driver
   (`manage::start`, same `argv` and name; their state is lost); then
   those of `--app` (inside `attach`).

Sprites, widgets and client apps of the old driver end with it. Not
attached: plain `attach`.

## Session selection from a pane

`session::select` step 2 ([[cli#Session selection]]): with `$TMUX` and
`$TMUX_PANE` set, `tmux display-message -p -t $TMUX_PANE '#{@ptyrc}'`
on the server of `$TMUX`; a valid live name is used. So client verbs
typed in any pane need no `-s`. The Python client does the same
([[python-client]]).

## The tmux preset (`plugins/tui-support/tmux/src/lib.rs`)

`Tmux` implements `TuiSupport` ([[plugin-api]]):

- `name()` = `"tmux"`.
- `detect(pane)`: 0.9 when the pane is the whole screen and a status
  line is found on its last or first row; else 0.0. Panes inside tmux
  belong to other presets.
- Status line: regex `^\[([^\]]+)\]\s+((?:\d+:\S+\s*)+)`; current window
  `(\d+):\S*?\*[A-Z]*(?:\s|$)`.
- `frame_key(pane)` = `tmux:<session>:<window>`: panes of a window are
  found again when the window returns.

First in `plugins::tui_support()` precedence ([[tui-support]]).

## Limits

- One driver per tmux session; other clients of the session are not
  touched.
- Only the most recently active client is replaced.
- tmux hooks `client-detached` and `client-attached` fire at each swap.
- Control-mode clients are ignored.
- `@ptyrc` is the only shared state; a stale value (driver dead) is
  ignored because liveness is checked.
- This is the one place where the binary and the clients name a
  program (tmux), decided with the owner (`plan/design.md`).

## Tests

`scripts/e2e-tmux-attach.sh [SCENARIO...]` against real tmux, two
private servers (`host` stands for the terminal; a client of `in` runs
in its pane and is the one swapped), private `XDG_RUNTIME_DIR` and
`XDG_CONFIG_HOME` under `temp/e2e-tmux-attach`; binary
`$PTYRC_BIN` or `target/debug/ptyrc`. Scenarios: `swap apps leave typed
fallback outside restart`. PASS/FAIL per check, status 1 on failure.
`scripts/e2e-manage.sh` exercises the menu under `tmux attach`
([[manage#Tests]]). Unit tests: `server.rs` (`quote`, `session_name`,
`parse_client`, argv), `lib.rs` (status line).

## See also

- [[cli]] — session selection, `run` defaults reused by `wrap`
- [[hotkey-focus-grab]] — `session.handoff`, the hotkey of the wrap
- [[tui-support]] — presets in general
- [[manage]] — the menu opened in a tmux-wrapped session
