# The app table

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

The driver's list of the client programs of a session ("apps", not the wrapped program): those it started (children) and the processes that connected from elsewhere (clients). It ties connections to apps, holds each app's grants and surface, and serves `app.*`. `ptyrc manage` is its user interface ([[manage]]).

Sources: `rust/ptyrc-server/src/apps.rs`, `rust/ptyrc-server/src/driver.rs` (`accept`, `dispatch_checked`, `app_call`, `app_move`, `app_info`, `moves`, `movers`, `flush_apps`, `set_paused`, `hotkey_pressed`, `reap_conns`, `finish`), `rust/ptyrc-server/src/driver/{asks,heir}.rs`, `rust/ptyrc-server/src/store.rs`, `plan/design.md` ("Apps and the manager": The table, Methods, Pause, Move).

## Model

`Apps` (no clock inside; time is an argument): `entries: BTreeMap<u64, App>`, `next_id` (from 1), `env` for children, `log_base` (`<socket dir>/<session>`), `changed` and `gone` for the `apps` topic. `Driver::apps` is `None` in a replay and with `--transparent`: every `app.*` is then `bad-request`.

`App` fields (public): `id`, `kind` (`Kind::Child` | `Kind::Client`), `name`, `argv`, `pid`, `state` (`State::Running` | `Paused` | `Exited`), `status` (exit code; 128 + signal when killed), `runs`, `since` (start of the present state), `conns: BTreeSet<ConnId>`, `identity: Option<Identity>`, `grants: Grants`, `surface: Option<Surface>`, `given: Given`, `declares: Option<Declared>`, `started` (start of the present run, session time), `result: Option<(Value, u8)>`. Private: `token`, `child`, `kill_at`, `again` (restart when ended), `ephemeral` (forgotten when it ends), `log`, `enrolled: Option<Enrolment>`.

Constants: `KILL_AFTER` = 2 s, `EXITED_KEPT` = 16, `ENROL_WITHIN` = 30 s, `ENV_APP` = `PTYRC_APP`, `ENV_TOKEN` = `PTYRC_TOKEN`.

### Kinds

| kind | how it enters | identity | leaves |
|---|---|---|---|
| child | `app.start`, `Config::apps` (`run --app`), the hotkey | `native/NAME`, or the origin of a store app | `app.forget` of an exited one; the oldest exited past 16; an ephemeral one when it ends; session end |
| client | its first request that is not `app.*`, from a process not otherwise in the table | none | with its last connection |
| foreground | a client entered by `app.enrol` before it connects | `native/NAME` | with its last connection; or 30 s without presenting its token |

A process that only sends `app.*` (a `ptyrc manage` verb) never becomes an app. A client's id is reused when it was the last allocated (`remove`: "a verb that came and went costs no id"); a child's id never is.

### Child process

`Apps::spawn`: `Command::new(argv[0])`, own process group (`process_group(0)`), stdin and stdout `/dev/null`, stderr to `<socket dir>/<session>.app-<id>.log` (mode 0600 via `start::private_file`; truncated at each run; removed with the entry and at session end). Environment: the driver's, plus `PTYRC_SESSION`, `PTYRC_SOCKET`, `PTYRC_APP=<id>`, `PTYRC_TOKEN=<32 hex>` (128 bits of `/dev/urandom`, new at each run). Default name: the file name of `argv[0]`. `Apps::note(id, line)` appends `ptyrc: <line>` to the log (warnings, permissions not understood, store notes).

### Attaching connections

At accept, `Apps::attach(conn, peer_pid, child_only=true)`; at the first non-`app.*` request of a connection still unattached, `attach(conn, peer, false)`:

1. a live enrolled entry whose pid is the peer, or the leader of the peer's process group;
2. else a live child whose pid is the peer's process group (`getpgid`);
3. else (not `child_only`) a live client of the same pid;
4. else a new client entry (`argv` from `/proc/<pid>/cmdline`, empty when unreadable).

A connection of a paused child is paused from accept. `auth` then binds the connection to its app for permissions ([[permissions#Who asks]]); without `auth` the connection is the user's hand even when it is in an app's `conns`.

`Apps::detach(conn)` at close: removed from `conns`; a client (not waiting for enrolment) with no connection leaves.

## Info

`Apps::info(id, now, me, owned)` plus `moves` from the driver:

```
{"id","kind":"child"|"client","name","argv","pid","state":"running"|"paused"|"exited",
 "status","runs","since":seconds,"conns":[id],"log":path|null,"declares":bool,
 "store":ORIGIN|null,"foreground":bool,"result":{"value","status"}|null,
 "sprites":n,"widgets":n,"frames":[id],"moves":bool,"me":bool}
```

`sprites`, `widgets`, `frames`: summed over its connections (`Engine::owned`). `me`: whether the asking connection is one of its own (absent in events). `moves`: a connection of it subscribed to `move`, or it has a surface on a frame. `store`: the origin of a store app; its `name` is `[app] id` of the manifest.

## Lifecycle

```
            app.start / hotkey / Config::apps
                       |
                       v
   app.resume   +-----------+  app.pause (SIGSTOP)
  (SIGCONT) +-->|  running  |------------+
            |   +-----------+            v
            |      |     ^         +-----------+
            +------|-----|---------|  paused   |
                   |     |         +-----------+
   exit / SIGCHLD  |     |  respawn (again / app.restart of exited)
                   v     |
                +-----------+  app.forget, 16 kept, ephemeral
                |  exited   |------------------------> gone
                +-----------+
```

- `stop(id)`: SIGTERM (group of a child, pid of a client), SIGCONT too when paused, `kill_at = now + 2 s`; `Apps::tick` sends SIGKILL past it. An exited child: no-op.
- `pause(id)`: SIGSTOP; `Ok(true)` when it was running. `resume(id)`: SIGCONT. Exited: `NotUsable`.
- `restart(id, argv, name)`: a client: `NotUsable`; empty argv: `Spawn`. A running one is stopped with `again = true` and respawned at reap; an exited one respawned at once. `name` changes the identity to `native/NAME`. Respawn: new pid, token, `runs += 1`, `result` cleared, `conns` cleared; failure: status 127, reason written in its log, `Refused::Spawn`.
- `forget(id)`: only an exited child, else `NotUsable`.
- `reap(now)` after SIGCHLD: records the status, respawns `again` ones, removes ephemeral ones, trims exited entries to 16 (oldest first).
- `tick(now)`: kills overdue stops; lapses enrolments past 30 s (removing them when unconnected). `due()` is the next deadline for the loop.
- `finish()`: SIGTERM + SIGCONT to every live child, logs removed.

`Refused`: `Unknown`, `NotUsable(msg)`, `Spawn(msg)`.

## Methods

Served by `Driver::app_call` after `asks::ask_first` decides whether a pop-up must be answered first ([[permissions#The pop-up]]). All closed to apps except `app.list` (and `app.result`, a host function). Members are checked per method; an unknown one is `bad-params` listing the allowed:

| method | members |
|---|---|
| `app.list` | none |
| `app.start` | `argv`, `name`, `declares`, `store`, `args`, `frame`, `files`, `front`, `prefer`, `alpha`, `border`, `seed` |
| `app.enrol` | `name`, `argv`, `declares` |
| `app.restart` | `app`, `argv`, `name`, `declares`, `frame` |
| `app.move` | `app`, `frame` |
| `app.stop`, `app.pause`, `app.resume`, `app.forget` | `app` |
| `app.permissions` | `app` (checked in `asks::review`) |

Common checks: `argv` a non-empty array of strings; `name` a non-empty string; `declares` per `Declared::from_wire` ([[permissions#Declaring]]); unknown id: `no-sprite` "no such app: N", hint listing `id (name)`.

- `app.list`: `{"apps": [INFO]}` by id; a narrowed app sees its own entry only.
- `app.start {argv}`: store-only members (`args files front prefer alpha border seed`) are `bad-params`. `frame`, when given, is resolved as `frame.get` resolves it and becomes the surface of a native app below `layout`. Grants: `declares` absent: the whole session; else resolved from the file or the pop-up's answers.
- `app.start {store}`: with `argv`, `name` or `declares`: `bad-params`. Steps: `store::find(store, args, files, seed)` (not installed, Rust app, no runner, origin starting `native/`: `not-usable`; bad `args`/`files`: `bad-params`); options validated by `launched()` (`front` bool, `prefer` one of `ptyrc_store::options::PREFER`, `alpha` 0..=1, `border` a known border name, else `bad-params`); `frame` = given, else manifest `[app] frame`, else `active`; grants resolved; runner argv built with `--manifest` carrying `granted` and `frame`; spawned as identity `Store(origin)`; surface `Surface::of(manifest surface, frame)`; `given` stored; first start of a commit told to the lock (`Found::started`, on a thread). See [[server-hosted-apps]].
- `app.enrol`: the peer pid of the asking connection (`SO_PEERCRED`) is entered as a foreground client with a token: `{"app": INFO, "token": hex}`. A pid already live in the table: `not-usable`. The caller then `exec`s the app with `PTYRC_TOKEN` and `PTYRC_SOCKET`.
- `app.stop`, `app.pause`, `app.restart`: an app may not do these to itself (`me`): `not-usable`.
- `app.restart` of a store app: no `argv`, `name`, `declares` (`not-usable`); grants re-resolved, `--manifest` rewritten (`store::regranted`) with the frame given or its surface's current one. Of another app: new `argv` or `declares` re-resolve grants.
- `app.pause`/`app.resume`: `set_paused` (below). Errors on exited: `not-usable`, hint to restart.
- `app.forget`: `{}`.
- `warnings` (store app or headless): permissions granted without asking, also written to the log.

The hotkey child (`Driver::hotkey_pressed`): `Config::hotkey` started as name `manage`, ephemeral, whole session, no declaration; pressing the hotkey again stops it; an exited one is forgotten first. See [[hotkey-focus-grab]].

`Config::apps` (`asks::start_apps`): each `(argv, declares)` started at session start as `app.start` from no connection (`ConnId(0)`), the pop-up first when needed.

## Pause

`Driver::set_paused(id, paused)` for each connection of the app:

- `Engine::hide_owner(conn, hidden)`: sprites, widgets, effects hidden; their clocks stand still (animations, `ttl_ms`, motions resume where they were); things added while paused are hidden too; a hidden widget keeps its place without blocking others. A focus lost is told (`input {released: "pause"}`) before the silence.
- `Conn::paused = true`: no events are queued (answers still are); a key grab it held is released.
- Resume: each connection gets, per topic it hears, the snapshot events (`resume_events`; `text` names every row in view), cut to its degree.

## Move

An app moves between frames in one of two ways:

- It subscribes to `move`: `app.move` sends it `move {"frame": id}` (0 below `layout`), and it moves what it drew itself.
- It has a surface (a store app; a native app narrowed below `layout` given a frame by the user): the driver moves it (`heir::move_surface` -> `rehome`): its sprites on the old frame or on `NOWHERE` are `draw.update`d to the new frame, its widgets moved (`Engine::move_widgets`), then `move` and `size` are sent to its connections subscribed to them (not for a `surface = "widget"` app below `layout`, told only through `widgets`).

`app.move` errors: `app` or `frame` missing: `bad-params`; the app exited, paused, or does not move: `not-usable`, hint `ptyrc manage move --restart`; frame unknown: `no-frame`. Result `{"app": INFO, "frame": id}`.

The same `rehome` runs when a surface's frame leaves the screen and a pane takes its place ([[server-hosted-apps#Heirs]]).

## The apps topic

`Driver::flush_apps`, once per loop turn: for each entry changed since last turn (`take_changed`) its info, and for each that left (`take_gone`) its last info with `state: "gone"`; the probe lanes of gone apps are dropped. Gated never for apps. See [[rpc-events]].

## Session end

`Driver::finish`: `Apps::finish` (children SIGTERM, logs removed), then `exit` event, pending answers `gone`.

## Tests

Unit tests in `rust/ptyrc-server/src/apps.rs` (`a_child_starts_stops_and_stays`, `a_child_that_stays_is_killed`, `pause_resume_restart`, `connections_find_their_app`, `a_token_is_of_one_run_of_one_child`, `an_enrolled_process_is_bound_by_its_pid`, `exited_are_kept_to_a_bound_and_ephemeral_ones_go`, `the_files_named_kept_across_a_restart`); end to end `rust/ptyrc-cli/tests/{manage,popup,storeapp,app}.rs`, `python/ptyrc/tests/test_apps.py`.

## Divergences

- The info list in `plan/design.md` (The table) omits `declares` and `store`, which the code sends (`store` is mentioned later, under Store apps).
- `app.permissions` with an unknown id answers `not-usable` ("no app N"), not `no-sprite` as the other `app.*` methods.

## See also

- [[permissions]] — tokens, grants, the pop-up
- [[server-hosted-apps]] — store apps started in the box runner, surfaces, heirs
- [[rpc-methods]] — the rest of the protocol
- [[manage]] — the manager UI over this table
- [[hotkey-focus-grab]] — the hotkey that starts `manage`
