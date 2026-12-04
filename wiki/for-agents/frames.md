# Frames

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

`Frames` turns the screen, fed once per burst, into frames: the raw
frame (the whole screen), and one frame per pane found by segmentation,
each a coordinate space larger than the view that follows scrolls and
jumps. Sprites are fixed in frame coordinates, so they move with the
text ([[scene]]). This page covers the public API, configuration, the
update pipeline, events, the wire form, and pool and gating.

Sources: `rust/ptyrc-core/src/frames/mod.rs`, `rust/ptyrc-core/src/types.rs`,
`plan/design.md` ("ptyrc-core: frames"), `rust/ptyrc-server/src/screen.rs`
and `rust/ptyrc-server/src/rpc.rs` (callers)

## Model

```
screen ──scan──> Screen (hashes, classes, paint, lines)
                   │
                   ├─> raw frame (id 0)            [[frames-raw-extended]]
                   ├─> Segmenter ──> leaves ──> layout (pending, flap_ms)
                   │                               │            [[frames-dynamic]]
                   │                     panes: Pane { Ext, Heat, ... }
                   │                       Ext: sparse buffer + view [[frames-raw-extended]]
                   └─> Heat per frame                            [[heatmap]]
```

- Frame kinds: `Raw` (id 0), `Pane`, `Chrome` ([[core-types]]).
- A pane frame has a content rect (the pane rect less learned or
  declared chrome rows and columns) and an origin `(ox, oy + top)`: the
  frame position of the content rect's top-left cell.
- Frame coordinates are `i64`. Rows never seen are unknown; disjoint
  known runs are islands ([[frames-raw-extended#Islands]]).

## API

```rust
impl Frames {
    pub fn new(cfg: FrameConfig, supports: Vec<Box<dyn TuiSupport>>) -> Frames;
    pub fn config(&self) -> &FrameConfig;
    pub fn layout(&self) -> u32;
    pub fn update(&mut self, input: &ScreenInput, now: Duration) -> Vec<FrameEvent>;
    pub fn tick(&mut self, now: Duration) -> Vec<FrameEvent>;
    pub fn paged(&mut self, dy: i8, at: Option<(u16, u16)>, now: Duration);
    pub fn next_wake(&self) -> Option<Duration>;
    pub fn list(&self) -> Vec<FrameInfo>;
    pub fn list_at(&self, now: Duration) -> Vec<FrameInfo>;
    pub fn text(&self, id: FrameId, y0: i64, y1: i64) -> Vec<String>;
    pub fn heat(&self, id: FrameId) -> Option<HeatView>;
    pub fn heat_at(&self, id: FrameId, now: Duration) -> Option<HeatView>;
    pub fn idle(&self, id: FrameId, now: Duration) -> Option<Idle>;
    pub fn at(&self, col: u16, row: u16) -> Option<(FrameId, FramePos)>;
    pub fn try_find(&self, id: FrameId, q: &TextQuery, known: bool)
        -> Result<Vec<TextMatch>, String>;
}
impl Surfaces for Frames { .. }        // see [[core-types#Surfaces]]
```

Re-exported from `frames`: `HeatClass`, `HeatView`, `Idle`,
`IDLE_SECS`, `IDLE_SHARE` ([[heatmap]]).

| method | semantics |
|---|---|
| `update` | take the screen at the end of a burst; returns events in order |
| `tick` | let time pass without a burst: pending layout, promotions, commits, heat. Ignored before the first `update` and when `now` is earlier than the last time seen |
| `paged` | the user sent a page key or a wheel notch towards the app: `dy < 0` up, `dy > 0` down, `0` ignored; `at` is the wheel's screen cell (`None` for a key: every pane). A hint for `PAGED` = 300 ms ([[frames-raw-extended#Page asked]]) |
| `next_wake` | earliest time `tick` has work: `pending since + flap_ms`, the raw frame's ready time, `now` if a pane is fresh, `since + settle` of an unsuspended candidate, the next row commit of a pane. `None`: nothing pending |
| `layout` | id of the current layout; a layout seen before gets its old id back. 0 before the first layout |
| `list` / `list_at` | every frame, raw first, then panes by id, on screen or inactive; `idle` fields computed at `now` (`list` uses the last update time) |
| `text` | see [[frames-raw-extended#text]] |
| `heat_at` | heat of the frame's content rect at `max(now, last update)`; for an inactive frame, an empty heat of the pane size (every cell `Hot`, `safe` 0) |
| `idle` | `heat_at(..).idle()` |
| `at` | the on-screen frame showing a screen cell: panes before chrome, then smallest area; else `RAW` with `FramePos = (col, row)`. `None` outside the screen |
| `try_find` | as `Surfaces::find`, with the regex error, or `no frame {id}` |

The caller passes a monotonic `now`. In the tree, `ptyrc-server`
(`screen.rs`, `ScreenEngine`) owns one `Frames` built with
`FrameConfig::default()` and the presets of `ptyrc-cli/src/plugins.rs`
([[screen-pipeline]]); `ptyrc-box` (`headless.rs`) builds one with
`raw_settle_ms: 0` and no presets ([[box-headless]]).

## ScreenInput

```rust
pub struct ScreenInput<'a> {
    pub grid: &'a Grid, pub cursor: Cursor, pub alt_screen: bool,
    pub title: &'a str, pub events: &'a [VtEvent],
}
```

`events` are the emulator events of the burst (`VtEvent::Scroll {region,
dy, scrollback}`, `AltScreen`, `Clear`); they seed scroll detection
([[frames-raw-extended#Scroll seeds and feeds]]).

## FrameConfig

Times in ms. Defaults from `impl Default`:

| field | default | meaning |
|---|---|---|
| `settle_ms` | 1500 | a candidate is stable after this long without structural change |
| `commit_ms` | 150 | a view row enters the buffer after this long unchanged |
| `flap_ms` | 100 | a new segmentation replaces the layout after this long; until then it only suspends the panes it touches |
| `raw_settle_ms` | 250 | the raw frame is usable this long after a resize or a screen switch |
| `min_pane_rows` | 3 | smaller leaves are chrome |
| `min_pane_cols` | 8 | idem |
| `replace_ms` | 2000 | a placed sprite moves when another spot is better for this long |
| `replace_margin` | 0.05 | ... better by more than this score |
| `max_lines` | 50 000 | remembered lines per frame |
| `max_inactive` | 64 | inactive frames kept |
| `trail` | 256 | cursor samples kept (at least 1) |
| `distrust_ms` | 300 000 | a separator kind seen scrolling is ignored in its area this long |
| `identity` | 0.5 | share of view rows found in a remembered frame to attach it again |

`settle_ms` and `commit_ms` can be overridden per pane by a preset's
`Tuning` ([[plugin-api#Tuning]]). The core enforces no range on them.

## Update pipeline

`update(input, now)`, in order:

1. `Screen::scan(grid)`: per-row stamps, cell hashes, classes and
   paint, line texts; returns `resized` ([[frames-dynamic#Screen scan]]).
2. Resize or alt-screen switch (flag change, or an `AltScreen` event):
   raw frame not usable until `now + raw_settle_ms`.
3. Title hash; cursor trail sample when the cursor cell changed (or on
   the first update).
4. Whole-screen presets: when presets exist and the screen or title
   changed, re-run `detect` on the whole screen if due
   ([[plugin-api#When presets are asked]]); `screen_key` = first
   `frame_key` among presets at ≥ 0.5.
5. Segmentation, when: none yet, a cell's class or paint changed, the
   cursor row changed, a distrust entry expired, or a preset may
   segment (whole-screen preset ≥ 0.5, or any change while
   preset-made panes exist). Separators that scrolled are distrusted
   and segmentation runs again ([[frames-dynamic#Separators that scroll]]).
6. Alt-screen switch: every on-screen frame is deactivated.
7. `reconcile`: commit or suspend the layout ([[frames-dynamic#Layout commit and flap]]).
8. `observe` each on-screen frame: the extended-frame tracker
   ([[frames-raw-extended]], [[frames-dynamic#Pane observation]]).
9. Heat of the raw frame and of each on-screen pane ([[heatmap]]).
10. `promote`: candidates past `since + settle`, not suspended, become
    `Stable`.
11. `Screen::settle()` clears change marks; placement cache entries
    unused for 10 s are dropped.

`tick(now)` does 7 (without the screen: preset advice gathered while the
layout was pending is used), observes fresh panes, commits due rows,
updates heat, promotes.

## FrameEvent

```rust
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum FrameEvent { .. }
```

| variant | JSON | meaning |
|---|---|---|
| `Layout { layout }` | `{"type":"layout","layout":3}` | the set of panes changed |
| `Added { frame }` | `added` | new frame, candidate |
| `Attached { frame }` | `attached` | a remembered frame is on screen again, candidate |
| `Stable { frame }` | `stable` | candidate promoted |
| `Inactive { frame }` | `inactive` | left the screen; remembered |
| `Dropped { frame }` | `dropped` | forgotten (over `max_inactive`) |
| `Scroll { frame, dx, dy }` | `{"type":"scroll","frame":1,"dx":0,"dy":2}` | origin moved; drawings in frame coordinates need nothing |
| `Shift { frame, from, to, dy }` | `shift` | frame rows `[from, to]` moved by `dy` (splice, island merge, renumbering): drawings fixed on them must move |
| `Forgotten { frame, from, to }` | `forgotten` | frame rows `[from, to]` forgotten (island collected): drawings there go |
| `Jump { frame }` | `jump` | the view went elsewhere in the frame |
| `Rect { frame }` | `rect` | content rect changed (chrome learned) |

The server consumes `Shift` (`Scene::shift`), `Forgotten`
(`Scene::forget_rows`) and `Dropped` (`Scene::drop_frame`), and
publishes `{"frames": list()}` on topic `frames` when any event came
([[screen-pipeline]], [[protocol-wire]]).

## FrameInfo (wire form)

```rust
#[derive(Serialize)]
pub struct FrameInfo {
    id, kind, state, usable,
    rect: [u16; 4],     // [x, y, w, h] content rect on screen
    origin: [i64; 2],   // frame position of rect's top-left
    extent: [i64; 2],   // [y_min, y_max] known rows of the island on screen
    key: Option<String>,      // identity from a preset, "screen/pane"
    support: Option<String>,  // name of the preset in use
    idle: f32,          // share of the view static for IDLE_SECS
    is_idle: bool,      // idle >= IDLE_SHARE
}
```

Example (test `wire_forms`):

```json
{"id": 1, "kind": "pane", "state": "stable", "usable": true,
 "rect": [0, 0, 60, 20], "origin": [0, 0], "extent": [0, 19],
 "key": null, "support": null, "idle": 0.0, "is_idle": false}
```

Raw: `kind "raw"`, `rect [0, 0, cols, rows]`, `origin [0, 0]`,
`extent [0, rows - 1]`, `state` `candidate` until ready then `stable`.
Chrome frames have no buffer: `origin [0, 0]`, `extent [0, h - 1]`. Used by RPC
`frame.list` (`{"frames": [...], "layout": n}`), `frame.get`
(`{"frame": {...}}`), and the `frames` topic ([[rpc-methods]]).

## Pool and gating

`usable` (drawing allowed):

| frame | usable when |
|---|---|
| raw | first update done and `now >= raw_ready` (`raw_settle_ms` after the last resize or alt switch) |
| pane / chrome | `state == Stable`, not suspended, on screen |

State machine of a pane or chrome frame:

```
          new leaf, no match            settle elapsed
 (none) ───────────────> Candidate ───────────────────> Stable
                          ^   │  ^                         │
         recognised again │   │  └── suspended/resumed ────┤ (segmentation differs < flap_ms)
          (Attached)      │   v                            v
                         Inactive <──── leaves the layout, alt switch,
                          │              replaced by another document
                          v (over max_inactive, oldest last_active)
                        Dropped
```

- A segmentation that differs from the layout suspends, in the same
  burst, the panes whose rect is not in it (`usable` false). If the old
  segmentation returns before `flap_ms` they resume without changing
  state; resuming forces a full re-read of the pane.
- After `flap_ms`, or at once on resize or alt switch, the layout is
  committed: frames whose rect left are deactivated (`Inactive`, their
  view flushed to the buffer), new leaves are matched against inactive
  frames ([[frames-dynamic#Identity]]) or allocated.
- An attached frame restarts as `Candidate` (`since = now`).
- Inactive frames beyond `max_inactive` are dropped, oldest
  `last_active` first.

The scene draws a sprite only on a usable frame (`scene/mod.rs`,
`scene/compose.rs` check `SurfaceInfo::usable`): a structural change
hides the sprites of the frames it touches in that burst; they return
when the frame, or the frame that took its identity, is stable again
([[scene]], [[layers-compose]]).

## Placement

`Surfaces::place` returns the best spot from the heatmap with
hysteresis (`replace_ms`, `replace_margin`); see [[heatmap#Placement]].

## Tests

`rust/ptyrc-core/src/frames/tests.rs` (sessions simulated as screen
sequences: `Sim` with `feed`, `idle`, `settle`; `COLS = 60`) and
`frames/tests_heat.rs`. Benches `frames::tests::bench_update_cost` and
`cost_200x60` are `#[ignore]`. Run: `cargo test -p ptyrc-core frames::`
([[build-test-lint]], [[testing]]). Tests involving timing depend only on
the `now` passed, not on wall time.

## See also

- [[frames-raw-extended]] — raw frame, extended frame buffer, scroll and jump detection
- [[frames-dynamic]] — segmentation, layouts, identity, monitors
- [[heatmap]] — heat, idle, placement
- [[plugin-api]] — presets that steer segmentation and tracking
- [[core-types]] — `Surfaces`, `SurfaceInfo`, `FrameSel`
- [[screen-pipeline]] — the server side that feeds `Frames`
- [[scene]] — sprites fixed in frame coordinates
