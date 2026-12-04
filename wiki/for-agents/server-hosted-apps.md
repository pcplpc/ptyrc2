# Hosted apps: the server side

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

How the driver hosts apps that are not the user's hand: the `Engine` seam it drives, a store app started in the box runner, the host functions it serves them, and the rules applied to their requests (lowering, its own, the store band and surface, heirs, the pointer told to effects, the permission pop-up). The runner and the guest side are [[box-overview]], [[box-engine]], [[host-functions]]; the pure rules are [[rules]].

Sources: `rust/ptyrc-server/src/engine.rs`, `rust/ptyrc-server/src/lower.rs`, `rust/ptyrc-server/src/store.rs`, `rust/ptyrc-server/src/hostio.rs`, `rust/ptyrc-server/src/driver/{hostfn,nozzle,own,heir,asks}.rs`, `rust/ptyrc-server/src/driver.rs` (`dispatch`, `dispatch_checked`, `cut_answer`, `app_call`), `rust/ptyrc-rules/src/{lower,surface,nozzle}.rs`, `plan/design.md` ("Apps and the manager": Store apps; "Protocol": Permissions, Host functions).

## The Engine seam

`engine.rs`. The driver owns the pty, the host terminal, sockets and the app table; what it drives (`ScreenEngine`, in `screen.rs`) implements `trait Engine`. Every hook has a pass-through default; `PassThrough` implements none (the `--transparent` session).

| item | role |
|---|---|
| `ConnId(u64)` | a client connection (from 1; `ConnId(0)` is "nobody") |
| `Token(u64)` | a request handed to the engine; needed to complete a `Reply::Pending` |
| `SessionInfo { name, socket, argv, pid, cols, rows, headless }` | what the driver knows |
| `Owned { sprites, widgets, frames }` | what a connection owns (app info) |
| `Modal { grid, at }` | the driver's own box (pop-up), above every layer |
| `Reply::{Ok, Err, Pending}` | answer of `handle`; `Pending` refused in a batch |
| `Ctx` | the driver as a hook sees it: `info()`, `now()`, `write_pty`, `has_subscribers`, `emit`, `send`, `complete`, `request_repaint` |
| `Effects` | what a hook asked: pty input, events, direct events, completions, repaint; applied by `Driver::apply` when the hook returns |

Hooks: `on_start`, `on_burst(burst, now, out, ctx)`, `on_tick`, `next_wake`, `on_resize`, `on_exit`, `on_input(bytes) -> bool` (false keeps bytes from the app), `on_paged(dy, at, now)`, `handle(conn, token, method, params, ctx) -> Reply`, `on_disconnect`, `app_cursor_keys`, `bracketed_paste`, `mouse_mode`, `sprite_at(x, y)`, `placed_widgets`, `canvas_at(sprite, x, y)`, `view_of(frame)`, `on_host_colors`, `snapshot(topic, now)`, `hide_owner(conn, hidden)`, `move_widgets(conn, from, to)`, `owned(conn)`, `resume_events(topic, now)`, `stall_wake`, `on_stall`, `focus`, `focus_next`, `focus_escape`, `focus_close`, `modal(Option<Modal>)`, `veil(Veil)`, `session_extras`.

`now` is monotonic from driver start (the tape's clock in a replay). The loop itself is [[driver-loop]].

## Starting a store app

`app.start {store, args, files, frame, front, prefer, alpha, border, seed}` ([[apps-table#Methods]]):

1. `asks::ask_first`: `store::find` with no seed, resolve against `permissions.toml` under the origin; anything missing and a screen to ask: the pop-up holds the request ([[permissions#The pop-up]]).
2. `store::find(name, args, files, seed)`: `ptyrc_store::Dirs::from_env()`, `install::locate(dirs, name)` (an id or an origin), then `of_tree`: read `ptyrc-app.toml`, choose the guest (`Entry::Script` -> `--script TREE/PATH`; `Entry::Rust` -> `TREE/<build::MODULE>`), `--assets TREE/DIR` for `[app] assets`, `--seed N`, refuse an origin starting `native/`, resolve options and files ([[storage-files#file.* and handles]]), build `Declared` ([[permissions#Declaring]]), find the runner. Errors of the store: `not-usable` with its hint.
3. The runner (`store::runner`): `$PTYRC_BOX` if a file, else `ptyrc-box` beside the current executable, else in `PATH`; none: `not-usable` "ptyrc-box: not found".
4. Frame: `frame` given, else `[app] frame`, else `"active"`, resolved by an internal `frame.get` (`Driver::frame_id`).
5. Grants resolved (`Driver::resolved`), notes and unknown permission names written to the log, `warnings` when granted without asking.
6. Argv (`Found::argv` -> `store::command_line`):

```
ptyrc-box --manifest JSON [--seed N] [--assets DIR] (--script SCRIPT | MODULE) INIT_JSON
```

   `--manifest` JSON: `{"id", "version", "permissions": [{"name", "words"?}], "limits": {NAME: VALUE}, "granted": [names held], "frame": id}`. `INIT_JSON`: the resolved options, given to the guest's `init`. The runner applies a limit whose permission is granted, up to its ceiling, and tells the guest `frame` (0 without `layout`).
7. `Apps::start_as(argv, name = [app] id, Identity::Store(origin))`: a child like any other (own group, `PTYRC_TOKEN`, log). Then `set_surface(Surface::of(manifest surface, frame))`, `set_given(Given { front, prefer, alpha, border, files })`, `grant`.
8. `Found::started`: the first start of a commit is told to the store lock on a thread (`install::started`), which prunes the previous tree.

Restart (`app.restart` of a store app): same tree, grants re-resolved, `store::regranted(argv, granted, frame)` rewrites `--manifest` (`granted`, and `frame` given or the surface's current one). No `argv`, `name`, `declares` (`not-usable`).

The runner connects back with its token and makes requests on behalf of the guest; it answers `asset.*` itself. The same rules (`ptyrc-rules`) run inside it headless (`ptyrc dev test`, [[box-headless]]).

## Host functions

`driver/hostfn.rs`: `clock.*`, `storage.*`, `app.result`, `file.*`, `probe.*` (`hostfn::is_host`). Checked like any method first, then `Driver::host_call`:

- The app: `Conn::app` and its identity key (`Identity::key`). None: `clock.*` served; others `not-usable` (`no_app`).
- Lowered (`Verdict::Lower`): `clock.*` answers the app's session time as `unix_ms` in UTC with `"degree":"none"` (`clock_lowered`); `probe.*` answers `not_held()`; both at once.
- `app.result`: stored on the entry synchronously (`Apps::set_result`).
- Otherwise a `hostio::Job` (a boxed `FnOnce(&mut State) -> Result<Value, RpcError> + Send`) is submitted under a fresh token; `pump_conn` records the request pending; `Driver::host_done` completes it when the worker's socket pair wakes the loop.

`hostio.rs` lanes:

| lane | threads | jobs |
|---|---|---|
| `Lane::Disk` | one | `clock.*`, `storage.*`, `file.*`, in order |
| `Lane::Probe(app)` | pool of `POOL` = 4 | `probe.git`, `probe.system`; one job of an app at a time, apps in turn |

`QUEUE` = 64 jobs per lane, then `not-usable`. `State` holds the zone database (`$TZDIR` else `/usr/share/zoneinfo`, `$TZ`, `/etc/localtime`, 64 zones kept parsed), the storage root, per-app probe state (`Probes { sampler, git }`), the `git` binary. `Hostio::forget(app)` drops a probe lane when the app leaves the table (`Driver::probes_gone`).

Parameters, limits, results: [[rpc-methods#Host functions]], [[storage-files]], [[probe]].

## Lowering

`lower.rs` re-exports `ptyrc_rules::lower::{Cut, Plan, event, hello, in_view, on_surface, plan, scrub, unscrolled}`. Used by the driver at:

- accept: `lower::hello` for a child below `text`;
- `cut_answer`: `plan` then `Cut::apply`, `scrub` on errors; pending answers cut in `apply` through `Driver::cuts`;
- `dispatch_checked` for a narrowed app: below `shape`, `in_view` puts an `{at}` anchor of `draw.put`/`update`/`ext` from frame into view cells; answers `unscrolled`; below `layout`, `on_surface` relative to the surface corner (`Driver::read_view`);
- events: `lower::event(topic, data, degree)` in `emit`, snapshots and resume.

What each cut answers: [[permissions#The cut answers]].

## Store apps under the driver

`driver/own.rs`, for a connection whose app is narrowed (`Own`). Common to all narrowed apps: [[permissions#Its own]]. For a store app (`Own::store`) besides:

- **Band** (`own::band(app, front)`): its layer is `2 + id % 97` in front (between `front` and `hud`), `-(2 + id % 97)` behind (between `wallpaper` and `back`). New sprites (`draw.put`, `draw.ext` without `id`) always get the band; updates when they name a layer; `widget.show` when it names a layer or is modal, or always behind without `front-widget`/`front`. In front only when asked (positive layer, `front`, `hud`, modal) and held (`front` for sprites; `front-widget` or `front` for widgets). `Given::front` (`--front`/`--back`) overrides. `layer.*` is closed.
- **Launcher options**: `alpha` multiplies the sprite's `alpha` (new sprites; updates naming `alpha`); `prefer` set on `widget.show` and on `anchor.auto.prefer`; `border` set on `widget.show` and on `widget.declare` that names one.
- **Surface** (`grants::Surface`; `ptyrc_rules::surface::clip`): from `[app] surface`: `Widget(frame)`: widgets on its frame (a named frame kept with `layout`), bare sprites on `NOWHERE` (put, listed, never shown); `Frame(frame)`: every draw on its frame, clipped to its view; `Screen(frame)`: as named with `screen-wide`, else as `Frame`. Clipped, never refused; nothing in the answer tells it. Its frame gone and no heir: draws go to `NOWHERE` until moved.
- **Limits** (all its connections): `MAX_SPRITES` = 256 (new sprites), `MAX_WIDGETS` = 16 (`widget.show` of a new tag), `MAX_TOPICS` = 32 subscriptions; past one `not-usable` naming the limit.
- **Looks**: borders `alert`, or double lines (`╔╗╚╝═║╠╣╦╩╬`, base `double`) on a background, become `plain` for every narrowed app.

A native app narrowed below `layout` that the user gave a frame (`app.start`/`app.restart {frame}`, `app.move`) has a surface `Frame(frame)` too (`heir::blind`, `give_frame`).

## Heirs

`driver/heir.rs`. When the frame of a surface leaves the screen (a new layout), the pane that took its place becomes its frame.

- `Follow { seen, settled }`: each `frames` emission is kept (`Driver::emit` stores it in `seen`); `follow_panes` runs after each tick and at the end of each loop turn. For each app with a surface on a frame other than 0: while its frame is on screen and stable (and the raw frame stable), its info and the screen size are recorded (`settled`).
- `heir(gone, frames, scale)`: among usable panes of the same `key`, other than the gone one, those overlapping at least half of the smaller of the two areas (the gone rect scaled by the screen's growth since it was settled); the one with the most overlap. The rule of `_cli.heir` on the Python side.
- `rehome(app, from, to)`: surface moved; via the engine, its own sprites on `from` or `NOWHERE` updated to `to` (not for `surface = "widget"`); `Engine::move_widgets` for each connection; then `move {frame}` (0 below `layout`, `send_move`) and `size` to its connections subscribed to them, except a `surface = "widget"` app below `layout`, told only through `widgets`.
- `app.move` by the user calls `move_surface` (same `rehome`); an app without surface but subscribed to `move` is only told.
- `refresh_topics` makes the driver hear `frames` while any surface follows a pane.

## The nozzle

`driver/nozzle.rs` over `ptyrc_rules::nozzle`. `effect.params.pointer` and `effect.params.bomb` (booleans) in `draw.put`/`draw.update` are taken out before the effect sees them (`take_flags`, in `Driver::dispatch`) and noted per sprite (`Nozzles::note(conn, sprite, flags)`), for any connection, no permission.

- `pointer`: on each host move (`Driver::hover`), the cell of the effect's canvas under the pointer (`Engine::canvas_at`) or null, when it changes: the effect is tuned `{"effect": {"name", "params": {"hover": [x, y] | null}}}`.
- `bomb`: a press on its canvas then its release: `params.bomb` = `[x, y, ms]`, with `dx, dy` appended when released on another cell.
- Tunes are sent by `feed_nozzles` as internal `draw.update {id, effect}` through the engine; a failed one forgets the sprite.
- Clicks: taken from the program when the owner holds `clicks-grab` or the whole session (`takes`), else the program gets them too. The wheel is ignored.
- `Nozzles::wants()` makes the driver hear `hover`/`mouse` (host mouse on) while such an effect exists. The app is told nothing.

## Asks

`driver/asks.rs` is the pop-up flow ([[permissions#The pop-up]]): `can_ask`, `ask_first`, `start_apps` (`Config::apps` at start), `review` (`app.permissions`), `fits`, `hold`, `show_ask`, `host_or_ask`, `answered`, `go_on`, `reply`. `Then::Call { method, params }` replays the held `app.*` request through `app_call` with `Driver::given` set to the answers; `Then::Review { id }` resets the grants of an app.

## Tests

`rust/ptyrc-server/src/driver/own.rs` (`a_band_of_its_own_between_the_drivers`, `where_an_anchor_landed_is_told_at_its_degree`, `the_drivers_looks_are_reserved`), `heir.rs` (`the_heir_is_the_pane_that_took_the_place`), `nozzle.rs` (`the_flags_are_the_drivers`, `the_pointer_and_the_clicks_are_told_to_the_effect`), `hostfn.rs` (clock, rate, probe once a second, hung git), `store.rs` unit tests; end to end `rust/ptyrc-cli/tests/{storeapp,storerust,hostfn,popup,store_apps}.rs` (need the interpreter module; skipped without it).

## See also

- [[box-overview]] — the runner process that hosts the guest
- [[host-functions]] — the guest ABI of the same functions
- [[rules]] — `ptyrc-rules`: grants, lower, surface, nozzle
- [[permissions]] — the model end to end
- [[apps-table]] — the entry, its surface and given options
- [[app-manifest]] — `[app] surface`, `frame`, `assets`, `[permissions]`, `[limits]`
- [[store-install-sync]] — `install::locate`, `install::started`
