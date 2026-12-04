# RPC events

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

Every message the driver sends unsolicited: `{"event": TOPIC, "data": DATA}`. Most go to connections subscribed to the topic; a few go to one connection whatever it subscribed. Methods are in [[rpc-methods]], the envelope in [[protocol-wire]].

Sources: `rust/ptyrc-proto/src/envelope.rs` (`TOPICS`), `rust/ptyrc-server/src/driver.rs` (`emit`, `send_event`, `ear`, `refresh_topics`, `subscribe`, `topic_state`, `set_paused`, `hover`, `sort_mouse`, `forward_input`, `host_paste`, `flush_apps`, `finish`), `rust/ptyrc-server/src/driver/{own,heir}.rs` (`emit_pointer`, `send_move`, `rehome`), `rust/ptyrc-server/src/screen.rs` (`emit_changes`, `emit_cursor`, `watch_text`, idle watch, `shift_sprites`, `tick_widgets`, `snapshot`, `resume_events`), `rust/ptyrc-server/src/focus.rs` (`sync_focus`), `rust/ptyrc-rules/src/lower.rs` (`event`).

## Delivery rules

- `TOPICS` (15): `screen`, `cursor`, `frames`, `text`, `idle`, `draw`, `input`, `mouse`, `hover`, `size`, `colors`, `widgets`, `apps`, `move`, `exit`. `hello` is not a topic: sent once at connect.
- `Ctx::emit(topic, data)` (engine) and `Driver::emit` broadcast to every connection whose set holds the topic and that is not paused. `Ctx::send(conn, ...)` and `Driver::send_event` target one connection, subscribed or not (still not when paused).
- `Driver::topics` is the union of topics heard; an engine skips building an event nobody hears (`Ctx::has_subscribers`). A topic an app connection does not hold is not counted (`ear` returns `Deaf`). The driver adds `frames` when a surface follows its pane, and `hover`/`mouse` when an effect is told the pointer.
- Per connection, at each event, `ear(apps, conn, topic)`: the user's connection hears whole; an app's: `Deaf` when the topic is not held or its app left the table; `Cut(degree)` when it holds less than `text` (data passed through `lower::event(topic, data, degree)`); else whole. Grants are read at each event: a change holds from the next.
- `widgets` events to a narrowed app: only its own widgets, `frame` 0 below `layout`, own cells for `surface = "widget"` (`Driver::widget_to`, `own::told_widget`).
- `mouse` and `hover` go through `Driver::emit_pointer` ([[permissions#The pointer]]).
- Paused connections get no events; on resume they get `resume_events` per topic ([[apps-table#Pause]]).
- Events are not acknowledged and not replayed; a slow reader is closed at 64 MiB queued.

## Topics

| topic | data | when | gate (app) |
|---|---|---|---|
| `screen` | `{"rows": [y]}` | screen rows of the app grid changed in a burst | read:shape |
| `cursor` | `{"x","y","visible","frame","pos": [x,y] \| null}` | the cursor moved on screen or within its frame | read:shape |
| `frames` | `{"frames": [INFO]}` | the frame set or a frame changed | read:layout |
| `text` | `{"frame","rows": [frame y],"origin": [x,y],"rect": [x,y,w,h]}` | per frame on screen and per burst: frame rows in view whose text changed, or the view moved | read:shape |
| `idle` | `{"frame","idle","score","free"}` | a frame on screen changed idle state | read:shape |
| `draw` | `{"removed": [id],"frame","rows": [from,to] \| null}` | sprites removed with forgotten rows (`rows`) or a dropped frame (`null`) | open |
| `input` | see below | keys typed on the host keyboard toward the app | needs:keys-read |
| `mouse` | `{"sprite","button","action","mods","at": [x,y] \| null,"x","y","frame","pos"}` | a host mouse report on a sprite | open, per report |
| `hover` | `{"sprite": id \| null,"at","x","y","frame","pos","mods"}` | a host move with no button on a sprite; one with `sprite: null` on leaving | open, per report |
| `size` | `{"size": [cols, rows]}` | resize; tape rewind; surface moved (direct) | open |
| `colors` | `{"fg","bg","from": {"fg","bg"}}` | host default colours changed (host, `session.colors`, tape) | read:shape |
| `widgets` | WIDGET info | a widget's layout or state changed | open |
| `apps` | app INFO (without `me`); `state: "gone"` once on leaving | an app's state, pid, conns, argv or `moves` changed; once per loop turn | never |
| `move` | `{"frame": id}` | `app.move` or an heir moved the app (direct, never broadcast) | open |
| `exit` | `{"status": n}` | the wrapped program ended (driver exit) | open |

Notes:

- `text`: the base is taken when the first client subscribes; a row that comes into view is not a change; styles are not text.
- `idle`: the watch runs while `idle` is heard or a `screen.wait {idle}` is pending.
- `mouse`: `button` one of `left middle right wheel-up wheel-down wheel-left wheel-right none`; `action` `press release drag move wheel`; `mods` among `shift alt ctrl`. After a press on a sprite, drags and the release are that sprite's: outside it `at`, `frame`, `pos` are null. Members `owner`, `widget`, `layer` are internal and stripped.
- A report on a sprite heard by a listener is taken from the program; see [[tapes-hands]] and [[input-keys-mouse]].
- `apps` data for a gone entry: `state` `gone`, `conns` [], `log` null, `sprites` 0, `widgets` 0, `frames` [].
- `exit` is sent by `Driver::finish`, before pending requests are answered `gone`.

## input payloads

All under event name `input`:

| data | to | cause |
|---|---|---|
| `{"bytes": base64}` | subscribers of `input` | bytes forwarded to the app from the host keyboard (`forward_app`); not `input.send` without `host` |
| `{"key": name \| null, "bytes": base64, "grabbed": true}` | the grabbing connection | a key taken by `input.grab`; `key` as `input.send` names it, a printable character itself, null without a name |
| `{"released": "escape"}` | the grabbing connection | the grab's escape key ended it |
| `{"key", "bytes", "widget": id}` | the focused widget's connection | a key typed while its widget has the focus |
| `{"widget": id, "paste": text}` | the focused widget's connection | a bracketed paste while focused |
| `{"widget": id, "released": reason}` | the connection that lost the focus | reason `escape`, `close`, `blur`, `hotkey`, `pause`, `hidden` |

## Snapshot and resume

`subscribe {snapshot: true}` and resume after pause send the state as events (`Driver::topic_state`): `size` one, `apps` one per app (driver); `cursor` one, `frames` one, `widgets` one per widget, `idle` one per frame on screen (`ScreenEngine::snapshot`). Resume adds `text`: one event per frame on screen naming every row in view (`ScreenEngine::resume_events`). Other topics send nothing. Snapshot data are cut by degree and filtered by ownership as live events are.

## Cut events

`lower::event(topic, data, degree)` for an app below `text` ([[permissions#The cut answers]]): `frames` infos cut (no `key`, `support`; below `shape` idle, origin 0,0, extent the view); `cursor`, `mouse`, `hover` frame cells told unscrolled below `shape` and on the surface below `layout`. The rules live in `ptyrc-rules` ([[rules]]).

## See also

- [[rpc-methods]] — `subscribe` and the methods that cause these events
- [[permissions]] — topic gates and cut data
- [[apps-table]] — `apps`, `move`, pause and resume
- [[input-keys-mouse]] — host keyboard and mouse sorting
- [[hotkey-focus-grab]] — grab and focus that produce `input`
