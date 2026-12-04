# Deck, canvas and sight

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

Three helper layers ship in both SDKs, built on `call` and the canvas
primitives: the deck keeps widgets drawn and routes pointer and key
events to handlers; the canvas module draws finer than a cell (Braille
dots, half-block pixels) and handles colours; the sight keeps the shape
of a frame's view current from events. The Rust modules are twins of
the JS ones (same names, snake_case; a JS getter is a Rust method);
both are twins of Python helpers (`_canvas.py`, `_cli.Sight`).

Sources: `sdk/rust/ptyrc-app/src/{deck,canvas,sight}.rs`,
`sdk/js/interp/{deck,canvas,sight}.js`, `sdk/js/ptyrc.d.ts`,
`sdk/rust/ptyrc-app/README.md` (Drawing, Deck), `sdk/js/README.md`
(Modules), `sdk/js/examples/{clockface,dots}`,
`sdk/rust/examples/clockface`

Imports: Rust `ptyrc_app::{deck, canvas, sight}`; JS
`"ptyrc/deck"`, `"ptyrc/canvas"`, `"ptyrc/sight"`.

## Event plumbing (all three)

`subscribe` only adds topics. A `Deck` subscribes `widgets`, `move`
(first `add`), `hover` (a `hover` or `leave` handler), `mouse` (a
`click` handler); a `Sight` subscribes `frames`, `text`, `size`,
`move` (and `cursor`). The app's `event` receives each event once and
must pass it on:

```rust
fn event(&mut self, topic: &str, data: Value) {
    if self.sight.event(topic, &data) { return; }          // frames/text/cursor taken
    if self.deck.event(topic, &data, &mut self.state).unwrap_or(false) { return; }
    // size, move: also the app's
}
```

A refused subscription: the deck retries topic by topic (one refused
topic refuses the whole request) and ignores refusals.

## Deck

Widgets the driver places in the variant that fits, kept drawn.
Concepts: [[widgets]], [[modal-ask-focus]]; methods: `widget.declare`,
`widget.show`, `widget.set`, `widget.hide`, `widget.ask`,
`widget.release` ([[rpc-methods]]).

### Model

- `add` declares every variant (each rendered once), then
  `widget.show` with `tag` and the show members (spec's over the
  deck's defaults; `SHOW` = `border`, `title`, `frame`, `prefer`,
  `fill`, `margin`, `layer`, `modal`). With a `key` or `paste`
  handler it then calls `widget.ask {quiet: true}` (overridable by the
  `ask` option); `headless` from `widget.ask` is ignored.
- `tick(now)`: keeps `now`, ends a hover past `hover_timeout`
  (default 1500 ms of session time), renders the variant shown of each
  widget (each variant with `every`, and each variant until a
  `widgets` event names the shown one), and sends the contents that
  changed (compared as JSON per widget id and variant) in one `batch`.
  When `batch` answers `headless` the deck falls back to one call each,
  for good.
- `event`: takes `widgets` (variant/focus/`asks` changed: drawn at
  once; `state: "gone"`), `move` (every widget shown again on the new
  frame), `hover`, `mouse` (only `press` and `wheel` actions reach
  `click`; releases and drags are not told), `input` (keys of its
  focused widget; `released: "close"`: the widget closed, `closed`
  called, out of the deck). Returns `true` when the topic was the
  deck's.
- Handler coordinates are cells of the variant's inner box (the border
  excluded). A handler returns `true` (JS: anything but `false`) when
  something changed: the widget is drawn again.
- Escape (`esc`) and close (`ctrl+x`) never reach `key`: the driver
  takes them. The user focuses a widget with ctrl+t twice.

### Side by side

| concept | Rust (`deck`) | JS (`"ptyrc/deck"`) |
|---|---|---|
| state | `Deck<S>`; handlers get `&mut S` passed at `add`, `tick`, `event`, `draw`, ... | closures over module state |
| construct | `Deck::new(show: Value)`; an unknown member panics | `new Deck({...show, every, hoverTimeout, call})`; unknown member `TypeError` |
| options | fields `every: bool`, `hover_timeout: Option<u64>` (`Some(1500)`), `now: u64` | `every`, `hoverTimeout` (1500; `null` never), `call` (fake host for `--unit`); `deck.now`, `deck.widgets`, `deck.call` |
| add | `add(Spec<S>, &mut S) -> Result<&Widget, Error>`; duplicate tag panics | `add(tag, sizes, render, options?) -> Widget`; duplicate `TypeError` |
| spec | `Spec::new(tag, sizes, render)` then `.key`, `.paste`, `.hover`, `.click`, `.leave`, `.closed`, `.ask(Value)`, `.show(Value)` | `options`: show members + `key`, `paste`, `hover`, `click`, `leave`, `closed`, `ask` |
| render | `FnMut(&mut S, w: u32, h: u32, &Widget) -> Content` | `(w, h, widget) => Content` |
| sizes | `Sizes`: `[(w, h), ...]` (named `WxH`) or `[(name, w, h), ...]`, array or slice | `[ [w, h], ... ]` or `{name: [w, h]}`; 1×1 to 200×60, 16 at most |
| content | `Content::Rows(Vec<String>)` / `Cells(Vec<Vec<Run>>)`; `From` `&str` (split on `\n`), `String`, `Vec<&str>`, `Vec<String>`, `Vec<Run>` (one row), `Vec<Vec<Run>>`, `&mut Canvas` | string (`\n`), array of strings and/or `Run[]` rows, or a `Canvas` (sent as `cells`) |
| key | `.key(FnMut(&mut S, &str, &Widget) -> bool)` | `key(name, widget)` |
| paste | `.paste(FnMut(&mut S, &str, &Widget) -> bool)` | `paste(text, widget)` (lines by `\n`) |
| hover / leave | `.hover(FnMut(&mut S, u32, u32, &Widget) -> bool)`, `.leave(FnMut(&mut S, &Widget) -> bool)` | `hover(x, y, widget)`, `leave(widget)` |
| click | `.click(FnMut(&mut S, u32, u32, &str, &Widget) -> bool)` | `click(x, y, button, widget)` |
| closed | `.closed(FnMut(&mut S, &Widget))` | `closed(widget)` |
| tick | `tick(now, &mut S) -> Result<(), Error>` | `tick(now)` |
| event | `event(topic, &Value, &mut S) -> Result<bool, Error>` | `event(topic, data) -> boolean` |
| draw now | `draw(only: Option<&str>, every, &mut S)` | `draw(widget?, every?)` |
| resize | `resize(tag, sizes, &mut S)` | `resize(widget, sizes)` |
| move | `move_to(frame: Value, &mut S)` | `move(frame)` |
| drop | `drop(tag, &mut S)` (driver not told) | `drop(widget)` |
| end hover | `leave(&mut S)` | `leave()` |
| lookup | `widgets()` iterator, `widget(tag)`, `widget_mut(tag)` | `deck.widgets` array |

`Widget` (both): `tag`, `info` (the driver's last widget info),
`hidden`, `now` (Rust field); `id`, `variant`, `size` (inner, of the
variant shown), `rect` (outer `[x, y, w, h]`, in the cells `hover` and
`mouse` are told in: screen cells, or the widget's own at 0, 0 below
`layout` with `surface = "widget"`), `placed`, `over` (a modal over
the text for want of room), `asks` (`loud`, `quiet`, null), `focused`.
Actions: `set(content, variant?, title?)` (Rust `set(&self,
Option<Content>, Option<&str>, Option<&str>)`; JS `set(content,
{variant, title})`), `hide()`, `ask(opts)`, `release()`.

### Interactive pieces

| | Rust | JS |
|---|---|---|
| `Keys` | `Keys::default()`; `feed(&Value) -> Option<Fed>` with `Fed::Key(String)` / `Fed::Paste(String)`; `reset()`; `Keys::name(&[u8]) -> Option<String>` | `new Keys()`; `feed(data) → {key} \| {paste} \| null`; `reset()`; `Keys.name(bytes)` |
| `Keys` behaviour | joins a bracketed paste (`ESC[200~` … `ESC[201~`) across events; names modified CSI keys (`ESC[1;<2..8><A-D,F,H>` and `ESC[<2,3,5,6>;<m>~`) as `shift+up`, `ctrl+alt+end`, `…insert`, `…delete`, `…pageup`, `…pagedown` | same |
| `Field` | `Field { text, cursor }` (cursor a byte offset); `new(text)` (cursor at end), `insert(&str)`, `key(&str) -> bool`, `render(w, focused, placeholder, &Run) -> Vec<Run>` | `new Field(text?)` (cursor in UTF-16 code units); `insert`, `key`, `render(w, focused, placeholder?, style?)` |
| `Field::key` names | `left`, `right`, `home`, `end`, `backspace`, `delete`, `ctrl+a`, `ctrl+e`, `ctrl+b`, `ctrl+f`, `ctrl+d`, `ctrl+h`, `ctrl+u`, `ctrl+k`, `ctrl+w`, `space`; a single character is typed; `false`: not one of these | same; control characters inserted as blanks |
| `Field` render | `w` cells; focused: cursor an inverse cell, scrolled to it; unfocused: the start, or the placeholder dim. `dev test` shows the inverse only with `--styles` | same |
| `Listing` | `Listing { count, sel, top }`; `new(count, sel)`; `key(name, letters: bool)`; `window(h) -> Range<usize>`; `mark(h) -> String` | `new Listing(count?, sel?)`; `key(name, letters = true)`; `window(h) → number[]`; `mark(h)` |
| `Listing::key` names | `up`, `down`, `tab`, `home`, `end`, `pageup`, `pagedown`; `j`, `k` with `letters` | same |
| `mark` | `"3/12"` when the list does not fit `h` rows, else `""` | same |
| `cut(text, n)` | `n` cells at most, cut with `…` | same |
| `fit(row, w)` | `&[Run]` → exactly `w` cells | `string \| Run[]` → `Run[]` |
| `wrap(text, w, n)` | at most `n` lines of `w` cells, cut at blanks; overflow ends the last line with `…` | same |

Widths and heights are `u32` in Rust throughout.

### Testing a deck

- Rust: the deck uses `call`, so `native::serve` answers it in `cargo
  test`; usually test the pure render functions instead.
- JS: `new Deck({call: fake})` under `--unit`; the store-apps rule is
  to keep `render(w, h)` a call of a pure face, unit-test faces, and
  test the deck in cases (`plugins/store-apps/README.md`).
- Headless cases: widgets are placed only on cells unchanged for 1 s
  (none before 1000 ms), never on the cursor's row and the next, a
  cell from the view edge; a larger variant after 2 s. Ask `--at`
  after those ([[app-template]]).

## Canvas module

Pure: no `call`. Writes into a `Canvas` or returns rows for a widget.

### Colours

| | Rust (`canvas`) | JS (`"ptyrc/canvas"`) |
|---|---|---|
| colour type | `Color::Rgb`, or `Color::Palette(16..=255)` read as its RGB value; `Below`, `Default`, `Palette(0..16)` panic | a number from `rgb(r, g, b)`; `"#rrggbb"` accepted as input |
| `mix(a, b, t)` | `t` clamped to `0..=1`, each channel rounded half up | same, returns a number |
| `channels(c)` | `[u8; 3]` | `[r, g, b]` |
| `hex(c)` | `"#rrggbb"` | same |
| `xterm(c)` | nearest of the 240 fixed colours, `16..=255` (weights 3, 4, 2; lost chroma counted; a grey only for a grey) | same; 4096 last results cached |
| `palette(n)` | `Option<Color>`, `None` under 16 | number; `RangeError` outside 16..255 |
| `named(name)` | `Option<u8>`: `black`..`white`, `bright-*` → 0..15 | number; `RangeError` |
| `NEAR` | 24: two pixels alike when channel differences sum to ≤ 24 | same |

### Braille: 2×4 dots per cell

`DOTS[y][x]` = the bit of dot `(x, y)`: `[ [0x01, 0x08], [0x02, 0x10],
[0x04, 0x20], [0x40, 0x80]]`; glyph = U+2800 + bits.

| | Rust `Braille` | JS `Braille` |
|---|---|---|
| new | `Braille::new(width, height)`; a side below 1 panics | `new Braille(width, height)`; `RangeError` unless integers ≥ 1 |
| size | `width()`, `height()` (cells) | `width`, `height` |
| bits | `bits() -> &[u8]`, `bits_mut()`; `(cx, cy)` at `cy * width + cx` | `bits: Uint8Array` (writable) |
| dot | `set(x: i64, y: i64, on: bool)`, `get(x, y) -> bool`; outside ignored / false | `set(x, y, on = true)`, `get` |
| line | `line(x0, y0, x1, y1: f64, on)`: `max(1, round(max(|dx|, |dy|)))` steps, each rounded half up | `line(x0, y0, x1, y1, on = true)` |
| clear | `clear() -> &mut Braille` | `clear() → this` |
| per cell | `cell(cx, cy) -> u8`, `set_cell(cx, cy, bits)`, `glyph(cx, cy) -> Option<char>` | `glyph(cx, cy) → ""` when empty |
| free fns | `glyph(bits) -> Option<char>`, `const fn from_grid(grid) -> u8` (bit `2y + x` = dot `(x, y)`) | — |
| listing | `cells() -> Vec<(u32, u32)>`, `rows() -> Vec<String>` (space where no dot) | `cells()`, `rows()` |
| draw | `draw(&self, &mut Canvas, x, y, style: Option<&Run>)`: rows written as text, spaces included; `style`'s fg/bg/attrs on each cell; `None` keeps colours | `draw(canvas, x = 0, y = 0, style?)` as `canvas.text` |
| paint | `paint(&mut Canvas, x, y, fg: impl Fn(u32, u32) -> Color)`: dotted cells only, colour per cell | — |

### Half: two pixels per cell

`width × 2·height` pixels in `width × height` cells; a cell is `▀`
with the top pixel as `fg`, the bottom as `bg`; glyphs can sit over the
pixels. No pixel is transparent: every drawn cell has a `bg`, so a full
`Half` hides the text; to leave holes, empty the cells after `draw`
(Rust `canvas.set(cx, cy, Cell::default())`, JS `canvas.set(cx, cy,
"")`) where both pixels are the background.

| | Rust `Half` | JS `Half` |
|---|---|---|
| new | `Half::new(w, h, color)`; side < 1 panics | `new Half(w, h, color = rgb(0,0,0))`; `RangeError` |
| `fill(color)` | pixels, glyphs kept; `&mut Half` | `this` |
| `get(x, y)` | `Option<Color>` | number or `null` |
| `set(x, y, color, alpha)` | `alpha < 1`: `mix(old, color, alpha)` | `alpha = 1` default |
| `rect(x, y, w, h, color, alpha)`, `disc(cx, cy, r, color, alpha)` | `disc`: pixels whose centre `(x+.5, y+.5)` is within `r` | same, `alpha = 1` default |
| `put(cx, cy, text, fg, bg)` | glyphs from cell `(cx, cy)` rightward; `fg None`: `Color::Below`; `bg None`: mean of the cell's two pixels | `fg = null`, `bg = null` |
| `ink(braille, fg, tint, rough)` | each dotted cell with no glyph whose two pixels are alike: the Braille glyph, `bg` the pixel under most dots, `fg` mixed over it by `tint`; pixels unlike: `fg` mixed by `rough` into each pixel under a dot | defaults `tint = 1`, `rough = 0` |
| `rows(deep)` | `Vec<Vec<Run>>`, colours of the 256 (`xterm`); `deep`: `Rgb`; alike cells one run, a blank joins the run before; ink over two pixels the 256 cannot tell apart dropped | `"#rrggbb"` with `deep` |
| `draw(canvas, x, y, deep)` | every cell | defaults `0, 0, false` |

Costs: see [[sdk-js#Performance|sdk-js]].

## Sight

The shape of one frame's view, kept current by topics and read again
only when an event says it changed: never polled at a period.

| | Rust (`sight`) | JS (`"ptyrc/sight"`) |
|---|---|---|
| options | `Options { frame: Value, words: Vec<String>, text: bool, cursor: bool }`; `Default`: `frame` = `Manifest::frame` else `"raw"` | `{frame, words, text, cursor, call}`; `frame` = `manifest()?.frame ?? "raw"` |
| new | `Sight::new(Options)` | `new Sight(options?)` |
| on construction | subscribes `frames`, `text`, `size`, `move` (+ `cursor`); reads `frame.get` | same; also `screen.cursor` with `cursor` |
| `event(topic, data)` | `true` for `frames`, `text`, `cursor` (taken); `false` for `size`, `move` (read, the app wants them too) and others. `move` names the frame read from then on | same |
| `look()` | at the tick: re-read when told (`screen.shape {frame, words}`, or `screen.text` with `text`); `false` when the frame is unusable or the read failed (logged, retried next look) | same |
| `touch()` | force a read at the next `look` | same |
| `usable` | method: frame known, `usable != false`, `state != "inactive"` | getter |
| `ink(x, y)` | `rows[y][x]` not a blank; `false` outside | same |
| fields | `frame`, `words`, `text`, `changed`, `rows: Vec<String>` (padded to width: `#` ink, blank, a listed word as shown; or the text), `size: (u32, u32)`, `rect: Option<[i64; 4]>`, `cursor: Option<(i64, i64)>` (view cells), `degree: Option<String>`, `info: Value` | same names; `size` array; `rect`, `cursor`, `degree`, `info` nullable |

Degrees: below `layout` the raw frame only, no `frames` event, no
`frame.get`, each `text` event its own; `shape` refused: blank rows of
the size, `cursor` null, `degree` `"none"`; `words` alone: the held
words among `words`; `text: true` without `text` held: the shape.

## Differences between the two SDKs

- Rust `Deck<S>` passes state explicitly; JS closes over module state.
- JS deck and sight take a `call` option for tests; Rust uses
  `native::serve` for the thread.
- Duplicate deck tag, unknown show member: Rust panics, JS throws
  `TypeError`.
- JS `Braille` has no `paint`, `from_grid`, free `glyph(bits)`,
  `cell`/`set_cell` (use `bits`).
- JS defaults: `Half.ink` `tint = 1`, `rough = 0`; `Listing.key`
  `letters = true`; Rust requires each argument.
- `Field.cursor`: Rust byte offset, JS UTF-16 code units.
- `Listing.window`: Rust `Range<usize>`, JS an array of indices.
- Colour values: Rust `Color` enum, JS numbers from `rgb`.

## See also

- [[sdk-rust]], [[sdk-js]] — the base APIs these sit on
- [[widgets]], [[modal-ask-focus]] — the widget model the deck drives
- [[frames]] — what a sight watches
- [[permissions]] — degrees that cut what a sight sees
- [[draw-ext]] — driver-side drawing extensions, the alternative to canvases
