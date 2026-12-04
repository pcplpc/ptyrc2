# Python widgets and `ptyrc.ui`

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

Client side of the widget model ([[widgets]]): `ptyrc/widgets.py`
declares and shows widgets and keeps a `Widget` handle in step with the
driver; `ptyrc/ui.py` is a toolkit for interactive widgets (questions
answered from the host keyboard): pure models, a runner, keys decoded
from `input` events. `ptyrc.ui` is the Python counterpart of the menu
of `ptyrc manage` ([[manage]]).

Sources: `python/ptyrc/src/ptyrc/{widgets,ui}.py`,
`python/ptyrc/README.md`, `python/ptyrc/tests/{test_widgets,test_ui}.py`,
`plan/design.md` (sections "Python", "`ptyrc.ui`"),
`plugins/client-apps/python/src/ptyrc_apps/{_widgets,ask}.py`.

## The widget model, from the client

A widget is a **tag** declared with several **variants**: the same
information laid out for several inner sizes `(w, h)`. The client
declares the variants and asks to show the tag; the driver picks a
variant and a place (a "room" where the app's text leaves space, about
`fill` of it, on the side `prefer` names), draws the border and title,
moves or swaps the variant when the app needs the place, and tells the
client with `widgets` events. The client fills variants with
`Widget.set`; the driver keeps the content of every variant, shown or
not. Placement, rooms and borders: [[widgets]],
[[widget-borders-layout]]; focus and asking: [[modal-ask-focus]].

Interactive widgets **ask** for the keyboard; the user gives the focus
(ctrl+t twice; again: the next asking widget, then the menu); an app
never takes it. While focused, every host key is an `input` event for
the owner. The widget's escape key (default `esc`) gives the keyboard
back; its close key (default `ctrl+x`) hides it. Neither key reaches
the client as a key.

## `widgets.py`

### `widget_content(rows=None, **style) -> dict`

Wire form of a variant's content. `rows`: a string (split on `\n`), a
list of strings → `{"rows": [...], "style"?: style}`; if any row is not
a string, rows of runs → `{"cells": [...]}` (a bare dict row becomes a
one-run row; `style` is then ignored). Runs are `{"t": "ab", "fg": ...,
"bg": ..., "bold": ...}`.

### `Pilot` methods (`Widgets` mixin)

| method | RPC | semantics |
|---|---|---|
| `widget(tag, sizes, *, border=None, title=None, frame=None, prefer=None, fill=None, margin=None, layer=None, modal=False, content=None)` | `widget.declare {widgets: [...]}` then `widget.show {...}` | declare the variants and show the tag; returns a `Widget` whose `info` is the `widget.show` result |
| `widgets()` | `widget.list` | every widget of the session; batch: filled |
| `focus(widget=None)` | `widget.focus {id?}` | give the keyboard to an asking widget (`widget`, or the next in order), as the hotkey does; its info, None past the last. For a user's key binding or a test, not for an app taking focus |
| `blur()` | `widget.blur` | drop the focus; keys go to the app |
| `borders()` | `widget.borders` | names of the border presets |

`widget` arguments:

- `sizes`: a sequence of `(w, h)` (variants named `WxH` by the driver)
  or a mapping `name → (w, h)`. Each variant is `{tag, size: [w, h],
  name?, content?}`.
- `content(w, h)`: called once per variant at declaration; its rows go
  through `widget_content`. Without it, variants are blank until `set`.
- `border`: a preset name (`plain`, `round`, `heavy`, `double`,
  `ascii`, `none`, `painting`, `baroque`, `mat`, `sketch`, ... —
  `borders()` lists them) or a wire border object (glyphs, style,
  title placement; [[widget-borders-layout]]).
- `title`: on the bottom edge; default the tag.
- `frame`: where to place it (id or name). `prefer`: `top-left`, `top`,
  `top-right`, `left`, `center`, `right`, `bottom-left`, `bottom`,
  `bottom-right`, `any`. `fill`: share of the room, default 0.5 in the
  driver. `margin`: cells from the view's edges, 0–4, default 1.
- `layer`: behind the text by default; `front`, `hud`... as sprites.
- `modal=True`: always shown, in front of the text (layer `hud`), over
  the text when no room takes it (`Widget.over`); it stays where put.
- None-valued options are omitted from `widget.show`. Calling
  `widget()` again on a tag declares it again (new sizes): this is how
  `Deck.resize` works.

### `Widget`

`Widget(pilot, tag, info=None)`; `info` is the last driver object
(a call's answer or a `widgets` event's data).

| member | semantics |
|---|---|
| `tag` | the tag |
| `info` | last known info dict |
| `id` | `info["id"]` |
| `variant` | name of the variant shown; None while hidden |
| `size` | inner `(w, h)` of the variant shown |
| `rect` | outer rectangle `(x, y, w, h)`, screen cells; None while hidden |
| `placed` | `info["state"] == "placed"` |
| `over` | a modal put over the text for want of a room |
| `asks` | `"loud"` (a question, marked on screen), `"quiet"`, or None |
| `focused` | host keys are its own |
| `ask(quiet=False, escape=None, close=None)` | `widget.ask {id, quiet?, escape?, close?}`; sets `info` from the answer. `escape`: the key that gives the keyboard back, `False`: none (every key is the widget's); `close`: the key that hides it, `False`: none. Quiet: waits for no answer; unmarked, after the loud ones in focus order |
| `release()` | `widget.release {id}`: ask no more, focus goes too; ignores `no-sprite` / `gone`; sets `asks` None, `focused` False locally |
| `update(info) -> bool` | take a `widgets` event's data; False if it is about another widget |
| `refresh()` | `widget.list`; not found → `state: "gone"`, `variant`/`rect` None |
| `set(rows=None, *, variant=None, title=None, **style)` | `widget.set {id, variant?, content?, title?}`: content of a variant (the shown one when unnamed) and/or a new title |
| `hide()` | `widget.hide {id}`; ignores `no-sprite` / `gone` |

`input` event data for a focused widget: `{"key", "bytes", "widget":
id}` (`bytes` base64), or `{"paste": text, "widget"}` for a bracketed
paste; focus lost: `{"widget": id, "released": reason}` with
`released: "close"` when its close key hid it.

### Example: a widget kept fresh by events

```python
clock = pilot.widget("clock", [(5, 1), (8, 1)], border="round")
for topic, data in pilot.events("widgets", timeout=1.0):
    clock.update(data)                     # variant, size, rect, focused
    if clock.size:
        clock.set([time.strftime("%H:%M:%S")[: clock.size[0]]])
```

`ptyrc_apps._widgets.Deck` packages this loop for apps
([[client-apps-python#Shared modules]]).

## `ui.py`

Three parts: a **model** (pure: keys in, rows of styled runs out, for a
given size; no clock, no I/O), a **runner** (`Dialog`, `ask`) that
shows a model in an asking widget and feeds it keys, and the widget
itself as the front.

Key names are the driver's: a printable character is itself, then
`space`, `enter`, `tab`, `shift+tab`, `backspace`, `up`, `ctrl+a`,
`alt+enter`...; `ctrl+j` is the line feed. ctrl+c is an ordinary key
here (ends nothing).

Type aliases: `Run = dict`, `Row = list[Run]`, `Rows = list[Row]`,
`Size = tuple[int, int]`, `Key = tuple[str, int]` (a foot entry and its
rank: highest dropped first, 0 never). Constants: `DONE = "done"`,
`CANCEL = "cancel"`.

### Cell helpers

| function | semantics |
|---|---|
| `cells(text) -> int` | width in cells: combining / `Mn` `Me` `Cf` = 0, East Asian `W`/`F` = 2, else 1 |
| `cut(text, n) -> str` | at most `n` cells; cut with `…` |
| `run(text, **style) -> Run` | `{"t": text, **style}`, falsy style values dropped |
| `fit(row, w) -> Row` | exactly `w` cells: cut, then padded with a blank run; a wide glyph cut by the edge becomes a blank; a `str` row becomes one run |
| `wrap(text, w, n) -> list[str]` | at most `n` lines of `w` cells, broken at blanks; the rest appended to the last line, then cut with `…` |
| `foot(keys, w) -> str` | join `keys` with two spaces; while too wide, drop the last entry of the highest rank; rank 0 stays (the line is then cut) |

### `Keys`

Decodes the `input` events of a focused widget (or of a grab). One
instance per widget; pure.

- `feed(data) -> ("key", name) | ("paste", text) | None`. A
  `{"paste": text}` event → `("paste", text)` with `\r\n` and `\r`
  normalised to `\n`. Raw bytes between `Keys.START` (`ESC [200~`) and
  `Keys.END` (`ESC [201~`) are accumulated and returned whole as one
  paste (the grab case). Else `data["key"]`, or `Keys.name(raw)`, or
  None.
- `Keys.name(raw) -> str | None` (static): names what the driver does
  not: `CSI 1;m A|B|C|D|H|F` (arrows, `home`, `end`) and `CSI n;m ~`
  (`2` insert, `3` delete, `5` pageup, `6` pagedown) with modifier
  `m-1` bits ctrl=4, alt=2, shift=1 → `ctrl+alt+shift+end` order.
- `reset()`: focus lost; a paste under way is dropped.

### Pieces

`Editor(text="")`: a line and its cursor (`text`, `cursor` index).

- `insert(text)`: at the cursor; control characters (`Cc`) become blanks.
- `key(name) -> bool`: `left`/`ctrl+b`, `right`/`ctrl+f`,
  `home`/`ctrl+a`, `end`/`ctrl+e`, `backspace`/`ctrl+h`,
  `delete`/`ctrl+d`, `ctrl+u` (delete to start), `ctrl+k` (to end),
  `ctrl+w` (the word before), `space`, a printable single character;
  False for any other key.
- `render(w, focused, placeholder="", **style) -> Row`: focused: the
  cursor cell inverse, scrolled sideways to keep it in view; not
  focused: the start, cut, or the placeholder dim when empty.

`Listing(count=0, sel=0)`: a bar on a list of `count` rows (`sel`,
`top`).

- `key(name, letters=True) -> bool`: `up`, `down`, `tab` (down),
  `pageup`/`pagedown` (by the last window height), `home`, `end`;
  with `letters`, `j`/`k`. Clamped to the list.
- `window(h) -> range`: rows shown in `h` rows, the bar among them.
- `mark(h) -> str`: `"3/12"` when the list does not fit, else `""`.
- `arrow(i, h) -> str`: `↑` / `↓` on the first/last shown row when rows
  hide beyond.

### `Model`

Base class. Class attributes: `question = ""`, `result = None`,
`mark = ""` (dim at the right of the question), `escape = "esc"`,
`close = "ctrl+x"` (shown in the foot; None: none), `hint` (foot when
not focused: `("ctrl+t ctrl+t", 0), ("to answer", 1)`), `more = ()`
(extra foot keys).

| method | contract |
|---|---|
| `key(name) -> None \| DONE \| CANCEL` | None: go on; `DONE`: `result` is set. No built-in model returns `CANCEL` (dismissal is the driver's close key) |
| `paste(text)` | a paste, lines split by `\n` |
| `body(w, h, focused) -> Rows` | at most `h` rows under the question |
| `natural() -> Size` | size the body is at ease in (default `(24, 1)`) |
| `keys() -> list[Key]` | foot when focused: `enter ok` (1), `more`, `ESC later` (0), `^X close` (4) |
| `note(h) -> str` | beside `mark` (e.g. list position) |
| `sizes() -> list[Size]` | variants, best first: `w = clamp(max(natural w, question + 1, 24), ≤78)`, `h = min(natural h, 20)`; `(w, h+2)`, `(max(2w/3, 16), min(h, 4)+2)`, `(min(w, 24), 3)`, `(min(w, 18), 1)`, deduplicated |
| `render(w, h, focused) -> Rows` | exactly `h` rows of `w` cells: question (bold, wrapped to at most a third of the rows), `note`/`mark` right-aligned dim on the first line, body, blank rows, foot (dim) when `h >= 3`. One row: the body when focused, else the question |

Subclasses:

| class | constructor | keys | `result` |
|---|---|---|---|
| `Line` | `Line(question="", *, default="", placeholder="")` | `Editor` keys; `enter` validates; paste inserted without trailing `\n` | the text |
| `Text` | `Text(question="", *, default="")` | `enter` validates; `alt+enter` or `ctrl+j` new line; `up`/`down` between lines; `backspace` at column 0 joins with the line above, `delete` at end joins the next; `left`/`right` wrap across lines; paste keeps its lines. `note` shows `row/n` when the lines overflow | lines joined by `\n` |
| `Choice` | `Choice(question="", options=(), *, multi=False, other=False)` | `Listing` keys, a digit `1`..`n` jumps; `space` ticks with `multi`; `other`: a last row typed in place (there letters and digits type; `home`/`end` edit); `enter` validates (an empty `other` row or no options: ignored) | the option, the typed text for `other`; with `multi`, the ticked options in order plus the `other` text last if non-empty |
| `Form` | `Form(steps)` (non-empty, else `ValueError`) | steps one after another; `enter` (a step's `DONE`) goes to the next; `shift+tab` back. Each step gets `mark = "i/n"`, `more = shift+tab back` after the first, and the form's `escape`/`close`/`hint` | list of the steps' results |

Natural sizes: `Line` `(max(32, len+2), 1)`; `Text` `(max(40, widest+2),
max(4, lines))`; `Choice` `(widest + 2, or + 6 with multi; ≥24 with
other, count)`; `Form` the widest step plus 4, the tallest.

### `Dialog`

```
Dialog(pilot, model, *, tag="ask", sizes=None, title=None, quiet=False,
       escape=None, close=None, **show)
  .widget, .model, .done, .result
  .draw()  .take(event) -> bool  .finish(flow)  .close()
```

Construction: `escape` / `close` given → copied to the model (`False`
→ None, so the foot shows none); `show.setdefault("fill", 1.0)`;
`pilot.subscribe("widgets")`; `pilot.widget(tag, sizes or
model.sizes(), title=title, content=lambda w, h: model.render(w, h,
False), **show)`; `widget.ask(quiet=, escape=, close=)`. `show` takes
the `Pilot.widget` options (`frame`, `border`, `prefer`, `margin`,
`layer`, `modal`).

- `take(event) -> bool`: give every event of the pilot. `widgets` of
  its widget: `update`; state `gone` → `done`; focus lost → keys reset.
  `input` of its widget: `released == "close"` → dismissed (`done`,
  `result` None); other `released` → unfocused; else focused, the data
  goes through `Keys.feed`, then `model.paste` or `finish(model.key)`.
  Then `draw()`. Returns False for events that are not its own.
- `draw()`: renders the variant shown at its size with the focus state
  and `widget.set`s it when `(variant, rows)` changed; a `no-sprite`
  error (closed meanwhile) is ignored.
- `finish(flow)`: `DONE` → `result = model.result`, `CANCEL` → None;
  either → `close()`.
- `close()`: `release()` then `hide()`; ignores `gone`.

### `ask`

`ask(pilot, model, *, timeout=None, **options) -> Any`: subscribes to
`exit`, builds a `Dialog(pilot, model, **options)`, draws, and loops on
`pilot.event` until done. Returns `model.result`; None when dismissed,
after `timeout` session seconds, on an `exit` event, or when the
session is gone (`PtyrcError("gone")` is swallowed). The dialog is
closed on every way out.

```python
from ptyrc import Pilot, ui

with Pilot() as pilot:
    answer = ui.ask(pilot, ui.Choice("Deploy?", ["yes", "no", "later"]))
    name = ui.ask(pilot, ui.Line("Name?", placeholder="you"), timeout=60)
    who, why = ui.ask(pilot, ui.Form([ui.Line("Who?"), ui.Text("Why?")])) or ("", "")
```

An app with its own loop drives a `Dialog` itself:

```python
dialog = ui.Dialog(pilot, ui.Choice("Which?", opts, multi=True, other=True), tag="which")
while not dialog.done:
    event = pilot.event(timeout=1.0)
    if not dialog.take(event):
        handle_own(event)
dialog.result                     # None: dismissed
```

A custom model subclasses `Model` and provides `body`, `key`,
`natural` and, as needed, `paste`, `keys`, `note`, built on `Editor`
and `Listing`. `ptyrc_apps.ask` is the CLI on `ui.ask`; `note -i` uses
`Line` inside a deck ([[client-apps-python]]).

## Tests

- `python/ptyrc/tests/test_widgets.py`: declared, placed by the driver,
  set, moved, hidden.
- `python/ptyrc/tests/test_ui.py`: models (pure), the runner on a
  scripted pilot, then on a driver.
- `plugins/client-apps/python/tests/{test_interact,test_hover,test_ask}.py`:
  `Deck.interact`, `Deck.on_hover`, the `ask` app.

## Divergences

- `plan/design.md` ("`ptyrc.ui`") says a `Form` shows `2/3` "in the
  title"; the code sets the step's `mark`, drawn dim at the right of
  the question row, not the widget title.
- The design's `Dialog` signature omits `escape` and `close`; the code
  takes both (as `Widget.ask`).
- Pitfall, not a divergence: `ui.run` is the styled-run constructor,
  not the runner; the runner is `Dialog` / `ask`.

## See also

- [[widgets]] — the driver's widget model: declared, shown, set, events
- [[widget-borders-layout]] — rooms, placement, border presets
- [[modal-ask-focus]] — asking, focus order, modal widgets
- [[python-pilot]] — `Pilot`, events, batches
- [[client-apps-python]] — `_widgets.Deck` and the widget apps
- [[sdk-deck-canvas-sight]] — the deck in the app SDKs
