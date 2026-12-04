# RPC methods

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

Every method the driver answers: params, result, errors, the gate an app must pass, and the events it may cause. The wire itself is [[protocol-wire]]; the events are [[rpc-events]]; the gates are explained in [[permissions]].

Sources: `rust/ptyrc-server/src/driver.rs` (`Driver::answer`, `auth`, `session_*`, `subscribe`, `input_*`, `tape`, `batch`, `app_call`, `app_move`), `rust/ptyrc-server/src/rpc.rs` (`handle`, screen, frame, draw, widget, layer, debug), `rust/ptyrc-server/src/focus.rs` (`widget_ask`, `widget_release`, `widget_focus`, `widget_blur`), `rust/ptyrc-server/src/driver/{hostfn,asks}.rs`, `rust/ptyrc-server/src/{storage,files}.rs`, `rust/ptyrc-server/src/hints.rs` (`METHODS`), `rust/ptyrc-rules/src/grants.rs` (`METHODS`, `gate`).

## Routing

`Driver::dispatch_checked`, in order:

1. A connection whose peer is not yet in the table is entered as a client app at its first request that is not `app.*` ([[apps-table]]).
2. `auth` is answered.
3. The check (`grants::check`) for a connection bound by `auth`; `denied` stops here. A connection without a token is the user's: never checked.
4. Host functions (`hostfn::is_host`) are answered by the driver.
5. A narrowed app ([[permissions#Its own]]): params rewritten, limits checked, answer cut.
6. `Driver::answer`: `session.*`, `subscribe`, `input.*`, `tape.*`, `app.*`, `batch` by the driver; everything else by `Engine::handle` (`ScreenEngine` -> `rpc::handle`). With `--transparent` (`PassThrough`) every engine method is `unknown-method`.

An unknown method: `unknown-method` with a did-you-mean hint over `hints::METHODS` (for an app connection the check comes first: `denied`, "not open to apps"). Every `draw.*`, `widget.*`, `debug.overlay` requests a repaint.

Gate column: `open` (default profile), `read:D` (answered whole at degree D, else cut to the degree held), `needs:P` (`denied` without P), `lowered:P` (answered in a lesser form without P, marked `"degree":"none"`), `never` (closed to apps). The user's connection passes every gate.

`frame` params below take a frame id (integer) or a name (`raw`, `active`, `largest`, `quietest`, `idle`, or a frame name); default `raw` (id 0) unless stated. See [[frames]].

## Connection

| method | params | result | gate |
|---|---|---|---|
| `auth` | `token`: string | `{"app": id, "identity": "native/NAME" \| ORIGIN}` | open |
| `subscribe` | `topics`: [string] (required); `snapshot`: bool = false | `{}` | open; each topic checked |
| `batch` | `calls`: [{`method`, `params`}] | `{"results": [{"result"} \| {"error"}]}` | open; each call checked |

- `auth`: first request only, not in a batch, else `bad-request`. `token` not a string: `bad-params`. Unknown, or of an exited child, or of an enrolment past 30 s: `denied` and the connection is closed. See [[permissions#Who asks]].
- `subscribe`: topics are added to the connection's set (never removed but by closing). Not in `ptyrc_proto::TOPICS`: `bad-params` with did-you-mean. For an app: a topic gated `never` (`apps`) is `denied`; a topic not held is subscribed and silent. With `snapshot`, the current state is sent to this connection right after the answer as events: `size` (one), `apps` (one per app), `cursor` (one), `frames` (one), `widgets` (one per widget), `idle` (one per frame on screen); other topics send nothing. Subscribing to `move` marks the app's info changed (`moves` becomes true, an `apps` event). A store app: 32 subscriptions over all its connections, else `not-usable`.
- `batch`: `calls` not an array: `bad-params`; a call that does not parse: its slot is `bad-request`. Nested `batch`, `auth`, and anything that would be pending: `bad-request` in its slot.

## session.*

| method | params | result | gate |
|---|---|---|---|
| `session.info` | none | HELLO + `exited`, `grabbed`, `handoff`, `alt_screen`, `title`, `focus` (focused widget id or null), `modes` `{app_cursor, bracketed_paste, mouse: [9\|1000\|1002\|1003...], mouse_sgr}`; `tape` (status) in a replay | read:text |
| `session.resize` | `size`: [cols, rows], each 1..=4096 | `{}` | never |
| `session.colors` | `fg`, `bg`: colour string (absent: unchanged); `ask`: bool | `host_colors` object + `asked`: bool | never |
| `session.handoff` | `hangup`: bool = true | `{}` | never |

- `session.info` below `text` is cut (`Cut::Info`) to `protocol`, `server`, `size`, `headless`, plus `host_colors` from `shape`.
- `session.resize`: only headless (`bad-request` "the host terminal sets the size"); bad size: `bad-params`; I/O failure: `internal`. Emits `size`.
- `session.colors`: params parsed by `hostcolors::Change::parse` (`bad-params` on an unknown field or bad colour). `ask`: queries the host (OSC 10/11) for the colours not given. A change emits `colors` and is recorded on a tape.
- `session.handoff`: only when `Config::handoff` (a `ptyrc tmux attach` session), else `bad-request`. `hangup` not a bool: `bad-params`. With `hangup`, SIGHUP to the app's process group, SIGKILL after `HANDOFF_WAIT` = 1 s.

## screen.*

| method | params | result | gate |
|---|---|---|---|
| `screen.text` | `frame`, `rect`: [x,y,w,h] relative to the view, `ansi`: bool = false, `sprites`: bool = false | `{"lines": [str], "size": [w,h], "rect": [x,y,w,h]}` | read:text |
| `screen.cells` | `frame`, `rect`, `sprites` | `{"rows": [ROW], "size", "rect"}`, ROW a list of runs; run `{"t", "fg"?, "bg"?, "bold"?, "dim"?, "italic"?, "underline"?, "inverse"?, "strike"?, "blink"?}` | read:text |
| `screen.shape` | `frame`, `rect`, `words`: [str] = [] | as `screen.text`, ink as `#`, blank as space, the words shown | read:shape; with non-empty `words`: read:words |
| `screen.find` | `pattern`: str, `regex`: bool = false, `ignore_case`: bool = false, `frame`, `known`: bool = false | `{"matches": [{"frame","x","y","len","text","screen": [c,r] \| null}]}` | read:text |
| `screen.cursor` | `trail`: bool = false | `{"x","y","visible","frame","pos": [x,y] \| null}` + `trail`: list of `[ms, x, y]` | read:shape |
| `screen.wait` | `pattern`, `regex`, `ignore_case`, `gone`: bool, `stable_ms`, `idle`: bool, `timeout_ms` = 5000, `frame` | `{"matched": true, "match": MATCH \| null}`; with `idle`: + `frame`, `idle` `{score, idle, free}`; on timeout `{"matched": false}` | read:text; without `pattern`: read:shape |

- `rect` is clipped to the frame's view; an inactive frame: `not-usable` "frame N is not on screen"; unknown frame: `no-frame`.
- `sprites: true` reads the composed picture (app plus sprites); for a narrowed app, its own sprites only (`owners`, set by the driver).
- `screen.shape` never composes. `words` rules (`ptyrc_core::shape::Words`): 3..=32 alphanumeric single-width characters each, 32 words; else `bad-params` with `hints::words`.
- `screen.find`: a bad regex: `bad-params`. `known`: search what the frame remembers too.
- `screen.wait`: one of `pattern`, `stable_ms`, `idle` is required (`bad-params`). Pending until satisfied or `timeout_ms` (session time; in a paused replay, real time). `gone`: satisfied when the pattern is absent. `stable_ms`: no change for that long. `idle`: the frame is idle; a frame name is resolved at each look. Not in a batch.

## input.*

| method | params | result | gate |
|---|---|---|---|
| `input.send` | one or more of `text`: str, `keys`: [key name], `bytes`: base64; `paste`: bool = false; `host`: bool = false | `{}` | needs:keys-send for `keys` of moves only (`up down left right home end pageup pagedown`), no `host`; any other form: never |
| `input.click` | `x`, `y` (screen cell), `button` = `left` (`left middle right wheel-up wheel-down wheel-left wheel-right`), `mods`: [`shift`\|`alt`\|`ctrl`], `count`: 1..=3 = 1, `to`: [x,y] | `{}` | never |
| `input.grab` | `keys`: [key name] (absent: all), `escape`: key name = `ctrl+t` | `{"escape": name}` | needs:keys-arrows when every key is non-text (`up down left right home end pageup pagedown insert delete f1..f12`), else needs:keys-grab |
| `input.release` | none | `{}` | open |

- `input.send`: order of bytes: text, keys, bytes. `paste` wraps text in `ESC[200~`..`ESC[201~` when the app asked bracketed paste, stripping `ESC[201~` from the text. Keys are encoded by `keys::encode_key` (cursor keys per DECCKM); a near-miss key name is `bad-params` with the intended key in the hint. None given: `bad-params`. `host: true`: fed as host keyboard input (hotkey, focus, grab apply; never reaches the permission pop-up). A replay: `bad-request`; app exited: `gone`. Emits `input {bytes}` only for host-keyboard-path bytes.
- `input.click`: off screen: `bad-params`; the app asked no mouse mode: `not-usable`; X10 cannot encode the cell (> 222): `not-usable`.
- `input.grab`: another connection holds a grab: `not-usable`; a widget is focused: `not-usable` (hint `widget.blur`); unknown key: `bad-params`. Taken keys arrive as `input` events to this connection only. Released by `input.release`, the escape key, the connection's close, or its app's pause.

## frame.*

| method | params | result | gate |
|---|---|---|---|
| `frame.list` | none | `{"frames": [INFO], "layout": id}` | read:layout |
| `frame.get` | `frame` | `{"frame": INFO}` | read:layout |
| `frame.at` | `name`, or `x`, `y` (screen cell) | `{"frame": id}` for a name; `{"frame": id, "pos": [x,y]}` | read:layout |
| `frame.text` | `frame`, `y0`, `y1` (frame rows) | `{"lines": [str], "y0": n}` | read:text |
| `frame.heat` | `frame` | `{"rows": ["0123..."], "classes": ["ht.p..."]}` | read:shape |
| `frame.idle` | `frame` | `{"score": 0..1, "idle": bool, "free": 0..1}` | read:shape |

INFO: `{"id","kind":"raw"|"pane"|"chrome","state":"candidate"|"stable"|"inactive","usable","rect":[x,y,w,h],"origin":[x,y],"extent":[y_min,y_max],"key","support","idle","is_idle"}` ([[frames]]). `frame.text` without range: the island around the view, at most 100 000 rows; a wider range: `bad-params`. `frame.at` outside the screen: `bad-params`.

## draw.* and layer.*

| method | params | result | gate |
|---|---|---|---|
| `draw.put` | a sprite spec ([[scene-spec]]) | `{"id": n}` | open |
| `draw.update` | `id` + a patch | `{}` | open |
| `draw.remove` | `id` | `{}` | open |
| `draw.clear` | `all`: bool = false | `{"removed": n}` | open |
| `draw.list` | none | `{"sprites": [{..., "style"?, "screen": [x,y] \| null, "visible", "covered"}]}` | open |
| `draw.ext` | `name`, `function`, `params` = {}, sprite fields; with `id`: redraw in place | `{"id": n}` | open |
| `draw.exts` | none | `{"exts": [{"name","functions"}], "effects": [...]}` | open |
| `layer.define` | `name`: str, `z`: i32 | `{"layers": [{"name","z"}]}` | never |
| `layer.list` | none | `{"layers": [...]}` | never |

- Sprite errors: `no-frame` (unknown frame id; `NOWHERE` = `u32::MAX` is accepted), `no-sprite`, else `bad-params` (`scene_err`). `draw.remove` unknown id: `no-sprite`.
- `draw.clear`: the connection's own sprites; `all`: every sprite but the debug overlay (a narrowed app: `all` is dropped, its connection's own).
- `draw.ext`: unknown extension: `bad-params`. With `id`, only `content`, `frames`, `loop`, `effect` of what the extension drew replace the sprite's; other given fields apply.
- `effect.params.pointer`, `effect.params.bomb` (booleans) of `draw.put`/`draw.update` are taken out by the driver ([[server-hosted-apps#The nozzle]]).
- A narrowed app: other connections' sprite ids are `no-sprite`; layer replaced by its band (store app); 256 sprites per store app. See [[permissions#Its own]].
- Events: `draw` when sprites are removed with their rows or frame; `mouse`/`hover` on sprites ([[rpc-events]]).

## widget.*

| method | params | result | gate |
|---|---|---|---|
| `widget.declare` | `widgets`: [{`tag`, `name`, `size`, `content`}], `border` | `{"tags": [str]}` | open |
| `widget.show` | `tag`, `frame`, `prefer`, `fill` = 0.5, `margin` (0..=4), `title`, `border`, `layer` (= `back`), `modal`: bool | `{"widget": WIDGET}` | open; with `modal: true`: needs:keys-grab |
| `widget.set` | `id`, `variant`, `content`, `title` | `{}` | open |
| `widget.hide` | `id` | `{}` | open |
| `widget.ask` | `id`, `quiet`: bool = false, `escape`: key = `esc` or `false`, `close`: key = `ctrl+x` or `false` | `{"widget": WIDGET}` | open |
| `widget.release` | `id` | `{}` | open |
| `widget.focus` | `id` (absent: the next asking) | `{"widget": WIDGET \| null}` | never |
| `widget.blur` | none | `{}` | never |
| `widget.list` | none | `{"widgets": [WIDGET]}` | open |
| `widget.borders` | none | `{"borders": [name]}` | open |

Error codes (`rpc::widget_err`): `no-sprite` (no widget), `no-frame`, `not-usable`, `bad-params`. `widget.ask` with `escape: false` in a session without hotkey: `not-usable`. `widget.focus` while a grab is held: `not-usable`. Semantics: [[widgets]], [[modal-ask-focus]]. Events: `widgets`, `input` (focus keys, `released`).

## app.*

Detailed in [[apps-table#Methods]]. All but `app.list` and `app.result` are gated never. Unknown `app.*` name: `unknown-method`, hint listing them. Replay or `--transparent`: `bad-request`. An unknown member: `bad-params` naming the members.

| method | params | result |
|---|---|---|
| `app.list` | none | `{"apps": [INFO]}` (a narrowed app: its own entry) |
| `app.start` | `argv`: [str], `name`, `declares`, `frame` | `{"app": INFO}` (+ `warnings`) |
| `app.start` | `store`: origin or id, `args`: {}, `files`: [], `frame` = manifest's or `active`, `front`, `prefer`, `alpha`, `border`, `seed` | `{"app": INFO}` (+ `warnings`) |
| `app.enrol` | `name` (required), `argv`, `declares` | `{"app": INFO, "token": hex}` |
| `app.stop` / `app.pause` / `app.resume` / `app.forget` | `app`: id | `{"app": INFO}`; `app.forget`: `{}` |
| `app.restart` | `app`, `argv`, `name`, `declares`, `frame` | `{"app": INFO}` (+ `warnings`) |
| `app.move` | `app`, `frame` | `{"app": INFO, "frame": id}` |
| `app.permissions` | `app` | `{"app": INFO}` after the user answers |

Errors: unknown id `no-sprite` (`app.permissions`: `not-usable`); state `not-usable`; spawn failure `bad-params` (store app: `not-usable`); pop-up esc `cancelled`; screen under 24x8 `not-usable`; pop-up in a batch `bad-request`. Events: `apps`; `move` and `size` for `app.move`.

## Host functions

Answered by the driver (`driver/hostfn.rs`), mostly on the worker thread (`hostio.rs`), therefore pending and refused in a batch. A connection that did not `auth` has no app: `clock.*` is answered; the rest `not-usable` ("no app: ... belongs to an app"). Details of storage and files: [[storage-files]]. The guest side: [[host-functions]].

| method | params | result | gate |
|---|---|---|---|
| `clock.now` | none | `{"unix_ms","zone","offset_s","abbr","next"}` | lowered:clock |
| `clock.zone` | `zone`: IANA name or `local` (required); `at`: [ms] 1..=64, \|ms\| <= 8.64e15 | `{"zone","offsets": [{"at","offset_s","abbr","next"}]}` | lowered:clock |
| `storage.get` | `key` | `{"value": str \| null}` | needs:storage |
| `storage.set` | `key`, `value`: str | `{"used","quota"}` | needs:storage |
| `storage.remove` | `key` | `{}` | needs:storage |
| `storage.list` | none | `{"keys": [{"key","size"}], "used", "quota"}` | needs:storage |
| `app.result` | `value`: JSON <= 64 KiB serialised; `status`: 0..=255 = 0 | `{}` | open |
| `file.stat` | `file`: handle; `name` | `{"exists": false}` or `{"exists": true, "size", "mtime_ms"}` | open (handle) |
| `file.read` | `file`, `name`, `as`: `text`\|`base64` = text, `offset` = 0, `len` <= 1 MiB | `{"text"\|"base64", "size", "mtime_ms", "eof"}` | open (handle) |
| `file.list` | `file`: a dir handle | `{"entries": [{"name","size"}]}` | open (handle) |
| `file.write` | `file`; `text` or `base64` (<= 1 MiB); `if_mtime_ms` | `{"size","mtime_ms"}` | needs:files-write |
| `probe.git` | `repo`: dir handle (absent: cwd of the wrapped program); `parts`, `log`, `since` | `{"repo": {...} \| null, "stamp"}` or `{"unchanged": true, "stamp"}` | lowered:probe-git |
| `probe.system` | `parts`, `top` | `{"glance","logins","listeners","disks"}` | lowered:probe-system |

- `clock.*` lowered: `unix_ms` is the app's session time since its run started, zone `UTC`, `"degree":"none"`, answered at once. Bad zone name: `bad-params`; unknown zone: `bad-params`; no zone database: `not-usable` (UTC and local still answered).
- `app.result`: kept on the app's entry; shown as `result` in its info. No app: `not-usable`. Value too large or bad status: `bad-params`.
- `probe.*` lowered: `ptyrc_probe::{git,system}::not_held()`, answered at once, in a batch too. `probe.git`: one real read per second per app; within the second the same params get the last answer, other params `not-usable`. Probe params: [[probe]].
- Rate: `storage.set` and `file.write` together 16 per second per app (`WRITES_A_SECOND`), else `not-usable`.
- Queue: 64 jobs per lane, else `not-usable` "host busy".

## tape.*

Only in a replay; elsewhere `bad-request` with a hint to record. All gated never. See [[tapes-hands#Replay]].

| method | params | result |
|---|---|---|
| `tape.status` | none | STATUS `{"t","end","records","next","paused","speed","done"}` (seconds) |
| `tape.play` | `speed`: number >= 0 (absent: kept) | STATUS |
| `tape.pause` | none | STATUS |
| `tape.seek` | `t`: tape seconds >= 0 (required) | STATUS, once paused at `t` |
| `tape.step` | `records`: count >= 1 = 1 | STATUS, once paused after them |
| `tape.quit` | none | `{}`; the session ends with the tape's exit status |

Bad numbers: `bad-params`. `tape.step` at the end: `bad-params` "the tape is over". Unknown `tape.*`: `unknown-method` with the list.

## debug.*

| method | params | result | gate |
|---|---|---|---|
| `debug.overlay` | `what`: `frames` (default) \| `heat` \| `off` | `{}` | never |
| `debug.dump` | none | `size`, `desired`, `host_ansi`, `desired_ansi`, `host_is_desired`, `host_cursor`, `bursts`, `ticks`, `paints`, `burst_us`, `app`, `host`, `same_state`, `in_ground`, `cursor`, `alt_screen`, `title`, `sprites`, `frames`, `injected_bytes`, `waits` | never |

## Keeping the lists in step

`hints::METHODS` (the names for did-you-mean) and `ptyrc_rules::grants::METHODS` (the gates) must list the same names: test `grants::tests::every_method_and_topic_is_listed_once` (`rust/ptyrc-server/src/grants.rs`). `ptyrc_rules` tests hold `TOPICS` equal to `ptyrc_proto::TOPICS`. A new method needs: its handler, an entry in both lists, and its line in `plan/design.md` ("Protocol").

## Tests

`rust/ptyrc-server/src/screen_tests.rs` (engine methods), `rust/ptyrc-cli/tests/{driver,errors,tools,focus,hostfn,popup,manage,storeapp}.rs`, `python/ptyrc/tests/test_*.py` (screen, frames, draw, widgets, apps, degrees, errors).

## See also

- [[protocol-wire]] — framing, envelope, errors
- [[rpc-events]] — events and their payloads
- [[permissions]] — the gates, cut answers, its own
- [[apps-table]] — `app.*` in full
- [[storage-files]] — `storage.*`, `file.*`
- [[scene-spec]] — sprite fields of `draw.put`
- [[widgets]] — widget model behind `widget.*`
