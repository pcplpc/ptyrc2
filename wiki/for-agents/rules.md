# ptyrc-rules: permissions, lowering, nozzle, surface

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

The rules applied to a store app's requests, in one copy shared by the
driver (`ptyrc-server`) and the headless runner (`ptyrc-box`): what
each permission opens (`grants`), how an answer is cut to the degree
held (`lower`), how the pointer is told to an effect (`nozzle`), and
where a store app's draws land (`surface`). Pure: no I/O, no clock
(time is an argument), no state beyond values the caller keeps.

Sources: `rust/ptyrc-rules/src/lib.rs`, `grants.rs`, `lower.rs`,
`nozzle.rs`, `surface.rs`, `rust/ptyrc-rules/README.md`,
`rust/ptyrc-rules/Cargo.toml`

Dependencies: `ptyrc-core` (`FrameId`, `RAW`), `ptyrc-proto`
(`ErrorCode`, `RpcError`), `ptyrc-vt` (`char_width`), `serde_json`.
Users: `ptyrc-server/src/grants.rs`, `lower.rs`, `rpc.rs`,
`driver/own.rs`, `driver/nozzle.rs` ([[permissions]],
[[server-hosted-apps]]); `ptyrc-box/src/grants.rs`, `nozzle.rs`,
`headless.rs`, `manifest.rs` ([[box-headless]]). Each side keeps its
own error wording, identities and plumbing.

## `grants`: permissions and the check

### `Degree`

What an app learns of the screen, ordered: `None < Layout < Shape <
Words < Text`. `Degree::name()`: `none`, `layout`, `shape`, `words`,
`text`.

### `Permission`

A yes/no the user grants (in `permissions.toml` or at the pop-up).
Names are plain strings; `Permission::parse(name)` is an exact match,
`name()` the inverse, `ALL` the list. There is no grammar beyond
that.

| permission | meaning (gate where it appears) |
|---|---|
| `layout`, `shape`, `words`, `text` | degrees of the screen (`Permission::degree()`) |
| `front-widget` | widgets in front of the text |
| `front` | sprites (and widgets) in front |
| `screen-wide` | draw outside the app's frame (`surface`) |
| `keys-arrows` | `input.grab` of named non-text keys only |
| `keys-grab` | `input.grab` of any keys; a modal `widget.show` |
| `keys-read` | topic `input` |
| `keys-send` | `input.send` of moves only |
| `pointer`, `clicks` | pointer events beyond its own things (driver side) |
| `clicks-grab` | take clicks from the program (nozzle `bomb`) |
| `clock` | `clock.*` (else lowered) |
| `storage` | `storage.*` |
| `files` | the files named (declared; the handle is the check) |
| `files-write` | `file.write` |
| `probe-git`, `probe-system` | `probe.*` (else lowered) |
| `limit-memory`, `limit-time` | raised `[limits]` ([[box-profile-assets#Manifest view|box-profile-assets]]) |

### `Hand`

What the user gave at the start: `words: Vec<String>` (held at any
degree) and `patterns: Vec<(String, bool regex)>` (`screen.find`,
`screen.wait` of exactly one answered as under `text`).

### `Grants`

- `Grants::whole()`: the whole session (a connection without a token,
  the user's): everything, closed methods included, `degree() = Text`,
  `cut() = None`.
- `Grants::of(held)`: these plus the default profile. Public fields
  `words` (declared words of `words`), `hand`.
- `holds(p)`, `degree()` (highest degree held, `None` if none),
  `cut()` (the degree answers are cut to; `None` when whole or at
  `Text`), `narrowed()` (not whole: it sees its own alone).

### `ladder(declared, &mut held)`

A degree is held only with every declared degree below it: the lowest
declared degree not held removes every held degree at or above it.
Example: declared `shape, words, text`, `words` denied → `Shape`;
declared `shape, text`, `shape` denied → `None`; declared `text` alone
→ `Text` (undeclared degrees below do not count).

### `Gate`, `Verdict`, `Why`

| `Gate` | meaning | `judge` verdict when not held |
|---|---|---|
| `Open` | the default profile | `Allow` |
| `Read(d)` | an answer of degree `d` | `Lower(degree held)` |
| `Needs(p)` | an act with no lesser form; a topic: no event without it | `Denied(Lacks(p))` |
| `Lowered(p)` | answered without it in a lesser form, `"degree": "none"` | `Lower(Degree::None)` |
| `Never` | closed to apps whatever they hold | `Denied(Never)` |

`Verdict`: `Allow`, `Lower(Degree)`, `Denied(Why)`. `Why`: `Lacks(p)`,
`Never`, `Unlisted` (not in the table), `Gone` (the app left the
driver's table; driver side).

- `judge(grants, gate: Option<Gate>)`: whole → `Allow`; `None` gate →
  `Denied(Unlisted)`; else the table above (`Read(d)` with
  `degree() >= d` → `Allow`; `Needs`/`Lowered` held → `Allow`).
- `check(grants, method, params) = judge(grants, gate(method, params))`.
  Every request of a connection that presented a token goes through
  it.
- `check_topic(grants, topic)`: `TOPICS` lookup; `Denied(Lacks)`
  becomes `Lower(degree)` (subscribed, silent); `Never` and unlisted
  stay denied.

### `METHODS` (every method of the protocol)

A method not listed is closed to apps (`Unlisted`).

| gate | methods |
|---|---|
| `Open` | `auth`, `batch`, `subscribe`, `input.release`, `draw.put`, `draw.update`, `draw.remove`, `draw.clear`, `draw.list`, `draw.ext`, `draw.exts`, `widget.declare`, `widget.show`, `widget.set`, `widget.hide`, `widget.ask`, `widget.release`, `widget.list`, `widget.borders`, `app.list`, `app.result`, `file.stat`, `file.read`, `file.list` |
| `Read(Text)` | `session.info`, `screen.text`, `screen.cells`, `screen.find`, `screen.wait`, `frame.text` |
| `Read(Shape)` | `screen.shape`, `screen.cursor`, `frame.heat`, `frame.idle` |
| `Read(Layout)` | `frame.list`, `frame.get`, `frame.at` |
| `Needs(KeysSend)` | `input.send` |
| `Needs(KeysGrab)` | `input.grab` |
| `Needs(Storage)` | `storage.get`, `storage.set`, `storage.remove`, `storage.list` |
| `Needs(FilesWrite)` | `file.write` |
| `Lowered(Clock)` | `clock.now`, `clock.zone` |
| `Lowered(ProbeGit)` | `probe.git` |
| `Lowered(ProbeSystem)` | `probe.system` |
| `Never` | `session.resize`, `session.colors`, `session.handoff`, `input.click`, `tape.status`, `tape.step`, `tape.seek`, `tape.play`, `tape.pause`, `tape.quit`, `layer.define`, `layer.list`, `widget.focus`, `widget.blur`, `app.start`, `app.enrol`, `app.stop`, `app.pause`, `app.resume`, `app.restart`, `app.forget`, `app.move`, `app.permissions`, `debug.overlay`, `debug.dump` |

`asset.*` is not in `METHODS`: the box answers it itself
(`ptyrc_box::grants::gate` returns `Open` for any `asset.` method).

### `gate(method, params)`: refinements by params

| method | condition | gate |
|---|---|---|
| `screen.shape` | `words` a non-empty array | `Read(Words)` |
| `screen.wait` | no `pattern` | `Read(Shape)` |
| `input.send` | not moves only | `Never` |
| `input.grab` | `keys` non-empty, all not-text keys | `Needs(KeysArrows)` |
| `input.grab` | otherwise | `Needs(KeysGrab)` |
| `widget.show` | `modal: true` | `Needs(KeysGrab)` |

- Moves only (`moves_only`): params have `keys` (non-empty, each in
  `MOVES`: `up down left right home end pageup pagedown`), `host` null
  or false, every other member null.
- Not-text keys (`NOT_TEXT`): `up down left right home end pageup
  pagedown insert delete` and `f1`..`f12`.

### `TOPICS`

| gate | topics |
|---|---|
| `Read(Shape)` | `screen`, `cursor`, `text`, `idle`, `colors` |
| `Read(Layout)` | `frames` |
| `Needs(KeysRead)` | `input` (every key; its focused widget's and its grab's keys come without the topic) |
| `Open` | `draw`, `mouse`, `hover` (on its own things; elsewhere `pointer`, `clicks`, driver side), `size`, `widgets`, `move`, `exit` |
| `Never` | `apps` |

## `lower`: answers cut to a degree

For an app below `text`. Answers are built from known members, never
by removing from the whole: a member added to an engine answer later
is not told by default.

### `Plan`, `Cut`

`plan(method, params, degree, held_words, hand, surface) -> Plan`:

- `Plan::Pass`: as asked.
- `Plan::Ask(method, params, Cut)`: ask the engine this, then
  `Cut::apply(answer, degree)`.
- `Plan::Answer(value)`: answered here (the caller adds `degree`).

`degree >= Text`: always `Pass`. `surface`: the frame read below
`layout` (`Surface::read`). Below `layout` there is one frame: any
`frame` named is replaced by `surface` (omitted when `RAW`). From
`layout`, a named `frame` is kept.

Words: `found` = declared words (from `words`) plus the user's words
(any degree); `shown` = `found` from `shape`, else none.

| request | condition | plan |
|---|---|---|
| `screen.find`, `screen.wait` | `pattern` equals a user pattern (same `regex`) | `Ask` same method, frame forced below `layout`, `Cut::Mark` |
| `screen.text` | | `Ask screen.shape {frame, rect, words: shown}`, `Lines {blank: !shape}` |
| `screen.cells` | | `Ask screen.shape {...}`, `Runs {blank: !shape}` |
| `screen.shape` | at `shape`+, every asked word held, and (no words or at `words`+) | `Pass` |
| `screen.shape` | otherwise | `Ask screen.shape` with the held words kept, `Lines {blank: !shape}` |
| `frame.text` | below `shape` | `Answer {"lines": [], "y0": 0}` |
| `frame.text` | `shape`+ | `Ask frame.text {frame, y0, y1}`, `Mask(shown)` |
| `screen.cursor` | below `shape` | `Answer {x:0, y:0, visible:false, frame:null, pos:null}` (+ `trail: []` if asked) |
| `frame.heat` | below `shape` | `Ask frame.heat {frame}`, `Cold` |
| `frame.idle` | below `shape` | `Answer {score:1.0, idle:true, free:1.0}` |
| `screen.find` | pattern a found word (literal, alphanumeric) | `Ask screen.find {pattern: \bWORD\b, regex, ignore_case, frame, known}`, `Mark` |
| `screen.find` | otherwise | `Answer {"matches": []}` |
| `screen.wait` | with `pattern`, a found word | `Ask screen.wait {...word query, frame, gone, timeout_ms}`, `Mark` |
| `screen.wait` | with `pattern`, not a word held | `Answer {"matched": gone, "match": null}` |
| `screen.wait` | no `pattern`, below `shape` | `Answer {matched: true, match: null}` (+ `frame: RAW`, `idle: still` if `idle`) |
| `frame.list` | below `layout` | `Ask frame.get {frame}`, `Surface` |
| `frame.list` | `layout`+ | `Ask frame.list {}`, `Frames` |
| `frame.get` | | `Ask frame.get {frame}`, `Frame` |
| `frame.at` | below `layout` | `Answer {"frame": RAW, "pos": [x, y]}` (pos only for unsigned x, y) |
| `session.info` | | `Ask session.info {}`, `Info` |
| anything else | | `Pass` |

`Cut::apply(answer, degree)` (every result also gets `"degree":
NAME`):

| cut | result |
|---|---|
| `Mark` | the answer whole |
| `Lines {blank}` | `size`, `rect`, `lines` (each `""` when blank) |
| `Runs {blank}` | `size`, `rect`, `rows`: per line `[]` or `[{"t": line}]` (no style) |
| `Mask(words)` | `y0`, `lines` through `mask()` |
| `Cold` | `rows`: each row as `9`s, `classes`: each as `.`, same lengths |
| `Frame` | `{"frame": frame_info(...)}` |
| `Frames` | `frames` (each `frame_info`), `layout` |
| `Surface` | `{"frames": [frame_info(frame)], "layout": 0}` |
| `Info` | `protocol`, `server`, `size`, `headless`; `host_colors` from `shape` |

### Helpers

- `mask(line, words)`: a blank is a space; ink `#` (a wide glyph
  `##`, zero-width dropped); a whole alphanumeric word of `words`
  (case ignored, all narrow) kept as is; trailing spaces cut.
- `holds(words, word)`: membership, case ignored.
- `frame_info(info, degree)`: `key`, `support` set to null when
  present; below `shape`: `idle: 1.0`, `is_idle: true`, `origin: [0,
  0]` if present, `extent: [0, rows-1]`.
- `on_surface(answer, at)`: below `layout`, an answer read on the
  surface whose view is at screen `at` told as frame 0 at the top
  left: frame infos `id` 0 and `rect` shifted; matches `frame` 0 and
  `screen` shifted; sprites' `screen` shifted; `rect`; a screen cell
  `x`, `y` shifted, its `frame` 0, `pos = [x, y]`.
- `own_widget(info)`: `rect` at 0,0 (surface `widget` below `layout`).
- `on_widget(report, corner)`: pointer report in a widget's cells (`x`,
  `y` minus the corner, may be negative; `pos`; `frame` 0).
- `in_widget(report, own, placed)`: picks the widget corner (the
  report's own sprite's widget, else the first placed); false when
  none placed.
- `in_view(params, origin)`: below `shape`, a request's `anchor.at` in
  frame cells: non-negative → `space: "view"`; negative → shifted by
  `origin`, `space: "frame"`. Other spaces untouched.
- `unscrolled(answer, origin_of)`: below `shape`, `pos` and match
  `x`, `y` minus their frame's origin.
- `event(topic, data, degree)`: `frames` below `text`: each info cut,
  marked with `degree`. Other topics unchanged.
- `hello(hello, degree)`: below `text`, `Cut::Info`.
- `scrub(error)` / `scrubbed(code)`: drop the hint of `no-frame`,
  `no-sprite` errors (it would list frames or sprites).
- `composes_own(method)`: `screen.text`, `screen.cells` — with
  `sprites: true`, an app that sees its own composes its own sprites
  alone.
- `landing(item, cut, surface) -> Option<Degree>`: an own sprite in
  `draw.list`: the degree its anchor needs (literal `text` among
  declared words: `Words`; among the user's: `Shape`; other text or
  regex: `Text`; `cursor`/`auto`: `Shape`; else `None`). Below it:
  `screen` null, `visible` false, `covered` 0.0, and that degree
  returned. With a surface: `frame` 0 below `layout`, `NOWHERE`
  replaced by the surface frame.
- `NOWHERE = FrameId::MAX`: the frame of a sprite shown nowhere.

## `nozzle`: the pointer told to an effect

Not rate limiting: the mechanism by which an effect sprite (e.g.
`sand`) learns the pointer, without the app being told anything.

- `take_flags(method, params) -> Option<Flags>`: on `draw.put`,
  `draw.update`, removes boolean `pointer` and `bomb` from
  `effect.params` (non-boolean values are left); returns `(effect
  name, pointer, bomb)` when either was present.
- `Nozzles<C>` (`C`: the owner type; the driver uses a connection,
  the box `()`), keyed by sprite:
  - `note(owner, sprite, flags)`: a flag not given keeps its old
    value; both off: forgotten.
  - `forget(sprite)` (a tune refused: sprite gone), `forget_owner`.
  - `wants() -> (pointer, clicks)`.
  - `hover(x, y, canvas_at)`: for each `pointer` effect, the canvas
    cell under the screen cell (`CanvasAt = &dyn Fn(sprite, x, y) ->
    Option<[i64; 2]>`); when changed, queue `{"name", "params":
    {"hover": [cx, cy] | null}}`.
  - `click(Click::{Press, Drag, Release}, here, now, canvas_at,
    takes) -> bool`: a press on a `bomb` effect's canvas starts a
    hold (`taken` when `takes(owner)`, i.e. `clicks-grab`); a release
    queues `{"bomb": [cx, cy, ms]}` or `[cx, cy, ms, dx, dy]` when
    released elsewhere (screen cells moved). Returns whether the
    report is taken from the program.
  - `take_feed()`: queued `(owner, sprite, tune)`; the caller sends
    each as a `draw.update` effect tune.
- Constant: `MAX_HOLD = 60_000` ms (longest press told).

## `surface`: where a store app draws

`[app] surface` of the manifest ([[app-manifest]]) on the frame the app
started on. A draw is clipped, never refused, nothing told.

- `Surface::Widget(frame)`: its widgets alone, on that frame; a bare
  sprite is shown nowhere. `Frame(frame)`: clipped to that frame.
  `Screen(frame)`: anywhere with `screen-wide`, else as `Frame`.
- `Surface::parse("widget" | "frame" | "screen", frame)`; `frame()`
  (`None` for `Widget`); `read(screen_wide)`: the frame its reads are
  of below `layout`: `Frame(f)` → `f`; `Screen(f)` without
  `screen-wide` → `f`; else `RAW`.
- `clip(surface, screen_wide, layout, method, params) ->
  Option<FrameId>` (`None`: as named):

  | request | `Widget(f)` | `Frame(f)` | `Screen(f)` |
  |---|---|---|---|
  | `draw.put`; `draw.ext` without `id`; `draw.update`/`draw.ext` naming a `frame` | `NOWHERE` | `f` | `None` with `screen-wide`, else `f` |
  | `widget.show` | `None` with `layout` and a `frame` named, else `f` | `f` | as left |
  | anything else (an update not naming a frame, `draw.list`, ...) | `None` | `None` | `None` |

## Tests

Unit tests in each source file (`#[cfg(test)]`): the ladder, gates,
plans and cuts, masks, landing, nozzle hover/click, surface clipping.
`ptyrc-box/tests/protocol.rs` holds `sdk/template/PROTOCOL.md` to
`METHODS` and `TOPICS`. Run: `cargo test -p ptyrc-rules`.

Note: the nozzle limits nothing. Rate limits live elsewhere: the
`call` rate in `ptyrc-box/src/core.rs`, writes in `hostfn.rs`
([[host-functions]]), and the driver's own ([[server-hosted-apps]]).

## See also

- [[permissions]] — the driver's model: pop-up, `permissions.toml`, identities
- [[server-hosted-apps]] — the driver applying these rules
- [[box-headless]] — the box applying them headless
- [[app-manifest]] — `[permissions]`, `[app] surface`
- [[frames]], [[scene-spec]] — frames, anchors, sprites the rules speak of
- [[effects]] — the effects told the pointer
