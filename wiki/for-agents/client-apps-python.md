# Python client apps (`ptyrc_apps`)

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

`plugins/client-apps/python` is the distribution `ptyrc-apps`: 28 small
programs that connect to a session as ordinary clients ([[python-pilot]])
and draw on it — animations behind the text, games that play on the
screen read as a map, scenes and dashboards in widgets. They are the
historical "native" apps; each has a store twin under
`plugins/store-apps/NAME/` ([[store-apps]]). This page covers the
package, its CLI and catalog, the shared helper modules, every app in
one line, the `.pic` picture format, and how to add an app.

Sources: `plugins/client-apps/python/{README.md,pyproject.toml}`,
`plugins/client-apps/python/src/ptyrc_apps/` (`__init__`, `__main__`,
`_cli`, `_catalog`, `_widgets`, `_arcade`, `_bricks`, `_canvas`,
`_line`, `_mouser`, `_patterns`, `_probe`, `_gitprobe`, `_reef`,
`_sky`, `_strip`, the app modules, `pictures/`),
`plugins/client-apps/python/tests/`, `rust/ptyrc-cli/src/apps.rs`,
`rust/ptyrc-cli/src/manage/mod.rs`, `plan/design.md` (section "Python"),
`plan/sessions/22112026-01-migration/twins-removal.md`.

## Package

- Distribution `ptyrc-apps` 2.0.0, Python >= 3.13, depends on `ptyrc`
  only (stdlib otherwise), hatchling, `src/ptyrc_apps`. A uv workspace
  member ([[python-client#Packaging and rules]]).
- Entry point: `ptyrc-app = "ptyrc_apps.__main__:main"`.
- `ptyrc_apps.APPS` (`__init__.py`): ordered dict `name → one-line
  help`. The module of app `NAME` is `ptyrc_apps.NAME`; it must define
  `main(argv=None, ...) -> int`.
- Modules prefixed `_` are shared helpers; apps also import from each
  other (`snake.walls_of` in `bricks`, `flock`, `life`, `pond`,
  `shore`, `stars`; `stars.Grid`/`noise`/`runs`/`clear` in `flock`,
  `pond`, `shore`; `life.DOTS`; `monitor` helpers in `git`, `note`,
  `ask`; `marks.INKS` in `minimap`; `window.Era` in `train`; `timer`
  imports `clock` and `confetti`).

## Running an app

```
ptyrc-app NAME [OPTIONS]          # the entry point
python -m ptyrc_apps.NAME [OPTIONS]
ptyrc app NAME [OPTIONS]          # the Rust CLI, exec's ptyrc-app
ptyrc-app --catalog               # apps and options, JSON
ptyrc-app --declares NAME [ARGS]  # declares of app.start, JSON
```

`__main__.main(argv)`:

- no argument: usage to stdout, status 2; `-h`/`--help`: usage, 0.
- `--catalog`: `_catalog.dump()`, 0. `--declares NAME ARGS`:
  `json.dumps(_catalog.declares(NAME, ARGS))` (`null` for an unknown
  app), 0.
- unknown name: `ptyrc app: no app named NAME` and usage on stderr, 2.
- `-h` in the app's arguments: `COLUMNS` capped at 80 for argparse.
- else `importlib.import_module("ptyrc_apps.NAME").main(rest)`.

`ptyrc app NAME ARGS` (`rust/ptyrc-cli/src/apps.rs`, `apps::app`):

1. Session: `--session`, else, when an app is named, `PTYRC_SOCKET` is
   unset and several sessions are live, `session::auto` (the one typed
   in last).
2. Store app first: if `NAME` is an origin form (`ptyrc/NAME`) or no
   app of the native catalog (`ptyrc-app --catalog`) has that name, the
   store app runs ([[cli-store]]). Otherwise the Python app runs; a
   note on stderr names installed store apps it shadows.
3. Enrolment: `ptyrc-app --declares NAME ARGS` (child, short deadline);
   with an answer, `app.enrol {name, argv, declares}` on the session
   (the permission pop-up may show); the token returned is passed as
   `PTYRC_SOCKET` + `PTYRC_TOKEN`, `PTYRC_SESSION` removed, and
   `ptyrc-app` is `exec`ed (same pid). No answer, `--help`, no session,
   or an older driver (`unknown-method`, `bad-request`): started as
   before, with the whole session.
4. Else `exec ptyrc-app ARGS`, with `PTYRC_SESSION` set from
   `--session` and `PTYRC_SOCKET` removed.

`ptyrc-app` is found in `PATH`, then `.venv/bin` / `venv/bin` here or
above, then above the `ptyrc` executable; else status 127. See
[[cli-verbs-tools]], [[permissions]].

`ptyrc manage` lists, starts, stops, pauses, restarts and moves the
apps; its menu is built from `--catalog` ([[manage]]).

## Common options and lifecycle (`_cli`)

Every app's parser comes from `_cli.parser(prog, description,
frame="raw")`: `prog` is `ptyrc-app NAME`; options `-s/--session`
(default `$PTYRC_SESSION` through discovery) and `-f/--frame` (id or
name: `raw`, `active`, `largest`, `quietest`, `idle`; default per app).
Widget apps add `_widgets.options(out, border=, prefer=)`:
`--border` (preset), `--prefer` (`top-left` ... `bottom-right`, `any`),
`--front` (over the app's text). Many apps have `-a/--all` (every
optional feature) and `--seed`.

`_cli.parse(out, argv)`: `parse_intermixed_args` (options between
positionals: `marks ERROR -i WARN`), then `frame_arg` (`"3"` → 3).
`_catalog.parser_of` intercepts this call: an app's `main` must parse
through `_cli.parse` before connecting.

`_cli.run(app, args) -> int`: `Pilot(args.session)`; connect failure →
`ptyrc-app: ERROR` on stderr, 1. Runs `app(pilot, args)` inside `with
pilot`. `KeyboardInterrupt` → 0; `PtyrcError("gone")` (session ended)
→ 0; other `PtyrcError` → message, 1. Sprites belong to the connection:
nothing to clean up.

Apps run until interrupted or the session ends; there is no duration
option. Tests stop them with `main(argv, seconds=S)` (every app but
`ask` and `confetti`; `confetti.main(argv, rng=)` is stopped by a
stand-in clock raising `KeyboardInterrupt`). The only app that leaves
sprites behind is `confetti --one-shot` (`persist=True`).

## Shared modules

### `_cli`

| name | semantics |
|---|---|
| `parser`, `parse`, `run`, `frame_arg` | above |
| `pick(pilot, sel) -> Frame` | `pilot.frame(sel)`; a name with no pane (`no-frame`) falls back to `raw` |
| `ticks(period, seconds=None)` | generator: sleeps to the next tick (session time) and yields the measured step, capped at `4 * period`; stops after `seconds` |
| `hold(pilot, seconds=None)` | stay connected with nothing to send, until `exit` or `seconds` |
| `heir(frame, panes, scale=(1, 1)) -> Frame \| None` | the pane that replaced a gone `frame`: usable, kind `pane`, same `key`, overlapping at least half of the smaller of the two after scaling the old rect by the screen growth; the largest overlap |
| `movable(pilot) -> bool` | subscribe to `move` (the app can change frame live); False on a driver that refuses the topic (`bad-params`) |
| `follow(pilot, frame, sprite, seconds=None, beats=None, hover=False, bomb=False)` | stay connected on `frames` (snapshot) and `exit`, plus `move`; when `frame` goes inactive/away, `sprite.update(frame=heir.id)`; on `move`, to the frame named. `beats`: an iterator of waits, the app's own work between events (`snow` gusts). `hover`/`bomb`: a `Nozzle` |
| `Nozzle(pilot, frame, sprite, hover=True, bomb=False)` | relays the host pointer to an effect: a blank sprite the size of the view at `z` -1 under the effect catches `hover` / `mouse` events; `sprite.tune(hover=[x, y] \| None)`; a press then release → `tune(bomb=[x, y, ms])` or `[x, y, ms, dx, dy]` when released elsewhere. `place(frame)` follows a new frame or size |
| `on_screen(frame) -> bool` | `frame.refresh().usable`; `no-frame` → False |
| `in_sight()` | context manager swallowing `not-usable` (the frame left mid-step) |
| `is_word(word)` | the rules of `Frame.shape` words: 3–32 letters/digits, one cell wide, lower case the same length |
| `found(rows, words)` | `(x, y, text)` of word matches in a shape |
| `Sight(pilot, frame, cursor=False, *, words=(), text=False)` | a frame kept by events, see below |

`Sight` subscribes to `frames`, `text` (and `cursor`) with a snapshot.
`look() -> bool`, once per tick, drains events without blocking
(`event(timeout=0)`): `frames` replaces the frame info (stale when rect
or origin moved), `text` of this frame updates origin/rect and marks
stale, `cursor` is kept; other topics go to `others` for that look. If
the frame is not usable it asks `frame.get` (`on_screen`), returning
False while it stays unusable. When stale it reads `rows` once
(`Frame.shape(words)`, or `Frame.text()` with `text=True`) and sets
`changed`. `cursor`: frame cells (`pos` when the event names the frame,
else `to_frame`), None when hidden. `drawing()`: a context that turns
`not-usable` into "frame unusable" for the next look. A quiet screen
costs no read.

```python
sight = _cli.Sight(pilot, frame)
for dt in _cli.ticks(1 / 12, seconds):
    if not sight.look():
        continue                      # out of sight or settling
    if sight.changed:
        walls = walls_of(sight.rows, *frame.origin)
    with sight.drawing(), pilot.batch():
        step(dt)
```

### `_widgets`: Deck

`Deck(pilot, args=None)`: the widgets of an app. Subscribes to
`widgets`, `exit`, and `move` (`_cli.movable`). From `args` it takes
the shared show options `border`, `prefer`, `frame`, `layer` (`front`
with `--front`).

| member | semantics |
|---|---|
| `add(tag, sizes, render, **show) -> Widget` | `pilot.widget(tag, sizes, content=render, **shared, **show)`: every variant rendered once at declaration. `render(w, h)`: rows (strings or runs); the size is the key, one variant per size |
| `resize(widget, sizes)` | declare the tag again with other sizes |
| `move(frame)` | show every tag again on `frame` (topic `move`) |
| `draw(only=None, every=False)` | one batch: `set` the shown variant of each widget (or `only`); `every`: each variant, shown or not |
| `on_hover(widget, move, leave=None)` | `move(x, y)` for the host mouse over the inner box (border excluded), `leave()` when it goes or after `hover_timeout` (1.5 session s) without a move; redraw unless a handler returns False. First call subscribes to `hover` (refusal ignored) |
| `interact(widget, key, *, quiet=True, escape=None, close=None, paste=None, closed=None)` | the widget asks for the keyboard (`Widget.ask`); `key(name)` per key, `paste(text)` per paste while focused (decoded by `ui.Keys`); redraw unless False is returned, and on focus change. Close key: the widget leaves the deck (`drop`), then `closed()` |
| `drop(widget)` | forget it locally (driver not told) |
| `hover(data)`, `input(data)`, `take(data)`, `leave()` | per-topic handlers |
| `handle(event) -> bool` | dispatch `hover`, `move`, `input`, `widgets`; a widget whose variant, focus or asks changed is redrawn; moved only: not redrawn |
| `run(period=1.0, seconds=None, tick=None, align=False, every=False)` | loop until `exit`, the last widget closed, or `seconds`: every `period` (a number or a callable) call `tick()` then `draw(every=)`; `align`: on wall-clock multiples of the period (a clock); between draws wait on events and `handle` them |

Also exports `Keys` (re-export of `ptyrc.ui.Keys`), `options`, `FRONT`
(the `--front` help string, which `_catalog` uses to recognise a
widget app).

### Drawing and simulation helpers

| module | used by | API in brief |
|---|---|---|
| `_arcade` | `snake`, `life`, `_bricks` | particles as `Pilot.draw` kwargs: `spark(rng, colors, glyphs, speed, life, gravity)`, `burst(n, rng, colors, **kw)`, `debris(rng)`; `apple(golden)`, `foe()`, `beam(length, across, firing)`; `tally(length, best, hint)` score cells; `Board(pilot, frame).show(cells)`: one opaque score sprite, top right in view cells, `z` 5, sent on change; `Stage(pilot, frame, rng, effects)`: keeps foe/beam sprites in step with a game, `show(game)`, `play(event, *data)` |
| `_bricks` | `bricks` | sprite specs: `brick(kind, lives, color, dim)`, `racket`, `ball`, `faller`, `trail`, `capsule`, marks `pop`, `fade`, `again`, `lock`, `splash`, `label`, `shards`, `board`; `Stage` keeps them in step with the game (bricks drawn within a view's height of the view) |
| `_canvas` | `globe`, `window`, `train`, `cat`, `pace`, `_strip` | pure. Colours `(r, g, b)`: `mix(a, b, t)`, `xterm(c)` nearest of 256 (16–255; grey only for grey), `rgb(n)`, `hexa(c)`. `Braille(w, h)`: `2w × 4h` dots, `set`/`get`/`line`/`glyph`/`cells`/`rows`. `Half(w, h)`: `w × 2h` pixels via `▀`, `fill`/`set(alpha)`/`get`/`rect`/`disc`/`put(cx, cy, text, fg)`/`ink(braille, fg)`, `rows(deep=False)` → runs (256 colours, or `#rrggbb` with `deep`). `ansi(rows)`: SGR lines |
| `_sky` | `window`, `train`, `pond`, `_strip` | pure. `at(when, lat=47.0, cover=0.0) -> Sky`: `sun`, `moon` altitudes, `sun_x`/`moon_x`, `phase`, `lit`, `light`, `stars`, `season`, `colour(u, v)`, `shade(c, depth)`, `ambient`; `weather(day, seed, season)`; `phase_of(when)`, `season_of(day, lat)`; `SEASONS`, `WEATHERS`, `SYNODIC` |
| `_strip` | `window`, `train`, `shore`, `_mouser`, `_line` | pure landscapes on a `Half`: `Strip(seed, kind)` endless profile (`hills`, `mountains`, `plain`, `dunes`, `city`, `mesas`, `flat`); `Layer` at a depth with things (`tree`, `house`, `church`, `lighthouse`...); `heavens`, `clouds`, `paint` (returns `Mark`s: windows, chimneys), `stars`, `water`, `fog`, `rain`, `snow`, `lights`; `Pointer` (hover handlers `move`/`leave`, `at`, `since`, `trail`); `noise`, `wave` |
| `_line` | `train` | `land(line, seed, rows, rich) -> Land(hz, back, front, sea)` for `LINES = (plain, coast, alps, desert, city)` |
| `_mouser` | `window` | the sill cat: `idle(sill, t, light, prey)` pose as a function of time; `Cat.at(t, pointer, sill, light, prey)` steps a cat hunting the pointer (`DT` steps); `Pose`, `Shape`, `Sill`, `cells(pose, rows)` |
| `_reef` | `fishes`, `cat` | decorations standing on text (`DECOR`, `stand`, `Reef.survey`), bubbles (one request each with a `motion`), events (`Events`: crossers, sunk objects, hook); `Reef` remembers populated rows; `mirror`, `pad`, `paint` |
| `_patterns` | `life` | Life patterns by kind (`STILL`, `OSCILLATOR`, `SHIP`, `SEED`, `GUN`, `PUFFER`, `FILLER`), RLE bodies named as on LifeWiki: `LIBRARY[name].art`, `of(*kinds)`, `decode(rle)`, `turn(art, k)`, `heading(move, k)`; properties checked in `tests/test_life.py` |
| `_probe` | `monitor` | Linux readers, each a pure parser plus a thin reader; unreadable files give nothing. `/proc/stat`, `meminfo`, `loadavg`, `uptime`, `net/dev`, `<pid>/stat` → `GlanceReader().read()` (two samples, `settle` 0.25 s); utmp or `/run/systemd/sessions` → `read_logins()`; `/proc/net/tcp*` → `read_listeners()` (TCP open to the outside); mounts + `statvfs` → `read_disks()` |
| `_gitprobe` | `git` | read-only git: `read(path, now=None, git=None) -> Repo \| None`; commands only from `COMMANDS` (`rev-parse`, `status`, `diff-files`, `diff-index`, `log`, `stash list`, `for-each-ref`, `worktree list`) with `GIT_OPTIONAL_LOCKS=0` (no index refresh; `git diff` deliberately unused); pure `parse_*` per command; `Watch(gitdir, common)` detects changes by mtimes; `child_cwd(pid)` via `/proc/PID/cwd`; `locate`, `progress` |

## Catalog (`_catalog`)

`ptyrc-app --catalog` prints `{"apps": [describe(name) for name in
APPS]}`. `describe(name)`:

```
{"name", "help": APPS[name],
 "options": [{"flags", "kind": flag|value|choice|count, "metavar",
              "choices", "default" (JSON scalar or null), "help"}],
 "positionals": [{"name", "nargs", "help"}],
 "random": [[args...], ...],      # RANDOM, default [[]]
 "widgets": bool,                 # _widgets.options on the parser itself
 "reads": Reads.wire(), "asks": Asks.wire()}
```

`-h` and `-s` are hidden; suppressed options are skipped. The parser is
obtained by `parser_of(name)`: it swaps `_cli.parse` for a function that
raises with the parser and runs `main([])`, so nothing connects.

Tables:

- `RANDOM`: argument lists `random app` draws from; `()` = never drawn
  (`ask`, `marks`, `note`). Absent: drawn bare.
- `DEGREES = ("none", "layout", "shape", "words", "text")`: what an app
  reads of the screen, least first; `RUNGS` maps a degree to the
  permissions declared (`words` → `shape`, `words`).
- `READS[name] = Reads(degree, words=(), options={flag: degree},
  user_words=(flag,), why)`: per-app degree, its fixed words, options
  that change the degree, options whose value is a user word (a value
  that is not a `Frame.shape` word raises the degree to `text`).
  Absent: `none`.
- `PERMISSIONS`: names beyond reading, as the driver's
  `grants::Permission` ([[permissions]], [[rules]]): `front-widget`,
  `front`, `screen-wide`, `keys-arrows`, `keys-grab`, `keys-read`,
  `keys-send`, `pointer`, `clicks`, `clicks-grab`, `clock`, `storage`,
  `files`, `files-write`, `probe-git`, `probe-system`, `limit-memory`,
  `limit-time`.
- `ASKS[name] = Asks(always={perm: reason}, options={flag: {perm:
  reason}})`.
- `WHOLE`: apps started with no declaration (empty).

`declares(name, args)`: `None` for an unknown app or one in `WHOLE`;
else `{"permissions": {name: reason}, "words": [...]}`: the read rungs
of the degree the arguments reach (`reads_of`, via `given`, which
parses `args` with the app's parser), plus `ASKS.always`, plus the
`ASKS.options` of the options given. This is what `ptyrc app` sends in
`app.enrol` and `Pilot.app_start(declares=)` accepts.

## The apps

Default frame from `_cli.parser(frame=)`; `marks` uses `all` (every
pane, else `raw`). "Mechanism": `D` a `_widgets.Deck`, `S` a
`_cli.Sight` with `_cli.ticks`, `E` a native effect via
`pilot.effect` + `_cli.follow`, `-` its own loop.

| app | frame | mech. | what it does |
|---|---|---|---|
| `ask` | raw | `ui.ask` | a question in a widget from a shell: `ask Q OPT...` a `Choice` (`-m` multi, `-o` other), no option a `Line`, `-t` a `Text`; `--default`, `--title`, `--timeout`, `--json`. Answer on stdout, 0; dismissed/timed out/session ended 1; no session or error 3 |
| `bricks` | largest | S | a brick breaker that plays alone; glyphs of the view are walls; deterministic per `--seed`; `--grab` steers with the arrows |
| `cat` | largest | - | cats on ledges of text, driven by `idle`, `cursor`, `screen`, `frames` events with no tick; words `food`, `fish`, `toy`; `--hunt` the pointer |
| `clock` | raw | D | one tag `clock`, 9 faces 5×1 to 41×8 (`--no-seconds`, `--big`, `--tz`, `--utc`); every face drawn each second (`every=True`, `align=True`); `--print` without a driver |
| `confetti` | raw | - | pops (3×3 finite animations) on cold heat cells, a round every 3 s; `--bursts N` (≤ 10), `--fancy` (native `confetti` effect), `--random`, `--fireworks`, `--sparkle`, `-a`; `--one-shot` persists and exits |
| `fire` | raw | D | a fire from candle (3×3) to hearth (45×13), pure `scene(t, w, h, look, poke)`; hover pokes it |
| `fishes` | largest | S | 8 fishes behind the text, flee the cursor, half shy (hide behind text); `-d`/`-b`/`-r` reef via `_reef`; `--tank`: in a widget instead (D) |
| `flock` | largest | S | starlings before a sunset, braille; sky, sun+birds, land: three sprites |
| `flower` | largest | S | flowers next to matches of `--word` (default `flower`), the word bolded with a tint; `-a` any words |
| `gallery` | raw | D | framed `.pic` pictures, one at a time (`--every`), border `painting`; `-m` animate, `-l` author, `-o` eyes follow pointer, `-w` three at once; `--file`, `--dir`, `--candidates`, `--print`, `--colour` |
| `git` | raw | D | a repository in widgets (`head`, `status`, `log`, `branches`, `stash`, `worktrees`, `pulse`; `--merged` one tag), read only via `_gitprobe`; `--repo`, else the wrapped program's cwd |
| `globe` | raw | D | a snow globe, border `none`, four domes; `-k` shaken now and then, hover shakes it |
| `life` | largest | S | Conway's life in braille (2×4 world cells per terminal cell), a torus; nothing lives on text; patterns from `_patterns`; `-c` ages, `-t` traces |
| `marks` | all | - | highlighter: one front `tint` per match of each `PATTERN` (`-e` regex, `-i`), on remembered rows too (`find(known=True)`), ≤ 400; a counts display (`--no-hud`) |
| `minimap` | largest | D | the frame's remembered text in braille, the view marked; `--demo` scrolls the program |
| `monitor` | raw | D | widgets `glance`, `connected`, `listening`, `disks` from `/proc` and utmp (`--monitor`, `--every`) |
| `note` | raw | D | a file (default `TODO.md`) as a sticky note, re-read on mtime change; `-i` interactive: tick, add, edit, delete, move items, written back by rename |
| `pace` | raw | D | keys per minute from `input`, words typed most; `-g` graph; `--save FILE` |
| `pond` | largest | S | still water from above, braille; drops, rings breaking on words, koi (`-k`), moon (`-m`) |
| `rain` | raw | E | native `rain` effect behind the text, splashes on lines; `--rate`, `-t` floor only |
| `sand` | idle | E | `wait_idle` on a pane, then native `sand` effect; `--cursor`, `--hover` (Nozzle), `--bomb` (clicks blow the pile), `--now` |
| `shore` | largest | S | a beach from above: waves, lace, a tide; braille |
| `snake` | largest | S | a snake that plays alone between words (BFS on free cells); `-e` particles and score (`_arcade`), `-x` foes, `--grab` |
| `snow` | raw | E | native `snow` effect; `--cover` lies on text, `--max-depth`, `--hover`, `--wind` gusts via `Sprite.tune`, `-a` |
| `stars` | largest | S | night sky, a moon of tonight's phase crossing it, grass in a breeze |
| `timer` | raw | D | countdown / pomodoro / hourglass: `timer 25m`, `--until HH:MM`, `--pomodoro 25/5 --rounds N`; `--modal` at the end |
| `train` | raw | D | the land passing a train window (`_line`, `_strip`, `_sky`), 10×3 to 48×11 |
| `window` | raw | D | a house window on a landscape, day and night (`_strip`, `_sky`, `_mouser` cat on the sill) |

The one-line helps are `APPS` in `__init__.py`; full behaviour is in
each module's docstring and in `plan/design.md` (the apps table of
section "Python"). Read `confetti.py`, `clock.py`, `rain.py` first,
then `monitor.py`/`git.py` for widgets, `window.py`/`fire.py` for a
scene in a widget, `snake.py`/`life.py` for `Sight`, `cat.py`/`marks.py`
for event-driven apps.

### Three shapes of app

```python
# rain.py: an effect the driver plays; the app only stays connected.
def app(pilot, args, seconds=None):
    frame = _cli.pick(pilot, args.frame)
    sprite = pilot.effect("rain", {"rate": args.rate}, frame=frame.id, layer="back")
    _cli.follow(pilot, frame, sprite, seconds)

# clock.py: a deck of widget variants rendered by a pure function.
def app(pilot, args, seconds):
    faces = ladder(not args.no_seconds, args.big)     # {(w, h): draw}
    deck = _widgets.Deck(pilot, args)
    deck.add("clock", list(faces), lambda w, h: faces[w, h](datetime.now(args.tz), w, h))
    deck.run(period=1.0, seconds=seconds, align=True, every=True)

# a game on a tick: Sight + ticks + batch (snake, life, stars...).
```

`confetti.py` has its own loop: a heap of timed actions, `Frame.heat_classes`
read once per shot, finite animations (`frames=`, `loop=False`) the
driver plays and removes.

## `.pic` picture format (`gallery`)

A UTF-8 text file `pictures/NAME.pic`; the parser is
`gallery.parse(text, source)` (`load(path)` for a file); errors are
`PictureError("source:line: what")`.

```
# SPDX-License-Identifier: GPL-3.0-or-later
name: Banana, incognito
author: agent
kind: silly
ink: y=226 b=94 K=16/226
== 13x4
          ▗▖
 ▙▖     ▗▟█▘
 ▜██■━■███▛
  ▀▜████▛▀
::
          bb
 yy     yyyy
 yyyKKKyyyy
  yyyyyyyy
```

- Header, up to the first size line: `key: value`; `#` a comment
  (header only).
  - `name` (required); `author` (default `anonymous`);
  - `kind`: one of `KINDS = (portrait, landscape, still, animal,
    abstract, silly)`, default `abstract`;
  - `period`: seconds per frame (2); `hold`: periods each frame stays,
    one number per frame (1 each);
  - `eyes`: 3 glyphs (left, ahead, right) or 5 (plus up, down);
  - `ink`: space-separated `K=FG`, `K=FG/BG`, `K=/BG`, colours 0–255,
    a trailing `!` for bold; several `ink` lines add up.
- `== WxH`: a size, the inner box of one widget variant; a duplicate
  size is an error. Its frames follow, separated by a `++` line. A
  frame: at most H rows of at most W glyphs, each one cell wide (short
  or missing rows are blank); then `::` and as many rows of ink keys
  (space or `.`: no ink). A frame without `::` takes the previous
  frame's ink. Every size has the same number of frames.
- A cell inked `@` is an eye: under the pointer it shows the `eyes`
  glyph towards it (a cell counted twice as high as wide).
- Shipped limits (`tests/test_gallery.py::test_picture`): file starts
  with the SPDX line; at most 6 frames; `period >= 0.2`; each size
  `3 ≤ W ≤ 40`, `1 ≤ H ≤ 14`; every row exactly fills its size when
  rendered; names unique; every kind present in the collection.

Collection: `gallery.HERE = ptyrc_apps/pictures/`. `pictures/SHIPPED`
(`gallery.SHIP`): stems hung, one per line, best first, `#` comments;
`shipped()` returns None when absent (then every file hangs).
`collection(kinds, files, dirs, candidates)`: `--file`/`--dir` replace
the collection; otherwise the files listed in `SHIPPED` in its order,
or every `*.pic` with `--candidates`; filtered by `--kind`. A picture
not in `SHIPPED` is a candidate only.

Check a new picture without a driver:
`ptyrc-app gallery --file NAME.pic --print --colour -m` (every size and
frame, or the failing line). Original drawings only, under the
project's licence.

## Adding an app

1. `src/ptyrc_apps/NAME.py`: SPDX header, a docstring with usage lines
   and what it shows, `from __future__ import annotations`, sorted
   `__all__` including `main`.
2. `main(argv=None, *, seconds=None) -> int`: build the parser with
   `_cli.parser(NAME, DESCRIPTION, frame=DEFAULT)` (+
   `_widgets.options(out, border=...)` for a widget app), parse with
   `_cli.parse(out, argv)` before anything connects, then
   `return _cli.run(lambda pilot, a: app(pilot, a, seconds), args)`.
   `if __name__ == "__main__": raise SystemExit(main())`.
3. `app(pilot, args, seconds)`: pass `seconds` to `ticks`, `follow`,
   `hold` or `Deck.run` so tests can stop it. Treat `not-usable`
   (`Sight.drawing`, `_cli.in_sight`) and let `gone` propagate.
4. Register in `APPS` (`__init__.py`), name → one-line help. Update
   the `pyproject.toml` description if you keep it in sync.
5. Catalog: `_catalog.READS` if it reads the screen (degree, words,
   `why`), `_catalog.ASKS` for any other permission, `RANDOM` if
   `random app` must not draw it bare.
6. Tests in `tests/test_NAME.py`: pure parts without a driver
   (render functions at every size), then one run against a headless
   driver with `main([... "-s", session.session], seconds=S)`.
   `tests/test_reads.py` runs every app (with `RANDOM` arguments, or
   `EXTRA[name]`) and checks requests, files, programs and wall-clock
   use against `READS`/`ASKS`; add `EXTRA`/`OPTIONS` entries for
   options that need arguments. `tests/test_catalog.py` checks the
   catalog shape.
7. Store twin: `tests/test_store_twins.py` requires
   `plugins/store-apps/NAME/ptyrc-app.toml` for every name in `APPS`
   (the store tree set minus `APPS` must be exactly `{"tank"}`). A new
   Python app therefore needs a store twin ([[store-apps]],
   [[writing-an-app]]).
8. README row (`plugins/client-apps/python/README.md`).

## Relation to the store apps

Every app here has a twin under `plugins/store-apps/NAME/` (JS or Rust
store app, origin `ptyrc/NAME`, tier `shipped`); `fishes --tank` is the
separate store app `tank`. `ptyrc app NAME` runs the Python app while
it exists in the native catalog; `ptyrc app ptyrc/NAME` runs the twin;
when both exist, the CLI prints a note naming the shadowed store app.
Several twins reproduce the Python output exactly (e.g. `train` checks
hashes of scenes made by
`plan/sessions/22112026-01-migration/decks-train/twin.py`). The planned
removal of the Python twins is inventoried in
`plan/sessions/22112026-01-migration/twins-removal.md` (not done).
See [[store-apps]], [[gallery]].

## Tests

`uv run pytest plugins/client-apps/python` (one file:
`uv run pytest plugins/client-apps/python/tests/test_clock.py`). Do not
run on a loaded shared machine.

- `conftest.py`: `PTYRC_CLOCK_RATE=5` before importing `ptyrc`; marker
  `realtime` (rate 1 for that test, `clock.set_rate`); builds
  `target/debug/ptyrc` if missing; private runtime and config dirs;
  a headless `sh` session fixture and one on a host that takes a mouse
  (a real pty).
- Per app: `test_<app>.py` for most apps (pure rendering at every size,
  then a run on a driver). Shared: `test_apps.py` (each app draws and
  cleans up: `pilot.sprites() == []` and host equals text after),
  `test_catalog.py`, `test_reads.py`, `test_move.py` (topic `move`),
  `test_hover.py`, `test_interact.py`, `test_nozzle.py`,
  `test_store_twins.py`, helper tests `test_canvas.py`, `test_sky.py`,
  `test_strip.py`, `test_line.py`, `test_mouser.py`, `test_reef.py`,
  `test_bricks_look.py`.

## Divergences

- `plan/design.md` gives `snow` the default frame `largest`;
  `snow.py` uses `_cli.parser(...)` without `frame=`, so `raw`.
- `plan/design.md` says every app runs until interrupted, tests
  passing `main(argv, seconds=...)`; `ask` and `confetti` take no
  `seconds` (`confetti.main(argv, rng=None)`; `ask` ends with its
  answer).
- `pyproject.toml`'s description lists 25 apps; `APPS` has 28
  (`monitor`, `minimap`, `ask` are missing from it).
- `plan/design.md`'s `Deck.interact` signature omits `close` and
  `closed`, which the code has.

## See also

- [[python-pilot]] — the API the apps are written on
- [[python-ui-widgets]] — `Pilot.widget`, `ui` models used by `ask`, `note -i`
- [[store-apps]] — the store twins of these apps
- [[cli-verbs-tools]] — `ptyrc app`, `ptyrc python` launchers
- [[manage]] — the menu built from `--catalog`
- [[permissions]] — degrees and permissions declared by `--declares`
- [[draw-ext]] — the native effects `rain`, `sand`, `snow`, `confetti`
- [[gallery]] — the shipped apps as a user sees them
