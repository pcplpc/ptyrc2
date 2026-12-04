# Raw and extended frames

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

The raw frame is the screen as it is. An extended frame is the
per-pane tracker: a sparse buffer of remembered lines addressed by
`i64` frame rows, plus the view (the rows on screen) and its origin.
Each observation classifies the change of the view (scroll, feed,
splice, horizontal or diagonal scroll, jump, edit) from row hashes and
emulator scroll events, and keeps the origin so that frame coordinates
follow the text.

Sources: `rust/ptyrc-core/src/frames/ext.rs`, `rust/ptyrc-core/src/frames/mod.rs`
(`Frames::text`, `try_find`, `observe`, `gutter`, `status`, `progress`),
`rust/ptyrc-core/src/frames/screen.rs` (`Line`, hashes),
`plan/design.md` ("Raw frame", "Extended frame")

## Raw frame

Id `RAW = 0`, kind `Raw`, the whole screen, origin `(0, 0)`, always
present.

- `text(RAW, y0, y1)`: screen row texts, trailing spaces trimmed, `""`
  outside the screen.
- `find(RAW, ..)`: over every screen row; `known` ignored.
- Cursor and trail: a `CursorSample {at, col, row}` is pushed when the
  cursor cell differs from the last update (and at the first update);
  at most `FrameConfig::trail` (256) kept.
- Usable once started and `raw_settle_ms` (250) after the last resize
  or alternate-screen switch; immediately otherwise.
- Heat over the whole screen ([[heatmap]]).

## Line and row hashes

`screen::Line { text: String, cols: Option<Box<[u16]>>, ascii: bool }`
(crate-private). `cols[k]` is the screen column of char `k`; `None`
means one narrow char per cell (string index == column). Spacer cells
of wide glyphs are skipped; an empty cell is a space.

- `text_hash(s)`: FNV-1a of the text with trailing spaces removed,
  `max(1)`; `BLANK = 0` for an empty row.
- Row hashes cover the content columns of the pane only (left/right
  chrome excluded).

## Buffer

`Ext` (crate-private):

| field | meaning |
|---|---|
| `lines: BTreeMap<i64, Stored>` | remembered lines; `Stored { x0, line, hash }`, `x0` = frame column of char 0 |
| `index: HashMap<hash, Vec<i64>>` | rows of each non-blank hash |
| `oy`, `ox` | frame row of pane row 0, frame column of the first content column |
| `rows: Vec<Row>` | the view, one per pane row: `Row { hash, since, committed, line }` |
| `top`, `bottom` | learned (or declared) chrome rows; ignored when `top + bottom >= h` |
| `absolute` | rows are numbered by the app (a hint was applied) |
| `islands`, `cur` | known runs, current one |
| `shifts` | pending `Shift`s, drained into `FrameEvent::Shift`/`Forgotten` |

The frame origin exposed is `(ox, oy + top)`.

Commit:

- A view row enters the buffer once unchanged for `commit` (default
  `commit_ms` = 150; preset `Tuning::commit_ms`), so a half-drawn
  screen is not remembered (test `half_drawn_screens_are_not_remembered`).
  Only rows of the band (between top and bottom chrome) are stored.
- A row that leaves the view on a scroll is committed on the way out,
  unless it came less than `FEED_GAP` (10 ms) before: it was passing
  through (a pager's jump marker).
- On deactivation every row seen before `now` is flushed.
- Re-storing a trivial line at another `x0` merges it with the old
  one (the new one is authoritative over the view width): a line wider
  than the view is assembled from horizontal scrolls.
- Over `max_lines` (50 000), the stored line farthest from `oy` (first
  or last) is dropped.

## Classification

`Ext::observe(&Obs) -> Outcome`. If the view size changed (or the view
was reset), the rows are taken fresh: `rejoin` may place them (Jump),
else `Edit`. If every hash is unchanged: `Same` (estimate and hint are
still applied). Otherwise `classify`, in this order; the first that
applies wins.

Notation: band rows `[a, b)` exclude chrome; `nb` = non-blank band rows
now, `prev_nb` before; `score(dy) = (c, w)`: non-blank band rows `i`
with `new[i] == old[i + dy]`, `w` weighting rows unique in the new view
by 2; `c0, w0 = score(0)`; `need(n, p, f) = max(f, ceil(n * p / 100))`.

| step | condition | effect / outcome |
|---|---|---|
| 0. overfed | feed pieces summed past the region ([[frames-raw-extended#Scroll seeds and feeds]]), no hint | lookup by hash, votes ≥ `need(nb,30,2)`: Jump there; else `Lost` |
| 1. scroll | best `dy` over `1..span` both signs by `w`: `c ≥ need(nb,30,2)` and `2w > 3w0` | `Scroll {0, dy}` |
| 1b. page with overlap | best has `c ≥ 2`, `c == span - |dy|`, every aligned row unique (`w == 2c`), `c0 == 0` | `Scroll` |
| 1c. seed | emulator `seed ≠ 0`, `|seed| < span`, `score(seed)` has `c ≥ 1`, `w ≥ w0`, `2w ≥` best `w` | `Scroll {0, seed}` |
| 2. feed | `seed ≠ 0`, (`seed_real` or `seed_tape`), `nb ≥ 1`, `c0 < 40 % nb` | origin += seed, rows fresh, `Scroll {0, seed}` |
| 3. stitch | `c0 < 40 % nb` and a page was asked ([[frames-raw-extended#Page asked]]) | `Scroll {0, dy}` |
| 4. splice | [[frames-raw-extended#Splice]] | rows shifted, `Shift` event |
| 5. horizontal | `nb ≥ 2`, side chrome not pending, changed rows ≥ `nb/2`, [[frames-raw-extended#Horizontal and diagonal]] | `Scroll {dx, 0}` |
| 6. diagonal | `nb ≥ 2`, `c0 < 40 % nb`, [[frames-raw-extended#Horizontal and diagonal]] | `Scroll {dx, dy}` |
| 7a. wiped | `nb ≤ 1`, `prev_nb ≥ 3`, `c0 == 0` | new island, `Jump` |
| 7b. rejoin | `prev_nb ≤ 1`, `nb ≥ 2`, `rejoin` succeeds | `Jump` |
| 7c. jump | `nb ≥ 2`, `c0 < 40 % nb`, ≥ 2 non-blank rows replaced, `c0 < 40 % prev_nb` | hint row, else lookup (`need(nb,30,2)`), else `Edit` if nothing remembered, else `Lost`; with a hint contradicting the buffer: `Other` |
| 8. edit | otherwise | changed rows taken fresh, `Edit` |

`Outcome` (crate-private): `Same`, `Edit`, `Scroll {dx, dy}`,
`Splice {from, dy}`, `Jump`, `Lost` (whole change, origin unknown,
nothing applied), `Other` (the hinted rows hold other content: another
document, nothing applied). `Lost` and `Other` are resolved by the pane
logic ([[frames-dynamic#Whole-pane changes]]).

Lines added to a nearly empty pane (a command and its output) are an
edit, not a jump (`output_added_to_a_nearly_empty_pane_is_an_edit`).
Lines inserted away from the cursor are an edit
(`lines_inserted_away_from_the_cursor_are_an_edit`).

### apply_scroll and chrome learning

On a scroll by `dy`: band rows that leave are committed (see above);
rows that moved keep their `Row` (and committed flag); rows equal at
the same place outside the band are kept; others are fresh. Then
`oy += dy`, chrome is learned, islands may merge.

Chrome (unless the preset fixes top/bottom): rows above the first and
below the last row that moved are chrome, blank rows trimmed. A blank
tail under the rows that came in does not vote: the last vote holds
(a prompt erased, the next page fed in two bursts). Rows inside the
region the emulator scrolled are not top chrome. Each observation is a
vote `(top, bottom)`; the last 4 are kept; from 2 votes on, the
minimum of each is applied (bottom never below the status-row floor),
unless `top + bottom ≥ h`. When applied: `FrameEvent::Rect`, and
buffer lines whose hash equals a chrome row are removed (remembered as
content before the chrome was known).

### Scroll seeds and feeds

Built in `Frames::observe` from `VtEvent::Scroll {region, dy,
scrollback}` whose region covers ≥ 80 % of the pane both ways.
`VtEvent` `dy < 0` is content moving up; the frame `seed` is `-dy`
summed.

| `Obs` field | definition |
|---|---|
| `seed` | sum of `-dy` |
| `seed_real` | every event had `scrollback`: rows went into the host scrollback (main screen) |
| `seed_tape` | no clear/alt switch within `REPAINT` (100 ms), one direction (`travel == |seed|`), and `|seed| <` region rows or a whole number of pages |
| `seed_rows` | pane rows the events moved: not top chrome |
| `overfed` | see pieces below |

Pages: `page = region rows - bottom chrome`; a feed of 1 to 4 whole
pages (`page ≥ 2`, `page < region`) is a feed (a key held in a pager);
a feed of a whole region or more otherwise is a jump.

Pieces: consecutive feeds of one sign are summed while each comes
within `PIECES` (100 ms) of the last when bottom chrome is known, else
within `FEED_GAP` (10 ms). A feed that ends with the last row equal to
the prompt row as it was before is whole and ends the run. `overfed`:
the run's sum differs from this feed, reaches the region height, and is
not whole pages: lines went through unseen.

Under a tape feed, bottom chrome is learned from the last rows that did
not travel (of the screen before when fed forward, after when fed
backward); a blank last row does not vote; a last row erased alone in
the previous observation votes as it was. On the alternate screen the
first such vote counts twice (the first page tells the prompt row);
elsewhere two are needed.

### Page asked

`Frames::paged(dy, at, now)` records the last up and down hint. For a
pane, a hint is live for `PAGED` (300 ms) and, if `at` is given, only
when `at` is inside the pane. `stitch` then finds the least shift in
the asked direction under which every band row that could align does,
blank rows included, with at least one row that tells: non-blank,
unique in the view before and after, ≥ `STITCH_INK` (4) glyphs. Up to
`STITCH_CHROME` (2) rows at an end with no chrome known (and no
preset chrome) may differ, fewest first; the stitched band is at least
3 rows. No stitch: the hint is ignored.

### Splice

Needs the cursor in the pane and ≥ 2 changed band rows. Finds `k`, a
seam `s` and an end `e` maximising rows aligned at 0 above `s`, at `k`
in `[s, e)`, at 0 below `e`, with ≥ 2 in the middle and ≥ 1 above.
Accepted when the total ≥ `need(nb,50,3)`, exceeds `c0 + 1`, and the
cursor row is in `[s - 1, s + |k|]`. `k < 0`: `|k|` lines inserted at
the seam, the rows from the seam to the end of the island move down;
`k > 0`: lines deleted, rows below move up. Emits `Shift`.

### Horizontal and diagonal

Horizontal (`hscroll`): pairs of old/new trivial (one char per cell)
rows; `dx` tried by increasing `|dx|`, positive first; the 3 longest
pairs must fit with a non-blank overlap (`new[c] == old[c + dx]` over
the view width); then ≥ 2 pairs and ≥ 60 % fit, ≤ 20 % contradict.
`ox += dx`.

Diagonal: `dy` from the seed when `|seed| < span`, else every `dy`;
≥ 3 row pairs; candidate `dx` from 12-char pieces of the longest new
row found in its old row; ≥ 3 pairs and ≥ 60 % fit, ≤ 20 % contradict.
Both origins move (an editor re-centring sideways while moving down).

## Islands

A run of frame rows whose place relative to the others is unknown.

| constant | value | meaning |
|---|---|---|
| `ISLAND_GAP` | 100 000 | distance between islands |
| `MAX_ISLANDS` | 8 | per frame |
| reach | `ISLAND_GAP / 2` = 50 000 | rows placed by a hint this close to an island join it |

- `island()`: a new island at `(max(hi, 0) / ISLAND_GAP + 2) * ISLAND_GAP`,
  where `hi` is the highest known row; origin moved there, `absolute`
  cleared.
- Collection: over 8 islands, the least recently shown (not the
  current) is forgotten with its lines; emits `Forgotten {from: lo -
  200, to: hi + 200}`.
- Merge: after a scroll or feed, when the view's rows are found in
  another island (votes ≥ `need(nb,50,3)`, excluding the current
  island), the two merge. The island with the lower rows keeps its
  coordinates; the other is translated (`Shift`), including rows on
  screen not yet committed (drawings are fixed on them). Not done
  under a hint.
- Wiped pane (≤ 1 non-blank row after ≥ 3): a new island. If the next
  rows painted are remembered elsewhere (votes ≥ `need(nb,50,3)`) and
  the new island still holds nothing, the empty island is given back
  and the view placed there (`rejoin`): a clear and its repaint in two
  bursts.
- `extent()` (and `FrameInfo.extent`, `frame.text` without a range) are
  those of the current island.

Share estimate (`Obs::progress`, read on the last pane row holding the
cursor: `(END)` → 1.0, or a last word `N%` / `N%)` with 1 to 3 digits,
`N ≤ 100`): an empty island first shown with a share is put, among
islands with known shares, in share order in a free `ISLAND_GAP` slot,
and within the slot at `share * total - band_end` (clamped to
`[0, 50 000]`) when the document length is known. Length: on the island
whose rows start at 0 (slot 0), with share ≥ 0.05, `total = (oy + band
end) / share`, the largest share kept. Never applied under a hint or
on absolute rows. An estimate only: islands merge exactly when walked
into.

## Absolute row witnesses

Strength order: gutter, then preset `view_hint`, then status row.

| witness | rule |
|---|---|
| gutter (`Frames::gutter`) | longest run of ≥ 3 consecutive pane rows whose text starts (after spaces) with 1 to 8 digits followed by a space or end of text, numbers increasing by 1 per row, same end column; run ≥ 60 % of non-blank rows; at least half of the run's rows have text beside the number; leaves room for content. Width `end + 1` becomes left chrome; gives `hint_oy = n0 - 1 - first`. A new gutter is taken at once; its loss is believed on the second observation, sooner when rows reappear moved left by its width or the buffer is empty. A preset's `Chrome::left` is a minimum. |
| `view_hint` | `ViewHint.row` minus the top chrome becomes `hint_oy`; `ViewHint.col` sets `ox` directly |
| status row (`Frames::status`) | alternate screen only; cursor on the last pane row or the row below; first non-blank cell inverse; text contains `line N` or `lines N...` (word boundary before, ≤ 9 digits, not followed by a letter). Gives `N - 1` for the first content row; it is a soft hint; when it is the last pane row, that row is bottom chrome (`bottom_floor` = 1). |

Applying a hint (`Ext::hint`): equal to `oy` → `absolute`. First sight
on relative rows: the whole buffer and every island are renumbered
(`Shift`). On absolute rows after a scroll of `dy`: if the hint says
further than the scroll, or the other way, the scroll was a jump fed in
bursts (view moved to the hinted row, `Jump`); if it says less and the
hint is soft, the status row counts file lines, not screen rows, and
is refused for that frame from then on; a shorter non-soft hint means
lines were added or removed above the view (rows from the view top to
the island end shift).

A hinted jump whose target rows are remembered with other content (≥ 3
known, < 20 % equal) is `Other`: another document
(`hinted_view_of_another_document_is_another_frame`).

## text

`Frames::text(id, y0, y1) -> Vec<String>`: frame rows `[y0, y1)`,
capped at 100 000 rows. Per row: the view row when on screen (its
stored version if committed, which may be wider than the view), else
the remembered line, else `""`. Each string is left-padded so that
column 0 is the same frame column for all rows (the least `x0`, and at
most `ox`). Unknown id: empty. RPC `frame.text` defaults to the
current island's extent, at most 100 000 rows around the origin
([[rpc-methods]]).

## find

`Frames::try_find(id, query, known)`:

- Literal patterns are `regex::escape`d; `ignore_case` sets the regex
  flag. A bad regex is an error (empty result through `Surfaces::find`).
- A literal is searched in the row as it is (trailing spaces included:
  `"$ "` finds a prompt). For a regex trailing blanks are not text: `$`
  is the end of what is written (`regex_anchors_are_the_ends_of_the_text`).
- Empty matches are skipped; at most 10 000 matches.
- Order: remembered rows above the view (if `known`), the view (for an
  on-screen frame; the stored line when committed and `known`), rows
  below (if `known`). For an inactive frame, only remembered rows.
- `len` is in cells: columns from the first glyph to the column after
  the last (a trailing wide glyph counts 2), at least 1.

## ink_row

`Surfaces::ink_row(id, y, x, w)`: per cell of `x..x+w`, whether the
remembered line at frame row `y` has a non-space glyph there (wide
glyphs mark 2 cells). `None` when the row is not in the buffer (test
`ink_of_a_row_out_of_the_view_is_remembered`).

## Tests

In `rust/ptyrc-core/src/frames/tests.rs`: `scroll_by_one_and_back`,
`half_pages_and_jumps_return_to_the_same_rows`,
`status_bar_stays_and_is_learned_as_chrome`, `horizontal_scroll`,
`splice_insert_and_delete`, `diagonal_scroll`, `gutter_gives_absolute_rows`,
`islands_merge_when_they_touch`, `islands_are_collected`,
`island_merge_moves_the_rows_on_screen`, the pager suite (`Pager`
helper: `a_pager_page_*`, `pager_pages_in_one_burst_are_a_scroll`,
`a_pager_jump_*`, `a_status_row_*`, `the_first_page_tells_the_prompt_row`,
`feeds_that_end_on_the_prompt_are_not_pieces`,
`a_share_on_the_prompt_orders_the_islands`), the stitch suite
(`a_page_asked_by_a_key_is_stitched_on_one_row`, ...). Run
`cargo test -p ptyrc-core frames::tests::` ([[testing]]).

## See also

- [[frames]] — API, config, events, pool
- [[frames-dynamic]] — panes that own extended frames; monitors; identity
- [[plugin-api]] — `Chrome`, `ViewHint`, `Tuning`
- [[vt-emulator]] — `VtEvent::Scroll`, `Clear`, `AltScreen`
- [[driver-loop]] — `driver.rs` reads page keys and wheel notches in input bytes and calls `Frames::paged` (via `screen.rs`)
- [[scene]] — follows `Shift` and `Forgotten`
