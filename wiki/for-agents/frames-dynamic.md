# Dynamic frames

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

The dynamic frame layer segments the screen into panes (tmux panes,
vim windows, boxes, panels, bars), keeps a layout with a debounce,
gives each pane a frame with an extended-frame tracker, and keeps frame
identity across layout changes, screen switches and repaints.

Sources: `rust/ptyrc-core/src/frames/segment.rs`,
`rust/ptyrc-core/src/frames/screen.rs`, `rust/ptyrc-core/src/frames/mod.rs`
(`segment`, `reconcile`, `commit_layout`, `recognise`, `observe`,
`repainted`), `plan/design.md` ("Dynamic frame")

## Screen scan

`Screen` (crate-private, `screen.rs`) is what the frames keep of the
grid between updates. `Screen::scan(&Grid) -> bool` (true on resize):

- Rows whose `Grid::row_stamp` is unchanged since the last scan are
  skipped (not dirty).
- Other rows: per-cell hash (FNV of text, xor style hash). A row is
  dirty when a cell hash changed: a write that changes nothing is no
  change. Dirty rows get a new `Line`; the previous is kept in
  `prev_lines` for that scan.
- Per cell also: `class` (border glyph class), `paint` (background
  key), `ink` (`Cell::has_ink`), `back` (`Cell::backdrop` colour code),
  `look` (hash equal for cells that `Cell::looks_like` each other).
- Flags: `any_change`, `class_change` (a class or paint changed: triggers
  segmentation), `changes` (count of scans with a change).
- `settle()` clears the marks at the end of `update`.

Classes (`screen::class`), from the first char:

| class | glyphs |
|---|---|
| `V` | `│ ┃ ║ ╎ ╏ ┆ ┇ ┊ ┋ ▏ ▕ ▌ ▐` |
| `H` | `─ ━ ═ ╌ ╍ ┄ ┅ ┈ ┉` |
| `V|H|TL` / `TR` / `BL` / `BR` | `┌╭┏╔` / `┐╮┓╗` / `└╰┗╚` / `┘╯┛╝` |
| `V|H` | junctions U+251C..U+254B, U+255E..U+256C |
| `PIPE`, `DASH` | `|`, `-` |
| `BLANK` | empty or space |

Paint: 0 for the default background; with `INVERSE`, `0x8000 |` a key
of the foreground colour; else a non-zero key of the background colour.

## Segmentation

`Segmenter::run` cuts the screen recursively (guillotine), depth limit
24. For a rect `r`:

1. `parted`: some interior column is a vertical separator.
2. Below the whole screen (`depth > 0`), not parted, presets present:
   ask the presets for this rect ([[plugin-api#Segmentation by presets]]);
   their leaves are final.
3. Horizontal cuts: rows that are a rule or a bar. With presets, if any
   rule is present, bars are dropped at this level (what lies between
   two rules is one app's, bars included). Cuts apply when they are not
   every row. A bar row becomes a chrome leaf `(r.x, row, r.w, 1)`; a
   rule row belongs to no leaf. Recurse on the pieces.
4. Else vertical cuts: separator columns, recursing on the pieces; the
   separator column belongs to no leaf.
5. Else: boxes inside are split on their interior; panels not
   intersecting a box are split; then `r` itself is a leaf.

A leaf is a pane (kind 0) when `h ≥ min_pane_rows` (3) and
`w ≥ min_pane_cols` (8); else chrome (kind 1). Leaves are sorted and
deduplicated. Every `Sep` found is recorded (`pos, a, b, bar, parent`).

Rule (`hsep`, needs `w ≥ 4`, kind not distrusted in `r`): both end
cells `H` and ≥ 70 % of cells `H`; or every cell `-` and `w ≥ 8`.

Bar (`hsep`, needs `h ≥ 2`, row not the cursor row, not distrusted):
the dominant paint covers ≥ 90 % of the span and is not 0; the rows
above and below do not show the same bar paint; and the row is not a
table entry. Entry (`entry`): a neighbouring non-bar row shares ≥ 6
(`ENTRY_EDGES`) word edges (word starts and ends) at the same cells with
the same class (digit, letter, same sign), and ≥ 60 % of the edges of
the row with fewer. A header of letters over figures stays a bar.

Vertical separator (`vsep`, needs `h ≥ 2`): ≥ 90 % of cells `V`; or
every cell `|` and `h ≥ 3`; or a fully painted column of blanks or
pipes, `h ≥ 3`, whose neighbours are not ≥ 90 % painted.

Box (`boxes`, `r` at least 4x3): a `TL` corner, a top edge of `H` to a
`TR` (width ≥ 4), a left edge of `V` to a `BL` (height ≥ 3), a `BR`
corner, a right edge all `V`, a bottom edge ≥ 70 % `H`; not `r`
itself; outermost first, disjoint. The interior is split.

Panel (`panels`, `r.w > min_cols`, `r.h ≥ min_rows`): `r`'s backdrop is
its most frequent paint. A panel is a maximal rectangle, one paint
other than the backdrop, ≥ `min_cols` wide and narrower than `r`,
≥ `min_rows` high; a row belongs when it shows the panel paint at both
ends and no backdrop between (a highlighted entry inside stays in).
Largest first, disjoint.

## Separators that scroll

After a segmentation, `scrolled_seps(old, new, prev, next)` compares
separators of the last and the new segmentation:

- A separator that moved with its surroundings (≥ 2 of the 6 rows at
  offsets ±1..3 equal and non-blank after the same move) scrolled: it
  is content.
- A bar that moved without its text (same parent, text changed, not
  blank) is a list highlight; its distrust area is the rows between
  the nearest separators that did not move.

Each gives a `Distrust {bar, area, until: now + distrust_ms}` (300 s);
segmentation reruns at once. Separators of that kind inside that area
are ignored until expiry; expiry triggers a new segmentation. Not
checked on resize. Tests: `separator_that_scrolls_is_content`,
`a_highlight_that_moves_is_not_a_bar`.

## Layout commit and flap

`reconcile(now, input, force)`:

- Segmentation equals the layout (and a layout exists, not forced):
  pending cleared, suspended panes resume.
- Else a pending layout starts (or continues if identical). It is
  committed when forced (resize, alt switch), when no layout exists
  yet, or `flap_ms` (100) after it began. Until then, on-screen panes
  whose `(rect, kind)` is not in it are suspended; preset advice is
  asked for each pane leaf now (with the screen) and kept for the tick
  that commits.

`commit_layout`: frames whose rect and kind remain are kept (one per
rect); others are deactivated first so a new leaf may take their
identity; for each leaf: kept → resume; `recognise` → attach; else a
new frame (`Added`). Layout id: index + 1 in the list of layouts seen
(a layout seen before gets its id back). Emits `Layout`, then prunes
inactive frames over `max_inactive` (`Dropped`).

Test `flapping_segmentation_only_suspends`: a border half redrawn for
one burst suspends the panes; the next burst restores them with no
event. `layout_flaps_under_load`: alternating every 20 ms while a pane
scrolls allocates nothing and the scroll is followed.

## Identity

`recognise(leaf, input, skip, by_content, left_at)` finds an inactive
frame for a new leaf. Candidates: inactive, same kind, same screen
(main or alternate), not already taken.

1. Pass 1: same rect. Pass 2: overlapping by at least half of the
   smaller area (panes only; a resized pane keeps its frame).
2. Score: chrome 1.0; same key: `2 + share`; both keyed, keys differ:
   0; else `share` = share of the leaf's non-blank row hashes (content
   columns of the candidate) found anywhere in its buffer (0 below 2
   non-blank rows).
3. Accepted at `score ≥ identity` (0.5). Ties: the frame the cursor
   was in last, then the most recently active.
4. Heir: a pane leaf with fewer than 2 inked rows (an empty shell
   resized) takes the unique inactive pane that left at this very
   commit, of the same key, overlapping by half.

The key (`full_key`): the whole-screen preset key, then the pane key,
joined as `screen/pane` when both exist and differ
(`tmux:in:0/htop:processes`).

The alternate screen has its own frames: an alt switch deactivates every
frame; the next layout matches only frames born on the same screen
(`the_alternate_screen_has_its_own_frames`).

## Pane observation

`Frames::observe(id, input, now, chrome_changed)` per on-screen frame,
skipped while suspended. Chrome frames only record that they were
seen.

1. Covered rows: rows of the pane under a smaller leaf of the current
   segmentation (a palette, a modal). They keep their last hash and
   text and do not vote; never seen before, they are blank
   (`rows_under_an_overlay_do_not_vote`,
   `a_pane_first_seen_under_an_overlay_does_not_take_its_rows`).
2. Preset advice ([[plugin-api#When presets are asked]]): on a burst when the
   pane is dirty, fresh or never asked; on a tick, the advice kept from
   the pending layout. Sets `settle`, `commit`, `declared` (monitor),
   top/bottom chrome (`fixed_tb`), left minimum, right chrome, hint,
   key.
3. Gutter and status row ([[frames-raw-extended#Absolute row witnesses]]).
4. Row hashes of the content columns (only dirty rows rehashed).
5. Seeds and feed pieces from `VtEvent`s
   ([[frames-raw-extended#Scroll seeds and feeds]]).
6. Tracker: `rewrite` (every change an edit of the view) when the pane
   is a monitor (declared, or detected and not scrolling); else
   `observe` when anything may have changed.
7. Events: `Shift`/`Forgotten` from the buffer, then `Scroll` or
   `Jump`, then `Rect` if the content rect changed. Rows due are
   committed.
8. Whole-pane changes, below.

### Whole-pane changes

When the tracker returns `Lost` or `Other`, or the preset key changed:

| case | action |
|---|---|
| unless the pane has a key, unchanged, and the outcome is `Lost`: another inactive frame matches (`recognise`; by content only when the key is the same) | this frame `Inactive`, the other `Attached` in its place |
| key not changed, `Lost`, and a repaint (below) or replaced twice within `CHURN` (3 s) | becomes a monitor: view reset, rewritten in place, no frame spent |
| key changed, `Other`, or the surrounding chrome changed without the same key | this frame `Inactive`, a new frame `Added` (replacement count carried for churn) |
| otherwise | a jump inside the frame to rows never seen: new island, `Jump` |

The target frame is then observed again in the same burst.

### Monitors

A pane that repaints itself (`watch`, `htop`'s table, a preview) is a
monitor: every change is an edit of the rows in view; no scroll, no
jump, no island, no chrome learned.

- Repainted (`repainted(old, new)`): over ≥ 2 non-empty rows, on
  average ≥ 30 % (`REPAINT_SAME`) of cells keep their glyph and ≥ 70 %
  (`REPAINT_ALIKE`) their class (digit, letter, same sign).
- Detected when the change is `Lost`, the key is unchanged, no clear
  and no scroll in the burst nor within `REPAINT` (100 ms) of a clear,
  the rows repainted, and either no visible cursor in the pane, or —
  with a cursor — the third repaint at even intervals (within one part
  in ten) with the cursor on the same cell and no scroll, splice or
  jump in between (two islands are spent first:
  `a_slow_monitor_with_a_cursor_spends_two_islands`).
- Also when replaced twice within 3 s (`CHURN`).
- Ends on a clear, or when ≥ half of the inked rows change and the
  rows are not a repaint.
- A monitor whose rows confirm an emulator scroll (≥ 90 % of ≥ 2
  non-blank rows) is tracked as a scroll for that burst
  (`a_monitor_that_scrolls_its_list_keeps_its_rows`).
- A preset declares one with `Tuning::monitor`: no way out
  (`a_preset_declares_a_pane_rewritten_in_place`).

## Presets in the dynamic layer

Summary; contract in [[plugin-api]].

- Whole screen: `detect` of every preset when due; the surest preset
  (≥ 0.5, first on ties) alone may `segment` the whole screen; its panes
  are each offered once more to the other presets (two deep).
- A preset that knows the screen makes segmentation run on any change.
- `DETECT_EVERY` (1 s): presets are asked again when two rows or more
  changed, when the one changed row is not the one that changed alone
  last time, when the title or layout changed, else once a second.
- `SUPPORT_HOLD` (4 s): a preset found on a pane stays in use this long
  after it stops being detected (a command line hides vim's ruler).
- `NESTED_KEEP` (10 s): detection results per rectangle below the
  screen; the cache is trimmed when it reaches 64 entries.

## Tests

`frames/tests.rs`: `tmux_layout`, `layout_switch_and_back_keeps_identities`,
`same_layout_other_window`, `vim_splits`, `boxes`, `small_leaves_are_chrome`,
`narrower_pane_keeps_its_frame`, `resized_pane_keeps_its_frame`,
`resized_pane_with_little_text_keeps_its_frame`,
`transcript_with_prompt_box`, `a_monitor_*`, `plugin_*`,
`a_preset_*`, `the_screen_is_cut_by_the_surest_preset_only`,
`a_rule_from_top_to_bottom_cuts_before_a_preset_is_asked`,
`random_screens_do_not_break_anything` (fuzz with a fixed seed).
`segment.rs` and `screen.rs` have unit tests (`a_panel_is_a_pane`,
`an_entry_of_a_table_is_not_a_bar`, `scan_skips_rows_not_written`, ...).

## Divergences

- `plan/design.md` lists the change rules as scroll, horizontal
  scroll, splice, jump, edit. The code runs splice before horizontal
  scroll, and adds a diagonal scroll (vertical and horizontal at once)
  before jump ([[frames-raw-extended#Classification]]).
- `plan/design.md` gives `settle_ms` a range of 1000 to 3000; the core
  enforces none (`FrameConfig` and `Tuning::settle_ms` are taken as
  given).
- The design's list of frame events omits `forgotten`
  (`FrameEvent::Forgotten`, island collected).

## See also

- [[frames]] — API, events, pool and gating
- [[frames-raw-extended]] — the per-pane tracker
- [[plugin-api]] — presets
- [[tui-support]] — the shipped presets (tmux, vim, ranger, htop, glances, agent-tui)
- [[tmux]] — tmux preset and command
- [[vt-grid]] — `Grid::row_stamp`, `Cell::looks_like`, `has_ink`, `backdrop`
