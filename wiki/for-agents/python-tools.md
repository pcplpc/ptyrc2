# Python tools: locators, clicks, grabs, apps, replays

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

`ptyrc/tools.py` holds the `Tools` mixin of `Pilot` and two helper
classes: `Locator` (a place on a frame named by the text there) and
`Tape` (the clock of a replay). The mixin adds clicks on the app,
clicks on sprites, key grabs, the app table (`app.*`), text with the
sprites, snapshots and replays. These are the debugging and
automation side of the client.

Sources: `python/ptyrc/src/ptyrc/tools.py`, `python/ptyrc/README.md`,
`python/ptyrc/tests/{test_tools,test_apps}.py`, `plan/design.md`
(section "Python", "Tools").

## Locator

```python
todo = pilot.frame("active").locator("TODO")
todo.wait()
todo.right(2).read(20)       # 20 cells, starting 2 after the match
todo.nth(1).click()
```

`Locator(pilot, pattern, *, frame="raw", regex=False, ignore_case=False,
nth=0, dx=0, dy=0)`; built by `Pilot.locator(pattern, *, frame="raw",
regex=False, ignore_case=False)` or `Frame.locator(pattern, **kw)`
(`frame_locator`). Immutable: step methods return new locators. Lazy:
nothing is looked up until used, and every use looks up again.

| member | semantics |
|---|---|
| `pattern`, `frame`, `regex`, `ignore_case`, `dx`, `dy` | attributes |
| `nth(n)` | match `n` in reading order from 0; negative from the last |
| `right(n=1)`, `left(n=1)`, `above(n=1)`, `below(n=1)` | steps; they add up. A step right counts from the **last** cell of the match, a step left (or none) from the **first** |
| `all() -> list[Match]` | `Pilot.find(pattern, regex, ignore_case, frame)`, matches with `screen` not None (in the view) |
| `count() -> int` | `len(all())` |
| `match() -> Match \| None` | `all()[nth]` |
| `pos()` | the place in frame coordinates; None without a match |
| `screen()` | the place as a screen cell; None without a match or off the screen (checked against `pilot.size`) |
| `visible() -> bool` | `screen() is not None` |
| `wait(timeout=5.0, *, gone=False)` | until visible (or not); loops on `wait_for(stable=0.02, timeout=min(left, 0.2))`, i.e. wakes on screen change or every 0.2 s; `TimeoutError` with the locator's repr. Returns self |
| `read(width=None) -> str` | `screen.text` of `[col, row, width, 1]`; default to the end of the row |
| `click(button="left", *, mods=(), count=1, to=None)` | `Pilot.click` at the place; `to`: a `Locator` or a screen cell, a drag |
| `draw(rows=None, **kw) -> Sprite` | a sprite at the place in frame space (`space="frame"`, `frame=match.frame`): it scrolls with the text |
| `repr` | `locator('TODO', frame=…).nth(1).right(2)` |

`read`, `click` on a place not on screen raise `PtyrcError("not-usable",
"… is not on screen", "wait() for it, or scroll it into the view")`;
`draw` without a match raises `not-usable` "has no match".

Cost: each `screen()` call is one `screen.find` plus one
`session.info` (for `size`); `click` / `read` add their own request.

## Clicks on the app

`Pilot.click(x, y, button="left", *, mods=(), count=1, to=None)` →
`input.click {x, y, button, mods?, count?, to?}`. Screen cell. Buttons:
`left`, `middle`, `right`, `wheel-up`, `wheel-down`, `wheel-left`,
`wheel-right`. `mods`: `shift`, `alt`, `ctrl`. `count=2`: a double
click. `to=(x, y)`: drag, released there. Encoded as the app's mouse
mode wants; refused when the app did not enable the mouse
([[input-keys-mouse]]).

## Clicks on sprites

`Pilot.clicks(*sprites, timeout=None, presses=True)`: subscribes to
`mouse` and yields the data of each event: `{"sprite", "button",
"action", "mods", "at", "x", "y", "frame", "pos"}`; `at` is the cell in
the sprite, `pos` the cell in `frame`, `x`, `y` the screen cell.
Filters: on the given sprites (handles or ids), else on any;
`presses=True` keeps `action == "press"` only, else releases, drags and
the wheel too. Ends after `timeout` seconds of silence. While a client
listens, the driver asks the host terminal for mouse reports; a click
on no sprite goes to the app.

```python
button = pilot.draw(["[ ok ]"], auto="bottom-right", layer="front")
for click in pilot.clicks(button):
    button.update(content={"rows": ["[done]"]})
    break
```

`Pilot.on_click(sprite, handler) -> threading.Thread`: a daemon thread
(`ptyrc-clicks`) running `clicks(sprite)` and calling `handler(click)`
for each press, until the session ends or the handler returns
`False`; `PtyrcError` ends it silently. The thread consumes this
pilot's event queue: use another `Pilot` for other topics.

Clicks and hovers on another app's sprite or a back-layer sprite need
permissions (`clicks`, `pointer`; [[permissions]]).

## Grabbing keys

| method | RPC | semantics |
|---|---|---|
| `grab(*keys, escape="ctrl+t")` | `input.grab {escape, keys?}` | take host keys before the app: those named, or all. Each comes as an `input` event `{"key", "bytes", "grabbed"}`. `escape` always releases (as `release()` and the end of the connection), then an `input` event `{"released": "escape"}` |
| `release()` | `input.release` | give the keys back |

Decode grabbed keys and pastes with `ui.Keys` ([[python-ui-widgets#`Keys`]]).
Grab semantics on the driver side: [[hotkey-focus-grab]].

## App table

The apps of a session ([[apps-table]]): children the driver started
(`kind` `child`) and connected clients (`client`). One-to-one with
`app.*`.

| method | RPC | returns |
|---|---|---|
| `apps()` | `app.list` | list of infos: `id`, `kind`, `name`, `argv`, `pid`, `state` (`running`, `paused`, `exited`), `status`, `runs`, `since`, `conns`, `sprites`, `widgets`, `frames`, `moves`, `log`, `me` |
| `app_start(argv, *, name=None, declares=None)` | `app.start {argv, name?, declares?}` | the info. `name`: default the file name of `argv[0]`. `declares`: `{"permissions": {NAME: REASON}, "words": [WORD]}` as `ptyrc-app --declares` prints it; absent: the whole session |
| `app_stop(app)` | `app.stop {app}` | the info at once; SIGTERM, SIGKILL after 2 s |
| `app_pause(app)` | `app.pause {app}` | freeze it and hide what it draws |
| `app_resume(app)` | `app.resume {app}` | shown again |
| `app_restart(app, *, argv=None, name=None, declares=None)` | `app.restart {...}` | stop, then start again under the same id when ended; `argv`/`name` as before when absent; with a new `argv` and no `declares`: the whole session |
| `app_forget(app)` | `app.forget {app}` | drop an exited child |
| `app_move(app, frame)` | `app.move {app, frame}` | the frame id; for an app that `moves` (subscribed to `move`, or a surface on a frame) |

Topic `apps` tells changes; topic `move` is what a movable app
receives ([[python-pilot#Events]]).

## Reading what the host shows

- `shown(frame=None, rect=None, *, ansi=False) -> list[str]`:
  `screen.text {sprites: true, ansi, frame?, rect?}`: the app's text
  with the sprites over it; `ansi=True` with SGR escapes.
- `snapshot() -> dict`: four requests (`session.info`,
  `screen.cursor`, `screen.text`, `frame.list`) composed into
  `{size, alt_screen, title, cursor: [x, y, visible], text, frames}`,
  each frame reduced to `kind`, `state`, `usable`, `rect`, `origin`,
  `extent`, `key`, `support`: no ids, no times; the same as `ptyrc
  snap` ([[cli-verbs-tools]]). Not atomic.

## Replays

Record with `Pilot.spawn(argv, record="session.tape")` (adds
`--record FILE --record-input`). Replay:

`Pilot.replay(tape, *, name=None, presets=True, binary=None,
timeout=10.0)` (classmethod): runs `<binary> replay TAPE --name N
--step [--no-presets]`, paused at the start, and connects like `spawn`
(name collision → `bad-request`; early exit → `bad-request` "no
replay: …"; not up in `timeout` → `timeout`). `close()` kills it.

`pilot.tape -> Tape` (a new handle each access):

| method | RPC | semantics |
|---|---|---|
| `status()` | `tape.status` | `{t, end, records, next, paused, speed, done}` |
| `step(records=1)` | `tape.step {records}` | feed the next records, then pause |
| `seek(t)` | `tape.seek {t}` | run to tape time `t` (seconds) without waiting, then pause; past the end time passes with nothing fed; backwards replays from the start and the sprites are gone |
| `play(speed=None)` | `tape.play {speed?}` | go on; `speed` tape seconds per second, 0: no waiting |
| `pause()` | `tape.pause` | |
| `end` (prop) | `tape.status` | `status()["end"]` |

Tape time stands still while paused, and so do the driver's timers.

```python
with Pilot.replay("session.tape") as replay:
    replay.tape.seek(2.5)
    assert "TODO" in "\n".join(replay.text())
```

Tape format and the driver's player: [[tapes-hands]].

## Tests

- `python/ptyrc/tests/test_tools.py`: locators, clicks, grabbed keys,
  tapes.
- `python/ptyrc/tests/test_apps.py`: the app table, topics `apps` and
  `move`.
- Run: `uv run pytest python/ptyrc -k tools`.

## Divergences

None found between `plan/design.md` ("Tools") and the code.

## See also

- [[python-pilot]] — the `Pilot` these methods belong to
- [[python-ui-widgets]] — `ui.Keys` for grabbed input
- [[apps-table]] — `app.*` on the driver
- [[tapes-hands]] — recording and replaying
- [[input-keys-mouse]] — `input.send`, `input.click`, mouse modes
- [[hotkey-focus-grab]] — grabs and the ctrl+t hotkey
