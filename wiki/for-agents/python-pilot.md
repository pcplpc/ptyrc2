# Python `Pilot` API

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

`ptyrc.pilot` holds `Pilot`, the blocking client of one driver session,
and its handles `Frame` and `Sprite`, the value types `Match` and
`Cursor`, `sprite_spec` (the wire form of a sprite) and `find_binary`.
The API mirrors the RPC methods one to one, plus waits, batching,
context management and a headless driver for tests. Connection and
discovery are on [[python-client]]; the widget methods on
[[python-ui-widgets]]; locators, clicks, grabs, the app table and
replays on [[python-tools]].

Sources: `python/ptyrc/src/ptyrc/pilot.py`, `python/ptyrc/README.md`,
`python/ptyrc/tests/{test_draw,test_screen,test_frames,test_errors,test_lifecycle}.py`,
`plan/design.md` (section "Python").

## Model

- One `Pilot` = one `Connection` = one client of the driver. Every call
  blocks the calling thread until the reply (default socket timeout
  30 s). Calls are thread-safe; events are read from one queue.
- What a connection creates (sprites, subscriptions, grabs, widgets,
  asks) is removed by the driver when it closes, except sprites with
  `persist=True` ([[apps-table]], [[frames]]).
- Coordinates: 0-based, `x` right, `y` down. "Screen" cells are of the
  host-sized raw screen; "frame" cells are of a frame's document
  (`origin` is the frame position at the top-left of its view);
  "view" cells are relative to the frame's visible rectangle
  ([[frames]]).
- Errors: `PtyrcError(code, message, hint)` from the driver or the
  transport; `TimeoutError` for waits; `RuntimeError` for calls not
  allowed in a batch; `TypeError` for bad `sprite_spec` arguments.

## Construction and lifetime

| member | semantics |
|---|---|
| `Pilot(session=None, *, path=None, timeout=5.0)` | connect to `path`, else `socket_path(session)` ([[python-client#Socket discovery]]); `timeout` bounds connect and hello |
| `Pilot.spawn(argv, *, size=(80, 24), name=None, env=None, host_log=None, host_fg=None, host_bg=None, record=None, binary=None, timeout=10.0)` | start a headless driver on `argv` and connect; the pilot owns it |
| `Pilot.replay(tape, ...)` | start `ptyrc replay` paused; see [[python-tools#Replays]] |
| `hello: dict` | the `hello` event data (`protocol`, `session`, `argv`, `active_at`, ...) |
| `identity: str \| None` | `native/NAME` when authenticated with a token (an app the driver started); None: the user's own hand, whole session |
| `session: str` (property) | `hello["session"]` |
| `argv: list[str]` (property) | `hello["argv"]`, the wrapped program |
| `connected: bool` (property) | the connection is not closed |
| `close()` | close the connection; a spawned driver gets `SIGTERM`, `SIGKILL` after 2 s |
| `with Pilot() as p:` | `close()` on exit |

`spawn` details:

- `name` defaults to `py-<pid>-<monotonic_ns % 10**9>`; a name already
  live → `PtyrcError("bad-request", "session N is already running")`.
- Command: `<binary> run --headless --name N --size WxH` +
  `--host-log P`, `--host-fg C`, `--host-bg C` (`"#rrggbb"`: the
  default colours of the absent host), `--record F --record-input`
  (a tape with the typed bytes, for `Pilot.replay`), then `-- argv`.
  `binary` defaults to `find_binary()`.
- stdin/stdout to `/dev/null`, stderr piped; `env` is merged over
  `os.environ`.
- Polls every 10 ms for `<runtime_dir>/N.sock` and connects. Driver
  exits first → `PtyrcError("gone", "driver exited S: MESSAGE",
  HINT)` parsed from its stderr (`ptyrc: MESSAGE\nHINT`). Not up in
  `timeout` → kills it, `PtyrcError("timeout", "driver did not start")`.

`find_binary() -> str`: `$PTYRC_BIN`; else the first
`<ancestor>/target/{release,debug}/ptyrc` walking up from `pilot.py`
(release first at each level); else `ptyrc` on `PATH`; else
`PtyrcError("gone", "ptyrc binary not found; set PTYRC_BIN")`.

## Method reference

RPC names link to [[rpc-methods]]. "Batch" says what the method does
inside `with pilot.batch():` (see [[python-pilot#Batches]]): **filled** — returns
a container filled when the batch is sent; **queued** — queued,
returns None or a handle whose id is filled later; **error** — raises
`RuntimeError`; **broken** — queued, but the method indexes the None
result and raises `TypeError`.

### Plumbing and session

| method | RPC | returns | batch |
|---|---|---|---|
| `call(method, **params)` | any | the `result` | queued (None) |
| `batch()` | `batch` | `_Batch` context manager | nested: error |
| `info()` | `session.info` | dict | queued (None) |
| `host_colors` (prop) | `session.info` → `host_colors` | `{"fg", "bg", "from": {...}}`; `from` per colour `host`, `option` or `default` | broken |
| `size` (prop) | `session.info` → `size` | `(cols, rows)` now | broken |
| `resize(cols, rows)` | `session.resize {size: [c, r]}` | None; headless sessions only | queued |

### Reading

| method | RPC | returns | batch |
|---|---|---|---|
| `text(frame=None, rect=None)` | `screen.text {frame?, rect?}` | `list[str]`, one per row of the screen or the frame's view | filled |
| `shape(frame=None, rect=None, words=())` | `screen.shape {frame?, rect?, words?}` | `list[str]`: `#` inked, space blank; cells of a whole-word, case-blind match of a `words` entry shown as is. Words: 3–32 letters/digits, at most 32 words | filled |
| `cells(frame=None, rect=None)` | `screen.cells` | rows of styled runs | broken |
| `find(pattern, *, regex=False, ignore_case=False, frame=None, known=False)` | `screen.find` | `list[Match]` in reading order; `known`: also rows the frame remembers outside its view | filled |
| `cursor(trail=False)` | `screen.cursor {trail}` | `Cursor` | error |
| `wait_for(pattern=None, *, regex=False, gone=False, stable=None, timeout=5.0, frame=None)` | `screen.wait {pattern?, regex?, gone?, stable_ms?, timeout_ms, frame?}` | `Match` or None (no pattern / `gone`) | error |
| `wait_idle(frame="raw", *, timeout=30.0)` | `screen.wait {idle: true, frame, timeout_ms}` then `frame.get` | `Frame` that became idle | error |

`rect` is `[x, y, w, h]` (tuples are converted to lists by `_opt`, which
also drops None values). `frame` is an id or a name.

`wait_for` and `wait_idle` block in the driver, not by polling: one
request, answered when the condition holds or `timeout_ms` passes. The
socket timeout is `clock.real(timeout) + 5` s. Unmatched →
`TimeoutError("wait_for('…')")`. `stable=S`: matched when the screen
has not changed for `S` session seconds. `wait_idle` with a name
(`idle`, `quietest`, ...) is re-resolved by the driver at each look:
`wait_idle("idle")` returns the first pane that qualifies ([[heatmap]]).

### Typing

All `input.send` ([[input-keys-mouse]]); batch: queued.

| method | params | semantics |
|---|---|---|
| `send(text)` | `{text}` | typed as is |
| `keys(*keys)` | `{keys: [...]}` | key names (`enter`, `esc`, `ctrl+c`, `up`...); other strings typed as text; a near miss (`Enter`, `return`, `ctrl+xx`) is refused with the intended name as hint |
| `paste(text)` | `{text, paste: true}` | bracketed when the app enabled it |
| `write(data: bytes)` | `{bytes: base64}` | raw bytes |

### Frames

| method | RPC | returns | batch |
|---|---|---|---|
| `frames(*, inactive=False)` | `frame.list` | `list[Frame]`, state `inactive` dropped unless asked | broken |
| `panes(*, usable=True)` | `frame.list` | frames of kind `pane`, usable ones by default | broken |
| `frame(sel="raw")` | `frame.get {frame}` | `Frame`; `sel` an id, a digit string (converted to int) or a name: `raw`, `active` (pane holding the cursor), `largest`, `quietest`, `idle` (most static pane) | broken |
| `frame_at(x, y)` | `frame.at {x, y}` | `(frame_id, (fx, fy))` for a screen cell | broken |

### Drawing

| method | RPC | returns | batch |
|---|---|---|---|
| `draw(rows=None, **kw)` | `draw.put` | `Sprite`; `kw` as `sprite_spec` | queued, id filled |
| `put(spec)` | `draw.put` | `Sprite` from a wire spec; remembers its effect name | queued, id filled |
| `effect(name, params=None, **kw)` | `draw.put` | `draw(effect={"name", "params"}, **kw)` | queued |
| `ext(name, function, params=None, **sprite)` | `draw.ext {name, function, params, ...sprite}` | `Sprite`; `sprite`: wire fields (`frame`, `anchor`, `layer`...) | queued, id filled |
| `exts()` | `draw.exts` | the loaded draw extensions | queued (None) |
| `sprites()` | `draw.list` | every sprite of the session (all connections) | filled |
| `clear(all=False)` | `draw.clear {all}` | count removed: this connection's sprites, or all | queued (returns 0) |

Effects and draw extensions: [[draw-ext]], [[effects]].

### Events and debug

| method | RPC | semantics |
|---|---|---|
| `subscribe(*topics, snapshot=False)` | `subscribe {topics, snapshot?}` | add topics; `snapshot`: the current state first, as events |
| `event(timeout=None)` | — | next `(topic, data)`; None after `timeout` session seconds of silence; `PtyrcError("gone")` when closed and nothing is left |
| `events(*topics, timeout=None, snapshot=False)` | `subscribe` if topics | generator of `(topic, data)`; ends after `timeout` of silence; raises `gone` on close |
| `debug_overlay(what="frames")` | `debug.overlay {what}` | `frames`, `heat`, or `off` on the host |
| `dump()` | `debug.dump` | driver state dict (tests read `dump()["host"]`, the host screen lines) |

### Terminal

| method | semantics |
|---|---|
| `show()` | runs `ptyrc --session NAME show`: mirror the screen here; ^C leaves (`KeyboardInterrupt` swallowed) |
| `attach(*, detach="ctrl+t", resize=False, sprites=False)` | runs `ptyrc --session NAME attach --detach KEY [--resize] [--sprites]`: screen and keyboard here |

Both use `find_binary()` and `subprocess.run(check=False)`. See [[cli]].

## `Frame`

A handle with a snapshot `info` (the driver's frame object,
[[frames]]); only `refresh()` and the methods that call the driver
update or read live state.

| member | semantics |
|---|---|
| `id`, `kind` (`raw` / `pane`), `state`, `key`, `support` | from `info` |
| `usable` | `bool(info["usable"])`: drawable now (a new layout settles first) |
| `rect` | `(x, y, w, h)` of the view, screen cells |
| `origin` | frame position of the view's top-left |
| `extent` | `info["extent"]` or `(0, 0)` |
| `size` | `(w, h)` of `rect` |
| `to_screen(x, y)` | frame position → screen cell, None outside the view (pure) |
| `to_frame(col, row)` | screen cell → frame position, None outside (pure) |
| `refresh()` | `frame.get`; returns self |
| `text()` | `Pilot.text(frame=id)` |
| `shape(words=())` | `Pilot.shape(frame=id, words=)` |
| `known(y0=None, y1=None)` | `frame.text {frame, y0?, y1?}` → remembered lines `y0 <= y < y1`, default the whole extent |
| `find(pattern, **kw)` | `Pilot.find(..., frame=id)` |
| `heat()` | `frame.heat` → `rows`: a digit per cell, 9 free and still, 0 busy |
| `heat_classes()` | `frame.heat` → `classes`: `h` hot (changed within 10 s), `t` static text, `p` panel (other background), `.` free |
| `idle()` | `frame.idle` → `{score, idle, free}`: share static for 10 s; `idle` is `score >= 0.8`; `free`: share static and without text |
| `check_idle()` | `float(idle()["score"])` |
| `is_idle` (prop) | `idle()["idle"]`, asked now |
| `wait_idle(timeout=30.0)` | `Pilot.wait_idle(id)` then `refresh()` |
| `locator(pattern, **kw)` | a `Locator` on this frame ([[python-tools#Locator]]) |
| `draw(rows=None, **kw)` | `Pilot.draw(..., frame=id)` |

Heat and idle: [[heatmap]].

## `Sprite`

Handle of a sprite. `id` is None until the batch that created it is
sent.

| member | RPC | semantics |
|---|---|---|
| `update(**patch)` | `draw.update {id, ...}` | patch wire fields: `anchor`, `content`, `frames`, `loop`, `layer`, `z`, `frame`, `effect`... State of a running effect is kept |
| `tune(**params)` | `draw.update {id, effect: {name, params}}` | new parameters for its running effect (it keeps its state). The name is known from `put`/`effect`, else asked once via `draw.list` (`kind == "effect:NAME"`); no effect → `PtyrcError("bad-params")` |
| `set(rows=None, **kw)` | `draw.update` | new content: `sprite_spec(rows, **kw)` restricted to `content`, `frames`, `loop` (anchor arguments are ignored) |
| `ext(name, function, params=None, **patch)` | `draw.ext {id, name, function, params, ...}` | redraw in place with a draw extension; frame, anchor, layer kept unless patched |
| `move(x, y, space="view")` | `draw.update {anchor: {at, space}}` | re-anchor at a cell |
| `info()` | `draw.list` | its entry, or None if gone: `screen` (top-left cell or None while hidden), `visible`, `covered` (share of a back sprite under the app's text), `style`, `kind`... In a batch: a dict filled later, empty if gone |
| `visible` (prop) | `draw.list` | some of it is in the view of a usable frame |
| `remove()` | `draw.remove {id}` | ignores `no-sprite` and `gone` |

## `sprite_spec`

```
sprite_spec(rows=None, *, frame=None, at=None, space="view", near=None,
            regex=False, nth=0, ignore_case=False, side="right", gap=None,
            slide=True, auto=None, cursor=None, style=None, cells=None,
            opaque=False, frames=None, frame_ms=100, loop=True, layer=None,
            blend=None, alpha=None, z=None, ttl=None, persist=False,
            motion=None, effect=None, size=None, **style_kw) -> dict
```

Builds the `draw.put` params ([[rpc-methods]], [[layers-compose]]).

Anchor (first that applies):

| argument | wire `anchor` |
|---|---|
| `near="text"` | `{text, side, gap?, slide: false?, ignore_case?, nth?, regex?}`: next to a match, following it; slides along the match to stay whole in the view unless `slide=False` |
| `auto="top-right"` or `True` | `{auto: {prefer: P}}` (`True` → `"any"`): a quiet spot chosen and kept by the driver |
| `cursor=(dx, dy)` | `{cursor: {dx, dy}}` |
| else `at=(x, y)` (default `(0, 0)`) | `{at: [x, y], space}`; `space="view"` fixed on the pane (negative counts from right/bottom), `"frame"` moves with scrolling |

Content (first that applies; none → `TypeError`):

| argument | wire |
|---|---|
| `effect="name"` or a dict | `effect: {name, ...}`; `size=(w, h)` → `size: [w, h]`, else the whole view |
| `frames=[...]` | `frames: [{rows\|cells, style?, opaque?, ms}]`, `loop` (`True`, `False`, a count). Each item a list of rows or a dict with `rows`/`cells` and `ms` (default `frame_ms`) |
| `rows` (str split on `\n`, or list) or `cells` | `content: {rows\|cells, style?, opaque?}`; in `rows` a space is transparent unless `opaque` |

Style: keywords `fg`, `bg`, `bold`, `dim`, `italic`, `underline`,
`inverse`, `strike`, `blink` merge over `style`; any other keyword →
`TypeError("unknown arguments: …")`. Cells are rows of runs
`{"t": "ab", "fg": ...}`.

Other fields: `frame` (id or name), `layer` (`"back"` default in the
driver: behind the app's text, `"front"`, `"wallpaper"` behind back,
`"hud"` in front of front, or an int; the app is 0), `z` (order within
a layer), `blend="tint"` (keeps the glyph below, applies the style; in
front unless `layer` says otherwise), `alpha` (0–1, colours mixed with
what is below or the host defaults, written as RGB), `ttl` seconds →
`ttl_ms`, `persist`, `motion` (dict, passed through).

## `Match` and `Cursor`

Frozen dataclasses, built with `from_wire`.

- `Match(frame, x, y, len, text, screen)`: `x`, `y` in frame
  coordinates; `screen`: `(col, row)` of the first glyph, None when not
  shown.
- `Cursor(x, y, visible, frame, trail=(), pos=None)`: screen cell;
  `frame`: innermost frame showing it; `pos`: its position there;
  `trail`: `(ms, x, y)` samples, oldest first (`cursor(trail=True)`).
  Built from `screen.cursor` or from a `cursor` event's data.

## Batches

```python
with pilot.batch() as batch:
    head.move(x, y)
    tail.set(["~"])
    rows = pilot.text()            # [] now, filled at the end of the block
batch.results                      # one result or PtyrcError per call
```

- Every call made through `_request` inside the block is queued; at
  exit one `batch {calls: [{method, params}]}` request goes out and the
  driver applies them in one repaint ([[rpc-methods]]).
- After the block, `results[i]` is the result or a `PtyrcError` of
  call `i`; per-call errors are not raised. Callbacks fill the
  containers returned by `text`, `shape`, `find`, `sprites`,
  `widgets`, `Sprite.info`, and set `Sprite.id` / `Widget.info`.
- An exception inside the block: nothing is sent. An empty block:
  nothing is sent. Nested batches: `RuntimeError("nested batch")`.
- `cursor`, `wait_for`, `wait_idle` raise `RuntimeError` inside.
  Methods that index their result (`cells`, `frames`, `panes`,
  `frame`, `frame_at`, `size`, `host_colors`, `Frame.refresh`,
  `Frame.known`, `Frame.heat`, `Frame.idle`) fail with `TypeError`;
  use them outside the batch.

## Events

Topics as the `subscribe` docstring lists them (full payloads and delivery rules: [[rpc-events]]; the driver also has a `colors` topic that the docstring does not list):

| topic | data |
|---|---|
| `screen` | screen rows written |
| `text` | per frame (`frame`, `origin`, `rect`, ...): the frame rows whose text changed, the origin after a scroll (a row scrolled into view is not a change) |
| `cursor` | a cursor object (`Cursor.from_wire`), with `frame`, `pos` |
| `frames` | `{frames: [...]}`: the whole layout after a change |
| `idle` | a frame became idle or busy |
| `draw` | sprites removed with the rows or frame they were on |
| `widgets` | a widget info: placed, moved, resized, hidden ([[python-ui-widgets]]) |
| `input` | keys: grabbed ([[python-tools#Grabbing keys]]) or of a focused widget |
| `mouse` | host clicks on sprites ([[python-tools#Clicks on sprites]]) |
| `hover` | `{sprite, at, x, y, frame, pos, mods}`: host mouse, no button, over a sprite; once with `sprite` None when it leaves for none. The driver asks the host for motion reports while a client listens |
| `size` | screen size |
| `apps` | an app's info when it changes ([[python-tools#App table]]) |
| `move` | `{frame: id}`: this app is asked to move there; subscribing declares it can |
| `exit` | the session is ending |

`snapshot=True` sends the current state first as events: `idle` of each
frame on screen, `cursor`, `frames`, `size`.

The `hello` event is consumed by the connection; later events queue in
`Connection.events`. Each `Pilot` has one queue: two threads reading
events of the same pilot compete (use one pilot per consumer, as
`on_click` notes).

### Writing a client loop

Wait on events, not on a timer, when nothing animates:

```python
pilot.subscribe("cursor", "frames", "exit", snapshot=True)
while True:
    ev = pilot.event(timeout=seconds_to_next_step)   # session seconds
    if ev is None:
        step()                    # silence: own work is due
        continue
    topic, data = ev
    if topic == "exit":
        break
    react(topic, data)
```

- `event(timeout)` returns None on silence; a closed session raises
  `PtyrcError("gone")`. Treat `gone` as a normal end (the client apps'
  `_cli.run` does).
- `events(*topics, timeout=T)` is the same as a `for` loop; it ends on
  `T` seconds of silence, never on close.
- `event(timeout=0)` drains without blocking (`_cli.Sight.look`).
- For animation, group each step's changes in one `batch()`.
- Re-check a frame's `usable` (`Frame.refresh()`) or catch `not-usable`:
  a pane out of sight keeps its sprites but refuses drawing
  ([[client-apps-python#Shared modules]]).

## Tests

`python/ptyrc/tests/`: `test_draw.py` (anchors, content, lifetime,
batches), `test_screen.py` (reading, typing), `test_frames.py` (frames
on a scrolling vim), `test_errors.py` (code, message, hint),
`test_lifecycle.py`, `test_degrees.py` (answers cut to a permission
degree, [[permissions]]). Run: `uv run pytest python/ptyrc -k draw`.
Fixtures: [[python-client#Tests]].

## Divergences

- `plan/design.md` writes `Pilot.spawn(argv, headless=True)`; there is
  no `headless` parameter.
- `python/ptyrc/README.md` lists the batch-filled readers as `text`,
  `find`, `sprites`, `Sprite.info`; the code fills `shape` and
  `widgets` too.

## See also

- [[python-client]] — connection, discovery, errors, clock, shell
- [[python-tools]] — `Locator`, clicks, grabs, app table, replays (methods of `Pilot`)
- [[python-ui-widgets]] — `Pilot.widget` and the `ui` toolkit
- [[rpc-methods]] — the methods and payloads behind each call
- [[rpc-events]] — every event topic and its data
- [[frames]] — frames, views, origins, usability
- [[layers-compose]] — layers, `z`, blend and alpha
- [[client-apps-python]] — apps written on this API
