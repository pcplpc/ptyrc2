# Design

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

Contract shared by all packages. `plan/intent.md` is the owner's brief,
`plan/interview.md` the decisions taken with the owner, `plan/ideas.md` the
backlog. Names in this file are binding; signatures may grow.

## Layout

```
rust/ptyrc-vt/       lib  terminal model: bytes -> Grid; repair painter
rust/ptyrc-core/     lib  frames (raw, extended, dynamic), heatmap, pool,
                          placement, scene (sprites, animations, effects),
                          plugin traits
rust/ptyrc-proto/    lib  wire envelope, framing, blocking client
rust/ptyrc-server/   lib  the driver: pty, event loop, socket, RPC dispatch
rust/ptyrc-rules/    lib  the rules of an app's requests: grants, cut
                          answers, the pointer of an effect, the surface
rust/ptyrc-box/      bin  the runner of a store app: WebAssembly, ABI 1,
                          limits, OS profile; headless runs, unit tests
rust/ptyrc-store/    lib  manifest, fetch, check, install, registry, the
                          Rust build
rust/ptyrc-probe/    lib  `probe.git`, `probe.system`: the machine as data
rust/ptyrc-cli/      bin  `ptyrc <verb>`; links the plugins in
sdk/js/              the script tier: the interpreter guest (QuickJS),
                     `ptyrc.d.ts`, the modules `ptyrc`, `ptyrc/deck`
sdk/rust/ptyrc-app/  the Rust tier's crate (`deck.rs`, `host.rs`)
sdk/template/        what `ptyrc dev new` writes; `PROTOCOL.md`
plugins/store-apps/<name>/    a shipped store app, origin `ptyrc/<name>`
plugins/tui-support/<name>/   Rust crate `ptyrc-tui-<name>`: per-app presets
plugins/draw-ext/<name>/      Rust crate `ptyrc-draw-<name>`: draw functions
plugins/client-apps/python/   Python package `ptyrc-apps`: confetti, clock...
python/ptyrc/        Python pilot library, `import ptyrc`
scripts/             development and demo scripts
plan/                intent, design, interview, ideas
```

One cargo workspace and one uv workspace at the root. Dependency direction:

```
ptyrc-cli    -> ptyrc-server, ptyrc-proto, ptyrc-store, ptyrc-probe, every
                plugin crate (clap)
ptyrc-server -> ptyrc-core, ptyrc-vt, ptyrc-proto, ptyrc-rules, ptyrc-store,
                ptyrc-probe (rustix, signal-hook, libc)
ptyrc-box    -> ptyrc-core, ptyrc-vt, ptyrc-proto, ptyrc-rules, draw plugins
                (wasmtime, signal-hook; Linux: landlock, seccompiler)
ptyrc-rules  -> ptyrc-core, ptyrc-vt, ptyrc-proto
ptyrc-store  -> (rustix, toml, serde; Linux: landlock)
ptyrc-probe  -> (rustix)
plugins      -> ptyrc-core
ptyrc-core   -> ptyrc-vt (serde, serde_json, regex)
ptyrc-proto  -> serde, serde_json
ptyrc-vt     -> unicode-width, smol_str
ptyrc-apps   -> ptyrc (Python, stdlib only)
```

## Vocabulary

- **Driver / server**: `ptyrc run`, the process that owns the pty of the
  wrapped app and sits between it and the real terminal.
- **Pilot / client**: anything speaking the protocol on the driver's socket.
- **Host**: the real terminal the driver writes to.
- **App**: the wrapped program.
- **Grid**: a `cols x rows` array of cells. Coordinates are 0-based,
  `x`/`col` to the right, `y`/`row` downwards, everywhere (API, CLI, wire).
- **Frame**: a drawable surface with its own coordinate space.
- **View**: the rectangle of the screen that shows part of a frame; `origin`
  is the frame position of its top-left cell.
- **Sprite**: a drawing owned by a client, attached to a frame by an anchor.
- **Burst**: the app output coalesced by the driver into one host write.

## Rendering: pass-through and repair

App bytes reach the host unmodified. With no sprite the driver writes
nothing of its own: it is transparent.

Host colours: at start the driver asks the host terminal for its default
foreground and background (OSC 10, OSC 11), unless given (`--host-fg`,
`--host-bg`), headless or transparent. The first reply to each within
1 s is taken out of the keyboard stream; later replies are the app's
and are read on the way. No answer: `#e5e5e5` on `#000000`.

At run time: `session.colors {fg, bg, ask}`, all optional, answers the
colours and where each comes from (`default`, `option`, `host`,
`client`), and `asked`. `fg`, `bg`: a colour (`#rrggbb`, a name,
`0..255`) to set. `ask`: the host is asked again for those not given;
its reply comes later. Any change is an event of topic `colors` (the
same object) and one repaint: every `alpha` mix is computed again.
`ptyrc call session.colors '{"bg": "#fdf6e3"}'`.

The driver holds two `Vt`:

- `app`: fed with app bytes only. What the app means to show.
- `host`: fed with every byte written to the host, ours included. What the
  host shows. It is kept only while sprites are up: copied from `app` when
  the first sprite appears.

Invariant at every injection point: `host` cursor, pen and modes equal
`app`'s; `host.grid()` equals the desired grid (app grid + sprites).

Per burst:

1. `app.feed(burst)`; take its events.
2. If the burst scrolled lines of the main screen into the host scrollback
   and sprites are painted, first unpaint the rows that leave (`base`,
   the app grid before the burst, in those rows): sprites never enter
   the scrollback. The other rows scroll with their sprites and are
   repaired after. A burst that also scrolls a region, inserts, deletes
   or clears: `repair(host, base)`, everything is unpainted.
3. Emit the burst; `host.feed(burst)`.
4. `frames.update(...)`, `widgets.tick(...)`, `scene.tick(...)`,
   `desired = scene.compose(app.grid(), frames)`.
5. If `app.in_ground()`: emit `repair(host, desired)`. Otherwise wait for
   the next burst: never inject inside an escape sequence or a UTF-8
   sequence.
6. One `write` to the host. `base = app.grid().clone()`.

A timer tick (animation, pool promotion) runs steps 4 to 6 alone. A tick,
or the tick a request asks for, composes and repairs only if something
changed since the last repair: the scene is dirty (`Scene::dirty`), a
burst came, the frames or the size changed.

`repair` paints only cells where `host.grid() != desired`, then restores
the state it found: cursor position, pending wrap (by reprinting the last
column cell), pen, hyperlink, charset, insert mode, origin mode. It does
not use DECSC/DECRC (one slot, the app may own it). It feeds its own
output to `host`.

A burst and its repair are one synchronized update (`CSI ? 2026 h/l`): the
engine opens it before the burst and closes it after the repair. When the
app closes its own update with the burst, the repair goes before the
app's closing sequence.

Coalescing: after a read the driver keeps reading while the pty is
readable, then polls up to `coalesce_ms` (default 1) for more, bounded by
8 ms and 1 MiB. A burst under 32 bytes is written at once (key echo).
`--transparent` does not coalesce. A whole app redraw and the sprite
motion it implies go out in one write.

Resize: both `Vt` are cropped or padded alike, without reflow; the host is
repaired from there; every frame returns to the pool. A main screen the
host reflows is out of reach of both models until the app redraws.

Exit: CAN, sprites unpainted, any open update closed, the host termios
restored; the exit status is the app's.

The driver is plumbing: a level-triggered `poll(2)` loop over the pty, the
host, the signals, the socket and one deadline. What is drawn and what the
methods answer belongs to an `Engine` (`ptyrc-server/src/engine.rs`):
`ScreenEngine` implements this section; `PassThrough` (`ptyrc run
--transparent`) does nothing.

Headless: `ptyrc run --headless --size 80x24` has no host terminal. The
host stream is discarded, or appended to `--host-log FILE`. Tests and
automation use it.

## ptyrc-vt

```rust
pub enum Color { Default, Indexed(u8), Rgb(u8, u8, u8) }
pub struct Attrs(pub u16);          // BOLD DIM ITALIC UNDERLINE BLINK INVERSE
                                    // HIDDEN STRIKE OVERLINE UL_DOUBLE
                                    // UL_CURLY UL_DOTTED UL_DASHED
pub struct Style { fg, bg, ul: Color, attrs: Attrs, link: u32 }
pub struct Cell { text: SmolStr, width: u8, style: Style }
pub struct Grid;  pub struct Rect { x, y, w, h: u16 }
```

`Cell.width`: 1, 2 (head of a wide glyph) or 0 (its spacer, empty text).
`Grid::put` is the only writer of glyphs: it blanks the orphaned half of a
wide glyph it cuts. The emulator and the compositor both go through it, so
both agree on what a partial overwrite leaves.

```rust
pub struct Vt;
impl Vt {
    pub fn new(cols: u16, rows: u16) -> Vt;
    pub fn feed(&mut self, bytes: &[u8]);
    pub fn resize(&mut self, cols: u16, rows: u16);
    pub fn grid(&self) -> &Grid;                 // the active screen
    pub fn set_grid(&mut self, grid: &Grid);     // host := app after resize
    pub fn cursor(&self) -> Cursor;              // col,row,visible,pending_wrap
    pub fn pen(&self) -> Style;
    pub fn modes(&self) -> Modes;                // alt_screen, origin, autowrap,
                                                 // insert, sync_update,
                                                 // bracketed_paste, app_cursor,
                                                 // mouse, charset state...
    pub fn in_ground(&self) -> bool;
    pub fn title(&self) -> &str;
    pub fn link(&self, id: u32) -> Option<&Link>;
    pub fn take_events(&mut self) -> Vec<VtEvent>;
    pub fn same_state(&self, other: &Vt) -> bool; // cursor, pen, modes
}
pub enum VtEvent {
    Scroll { region: Rect, dy: i16, scrollback: bool },  // dy<0: content up
    AltScreen(bool), Clear, Title, Bell,
}
pub fn repair(host: &mut Vt, desired: &Grid, out: &mut Vec<u8>);
```

`palette`: `xterm(n)`, `rgb(color, default)`, `mix(under, over, alpha)`
(linear in sRGB), `parse_color_spec` (`rgb:R/G/B` with 1 to 4 digits,
`rgba:`, `#RRGGBB`).

The parser is the crate's own (a `Vt` is `Clone`, and `in_ground` is
exact). `repair` also reprints the glyph the cursor follows, so a REP or a
late combining mark from the app still refers to the app's glyph.

Scope: what full-screen programs and shells emit. C0, CSI cursor moves,
ED/EL/ECH, IL/DL/ICH/DCH, SU/SD, DECSTBM, RI/IND/NEL, SGR (16, 256, RGB,
underline styles and colour), DECSC/DECRC, alt screen (47, 1047, 1049),
DECOM, DECAWM, IRM, DECTCEM, charsets (G0/G1, DEC special graphics),
tabs, OSC 0/2 title, OSC 8 hyperlinks, mode 2026, REP, wide and combining
glyphs. Unknown sequences are consumed and ignored. Modes that only
concern input (mouse, bracketed paste, cursor keys) are tracked, not acted
on.

Background and foreground of a cell, the one notion shared by the
frames, the heatmap and the layers:

- `Cell::has_ink()`: foreground. A glyph, or a blank that is underlined,
  struck or overlined. Hidden text is not ink.
- `Cell::backdrop()`: background. The colour that fills the cell: `bg`,
  or `fg` when inverse.
- `Cell::looks_like(&other)`: same on screen. Two cells without ink look
  alike when their backdrops are equal. A clear of a clean area, and an
  identical redraw, change nothing.

Test: `repair` property. For random streams of app bytes and random
desired grids, after `repair` the host grid equals the desired grid and
`host.same_state(app)`.

Text from a client reaches the host as glyphs only. Where a character
enters a cell (`Canvas::draw`, the widget lay-out, the menu), a control
character (C0, DEL, C1) is a space and a hidden one (`is_hidden`: format
characters, line and paragraph separators, variation selectors 15 and
16) is dropped (`drawn`, `glyphs_only`); widths are counted after. The
painter prints no control nor hidden character whatever a cell holds;
its own sequences are CSI, G0 and the app's OSC 8. Border glyphs and
layer names are refused when not plain. `ptyrc-server/src/glyph_tests.rs`
is the regression suite.

## ptyrc-core: frames

`Frames` owns every frame. No clock inside: the caller passes `now`
(monotonic `Duration`), tests are deterministic.

```rust
pub struct Frames;
impl Frames {
    pub fn new(cfg: FrameConfig, supports: Vec<Box<dyn TuiSupport>>) -> Frames;
    pub fn update(&mut self, screen: &ScreenInput, now: Duration) -> Vec<FrameEvent>;
    pub fn paged(&mut self, dy: i8, at: Option<(u16, u16)>, now: Duration);
    pub fn tick(&mut self, now: Duration) -> Vec<FrameEvent>;
    pub fn next_wake(&self) -> Option<Duration>;
    pub fn list(&self) -> Vec<FrameInfo>;
    pub fn text(&self, id: FrameId, y0: i64, y1: i64) -> Vec<String>;
    pub fn heat(&self, id: FrameId) -> Option<HeatView>;
}
impl Surfaces for Frames { ... }     // what the scene needs, see types.rs
pub struct ScreenInput<'a> {
    grid: &'a Grid, cursor: Cursor, alt_screen: bool, title: &'a str,
    events: &'a [VtEvent],
}
```

### Raw frame

Id 0, the whole screen, always present, `origin = (0, 0)`. Plain text,
find (literal or regex), cell styles, cursor and cursor trail (last 256
`(time, col, row)` samples). Usable 250 ms after a resize or an alt-screen
switch, immediately otherwise.

`Grid::row_stamp(row)` changes at every write to the row; a clone is
another grid. `Screen::scan` reads only rows whose stamp changed, then
compares cell hashes: a write that changes nothing is still no change.

### Extended frame

A sparse buffer of lines addressed by `i64` frame rows, each line a run of
cells starting at an `i64` frame column, plus the view: screen rect and
origin. Each update compares the previous view content with the new one:

1. **Scroll**: the vertical shift `dy` that aligns the most rows (blank rows
   do not vote, rows unique in the view weigh more). Accepted when it
   beats `dy = 0` clearly and aligns at least `max(2, 30 %)` of the
   non-blank rows. `VtEvent::Scroll` inside the rect seeds the candidates.
   Fewer are enough when every row that could align does (two or more,
   each unique in the view) and none stayed: a page with an overlap
   (vim `ctrl+f` keeps two rows).
   Rows that stay put while the rest shifts are chrome: the scroll band is
   the largest run of rows that moves, learned over time. Rows inside a
   region the emulator scrolled are not top chrome.
   **Feed**: no row aligns, but the emulator counted the scroll. The
   distance is trusted when the rows went into the host scrollback (main
   screen), or when the screen was fed as a tape: one direction, fewer
   lines than the scrolled region has rows, no clear in the last 100 ms.
   Then every line that went through is on screen before or after. A
   pager's page down or up is such a feed (`less`, `man`, `more`: one
   line less than the screen). A pager paints a jump by a clear, by
   cursor addressing, or by feeding a whole screen or more: not a feed.
   Two to four pages fed in one burst (a key held) are a feed: a page
   is the region less its bottom chrome, so their sum is not a jump's;
   the rows that went through unseen stay unknown. Feeds that are
   pieces of one write and sum to the region or more, not to whole
   pages, are one jump: the rows are looked up, else an island. A
   piece is told by the last row once bottom chrome is known: a feed
   that is whole ends on the prompt as it was before, a piece does not
   and the next is waited for 100 ms (a page then part of the next, a
   wheel flick: feeds, however close). Without bottom chrome, pieces
   are feeds less than 10 ms apart.
   Under a feed, the last rows that did not travel are bottom chrome:
   those of the screen before when fed forward, of the screen after
   when fed backward. A blank last row does not vote (a page cut before
   its prompt); a last row erased alone in the observation before (a
   prompt taken away when the key comes) votes as it was. On the
   alternate screen the first such vote is believed: the prompt row is
   chrome from the first page. Elsewhere two are needed.
   **Page asked**: `pageup`, `pagedown` (`CSI 5 ~`, `CSI 6 ~`) or a
   wheel notch up or down, with no modifier, among the bytes on their
   way to the app (host keyboard, `input.send`, `input.click`, the
   input of a tape) is a hint for 300 ms: `Frames::paged`. A key is for
   every pane, a notch for the pane at its cell. When no rule above
   placed a change that left fewer than 40 % of the rows where they
   were, the two views are stitched: the least shift that way under
   which every row that could align does, blank rows included. One
   aligned row is enough when it tells: unique in the view before and
   after, 4 glyphs or more. Where no chrome is known, up to 2 rows at
   an end may differ (chrome not learned yet), fewest first; they are
   learned as chrome by the scroll. No stitch: the hint is given up,
   the rules below apply as without it.
2. **Horizontal scroll**: same on columns when rows changed with `dy = 0`.
3. **Splice**: the top aligns at one shift and the bottom at another. `k`
   lines were inserted or deleted at the seam; the buffer is spliced and
   the rows below move.
4. **Jump**: nothing aligns. The new rows are looked up in the buffer by
   line hash; the origin with the most votes wins. Otherwise a line-number
   gutter (increasing integers at the left of consecutive rows), a
   plugin `view_hint`, or a status row gives the absolute row. Otherwise
   a new island is allocated far below the known extent; when a later
   scroll shows an island touching another, they are merged and what is
   fixed on their rows, remembered or only on screen, is translated
   (`shift`).
5. **Edit**: none of the above. Visible lines are rewritten in place.

Status row: `line N` or `lines N-M` on the last row of the pane or the
row below it, under the cursor, starting in standout, on the alternate
screen (`man`, `less -M`). It gives absolute rows and is bottom chrome.
It is the weakest witness: after the gutter and the plugin. When it moves
less than the rows did it counts file lines, not screen rows (wrapped
lines): it is not read any more for that frame.

Share: `(END)` at the end of the last row of the pane, or a percentage
as its last word (`45%`, `--More--(20%)`), the cursor on that row. An
estimate, never a hint. An island first shown with a share is put among
the others in the order of their shares, when a slot (`ISLAND_GAP`) is
free between them, else below as before; within its slot at the
estimated row, when the length of the document is known: rows and a
share seen together on the rows that start at 0, the largest share
kept. Islands stay a slot apart whatever the estimate, and are merged
exactly when walked into. Nothing is estimated under a hint.

A hint that says further than a scroll moved, or the other way, makes the
scroll a jump to the hinted row: a jump fed in two bursts looks like two
scrolls.

A pane wiped (one non-blank row or none) starts an island. When the
rows painted next are remembered elsewhere (half of them, three or more),
the view is there and the empty island is given back: a clear and its
repaint may come in two bursts.

Islands: at most 8 per frame; the one shown least recently is forgotten
with its lines. `extent` in the frame info, and `frame.text` without a
range, are those of the island on screen. Rows placed by a hint within
50000 rows of an island belong to it. A splice moves the rows of its own
island only.

The origin follows at once (sprites move in the burst that scrolls).
Content enters the remembered buffer once it has been unchanged for
`commit_ms` (150), so a half-drawn screen is not remembered. A row that
leaves the view is remembered on the way out, unless it came less than
10 ms before: it was on its way through (the marker of a pager's jump).

### Dynamic frame

Segments the screen into panes, each with an extended frame.

- **Separators**: vertical runs of border glyphs (`│ ┃ ║ | ╎ ┆ ┊` and
  junctions), horizontal runs (`─ ━ ═ -` and junctions), and bars (a row
  whose background or inverse attribute is uniform across the rect: status
  lines, tab bars).
  A bar is a row that one backdrop, not the default, covers (nine cells
  in ten) while the rows above and below show another. Such a row is an
  entry of a table, not a bar, when a row next to it that is no bar has
  its shape: 6 word edges or more (starts and ends) in the same cells
  with the same class (digit, letter, same sign), six in ten of those of
  the row that has fewer. A header of letters over figures stays a bar.
  A bar that moves
  without taking its text along is the highlight of a list: bars are not
  believed in that list for `distrust_ms`.
- **Boxes**: closed rectangles of border glyphs with corners; the interior
  is a pane.
- **Panels**: rectangles of one backdrop that is not their surroundings',
  without border, at least a pane in size and narrower than the rect they
  float in (a modal, a prompt box, a sidebar). A row belongs to a panel
  when it shows the panel's colour at both edges and nothing of the
  surrounding backdrop between them. A panel is a pane, as a box.
- **Guillotine**: a rect is split by a separator that spans it; recursion.
  tmux and vim layouts are of this form.
- Leaves below `min_pane` (3 rows, 8 columns) are merged into chrome.

A layout is the set of pane rects. Every pane of a new layout is a
**candidate**; it becomes **stable** after `settle_ms` (default 1500,
range 1000 to 3000) without structural change, and only then is usable for
drawing. A separator that moves with a detected scroll was content: the
pane is demoted and merged back.

Identity. Known layouts and their frames are kept when they leave the
screen (**inactive**). A pane of a new layout is matched against inactive
frames of the same rect: plugin `frame_key` first, then the share of view
rows found in the remembered buffer. Above the threshold the frame is
attached again, with its sprites; below, a new one is allocated. A
whole-pane change with no alignment, no buffer hit and no matching inactive
frame is a jump when the chrome around it is unchanged, a new frame when
it changed too.

A segmentation that differs from the current one first only suspends the
panes it touches (not usable, same burst). It replaces the layout after
`flap_ms` (100); if the old one returns sooner the panes resume without
penalty. A resize commits at once.

Frame events: `layout`, `added`, `attached`, `stable`, `inactive`,
`dropped`, `scroll {frame, dx, dy}`, `shift {frame, from, to, dy}`, `jump`,
`rect`. After a `shift` (splice, island merge, renumbering) the scene
translates what is fixed on those frame rows. A `scroll` needs nothing:
the origin has moved.

Further rules, from real apps:

- The alternate screen has its own frames; those of the main screen come
  back when it is left.
- A key given by a preset for the whole screen (a tmux window) prefixes
  the keys of its panes. Presets are looked for when two rows or more
  changed, when one row changed that is not the row that had changed
  alone the last time (a paint in pieces: the rows, then a ruler), when
  the title or the layout changed, else once a second; a
  preset found is held 4 s and asked (chrome, hint, key) on every change.
  A preset that knows the whole screen may segment on any change.
- A pane that leaves at a layout change and a new one that overlaps it,
  of the same key, with fewer than two rows of text to compare (an
  empty shell resized): the same frame, when it is the only such pane.
- Advice asked of the presets for a pending layout is kept until the
  layout is committed or replaced; ticks do not clear it.
- When nothing aligns, the emulator's scroll counts are trusted only if
  rows entered the host scrollback (a shell printing a lot at once).
- A pane replaced whole is a monitor when the cells were rewritten where
  they are (no clear, no scroll in the burst), no cursor shows in the
  pane, and the rows kept their shape: on average 30 % of the cells keep
  their glyph and 70 % their class (digit, letter, same sign). Failing
  that, when it was replaced twice within 3 s; or, a cursor showing,
  three times at even intervals (one part in ten) with the cursor on
  the same cell and no scroll nor jump between: two islands are spent,
  then it is a monitor (`watch -n 5`). A monitor is rewritten in
  place: every change is an edit of the rows in view, no frame is spent,
  no island. It ends on a clear, or on a change of half its rows that is
  of another shape. A scroll the emulator counted and the rows confirm
  (nine in ten) is still a scroll. A preset declares one with
  `Tuning.monitor`.
- Rows of a pane under a smaller pane of the last segmentation (a
  palette, a modal) are not read while they are: they keep what they
  showed and do not vote. Never seen before (a pane first seen under
  an overlay), they are blank until uncovered.
- A hinted view that contradicts what is remembered is another document:
  another frame; the first is found again by content.
- `find`: a literal is searched in the row as it is; for a regular
  expression trailing blanks are not text.

### Heatmap

Per frame, in view coordinates, per cell:

- `activity`: EWMA of change events, time constants 2 s and 60 s. An
  event is a visible change: the cell does not look as it did at the last
  update (`Cell::looks_like`). Being written is not an event: a clear of a
  clean area, an identical redraw, another pen on a blank count for
  nothing. A change undone within 150 ms never happened (a clear in one
  burst, the same text again in the next).
- `occupancy`: EWMA of foreground (`Cell::has_ink`), 5 s. A background
  colour does not occupy.
- `still`: seconds without a visible change, from 0 when the frame is
  first watched or resized.
- `safe = (1 - activity) * (1 - occupancy)`. Exposed as digits 0 to 9.

The backdrop of a frame is the `Cell::backdrop` most of its cells have.
Class of a cell, exposed as a letter:

| class | letter | meaning |
|---|---|---|
| `hot` | `h` | changed on screen within 10 s |
| `text` | `t` | foreground that does not move |
| `panel` | `p` | no foreground, a backdrop other than the frame's |
| `free` | `.` | no foreground, the frame's backdrop |

A panel is background of another colour: not occupied, as safe as a free
cell.

Idle: `score` is the share of the view's cells that are not hot and have
`still >= 10 s`; text that does not move is static. `idle` is `score >=
0.8`. `free` is the share static and without foreground. All three are
computed at the time of the request: time passes without a tick.

`debug overlay heat`: dark backgrounds only. Red for hot (brighter when
busier), blue for static text, green for free, violet for a panel; the
last three brighten until the cell has been still for 10 s.

The heat is lazy. A row is brought up to date when the screen changed on
it; otherwise it is read as it would stand at the asked time (decay
composes). An update or a tick without a visible change costs nothing
per cell. The backdrop counts are kept per row. A pane that missed a
scan, or whose rect moved, is read whole again.

### Placement

`place(frame, w, h, prefer, taken)`: the `w x h` rect of the view with the
best mean `safe`, plus a bias for `prefer` (nine positions and `any`),
never overlapping `taken`. A placed sprite moves only when another spot is
better by a margin for `replace_ms` (2000): no jitter.

### Pool and gating

A sprite is drawn only on a usable frame. A structural change hides the
sprites of the frames it touches in the same burst; they return when the
frame, or the frame that inherits its identity, is stable again.

## ptyrc-core: scene

```rust
pub struct Scene;
impl Scene {
    pub fn add(&mut self, owner: OwnerId, spec: SpriteSpec, now: Duration)
        -> Result<SpriteId, SceneError>;
    pub fn update(&mut self, id: SpriteId, patch: SpritePatch, now: Duration)
        -> Result<(), SceneError>;
    pub fn remove(&mut self, id: SpriteId) -> bool;
    pub fn clear(&mut self, owner: Option<OwnerId>);
    pub fn drop_owner(&mut self, owner: OwnerId);   // keeps `persist` sprites
    pub fn list(&self) -> Vec<SpriteInfo>;
    pub fn tick(&mut self, now: Duration, surfaces: &dyn Surfaces);
    pub fn tick_on(&mut self, now: Duration, base: &Grid, surfaces: &dyn Surfaces);
    pub fn next_wake(&self) -> Option<Duration>;
    pub fn compose(&self, base: &Grid, surfaces: &dyn Surfaces) -> Grid;
    pub fn register_effect(&mut self, name: &str, make: EffectFactory);
    pub fn set_host_colors(&mut self, host: HostColors);
}
```

`set_host_colors`: what `Color::Default` shows; `#e5e5e5` on `#000000`
until told. `alpha`: opacity, `0..=1`; absent: opaque, colours written
as given. Under 1 the colours are mixed with those below and written as
RGB (palette colours through the xterm table, `default` through the
host colours).

Sprite, as JSON (the wire form; serde on the core types):

```json
{
  "frame": 0,
  "anchor": {"at": [x, y], "space": "frame"},
  "content": {"rows": ["text", "..."], "style": {"fg": "red"}},
  "frames": [{"rows": ["..."], "ms": 100}],
  "loop": true,
  "layer": "back",
  "blend": "normal",
  "alpha": 1.0,
  "z": 0,
  "ttl_ms": null,
  "persist": false,
  "motion": {"vx": 0.0, "vy": 0.0, "ax": 0.0, "ay": 0.0, "bounce": false},
  "effect": {"name": "confetti", "params": {}}
}
```

- Defaults: `frame` raw; `anchor` `{"at": [0, 0], "space": "view"}` (`at`
  given without `space` means `frame`); `loop` false: an animation plays
  once and the sprite is removed; frame `ms` 100.
- `size: [w, h]`: canvas of an effect; default the frame's view.
- `motion`: cells a second (`vx`, `vy`) and a second squared (`ax`, `ay`).
  The sprites that move do so together, 30 times a second, whatever else
  ticks the scene. A sprite that moves changes at those steps only: the
  frames of its animation and its end (`ttl_ms`, the last play) wait for
  the next. At rest, a frame or a lifetime that ends less than 16.5 ms
  after another waits for that long and ends with those then due: many
  animations out of phase ask for 60 ticks a second at most. An effect
  that draws the picture it drew, and a tick between two steps of motion,
  leave the scene clean (`Scene::dirty`).
- `frame`: an id, or `"raw"`, `"active"` (pane holding the cursor),
  `"largest"`, `"quietest"` (least mean activity), `"idle"` (highest idle
  score, then most free, then largest). A name is resolved when the sprite is added.
- `anchor`, one of:
  - `{"at": [x, y], "space": "frame" | "view"}`: fixed in the frame (moves
    with scrolling) or in the view (HUD). Negative `view` coordinates count
    from the right and bottom edges.
  - `{"text": "flower", "regex": false, "nth": 0, "side": "right" | "left"
    | "above" | "below" | "over", "gap": 1}`: next to a match, re-resolved
    when the frame content changes; hidden while there is no match.
    `"slide": true` (default): while the row of the match is in the view,
    the sprite moves along its centred axis (`left`, `right`: rows;
    `above`, `below`: columns) to stay whole inside the view, never onto
    the match; `false`: strict centring.
  - `{"auto": {"prefer": "top-right"}}`: placement by heatmap.
  - `{"cursor": {"dx": 1, "dy": 0}}`: follows the cursor.
- `content`: `rows` (strings; a space is transparent unless `"opaque":
  true`) with one `style`, or `cells`: rows of runs `[{"t": "ab", "fg":
  ..., ...}]` for per-run styles, or `grid`: rows of cells, each row a
  base64 string. `frames` instead of `content` for an
  animation; `loop`: `true`, `false` or a count; the sprite is removed
  after the last frame of a finite animation.
- `grid`: a cell is 16 bytes, little-endian, the canvas cell of
  `ptyrc-box` (`rust/ptyrc-box/README.md`): the scalar (`u32`, 0: a
  hole), `fg`, `bg` (4 bytes: `[0,0,0,0]` absent, `[1,0,0,0]` default,
  `[2,i,0,0]` palette, `[3,r,g,b]`), attributes (`u16`: 1 bold, 2 dim,
  4 italic, 8 underline, 16 inverse, 32 strike, 64 blink), repeats
  (`u16`: the cell that many times more). The width: the longest row;
  a row at most 4096 cells. A value goes through the glyph filter: a
  control character or no scalar is a space, a hidden character a
  hole; a glyph of no width is a space; a wide glyph takes the next
  cell, a space in the last column. A space is a hole unless `opaque`
  or a `bg`; `style` gives what a cell leaves absent.
  `draw.update {id, rows: {"y": row}}` redraws those rows of what the
  sprite shows (a `content`, not `frames` nor an effect), each as a
  row of `grid`, no wider; a shorter row leaves holes. Not with
  `content`, `frames`, `effect`.
- A canvas (`rows`, `cells`, `grid`, a frame, an effect's `size`) is
  2^20 cells at most, width times height, the widest row giving the
  width: four times a 512x512 screen. Past it the request fails.
- `style`: `fg`, `bg` (colour name, `0..255`, `"#rrggbb"`, `"default"`;
  absent: inherit the cell below), `bold`, `dim`, `italic`, `underline`,
  `inverse`, `strike`, `blink`.
- `layer`: an integer other than 0, or `"back"` (-1), `"front"` (1). See
  Layers. Absent: `back`; `front` for a tint.
- `panel`: a colour. The sprite is on the app's panel of that backdrop:
  drawn only in the cells whose backdrop is that colour, in any layer.
  See Layers.
- `blend`: `normal`; `tint` (keeps the glyph below, applies the style).
  `over` and `behind`, names of the first draft, are read as `normal`
  with the layer `front` or `back` when none is given.
- `z`: order inside a layer.
- `effect`: a native generator in place of `content`; it owns the sprite's
  cells every tick. Built in: `confetti`, `sparkle`. Plugins add more.
  See Effects.
- A sprite belongs to the connection that added it and dies with it unless
  `persist`. `ttl_ms` bounds its life in any case.

Sprites are clipped to the view rect of their frame. `compose` goes through
`Grid::put`.

`Scene::list_on(base, surfaces)`: `list` plus `visible` (a glyph inside
the view of a usable frame) and `covered` (back layers: share of the
glyphs in view under app cells with ink; 0 in front).
`Scene::forget_rows` (`FrameEvent::Forgotten`) and `Scene::drop_frame` remove the
sprites fixed on forgotten rows or on a forgotten frame and return their
ids; a text anchor on those rows only loses its held match.

A finite animation and an effect start their clock when the sprite is
first drawn: added on a frame that is not usable yet, or on a text that
is not there yet, they wait. `ttl_ms` counts from the add in any case.

### Effects

```rust
pub trait Effect: Send {
    fn render(&mut self, t: Duration, canvas: &mut Canvas) -> bool;
    fn looks(&self) -> Looks { Looks::No }        // No, Cells, Heat
    fn look(&mut self, under: &Under) {}
    fn tune(&mut self, params: &Value) -> Result<(), String>;
    fn shift(&mut self, from: i64, to: i64, dy: i64) {}
    fn period(&self) -> Duration;                 // 50 ms
}
impl Under<'_> {
    pub size: (u16, u16); pub cursor: Option<(u16, u16)>;
    pub origin: (i64, i64);
    pub fn cell(&self, x, y) -> Option<&Cell>;
    pub fn ink(&self, x, y) -> bool;  pub fn inked(&self) -> Vec<bool>;
    pub fn heat(&self, x, y) -> Option<Warmth>;   // class, still, activity
    pub fn row(&self, y: i64) -> Option<Vec<bool>>;
}
```

- `Scene::tick_on` is `tick` with the app's grid: an effect that looks
  (`Looks::Cells`) is shown, before each render on a usable frame, the
  app's cells under its canvas. `Under` borrows the grid: nothing is
  copied, nothing is read for an effect that does not look. `tick`
  alone shows nothing.
- Cells are those of the screen, a canvas cell each: a tab or a wide
  glyph shifts nothing. `ink` is `Cell::has_ink`, true for both halves
  of a wide glyph. A canvas cell outside the view of the frame (a
  `size`, an anchor, a scroll) shows nothing.
- `origin`: frame position of the canvas cell `(0, 0)`. When it changes
  (the app scrolled under a canvas fixed in the view) the effect is
  shown and rendered in the same tick, off its period: what it keeps
  on frame rows moves with the text in the burst that scrolls.
- `Looks::Heat`: also the heat of those cells (`Surfaces::heat`), read
  again every 200 ms at most.
- `row(y)`: ink of the canvas columns on a row above (negative) or
  below the canvas and out of the view, as the frame remembers it
  (`Surfaces::ink_row`: a remembered character other than a space);
  `None` in the view or when not remembered.
- `shift`: rows `from..=to` of the frame moved by `dy` (a splice, an
  island merge; `Scene::shift`). The effect moves what it keeps on
  them, and is shown and rendered at the next tick, off its period.
- `tune`: new parameters for a running effect; its state is kept. An
  effect that does not implement it refuses. `confetti` takes
  `duration_ms` and `origin` (the pieces keep their flight); `sparkle`
  takes `count`, `colors`, `life_ms`, `duration_ms`; any other key is
  refused.
- `confetti` params: `count` (64), `colors`, `duration_ms` (3000),
  `origin` (`[x, y]` on the canvas; a third down the middle), `spread`
  (speed scale, 1), `seed`, `shape`: `fan` (upwards, wider than tall;
  the default), `ball` (every direction, every speed), `ring` (every
  direction, one speed), `star` (five points), `fountain` (a narrow jet
  upwards).
- `Canvas::put_faded(x, y, text, style, opacity)`: a glyph with its
  own opacity, multiplied by the sprite's `alpha`.

`draw.update {id, effect: {name, params}}`: the running effect of that
name is tuned (`bad-params` with the effect's words when it refuses,
nothing changed); another name, or a sprite with a content, starts that
effect in place: frame, anchor, layer and `size` are kept. `draw.ext`
with `id` does the same when the extension draws an effect. `ptyrc
draw effect --id SPRITE NAME [JSON]`.

### Layers

A sandwich. The app is layer 0. Sprites of negative layers are behind
it, sprites of positive layers in front. Paint order is `(layer, z,
id)`. The default is behind: the app's text stays in front of what is
drawn. Names: `wallpaper` (-100), `back` (-1), `front` (1), `hud` (100);
an integer between two names is a layer between them; `app` and 0 are
refused.

`layer.define {name, z}` declares a name for the session, every client
included, until the driver exits; `layer.list` and both answers:
`{"layers": [{name, z}]}`, back to front. Refused: a fixed name, `app`,
an integer, `z` 0, more than 64 names. Declared again a name moves; the
sprites already there keep their place. A name is replaced by its `z`
when a sprite is put or updated; an unknown name is `bad layer`, with
the names as a hint.

Background and foreground are those of `ptyrc-vt`: `Cell::has_ink()`,
`Cell::backdrop()`.

Back layers are flattened among themselves first (a nearer glyph
replaces a farther one; a glyph without `bg` keeps the colour of the
layers behind it), then seen through the app, cell by cell:

- A back glyph shows where the app cell has no ink. A wide glyph needs
  two such cells with the same resulting style; otherwise it is not
  drawn, by halves neither.
- A back colour (`bg`) shows where the app's backdrop is the default
  one and the cell is not inverse. An app glyph there keeps its text,
  its foreground and its attributes, and stands on the sprite's
  background: a true sandwich. A wide app glyph takes the colour behind
  its head.
- Another backdrop is the app's and wins: a panel of another colour, a
  status bar, inverse video. A back glyph is still seen through its
  cells without ink, on the app's colour; a back `bg` is not seen there.
- On a panel (`panel`: the backdrop named): the sprite is clipped to
  the cells of that backdrop, inverse ones included. Its opaque `bg`
  replaces the panel's colour in the cells that are not inverse; a
  glaze is mixed with it. Without `panel` an opaque back colour never
  shows under a panel.
- A `tint` behind the app is a colour of background only.
- With `alpha`, a back `bg` is a glaze: mixed with the opaque back
  colour or the host's default where the app left the background, with
  the app's backdrop where it chose one (a panel); inverse cells stay
  the app's. A back glyph's `fg` is mixed with the background it stands
  on; on an inverse cell that is the app's foreground, and the cell
  stays inverse.

With back layers alone, every app cell with ink keeps its glyph, its
foreground and its attributes, and every backdrop the app chose is
kept, but the one a sprite names as its `panel`; inverse cells are
kept in any case (tested as a property).

Front layers go over whatever is below, app text included: a space is
transparent unless `opaque`; a glyph without `bg` keeps the colour
below it. A front `tint` recolours the app's glyphs. With `alpha`, a
front glyph's `bg` is mixed with the background below and its `fg` with
the result; a blank with a `bg` is glass: the glyph below stays, both
its colours mixed. A `tint` mixes each colour with the one it replaces.
A wide glyph below has one style: glass or a tint over its head mixes
both halves, over its other half alone none.
A wide front glyph without `bg` over two backdrops is not drawn.

The reference apps follow: confetti and sparkles are behind the text
(`ptyrc-app confetti --front` brings the confetti over it), the clock is
in front.

A scene of four layers:

```
ptyrc draw text --layer -2 --bg 17 --opaque ...    static background
ptyrc draw text --at 4,2 '<*//><'                  a drawing in front of it
                                                   the app's text
ptyrc draw text --layer front --auto top-right ... a display in front of all
ptyrc draw text --layer wallpaper --bg '#804000' --opaque --alpha 0.4 ...
```

## ptyrc-core: widgets

A widget is a small window a client keeps on screen: a content in a
border. The client says what; the driver says where, in which size, and
when it moves. Clients share the screen: their widgets pave it.

- **Variant**: one way to show a piece of information: a `name`, an
  inner `size` `[w, h]`, a content of that size.
- **Tag**: names the information. The variants of a tag show the same
  thing, laid out for different sizes.
- **Widget**: a tag shown. At most one of its variants at a time, in a
  border, as one sprite of the scene owned by the client's connection.

```rust
pub struct Widgets;
impl Widgets {
    pub fn new(cfg: WidgetConfig) -> Widgets;
    pub fn register_border(&mut self, name: &str, border: BorderSpec);
    pub fn borders(&self) -> Vec<String>;
    pub fn declare(&mut self, owner: OwnerId, decl: Declare)
        -> Result<Vec<String>, WidgetError>;
    pub fn show(&mut self, owner: OwnerId, show: Show)
        -> Result<WidgetId, WidgetError>;
    pub fn set(&mut self, owner: OwnerId, set: Set) -> Result<(), WidgetError>;
    pub fn hide(&mut self, owner: OwnerId, id: WidgetId) -> bool;
    pub fn drop_owner(&mut self, owner: OwnerId);
    pub fn hide_owner(&mut self, owner: OwnerId, hidden: bool);
    pub fn touch(&mut self);                      // the screen changed
    pub fn tick(&mut self, now: Duration, base: &Grid,
        cursor: Option<(u16, u16)>,               // when it shows
        surfaces: &dyn Surfaces, scene: &mut Scene) -> Vec<WidgetInfo>;
    pub fn next_wake(&self) -> Option<Duration>;
    pub fn list(&self) -> Vec<WidgetInfo>;
    pub fn info(&self, id: WidgetId) -> Option<WidgetInfo>;
}
```

No clock inside. `tick` lays out, adds, updates and removes the sprites,
and returns the widgets whose info changed (one `widgets` event each).
The driver touches on every burst, resize and frame change, and ticks
before the scene is ticked and composed: a widget moves in the same
repaint.

### Declared, shown, set

- `widget.declare {widgets: [{tag, name, size, content}], border}`:
  the collection of the connection. A tag declared again has its
  variants replaced; a widget of it is laid out again; a variant of
  the same name and size, given no `content`, keeps its own. `name`: `WxH`
  when absent, unique in the tag. `content`: optional, the member of a
  sprite (`{"rows": [...], "style": {...}}`, `{"cells": [[run, ...],
  ...]}` or `{"grid": [...]}`); a `grid` is taken as the `cells` it
  spells, a run a cell (a hole: a blank). Limits: 64 tags a connection, 16 variants a tag,
  inner sizes from 1x1 to 200x60. Answer: `{"tags": [...]}`, every tag
  of the connection, in order of first declaration. Nothing is applied
  on error.
- `widget.show {tag, frame, prefer, fill, margin, title, border, layer,
  modal}`: one
  widget per connection and tag; shown again, the same widget with the
  new options, those absent at their defaults. `frame`: an id or a
  name, resolved once, at the call (`raw`). `prefer`: as for `auto`
  (`any`). `fill`: `0.1..=1` (0.5). `margin`: cells kept from the
  edges of the view, `0..=4` (`WidgetConfig::margin`, 1; 0: flush); see
  Layout. `title`: the tag when absent;
  `""`: none. `layer`: `back` when absent (`hud` for a modal), a
  declared name allowed. `modal` (false): see Modal. It
  is laid out at once: the answer `{"widget": info}` is placed when a
  room is there.
- `widget.set {id, variant, content, title}`, `content` and `title`
  optional, one at least: the content of one variant (`variant` absent:
  the one shown; `not-usable` when none is), kept by the driver; and,
  or, the title. A variant never set is blank.
- `widget.hide {id}`: the widget goes; the declaration stays.
- Params: a member given as null is absent; an unknown member is
  refused (`bad-params`).
- A widget dies with its connection. A widget id that is not one of
  the connection's: `no-sprite`, `no such widget: N`, the hint naming
  the connection's widgets.

Content is clipped to the inner size and padded with blanks; a wide
glyph cut by the right edge is a blank. The inside is opaque: a cell
without `fg` or `bg` gets the default one, nothing of the layers behind
shows through. The app's text does: the default layer is `back`, a
widget never hides what the app writes.

### Borders

One cell thick, dim. The title is on the bottom edge, between the
corners: `before`, the title, `after`, up to the cell before the
corner (`side` bottom, `align` right): `└─── clock ┘`. Room: the
cells between the corners less `before` and `after`. Cut with `…` when it does not fit, absent
(with `before` and `after`) under 3 cells of room. The edge keeps its
pattern on both sides of the title. The title is not dim.

`border`: a preset name, or an object: `{"base": NAME, "corners":
"┌┐└┘", "top": "─", "bottom": "─", "left": "│", "right": "│", "style":
{...}, "title": {"side": "top" | "bottom", "align": "left" | "center"
| "right", "before": " ", "after": " ", "style": {...}}, "chase":
{"len": 3, "ms": 80, "runs": 1, "style": {...}}}`. `base`: the preset the other members
replace (`plain`), a member of `title` each; `style` replaces the
whole style. An edge is a pattern, one glyph or several, repeated
along it from the top or the left; glyphs of one cell only; four
corners and four edges, or none at all. An unknown member: `bad
border`. Given at `widget.declare` it is the connection's default
(absent: kept); at `widget.show`, the widget's.

Presets of the core: `plain` (thin, square, dim; the default), `round`,
`heavy`, `double`, `ascii`, `alert` (heavy, bright yellow, bold, not
dim, the title too; a bright white chase: `len` 6, `ms` 50, `runs` 2),
`none` (no border, no title: the outer size is the inner one). A draw extension adds presets
(`DrawExt::borders`); `widget.borders` lists the names, the core's
first. Extension `borders`: `painting` (gilt double frame, ticks along
the edges), `baroque` (bronze, crossed corners, studded edges), `mat`
(a pale mount of half blocks), `sketch` (dashed, rounded, dim).

`chase`: `runs` runs of `len` border cells in that style (it replaces
the border's), evenly spaced, go round the border clockwise, a cell
every `ms` (20 to 10000; `len` 64, `runs` 16 at most; `len` 0: none),
under the title. Played by the driver: the cell reached is the time
over `ms` (`ChaseSpec::step`), no state; `next_wake` names the next
step while a chased widget is drawn on a usable frame, and only then.
A step is one content update of the sprite; no look.

### Layout

In screen cells. Widgets are laid out one at a time, the oldest first;
each one placed is an obstacle to the next.

- **Open cell**, for a widget: inside the view of its frame; no ink in
  the app's grid; not of class `panel`; no visible change for
  `quiet_ms` (1000); not on the row of a visible cursor; not under
  another widget placed.
- **Room**: a maximal rectangle of open cells (histogram and stack,
  O(cells)).
- A variant fits a room that holds its outer size and `gap` (2
  columns, 1 row) on every side but those on an edge of the view: a
  widget keeps the gap from text, from other widgets, from the cursor
  row.
- **Margin**: the outer rectangle (the content for `border: none`)
  keeps `margin` cells (1) from every edge of the view: a side of a room
  keeps the larger of its gap and what the margin asks there. 0:
  flush. Never dropped: no room with it, the widget is hidden as any.
- In a room: of the variants that fit, the one whose outer area is the
  nearest to `fill` of the room's; the larger on a tie. In the room
  less its gaps and margin it is on the side `prefer` names (`top-right`: the
  top right corner; `top`: the top, centred), centred for `any`.
- Of the rooms: the one that gives the largest variant (outer area);
  then the nearest to `prefer`, when not `any` (the widget's centre to
  the point named, each axis over the view's size); then the largest;
  then the topmost, the leftmost.
- No room for any variant: a widget placed in the same frame, not
  pressed, the largest first, takes a smaller variant, laid out as a
  new one: the largest that lets this one in. Both move in the same
  look. None does: the widget is hidden until a room opens.

A placed widget stays where it is, as it is, unless shrunk for
another:

- **Pressed**: an app cell under its outer rectangle has ink, or the
  rectangle is no longer whole inside the view less its margin (the
  view shrank). Seen at the first tick
  after a change. It stays drawn (the text shows over it). Pressed for
  `evict_ms` (300), it is laid out again as a new one: elsewhere,
  smaller, or hidden.
- **Grown**: at each look, when a layout as a new widget, its own cells
  counted open, gives a larger variant (outer area), and the same one
  in the same place for `replace_ms` (2000) of looks, it moves there.
  Never for a variant of the same size or a smaller one: no jitter.
- A look: when the screen, an obstacle or a declaration changed
  (`touch`), `look_ms` (250) apart at least; at once after
  `widget.show`; and when a timer is due: an eviction, a move, the
  first cell, otherwise open, that turns quiet. A quiet screen costs
  nothing.

### Modal

`widget.show {modal: true}`: a widget that must be seen (the manager).

- Layer `hud` when none is given: border and inside are opaque, in
  front of the app's text.
- Laid out as any widget, in a room. No room for any variant: it is
  put **over** the text, with no look at the other widgets: the
  largest variant whose outer size and the gap, at least the margin,
  on both sides fit the view; none: with the margin alone; none: the
  largest that fits the view, flush; none: the smallest, clipped by
  the view. In the view less what is kept, on the
  side `prefer` names, centred for `any`. The cells of the gap around
  it (as far as the view goes) are blanked, opaque, by the same
  sprite: the blackout moves and goes with the widget. In a room
  there is no blackout.
- It stays: never pressed, evicted, grown, nor shrunk for another,
  and it shrinks none; text written under it is hidden. Laid out
  again only when the view of its frame changes size, its declaration
  changes, or it is shown again.
- It is an obstacle to the others; a widget under a modal or its
  blackout is pressed, and evicted after `evict_ms`.
- Info: `"modal": true`, `"over"`: put over the text.

### Asking and focus

Decided with the owner, 2026-11-17 (`plan/interview.md`). An
**interactive** widget takes keys of the host keyboard. The app says
its widget asks; the user gives it the keyboard; the driver routes the
keys. An app never takes the focus by itself.

- **Asks**: `widget.ask {id, quiet, escape}`. The widget is one the
  user can focus. `quiet` (false): it does not wait for an answer (a
  note that can be edited); else it is **loud**: a question. Asked
  again: the options change, its place in the order is kept. Kept when
  the widget is shown again; over with `widget.release {id}`,
  `widget.hide`, the connection. Answers: `{"widget": info}`, `{}`.
- **Focused**: one widget of the session at most. Every key of the
  host keyboard is an `input` event for its connection alone,
  subscribed or not: `{"key","bytes","widget":id}`, named as under
  `input.grab`; nothing reaches the app. A bracketed paste is
  `{"widget":id,"paste":TEXT}`, one a read, the marks left out: no
  escape key, no pair in it. Mouse reports and focus reports (1004)
  are no keys: they go where they went. An unfinished end of a read
  (a lone ESC, an open sequence) waits 25 ms for its rest. Keys typed
  by `input.send {host: true}` are the host's (`ptyrc attach` sends
  so): a widget is answered from afar, and in tests.
- **Order**: the loud ones, then the quiet ones, each by the time
  they first asked. A widget that cannot be drawn is not in it: its
  owner is paused, its frame is not usable (the raw frame always
  counts as usable here: a widget on it can be focused from the
  start, and is drawn when the screen settles). One hidden for want
  of a room is; one not yet looked at too.
- **The hotkey** (ctrl+t twice): not focused, the first widget of the
  order is; focused, the next one after it; past the last (or none
  asks) the focus is dropped and the pair is the manager's, as before:
  w1, w2, the menu, out. The pair while the manager runs and nothing
  is focused ends the manager. The hotkey is armed while a widget is
  focused, not under an `input.grab`. A lone ctrl+t goes to the
  widget, late. Keys before the pair in the same read go to who had
  the keyboard, those after to who has it then.
- **Escape**: `escape` at `widget.ask`, a named key that is not text
  (`esc`), matched by name, or false: none, every key is the
  widget's (`not-usable` with no hotkey: no way out). It drops the
  focus and reaches nobody; what follows it in the same read goes to
  the app. The widget still asks.
- **Close**: `close` at `widget.ask`, as `escape` (`ctrl+x`, or
  false: none; not the escape key: `bad-params`). Pressed while
  focused: the focus is dropped, the widget goes as by `widget.hide`,
  the key reaches nobody; the owner is sent `released` `close`. A
  `Dialog` is dismissed by it; a deck drops the widget
  (`Deck.drop`, `closed=`) and `Deck.run` ends with its last one:
  `ask` status 1, `note -i` that note gone.
- `widget.focus {id}`: the focus, by a request (any connection: a
  key binding of the user, a test); `id` absent: the next of the
  order, as the pair, null past the last (the manager is not
  started). `{"widget": info | null}`. A widget that does not ask or
  cannot be drawn, or a key grab held: `not-usable`. `widget.blur {}`:
  dropped. `input.grab` while a widget is focused: `not-usable`.
- The focus is lost on: the escape key (`escape`), the pair
  (`hotkey`), `widget.blur` or a focus given to another (`blur`), the
  owner paused (`pause`), the frame forgotten, the sprite removed by
  another connection, a replay rewound (`hidden`). The connection is sent `input`
  `{"widget": id, "released": REASON}`; a paused one reads the state
  in the snapshot at `app.resume`. None when it ends it itself
  (`widget.release`, `widget.hide`, its own `draw.remove`). While
  the frame is only not usable the focus is kept: the keys go on, the
  widget is hidden with its frame and comes back with it.
- `widget.ask`, `widget.release` on a widget of another connection:
  `no-sprite`. `ptyrc manage --overlay` run by hand while a widget is
  focused is refused its grab.
- **Look**, by the driver, the same for every app. Loud, not
  focused: the style of the border is `{fg: bright cyan}`, not dim,
  the title in its own style, bold. Focused, loud or quiet: bright cyan, bold, the title
  too, and a bright white chase (`len` 6, `ms` 50, `runs` 2) in place
  of the border's own. Quiet, not focused: its own border. The glyphs
  of the border are kept; a border `none` shows nothing.
- **Focused is zoomed**: gaining the focus, the widget is laid out
  again at once as a modal over the text, centred, whatever its
  options: the largest variant whose outer size and the gap fit the
  view, with the fallbacks of Modal; layer `hud` unless one was
  given. The blackout only when it is over text or other widgets
  (those are pressed, then evicted). While focused: never pressed,
  evicted, grown nor shrunk. The focus lost: laid out again as a new
  one, by its own rules and options.
- **Chevrons**: a widget that asks, not focused, shows `>>>` before
  its title (a blank between), when the room holds them and the
  whole title; else the title alone, as ever. One of the three is
  lit, bright white, bold, the next every 200 ms (`Chevrons::step`,
  the time over 200 ms, no state); the others bright cyan (loud), or
  cyan, dim (quiet). `next_wake` names the next step while such a
  widget is drawn, and only then. A border `none` shows nothing.
- Info: `"asks": null | "loud" | "quiet"`, `"focused": bool`; an
  event `widgets` when either changes. `session.info`: `"focus": id |
  null`.

Core: `Widgets::ask`, `release`, `focus`, `blur`, `focused`, `order`,
`next` (no keys there: the escape key and the routing are the driver's,
`ptyrc-server/src/focus.rs`, on the sorter of `grab.rs`).

CLI: `ptyrc focus [ID | TAG]` (none: the next; status 1 when none
asks, 4 for a tag that does not ask, 2 for a tag of several),
`ptyrc focus --none`. `ptyrc widgets`: a column `ASKS` (`loud`,
`quiet`, `focus`, `-`).

Python (`ptyrc`): `Widget.ask(quiet=False, escape=None)`,
`Widget.release()`, `Widget.asks`, `Widget.focused`, `Pilot.focus(id)`,
`Pilot.blur()`. The toolkit on top: see Python, `ptyrc.ui`.

### Hidden owners

`Widgets::hide_owner(owner, hidden)` (`app.pause`): the widgets of
that connection are not drawn (their sprites are removed; info
`hidden`, as one without a room), keep their place and variant, are
neither laid out nor pressed, and are no obstacle. Shown again: where
they were; laid out again when another widget took the place, pressed
as ever when text did. Contents set meanwhile are kept.

The widget's sprite: frame and layer as shown, anchored in view cells,
border and content in one `cells` content, owned by the connection.
Hidden with its frame (not usable), back with it. It is listed by
`draw.list`; removed by
`draw.remove`, `draw.clear` or with a forgotten frame, the widget goes
as by `widget.hide`.

### Events

Topic `widgets`: the info of a widget, when it changes: placed, moved,
another variant, hidden, gone.

Widget info: `{"id","owner","tag","frame","state":"placed"|"hidden"|
"gone","variant":name|null,"size":[w,h]|null,"rect":[x,y,w,h]|null,
"sprite":id|null,"title","border":name|null,"variants":[{"name",
"size"}],"modal":bool,"over":bool}`. `owner`: the connection. `frame`: null until a name is
resolved. `size`: inner, of the variant shown. `rect`: outer, screen
cells. `title`: as drawn, `""` for none. `border`: null for one given
as an object. Hidden or gone: `variant`, `size`, `rect`, `sprite`
null. The event's data is the info itself; `subscribe {snapshot}`
sends one per widget.

## Apps and the manager

Decided with the owner, 2026-11-13 (`plan/interview.md`). An **app** here
is a client program of the session, not the wrapped program.

### The table

The driver keeps a table of apps (`ptyrc-server/src/apps.rs`):

- **child**: a program the driver started: `app.start`, `Config::apps`
  (`run --app`, `tmux attach --app`), the hotkey. Its own process group,
  stdin and stdout null, stderr to `<socket dir>/<session>.app-<id>.log`
  (truncated at each run, removed with the entry and at the end);
  environment: `PTYRC_SESSION`, `PTYRC_SOCKET`, `PTYRC_APP=<id>`,
  `PTYRC_TOKEN` (Protocol, Permissions).
  SIGTERM to its group at the end of the session.
- **client**: a process connected to the socket that is no child's: one
  entry a pid (`SO_PEERCRED`), made at its first request that is not
  `app.*`, gone with its last connection. A process that only asks of
  the table (a verb of `ptyrc manage`) is no app.
- **foreground**: a client enrolled by `app.enrol` (`ptyrc app NAME`),
  before it connects. Stopped, paused as a client.

A connection belongs to the child whose process group holds its peer
(`getpgid` of the peer pid, at accept), else to the client of its pid.

App info: `{"id","kind":"child"|"client","name","argv":[...],"pid",
"state":"running"|"paused"|"exited","status":code|null,"runs":n,
"since":seconds,"conns":[id,...],"sprites":n,"widgets":n,"frames":[id,
...],"moves":bool,"log":path|null,"foreground":bool,"result":{"value",
"status"}|null,"me":bool}`. `id`: from 1; that of a
child is never used twice in a session, that of a client is free again
when it leaves and no entry came after it (a verb that comes and goes
costs none). `name`: given at `app.start`; else the file name of
`argv[0]`. `argv`: as started; of
a client, `/proc/<pid>/cmdline` (empty when unreadable). `status`: of an
exited child, 128 + signal when killed. `result`: its last
`app.result` of the present run (Host functions). `runs`: starts so far. `since`:
seconds in the present state. `sprites`, `widgets`: those its
connections own. `frames`: the ids of the frames those are on, in
order, as they are when the info is made (a change of them alone is
no event). `moves`: a connection of it is subscribed to `move`, or it
has a surface on a frame (moved by the driver, Move). `me`:
the entry of the connection that asks; false for one that is no app.

An exited child stays in the table (`exited`) until restarted or
forgotten; 16 at most, the oldest forgotten first. A client that left is
not kept, nor the child of the hotkey once it has ended.

### Methods

| method | params | result |
|---|---|---|
| `app.list` | | `{"apps":[info,...]}`, by id |
| `app.start` | `argv`: `[program, arg...]`, `name`, `declares` (Permissions), `frame`: the frame the user gave (Move) | `{"app":info}`, once the pop-up is answered when it asks; `bad-params` with the reason when it does not start; `cancelled` |
| `app.start` | `store`: an origin or the id of an installed app, `args`: `{OPTION: VALUE}`, `files`, `frame`, `front`, `prefer`, `alpha`, `border` | the same; see Store apps |
| `app.enrol` | `name`, `argv`, `declares` | `{"app":info,"token":hex}`, as `app.start`: the pop-up, the file, the headless rule; see Permissions, Foreground apps |
| `app.stop` | `app`: id | `{"app":info}`; SIGTERM, SIGCONT when paused, SIGKILL after 2 s. A child: its group; a client: its pid. An exited child: nothing |
| `app.pause` | `app` | `{"app":info}`; see Pause |
| `app.resume` | `app` | `{"app":info}` |
| `app.restart` | `app`, `argv`, `name` (both optional: as before), `declares` (with `argv` and without it: the whole session), `frame` (Move) | `{"app":info}`, at once; stopped as by `app.stop`, started again when it has ended, under the same id; an exited one at once (`bad-params` when it does not start: it stays exited, status 127, the reason in its log). A client: `not-usable` |
| `app.forget` | `app` | `{}`; an exited child leaves the table; another state: `not-usable` |
| `app.move` | `app`, `frame`: an id or a name, resolved at the call | `{"app":info,"frame":id}`; see Move |

An unknown id: `no-sprite`, `no such app: N`, the hint naming the apps.
An app may not stop, pause or restart itself (`me`): `not-usable`.
An unknown member: `bad-params`. Not on a replay (`bad-request`), nor
on `--transparent` (`Config::transparent`): no table.

Store apps. `app.start {store}` starts an installed app
(`plan/store-model.md`): the client names it, the driver finds the rest.

- `store` with `argv`, `name` or `declares`: `bad-params`. The driver
  reads `apps.lock` and the tree itself (`ptyrc_store::install::locate`,
  the XDG directories of its own environment); not installed, a Rust
  app, no runner: `not-usable`, the hint the cure.
- `args`: checked against `[options]` and `[args]` of the manifest
  (`ptyrc_store::options::resolve`: a name not declared, a value of
  another type or outside its rule, a handle not in `files` or named
  twice: `bad-params`); the defaults filled in (`null` without one,
  `[]` for a list); the whole given to `init`. The launchers read a
  command line with `options::read` (`ptyrc app`, `manage`, `dev`).
- `files`: `[{"handle": "f0", "path", "kind": "file" | "dir",
  "write", "default"}]`, the paths made absolute and canonical by the
  launcher; checked again at the start: canonical, a regular file or
  a directory, a file to write absent but its directory canonical.
  The value of the option in `args` is `{"file": HANDLE, "name"}`.
  Kept with the entry (a restart keeps it), in no file. A handle is
  writable when the manifest says `write` and `files-write` is held
  (`App::file`).
- What it declares for the run: `[permissions]`, but a permission
  named by some option's `needs` only when that option is given (a
  bool: true), `files` only for a default file, `files-write` only
  for a file to write. The pop-up shows what has no answer: the
  difference alone. A restart resolves the same anew.
- The user's words (`word`) and patterns (`pattern`) ride with the
  declaration (`Declared::hand`, `Grants::hand`): a word is found by
  `screen.find`, `screen.wait` at any degree and shown in
  `screen.shape` from `shape`; a pattern, exactly as given (and its
  `regex`), is answered as under `text`, `known` too.
- `frame`: the frame it is clipped to (Permissions, A store app);
  resolved as any frame name, `no-frame` as any; absent: `active`.
- The launcher's options, kept with the entry, never told to the app:
  `front` (true, false: its band in front or behind, whatever it asks;
  absent: its permissions), `prefer` (one of the nine sides or `any`:
  `prefer` of its `widget.show` and of `anchor {auto}`), `alpha`
  (`0..=1`, multiplies the `alpha` of its sprites), `border` (a border
  of `widget.borders`: of its `widget.show` and `widget.declare`).
  With `argv`: `bad-params`.
- The child is the runner: `ptyrc-box --manifest JSON --script
  TREE/SCRIPT ARGS` (`$PTYRC_BOX`, else beside `ptyrc`, else of
  `PATH`), with its token. Its identity is the origin
  (`permissions.toml`: `[app."ORIGIN"]`); what it declares is
  `[permissions]` of the manifest, and `[limits]` as `limit-memory`
  (`memory-mib`, `canvas-screens`, `log-mib`) or `limit-time` (the
  rest), asked by the same pop-up, which bears its tier and commit and
  the figures of the limits. It never holds the whole session: nothing
  declared is the default profile. A permission of the manifest the
  driver does not know is not held, and said in the log.
- `--manifest` (`store::command_line`), as `ptyrc dev test` gives it:
  `{id, version, permissions, limits, granted, frame}`, `granted` the
  names held, resolved before the spawn; `frame` the id of the frame
  resolved for its surface (that of a restart: the one given, else its
  surface's now). The runner applies a limit whose permission is
  granted, up to its ceiling; a no keeps the default. It tells the
  guest `frame` at `init` (`ptyrc:manifest`): as given with `layout`,
  else 0, as `frame.get` tells it; headless, 0.
- Headless (no screen to ask): what has no answer is granted as
  declared; the answer bears `"warnings": [LINE]`, naming each
  permission so granted, and the line goes to the child's log. `ptyrc
  app`, `ptyrc manage start`: each line on stderr.
- The info bears `"store": ORIGIN` (`null` otherwise); `name` is
  `[app] id`.
- `app.restart` of a store app takes no `argv`, `name` nor `declares`
  (`not-usable`): it is started again from the same tree, its grants
  resolved again from the file (`store::regranted`: `granted` and
  `frame` of `--manifest` anew), the headless rule and its warning as at a start.
- `app.list`: its own entry alone (Permissions, Its own).
- The first start of a commit is told to the lock
  (`install::started`): the tree before it is pruned.

Topic `apps`: the info of an app, when its state, pid, connections,
argv or `moves` change; `"state":"gone"` once for an entry that leaves
the table. `subscribe {snapshot}`: one per app. `me` is absent from
events. Sent once per turn of the driver's loop.

### Pause

`app.pause`: SIGSTOP (group of a child, pid of a client), and everything
its connections own is hidden: sprites, widgets (their place is kept,
not an obstacle to other widgets while hidden), effects. Their clocks
stand still: animations, effects, `ttl_ms` and motions go on at
`app.resume` from where they were. A sprite or a widget added while
paused is hidden too. A key grab it held is released.

Events are not queued for a paused connection (it does not read);
answers are. `app.resume`: SIGCONT, all is shown again, and each of its
connections is sent the snapshot of its topics (as `subscribe
{snapshot}`); one subscribed to `text` gets a `text` event per frame on
screen naming every row in view: an app that keeps the text reads it
again (`Engine::resume_events`). `Scene::hide_owner(owner, hidden,
now)`, `Widgets::hide_owner(owner, hidden)` (Widgets, Hidden owners),
through `Engine::hide_owner(conn, hidden)`.

### Move

An app that can change frame while it runs subscribes to the topic
`move`: that is its word for it. An app with a surface on a frame
needs none: the driver moves it (`moves`). `app.move` sends each such
connection the event `move`: `{"frame": id}` (0 below `layout`, its
one frame, as `frame.get` tells it); the app moves what it drew. An app with a surface is moved by the driver besides, as to an
heir (`driver/heir.rs`): its surface is the frame, its sprites there
or on `NOWHERE` and its widgets there go along
(`Widgets::move_owner`, through `Engine::move_widgets`), then `move`
and `size` are told, each widget in `widgets`. A surface: of a store
app; of a native app while narrowed below `layout` (raised by a
restart, it has none), the frame the user gave it (`app.move`, `frame`
of `app.start` or `app.restart`; `ptyrc manage` sends the `-f` of
`ptyrc-app NAME`), which all it names is put on: it knows one frame, and the user's hand is not a
permission. `app.move` is closed to apps. Not `moves`, paused or exited:
`not-usable`, the hint naming `ptyrc manage move --restart`. The topic
is sent to the app moved only, never broadcast; it has no snapshot,
and `ptyrc events` does not ask for it unless named. The frame is
resolved as by `frame.get` (`no-frame`, the same hint).

Python: `_cli.follow` takes it (the sprite is updated to the frame, then
followed there): `sand`, `rain`, `snow`; `_widgets.Deck` shows its tags
again on the frame: `clock`, `monitor`, `window`, `train`, `fire`,
`globe`, `gallery`, `git`, `note`, `timer`, `pace`, `minimap`,
`fishes --tank`. The others are restarted.

### Hotkey

Replaces the demo. `Config::hotkey` (`hotkey.rs`): ctrl+t typed twice in
a row on the host keyboard, while no key is grabbed, runs that command
as a child (name `manage`); typed again while it runs, the pair ends
it (`app.stop`). Whoever is connected. That child leaves the table
when it ends. Held 350 ms, CSI u forms: as before. A
command that does not start rings the bell. `ptyrc run` and `ptyrc tmux
wrap` give `ptyrc manage --overlay` (the driver's own binary), or the
words of `$PTYRC_HOTKEY`. `--no-hotkey` (`--no-demo` is read as it),
`--transparent`: none. `ptyrc-app demo`, `$PTYRC_DEMO`: gone.

**The key that hides all** (`Config::hide`, `veil.rs`; principle 7 of
`plan/store-model.md`): ctrl+t, then `h`, on the host keyboard,
whoever holds the keys: before a grab, a focus, the hotkey; under a
grab, a first ctrl+t is held as well. It reaches no client, and
`input.send {host}` does not press it. First press: nothing a client
drew is shown, nor hit by the mouse. Second: what each connection drew
tinted (a colour per owner, never blue) and named once, at its first
sprite, in the driver's mark (bold white on blue): the identity of its
app, else the app's name, else `user`; laid last, over everything.
Third: as before. The pop-up stays above. `$PTYRC_HIDE_KEY`: another
letter or digit; empty: none. Kept with `--no-hotkey`; none with
`--transparent`.

### Modal widgets

`widget.show {modal: true}`, the border member `chase` and the preset
`alert`: see "ptyrc-core: widgets", Modal and Borders.

### `ptyrc manage`

```
ptyrc manage                       on a terminal: the menu; else `ls`
ptyrc manage ls                    the apps: ID KIND STATE SINCE PID NAME ARGS
ptyrc manage start APP [OPTION...]     `ptyrc-app APP OPTION...`
ptyrc manage start --cmd PROGRAM [ARG...]   any program
ptyrc manage stop    APP... | --all
ptyrc manage pause   APP... | --all
ptyrc manage resume  APP... | --all      (`unpause`)
ptyrc manage restart APP [OPTION...]   options given: in place of the old
ptyrc manage forget  APP... | --all     exited ones
ptyrc manage move [--restart] APP FRAME   to that frame: live when it
                                   `moves`, else restarted with `-f`
ptyrc manage frames                the frames and the apps on each
ptyrc manage log APP               what it wrote on stderr
ptyrc manage --overlay             the menu in a modal widget (the hotkey)
```

- `APP`: an id, or a name: every app of that name not exited
  (`forget`: exited; `restart` with options, `move`, `log`: exactly
  one, a live one before an exited one; several: status 2, the ids
  named). None: status 4, the apps named. The name of an app run by
  `ptyrc-app` is its first word (`bricks`), told from `argv` for any
  kind (`manage::label`, `options`); else the `name` of its info.
  `--all`: all but `me` and the managers (`manage::is_manager`).
- `start` finds `ptyrc-app` as `ptyrc app` does (127 when absent) and
  sends its path in `argv`. It waits 400 ms: an app that ended by then
  with an error is status 1, the last line of its log shown.
- `start --cmd`: the name is the file name of the program.
- `restart` with options: the `argv` up to the app's name, then the
  options (`manage::with_options`); of a `--cmd` app, all that follows
  the program. A new start is watched 400 ms, as `start`.
- `stop`, `restart` wait for the end or the new start, 5 s at most
  (status 1 past it). A client stopped is `gone`.
- `move`: `app.move` when the app `moves`, unless `--restart`; else
  `frame.get` (the frame is there), then `app.restart` with `-f FRAME`
  in place of the `-f`, `-fX`, `--frame` or `--frame=` among its
  options, at their end when none (`manage::with_frame`).
- `ls`, `log`: to a terminal, the names, arguments and log lines as
  glyphs only (`ptyrc_vt::glyphs_only`, line ends kept); to a pipe, as
  written. The last line of a log in a message: glyphs only.
- `frames`: `ID KIND SIZE KEY IDLE APPS`, the frames on screen
  (`frame.list`, not inactive); `KEY`: the key, else the preset;
  `APPS`: the names of the apps whose `frames` hold it.
- A verb prints a line an app: `ID NAME: STATE` (`exited N`, `gone`;
  `frame N` for a live move). `ls` leaves `me` out.
- `log`: the file of the info; a client has none (status 4).
- `--json`: the infos.
- No session chosen and several live, on a terminal: the menu asks.

The menu (`ptyrc-cli/src/manage/`): one model (`menu.rs`: keys in, rows
of styled runs out, for a given size; no clock, no I/O), a runner
(`ui.rs`: the actions of the model done on a `Backend`, the session or
a fake) and two fronts: `tty.rs` (this terminal, alternate screen, at
most 100x30) and `overlay.rs` (a modal widget of the session, tag and
title `manage`, border `alert`, variants 34x9, 48x13, 64x18, 78x22,
prefer centre, fill 1; `input.grab` of every key, escape ctrl+t). Keys
are named as `input.grab` names them, on both.

- Every screen: a title, the rows (the selected one an inverse bar; a
  list too long says `3/12` and shows `↑` `↓`), a line for a note or
  the help of the row, a foot line of keys. The foot drops the least
  useful keys first and always holds the way back (`esc back`, `esc
  leave`). `esc`, `q`, `←` go back; `↑↓`, `jk`, `tab`, `home`, `end`,
  page keys move. esc and a key in one read (`alt+x`) are both meant.
- Main list: the apps the driver started, then the clients from
  elsewhere (with their pid), by id: state mark (`●` running, `‖`
  paused, `○` ended), name and arguments, state, since; then `start an
  app…`, `random app`, `frames…`. A manager is not listed. enter: the
  actions of the row. Keys: `s` start, `p` pause or resume, `r`
  restart, `e` restart with other options, `m` move, `x` or `delete`
  stop (an exited one: forget), `g` permissions (an app that
  declared: `app.permissions`), `l` log, `f` frames. The selection
  follows its app, and goes to an app just started.
- Start: the apps of the catalog with their line of help; enter: the
  form. Letters typed filter it, any case, in the title: names that
  start with them first, then names, then helps that hold them (`s`
  `sno` enter enter starts snow). There `jkqh` are letters: `↑↓`
  move, `backspace` edits, `esc` or `←` clears, then goes back.
- Form: first the row that starts (`▶ start bricks`: enter twice from
  the list starts it as the form opens); then a row per option, the frame
  last: a flag is a checkbox (`space`, `enter`), a count and a choice
  change with `←→`, a value is typed (`enter` edits, `enter` or `esc`
  ends, `backspace` clears; unset, its default shows dim); then the
  positionals and `more arguments` as typed lines (quotes as a shell).
  Wide (64 and more), the help of each option is a column. Restart
  with other options opens it filled from the `argv` running; words it
  does not know go to `more arguments`; a program that is no app of
  the catalog has that line alone.
- Favorites: a form of an app of the catalog, submitted (start or
  restart), has its arguments kept by name, a `--frame` by id left
  out: `$XDG_CONFIG_HOME/ptyrc/favorites.json`, else
  `~/.config/ptyrc/favorites.json`, `{"apps":{NAME:[ARG,...]}}`, read
  when the menu opens, read again and replaced by a rename at each
  submit (`Action::Remember`); not written: said, the app starts all
  the same. A start form opens filled from them; an app with none
  opens with its flag `--all` set, when it has one, and, made of
  widgets (`widgets` of the catalog), with `--front`. `random app`
  starts an app that has some with them, else with one of its
  `random` lists. The verbs of `ptyrc manage` neither read nor write
  them.
- Frames (`f` on the main list, `frames…` among its rows): the
  frames on screen but chrome, one a row: id, kind, size, idle or
  busy, the apps on it (`app.list`, `frames`); its key or preset is the
  hint. Beside the list, from 48 columns (not at 34x9), a map of the
  screen to scale: a tile per pane with its id, the selected one
  filled; the whole screen selected: the border too. In the overlay
  the selected frame is also shown on the screen itself: a front tint
  over its view (`Action::Highlight`). enter on a frame: the apps on
  it, then their actions.
- Move (`m` on an app, `move to a frame…` among its actions): the same
  list as a picker, open on the frame the app is on; enter moves it:
  `app.move` when it `moves` and runs, its state kept; else it is
  restarted with `-f FRAME` in place of the one it had (`app.restart`,
  a child only; its state is not kept). The hint says which before
  enter: `moves live: state kept`, `restarts there: state lost`.
  Besides the frames, the names: `raw`, `active`, `largest`,
  `quietest`, `idle`. In the form the option `-f` is chosen with the
  same picker.
- The list follows the topic `apps` and is read again every second
  (the times, the frames of an app); the frames follow the topic
  `frames`. A refusal of the driver is shown on the note line. An app
  that ends with an error within 400 ms of a start shows the last line
  of its log there.

Catalog: `ptyrc-app --catalog` prints `{"apps":[{"name","help",
"options":[{"flags":["-r","--rules"],"kind":"flag"|"value"|"choice"|
"count","metavar","choices":[...],"default","help"}],"positionals":
[{"name","nargs","help"}],"random":[[arg,...],...],"widgets":bool}]}`,
from the argparse parser of each app; `-h`, `-s` are left out.
`random`: the argument lists `random app` draws from (was
`demo.VARIANTS`); empty: never drawn. `widgets`: the app is made of
widgets (`_widgets.options` on its parser, not on a group of it).
`reads`: `{"degree","words","options","user_words","why"}`, what the
app reads of the screen (`_catalog.READS`; none named: `none`): a
degree of `none`, `layout`, `shape`, `words`, `text`; the words it
declares; per option the degree it reads with it; the options whose
values are the user's words; the reason. `asks`: `{"always","options"}`,
what else it needs (`_catalog.ASKS`): permissions to reasons, always
and per option. `ptyrc-app --declares NAME ARGS...` prints the
`declares` of `app.start` for those arguments (`_catalog.declares`;
`null`: the whole session); `ptyrc manage` hands it over at a start and
a restart (2 s at most, else none). `tests/test_reads.py` holds each
app to both: its requests, files, programs and wall clock, observed in
process; started by the driver with its declaration, nothing refused. No `ptyrc-app`: the menu has no `start an app…`.

## Plugins

Rust crates linked into `ptyrc-cli` and registered at startup
(`rust/ptyrc-cli/src/plugins.rs`). The core knows no app.

```rust
pub trait TuiSupport: Send {
    fn name(&self) -> &'static str;
    fn detect(&self, pane: &PaneView) -> f32;             // confidence 0..1
    fn chrome(&self, pane: &PaneView) -> Option<Chrome> { None }
    fn view_hint(&self, pane: &PaneView) -> Option<ViewHint> { None }
    fn frame_key(&self, pane: &PaneView) -> Option<String> { None }
    fn segment(&self, area: &PaneView) -> Option<Vec<Rect>> { None }
    fn tuning(&self, pane: &PaneView) -> Tuning { Tuning::default() }
}
pub trait DrawExt: Send {
    fn name(&self) -> &'static str;
    fn functions(&self) -> Vec<FnDoc>;
    fn draw(&self, function: &str, params: &serde_json::Value)
        -> Result<SpriteSpec, String>;
    fn effects(&self) -> Vec<(&'static str, EffectFactory)> { vec![] }
    fn borders(&self) -> Vec<(&'static str, BorderSpec)> { vec![] }
}
```

A `TuiSupport` is consulted for a pane (and for the whole screen) when its
`detect` is at least 0.5. `PaneView`: `grid`, `rect`, `area` (the area
a preset segmented to make the pane; `rect` otherwise), `cursor`,
`title`, `alt_screen`. Chrome, hint, key and `Tuning` are asked per
pane: one preset may declare a pane a monitor and let another scroll.

`segment` is asked of the whole screen, then of every rectangle the
generic segmentation reaches on its way down (a tmux pane, the inside
of a box, a panel), before it is cut further. The whole screen is
asked of the preset surest of it only (the first, when equal): an app
at the top left of a tmux looks like the screen to its preset. A rule
from top to bottom inside a rectangle cuts it before a preset is
asked. Rules cut before bars:
what lies between two rules is one app's, bars included. A pane a
preset returns is asked once more of the other presets (an app in a
pane of an app); the panes of the second are final: two presets deep.
`PaneView::area` is then the pane of the first. Keys follow the key of
the screen (`tmux:in:0/htop:processes`), not that of the pane between. Presets are looked for on a rectangle as
on a pane (two rows changed, the title, else once a second); those
found are asked at every segmentation.

Presets: `tmux`, `vim`, `ranger`, `htop`, `glances`, `agent-tui` (the
family of coding-agent TUIs: a prompt box, rounded, between rules or a
panel edged by `┃`, under a streaming transcript). `ranger`: columns
from the selected entries (inverse runs), a column without one takes
what is left; title and status rows chrome; main column keyed
`ranger:<dir>`, hinted by the selected index; the preview, right of
it, a monitor. `htop`: main screen only
(`F1Help F2Setup`); meters `htop:meters` and table `htop:processes`
around the header row, function bar chrome, both monitors; no learned
chrome in the table. `glances`: a full-width rule over the `TASKS n (n
thr)` row; title and rules chrome; `glances:summary` between the last
two rules, under them `glances:sidebar` left of the column of `TASKS`
(8 cells or more) and `glances:processes`; all monitors. First draw
extensions: `shapes` (line, rect, circle, ellipse), `bigtext` (block
letters), `sand`, `rain`, `snow` (effects, all three tuned in place;
unknown parameters refused), `borders` (border presets of widgets:
`painting`, `baroque`, `mat`, `sketch`; no function). A draw extension
refuses a parameter of the wrong type.

## Tools

Debug tools for terminals: a session on tape, hands on a session, a
picture of it.

### Tapes

`ptyrc run --record FILE` writes the session as it is fed to the engine
(`ptyrc-server/src/record.rs`). UTF-8 JSON, one object per line; the
header, then records, `t` in microseconds since the driver started,
never decreasing:

```
{"ptyrc":"tape","version":2,"size":[80,24],"argv":["less","f"],
 "host_colors":{"fg":"#e5e5e5","bg":"#000000"},"presets":true}
{"t":1520,"o":"text"}       a burst of app output, valid UTF-8
{"t":1520,"ob":"base64"}    a burst that is not
{"t":9000,"i":"j"}          bytes typed into the app (`ib`); --record-input
{"t":9100,"size":[100,30]}  a resize
{"t":9200,"host_colors":{"fg":"#c0c0c0","bg":"#101010"}}  told by the host
{"t":9900,"exit":0}         the app exited
```

A burst is recorded with the time the engine was given. A reader skips
unknown members and records; versions 1 and 2 are read, another is
refused. A write that fails ends the recording, not the session.

The header holds what makes the replay the same session (version 2):
the size, the default colours of the host at the start (`--host-fg`,
`--host-bg`, else the defaults; what the host answers later, or a
client sets with `session.colors`, is a record), and whether the per-app presets were on. A replay takes them
from the tape; `--no-presets` and `--presets` say otherwise. A version 1
tape has neither: the defaults, presets on.

`ptyrc replay FILE` is a headless session with no app: the tape is fed
to the same engine, behind the same socket, and the clock of the driver
is the tape's (`player.rs`). Every method answers as on a live session;
`input.send` and `input.click` are refused (`bad-request`); sprites are
drawn; `session.info` has `"tape"`: the status.

- Played: tape time runs at `--speed` tape seconds per second (1).
- Not waiting (`--speed 0`, a seek): the clock jumps to the next record
  or to the engine's next deadline, whichever is first. Ticks happen at
  their deadlines, bursts at their recorded times: the same tape gives
  the same frames, on any machine.
- Paused (`--step`, `--until T` reached, `--hold` at the end): the clock
  stands still, and with it every timer of the driver. A `screen.wait`
  is then held to the real clock: it is answered when what it waits for
  is there (at once, or when another connection moves the tape), and
  times out `timeout_ms` of real time after it was asked. `stable_ms`
  and `idle` are measured in tape time: paused, they time out. Not
  paused, a wait times out in tape time. A seek past the end of the
  tape lets time pass with nothing fed.
- At the end of the tape, not held: the session ends with the status of
  the tape's `exit` record.

`ptyrc tape` moves a replay: `status`, `step [N]`, `seek T`, `play
[SPEED]`, `pause`, `quit`. A tape time is seconds, `end` or `end+N`.
A seek back replays from the start, without waiting, to the asked time:
the driver makes a new engine, so the frames are those of a first run
(the same snapshot, byte for byte). Sprites do not survive it; a
request the old engine held (a `screen.wait`) is refused, `not-usable`.

Snapshot (`ptyrc snap`, `Pilot.snapshot()`): what a session shows and
how it is segmented, without ids nor times: `{"size","alt_screen",
"title","cursor":[x,y,visible],"text":[...],"frames":[{"kind","state",
"usable","rect","origin","extent","key","support"}]}`.

Regression: `ptyrc replay FILE --snap [--at T,...]` prints the snapshots
at those tape times (default `end+3`), each with its `t`; `--check SNAPS`
compares with a file written so, at the times it holds, and names each
difference (`[1].frames[2].origin: expected [0,18], got [0,30]`), status
1. `rust/ptyrc-cli/tests/tapes/`: `less` (pages, lines, a page back,
`G`, `g`), `tmux` (a split, a second window, back), `vim` (half pages,
`:split`, `G`, `gg`, the split closed), `htop` (meters, the setup
screen, back), `ranger` (a directory entered and left), recorded and
snapped by `scripts/record-tapes.sh [--snap] [NAME...]`, held by
`tests/tapes.rs`. A tape holds no user name, no host name (replaced by
words of the same length), no path under /home. A change of the frames
that moves a snapshot is read in the diff of the `.snap`.

### Hands

- `ptyrc attach`: the remote screen here (as `show`, with the cursor)
  and the keys of this terminal there, as bytes. `--detach KEY`
  (`ctrl+t`) leaves; it is not sent, nor what was typed after it in the
  same read. The remote size is not changed: a larger remote screen is
  cut at this terminal's size; `--resize` gives a headless session this
  terminal's size, at the start and each time this terminal is resized
  (looked at every 50 ms). This terminal is given the modes of the app
  (`session.info`, `modes`: DECCKM, the mouse modes, 1006, bracketed
  paste), with each redraw and four times a second when nothing is
  drawn: arrows, clicks and pastes are typed as the app reads them.
  They are reset on leaving. `--sprites`: what the host shows, looked
  at every 50 ms.
- `input.grab`: one client takes keys of the host keyboard before the
  app: those named, or all. Each key taken is an `input` event for that
  client alone, subscribed or not: `{"key","bytes","grabbed":true}`,
  `key` its name as `input.send` takes it, a printable character
  itself, null for what has no name (a mouse report). Keys not taken go
  to the app. The escape key (`ctrl+t`, or `escape`: a named key that
  is not text) always releases: it reaches neither, the client gets
  `{"released":"escape"}`. A key the host terminal sends as CSI u
  (kitty keyboard protocol) or `CSI 27;m;c~` (modifyOtherKeys) is
  named, taken and matched as its legacy bytes; a release event is not
  the key. A grab ends with `input.release` or with its
  connection. Keys typed by clients (`input.send`) are never grabbed.
  One grab at a time (`not-usable` for another client).
  `scripts/grab-sprite.py`: the arrows move a sprite in vim's pane; vim
  does not see them.
- `Config::apps`: commands started as child apps once the program has
  started (Apps and the manager, The table).
- The hotkey (`hotkey.rs`): ctrl+t typed twice in a row on the host
  keyboard, while no key is grabbed, runs `Config::hotkey` as a child
  app; the pair reaches nobody (Apps and the manager, Hotkey). A first
  ctrl+t is held 350 ms, or until the next key: alone it goes to the
  app, late. CSI u and modifyOtherKeys forms count; a release event
  between the two does not break the pair.
- `input.click`: a click at a screen cell, written as the app asked:
  SGR (1006) or X10 bytes, press and release, press alone under mode 9
  or for the wheel. `mods`: `shift`, `alt`, `ctrl` held. `count`: 2 is
  a double click (the pair, twice). `to`: a drag, released on that
  cell, with one move between when the app follows drags (1002, 1003).
  `not-usable` when the app asked for no mouse report, or for a cell
  X10 cannot tell (past 222).
- Host mouse (`mouse.rs`): while a client is subscribed to `mouse`
  (an app that does not hold the whole session: with `clicks`, or
  once it showed a widget or put a sprite in front; `hover` likewise
  with `pointer`; `Driver::asks_host_mouse`), the
  driver asks the host terminal for reports (1002, 1006; asked again
  after a burst that sets a private mode) and takes them out of the
  keyboard stream, SGR or X10, before a grab. A report on a sprite (the
  topmost whose box holds the cell; not an effect) is a `mouse` event
  and does not reach the app; after a press on a sprite, the moves and
  the release are that sprite's, wherever they are. Any other report
  is written again as the app asked (X10 for an app without 1006), or
  dropped when it did not ask (no mouse mode, a drag without 1002).
  The last listener gone, the host gets the app's modes back. A report
  cut by a read is not seen. `scripts/click-sprite.py`: a sprite button
  that counts its clicks.
- Hover: while a client is subscribed to `hover`, and only then, the
  driver asks the host for the moves with no button down too (1003 in
  place of 1002; 1003 off again when the last such listener goes,
  1002 kept while one of `mouse` stays). Such a move on a sprite is a
  `hover` event; the first one off every sprite after it, one more
  that names none. A move takes nothing from the app: it is written
  again for an app that asked 1003, on a sprite or not, and dropped
  for any other. With listeners of `hover` only, no report is taken:
  a click on a sprite is the app's. One report a cell crossed, none
  while the mouse rests or is out of the host's window.
- `ptyrc shot`: a picture of the screen or of a frame's view: `--svg`
  (default; one `<text>` per run with its length fixed, wide glyphs
  alone), `--html` (one `<pre>`), `--ansi`. The app alone, or with
  `--sprites` what the host shows; default colours are the host's. A
  visible cursor is its cell in inverse (`--svg`, `--html`;
  `--no-cursor`). No PNG: it needs a font rasterizer.
- `screen.text` and `screen.cells` take `"sprites": true`: the composed
  grid in place of the app's.

## Protocol

Unix stream socket `$XDG_RUNTIME_DIR/ptyrc/<session>.sock` (directory 0700,
socket 0600), `/tmp/ptyrc-<uid>/` without `XDG_RUNTIME_DIR`. `<session>` is
`--name` or the driver pid. The driver exports `PTYRC_SESSION` and
`PTYRC_SOCKET` to the app. A client picks, in order: `--session` /
`PTYRC_SESSION`, else the live session its tmux session names (`@ptyrc`,
see `ptyrc tmux`), else the only live session, else fails with the list.

`auto`, in place of a session name (`-s auto`, `PTYRC_SESSION=auto`,
`Pilot("auto")`): the session the user typed in last. No session has the
name (`run --name auto`: status 2).

- `active_at`, in the `hello`: when the user last typed on the host
  keyboard of the driver, or used its mouse there; real time,
  milliseconds since the epoch; null: never. A key, a paste, a mouse
  report. Not an answer of the terminal (the focus of its window, the
  cursor position, the device attributes, a mode, a colour, any string:
  `hands.rs`), not `input.send`, with `host` or not: a client is not the
  user, `ptyrc attach` neither. A headless session and a replay have no
  host: null for ever.
- The choice (`session::auto`, `_wire._auto`): the live session with the
  latest date; the same date, the last by name. One live session: it,
  typed in or not. Several, typed in by none: no choice (status 3, the
  list; Python: `bad-request`).
- `ptyrc` resolves `-s auto` once, at its start: the verb, and the
  program it executes (`ptyrc app`, `ptyrc python`), keep the session
  whatever the user types next. A choice among several is told on
  stderr when it is a terminal: `ptyrc: session b (auto: typed in 3s
  ago)`.
- `ptyrc app NAME`, no session chosen (`-s`, `PTYRC_SESSION`,
  `PTYRC_SOCKET`, tmux) and several live: `auto`, told the same
  (`apps::typed_in`). Typed in by none: `ptyrc-app` fails as before. No
  other verb: one that reads or types (`text`, `send`, `keys`) keeps to
  a name, `ptyrc python` and `ptyrc-app` run by hand too.
- Not done: the focus of the host window (1004) as a date; `ptyrc
  attach` as the user.

Trust, as tmux: one boundary, the user. Whoever reaches the socket has
the whole session.

- The directory is a directory of this user, mode 0700, not a symlink.
  The driver makes it so, or does not start. A client refuses any other
  (`SelectError::Unsafe`, status 3; Python: `gone`): whoever made it may
  listen there in a driver's place. It removes a stale socket only there.
- The socket is bound under umask 0177: mode 0600 from the start.
- The driver closes at accept a peer that is neither this user nor root
  (`SO_PEERCRED`), and one past 256 connections.
- A client closes a socket whose listener is another user
  (`session::connect`, `_wire._connect`), wherever the path comes from
  (`PTYRC_SOCKET`).
- What holds the screen or the keys is made mode 0600, and closed to
  others when it was there and open: a tape (`--record`), the host log
  (`--host-log`), the log of a child app (`start::private_file`).

### Permissions

`plan/store-model.md`, Permissions. Done: who asks, the check, the
declaration, the file, the headless rule, the answers cut to a degree,
the pop-up, `app.start {store}`.

- **The token.** The driver makes one per run of a child app: 128 bits
  of `/dev/urandom`, hex, in `PTYRC_TOKEN`. A restart makes another; an
  exited child has none.
- **`auth {token}`**: the first request of a connection, or none (later,
  twice, in a `batch`: `bad-request`). Answer: `{"app":id,
  "identity":"native/NAME"}`; the connection is bound to that app for
  as long as it lives. A token not known: `denied`, then the connection
  is closed.
- The token alone is not enough: the connection is one of that child
  already, matched at accept by the process group of its peer
  (`Apps::attach`). A token read by another process is of no use to it.
- **Foreground apps** (`app.enrol`, `Apps::enrol`): `ptyrc app NAME`
  runs in the user's terminal, not as a child. It reads what the app
  declares (`ptyrc-app --declares`), asks `app.enrol`, then executes
  `ptyrc-app` in its place with `PTYRC_TOKEN` and `PTYRC_SOCKET`. The
  token is bound to the pid of the peer that asked (`SO_PEERCRED`): a
  connection is of that entry when its peer is that process, or of its
  process group when it leads one. Presented within 30 s
  (`ENROL_WITHIN`), else never; accepted then for the life of the
  process. The entry leaves with the last connection, or at the end of
  the 30 s when none came. esc: `cancelled`; `ptyrc app` fails with it
  and starts nothing. No session, `--help`, no answer to `--declares`,
  a driver without a table: executed as before, the whole session.
  It holds a careless app, as the token of a child does: the process
  may connect without it.

  `Connection`): when `PTYRC_TOKEN` is set and the socket is the one of
  `PTYRC_SOCKET`. A token is of one session. `Client::connect_as`,
  `Connection(path, token=)`: one given by hand. `Pilot.identity`,
  `Connection.identity`: the answer; None: the user's hand.
- **Identity** (`grants::Identity`): a child, `native/NAME`, `NAME` its
  name on the table (`app.start {name}`, else the file name of
  `argv[0]`; `app.restart {name}` changes it); a store app, its origin
  (not made yet). The key of `permissions.toml`.
- A connection that presented no token is the user's hand: the whole
  session, never checked. A native app may connect without its token:
  the token holds a careless app, the sandbox a hostile one.
- **The check** (`grants::check`, `grants::check_topic`; called by
  `Driver::dispatch` and `Driver::subscribe`): every request of a bound
  connection, the calls of a `batch` one by one, before anything else
  looks at it. It answers allow, lower (a degree), or `denied`.
- **One copy** (`rust/ptyrc-rules`): the table, `Grants`, the check
  (`grants`), the cut answers and `landing` (`lower`), the pointer told
  to an effect (`nozzle`), the clip of a store app's draws to its
  surface (`surface`: `Surface`, `clip`). Pure, no clock. The driver
  re-exports them (`grants.rs`, `lower.rs`, `driver/nozzle.rs`) and
  clips in `driver/own.rs`; `ptyrc-box` applies them headless, the
  surface given by `--surface` (`ptyrc dev test` gives `[app]
  surface`) on its one frame.
- **Grants** (`grants::Grants`, on the app's entry): the permissions
  held, or the whole session. Read at each request: a change holds from
  the next one on.
- **`declares`** (`app.start`, `app.restart`): `{"permissions":
  {NAME: REASON}, "words": [WORD]}`, what the child asks, kept on its
  entry (`permissions::Declared`). A name not known: `bad-params`.
  Absent: the child holds the whole session, as before.
  The hotkey's child (`ptyrc manage`, or the command configured)
  declares nothing: the user's own tool, started by the user's key
  (principle 4), it holds the whole session; what it needs (`app.*`,
  a modal, `input.send`) is open to no app. Not keyed in
  `permissions.toml`, not asked.
- **`permissions.toml`**, in `$XDG_CONFIG_HOME/ptyrc/`, else
  `~/.config/ptyrc/`: the answers, one table per identity. Written by
  the driver alone (`permissions::remember`): mode 0600, the directory
  0700, a file of its own renamed over it. Read at each start that
  declares; what is not understood (a line, a member, a name) is
  ignored, said in the child's log.

  ```toml
  [app."native/flower"]
  allow = ["shape", "words"]
  deny = ["text"]
  ```

- **At a start** (`permissions::resolve`): a declared permission
  allowed is held; denied, not held, not asked again; neither:
  `missing`. What is not declared is never held. A degree is held only
  with every declared degree below it. Headless (`--headless`): what
  is missing is held, nothing written; so too without a host keyboard
  to answer (stdin closed). Else the pop-up asks for what is missing.
- **The pop-up** (`popup.rs`, `driver/asks.rs`): the driver's own
  screen, between `app.start` (or `app.restart {declares}`) and the
  start. Every start that declares goes through it: the menu, `ptyrc
  manage start`, `run --app` and `Config::apps` (each with `ptyrc-app
  --declares`), `ptyrc app` (`app.enrol`), a client's `app.start`.

  ```
  ╔═ cat ─ native ═══════════════════════════════╗
  ║ native/cat                                   ║
  ║ This app asks to:                            ║
  ║                                              ║
  ║ [x] see where the text is, not what it says  ║
  ║     it sits on the lines                     ║
  ║ [x] see these words: food, fish, toy         ║
  ║                                              ║
  ║ ↑↓ move  space tick  enter start  esc cancel ║
  ╚══════════════════════════════════════ ptyrc ═╝
  ```

  - The name, `─`, tier and commit (`native`); the key of the file;
    each permission missing, in the order of the names, in plain words
    (`popup::told`), its reason below, dim. The difference alone: what
    the file answers is not shown.
  - Three colours, one table (`ptyrc_store::manifest::COLOURS`). Plain
    (`clock`, `storage`, `limit-*` among them): ticked. Red (`text`,
    `keys-grab`, `keys-read`, `clicks`, `clicks-grab`, `files-write`)
    and amber (`front`, `screen-wide`, `keys-arrows`, bright yellow):
    unticked, ticked by hand. `limit-*`: the figures (`use up to 128 MiB of memory`).
  - Keys: `↑↓` or `jk`, `home`, `end`; space ticks; unticking a degree
    unticks those above it, ticking one ticks those below. enter: the
    answers written (`remember`; a yes and a no each), then the start
    with them; not written (no config directory, an error): the start
    all the same, said in the child's log. esc: nothing written,
    nothing started; the request fails `cancelled`.
  - The request is answered when the user answers; the loop does not
    wait. Several at once: a queue, one screen at a time; one whose
    answers were given meanwhile goes on unshown. In a `batch`:
    `bad-request`.
  - Above every layer: laid over the app grid after the scene, which is
    not shown while it is (`Engine::modal`). No sprite covers it, none
    is beside it. Its mark: the double border, white on blue, ` ptyrc `
    at the foot.
  - The keys are the driver's: real host keys alone (stdin), before
    the hotkey, a grab or a focus; a paste is dropped. `input.send`,
    `{host}` included, never reaches it.
  - A screen under 24x8: the request fails `not-usable`, hint
    `enlarge`. Smaller after: cut. A list longer than the screen
    scrolls with the selection (`↑ more`, `↓ more`).
- **`app.permissions {app}`**: the same screen for an app that
  declared, every permission it declared, ticked from the file (`This
  app may:`, `enter save`). enter: written, and the grants of the app
  set at once (`Apps::grant`); answer `{"app":info}`. esc:
  `cancelled`. An app that declared nothing, or no screen to show:
  `not-usable`. Closed to apps. `ptyrc manage`: `g` on an app.
- **The table** (`grants::METHODS`, `grants::TOPICS`): every method and
  topic, with what opens it. A test holds it to the methods known
  (`hints::METHODS`) and the topics (`ptyrc_proto::TOPICS`). A method
  not listed is closed to an app that does not hold the whole session.

  | opened by | methods | topics |
  |---|---|---|
  | the default profile | `auth`, `batch`, `subscribe`, `input.release`, `draw.*`, `widget.declare`, `.show`, `.set`, `.hide`, `.ask`, `.release`, `.list`, `.borders`, `app.list`, `app.result` | `draw`, `size`, `widgets`, `move`, `exit`; `mouse`, `hover`, told by event (The pointer) |
  | `layout` | `frame.list`, `frame.get`, `frame.at` | `frames` |
  | `shape` | `screen.shape`, `screen.cursor`, `screen.wait` without `pattern`, `frame.heat`, `frame.idle` | `screen`, `cursor`, `text`, `idle`, `colors` |
  | `words` | `screen.shape` with `words` | |
  | `text` | `screen.text`, `screen.cells`, `screen.find`, `screen.wait` with `pattern`, `frame.text`, `session.info` | |
  | `keys-arrows` | `input.grab` of named keys that are not text: the arrows, `home`, `end`, `pageup`, `pagedown`, `insert`, `delete`, `f1`..`f12` | |
  | `keys-grab` | any other `input.grab`; `widget.show` with `modal` | |
  | `keys-read` | | `input` |
  | `keys-send` | `input.send` of `keys` alone, each a move: the arrows, `home`, `end`, `pageup`, `pagedown`; not `host` | |
  | `clock` (lowered) | `clock.now`, `clock.zone` | |
  | `storage` | `storage.get`, `.set`, `.remove`, `.list` | |
  | the handle given | `file.stat`, `.read`, `.list` | |
  | `files-write` | `file.write` | |
  | `probe-git`, `probe-system` (lowered) | `probe.git`, `probe.system` | |
  | never | `session.resize`, `.colors`, `.handoff`, any other `input.send`, `input.click`, `tape.*`, `layer.*`, `widget.focus`, `widget.blur`, the other `app.*`, `debug.*` | `apps` |

- A degree not held: lowered to the degree held (`Verdict::Lower`);
  see The cut answers. A topic not held, a degree or a permission:
  subscribed, no event comes. A closed topic: `denied`.
- An act not held, a closed method: `denied`, the hint naming the
  permission (`grants::denied`). A method `Gate::Lowered` (`clock.*`,
  `probe.*`)
  is answered without it, in a lesser form marked `"degree": "none"`;
  never `denied`.
- A bound connection whose app left the table: `denied`, every request.
- The names (`grants::Permission`): `layout`, `shape`, `words`, `text`,
  `front-widget`, `front`, `screen-wide`, `keys-arrows`, `keys-grab`,
  `keys-read`, `keys-send`, `pointer`, `clicks`, `clicks-grab`, `clock`, `storage`,
  `files`, `files-write`, `probe-git`, `probe-system`, `limit-memory`,
  `limit-time`. Proposed, as the list of the plan.
- **Its own** (`driver/own.rs`): a connection bound to an app that
  does not hold the whole session (`Grants::narrowed`: a store app; a
  child or a foreground app that declared) sees its own objects alone,
  those of the connections of its app. `app.list`: its entry;
  `draw.list`, `widget.list`: what its connections own (`owner`);
  `draw.update`, `draw.remove`, `draw.ext {id}` on a sprite it did not
  put: `no-sprite`, as an id that does not exist; `draw.clear {all}`:
  its own. `widget.set`, `.hide`, `.ask`, `.release` are of the
  connection already. Topic `widgets` (events, snapshot): its own
  widgets alone. Below `layout`, `frame` of `widget.list` and
  `widgets`: 0, as `move` tells it. Errors `no-frame`, `no-sprite`: no hint.
  `screen.text`, `screen.cells {sprites: true}`, with `text`: the
  sprites of its connections alone (`owners`, set by the driver;
  `Scene::compose_of`).
- **Where it landed** (`lower::landing`, principle 3): in `draw.list`,
  `screen`, `visible`, `covered` of a sprite anchored by what the app
  may not read are told at the degree that would have told it: `anchor
  {text}` a listed word (literal) at `words`, a word of the user at
  `shape`, else `text`; `{cursor}`, `{auto}` at `shape`; else `screen`
  null, `visible` false, `covered` 0, as a sprite not placed yet. A
  store app's `frame`: 0 below `layout`; `NOWHERE` told as its
  surface's frame. The errors of `draw.put`, `draw.update` on an
  anchor are of its syntax alone (an empty text, a bad regex): they
  tell nothing of the screen.
- **A store app** (`driver/own.rs`), besides:
  - Its band of layers: `layer` of `draw.put`, `draw.ext`, of
    `draw.update` and `widget.show` when given, is replaced by its own,
    `-(2 + id % 97)` behind (between `wallpaper` and `back`), `2 + id %
    97` in front (between `front` and `hud`). In front only when asked
    (a positive layer, `front`, `hud`; a modal) and held: `front` for a
    sprite, `front-widget` or `front` for a widget; else behind, the
    lesser form. A widget shown without `layer`: the default (`back`;
    raised while focused) with `front-widget` or `front`; else its band
    behind, focused or not. `layer.*` closed (the table).
  - Its surface (`[app] surface`; `grants::Surface`, clipped by
    `ptyrc_rules::surface::clip`): its frame is the
    one `app.start {store, frame}` names, else `[app] frame`, else
    `active`, resolved at the
    start; `app.move` moves it. `frame`: `frame` of `draw.put`,
    `draw.ext` without `id`, `widget.show`, and of `draw.update` and
    `draw.ext {id}` when given, is replaced by its frame: clipped to its
    view, which it follows. `screen`: as named with `screen-wide`, else
    as `frame`. `widget`: a widget on its frame, as named with `layout`;
    a bare sprite on `rpc::NOWHERE`, a frame id no frame has: put,
    listed, never shown. Below `layout` its widgets are told in their
    own cells (`lower::own_widget`, `lower::in_widget`: `rect` at 0, 0;
    every `hover`, `mouse`, on one or elsewhere, a leave too, less the
    corner of the one named, else of its first placed, `frame` 0; none
    placed, not told; not in `draw.list`); its widgets moved to an heir
    or by `app.move`, nothing told but `widgets`.
    Clipped, never refused; nothing in the answers tells it. Its frame
    gone (a new layout): the pane that took its place, if one did
    (`driver/heir.rs`, the rule of `_cli.heir`: a usable pane of the
    same key over half of the smaller of the two, in proportion after a
    resize; the most overlap), is its frame; the sprites it put there
    or on `NOWHERE`, and its widgets there, go along; it is told `move
    {frame}`, then `size`, when subscribed. No heir: what it draws goes to `NOWHERE` until
    moved.
  - Limits of the driver, all its connections: 256 sprites
    (`draw.put`, `draw.ext` without `id`), 16 widgets (`widget.show` of
    a new tag), 32 subscriptions. Past one: `not-usable`, the message
    and the hint name it.
- **Keys.** The keys of its focused widget and of its grab come
  without a topic; `input`, every key, is `keys-read`. A grab:
  `keys-arrows` or `keys-grab` by its keys; a modal: `keys-grab`.
- **The pointer** (`driver/own.rs`: `emit_pointer`). `mouse` and
  `hover` are open; each report on a sprite is told to an app that does
  not hold the whole session when on its own widget, or its own sprite
  in front of the text (layer above 0); else with `clicks` (`mouse`),
  `pointer` (`hover`). The leave (`sprite` null) goes to those told the
  last `hover`, and to those that hold `pointer`. A click is taken from
  the program when a listener of the whole session hears it, or one
  told it on its own thing, or one that holds `clicks-grab`; else the
  program has it too.
- **The pointer told to an effect** (`nozzle::Nozzles`; sent by
  `driver/nozzle.rs`): `pointer`,
  `bomb` (booleans) in the `params` of the effect of `draw.put`,
  `draw.update` are the driver's, taken out before the effect sees
  them; any connection. `pointer`: on each host move the driver tunes
  the effect with `hover`, the cell of its canvas under the pointer
  (shown, in the view of its frame), or null, when it changes. `bomb`:
  a press on its canvas, then its release: `bomb` `[x, y, ms]`, with
  `dx, dy` when released on another screen cell. The app is told
  nothing (principle 2): no permission. The press, its drags and
  release are taken from the program when the app holds `clicks-grab`
  or the whole session; else the program has them too. The host mouse
  is asked while such an effect is (`hover`, `mouse` heard by the
  driver).
- **The driver's looks** (`driver/own.rs`), for every such app: a
  `border` of `widget.declare`, `widget.show` that is `alert` (or of
  that `base`), or double lines (`double`, `╔═║`...) on a background
  (`bg`, `inverse`, of the style or the title's): `plain`. Not of a
  store app (its band): a layer of the top band (`hud`, 100 and above),
  a modal without `layer`: 99.

**The cut answers** (`lower`: `plan`, `Cut`; `Driver::dispatch`).
An app that holds less than `text` is answered in the same form, cut
to its degree; the answer bears `"degree": NAME` (`none`, `layout`,
`shape`, `words`). The request is asked of the engine in a lesser form,
or answered without it; the answer is built from the members known,
not by removing from the whole.

| asked | held | answered |
|---|---|---|
| `screen.text`, `screen.cells` | `shape`, `words` | the rows of `screen.shape`, with the words held; `cells`: one run a row, `{"t"}` alone; `ansi`, `sprites` ignored |
| `screen.shape` with `words` | `shape`; `words` | no word; the words held among those asked |
| `frame.text` | `shape`, `words` | each remembered line as its shape (`lower::mask`) |
| `screen.text`, `.cells`, `.shape` | less than `shape` | empty lines, the size and the rect |
| `frame.text` | less than `shape` | `{"lines":[],"y0":0}` |
| `frame.heat` | less than `shape` | `9` and `.` everywhere |
| `frame.idle`; `screen.wait` without `pattern` | less than `shape` | `{"score":1,"idle":true,"free":1}`; matched at once |
| `screen.cursor` | less than `shape` | not visible, at 0, 0, no frame, an empty trail |
| `screen.find`, `screen.wait` with `pattern` | `words` | a word held, literal: found whole, case ignored (`\bWORD\b`: `_` is of a word here, not in the shape) |
| the same | else | no match; the wait answers at once, `matched` false (true with `gone`) |
| `frame.list`, `frame.get` | `layout` and above | `key` and `support` null |
| the same, `frame.at` | less than `layout` | one frame, whatever was named: the surface; `frame` in every request above is ignored |
| a frame info | less than `shape` | idle, `origin` 0, 0, `extent` the view |
| a frame cell: `frame.at`, a match's `x`, `y`, `pos` of events `mouse`, `hover`; an anchor `{at}` of `space` `frame` (or none) of `draw.put`, `.update`, `.ext` | less than `shape` | told unscrolled: less the `origin` of its frame (a pending wait's: at its answer), a cell of the view (`lower::unscrolled`); the anchor put in `view` (`lower::in_view`; a negative coordinate: in `frame`, plus the origin at the request) |
| `frame` of any request, `frame.at {name}` | less than `layout`; less than `shape` | the surface: the frame its draws are put on (`Surface::read`; raw for `widget`, `screen` with `screen-wide`; of a native app given a frame by the user, that frame: Move), told as frame 0 at the top-left: a frame info's `id` 0, each `rect`, `screen`, the `x`, `y` of `mouse`, `hover` less the corner of its view, their `frame` 0, `pos` as `x`, `y` (`lower::on_surface`); its widgets of `widget`, wherever placed, and every `mouse`, `hover` it hears: in their own cells (`lower::in_widget`); `frame.at` 0; `active`, `quietest`, `idle` (of the cursor, of the heat): `raw` |
| `session.info`; `hello` | less than `text` | `protocol`, `server`, `size`, `headless`; `host_colors` from `shape` |
| event `frames` | `layout` and above | the infos cut as above |

- `hello`: a connection of a child is known at accept (its process
  group); when the child holds less than `text` its `hello` is the cut
  one, token or not.
- Topics: a connection keeps what it subscribed to; each event is held
  to the grants of its app then (`driver::ear`). A topic not heard
  wakes nothing: not counted by the engine, nor for the host mouse.
- Errors: for such an app `no-frame` and `no-sprite` bear no hint (it
  lists frames, sprites).
- A pending request (`screen.wait`) is cut when it completes.
- A method the table lowers and `lower::plan` does not know: `denied`.
- Known holes: where an own sprite was placed (`draw.list`: `screen`,
  `frame`) tells where its anchor found the text.

Durations on the wire (`timeout_ms`, `ttl_ms`, `ms`, ...) are session
time: real time times `$PTYRC_CLOCK_RATE` (default 1), read by the driver
at its start and by `ptyrc.clock` at import. Programs in the pty keep real
time. Tests run at 5.

UTF-8 JSON, one object per line. Version 1. A line is at most 16 MiB: a
longer one is answered `bad-request` with a null `id`, then the
connection is closed.

```
server -> {"event":"hello","data":{"protocol":1,"server":"ptyrc/2.0.0",
           "session":"...","pid":1,"argv":["vim"],"size":[80,24]}}
client -> {"id":1,"method":"screen.text","params":{}}
server -> {"id":1,"result":{...}}
server -> {"id":1,"error":{"code":"no-frame","message":"..."}}
server -> {"event":"frames","data":{...}}          after subscribe
```

Error codes: `bad-request`, `unknown-method`, `bad-params`, `no-frame`,
`no-sprite`, `not-usable`, `timeout`, `gone`, `denied`, `cancelled`
(the user said no), `no-file` (no such file handle, asset or child),
`internal`.

An error may carry `"hint"`: what to try, in one line. The valid values
(frames, sprites, key names, colours, anchors, topics, extensions,
effects) and the nearest one (`did you mean active?`). The driver writes
it (`ptyrc-server/src/hints.rs`), so every client reads the same words.

Methods (`frame` is a frame id or name, default `"raw"`):

| method | params | result |
|---|---|---|
| `auth` | `token` | `{"app":id,"identity":name}`; see Permissions |
| `session.info` | | hello data (`active_at` with it), `alt_screen`, `title`, `driver_pid`, `headless`, `grabbed`, `handoff` (a successor waits), `tape` (a replay), `"modes":{"app_cursor","bracketed_paste","mouse":[1000,...],"mouse_sgr"}`, `"host_colors":{"fg","bg","from":{"fg","bg"}}` (`from`: `host`, `option`, `client`, `default`) |
| `session.resize` | `size`: `[c, r]` | `{}`; headless only |
| `session.colors` | `fg`, `bg`, `ask` | `host_colors`, and `asked`; see Rendering |
| `session.handoff` | `hangup` (true) | `{}`; the end of the app is a handoff: the driver ends as ever, then its caller puts a successor on the host terminal. `hangup`: SIGHUP to the app, SIGKILL after 1 s; false: the client makes the app leave. `bad-request` without a successor (`ptyrc run`) |
| `screen.text` | `frame`, `rect`, `ansi`, `sprites` | `{"lines":[...],"size":[c,r],"rect":[x,y,w,h]}` |
| `screen.cells` | `frame`, `rect`, `sprites` | `{"rows":[[run,...],...],"size":[c,r],"rect":[x,y,w,h]}` |
| `screen.find` | `pattern`, `regex`, `ignore_case`, `frame`, `known` | `{"matches":[{"frame","x","y","len","text","screen":[c,r]\|null}]}` |
| `screen.shape` | `frame`, `rect`, `words` | as `screen.text`: where there is ink, and the words named; see below |
| `screen.cursor` | `trail` | `{"x","y","visible","frame","pos":[x,y],"trail":[[ms,x,y],...]}`; `frame`: the innermost frame showing it, `pos`: its cell there |
| `screen.wait` | `pattern` or `stable_ms` or `idle` (or `gone`), `timeout_ms`, `frame` | `{"matched":bool,"match":...}`; with `idle`: `{"matched":true,"match":null,"frame":id,"idle":{"score","idle","free"}}`, the frame name resolved at each look |
| `input.send` | `text` or `keys` or `bytes` (base64), `paste` (bracketed when the app asked; `ESC [201~` in the text left out), `host` (typed as on the host keyboard: hotkey, focus, grab) | `{}` |
| `input.click` | `x`, `y` (screen cell), `button`: `left`, `middle`, `right`, `wheel-up`, `wheel-down`, `wheel-left`, `wheel-right`; `mods`: `shift`, `alt`, `ctrl`; `count` (1 to 3); `to`: `[x, y]` | `{}` |
| `input.grab` | `keys`: names (absent: all), `escape` (`ctrl+t`) | `{"escape":name}` |
| `input.release` | | `{}` |
| `tape.status` | | `{"t","end","records","next","paused","speed","done"}`, seconds; a replay only |
| `tape.step` | `records` (1) | status, once paused there |
| `tape.seek` | `t`: tape seconds; before now: replayed from the start | status, once paused there |
| `tape.play`, `tape.pause` | `speed` | status |
| `tape.quit` | | `{}`; the replay ends |
| `frame.list` | | `{"frames":[info,...],"layout":id}` |
| `frame.text` | `frame`, `y0`, `y1` | `{"lines":[...],"y0":n}` remembered buffer; default: the island on screen |
| `frame.heat` | `frame` | `{"rows":["0123...",...],"classes":["ht.p...",...]}` |
| `frame.idle` | `frame` | `{"score":0..1,"idle":bool,"free":0..1}` |
| `frame.get` | `frame` | `{"frame":info}` |
| `frame.at` | `x`, `y`, or `name` | `{"frame":id,"pos":[x,y]}` |
| `draw.put` | sprite | `{"id":n}` |
| `draw.update` | `id`, patch; `effect`: tune the running effect, or start another; `rows`: rows of the content redrawn (`grid`) | `{}` |
| `draw.remove` | `id` | `{}` |
| `draw.clear` | `all` | `{"removed":n}` |
| `draw.list` | | `{"sprites":[{..., "style":{...}, "screen":[x,y]\|null, "visible":bool, "covered":0..1}]}`; `style`: that of the content, of the first frame, of the first run; absent when none or an effect |
| `draw.ext` | `name`, `function`, `params`, sprite fields; with `id`: redraw that sprite in place (content or effect replaced, the rest kept unless given) | `{"id":n}` |
| `draw.exts` | | `{"exts":[{"name","functions":[...]}],"effects":[...]}` |
| `layer.define` | `name`, `z` | `{"layers":[{"name","z"}]}`; see Layers |
| `layer.list` | | the same |
| `widget.declare` | `widgets`: `[{tag, name, size, content}]`, `border` | `{"tags":[...]}`, the connection's; see Widgets |
| `widget.show` | `tag`, `frame`, `prefer`, `fill`, `margin`, `title`, `border`, `layer`, `modal` | `{"widget":info}` |
| `widget.set` | `id`, `variant`, `content`, `title` | `{}` |
| `widget.hide` | `id` | `{}` |
| `widget.ask` | `id`, `quiet`, `escape`, `close` | `{"widget":info}`; see Asking and focus |
| `widget.release` | `id` | `{}` |
| `widget.focus` | `id` (absent: the next) | `{"widget":info \| null}` |
| `widget.blur` | | `{}` |
| `widget.list` | | `{"widgets":[info,...]}`, every connection's |
| `widget.borders` | | `{"borders":[name,...]}` |
| `app.list`, `app.start`, `app.stop`, `app.pause`, `app.resume`, `app.restart`, `app.forget`, `app.move`, `app.permissions` | | see Apps and the manager, Methods; Permissions |
| `clock.now`, `clock.zone`, `storage.get`, `.set`, `.remove`, `.list`, `app.result`, `file.stat`, `.read`, `.list`, `.write`, `probe.git`, `probe.system` | | see Host functions |
| `batch` | `calls`: `[{"method","params"}]` | `{"results":[{"result"} or {"error"},...]}`, applied in one repaint |
| `subscribe` | `topics`: `screen`, `cursor`, `frames`, `text`, `idle`, `draw`, `input`, `mouse`, `hover`, `size`, `colors`, `widgets`, `apps`, `move`, `exit`; `snapshot` | `{}`; with `snapshot`, then the state now as events, to this client: `idle` per frame on screen, `cursor`, `frames`, `size`, `widgets` per widget, `apps` per app |
| `debug.overlay` | `what`: `frames`, `heat`, `off` | `{}` |
| `debug.dump` | | app grid, host grid, sprites, frames |

Host functions (`driver/hostfn.rs`; the contract:
`plan/sessions/20112026-01-store/design/host-functions.md`):

| method | params | result |
|---|---|---|
| `clock.now` | | `{"unix_ms","zone","offset_s","abbr","next"}`: the machine's zone; `next`: when the offset or the abbreviation changes, ms, or null |
| `clock.zone` | `zone`: an IANA name, or `"local"`; `at`: 1..64 instants, ms (absent: now) | `{"zone","offsets":[{"at","offset_s","abbr","next"}]}` |
| `storage.get` | `key` | `{"value":str\|null}` |
| `storage.set` | `key`, `value`: a string, 256 KiB | `{"used","quota"}` |
| `storage.remove` | `key` | `{}` |
| `storage.list` | | `{"keys":[{"key","size"}],"used","quota"}` |
| `app.result` | `value`: any JSON, 64 KiB serialised; `status`: 0..255, default 0 | `{}` |
| `file.stat` | `file`: a handle; `name`: a file of a `dir` | `{"exists","size","mtime_ms"}`; absent: `{"exists":false}` |
| `file.read` | `file`, `name`, `as`: `text`, `base64`; `offset`, `len` (1 MiB at most) | `{"text"\|"base64","size","mtime_ms","eof"}` |
| `file.list` | `file`: a `dir` | `{"entries":[{"name","size"}]}` |
| `file.write` | `file`; `text` or `base64`: the whole, 1 MiB; `if_mtime_ms` | `{"size","mtime_ms"}` |
| `probe.git` | `repo`: a `dir` handle, absent: the program's directory; `parts`, `log`: 1..200, `since`: a stamp | `{"repo":{...}\|null,"stamp"}`, or `{"unchanged":true,"stamp"}` |
| `probe.system` | `parts`: `glance`, `logins`, `listeners`, `disks`; `top`: 0..16 | `{"glance","logins","listeners","disks"}` |

- What reads a disk or runs `git` runs on a worker (`hostio.rs`), in
  order; the request is pending and completed from the loop, woken by
  a socket pair. The disk (`clock.*`, `storage.*`, `file.*`): one
  lane, one thread. The probes: a lane an app, run by a pool of four
  threads (`hostio::POOL`), one job of an app at a time, the apps in
  turn; a `git` that hangs holds a thread 2 s a command, 16 s a probe
  of every part, and delays its own app's probes only (and the others'
  past four such). 64 waiting a lane, then `not-usable` (`host busy`). Pending: not in a `batch`
  (`bad-request`). A new kind of request is a job, a function of its
  lane's state; the plumbing does not change.
- A connection with no app (the user's): `clock.*` answered; the
  rest `not-usable` (`no app: ...`). A native app is served as a store
  app, its storage under `native/NAME`; it is given no file.
- `clock.*`: the wall clock of the server (`PTYRC_CLOCK_RATE` does not
  scale it). Zones: the system database (`$TZDIR`, else
  `/usr/share/zoneinfo`), read by `ptyrc-core/src/zone.rs` (TZif v2+, the POSIX
  footer past the last transition; no crate). `local`: `$TZ` of the
  driver (a name, an absolute path, a POSIX rule), else
  `/etc/localtime`, else UTC; named as in the database, else `local`.
  A zone name: components of `[A-Za-z0-9._+-]`, 1 to 64 bytes, none
  starting with `.`, 3 at most; the file found, links followed, must
  lie in the database. Else, and a zone not known: `bad-params`. No
  database: `UTC` and `local` (UTC) alone, the rest `not-usable`. Not
  held: `unix_ms` the session time of the app (0 at the start of its
  run), zone `UTC`, offset 0, `"degree": "none"`.
- `storage.*`: of the identity (`Identity::key`), in
  `<state>/ptyrc/storage/<key percent-encoded as Origin::dir_name>/`
  (`native%2FNAME` for a native app), 0700, a file 0600 a key. A key:
  1 to 64 bytes of `[A-Za-z0-9._-]`, not starting with `.`; else
  `bad-params`. 64 keys, 1 MiB in all, 256 KiB a value: past one,
  `not-usable`, nothing written. A write: a temp file (`.KEY.new`), a
  rename. The directory opened `O_NOFOLLOW | O_DIRECTORY`, each value
  `openat` with `O_NOFOLLOW`: a link is not followed (read: `null`;
  written over: replaced). `storage.set`: 16 a second an app, then
  `not-usable`. A connection with no app: `not-usable`. Kept by an
  update; removed by `ptyrc store rm --purge`.
- `file.*` (`files.rs`): a handle of the app's `app.start {files}`
  (`App::file`), never a path; else `no-file`, the hint naming
  `[options] x = { type = "file" }`. `name`: a file of a `dir`
  handle, as a key. The directory holding the name is opened and its
  real path (`/proc/self/fd`) compared with the one named: moved,
  `not-usable`. The name is opened under it `O_NOFOLLOW |
  O_NONBLOCK`: a regular file, else absent (`stat`: `{"exists":
  false}`; `read`: `no-file`). A file read: 16 MiB at most, 1 MiB an
  answer. `file.list`: the regular files of a valid name, by name,
  1024 at most. `file.write`: the handle writable (`write = true` and
  `files-write`), else `denied`; a file handle; the whole, 1 MiB; a
  temp file beside it, the mode of the file replaced (0600 new),
  `fsync`, a rename: a link in its place is replaced, not followed.
  `if_mtime_ms` not the file's: `not-usable`, nothing written. 16 a
  second an app with `storage.set`.
- `probe.*` (`ptyrc-probe`): not held, `{"repo": null, "degree":
  "none"}`, every part empty with `"degree": "none"`, at once, in a
  `batch` too. `probe.git`: `repo` a `dir` handle (a `file` one:
  `bad-params`), absent: the working directory of the session's child
  (`/proc/PID/cwd`, read at each request); a real read a second an
  app; sooner, the last answer to the same params (`unchanged` when
  `since` is its stamp), other params `not-usable`. `probe.system`: a
  `Sampler` an app, on its probe lane, dropped with the lane when the
  app leaves the table.
- `app.result`: kept with the app's entry, the last of the run; told
  in its info (`result`) and so in the `apps` event at its exit. A
  connection with no app: `not-usable`. `ptyrc app ID --wait` (the
  default with `[app] wait = true`; `--no-wait`): waits for the end,
  prints the value (a string as it is, a list a line each, else JSON;
  `--json`: JSON), control characters escaped as `\u{..}`, to a
  terminal glyphs only; exits with its status, the runner's own
  failure first; no result: 1, nothing printed.
  `ptyrc app ID` waits first for the end of `init` (the runner's log
  line `ptyrc-box: init done`; 60 s at most): an app that exited in
  it, its last five log lines on stderr, the command's status its
  own. `--no-wait`: neither wait (400 ms alone, `START_WAIT`).

Frame info: `{"id","kind":"raw"|"pane"|"chrome","state":"candidate"|
"stable"|"inactive","usable","rect":[x,y,w,h],"origin":[x,y],
"extent":[y_min,y_max],"key","support":"vim"|null,"idle":0..1,
"is_idle":bool}`.

`screen.shape`: the shape of the text, without the text (the degrees
`shape` and `words` of `plan/store-model.md`; no permission is checked
yet).

- The wrapped program's cells, never the composed picture: no
  `sprites`, no `ansi`. The view only; no twin of `frame.text`.
- One character per cell of the rect: string index is column. A blank
  cell is a space, an inked one `#`; a wide glyph is `##` (its spacer
  is inked too). `screen.text` gives one character per glyph. Trailing
  spaces are trimmed; every row of the rect is answered, an empty one
  `""` (headless too).
- Inked: the cell's text is not blank (not empty, not whitespace).
  Style and colour are not looked at, nor answered (not
  `Cell::has_ink`). Box-drawing is ink.
- `words`: the exceptions. A cell of a match is answered as on screen,
  case kept. Each word: letters and digits (Unicode alphanumeric), 3
  to 32 characters, each one cell wide; 32 words at most. A list that
  breaks a rule: `bad-params`, the message naming the word and the
  rule, the hint the rules (`hints::words`).
- Matching: literal, case ignored (simple lowercase, per character; a
  word whose lowercase changes its length is refused), whole words:
  the cells before and after are not alphanumeric (a blank,
  punctuation, `_`, the edge of the row). `fish_food` shows `fish` and
  `food`; `fishing`, `toys` show nothing. A match lies in one row; its
  bounds are judged on the full row, not the rect: a rect that cuts a
  word shows the cells of the match inside it. Wide cells never match.
- The mask and the matching: a pure function of `ptyrc-core`.

Keys for `input.send`: `enter`, `tab`, `esc`, `space`, `backspace`,
`delete`, `up`, `down`, `left`, `right`, `home`, `end`, `pageup`,
`pagedown`, `insert`, `f1`..`f12`, `ctrl+<x>`, `alt+<x>`, `shift+tab`; any
other string is sent as text. Arrow keys follow the app's cursor-key mode.
A string plainly meant as a key and that is not one is refused
(`bad-params`, nothing of the list is sent): a modifier prefix (`ctrl+xx`,
`shift+up`), `f13`, a key name in another case (`Enter`), a common alias
(`return`, `escape`, `pgdn`, `ctrl-c`). The hint names the key meant.
`subscribe` refuses an unknown topic.

Event `idle`: `{"frame","idle","score","free"}`, per frame on screen,
when `idle` changes. The watch runs while subscribed or while a
`screen.wait {idle}` is pending. It looks when the heat says the first
busy frame can be idle (`HeatView::idle_in`: the time for the share of
still cells to reach 0.8 if nothing changes), and 250 ms at the
earliest after a look when the screen or the layout changed; an idle,
quiet screen costs no wake-up. A frame is not idle until seen so; a
late subscriber asks for a snapshot. Event `cursor`: the result of
`screen.cursor` without the trail, when the cursor moved on the screen
or in its frame (a scroll under it). Event `text`:
`{"frame","rows":[y,...],"origin":[x,y],"rect":[x,y,w,h]}`, per frame
on screen and per burst: the frame rows in view whose text is not what
the frame last showed there, and the view; sent when a row changed or
the view moved. A row that comes into view is not a change; styles are
not text. The base is the screen when the first client subscribes.
Event `draw`:
`{"removed":[ids],"frame","rows":[from,to]|null}`, sprites removed with
a collected island (`rows`) or a dropped frame (`null`). Event `mouse`:
`{"sprite","button","action","mods":[...],"at":[x,y]|null,"x","y",
"frame","pos":[x,y]|null}`, a report of the host mouse on a sprite:
`button` as in `input.click`, or `none`; `action`: `press`, `release`,
`drag`, `move`, `wheel`; `at`: the cell in the sprite, `x`, `y`: the
screen cell, `pos`: the cell in `frame`; `at`, `frame` and `pos` are
null for a drag or a release outside the sprite. Event `hover`:
`{"sprite":id|null,"at":[x,y]|null,"x","y","frame","pos":[x,y]|null,
"mods":[...]}`, a move of the host mouse with no button down, the
fields as in `mouse`; `sprite`, `at`, `frame` and `pos` are null in the
one event sent when the mouse leaves the last sprite told for no
sprite. Sent to every listener, whoever owns the sprite.

## CLI

`ptyrc <verb>`; `-s/--session` on every client verb (`auto`: the session
typed in last, see Protocol); `--json` where a human
form exists.

```
ptyrc run [--name N] [--headless --size CxR] [--host-log F]
          [--transparent] [--no-presets] [--coalesce-ms N]
          [--host-fg COLOR] [--host-bg COLOR]
          [--record FILE [--record-input]] [--no-hotkey] [--app APP]...
          [--] CMD...
ptyrc replay FILE [--name N] [--speed X] [--until T] [--step] [--hold]
          [--no-presets | --presets] [--snap | --check SNAPS] [--at T,...]
ptyrc tape [status | step [N] | seek T | play [SPEED] | pause | quit]
ptyrc snap                        what is shown and the frames, JSON
ptyrc ls                          sessions; ACTIVE: the time since the
      user typed there; `*`: the one `-s auto` takes
ptyrc text [-f FRAME] [--ansi]    screen as plain text
ptyrc text [-f FRAME] --shape [--word W]...   the shape: `#` per inked
      cell, the words W as shown (`screen.shape`)
ptyrc find [-E] [-i] PATTERN      matches with coordinates
ptyrc cursor
ptyrc send TEXT                   type text
ptyrc keys KEY...                 press keys
ptyrc wait [PATTERN] [--stable MS] [--idle] [--gone] [--timeout MS]
ptyrc frames [--watch]
ptyrc heat [-f FRAME] [--classes]
ptyrc widgets [--watch]           widgets, their variant and place;
      --watch: then one line per change
ptyrc idle [-f FRAME]             score; status 0 when idle, 1 when not
ptyrc draw text|ext|effect|exts|rm|ls|clear ...   (sprites persist)
      [--layer back|front|N] [--blend normal|tint] [-z N]
      draw ext --id SPRITE NAME FUNCTION [JSON]   redraw in place
      draw effect --id SPRITE NAME [JSON]         tune in place
ptyrc show                        live mirror of the remote screen
ptyrc attach [--detach KEY] [--resize] [--sprites]
ptyrc grab [KEY...] [--escape KEY]   grabbed keys, one JSON line each
ptyrc click X,Y | --text [-E] [--nth N] PATTERN  [-b BUTTON]
      [-m MOD]... [--count N] [--to X,Y]
ptyrc shot [--svg|--html|--ansi] [-f FRAME] [--sprites] [--no-cursor]
      [-o FILE]
ptyrc events [TOPIC...] [--snapshot]   JSON events, one per line;
      all topics but `mouse`, `hover` and `move` when none is named
ptyrc debug overlay frames|heat|off ; ptyrc debug dump
ptyrc call METHOD [JSON]          raw request
ptyrc app [NAME [OPTION...]]      a client app: `ptyrc-app NAME...`
ptyrc app ID|ORIGIN [OPTION...]   an installed store app, started by the
                                  driver; `--help`: its options
ptyrc python [FILE [ARG...]]      Python with `pilot` connected:
      a console, or FILE run as `__main__`
ptyrc manage [ls | start | stop | pause | resume | restart | forget |
      move | frames | log]        the apps of the session; alone: a
      menu (Apps and the manager)
ptyrc tmux attach [-t SESSION] [-L NAME | -S PATH] [--app APP]...
ptyrc tmux detach [-t SESSION] [-L NAME | -S PATH]
ptyrc tmux restart [-t SESSION] [-L NAME | -S PATH] [--app APP]...
ptyrc store add ORIGIN[@REF]|NAME [--latest] [--force] [--yes]
      [--prebuilt]
ptyrc store rm ID|ORIGIN [--purge] ; update [ID|ORIGIN...] [--latest]
      [--force] [--yes] [--prebuilt] ; ls ; show ID|ORIGIN|NAME ;
      search WORD ; sync ; registry ls | add NAME URL|DIR [--path |
      --api] | rm NAME
                                  store apps (store-model.md, Install)
ptyrc dev new NAME [--rust] ; dev check [DIR] ; dev entry [DIR]
      [--remote NAME] ; dev test [DIR] [--size CxR] [--for T] [--at T,...]
      [--seed N] [--tape F | --screen F] [--deny P,...] [--key T:KEY]...
      [--event T:TOPIC:JSON]... [--NAME VALUE...] ; dev test [DIR]
      --unit [FILE] ; dev test [DIR] --cases [NAME...] [--bless] ;
      dev probe git [DIR] | system [--parts P,...] ; dev run [--untimed]
      [DIR] [--NAME VALUE...] ; dev push [DIR...] [--git [--remote NAME]]
      [--registry NAME] [--description TEXT] [--token TOKEN]
      [--show-token] [--dry-run] ; dev build [DIR] --out FILE [--force]
      ; dev vet [DIR] [--out FILE] [--force]
                                  an app's author (store-model.md, Tools)
ptyrc dev index DIR [--out F] [--html F] ; dev registry-check BASE HEAD
      --author NAME [--maintainers F] [--repo DIR]
                                  a registry's CI (store-model.md, Registry)
```

`ptyrc app` executes `ptyrc-app` with its arguments as given, after
`app.enrol` when the app declares (Permissions, Foreground apps); `ptyrc
python` `ptyrc-python`; `-s` becomes `$PTYRC_SESSION` and unsets
`$PTYRC_SOCKET`. The program is taken from `PATH`; else from `.venv/bin`
or `venv/bin` in the current directory or one above it; else from the same
above the `ptyrc` binary. None: status 127.

`ptyrc app WORD`, `ptyrc manage start WORD` and the menu of `ptyrc
manage` start an installed store app when `WORD` is its origin, or its
id and no native app has that name (a native name first): `app.start
{store, args}`, the options read from `[options]` of its manifest
(`--NAME VALUE`, `--NAME=VALUE`; yes or no: `--NAME`, `--no-NAME`).
The verb ends once the app has started (the pop-up answered); the app
is a child of the driver. In the menu a store app's help begins
`store, TIER:`; one whose id a native app has goes by its origin.

`ptyrc dev test` runs `ptyrc-box --headless` with what the manifest
declares, the options resolved as `ptyrc app` resolves them; its
other flags are the box's (`rust/ptyrc-box/README.md`; `ptyrc dev test
--help`). A flag of `dev test` is its own before `--`, an app's option
of the same name goes after.

- `--unit [FILE]` (`ptyrc-box --unit FILE --script APP.js`): the unit
  tests of a script app, FILE of its tree (`tests.js`), loaded with
  `"ptyrc:unit": true` in `init`, the app's `init` not called; each
  export `test_*`, in the order of the names, in an `event` of its own;
  10 s a test, 60 s the file. No session: `call` answers `not-usable`.
  `ok NAME` or `FAIL NAME` a line, then the count; status 1 when one
  fails. A Rust app has none: `cargo test` builds it natively
  (`ptyrc_app::native`).
- `--cases [NAME...]` (`dev/cases.rs`): each `tests/CASE.args` of the
  tree, the words after `ptyrc dev test .` (white space, `#` comments),
  run in the tree, its report against `tests/CASE.txt`; the NAMEs
  alone when given. A line a case, a diff for a failure; status 1 when
  one fails. `--bless`: each `CASE.txt` written from the run.
  `rust/ptyrc-cli/tests/store_apps.rs` runs it on every tree of
  `plugins/store-apps/` (`PTYRC_BLESS=1`: `--bless`).

`ptyrc dev probe git [DIR]`, `ptyrc dev probe system` (`dev/probe.rs`):
what the driver's probe (`ptyrc-probe`) answers now, as JSON, the
params as an app gives them (`--parts`, `--log N`, `--top N`): a
fixture for `dev test --probe git=FILE.json` (`system=`). git: the
repository holding DIR, `days` in UTC; system: a second sample a
second after the first.

A registry server (`registry/API.md`): `[[registry]] name, api =
"https://HOST"` in `<config>/ptyrc/store.toml`; no `store.toml`: the
default, `ptyrc` at `https://store.ptyrc.top` (`PTYRC_NO_DEFAULT_REGISTRY`
set: none). Its index is written to `<cache>/ptyrc/registry/NAME/` as
pointers; fetched again when a minute old. An app pushed as an archive
has the origin `HOST/NAME` (`NAME` its `[app] id`), its revision the
sha256 of the archive; `store add NAME`: the first registry server that
lists it. A Rust app is built here; without `rustc`, or with
`--prebuilt`, the module the server lists for that revision (its
sha256, imports of `ptyrc` only). HTTP by the system `curl`, else
`python3` (its standard library; `PTYRC_HTTP=curl|python` forces one).

`ptyrc dev push [DIR...]` (`dev/push.rs`), each DIR in turn: `dev check`'s checks and no
`TODO`, every file text (UTF-8, no NUL), a Rust app built when `rustc`
is there; then the files the app uses (`tree::used`; the others said,
`left out: ...`) packed (`.tar.gz`, one byte string a tree) and
`POST /v1/push/tar`; `--git`: HEAD of the repository holding DIR,
clean and on its remote, `POST /v1/push/git`. To `--registry`, else the
first `api` of `store.toml`. The first push of a name answers its token,
written to `<config>/ptyrc/tokens.toml` (`["HOST"] NAME = "TOKEN"`,
0600); a later push sends it. Prints `ptyrc store add ID`. Several
DIR: no `--token`, `--description`; the registry synced once, after.
`--dry-run`: nothing sent; the registry's copy synced (`MAX_AGE_API`)
and the revision named against it: its latest, listed and older or
yanked, not listed (and no token held), a new name, or the registry not
read. Status 0 when each is the latest, or no registry server; 3
otherwise; a problem of an app (1, 2, 5) before 3. `--json`: an array,
an object per DIR (`dir`, `kind`, `id`, `version`, `rev`, `size`,
`left_out`, `sent`; dry run `registry`: `listed`, `latest`, `token`,
`error`; pushed `tier`, `created`, `token` with `--show-token`). `ptyrc dev
build [DIR] --out FILE`: the store's build, the work in a new directory
of `TMPDIR`; a script app: status 2. `ptyrc dev vet [DIR] [--out FILE]`
(`dev/vet.rs`), what a registry's builder runs on an archive: the
checks of `dev check`, text only, no unused file, a Rust app built (the
module to FILE, required). Status 0 valid; 1 the app's fault (the
archive evicted), a line a problem; 2 usage; 3 not vetted here (no
`rustc` or target, no profile without `--force`, an I/O error). No
`HOME`.

The SDKs speak the protocol and nothing else: an SDK function is a
`call`, a canvas, or pure. Each tier has the same names: `"ptyrc"`
(`sdk/js/ptyrc.d.ts`) and `ptyrc-app`; the host functions (`now`,
`zone`, `civil`, `until`, `storage`, `asset`, `file`, `result`;
`host.rs`). **The deck**: `"ptyrc/deck"` (`sdk/js/interp`, compiled
into the interpreter) and `ptyrc_app::deck` (`deck.rs`, vendored into
each Rust app): widgets declared with their variants and kept drawn.
A `Deck` declares and shows each widget, renders the variant the
driver laid out (topic `widgets`), sends what changed at each `tick` in
one `batch` (one by one where `batch` answers `headless`), and holds
the handlers of its widgets: `key`, `paste` (`widget.ask`), `hover`,
`leave`, `closed`. Pieces: `Keys`, `Field`, `Listing`, `cut`, `fit`,
`wrap`. The Rust `Deck<S>` takes the app's state as `&mut S`. The
widgets are the driver's (ptyrc-core: widgets); the deck adds no
method.

`ptyrc run --app APP`: `ptyrc-app` (found as above) with the words of APP
is a child app of the session once the program has started (Apps and
the manager). Repeatable. Not with `--transparent` (status 2); no `ptyrc-app`:
status 127, nothing runs. The options of `run` come before the program: a
first word that starts with `-` is one (unknown: status 2); `--` before a
program that does.

### tmux

`ptyrc tmux attach` puts a driver under a running tmux session; `ptyrc
tmux detach` takes it away; `ptyrc tmux restart` puts a new one in its
place. The session stays in the tmux server: only
its client is replaced, on the same terminal. Windows, panes and size
are those of before; the screen is redrawn once.

- The session: `-t`, else the one of the pane the verb runs in
  (`$TMUX_PANE`), else the one tmux takes. The server: `-S`, `-L`, else
  that of `$TMUX`, else tmux's default.
- `attach`: the client of the session last active is replaced
  (`detach-client -E`) by `ptyrc tmux wrap` (hidden): a driver named
  `tmux-<session>` (`-2`, `-3`... when taken; what a name cannot hold is
  `_`) whose app is `tmux attach-session -t <id>`, as `ptyrc run` with
  its defaults. The verb returns when the driver answers, 5 s at most.
  The tmux session names the driver in its option `@ptyrc`, unset when
  the driver ends: client verbs typed in a pane need no `-s`.
- No client on the session and a terminal that is not a pane of its
  server: the driver starts here, in place of the verb. In a pane, or
  without a terminal: status 3.
- Attached already: nothing is replaced, status 0. One driver per tmux
  session.
- `--app APP`: `ptyrc-app` with the words of APP, a child app of the
  driver (`app.start`), once the driver answers, and on a session
  attached already. One that ends within 400 ms with an error: status
  1, the last line of its log shown, the session stays attached. No `ptyrc-app`: status 127,
  nothing is replaced.
- `detach`: `session.handoff`, then the client leaves through tmux,
  without a word on the terminal (hung up when tmux does not know it);
  the driver ends and executes a plain `tmux attach-session` in its
  place. Not attached: status 0, nothing is done. `-s` names the driver.
- `restart`: `detach`, then `attach` once the plain client is there:
  the driver is a new process image, of the binary that runs the verb
  (after a build, the new one), under the same client pid. The child
  apps the old driver ran (`app.list`: `child`, not `exited`, not the
  one of the hotkey) are started again on the new one, same `argv` and
  name, their state lost; then those of `--app`. Sprites, widgets and
  client apps of the old driver end with it. Not attached: `attach`.
  `-s` names the driver to end.
- Detached by tmux (`prefix d`), or the session killed: the driver ends
  with its client, as tmux would; nothing takes its place.
- The driver that does not start, or that breaks: a plain client is
  executed in its place, and `attach` fails with its message (status 5,
  carried by the option `@ptyrc-error`). The terminal is never left
  without a client by a failure of ptyrc.
- The hooks `client-detached` and `client-attached` of tmux run at each
  replacement. Other clients of the session are not touched.
- Code: `ptyrc-cli/src/tmux.rs` (the verbs), `ptyrc-tui-tmux::server`
  (the tmux server, asked through the `tmux` program),
  `ptyrc-proto::session` and `ptyrc._wire` (`@ptyrc`). The one place
  where the binary and the clients name a program: decided with the
  owner.

### Errors

On stderr: `ptyrc: <what failed>`, then one indented line saying what to
try. No panic, no errno number.

```
$ ptyrc run -- hto
ptyrc: hto: command not found in PATH
  did you mean htop?
$ ptyrc text -f activ
ptyrc: no-frame: no such frame: activ
  did you mean active? frames: 0, 1; names: raw, active, largest, quietest, idle
```

Exit status:

| status | meaning |
|---|---|
| 0 | done |
| 1 | a negative answer: `find` without a match (silent), `wait` timed out (says what was waited for), `click --text` without a match, `replay --check` with a difference (names each) |
| 2 | usage, or a request that is wrong: a bad key, colour, anchor, position, JSON, method, topic, session name for `run` |
| 3 | no session to talk to: none, not found, several and none chosen, `auto` and none typed in, dead (stale socket, removed), bad name; `run`: the name is taken, no socket directory |
| 4 | the request names what is not there or not usable: frame, sprite, widget, app |
| 5 | the connection or the system: closed by the driver, I/O |
| 126 | `run`: the command is there and cannot run: a directory, not executable, no interpreter |
| 127 | `run`: the command is not there |

Otherwise the status of `ptyrc run` is the app's (128 + signal when
killed). The Python pilot raises `PtyrcError` with the same `code`,
`message` and `hint`.

## Python

`python/ptyrc`: `Pilot` (blocking, stdlib sockets, one reader thread for
events), `Frame`, `Sprite` handles; mirrors the protocol one to one, plus
`wait_for`, context managers and `Pilot.spawn(argv, headless=True)` for
tests. `Frame.check_idle()` is the idle score, `Frame.is_idle` the
boolean; both ask the driver when read. `Pilot.shape(frame=None,
rect=None, words=())` and `Frame.shape(words=())`: `screen.shape`, the
lines. `Pilot.wait_idle(frame, timeout)`
and `Frame.wait_idle(timeout)`: one `screen.wait {idle}`, no polling.
`Sprite.visible`. `Sprite.tune(**params)`: `draw.update {id, effect}`
under the name of the sprite's running effect, known from the call that
started it, else asked once (`draw.list`). `Pilot.host_colors`; `spawn(host_fg=, host_bg=)`;
`alpha=` in `sprite_spec` and `draw`. `subscribe(*topics, snapshot=)`;
`events(*topics, timeout=)` ends on silence, `event(timeout)` returns
None on silence; both raise `PtyrcError` (`gone`) on a closed
connection. Inside `batch()`, `text`, `shape`, `find`, `sprites` and
`Sprite.info` return a container filled when the batch is sent.
`Cursor.pos`. Widgets: `Pilot.widget(tag, sizes, *, border=, title=,
frame=, prefer=, fill=, margin=, layer=, modal=)` declares the tag and shows it: `sizes`
is a list of `(w, h)`, or a dict of names to `(w, h)`; it returns a
`Widget`: `id`, `tag`, `info`, `variant` (the name shown, or None),
`size`, `rect`, `set(rows, *, variant=, title=, **style)`, `hide()`,
`placed`, `over`, `refresh()`, `update(info)` (the data of a `widgets` event;
false for another widget's). `content=`: a function of `(w, h)`, the
first rows of each variant. Rows are strings or rows of runs
(`widget_content`). `Pilot.widgets()`: the infos; `Pilot.borders()`:
the names.
Tools (`ptyrc/tools.py`):
`Pilot.locator(pattern)` and `Frame.locator(pattern)` give a `Locator`,
a place named by the text there and looked up at each use: `.nth(n)`,
`.right(n)` (from the last cell of the match), `.left(n)` (from the
first), `.above(n)`, `.below(n)`, then `.wait()`, `.read(width)`,
`.click(button, mods=, count=, to=)` (`to`: a locator or a cell),
`.draw(rows)` (in frame cells), `.pos()`, `.screen()`.
`Pilot.click`, `Pilot.clicks(*sprites, timeout=, presses=)` (the
`mouse` events on those sprites, presses only by default),
`Pilot.on_click(sprite, handler)` (a thread that reads them),
`Pilot.grab`, `Pilot.release`, `Pilot.apps`, `Pilot.app_start(argv,
name=, declares=)`, `app_stop`, `app_pause`, `app_resume`, `app_restart(app,
argv=, name=, declares=)`, `app_forget`, `app_move(app, frame)` (`app.*`, one to
one; the info, the frame id for a move), `Pilot.shown` (text with
the sprites), `Pilot.snapshot`; `Pilot.spawn(record=FILE)`,
`Pilot.replay(FILE)` (paused at the start) and `pilot.tape` (`step`,
`seek`, `play`, `pause`, `status`, `end`).
`plugins/client-apps/python`: `ptyrc-apps`, one module per app,
`python -m ptyrc_apps.<name>` and `ptyrc-app <name>`. Every app takes
`-s SESSION` and `-f FRAME` and runs until interrupted or the session
ends (no time limit option; tests pass `main(argv, seconds=...)`); its
sprites die with its connection, but for those of `confetti --one-shot`.

Shared by the apps (`_cli.py`, `_arcade.py`):

- `Sight(pilot, frame, cursor=False, *, words=(), text=False)`: a
  frame kept by events. It
  subscribes to `frames`, `text` (and `cursor`) with a snapshot;
  `look()`, called at each tick, takes the events waiting without
  blocking: `frames` replaces the frame's info, `text` sets its origin
  and rect and marks the text stale, `cursor` gives the cursor in frame
  cells (`pos` when the event names the frame, else `to_frame`); an
  event of another topic, subscribed by the app, is kept for that look
  in `others`. The
  view is read (`Frame.shape(words)`; `Frame.text` with `text`; into
  `rows`; `changed` true for that look) only when stale.
  `is_word(word)`: the rules of a word of the shape; `found(rows,
  words)`: the matches in a shape, `(x, y, text)`. `look()` is false while the frame is
  not usable; it then asks `frame.get` at each look (a raw frame alone
  settles with no event). `drawing()`: a context that drops a step
  refused with `not-usable` and marks the frame so. A quiet screen
  costs an app no read: `snake`, `bricks`, `fishes`, `flower`, `life`,
  `stars`, `pond`.
- `follow(pilot, frame, sprite, seconds, beats)`: stays connected on the
  topics `frames` (with a snapshot) and `exit`; when its frame is gone
  or inactive, moves the sprite to its `heir`: a usable pane of the
  same key over half of the smaller of the two, the old rectangle
  first scaled by how much the screen grew since the frame was last
  stable (two stacked tmux panes, 30 rows to 20: new frames, and the
  lower one's place overlaps its old rectangle by less than half).
  `beats`: an iterator of waits, the app's own work between two events
  (`snow`: a gust after each). `sand`, `rain`, `snow`.
- `Deck(pilot, args)` (`_widgets.py`): the widgets of an app, on the
  topics `widgets` and `exit`. `add(tag, sizes, render)` declares and
  shows a tag, every variant rendered once (`render(w, h)`: the size
  is the key, one variant a size); `run(period, seconds, tick, align)`
  renders the variants shown once a period, in one batch, after the
  app's `tick`; a variant just put is rendered at once, a widget only
  moved is not; `resize(widget, sizes)` declares its tag again.
  `options(parser)`: `--border`, `--prefer`, `--front`. `clock`,
  `monitor`, `window`, `train`, `fire`, `globe`, `gallery`, `git`,
  `note`, `timer`, `pace`, `minimap`, `fishes --tank`.
- `Board(pilot, frame)`: a score, one sprite top right in view cells,
  `z` 5, blanks opaque (a racket under it does not show through); sent
  when it changes. `snake -e`, `bricks`.

| app | default frame | what runs where |
|---|---|---|
| `confetti` | `raw` | A round: `--bursts N` bursts (1, at most 10), each at its own offset in [0, 3 s); one queue of timed actions in one thread. Plain, a burst is four shots, one per colour (bright green, magenta, blue, yellow), each 0 to 1 s later by tenths; a shot is a pop, the one of the first ptyrc: a finite animation of 3 by 3 cells, 4 frames of 100 ms, centred on its cell, in view cells. `--fancy`: a burst is one shot, the native effect `confetti`, `--size` pieces for `--duration` seconds. `--random`: each pop is one of 5 kinds (1 by 1 to 7 by 5 cells), 70 to 140 ms a frame, of a random bright colour; with `--fancy`, each explosion has 0.4 to 1.8 times the size, 0.7 to 1.2 times the duration, a `spread` of 0.5 to 1.3, a random `shape`, and half of them one or two colours. `--fireworks`: a shot starts with a rocket, one sprite: a column from the last row of the view up to the cell, a `motion` braking at a constant rate to a stop after 0.45 s plus 0.045 s a row (at most 1.6 s; 0.85 to 1.15 times that), a finite animation of its head and of a trail of at most 3 rows, as long as it is fast, one of 5 looks drawn at random; the pop or the explosion (`shape` `ball` unless `--random`) is sent when it stops. `--sparkle`: the effect `sparkle` on layer -2. `-a`: those four. Each shot reads `frame.heat` once and aims at a random cell weighted by the share of non-hot cells within 3 of it, hot cells excluded unless all are, never within 3 of the last origins (as many as a round has shots, at most 10; the oldest forgotten first when the view is too small); with `--fireworks`, in the upper two thirds of the view. A round every 3 s until interrupted, sprites tied to the connection; `--one-shot`: one round of `persist` sprites, the app exits after the last is sent. Back layer unless `--front` |
| `clock` | `raw` | one widget, tag `clock`: 9 faces from 5x1 to 41x8 (8 with `--no-seconds`, 5 with `--big`: block digits only), each a pure function of the time and its size: `HH:MM`, with seconds, over the date, block digits of 3 and 5 rows, a braille dial, mirrored left to right and top to bottom about a centre between four dots, the second a tick inside its rim, the largest with the seconds, the date and the week; `--tz`, `--utc`; `_widgets.Deck` draws every face on the second (on the minute with `--no-seconds`), shown or not (`every`), a face just put at once; round border; back layer unless `--front`; `--print`: no driver, every face once |
| `flower` | `largest` | client, on a `Sight`: every 0.5 s it tends the garden; the view is read again when the text changed or the words did, not at each look: its shape, `--word` its one word (whole, case ignored; `flower.shown`), or its text when `--word` is not a word of the shape (`_cli.is_word`; then `find`, literal, case ignored); it wilts the flowers whose match left it or whose cells show text; while fewer than `--count` (1; 0: one per match), plant one on a random match without a flower, at most one a scan. Random size (3 shapes, 3 to 7 rows; a smaller one where it does not fit) and colours (256-colour petals, two-tone at times, heart, stem). Root 3 to 10 columns from an end of the word, 1 to 3 rows above or below; every cell of the shape cold (`heat_classes` `.`), in the view, off the other flowers and a cell away from every match; nearest first, rows counting double, ties at random. The match is redrawn bold with a `tint` sprite. Growth: two or so steps 0.35 s apart, sent by the client; then a sway animation played by the driver, random phase and pace; wilting: a finite animation, removed by the driver. With matches to spare, a flower wilts after 20 to 40 s. No cell of a flower between two cells that are not cold: never in the gap between two words. `-a` (`--anywhere`): in place of `--word`, a pool of 3 to 5 words of 4 letters or more drawn from the view, matched whole (`\b`, one regex `find`); a word leaves the pool when it leaves the view, or when none of its matches has a flower or room for one, and another is drawn; matches of the words with the fewest flowers first; `--count` defaults to the pool size; no bold. Frame coordinates; back layer unless `--front` |
| `fishes` | `largest` | 8 fishes, back layer; positions in frame coordinates, computed by the client, one batch 30 times a second; flee the cursor. Half of them, rounded down and drawn at random at birth, are shy (`--shy N`: N); a shy fish heads for the nearest spot of the view where the text hides at least 5 of its 6 cells, out of reach of the cursor (`hideouts`), slows down there, stays 4 to 10 s, then heads for a random spot at least 12 cells away (`lure`); fear first. On a `Sight` with the cursor: the text and the cursor are told, not asked; the reef is looked at when the text is read and once more 1 s after a scroll. A fish out of the view stays still; after a random 2 to 5 s it goes, at most one a tick (`tide`), and comes back in the view at the spot where the text hides most of it, ties at random, a side of the view when there is no text (`entry`). Back in view before its time, it carries on. Options, `-a` for all; everything behind the text, layers from the back: bubbles (-4), crossers (-3), decorations (-2), fishes and the other decorations (-1). `-d`: decorations (`_reef.DECOR`: kelp, shells, corals, a castle; some animated by the driver) standing on text: a box free with a free column each side, ink under two cells of its base out of three (`stand`). Each row of text of the view is surveyed once, the last row never, a row within 5 of the top once the view has been still for a read; 30 % of the lines get one, drawn by weight times height squared among those that fit. `Reef` remembers, in frame cells, the rows surveyed and what stands there; sprites exist within a view's height of the view. One whose text is gone is forgotten and its row surveyed again. `-b`: an area of 12 rows has a vent every 20 columns, drawn once; the vents of the area of the view's last row blow from that row, bursts of 2 to 5, 2 to 7 s apart; a bubble is one sprite: a finite animation (a `.` wobbling in 3 cells, dim) with a `motion` of 1.2 to 2.2 rows a second, gone at the top. `-r`: a fish that comes back is of a random species (`SPECIES`, 3 to 9 cells, one row); one event at a time, 8 to 20 s after the last: a crosser (`CROSSERS`, one sprite with a `motion` and a `ttl`; the jellyfish rises), an object (`SUNK`) falling from the top of the view down a free column, 3 rows or more, onto text, then kept by the reef, a hook down a free column, 5 to 9 s there, then up, or a bold fish leaving by the nearest side. Fishes flee the hook's tip and the grouper's mouth as a still cursor. `fishes --tank`: one widget, variants 9x4 to 40x10, a `Tank` each, stepped when drawn; the content is composed by the client (a sprite is clipped to the view of its frame, never to a widget; the content follows the widget when it is moved, changed, hidden or paused). The `swim` of the pane, without text or cursor; no shy fish, no event. Hover: each fish gets a place around the pointer and turns to it. |
| `snake` | `largest` | client, on a `Sight`: the walls are made again when the text is read; breadth-first search over the free cells of the view, one batch per move (12 a second); frame coordinates. An apple goes in the region of the head (a new snake: in the largest), off the dead ends (`room`): a cell no cycle of free cells passes through or leads to, and a side of a bridge holding fewer than twice the snake grown plus 10 cells when the other side holds more; with no such cell, off the bridge rule; then anywhere free. When the view or its text changed, an apple the head can no longer reach, the text a wall, goes elsewhere. A head out of the view or written on makes a ghost: the body is shifted, unseen, so that the head is at most a cell out of the view; it moves a cell a step, along the longer axis first, through text, its body, beams and foes, towards the nearest cell (then the lowest `(x, y)`) of `room` of the largest region off its body (with no such cell it waits), and is solid again there; drawn dim, never bitten or burnt; the apple is then checked for reach from the head. The snake's sprite has `z` 4, over foes and particles. Options, `-a` for all; rules count in steps, the plain game of a seed is unchanged; all behind the text, `z` from the back: beams, snake and apple, foes, particles. `-e`: an apple eaten is a burst of 10 particles (`_arcade.spark`: one sprite, a finite animation with a `motion` and a `ttl`) and a lump that goes down the body two segments a step; one apple in 6 is golden: 5 segments in place of 2, 26 particles; a lost tail crumbles, 40 particles at most; the body is shaded from head to tail; the apple pulses; a `Board`: the length of the snake and the longest it was. `-x`: 2 foes at most, one 60 to 140 steps after the last, born 8 cells or more from the head. A foe moves every other step towards the middle segment of a body of 4 or more (breadth-first), at random else; reaching the body, it cuts it there and is gone. Foes are walls to the snake. `-l`: 2 beams at most, one 80 to 200 steps after the last: through a segment of the snake (half of them) or a free cell, along its row or column from wall to wall, 5 cells or more. Announced 14 steps, then firing 5: the snake is cut at the first segment in it (the head: it starts again), foes in it are gone. The snake takes an announced beam for a wall unless there is no other way; a firing one always. Foes and beams scrolled out of the view or written on are dropped |
| `bricks` | `largest` | client, on a `Sight` (walls made again when the text is read): a tick 32 times a second, a step and a batch every other tick (`--speed`: steps a second, 16), a batch in between only for the balls shown half way; frame coordinates; no one plays; the same seed gives the same game, the rules have no clock: they count in steps, `second` being the steps in a second. Map: a glyph of the view is a wall (`snake.walls_of`) for a ball; the sides of the view are walls; the bottom is open; the top is a wall with one team (the racket keeps the lower half: it comes back three quarters down the view, waits under the ball, a ball is served up), open with two. Ball, half a cell high, `▀` or `▄` by the half of the row it is in: a position in fractions of a cell; a move is 0.5 row and at most 1 column, along x, then along y, and an axis that would enter a solid cell is reversed instead (`fly`); 12 eighths of a move a step, an eighth more for each brick broken in a row since a racket (4 at most), 6 more when fast. Brick: 3 cells, one row, `⟦=⟧`. Racket `(━━━)`, 5 cells, `(═══)` for 2 steps when hit; never on a brick or another racket; text does not stop it: sprites are behind the text, a racket under it is hidden and its cells there are not solid, the ball meets the text; 2 cells a step along a shortest path, rows first (breadth-first over the places where it fits); hit from above or below, it sets the ball's `vx` by where it is hit, from an end only reversing it. The racket's choices, each step. It foresees each ball 100 steps with no racket, on a copy of the terrain: bricks hit lose lives, bombs blast, a group is gone when due. A ball that leaves: it goes to a row the ball enters, over or under it: the latest it reaches in time, on the ball's last leg and with 6 moves to spare if any, else the row where it is the least late; of the places on the three best rows, the one whose shot is worth the most: the shot is flown 50 steps; a brick broken counts 1, less with time (0.25 at least), a hit that does not break 0.3; less 0.25 when the ball then leaves by a side it keeps and it can be there, 20 when it cannot; a cell of the racket under text costs 0.02. Once 60 shots were weighed in a step, the best row only, and no ball is hit on purpose. With time in hand (twice the way and 6 moves) it takes a good capsule on the way. Else, in order: out of the 6 rows under a falling brick; a good capsule; every 4 steps, a ball that is safe, within 40 steps: hit on purpose when the shot is worth 0.5 brick more than the ball left alone; else it waits under the column of the nearest ball, 4 rows past the rows the ball is about to cross, and with no ball where it is: a cell under text counts for 4 columns, and it moves only for 3 columns or more. A shot chosen is kept while the ball comes as foreseen. Score: 10 a brick, 2 more for each brick before it in a row (5 at most), shown top right in view cells; the last ball out sets it to 0, a spare one costs nothing; a ball is served 6 steps after the last is gone, from a side of the racket, towards the far side of the view (up with one team), from the nearest free cell when the racket is under text. A ball 160 steps without a brick gets another angle; at 480, when not alone, it is gone. Terrain: bricks in frame cells; sprites within a view's height of the view. Groups, one at a time, while the view has fewer bricks than one a 48 cells (8 to 240); that many are laid in 12 s, the wait after a group counting its bricks, five times slower once the view has 55 % of them. A group is large when one fits: a medium group, the first that fits of: a wall of 2 rows by 3 to 5 bricks, a block of 2 by 3, a row of 4 to 6, a pile of 3 or 4 rows by 2; once in five a big wall is tried first: 3 or 4 rows by 6 to 8 bricks, no more bricks than the view takes, full (one in two) or, but for its row on one side, a checker, a frame or a slope; a colour a row; where none fits, a small group of 2 or 3 (a row, a pile). For each, 60 places are drawn, kept when free of text, bricks, rackets (and two rows about them) and of the next 60 moves of the balls, with free cells next to them (2; for a large group of two rows or more, as many as its longest row has cells) leading to 40 more; a large group touches no other brick; of the first 10 kept, those of the nearest band of rows to the top of the view (one team) or to its middle (two), the view cut in 3 bands; of these the farthest from the other groups, a row counting for two columns. A group goes 50 to 100 s after it is laid, drawn, two seconds later for each brick over three; dim for its last second, then `⟦·⟧`, `·`. 30 s with no brick broken: bricks, balls, capsules, falling bricks and twins go, the rackets come back about a place drawn in the view, off the text if they can, a new map is laid, a ball is served; the scores stay; three dim dots in the middle of the view. A brick written on is gone; scrolled out of the view, balls, capsules and falling bricks are dropped and the racket starts again in the view. Options, `-a` for all; all behind the text, `z` from the back: shards, bricks, the trail, capsules and falling bricks, rackets, balls, marks and particles, the score. `-r`: kinds of bricks, drawn by share: plain 66 %; hard 14 %, 3 hits, `⟦≡⟧` `⟦=⟧` `⟦-⟧`; loose 8 %, `⟨=⟩`: touched, it falls a row every other step, breaks on text or bricks, and kills the racket under it, unless under text, for 60 steps; bumper 5 %, `⟦o⟧`, 2 hits: the ball leaves at a random angle, faster for 24 steps; bomb 7 %, `⟦*⟧`: breaks the bricks within 3 columns and a row, bombs among them. `-b`: two broken bricks in five drop a capsule, a letter that sinks a row every third step and rests 2 s on text; drawn by share, the racket that touches it: `M` 60 %, each ball becomes two (5 at most), not dropped with 4 balls or more in play; `W` 10 %, 7 cells for 320 steps; `T` 10 %, a twin racket for 200, one a team, not made to last by another `T`; `F` 10 %, 5 s of fire: the ball goes through bricks; `N` 5 %, 3 cells for 240; `S` 5 %, balls faster for 160. No racket goes for `N` or `S`. `-m`: two rackets, two scores; one keeps the top, the other the bottom: the last ball out by a side sets its keeper's score to 0, and its keeper serves; a brick scores for the last racket hit; shots are worth their bricks, a ball out by the other's side 0.05: a tie-break; for a ball hit on purpose, the bricks a ball of the other team breaks alone count half. Face to face: 4 bounces of one ball, a team each in turn, within 2 s, the last two rackets 6 rows apart at most: one of the two, drawn, keeps away for 2 to 3 s: it waits 2 rows off its side, in the half of the columns the other is not in, hits no ball on purpose, takes no capsule, and still stops a ball about to leave by its side, as late as it can. `-e`: particles (`_arcade.spark`) for a brick, a bounce, a serve, a catch, a ball out; shards; a trail; `xN` for a combo; the best score. A blast, a kill and the flames of a ball on fire show without it. `--grab`, not in `-a`: a player. The four arrows are taken from the host keyboard (`input.grab`, escape ctrl+t), read among the events of the `Sight`; the racket of the player (alone: the only one; with `-m`: the bottom one, team 1) is not steered: `Game.press` of an arrow moves it for 2 steps, 3 cells a step along its row or a row a step, both at once if both are held; a key repeated by the terminal keeps it going, the opposite arrow stops it; it moves a cell at a time as far as it fits: off bricks, rackets and the two cells each side of a ball, inside the view, text no obstacle. Twins of its team and the other team play alone; of a duel, the racket that keeps away is never the player's; serve, kill and reset as for any racket. With a player a ball makes half the moves: its pace, the rally and the kick count in sixteenths of a move, in `_roll` and in the foresight alike; rackets, capsules, falling bricks and timers keep their pace. With a player and `-m`, the rackets that play alone (the other team, twins) move, and plan, at the pace of the player in place of 2 cells a step: the mean of the cells a step its racket moved over the last 4 s, idle steps counted, 0.5 at least, 3 at most; 2 until 4 s are played; a share of a cell is carried to the next step. The keys and the escape key are shown dim before the score. The escape key ends the app; the keys are released on leaving |
| `life` | `largest` | client, on a `Sight`: a torus of 2 by 4 cells a terminal cell, a row one integer, a generation a few bit operations a row (`Life.step`); ages and time since death as masks, one a level (8 and 4, kept with `-c` and `-t`); one sprite in view cells, its `cells` replaced each generation (`--speed`, 10 a second), one batch; a glyph has one colour: with `-c` the age of its youngest cell (8 colours), with `-t`, where none lives, the last cells that died (4 greys). The cells under a glyph of the text and the one on each side are not drawn (`wall`, made again when the text is read); `-w`: no life there. Still: the population equals the one 12 generations before, 48 generations in a row (`Watch`): a new soup, a cell in four; `-g`: a pattern of `GUESTS` instead, and one every 3 to 8 s, in one of its 8 orientations, where the world is empty and open 2 cells around. `-p`: one particle (`_arcade.spark`) where a glyph loses 5 cells or more and keeps none, 4 a generation at most; 14 where a pattern lands. `--seed`; `--front` |
| `stars` | `largest` | client, on a `Sight`: a scene that is a function of the session time, no state kept but where the pointer has been; a tick 12 times a second. Two sprites in view cells, back layer, as wide as the view, sent when their `cells` change: the sky (`z` 0, the whole view, looked at every sixth tick and when the text is read) and the grass over it (`z` 2, the last rows: 2, 3 with `-w`, times `growth`; looked at every other tick, every tick while a blade swings). Sky (`Sky`): a map, stars at `(u, v)` in [0, 1) laid over the view less its last row, `--stars` over 80 by 24 cells (70), the first of one seeded list at every size; 4 levels: a braille dot, `·`, `⋆`, `✦`; one in five tinted. Moon (`moon`): braille, radius `--moon` dots (5; 0: none), phase `--phase` or tonight's from the mean month (`phase_of`); only the lit side is drawn, the cells of the dark side are emptied; its middle goes on an arc from under the left of the horizon to under its right in `--night` s (300), then stays down a fifth of that; it starts a fifth of the way. Grass (`Grass`): a blade a dot column, 1 to 7 dots, one colour a cell, 3 greens by third of its rows; `growth(h)` times as tall in a view of `h` rows: 1 to 15 rows, 2 on 50, linear, 3 at most. `breeze(x, t, wind)` leans it, more towards the tip: a steady lean, a wave that travels, a gust, and a flutter of its own (`--wind`, 1; 0: still); a blade keeps its length, a dot a dot of it: leant, it is lower. Pointer (`Hand`, topic `hover`; none with `--no-grass`): a move on the grass or on the row over it is a `Touch`, the cell, the side it came from, when it left; the cells left are kept 4 s. `Grass.pushes` adds to the breeze, per dot column: 1.6 dots for a blade 4 dots high, times `exp(-(d / 2.5)²)` at `d` dot columns from the cell, 6 at most, times the share of the blade in the cell, its tip from 3 dots under; away from the cell, or from the edge the pointer came by; once left, times `exp(-age / 0.8) cos(2π age / (0.7 + 0.05 height))`; the sum within 2.4. Nothing is drawn under a glyph of the text nor in the cell on each side (`clear`). `-t`: a star goes a level up or down now and then, on a beat of 0.4 s of its own; `-r`: the map turns, once in 4 nights, and wraps; `-c`: 3 of the 5 `FIGURES`, stars and dotted lines; `-g`: a band of faint dots, 6 times the stars, along a sine; `-m`: every 4 to 15 s a meteor, one request: a finite animation with a `motion`; `-b`: a firefly every 14 columns, a looped animation each, moved by the client when it changes cell, kept to the 4 rows over the grass; `-w`: blades to 11 dots, a flower on some of the tallest; `--no-grass`: the sky sprite alone, stars down to the last row, `-b` and `-w` off. `--seed`; `--print [WxH]`: no driver, the scene at time 0 on stdout |
| `pond` | `largest` | client, on a `Sight`: still water seen from above, a tick 20 times a second; one sprite in view cells, back layer, `z` 0, the whole view, sent when its `cells` change. All braille: a dot is square. Colours: greys and the dull steps of the cube. The scene is a function of the session time, less the koi and the pointer. The current: `--current` dots a second (0.6), a bearing drawn from the seed. Drops (`drops`): `--drops` a minute over 80 by 24 cells (10), each drawn from the seed and the second it falls in: a place, a life of 1.4 to 3.2 s and a reach of 6 to 20 dots, most small, 1 or 2 rings. `Ripple.ring(age, k)`: with `a` the share of its time gone, the radius is `reach * (1 - (1 - a)^3)` and the strength `1 - a`; the second ring leaves 22 % of the life later, 0.7 as wide, 0.75 as strong, and ends with the first. A ring fades with its strength: 8 colours; whole above 0.8, then arcs lost on 40 bearings of its own, one dot in two, one in three under 0.35; the strongest ring has the cells it shares. Pads (`Pond.leaves`): a map, clusters of 1 to 5 at `(u, v)` in [0, 1), `--pads` over 80 by 24 cells (6), the first of one seeded list at every size; a disc of 2.4 to 5.6 dots less a notch, that sways by a dot and turns a little; a drop on one makes no ring. Light on the swell: dashes of 1 to 3 dots, greys, carried by the current and wrapped, lit where two travelling waves add up. The words (`index`, made again when the text is read): a drop within 3 dots of a glyph makes no ring; `shadow`, kept per drop until the text changes: per bearing, 96 a turn, the distance of the nearest glyph within reach and how far behind it a ring stays hidden: three times the width of the run of bearings hidden, 6 dots at least, for ever when all are; the cells under a glyph and the one on each side are not drawn (`stars.clear`). `-k`: koi (`Koi`), state kept: 2 over 80 by 24, more with the root of the area, 7 at most; one wanders, turns from a glyph, a bank or both felt 10 dots ahead, 1.6 rad/s at most, and heads back to the middle when out after a resize; its body is 13 discs along the trail of its head, swung more towards the tail, a coat of `COATS`; a ring of 2 s where it is every 6 to 20 s. `-l`: a bloom, one glyph, on about 45 % of the pads of 3.4 dots and more. `-r`: drops of 0.7 to 1.3 s, one ring of 2.5 to 6 dots, up to 110 a minute over 80 by 24, a shower a period of 50 s. `-m`: the moon, radius 6 dots, phase `--phase` or tonight's (`stars.phase_of`); its lit side, each row shifted by the swell, some left out, dashes over and under; it crosses from left to right on a shallow arc in `--night` seconds (300), a fifth of its way made at the start, then stays out a fifth of that. `-p`: pieces of 2 or 3 dots adrift on the current, 0.8 to 1.6 times its speed, wrapped: colours and number by `--season`, today's by default (`_sky.season_of`). `-i`: water striders, 3 over 80 by 24: one rests 1.6 to 3.8 s, carried by the current, darts in 0.25 s to a place within 9 dots of its home and off the pads, a ring of 0.9 s where it pushed; dragonflies, 1 to 4, each a looped sprite of two frames, `z` 3, moved by the client when it changes cell: it hovers 0.8 to 5 s, then darts, 34 cells a second. `-a`: all. Hover: topic `hover`, taken from `Sight.others`; the first row of the sprite is as wide as the view, so its box is the view; a move on it, or on a dragonfly, is `Pond.touch` on the middle dot of the cell. `Pond.fear(t)`: the dot and a fright, 1 at the move, 0 after 3 s (smoothstep). A koi within 26 dots heads away, up to 6 rad/s, at up to 3.5 times its speed (the fright, that decays in 0.8 s once out of reach), a ring where it took fright; a strider within 16 dots is drawn pushed off by the fright times what is missing; a dragonfly whose place is within 7 cells, at a fright over 0.3, takes one 11 to 18 cells away. `--print [WxH]`: no driver. |
| `shore` | `largest` | client, on a `Sight`: a beach seen from above, a tick 8 times a second; one sprite in view cells, back layer, `z` 0, the whole view, sent when its `cells` change. All braille; lengths in dots, `y` down. A scene that is a function of the session time (`Shore.picture`); no state kept but what the pointer did to the animals. Few marks: the sand and the water between the lines are left almost bare. Tide (`tide`): the still-water line goes between 0.52 and 0.82 of the height in `--tide` s (300), half-way and rising at 0. Wave `k` (`Wave`), one every `--waves` s (8), its second jittered by 0.3 of that: per dot column a lateness and a run, the run 0.5 to 1 of `reach` (0.19 of the height, 5 to 60 dots) in lobes 5 `reach` across, round landward, a cusp between two. At sea its crest is a line of strokes 16 dots long, one in ten left out near the shore, four in ten far out, `spacing` dots (0.11 of the height, 8 at least) before the next, bent, bluer farther out; it turns white in spots over its last 0.22 period. On the sand it stays 1.05 periods (`swash`: up in 0.3 of that, a sine; back, a cosine): a front of one dot, behind it the foam net (`lace`: the walls of a Voronoi tiling, 64 dots a side, ranked) carried by the front, thinner seaward and on the way back. The edge is the highest front. Left behind: a line of foam at its reach, one dot, 4 periods, thinned with age, erased where a later wave reached it; wet sand, a thin stipple down to the edge, 4 periods; a film of water 4 dots behind an edge that goes back. Sand (`--sand`, 420 over 80 by 24): grains at `(u, v)`, 85 in 100 along 11 windrows; wet in the wet sand, dim under less than 10 dots of water. Sea: a thin stipple in the 12 dots off the edge; a few short ripples; glints on a beat of 0.6 s. Rocks (`rocks_of`): the cells over and under a glyph get froth when the water covers them. Nothing is drawn under a glyph nor in the cell on each side (`stars.clear`). `-d`: finds (`FINDS`), 11 over 80 by 24, dim under water, gone under 16 dots; wrack along the high-water mark. `-r`: ripple marks every 9 dots on the uncovered sand between the marks of the tide. `-c`: a crab every 12 columns, `ж`, a move every 2.6 s, gone when the edge is over it. `-b`: sandpipers, a group every 26 columns, 1 to 4, of 3 to 5 each, 8 to 14 dots above the edge of 0.25 to 0.5 s before. A group goes along the shore on a sine, of 97 s and 34 more a group: the first within the pane, the others 0.62 of the width each side of its middle, so out by a side and back; one out of the pane is not drawn. Up the sand (`_spell`): a group 0.35 of a cycle of 53 s and 17 more a group, a bird alone 0.25 of one of 41 to 93 s, a change taking 0.08 and 0.1 of it: 2 to 5 rows above the reach of a full wave over the still water, wandering. The pointer (`scare`; with `-b` or `-c` the app subscribes to `hover`, the first row of the sprite padded to the width so that its box is the view; `_strip.Pointer`: a move on the beach sprite, `leave` when the event names no sprite): its last cell scares in full while it moves and 2 s after, less over the next 3 s, and as it leaves; distances in cells, a row counting for two; state kept a picture to the next, dropped when they are more than a second apart. A sandpiper within 9 cells (to 5 more, by its rank) runs from it along the edge, 9 cells a second; one within 4.5 flies, and with it all those within 12 (to 5 more) that landed more than 1.8 s ago: 0.9 s, 13 to 19 cells away from it, over it when the side of the pane is less than 6.5 cells off, up to 2 rows up the beach, `v` and `^`; it walks back, 2.7 cells a second, once the pointer is forgotten or far from its place and not on its way. A crab within 11 cells (to 5 more, by its nerve) runs from it, 10 to 18 cells a second, to the side it took: away, or past the pointer when the side of the pane is less than 3 cells off; it turns at a side of the pane; it stops 2 cells farther, and walks back, 2.7 cells a second, once the pointer is forgotten or that far from its place. `-w`: every 50 s a walker: a print every 0.5 s, 5 dots on, along a line a `reach` above the still water, kept 125 s. A print is erased when a wave that peaked after it reaches it. `-n`: the light (`light`), a day in `--day` s (240): day, dusk, night, dusk; an ink is a colour a palette, a change takes 0.04 day, cell by cell; at night the foam glows, a path of glitter crosses the sea. `--seed`; `--at SECONDS`: start that long in; `--print [WxH]`: no driver, the scene at `--at` on stdout |
| `flock` | `largest` | client, on a `Sight`: the sky and the land are functions of the session time; the birds are a state, stepped 10 times a second; a tick 30 times a second. Three sprites in view cells, back layer, sent when their `cells` change: the sky (`z` 0, the whole view, looked at every 30th tick and when the text is read), the sun and the birds (`z` 1, every tick), the land (`z` 2, the last rows, every sixth tick, never on a tick of the sky). Stage (`stage`): `t / dusk + at` modulo `1 + REST`; `--dusk` s (300), `--at` (0.3); the sun is over the view at 0, down at `SET` (0.8), the night from 1 to `1 + REST` (0.1). Sun: braille, radius `--sun` dots (7; 0: none) times the root of the view's area over 80 by 24, within 0.7 to 3; from over the view down to the right, under the horizon once set; 8 colours, yellow to red; drawn over the land's skyline only. Sky (`Dusk`): per dot row a gain and a smooth wave along it; a dot is lit when the light of its cell passes what it needs, so strokes grow from their middle; the light (`glow`, 0 at both ends of the stage, 1 round the sunset) is round the sun plus a band along the horizon under it; a colour a cell, by the distance to the sun on a ramp read further as the dusk goes. Flock (`Flock`): `--birds` over 80 by 24 cells (100), the first of one seeded list at every size. A bird has a place and a speed in three dimensions, the third unseen; `fly(air, t)` steps them `DT` (0.1 s) by `DT` to `t`; a time before the last one, or more than 50 steps after: all anew `WARM` steps (1 s) before, in the air about their leads, so a flock just made is a function of `t`; after a resize the places are scaled. A bird is drawn on a curve through its places at the last three steps (`_glide`: a quadratic B-spline, from the middle of the first two to the middle of the last two, at the share of a step `t` is past the last): half a step to a step and a half late, its place and speed continuous at any rate of frames; the hawk as well. Lengths in `reach` (the smaller of 0.18 of the width and 0.36 of the height of the sky, in dots), speeds in `PACE` (0.55 reach a second). A step is linear in the birds: they are counted by cell (0.24 reach, per tribe), a bird's neighbours are those of the 27 cells round its own. Its acceleration: to their mean speed (1.2 a second); to their middle while they are under `PACK` (0.08) of the birds, from it over that, and from the middle of its own cell when crowded; to the lead of its tribe when more than 0.45 reach from it; a wander of its own; back into the view; level; from what scares it. Its speed is kept within 0.7 to 1.45 of the pace, more in a fright. A lead (`lead`) is a sum of sines; a bird follows where it was 0 to 3 s ago, by its rank: a tribe trails along its way. Strays: one bird in 20, for 8 s, is not drawn to the others nor, within 2 reaches, to its lead. Splits (`SPLIT`): in 6 slots of 50 s in 10, from 0.2 to 0.75 of the slot, the 20 to 50 % of the main tribe furthest along a bearing follow another lead; tribes do not see each other. Scare: the host pointer (topic `hover`; the birds' sprite is as wide as the view), a dot and a fright, 1 at a move, down to 0.35 in 4 s: a bird within 0.9 reach times `0.5 + fright / 2` is pushed from it. A bird a dot; a cell takes one of 4 greys by its birds; a bird in a cell of the sun puts two of its dots off. Roost: 9 sites along the land. At 0.86 the birds in the air, from left to right, are dealt the sites from left to right; a site after the other, over 0.08, its birds come in: straight when the slope is under 0.5, else on along and down, then back; fast enough to be down 0.04 later; a bird down is not drawn. From stage 0 to 0.045 they take off, a clan after the other, from their site, at 6 to 28 degrees. Land (`Land`): hills from a smooth noise, 1 row (2 from 40 rows), warm under the sun. Nothing is drawn under a glyph of the text nor in the cell on each side (`stars.clear`). `-c`: 7 bars of cloud, lenses of strokes that drift, in the ramp's colours by their side and the sun's; `-w`: a lake under a far shore, a seventh of the view, 3 rows at least: ripples that slide, the sun's path, wider and broken towards the bank, new 3 times a second; `-r`: reeds in clumps, 2 to 11 dots, leant by `stars.breeze` (`--wind`), 3 rows; `-j`: 3 birds in 10 roost here, the others come in 8 groups from the sides between 0.08 and 0.62; `-d`: a second tribe, 0.35 of the birds more, after its own lead; `-k`: a hawk, once in a slot of 90 s, between the stages 0.1 and 0.83: from over the view it steers, 1.6 rad/s at most, at 2.2 times the pace, for the thickest 27 cells; within 0.3 reach it pulls up and leaves the view, one time in three after a second pass; 14 s at most; a bird within 0.85 reach of it, or of where it will be in 0.45 s, is pushed from it; `-n`: `stars.Sky`, to 60 stars as the sun goes, that twinkle, gone by the end of the night; `-o`: perches (`perches`): two in five of the lowest dots of the free cells over the glyphs; a bird with a perch lands on it and is drawn there through the night. `--seed`; `--print [WxH]`: no driver, the scene at time 0 on stdout |
| `window`, `train` | `raw` | scenes in a widget. The content is a picture: `_canvas.Half`, two pixels a cell, colours `(r, g, b)` named in the 256 when the rows are made (`xterm`: the nearest, a grey only for a grey). `scene(w, h, when, t, look, pointer)` is pure: `when`, the local time of the place, gives the sky (`_sky.at`: the sun and the moon by altitude and hour angle, the phase, the season, the light on the land, the weather of the day from its ordinal and the seed); `t`, the seconds of the app, gives what moves. `Era`: `when` from `t`, `--at`, `--season`, `--speed`. The land is `_strip`: profiles from a seed, `Layer`s at a depth, painted far to near; a layer scrolls by `(1 - depth)²` of the nearest plane. `_strip` keeps what it painted for a sky: the sky, the still water, the shades, the columns of ground of a layer by their place along it; a scroll paints the new columns only. `window` draws again every 20 s (a minute of the scene at most), four times a second when something moves; its sky is that of the minute, as `train`'s. `train` draws 24 times a second (`FPS`), the whole content: 48 by 11 cells of runs a frame. `train.dist(trip, t)`: the pixels gone by; a cycle of 70 s holds one event at most; a station is 9 s of braking, 10 s standing, 9 s of leaving. Hover: `_strip.Pointer.move`/`leave` given to `Deck.on_hover`; the scene reads `pointer.at`, `ease(t)`, `trail`. The borders `window` and `car` are objects of glyphs, given at `widget.show`; any preset by `--border`. |
| `fire` | `raw` | one widget, variants 3x3 to 45x13. `scene(t, w, h, look, poke)` is pure: heat is a function of the cell, the time and the seed (value noise: the height of the tongues along the bed, a churn that rises), so any moment is drawn alone and `--speed` plays an hour in a minute. `fuel(t)`: with `-c`, a period of `--burn` seconds: it catches (2 %), burns down (to 70 %), dies (to 90 %), embers. Sparks are slots, one spark a period each, drawn from the seed and the period's number. Hover: `Poke`, the time of the last poke; one a visit of the pointer, one more every 4 s it stays. Colours of the 256. The content is sent every 0.1 s: the cost noted for `chase`. |
| `globe` | `raw` | one widget, border `none`, variants the four domes (`DOMES`). `scene(t, w, h, look, shaken, shakes)` is pure: a flake falls on a lane of the dome and wraps; after a shake (`auto`: one an `--every`, off the beat; or the hover, `Shaker`) it is thrown on a circle that dies in 1.3 s, and all the flakes fall, thinning to 40 % in a few seconds. Ten draws a second; thirty while the circle is more than 2 % of itself (`swirls`, 5 s): a flake on it goes cells a draw else. `-d`: what lies is the time since the shake, full after 20 s. Scenes are art with a mask of inks, at three scales. |
| `gallery` | `raw` | a widget a picture hung (tags `gallery`, `gallery-2`...), border `painting`, the title the name of the picture (`NAME · AUTHOR` with `-l`, or under the pointer with `-o`). The variants of the tag are the sizes of the picture; the next picture declares the tag again. The first frame only unless `-m`. Time is the session clock times `--speed`. |
| `sand` | `idle` | native effect `sand` (draw extension `sand`), one request; one `screen.wait {idle}` on the frame name, answered by the driver when a pane is idle (`--now`: at once), then `_cli.follow`: when its frame is gone or inactive (panes with little text resized together), the sprite is moved to its heir, on the event's data; nothing asked. `--rate`; `--cursor`: the stream falls on the cursor's column; `--hover`: the host mouse takes the sand it is over (`_cli.Nozzle`, as `snow`); `--bomb`: a click on the pile blows it up (`_cli.Nozzle` on the topic `mouse`: the press and the release on its sprite of blanks, then `Sprite.tune(bomb=[x, y, ms])`, the cell pressed and the time held, or `bomb=[x, y, ms, dx, dy]` when released on another cell, `dx`, `dy` screen cells from the press: its aim; the clicks on the pane do not reach its program); `-a`, `--all`: `--cursor`, `--bomb`, `--now` |
| `cat` | `largest` | one sprite in frame cells, back layer (`--front`); driven by the topics `idle`, `cursor` (frame cells), `screen`, `frames`, subscribed with a snapshot, no tick: it waits on the socket until its next step. The view is read as a shape (`Frame.shape`), the words `food`, `fish`, `toy` shown (`cat.WORDS`); one read for `--count N` cats (`Home`). It stands on a ledge (3x11 free cells over 5 cells of text at least, or the floor of the view), walks, sits, grooms; a walk is a cycle of 4 poses, a run of 6, one a column; a run is a column every 50 ms, its first three and its last three 100, 83, 67 ms; a point of a jump every 33 ms: whole frames of a 60 Hz screen; a step late does not make the next late; sleeps on `idle` (a looped animation, nothing sent); jumps when the cursor is within 7 columns and 2 rows, when `covered` > 0.2 or the line under it goes; `visible` false after a scroll: back into the view after 2 to 4 s. Things on a floor, a row high, one sprite each: a plate (the word `food`, `--food`), a fish of 6 cells (the word `fish`, `--fish`), a ball of yarn (the word `toy`, `--toys`); a word gets its thing right of it, left of it, else on it, and no other once it is eaten or played out; one fish and one ball at a time. Fish: a cat lands at an end of it, takes it, jumps away with it (the fish sprite at its mouth, moved in the batch of the cat), puts it down on the side with room and eats it in 3 bites of 2.5 s; another cat lands at its other end, one time in two when it looks, 2 tries a fish: it has it one time in two, else it is hissed at and goes. Ball: braille, 4 dots by 4 less its corners, 2 cells; one dot within is off and turns as it rolls. A cat lands next to it and bats it, 3 to 5 times. It then moves in dots (2 by 4 a cell), 30 steps a second, a dot at most at a time: a bat sends it along (9 to 17 columns a second) and up, one of a hop, a jump, a leap of 4 rows, over 3 rows of text; it falls (150 dots a second squared), bounces on a floor (half its speed back, none under 14 dots a second), off a side (0.6 of its speed back; one time in three 1.2, 26 dots a second at least: back past the cat), rolls, slower and slower, and stops on a whole cell. Solid: the glyphs of the view as read and the blanks between two of a row, 3 at most; its sides; under it; not over it. Off the end of a line it falls to the next; batted once, it falls when the text under it goes. The cat is after it: a run along its ledge to 2 columns behind the ball, the goal told again each column, a wiggle where the ledge ends or the ball is not ahead; the ball stopped, a run or a pounce to it; no room by it: the play is over. Thread: one sprite, braille: the dots the ball went through, neighbours joined; a dot in the air sinks a row of dots a step to the floor of its column, where it lies 0 to 2 dots high, a wave that is a function of the column; from a floor to a lower one it hangs straight; thread on thread is one; 1200 dots at most. Played out, the ball is a ring; the cat lies on its back, then the ball goes 2.5 s later and the thread after it (a finite animation, thinner, removed by the driver). `--hunt`: topic `hover`; a sprite of spaces as large as the view, `z` -9, has the driver tell the moves of the host mouse everywhere (a click on it is taken from the app while a client listens to `mouse`). The pointer is a frame cell. A cat has an interest in it: 0.7 when it comes, more with each move, e times less every 8 s; under 0.15 it turns away from that cell until the pointer moves, or purrs if it rests on its box. Else, 0.3 s after a move: the pointer in its box or next to it, it bats it; over its box within 3 rows, it stands up, then leaps up; elsewhere, it goes to the place of a ledge that puts it in its box or under it: a run along its ledge to 6 to 10 columns of it when over 14 away, a wiggle, a pounce; no such place, it watches. The pointer gone, it looks for it. A sleeper wakes when it comes within 12 columns and 3 rows. `-a`: all the options, two cats |
| `marks` | every pane, else `raw` | `PATTERN...`, `-e` regex, `-i`; one front `tint` per match in frame cells, a colour per pattern, on remembered rows too (`screen.find {known}`), 400 at most, nearest to the view first; looks again on `screen` and `frames` after 30 ms of silence (200 ms at most), finds in one batch, changes in another; topic `draw` drops what the driver removed; a display of the counts (in view, `/known`), `auto` top-right, front (`--no-hud`) |
| `monitor` | `raw` | widgets, one tag a monitor (`--monitor glance,connected,tcp-listen,disk-space`, all by default; titles `glance`, `connected`, `listening`, `disks`), 3 or 4 variants each, 18x1 to 56x13; `render(data, w, h)` gives `cells` of at most `h` rows of `w` cells, any size. Read every `--every` seconds (2), stdlib, `/proc` and `/var/run/utmp` (else `/run/systemd/sessions`): `glance` CPU and cores from two `/proc/stat` samples, memory, swap, load, uptime, network of non-virtual interfaces, the top 5 processes by CPU; `connected` the live USER_PROCESS records, grouped by user and origin (`tmux`, `local`, the host), tty idle from its atime, its foreground process (from the scan of `glance` when under a second old); `tcp-listen` LISTEN sockets of `/proc/net/tcp{,6}` not on loopback (mapped included), the user, the process when its inode is in a readable `/proc/<pid>/fd` (looked for when the sockets change, else every 10 s), both wildcards of one port and owner as `*`; `disk-space` block devices of `/proc/mounts` (no loop, no image), one a device, `statvfs`. Heights cut to the data (`trimmed`); when they change the tag is declared again (`Deck.resize`). `--merged`: one tag `monitor`, the n-th size the largest of the n-th sizes, one monitor a turn every `--cycle` seconds (8), the title following. `--print [WxH]`: no driver, each variant once in a plain box, ANSI on a tty |
| `git` | `raw` | tags `head`, `status`, `log`, `branches`, `stash`, `worktrees`, `pulse`; `--merged`: one tag, `git`. `_gitprobe.read(path)` gives a `Repo` or none; `render_*(repo, w, h, look)` are pure. It never writes: the commands are `_gitprobe.COMMANDS` (`rev-parse`, `status`, `diff-files`, `diff-index`, `log`, `stash list`, `for-each-ref`, `worktree list`), run with `--no-optional-locks`; `git diff` is not among them, it refreshes the index. A tag with nothing to tell (`stash`, `worktrees`) is hidden (`widget.hide`) and shown again, unless named by `--monitor`. A warning (`git.warnings`) is a `chase` on the border of the first tag: the tag is shown again with the border object `{"base": NAME, "chase": {...}}`. Variants are named by rank, as many at each declaration. |
| `note` | `raw` | tag `note` (`note-2`... for more files). The post-it is a border object from the client, no preset: `{"corners": "█◣▀▀", "top": "█", "bottom": "▀", "left": "█", "right": "█", "style": {"fg": 221}, "title": {"side": "top", "align": "left", "style": {...}}}`, the content on `bg` 221. |
| `timer` | `raw` | one tag, faces 5x1 to 46x12. `Run(phases, now, speed, loop)` gives a `State` at a time of the session clock (`toggle`: pause); `face(state, w, h, look, hover)` is pure. The hourglass of `k` rows a bulb is `2k + 1` cells by `2k + 2`; `bulbs(k)` orders the dots of each bulb (2 by 4 a cell, the walls and plates apart): the upper in the order they leave, the lower in the order they are taken; `fallen(k, share)` is `floor(N * share)`, `N` only when the share is 1: the glass is empty when the time ends, not before. A new phase: `spin`, half a turn in `TURN` (1.2 s), drawn in braille and made smaller while it does not fit. The end: `widget.show` again with the border `alert` (`-r`) and, or, `modal` (`--modal`); `confetti.burst` at the widget (`-b`). The title is set with the content: the time left, on a glass alone. |
| `pace` | `raw` | topics `input`, `cursor`, `text`, `widgets`, `hover`. Keys are counted by slot of 10 s over 30 min (`Meter`); no byte is kept. Words come from the screen: `Reader.see(row, text, x, keyed)` on the row of the cursor after the events of a burst; a word counts when at least half of it grew a cell a key and a separator or a new line ended it; growth of more cells than keys came since the last look is not typed. Known limit: the screen row and the cursor cell are taken as one index (wide glyphs before the cursor shift it). `wordy(word, token)`: the filter; measured in `tests/test_pace.py`: under 1 % of the pieces of random base64, base32 and SHA-256 pass, over 95 % of the words of a text do. |
| `minimap` | `largest` | tag `minimap`, `fill` 1, shown on the frame it maps. Variants: `heights(count)`, the heights of 4 to 48 under `ceil(count / 4)` and that one; `Deck.resize` when they change after a read. Border `round` (`--border`), the driver's, a cell from the edge of the view (the default margin); title: the lines known, set with the content; `framed` boxes `--print` alone. Topics `text`, `frames`, `cursor` (snapshot), `widgets`, `hover`, `move`. `Map.read`: one batch (`frame.get`, `frame.text`, `screen.text`) after a burst (30 ms of silence, 200 ms at most); the rows of the view replace those remembered: a row not committed yet shows. `Doc`: the lines from frame row `y0`, the view, the cursor's frame row (its screen cell is kept, the row taken at each read), marks, and two heats by frame row: edited (the rows of `text`), visited (the view at each read). `face(doc, w, h, look, now)` is pure: `scale` gives the columns (the view's width, 100 at most, over `2w`) and the lines (the count over `4h`) a dot; a cell has one colour: a mark, an edit, the view, a visit, a comment, code; a marked line is drawn alone. The frame gone from the screen: its `heir`, else the frame the name gives now. Hover: `line_at`, the first line of the cell row that holds ink, a sprite on the front layer beside the widget (`Tip`). Known limits: frame rows are not file lines; one island, the one on screen; a renumbering (`shift`) leaves the heats where they were. |
| `rain` | `raw` | native effect `rain` (draw extension `rain`), one request, back layer; `--rate` drops per second over 80 columns; a drop lands on a free cell over text with probability 0.45, on the cursor and the floor always; `-t`, `--transparent` (param `transparent`, tunable): on the floor only, the last row of the pane, behind every line and the cursor; a column whose least still cell (heat, within 3 columns) just changed gets 10 % of its rain, all of it after 10 s; a replaced frame is followed as `sand` does |
| `snow` | `largest` | native effect `snow` (draw extension `snow`), one request, back layer; `--rate` flakes per second over 80 columns (14), `--cover`: the snow lies, else it only falls, `--max-depth` rows a pile holds (3; 0: no limit), `--hover`: the host mouse takes the snow it is over (`_cli.Nozzle`: topic `hover`, a sprite of blanks the size of the view under the effect, `z` -1; `Sprite.tune(hover=[x, y])`, null off it), `-a`, `--all`: `--cover`, `--hover`, and `--max-depth` 0 unless given, `--wind` columns per second (-1): every 6 to 15 s the app sends another wind, 0.2 to 2 times as strong, the other way one time in five (`Sprite.tune(wind=)`: tuned in place), as the `beats` of `_cli.follow` |

Draw extension `sand`: effect `sand`. Grains are braille dots, 2 x 4 a
cell, one step every 12 ms, a render every 48 ms.

- Walls: the cells under the canvas with ink, seen through
  `Effect::look`. A cell that gets text loses its grains; one that loses
  its text lets them fall. A resize keeps the grains, top-left fixed;
  those outside are lost.
- Scroll: grains are fixed on frame rows. When `Under.origin` moves the
  pile moves with the text; rows of cells that leave the canvas are put
  away, 1024 at most, the farthest forgotten first, and come back with
  their text. A floor that left lets its pile fall.
- Heat: a column costs 6 more as a spout for each of its hot cells.
- Spout: one stream, from the topmost free cell of a column: the nearest
  to the middle that lands on text, away from the ends of the run it
  lands on. Kept while it stays so; moved when the pile reaches it.
  `cursor`: the cursor's column, unless the cursor is outside the canvas
  or on column 0.
- A grain falls; held from below, awake, it slides down a diagonal or
  rolls two dots aside, and may stop on a one-dot drop; asleep, it
  topples only off a drop of three dots. A grain that moves wakes the
  three above it: avalanches.
- A heavy stream (more than 1.2 grains a step, 100 a second) has a
  reach `r`, the grains a step over 1.2, 8 at most: a held grain slides
  up to `r` dots a step, stops `r` times less often, gives way sideways
  through `r - 1` grains and wakes those it lands on. The slopes carry
  what the spout pours: at 400 a second, 4000 grains in 10 s, no column
  under the spout.
- Colour: the stream goes around `colors`, `color_ms` (20000) from one
  to the next, in 16 shades: strata. A cell has one colour: the mean
  of its grains.
- The pointer (`hover`: a canvas cell, or null): its cell and one on
  each side are a nozzle, for 3 s after it was last told. Their grains
  are gone, when told and at each step, and those around wake: the
  pile over the hole falls in, the slopes beside it avalanche.
- The bomb (`bomb`: `[x, y, ms]`, a canvas cell and the time held, or
  `[x, y, ms, dx, dy]`, aimed `dx`, `dy` cells away; by `tune` only, an
  event, not kept): a blast around the middle of the
  cell, of 5 dots for 0 ms to 14 for 1500 and more. The grains within
  are thrown away from the middle, turned 0.4 radian at most, those
  under it up as those over it, a quarter of the throw up, at 0.9 to
  2.4 dots a step at most, by `ms` as well. Aimed, they are thrown
  that way, 0.4 radian about it and a quarter of the throw up, never
  down: a share of the throw from none to all as the aim goes to 12
  dots (6 columns, 3 rows), the rest as with no aim. A grain thrown is in the
  air, not in the pile: it falls 0.03 dot a step faster each step, 1 at
  most, passes the others thrown, turns back at a side of the world at
  half its speed, and lands, awake, where it meets a wall, the pile or
  the floor; on top of the pile that slid over it meanwhile. One under
  text then, or over a column full to the top, is lost. The blast
  carries a grain through the pile, unseen: through 3 radii of grains,
  until it is out of them once; a bomb under the pile throws its sand
  out of it, all around. The grains around the hole wake; the pile
  over it falls in. No grain in the blast: nothing. The grains in
  the air stay over their cells of the frame when it scrolls.
- Params: `rate` (grains per second, 120; above 166 the stream widens),
  `cursor`, `colors`, `color_ms`, `hover` (null), `bomb`, `walls` (rows
  standing for the app's until it is seen), `duration_ms`, `seed`;
  `tune`: all but `walls` and `seed`.

Draw extension `snow`: effect `snow`, a render every 80 ms.

- Flakes: near (2.6 to 4.2 rows a second, `*` `+` `·` as they turn) or
  far (40 %, 1.2 to 2 rows a second, `·` at half opacity); a sway of 1.1
  columns; `wind`; out by a side, in by the other. Not drawn in the
  blank between two words.
- With `cover` only, snow lies. A ledge: a cell without ink, and none
  beside it, over ink, over the blank between two inked cells, over a
  full cell of snow, or the last of its column. A flake takes a ledge
  over text one time in two, any other always, and adds three eighths
  there, or to a neighbour ledge lower by more than three. A stack
  holds `max_depth` cells (`▁` to `█` each) over text or the floor;
  0: no limit, and the blank beside a word holds snow as well, so the
  view fills. Snow over a `max_depth` tuned lower falls again.
- The snow lies on frame rows: it scrolls with the text; rows within
  2000 of the view are kept. Snow written over is gone; snow that lost
  what held it falls again as flakes.
- Thaw: the top of a stack loses an eighth every 60 s on average.
  Melt: a full cell in 1.5 s where its cell or the one that holds it
  is hot, and within 3 columns of the cursor on its row and the row
  above.
- The pointer (`hover`: a canvas cell, or null): its cell and one on
  each side are a nozzle, for 3 s after it was last told. Their snow is
  gone, when told and at each render; a flake that enters them too.
  The snow over it lost its hold and falls in; the piles beside it
  slump in.
- Params: `rate` (14), `wind` (-1), `cover` (false), `max_depth` (3),
  `hover` (null), `duration_ms`, `seed`; `tune`: all but `seed`.

`gallery`: a picture file, UTF-8, `*.pic`:

- Header, up to the first size: `key: value` lines; `#` a comment.
  `name` (required); `author` (`anonymous`); `kind`: `portrait`,
  `landscape`, `still`, `animal`, `abstract`, `silly` (`abstract`);
  `period`: seconds a frame (2); `hold`: periods each frame stays, one
  number a frame (1); `eyes`: 3 glyphs (left, ahead, right) or 5 (up,
  down); `ink`: `K=FG`, `K=FG/BG` or `K=/BG`, colours 0 to 255, a `!`
  after: bold; several `ink` lines add up.
- `== WxH`: a size, the inner box of a variant; twice the same is an
  error. Its frames follow, apart by a line `++`. A frame: at most H
  rows of at most W glyphs, each one cell wide (short rows and missing
  rows are blank); then, after a line `::`, as many rows of ink keys, a
  space or `.` for none. A frame without `::` takes the ink of the
  frame before. Every size has the same number of frames.
- A cell inked `@` is an eye (its style: the ink `@`, if given): under
  the pointer it shows the glyph of `eyes` towards it, a cell counted
  twice as high as wide.
- An error names the file and the line.

The collection is `ptyrc_apps/pictures/`. `pictures/SHIPPED`, when it
exists: the stems hung, one a line, best first, `#` a comment;
`--candidates` ignores it; `--file` and `--dir` replace the collection.

`scripts/demo-apps.sh [snake] [--check]`: the apps on a scrolling vim
buffer. `scripts/demo-frames.sh [--check]`: a tmux session of two
windows under the driver, one drawing per pane, sand in the idle one.
`--check` runs detached and asserts what is drawn.

### `ptyrc.ui`

The toolkit of the interactive widgets (Widgets, Asking and focus):
what the menu of `ptyrc manage` is in Rust, for any client. Stdlib
only. Three parts, as there: models, a runner, the front is a widget.

- **Model**: keys in, rows of styled runs out, for a given size; no
  clock, no I/O. `key(name) -> None | "done" | "cancel"`;
  `paste(text)`; `render(w, h, focused) -> rows` (exactly `h` rows of
  `w` cells); `result`. Every screen as the menu's: the question, the
  rows (the selected one an inverse bar; a list too long scrolls and
  says `3/12`), a foot line of keys that drops the least useful first.
  Not focused, the foot says how to answer (`ctrl+t ctrl+t`).
  - `Choice(question, options, *, multi=False, other=False)`: arrows,
    `jk`, `tab`, digits (the bar goes to that row); `space` ticks
    with `multi`; `other`: a last row typed in place. `result`: the
    option, or the list. The bar shows when focused only.
  - `Line(question, *, default="", placeholder="")`: one line, a
    cursor; arrows, `home`, `end`, `backspace`, `delete`, `ctrl+a`,
    `ctrl+e`, `ctrl+u`, `ctrl+k`, `ctrl+w`. Scrolls sideways.
  - `Text(question, *, default="")`: several lines; `enter` validates,
    `alt+enter` or `ctrl+j` is a new line; a paste keeps its lines.
  - `Form(steps)`: models one after another, `2/3` in the title;
    `result`: the list of theirs. `esc`-free: the way back is
    `shift+tab`.
  - Keys of all: `enter` validates (`done`). No key of a model
    dismisses: the close key (`ctrl+x`) is the driver's, as the
    escape key, which leaves the question there. ctrl+c is no key
    here: one typed by habit ends nothing.
- Building blocks, public: `Editor` (a line and its cursor),
    `Listing` (a bar, a scroll), `foot`, `fit`, `wrap`, `cells`,
    `cut`, `run`. Variants are 24 cells wide at least.
- `Keys`: the `input` events of a focused widget as `("key", name)`
  or `("paste", text)`; `feed(data)`, `reset()`.
- **Runner**: `Dialog(pilot, model, *, tag="ask", sizes=, title=, quiet=,
  **show)` declares, shows and asks. `take(event) -> bool` gives it an
  event of the pilot (`widgets`, `input`), for an app with its own
  loop; `done`, `result` (None: dismissed), `close()`. `ask(pilot,
  model, **options)`: the loop itself, until done; the result.
- `_widgets.Deck.interact(widget, key, *, quiet=True, escape=None,
  paste=None)`: a widget of a deck asks; `key(name)`, `paste(text)`
  while focused, the widget drawn again after, unless False is
  returned; its `render` reads `widget.focused`. `Deck.handle(event)`
  takes any event of the deck's.

Apps on it:

- `ask`: a question from a shell. `ptyrc-app ask QUESTION [OPTION...]`
  a choice; `--multi`, `--other`; no option: a line; `--text`:
  several lines; `--default`, `--title`, `--timeout SECONDS`,
  `--json`. The answer on stdout, status 0; dismissed or timed out:
  status 1, nothing; no session, a refusal: 3. `--default` with
  options: the bar there. Never drawn by `random app`.
- `note -i`, `--interactive`: the notes are quiet interactive widgets.
  Focused: a bar on the items; `space` or `enter` ticks a box, `a`
  adds one under the bar, `e` edits its words (a `Line` in the note),
  `d` then `y` deletes, `shift+↑↓` or `JK` moves it (two lines
  swapped). The file is written at each change, by a rename; the
  lines `parse` does not show are kept as they are; a file changed
  meanwhile is read again, the key lost. An item is one row there.
  `--merged`: the turn stands still while focused. Not in `-a`.

## Tests

- `scripts/e2e-frames.sh`: frames on real vim, tmux, less, man, more,
  htop, a shell and a stand-in agent TUI, in a detached tmux.
- `scripts/e2e-tuis.sh`: htop, less, man, tmux, ranger, glances,
  opencode, and `nested` (htop and ranger in the panes of a tmux), in a
  detached tmux: the screen read against the host, the
  layout found and its steadiness, a sprite drawn and removed, the exit.
  `KNOWN` marks a defect recorded in `plan/ideas.md`.
- `scripts/e2e-render.sh`: the driver in a detached tmux; what tmux shows
  is compared, text and styles, with the driver's model of the host.
- `scripts/e2e-heat.sh`: heat classes and idle on a shell, vim and htop.
- `scripts/e2e-tmux-attach.sh`: `ptyrc tmux attach`, `detach` and `restart` on two
  private tmux servers, one for the terminal: the swap and what the
  terminal shows, the session found from a pane, apps, `prefix d`, the
  verbs typed in a pane, the driver that does not start, the terminal
  outside tmux.
- `scripts/bench.sh`: throughput and key-echo latency, bare, transparent,
  engine, engine without presets, engine with sprites. Then one
  `Frames::update` at 200x60 (scan, heat, update, tick);
  `BENCH_ONLY=frames` for it alone.

- Rust unit tests per crate, `cargo test --workspace`. Widgets
  (`ptyrc-core/src/widgets/tests.rs`): rooms against brute force,
  fill and centring, ranking, `prefer`, gap, cursor row, panel and
  changed cells, pressed and evicted, grown, two owners, declarations
  replaced, borders and titles, modals (over at each `prefer`, the
  blackout, kept under text, a resize, an obstacle), the chase,
  hidden owners.
- `ptyrc-vt`: the repair property above; recorded streams of real programs.
- `ptyrc-server`: headless end-to-end, a `Vt` fed with the host log stands
  for the host.
- `ptyrc-cli/tests/errors.rs`: every error case of the CLI, message, hint
  and exit status.
- `ptyrc-cli/src/manage/`: the menu by its keys and its rows, at the
  four sizes (`menu/tests.rs`; `screens`, `screens_of_frames`, ignored,
  print them); the runner on a fake table (`ui/tests.rs`).
  `tests/overlay.rs`: ctrl+t twice on a host pty, a start by the form,
  pause, resume, stop, the ways out. `scripts/e2e-manage.sh [--show]`:
  the same under `ptyrc tmux attach` on two private tmux servers, with
  the frames, a live move and the real `ptyrc-app`.
- `ptyrc-cli/tests/tapes.rs`: tapes of real programs replayed against
  their snapshots; `tests/tools.rs`: grab, click, host mouse, shot, attach on a pty;
  `tests/hotkey.rs`: the pair on a pty; `tests/manage.rs`: the verbs of
  `ptyrc manage` on a headless session, a stand-in app in Python.
- Python: `uv run pytest`, against a headless driver, in parallel
  (`-n auto`; `-n0` for one process), session time 5 times real time
  (`PTYRC_CLOCK_RATE=1` to run at real time); a test marked `realtime`
  (apps) keeps rate 1. A test that times what the driver or an app does
  measures with `ptyrc.clock`. Apps under test take a `--seed`.
- `scripts/e2e-tmux.sh`: the driver inside a detached tmux, `tmux
  capture-pane` is the host's verdict.
