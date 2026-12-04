# Heatmap

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

Per frame and per cell of its view: how much the cell changes
(activity), how much it holds foreground (occupancy), how long it has
been still, and a class (hot, text, panel, free). From these: a `safe`
score used to place sprites where they hide nothing that moves or
reads, and an idle measure of the frame. Lazy, clock-free: time is an
argument.

Sources: `rust/ptyrc-core/src/frames/heat.rs`, `rust/ptyrc-core/src/frames/mod.rs`
(`heat_at`, `idle`, `Surfaces::place`), `rust/ptyrc-core/src/frames/tests_heat.rs`,
`plan/design.md` ("Heatmap", "Placement")

## Constants

| name | value | meaning |
|---|---|---|
| `TAU_FAST` | 2.0 s | fast activity time constant |
| `TAU_SLOW` | 60.0 s | slow activity time constant |
| `TAU_OCC` | 5.0 s | occupancy time constant |
| `IDLE_SECS` (pub) | 10.0 | a cell is static after this long without visible change; "hot" window |
| `IDLE_SHARE` (pub) | 0.8 | a frame is idle from this share of static cells |
| `GRACE` | 150 ms | a change undone within this delay never happened |
| `BIAS` | 0.3 | weight of the preferred position against a mean `safe` of 1 |
| `BACKDROPS` | 32 | distinct backdrops counted for the dominant one |
| `STILL_MAX` | 86 400 s | cap of `still` |

## Per-cell state

`Heat` (crate-private), one per on-screen pane (over the pane rect) and
one for the raw frame (whole screen):

| vector | meaning |
|---|---|
| `fast`, `slow` | activity components |
| `occ` | occupancy |
| `still` | seconds without visible change, or since watched |
| `look` | `Screen::look` at the last update |
| `kind` | `Text`, `Panel` or `Free` at the last update |
| `saved` | state before a change that may still be undone |
| `row_at` | per row: the time its cells stand at |
| `row_back` | per row: backdrop colour codes and counts |
| `backdrop` | dominant backdrop of the pane |

Decay over `dt` seconds: `fast *= e^(-dt/2)`, `slow *= e^(-dt/60)`,
`occ += (target - occ) * (1 - e^(-dt/5))` with `target` 1 for a `Text`
cell, else 0.

### Events

An event is a visible change: the cell's `look` differs from the last
update (`Cell::looks_like` semantics, [[vt-grid]]). Being written is
not an event: an identical redraw, a clear of a clean area, another pen
on a blank cost nothing.

On an event:

- If a saved state exists from ≤ 150 ms ago and the new look equals the
  saved look: the change is undone. `fast`, `slow` restored; `still`
  restored plus the elapsed time; saved state cleared. (A clear and the
  identical redraw in the next burst: `clear_then_identical_redraw_is_no_event`.)
- Else if a saved state is pending (≤ 150 ms) with another look:
  `still = 0` only.
- Else: save the state; `fast = 1`; `slow += 0.2 * (1 - slow)`;
  `still = 0`.
- Then `occ = max(occ, occupied)`: a cell that just filled is occupied
  at once.

### Laziness

`Heat::update(screen, rect, now)`:

- Fresh state when the size changed or on first use: zeroed vectors;
  `occ` = current ink, `look` = current look.
- Rows read: none if no scan found a change since the last update;
  the dirty rows if exactly the last scan changed things and its marks
  stand; all rows if scans were missed or the rect moved.
- A dirty row is first advanced to the previous update time as it was
  classed, then decayed to `now` and its events applied. Rows not
  dirty are not touched: their `row_at` stays and decay composes at
  read time.
- Classes (`kind`) are recomputed for dirty rows, and for all rows when
  the dominant backdrop changes.

An update or tick with no visible change costs nothing per cell.

### Backdrop and classes

Backdrop of the frame: the `Cell::backdrop` colour most cells have,
from per-row counts (one backdrop everywhere is the fast path; ties
keep the current one; only the first 32 distinct backdrops count).

| `HeatClass` | letter | rule |
|---|---|---|
| `Hot` | `h` | decayed `fast > e^(-10/2)`, i.e. a visible change within `IDLE_SECS` |
| `Text` | `t` | foreground (`Cell::has_ink`) |
| `Panel` | `p` | no foreground, backdrop other than the frame's |
| `Free` | `.` | no foreground, the frame's backdrop (default) |

A background colour does not occupy: a panel is as safe as a free cell
(`a_panel_is_background_of_another_colour`). Serde lowercase.

## HeatView

```rust
pub struct HeatView {
    pub cols: u16, pub rows: u16,          // row-major vectors of cols*rows
    pub safe: Vec<f32>, pub activity: Vec<f32>, pub occupancy: Vec<f32>,
    pub still: Vec<f32>, pub class: Vec<HeatClass>,
}
```

`Heat::view(sub, now)`: per cell, decayed to `now` from its row's
`row_at`:

    activity = max(fast * e^(-dt/2), slow * e^(-dt/60))
    occupancy = occ + (target - occ) * (1 - e^(-dt/5))
    safe = (1 - activity) * (1 - occupancy)
    still = min(still + dt, 86400)

Cells outside the heat's size read as `safe 0, activity 1, occupancy 1,
still 0, Hot` (this is what an inactive frame returns: an empty heat).
For a pane, `sub` is the content rect relative to the pane rect.

| method | result |
|---|---|
| `safe_at(col, row)` | `safe` of a cell |
| `classes()` | one string per row of class letters |
| `digits()` | one string per row: `round(safe * 9)` as `0`..`9` |
| `idle()` | `Idle` (below) |
| `idle_in()` | seconds until `idle()` would hold if nothing changes; `None` when idle now |
| `score(x, y, w, h, prefer)` | mean `safe` of the rect plus bias; `None` if out of bounds or empty |
| `best(w, h, prefer, taken)` | best `(x, y, score)` not intersecting any `taken` |

RPC `frame.heat` returns `{"rows": digits(), "classes": classes()}`
([[rpc-methods]]).

## Idle

```rust
#[derive(Serialize)]
pub struct Idle { pub score: f32, pub idle: bool, pub free: f32 }
```

- `score`: share of the view's cells with `still ≥ 10` and not hot.
  Unmoving text is static.
- `idle`: `score ≥ 0.8`.
- `free`: share of cells static and not `Text`.

Computed at request time: `Frames::idle(id, now)` and
`FrameInfo.idle`/`is_idle` (via `list_at(now)`) need no tick. RPC
`frame.idle` returns the `Idle` JSON. Selector `"idle"` picks the
usable pane with the greatest `(score, free, area)`;
`"quietest"` the usable pane with the least mean activity
(`Heat::mean_activity`, at its last update) ([[core-types#FrameSel]]).
`idle_in` is used by the server and by `ptyrc-box` headless to time
idle waits ([[screen-pipeline]], [[box-headless]]).

## Placement

`HeatView::best(w, h, prefer, taken)`: `None` if `w` or `h` is 0 or
larger than the view. A summed-area table of `safe` gives each
position's mean in O(1); all positions are scanned row-major; a
position intersecting a `taken` rect is skipped; a later position wins
only when better by more than 1e-6 (ties go to the first, top-left).

Bias for `prefer` with target fractions `(tx, ty)`:

| prefer | (tx, ty) |
|---|---|
| `top-left` `top` `top-right` | (0,0) (0.5,0) (1,0) |
| `left` `center` `right` | (0,0.5) (0.5,0.5) (1,0.5) |
| `bottom-left` `bottom` `bottom-right` | (0,1) (0.5,1) (1,1) |
| `any` | no bias |

    dx = |x / (cols - w) - tx|   (0 when cols == w), dy likewise
    bias = 0.3 * (1 - (dx + dy) / 2)

`Surfaces::place(id, w, h, prefer, taken)` on `Frames` adds hysteresis.
Spots handed out are cached per `(frame, w, h, prefer)` as a list. For
a request, the first cached spot not intersecting `taken` and still in
bounds is the sprite's current spot:

- if the best spot is the same, or not better than the current score
  plus `replace_margin` (0.05): keep it, reset the timer;
- else start (or continue) a timer; once the best has stayed better
  for `replace_ms` (2000 ms), move to it;
- return the current spot.

No cached spot fits: the best is returned and cached. Entries unused
for 10 s are evicted at each `update`. Coordinates are relative to the
frame's content rect. Unknown frame: `None`. Test
`placement_and_hysteresis` (two sprites of one size get distinct spots;
a cleared corner is taken only after 2 s).

## Tests

`frames/tests_heat.rs`: `clear_then_identical_redraw_is_no_event`,
`clearing_a_clean_area_is_no_event`, `a_panel_is_background_of_another_colour`,
`idle_after_ten_seconds`, `a_monitor_is_hot_where_its_digits_change`,
`the_idle_name_is_the_calm_pane`; `cost_200x60` (ignored bench).
`heat.rs` unit tests: `lazy_is_eager` (lazy reads equal eager per-tick
updates), `missed_scans_are_read`, `corners`, `avoids_taken_and_unsafe`.
`frames/tests.rs`: `heat_converges`, `placement_and_hysteresis`.

## Divergences

- `plan/design.md` describes `activity` as an EWMA of change events
  with time constants 2 s and 60 s. The code sets the fast component to
  1 on an event and moves the slow one 20 % of the way to 1; activity
  is the maximum of the two decayed components.

## See also

- [[frames]] — `heat_at`, `idle`, placement through `Surfaces`
- [[scene]] — automatic placement of sprites
- [[vt-grid]] — `Cell::looks_like`, `has_ink`, `backdrop`
- [[rpc-methods]] — `frame.heat`, `frame.idle`
- [[python-pilot]] — client-side use of heat and idle
