# Core types

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

The seam between the frames and the scene in `ptyrc-core`: ids, frame
coordinates, frame selectors, the `Surfaces` trait the scene reads
frames through, text queries, placement preferences. Also `shape.rs`,
the inked-cell picture of a screen used by `screen.shape`.

Sources: `rust/ptyrc-core/src/lib.rs`, `rust/ptyrc-core/src/types.rs`,
`rust/ptyrc-core/src/shape.rs`, `rust/ptyrc-core/Cargo.toml`

## Crate map

`ptyrc-core` depends on `ptyrc-vt`, `regex`, `serde`, `serde_json`, and
on unix `rustix` (for `zone.rs`). It holds no clock: every time is an
argument (`std::time::Duration`, monotonic, from an origin the caller
chooses).

| module | content | page |
|---|---|---|
| `types` (re-exported at the crate root) | ids, `FramePos`, `FrameSel`, `SurfaceInfo`, `Surfaces`, `Prefer`, `TextQuery`, `TextMatch`, `CursorSample` | this page |
| `frames` | `Frames`, `FrameConfig`, `ScreenInput`, `FrameEvent`, `FrameInfo`, heat types | [[frames]] |
| `plugin` | `TuiSupport`, `DrawExt`, `PaneView`, `Chrome`, `ViewHint`, `Tuning`, `FnDoc` | [[plugin-api]] |
| `scene` | sprites, effects, layers | [[scene]] |
| `widgets` | widget model | [[widgets]] |
| `shape` | `shape()`, `Words` | this page |
| `zone` (unix only) | time zones (TZif reader) | [[time-zones]] |

`Rect` (`x, y, w, h: u16`), `Grid`, `Cell`, `Cursor`, `VtEvent` come
from `ptyrc-vt` ([[vt-grid]], [[vt-emulator]]).

## Ids

| item | definition |
|---|---|
| `FrameId` | `u32` |
| `SpriteId` | `u64` |
| `OwnerId` | `u64` |
| `RAW` | `FrameId = 0`, the raw frame (whole screen) |

Pane frame ids start at 1 and are never reused within one `Frames`
(tested by `ids_are_never_reused_and_inactive_frames_are_capped`).

## FramePos

`struct FramePos { x: i64, y: i64 }`. A position in a frame's own
coordinate space. Derives `Default`, `Hash`, serde: `{"x": .., "y": ..}`.

## FrameSel

```rust
#[serde(untagged)]
enum FrameSel { Id(FrameId), Name(String) }   // default: Id(RAW)
```

On the wire: a number or a string. `Surfaces::resolve` (implemented by
`Frames`) maps it to an id:

| selector | result |
|---|---|
| `Id(n)` | `n` if `n == RAW` or a pane frame with that id exists (on screen or inactive); else `None` |
| `"raw"` | `RAW` |
| `"active"` | smallest-area on-screen pane containing the cursor; else `RAW` |
| `"largest"` | on-screen pane of largest area; ties: lowest id; else `RAW` |
| `"quietest"` | usable on-screen pane with the lowest mean activity ([[heatmap]]); ties: larger area; else `RAW` |
| `"idle"` | usable on-screen pane maximising `(idle score, free share, area)`; else `RAW` |
| a decimal string | parsed as an id, same rule as `Id` |
| anything else | `None` |

"Pane" here means `FrameKind::Pane`; chrome frames are never chosen
by name.

## FrameKind, FrameState

Serde lowercase.

| `FrameKind` | meaning |
|---|---|
| `Raw` | frame 0 |
| `Pane` | a pane of the dynamic segmentation, with an extended frame |
| `Chrome` | a bar row or a leaf smaller than `min_pane_rows x min_pane_cols`; no buffer |

| `FrameState` | meaning |
|---|---|
| `Candidate` | on screen, not yet settled |
| `Stable` | on screen, settled |
| `Inactive` | remembered, not on screen |

See [[frames#Pool and gating]] for transitions.

## SurfaceInfo

What the scene knows of a frame (not serialised).

```rust
struct SurfaceInfo {
    id: FrameId, kind: FrameKind, state: FrameState,
    rect: Rect,          // content rect on screen (chrome excluded)
    origin: FramePos,    // frame position at rect's top-left cell
    usable: bool,        // drawing allowed: on screen, stable, not suspended
}
```

Mapping, with `p` a frame position:

    screen = (rect.x + p.x - origin.x, rect.y + p.y - origin.y)   if inside rect

- `to_screen(pos) -> Option<(u16, u16)>`: `None` when outside `rect`.
- `to_frame(col, row) -> Option<FramePos>`: `None` when the cell is not
  in `rect`.

For `RAW`: `rect` is the whole screen, `origin` is `(0, 0)`, `usable`
once the first update is in and `raw_settle_ms` has passed since the
last resize or screen switch. An inactive frame keeps its last `rect`
and its origin; `usable` is false.

## Prefer

Placement bias, serde kebab-case: `top-left`, `top`, `top-right`,
`left`, `center`, `right`, `bottom-left`, `bottom`, `bottom-right`,
`any` (default). Target fractions and the bias formula: [[heatmap#Placement]].

## TextQuery, TextMatch

```rust
struct TextQuery { pattern: String, #[serde(default)] regex: bool,
                   #[serde(default)] ignore_case: bool }
struct TextMatch { frame: FrameId, x: i64, y: i64, len: u16,
                   text: String, screen: Option<(u16, u16)> }
```

`x, y` are frame coordinates of the first glyph; `len` is in cells
(at least 1; a wide glyph counts 2); `screen` is the screen cell of the
first glyph when shown, `null` otherwise and always for an inactive
frame. Serialised: `screen` is `[col, row]` or `null`. Search rules:
[[frames-raw-extended#find]].

## CursorSample

`struct CursorSample { at: Duration, col: u16, row: u16 }`, screen
coordinates. Not serialised.

## Surfaces

What the scene asks of the frames. `Frames` is the only implementor in
the tree.

| method | semantics |
|---|---|
| `info(id) -> Option<SurfaceInfo>` | `None` for an unknown id |
| `resolve(&FrameSel) -> Option<FrameId>` | table above |
| `find(id, &TextQuery, known) -> Vec<TextMatch>` | reading order; `known`: also rows remembered out of the view. A bad regex yields an empty list (`Frames::try_find` returns the error) |
| `place(id, w, h, prefer, taken) -> Option<(u16, u16)>` | best `w x h` spot of the view, view-relative, not intersecting any `taken` rect (view-relative); with hysteresis. See [[heatmap#Placement]] |
| `heat(id, now) -> Option<HeatView>` | default `None`; `Frames` returns the view's heat at `now` |
| `ink_row(id, y, x, w) -> Option<Vec<bool>>` | ink of cells `x..x+w` of frame row `y` as remembered in the buffer; `None` when not remembered. Default `None` |
| `cursor() -> (u16, u16)` | current cursor, screen coordinates |
| `cursor_trail() -> Vec<CursorSample>` | oldest first |

## shape.rs

The shape of a screen: one string per row, one character per cell
(string index == column).

| cell | char |
|---|---|
| blank (all whitespace, not a spacer) | space |
| inked | `#` |
| wide glyph | `##` (lead and spacer each `#`) |
| part of a matched word | its own glyph as on screen |

Trailing spaces trimmed.

```rust
pub const WORD_LEN: (usize, usize) = (3, 32);   // chars per word, inclusive
pub const MAX_WORDS: usize = 32;
pub fn shape(grid: &Grid, rect: Rect, words: &Words) -> Vec<String>;
pub struct Words(..);  // Words::new(&[S]) -> Result<Words, WordError>; is_empty()
```

`Words::new` checks each word and stores it lowercased, duplicates
removed. `WordError` variants and their `Display` text:

| variant | when | text |
|---|---|---|
| `TooMany(n)` | more than 32 words | `words: 33, at most 32` |
| `TooShort(w)` | fewer than 3 chars | `word "fi": 2 characters, at least 3` |
| `TooLong(w)` | more than 32 chars | `... 33 characters, at most 32` |
| `NotAlphanumeric(w, c)` | `!c.is_alphanumeric()` | `word "fish-food": '-' is not a letter or a digit` |
| `NotNarrow(w, c)` | `char_width(c) != 1` | `... is not one cell wide` |
| `Lowercase(w, c)` | lowercase of `c` is not one char (`İ`) | `... changes length in lowercase` |

Matching: a word matches a maximal run of alphanumeric cells (a spacer
counts as its lead) of exactly its length, case-insensitively, each
cell narrow and of one character. Boundaries are judged on the full
row, not on `rect`: `fishing` cut to `fish` by the rect does not match;
a match cut by the rect shows its visible cells. Wide cells never
match, but a wide letter adjacent to a word extends its run. `rect` is
clipped to the grid.

Users: `ptyrc-server/src/rpc.rs` (`screen.shape`), `ptyrc-server/src/hints.rs`
(limits), `ptyrc-box/src/headless.rs`. See [[rpc-methods]].

## Tests

`shape.rs` has unit tests (`word_rules`, `whole_words_only`,
`a_rect_judges_boundaries_on_the_full_row`, ...). Run with
`cargo test -p ptyrc-core shape::` ([[build-test-lint]]).

## See also

- [[frames]] — implements `Surfaces`
- [[scene]] — consumer of `Surfaces`
- [[vt-grid]] — `Rect`, `Grid`, `Cell`
- [[plugin-api]] — the other public seam of the crate
- [[time-zones]] — the `zone` module
