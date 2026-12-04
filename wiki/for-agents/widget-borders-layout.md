# Widget borders and layout

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

How a widget is drawn (border, title, content, chase) and where it goes
(open cells, rooms, choice of variant and room, pressing, eviction,
growth, squeezing). All in screen cells, all in `ptyrc-core`, driven by
`Widgets::tick` with times passed in.

Sources: `rust/ptyrc-core/src/widgets/border.rs`, `rust/ptyrc-core/src/widgets/rooms.rs`,
`rust/ptyrc-core/src/widgets/mod.rs` (`open_cells`, `best`, `squeeze`,
`look`, `press`, `schedule`, `prefer_point`, `prefer_distance`),
`plan/design.md` ("ptyrc-core: widgets": Borders, Layout).

## Borders

### BorderSpec

| Field | Meaning |
|-------|---------|
| `corners` | four glyphs: top-left, top-right, bottom-left, bottom-right |
| `top`, `bottom`, `left`, `right` | edge patterns, repeated from the top or the left |
| `style` | style of border cells |
| `title` | `TitleSpec` |
| `chase` | `Option<ChaseSpec>` |

All five glyph members empty = no border (`is_none()`), no title;
`thickness()` is 1 otherwise, 0 for none. Outer size = inner + 2 x
thickness. `BorderSpec::default()` is `plain`.

Constructors: `BorderSpec::lines(corners, horizontal, vertical)` (dim
style, default title, no chase), `BorderSpec::none()`,
`BorderSpec::alert()`. `chasing()` returns the chase when `len > 0`,
`runs > 0` and the border is not none.

`check()` (for border objects): none is valid; else exactly four corner
glyphs, each edge non-empty, every glyph drawn as itself
(`ptyrc_vt::drawn`) and of width 1; chase `ms` in 20..=10000, `len` <= 64,
`runs` <= 16. Messages: `border corners: four glyphs, not "X"`, `border
WHAT: 'c' is not a glyph of one cell`, `border WHAT: a pattern of one
glyph or more`, `border chase: ms 20 to 10000, len 64 at most, runs 16 at
most`. Presets are not checked.

### TitleSpec

| Field | Default |
|-------|---------|
| `side` | `bottom` (`top`, `bottom`) |
| `align` | `right` (`left`, `center`, `right`) |
| `before`, `after` | `" "`, `" "` |
| `style` | default (not dim) |

### Presets

`presets()`, registered by `Widgets::new` in this order:

| Name | Corners / h / v | Style |
|------|-----------------|-------|
| `plain` | `┌┐└┘` `─` `│` | dim (default border) |
| `round` | `╭╮╰╯` `─` `│` | dim |
| `heavy` | `┏┓┗┛` `━` `┃` | dim |
| `double` | `╔╗╚╝` `═` `║` | dim |
| `ascii` | `++++` `-` `\|` | dim |
| `alert` | `┏┓┗┛` `━` `┃` | bright yellow (11), bold, title too; chase `len` 6, `ms` 50, `runs` 2, bright white (15) bold |
| `none` | empty | no border, no title |

Draw extensions add presets through `DrawExt::borders()`
([[plugin-api]], [[draw-ext]]: `painting`, `baroque`, `mat`, `sketch`);
`Widgets::register_border` replaces a preset of the same name.
`Widgets::borders()` lists names, core first.

### Border on the wire

`Border` is untagged: a preset name (`"round"`) or an object
(`BorderPatch`, `deny_unknown_fields`):

```json
{"base": "plain", "corners": "┌┐└┘", "top": "─", "bottom": "─",
 "left": "│", "right": "│", "style": {...},
 "title": {"side": "top", "align": "left", "before": " ", "after": " ", "style": {...}},
 "chase": {"len": 3, "ms": 80, "runs": 1, "style": {...}}}
```

`BorderPatch::apply(base)`: the preset `base` (default `plain`) with the
given members replaced; `style` replaces the whole style; `title`
members one by one (`TitlePatch`); `chase` whole. Result passes
`check()`. Unknown preset: `no such border: X`. In `WidgetInfo.border`
an object reports null.

Resolution for a widget (`border_of`): the widget's `widget.show`
border, else the connection's `widget.declare` border, else `plain`.

### ChaseSpec

Runs of border cells in another style going round the border clockwise.

| Field | Default | Bounds (`check`) |
|-------|---------|------------------|
| `len` | 3 | <= 64; 0 = none |
| `ms` | 80 | 20..=10000 |
| `runs` | 1 | <= 16 |
| `style` | default | replaces the border cell's style |

Stateless: `step(now) = now_ms / ms`; `next(now)` = start of the next
step. In `compose_at`, with `around = 2(ow-1) + 2(oh-1)` border cells
counted clockwise from the top-left corner, run `r` has its head at
`step % around + r * around / runs` and covers `len` cells backwards.
The chase is drawn under the title. `Widgets::next_wake` names the next
step while a chased widget is drawn on a usable frame; a step is one
content update of the sprite, no look.

### Title

On the edge `title.side`, between the corners: `before`, title, `after`,
all in the edge's span (inner width). Room = inner width minus
`width(before) + width(after)`.

- Title cut to room with `…` last when too long; absent (with `before`
  and `after`) when empty or room < 3 — unless chevrons show.
- Position by `align` within the span; the edge pattern stays on both
  sides.
- `before`, `after` in the border's style; title in `title.style`.
- Chevrons (`>>>` + a blank when a title follows) precede the title of a
  widget that asks: [[modal-ask-focus#Chevrons|modal-ask-focus]].
  `chevrons_fit(border, title, w)`: a border, and room for the chevrons
  and the whole title.

### compose and compose_at

```rust
pub fn compose(border: &BorderSpec, title: &str, content: Option<&Content>, w: u16, h: u16) -> Content;
pub fn compose_at(border, title, content, w, h, motion: Motion, margin: [u16; 4]) -> Content;
pub struct Motion { pub chase: Option<u64>, pub chevrons: Option<Chevrons> }
```

Result: one opaque `cells` content (`opaque: true`); every cell gets
`fg`/`bg` `default` where unset, so nothing behind shows through.
Inner content (`inner`): `rows` laid with `content.style`, or `cells`
runs merged over it; clipped to `w x h`, padded with blanks; a wide
glyph that does not fit the right edge is a blank; combining marks join
the previous glyph; control characters are blanks, hidden ones dropped.
`margin` (left, top, right, bottom) adds opaque blanks around the border:
the blackout of a modal over the text. `compose` = `compose_at` with no
motion, no margin.

## Layout

Widgets are laid out one at a time, oldest first; each placed widget is
an obstacle to the next. Coordinates below are view cells (relative to
the frame view's top-left) unless said otherwise.

### Open cells

`open_cells(info, base, cursor, heat)`: a cell of the frame's view
(intersected with the screen) is open when all hold:

- no ink in the app grid (`Cell::has_ink`);
- the frame's heat covers it and its class is not `Panel` ([[heatmap]]);
- no visible change for `quiet_ms` (heat `still >= 1 s`);
- not on the row of the visible cursor (within the view's columns).

No heat for the frame means no open cell. A view whose top-left is not
the frame's (empty intersection) has none. The function also returns the
soonest time a cell, otherwise open, turns quiet: a timer (`quiet_due`).
Cells under other placed widgets (and their screen rects from other
frames that overlap this view) are closed per widget as `taken`.

### Rooms

`rooms::rooms(open, w, h) -> Vec<Rect>`: every maximal rectangle of open
cells, each once. Histogram and stack row by row, O(w x h): a rectangle
popped from the stack cannot grow left, right nor up; it is kept when it
cannot grow down either (a closed cell under it in the next row, or the
last row).

### Placement in a room

For each room `r` and the widget's variants (outer = inner + 2 x
thickness):

- Kept space per side: a side on the view edge keeps the `margin`; any
  other side keeps `max(gap, margin - distance to that edge)` (gap = 2
  columns horizontally, 1 row vertically). The room is skipped if it is
  smaller than the kept space. Available `(aw, ah)` = room less kept.
- Variant: among those whose outer size fits `(aw, ah)` (and under the
  `cap` when squeezing), the one whose outer area is nearest to
  `fill x room area`; ties: the larger, then the first declared.
- Position: on the side `prefer` names in the available area
  (`prefer_point`: start/middle/end per axis, in halves), centred for
  `any`.
- Rooms ranked by the tuple (lower wins):
  `(Reverse(variant outer area), prefer distance, Reverse(room area), room y, room x)`.
  Prefer distance (`prefer_distance`): doubled centre of the rect to the
  named point, each axis scaled by the other view dimension; 0 for `any`.

Margin is never dropped: with no room once it is kept, the widget is
hidden.

### Squeeze

No room for any variant of a new widget: placed widgets in the same
frame (live, not modal or focused, owner not hidden, not awaiting
relayout, not pressed), largest outer area first, try successively
smaller variants of their own (`best` with a `cap` on area); the first
that lets the new widget in wins. Both move in the same look. None
does: the new widget stays hidden until a room opens.

### Pressed and evicted

`press` (each tick when dirty, urgent or a timer is due): a placed, live,
non-modal widget of a visible owner is pressed when:

- an app cell under its outer rect has ink; or
- the rect is no longer whole inside the view less its margin (the view
  shrank); or
- it intersects a modal (or focused) widget's cover (rect plus blackout).

A pressed widget stays drawn (app text shows over it on `back`). Pressed
continuously for `evict_ms` (300), it is laid out again as a new one:
elsewhere, smaller, or hidden. Not pressed any more: the timer resets.

### Grown

At each look, a placed widget that is neither pressed nor modal is laid
out as if new (its own cells count open, others are obstacles). If that
gives a strictly larger outer area, the candidate is remembered; when
the same place is found for `replace_ms` (2000) it moves there. Never
for the same or a smaller area: no jitter.

### When a look happens

`look` runs when urgent (after `show`, `focus`, `blur`, `hide_owner`,
`move_owner`, a declaration removing the shown variant, a modal's view
changing size), when a timer is due (eviction, growth, a cell turning
quiet), or when dirty (`touch`) and `look_ms` (250) has passed since the
last look. A widget is (re)placed "fresh" when it has no place, is marked
for relayout, or is evicted. A pressed (not yet evicted) or modal widget
keeps its place.

### Per-look algorithm (`look`)

```
for each widget, oldest first, live and owner visible:
    compute open cells for its frame (once per frame per look)
    taken = screen rects of other placed widgets of visible owners, in this view
    if back from a hidden owner: fresh if its old rect meets one of taken
    if fresh:
        focused   -> zoom (modal-ask-focus)
        else      -> best(room); none and modal -> over; none -> squeeze
        set place (or none = hidden), clear pressed/grow
    else:
        best as new; larger -> grow candidate / move after replace_ms
quiet_due = now + soonest quiet time
```

## Tests

`widgets/tests.rs`: `rooms_are_the_maximal_rectangles`,
`rooms_of_a_large_screen_are_cheap`, `border_title_cut_and_absent`,
`border_patterns_style_and_none`, `content_clipped_padded_and_styled`,
`presets_are_single_cell_glyphs`, `alone_on_a_blank_screen_fill_and_centre`,
`text_cursor_panel_and_hot_cells_are_not_open`,
`rooms_ranked_by_variant_then_prefer`, `prefer_names_the_side_of_the_room`,
`margin_from_the_edges_of_the_view`, `margin_too_large_for_the_view_hides`,
`view_shrunk_into_the_margin_presses`, `placed_one_shrinks_to_let_a_hidden_one_in`,
`pressed_then_evicted_elsewhere_smaller_or_hidden`,
`grown_after_two_seconds_never_for_the_same_size`,
`two_owners_pave_without_overlap`, `chase_goes_round_the_border`,
`alert_is_bright_and_chased`, `quiet_screen_costs_nothing`,
`look_cost_at_200x60` (ignored).

## See also

- [[widgets]] — model, wire types, state machine, events
- [[modal-ask-focus]] — modal placement over the text, zoom, chevrons
- [[heatmap]] — heat classes and stillness that define open cells
- [[draw-ext]] — extension border presets
- [[scene]] — `auto` anchors use a different placer (`Surfaces::place`)
