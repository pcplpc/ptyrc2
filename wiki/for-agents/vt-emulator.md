# VT emulator (ptyrc-vt)

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

`ptyrc-vt` turns the byte stream of a terminal program into a screen
model: a `Grid` of cells, a cursor, a pen (current rendition), modes and
events. The driver keeps two emulators, one fed with the app's bytes and
one with everything sent to the host, and the [[rendering-repair|repair
painter]] of the same crate turns one into the other. The parser is the
crate's own so that a `Vt` is `Clone` and `in_ground()` is exact.

Sources: `rust/ptyrc-vt/src/lib.rs`, `rust/ptyrc-vt/src/vt.rs`,
`rust/ptyrc-vt/src/event.rs`, `rust/ptyrc-vt/src/sgr.rs`,
`rust/ptyrc-vt/tests/vt.rs`, `rust/ptyrc-vt/tests/replay.rs`,
`rust/ptyrc-vt/tests/throughput.rs`, `plan/design.md` ("ptyrc-vt").

## Crate surface

Dependencies: `smol_str`, `unicode-width` 0.2. No `unsafe`, no clock, no
I/O, no thread. Time never appears: the crate has no notion of it (see
[[conventions]]: no clock in `ptyrc-vt` and `ptyrc-core`).

Modules and re-exports of `lib.rs`:

| Module | Public | Re-exported at the root |
|---|---|---|
| `vt` | `Vt`, `Modes`, `Charset`, `Link` | all four |
| `event` | `Cursor`, `VtEvent` | both |
| `grid` | `Grid`, `Cell`, `Style`, `Attrs`, `Color`, `Rect` | all |
| `palette` | `Rgb`, `xterm`, `rgb`, `mix`, `parse_color_spec` | `Rgb` only |
| `width` | `char_width`, `str_width`, `is_hidden`, `drawn`, `glyphs_only` | all |
| `repair` | `repair`, `render_ansi` | both |
| `sgr` (private) | `write_sgr` | `write_sgr` |

The grid, cell, colour, palette and width model are on [[vt-grid]];
`repair`, `render_ansi` and `write_sgr` on [[rendering-repair]].

Users: `ptyrc-server` ([[screen-pipeline]], `rpc.rs`, `hostcolors.rs`,
`record.rs`), `ptyrc-core` ([[scene]], [[layers-compose]]),
`ptyrc-cli`, `ptyrc-rules`, `ptyrc-box`.

## `Vt`

```rust
pub struct Vt;                                // Clone, Debug
impl Vt {
    pub fn new(cols: u16, rows: u16) -> Vt;   // each clamped to >= 1
    pub fn feed(&mut self, bytes: &[u8]);
    pub fn resize(&mut self, cols: u16, rows: u16);
    pub fn cols(&self) -> u16;
    pub fn rows(&self) -> u16;
    pub fn grid(&self) -> &Grid;              // the active screen
    pub fn set_grid(&mut self, grid: &Grid);
    pub fn cursor(&self) -> Cursor;
    pub fn pen(&self) -> Style;
    pub fn modes(&self) -> Modes;
    pub fn margins(&self) -> (u16, u16);      // scroll rows top..bottom
    pub fn in_ground(&self) -> bool;
    pub fn title(&self) -> &str;
    pub fn link(&self, id: u32) -> Option<&Link>;
    pub fn take_events(&mut self) -> Vec<VtEvent>;
    pub fn same_state(&self, other: &Vt) -> bool;
}
```

- `new`: both screens blank (`Cell::default()`), cursor `(0, 0)` visible,
  default pen, `Modes::default()`, margins `0..rows`, tab stops every 8
  columns.
- `feed`: parse `bytes`. Chunking is irrelevant: any split of a stream,
  down to byte by byte, yields the same grid and state (tested in
  `csi_whole_or_in_pieces`, `utf8_split_and_invalid`, and the repair
  property in `tests/repair.rs`).
- `grid`: the main screen, or the alternate one while
  `modes().alt_screen`.
- `set_grid(grid)`: replace the active screen by a clone of `grid`;
  resizes first when sizes differ. Link ids in `grid` must belong to this
  `Vt`. A 0-column or 0-row grid cannot be matched (sizes clamp to 1) and
  is not copied.
- `cursor`: `Cursor { col, row, visible, pending_wrap }`
  (`event.rs`). `pending_wrap`: a glyph was written in the last column
  with autowrap on; the next glyph wraps first.
- `pen`: the `Style` new glyphs take.
- `margins`: DECSTBM region as the half-open row range `top..bottom`.
- `in_ground`: the parser is between sequences: not inside an escape
  sequence, CSI, OSC, control string or UTF-8 sequence. The driver
  injects bytes only when this holds ([[rendering-repair]]).
- `title`: last OSC 0/2 title.
- `link(id)`: the OSC 8 link of a `Style::link` id; `None` for 0 or an
  unknown id.
- `take_events`: drain the event queue.
- `same_state(other)`: equal `cursor()`, `pen()`, `modes()` and
  `margins()`. Grids are not compared. This is the second half of the
  repair invariant.

`Clone` copies everything, parser state included; the grids of the clone
get new identities ([[vt-grid#Row stamps|row stamps]]).

Crate-private hooks used by `repair`: `Vt::last_pos` (cell of the glyph
just printed, `None` after any control or sequence that moves or may
move the cursor) and `Vt::sgr_colours(fg, bg)` (apply a colours-only SGR
without parsing its bytes).

### Resize

`resize(cols, rows)`, each clamped to `>= 1`, no-op when unchanged. No
reflow.

1. Main screen only: when the cursor row would fall off
   (`row >= rows`), `row - rows + 1` rows leave by the top
   (`Grid::scroll_up` on the main grid, no event) and the cursor follows.
2. Both grids are cropped or padded at right and bottom
   (`Grid::resize`; a wide head cut by the new edge becomes a blank).
3. Cursor clamped; `pending_wrap` cleared; margins reset to `0..rows`;
   tab stops reset to the default (custom stops are lost); `last_pos`
   forgotten; both saved cursors clamped and their pending wrap cleared.

## `Modes`

`#[derive(Clone, Copy, PartialEq, Eq)]`, all fields public. Input modes
are tracked, not acted on: the emulator never answers or encodes input.

| Field | Default | Set by |
|---|---|---|
| `alt_screen` | false | `?47`, `?1047`, `?1049` |
| `origin` | false | `?6` (DECOM) |
| `autowrap` | true | `?7` (DECAWM) |
| `insert` | false | `4` (IRM) |
| `linefeed` | false | `20` (LNM) |
| `sync_update` | false | `?2026` |
| `bracketed_paste` | false | `?2004` |
| `app_cursor` | false | `?1` (DECCKM) |
| `app_keypad` | false | `ESC =` / `ESC >` |
| `mouse` | false | any of `?9`, `?1000`, `?1002`, `?1003` on |
| `mouse_press_only` | false | `mouse_bits == 1` (mode 9 alone) |
| `mouse_bits` | 0 | bit 0 `?9`, bit 1 `?1000`, bit 2 `?1002`, bit 3 `?1003` |
| `mouse_sgr` | false | `?1006` |
| `focus_events` | false | `?1004` |
| `cursor_shape` | 0 | DECSCUSR `CSI n SP q` (n clamped to 255) |
| `g0`, `g1` | `Charset::Ascii` | `ESC ( F`, `ESC ) F` |
| `shift_out` | false | SO / SI |

`Modes::charset()`: `g1` when `shift_out`, else `g0`.

`Charset`: `Ascii` (default) or `DecSpecial`. Designator final `0`
selects `DecSpecial`; any other final (`B`, `A`, ...) selects `Ascii`.

`Link { params: String, uri: String }`: an OSC 8 hyperlink.

## Events

`VtEvent` (`event.rs`), queued in order during `feed`, drained by
`take_events`:

| Variant | Emitted by |
|---|---|
| `Scroll { region: Rect, dy: i16, scrollback: bool }` | IND/LF/NEL at the bottom margin, wrap at the bottom margin, RI at the top margin, SU, SD, IL, DL |
| `AltScreen(bool)` | entering or leaving the alternate screen (47/1047/1049); RIS from the alt screen emits `AltScreen(false)` |
| `Clear` | ED 2; ED 0 with the cursor at `(0, 0)`; RIS |
| `Title` | OSC 0 or OSC 2 |
| `Bell` | BEL in the ground state or inside a CSI/escape |

`Scroll` semantics:

- `region`: full width, rows of the scrolled area. For SU/SD/IND/RI and
  wraps: the margins `top..bottom`. For IL/DL: `row..bottom` from the
  cursor row.
- `dy < 0`: content moved up by `|dy|`; `dy > 0`: down.
- `scrollback`: rows left the top of the main screen into the host
  scrollback. True only for an upward scroll by SU/IND/LF/wrap (not
  DL) on the main screen with `top == 0` (also when `bottom < rows`).
  Always false on the alternate screen and for downward scrolls.
- Consecutive `Scroll` events with the same `region`, same `scrollback`
  and same sign of `dy` merge into one (`dy` saturating sum).

Queue bound `EVENTS_MAX = 1024`: when full, the oldest 512 are dropped.

No event for: cursor moves, mode changes, DECSTBM, ED 1, EL, ECH, ICH,
DCH, DECALN, OSC 8, resize.

## Parser

State machine on bytes, states `Ground`, `Utf8`, `Esc`, `EscInter`,
`Csi`, `Osc`, `OscEsc`, `Str` (DCS/SOS/PM/APC), `StrEsc`.

### Ground

- `0x20..0x7f`: a run of printable ASCII is printed in bulk
  (`print_ascii`, `Grid::put_ascii`) when the charset is ASCII and IRM
  is off; otherwise char by char.
- C0 and DEL: executed (see [[vt-emulator#C0 controls|C0 controls]]). `ESC` enters `Esc`, except
  that a whole CSI made of parameter bytes only (`ESC [`, digits, `;`,
  `:`, a final byte `0x40..=0x7e`) found complete in the buffer is
  dispatched at once (fast path; same result as the slow path).
- `0x80..`: UTF-8. Lead `0xc2..=0xdf` (2 bytes), `0xe0..=0xef` (3),
  `0xf0..=0xf4` (4). Any other byte prints U+FFFD. A complete sequence
  is decoded in place; an invalid one prints U+FFFD and skips
  `error_len()` bytes. A sequence cut by the end of the buffer is kept in
  `Utf8` state; a non-continuation byte there prints U+FFFD and is
  reprocessed in `Ground`. C1 controls (`0x80..0x9f` raw) are not
  recognised: they are invalid UTF-8 and print U+FFFD. A C1 control
  encoded in UTF-8 (e.g. `C2 9B`) is a character of width 0 by
  `unicode-width`, so it joins the previous glyph as a combining
  character would; it is never executed.

### Escape

After `ESC`: `0x20..=0x2f` are intermediates (at most 2 kept; a third
sets `ignore`). Final `0x30..=0x7e`: `[` CSI, `]` OSC, `P` `X` `^` `_`
control string, else an escape dispatch. CAN (`0x18`) and SUB (`0x1a`)
abort to `Ground`. `ESC` restarts. Other C0 are executed in passing. DEL
is ignored. A byte `>= 0x80` aborts.

### CSI

- Parameters: digits, `;` separators, `:` sub-parameter separators. Up
  to 32 parameters (`Params::vals: [u16; 32]`; extra ones dropped);
  values saturate at 65535; bit `i` of `sub` marks parameter `i` as
  following a colon. An empty parameter is 0, and `Params::get(i, d)`
  returns `d` for absent or 0.
- Private marker: one of `< = > ?` accepted only as the first byte;
  anywhere else it sets `ignore`.
- Intermediates `0x20..=0x2f`: at most 2; a digit after an
  intermediate sets `ignore`.
- Final `0x40..=0x7e`: dispatch unless `ignore`.
- CAN/SUB abort; `ESC` restarts an escape; other C0 are executed inside
  the sequence (e.g. `CSI 5 BS C` executes BS then CUF 5); DEL ignored;
  `>= 0x80` aborts to `Ground`.

### OSC

Bytes up to BEL, `ESC`, CAN or SUB are buffered, at most
`OSC_MAX = 4096` bytes (the excess is dropped, the sequence still ends
normally). Terminators: BEL, or `ESC` followed by any byte (ST when it
is `\`; otherwise the OSC is dispatched and the `ESC` starts a new
escape sequence). CAN/SUB discard the OSC.

### Control strings

DCS, SOS, PM, APC are skipped to ST without interpretation (sixel, tmux
passthrough, kitty graphics, XTGETTCAP: all ignored). CAN/SUB end them;
`ESC` not followed by `\` starts an escape sequence.

## C0 controls

Any control except BEL, SO, SI forgets `last_pos`.

| Byte | Name | Effect |
|---|---|---|
| `07` | BEL | `VtEvent::Bell` |
| `08` | BS | col - 1 (stops at 0); clears pending wrap |
| `09` | HT | next tab stop, at most the last column; pending wrap untouched |
| `0a` `0b` `0c` | LF VT FF | index (see IND); col 0 if LNM; clears pending wrap |
| `0d` | CR | col 0; clears pending wrap |
| `0e` | SO | invoke G1 |
| `0f` | SI | invoke G0 |
| others | | ignored |

## Escape sequences

| Sequence | Name | Effect |
|---|---|---|
| `ESC 7` | DECSC | save cursor (see [[vt-emulator#Saved cursor|Saved cursor]]) |
| `ESC 8` | DECRC | restore cursor |
| `ESC D` | IND | index; clears pending wrap |
| `ESC E` | NEL | index, col 0 |
| `ESC M` | RI | reverse index; clears pending wrap |
| `ESC H` | HTS | tab stop at the cursor column |
| `ESC c` | RIS | full reset (see below) |
| `ESC =` / `ESC >` | DECKPAM / DECKPNM | `app_keypad` on / off |
| `ESC ( F` / `ESC ) F` | SCS | G0 / G1 := `DecSpecial` if `F == '0'`, else `Ascii` |
| `ESC # 8` | DECALN | every cell `E` default style; margins reset; cursor home; no event |
| anything else | | ignored (`ESC \` alone, `ESC * F`, `ESC + F`, `ESC N`, `ESC O`, ...) |

Index (IND, LF, wrap): at row `bottom - 1` scroll the region up one row;
else move down one row if not on the last screen row. Below the bottom
margin the cursor moves down to the last row and never scrolls.
Reverse index: at row `top` scroll the region down; else up one row if
`row > 0`.

RIS: a fresh `Vt::new(cols, rows)` (grids, title, link table, modes,
tabs all reset) keeping only the pending events; then
`AltScreen(false)` if it was on the alternate screen, then `Clear`.

## CSI sequences

`n` is parameter 0 with default 1 (0 means 1). Every CSI except SGR
(`m`), SM/RM (`h`, `l`) and `q` forgets `last_pos`. Sequences with a
private marker or intermediates not listed are ignored.

| Final | Name | Effect |
|---|---|---|
| `A` | CUU | up `n`, stops at `top` if the cursor is at or below it, else at 0 |
| `B`, `e` | CUD, VPR | down `n`, stops at `bottom - 1` if above it, else at the last row |
| `C`, `a` | CUF, HPR | right `n`, clamped to the last column |
| `D` | CUB | left `n`, stops at 0 |
| `E` | CNL | CUD `n`, col 0 |
| `F` | CPL | CUU `n`, col 0 |
| `G`, `` ` `` | CHA, HPA | col `n - 1`, clamped |
| `H`, `f` | CUP, HVP | row `n - 1`, col `p1 - 1` (default 1); origin-relative under DECOM |
| `d` | VPA | row `n - 1`, column kept; origin-relative under DECOM |
| `I` | CHT | `n` tab stops forward |
| `Z` | CBT | `n` tab stops back (stops at 0) |
| `J`, `? J` | ED, DECSED | erase display, mode `p0` default 0 (see below) |
| `K`, `? K` | EL, DECSEL | erase line: 0 cursor to end, 1 start to cursor, 2 whole row |
| `L` | IL | insert `n` lines at the cursor row, within the margins; col 0 |
| `M` | DL | delete `n` lines at the cursor row, within the margins; col 0 |
| `@` | ICH | insert `n` blank cells at the cursor |
| `P` | DCH | delete `n` cells at the cursor |
| `X` | ECH | erase `n` cells from the cursor |
| `S` | SU | scroll the region up `n` |
| `T` | SD | scroll the region down `n`; only with at most 1 parameter (the 5-parameter xterm mouse form is ignored) |
| `b` | REP | print the last printed character `n` times, at most `cols * rows` |
| `g` | TBC | 0: clear the stop at the cursor; 3: clear all |
| `h` / `l` | SM / RM | set / reset modes, all parameters (see below) |
| `m` | SGR | rendition (see [[vt-emulator#SGR|SGR]]) |
| `r` | DECSTBM | margins `p0-1 .. min(p1, rows)` (default `1 .. rows`); applied only if at least 2 rows, then cursor home (origin-relative) |
| `s` | SCOSC | save cursor; only without parameters |
| `u` | SCORC | restore cursor; only without parameters |
| `SP q` | DECSCUSR | `cursor_shape := p0` |
| `! p` | DECSTR | soft reset (see below) |

Ignored, among others: `CSI > ... m` (modifyOtherKeys), `CSI ? u`,
`CSI > u`, `CSI = u` (kitty keyboard), `CSI t` (window ops), `CSI n`
and `CSI c` (no reply is ever produced), `CSI $ p` (DECRQM), `CSI s`
with parameters (DECSLRM), ED 3.

Erase fill: every erasure, scroll, insertion and deletion fills with a
blank whose style is default except `bg = pen.bg` (background colour
erase). Wide glyphs cut at the edges of an erased span lose their other
half.

ED modes:

- 0: cursor to end of row, then all rows below. `Clear` when the cursor
  is at `(0, 0)` (the `clear` of tmux and screen).
- 1: all rows above, then start of row to cursor inclusive.
- 2: every row; `Clear`.
- other: ignored.

IL/DL: no effect when the cursor is outside the margins; `n` clamped to
`bottom - row`.

DECSTR resets IRM, DECOM, DECAWM (on), G0/G1/SO, DECCKM, DECKPAM,
cursor visible, margins, the pen (the hyperlink kept) and the saved
cursor of the current screen; clears pending wrap. It does not move the
cursor nor touch mouse, paste, focus, sync or alt-screen modes.

### Modes (`CSI ? Pm h/l`, `CSI Pm h/l`)

Private (`?`):

| Mode | Effect |
|---|---|
| 1 | `app_cursor` |
| 6 | `origin`; cursor home (origin-relative) |
| 7 | `autowrap`; off clears pending wrap |
| 25 | cursor `visible` (DECTCEM) |
| 9, 1000, 1002, 1003 | mouse bits, `mouse`, `mouse_press_only` |
| 1004 | `focus_events` |
| 1006 | `mouse_sgr` |
| 47, 1047 | alternate screen on/off, no clear, no cursor save |
| 1048 | on: save cursor; off: restore cursor |
| 1049 | on: save cursor, switch, clear the alt screen with the erase fill; off: switch back, restore cursor |
| 2004 | `bracketed_paste` |
| 2026 | `sync_update` |
| others | ignored (1005, 1015, 12, 3, 5, 66, 1007, ...) |

ANSI (no marker): 4 (IRM, `insert`), 20 (LNM, `linefeed`). Other
markers (`>`, `<`, `=`) with `h`/`l` are ignored.

The cursor position is shared by both screens; switching does not move
it. Switching clears pending wrap and emits `AltScreen`; a switch to the
current screen is a no-op.

## SGR

`sgr::apply(pen, params)`; no parameter is SGR 0. Colon sub-parameters
attach to the code before them. `Style::link` is never touched by SGR,
SGR 0 included.

| Code | Effect |
|---|---|
| 0 | reset pen (link kept) |
| 1 / 2 / 3 | BOLD / DIM / ITALIC |
| 4 | single underline; `4:0` none, `4:1` single, `4:2` double, `4:3` curly, `4:4` dotted, `4:5` dashed, other single |
| 5, 6 | BLINK |
| 7 / 8 / 9 | INVERSE / HIDDEN / STRIKE |
| 21 | double underline |
| 22 | not BOLD, not DIM |
| 23 / 24 / 25 / 27 / 28 / 29 | not ITALIC / no underline / not BLINK / not INVERSE / not HIDDEN / not STRIKE |
| 30-37, 90-97 | fg indexed 0-7, 8-15 |
| 40-47, 100-107 | bg indexed 0-7, 8-15 |
| 38, 48, 58 | fg, bg, underline colour: `;5;n`, `;2;r;g;b`, `:5:n`, `:2:r:g:b`, `:2:cs:r:g:b` |
| 39 / 49 / 59 | default fg / bg / underline colour |
| 53 / 55 | OVERLINE on / off |
| others | ignored (fonts 10-20, 26, 50-52, 54, 60-65, 73-75, ...) |

Colour values are clamped to 255. A malformed semicolon form of 38/48/58
(neither `5;n` nor `2;r;g;b` following) drops the rest of the sequence.
Underline shapes are exclusive: setting one clears the others. The
attribute and colour model is on [[vt-grid#Style and attributes]].

## OSC

`OSC code ; rest`, split at the first `;`.

| Code | Effect |
|---|---|
| 0, 2 | title := `rest` (lossy UTF-8, cut to 1024 bytes on a char boundary); `VtEvent::Title` |
| 8 | `params ; uri`: empty `uri` closes the link (`pen.link := 0`); else `pen.link := intern(params, uri)` |
| others | ignored (1 icon name, 4 palette, 7 cwd, 10/11 colour queries, 52 clipboard, 133 prompts, ...) |

Link table: ids start at 1, 0 means no link. `intern` reuses the most
recent identical `(params, uri)` entry; at `LINKS_MAX = 65536` entries
new links get id 0 (not linked). The table only grows (RIS clears it).

## Printing

`print(c)`:

1. DEC special graphics maps `` ` `` and `_`..`~` to line drawing and
   symbols (`q` `─`, `x` `│`, `l` `┌`, `k` `┐`, `m` `└`, `j` `┘`, `n`
   `┼`, `t` `├`, `u` `┤`, `v` `┴`, `w` `┬`, `` ` `` `◆`, `a` `▒`, `f`
   `°`, `g` `±`, `y` `≤`, `z` `≥`, `{` `π`, `|` `≠`, `}` `£`, `~` `·`,
   `_` space, `o` `p` `r` `s` scan lines, `b`..`e` `h` `i` control
   pictures); other characters unchanged.
2. Width: 1 for ASCII, else `unicode-width`, unknown as 0.
3. Width 0: combine (below), done.
4. Width greater than `cols` (a wide glyph on a 1-column screen):
   dropped; still the REP character.
5. Pending wrap: col 0, index.
6. Wide glyph on the last column: with autowrap, the last column gets
   the erase fill and the glyph wraps whole; without, it is drawn at
   `cols - 2`.
7. IRM: insert `w` fill cells first.
8. `Grid::put(Cell::glyph(c, w, pen))`; advance by `w`; at or past the
   last column the cursor stays on it and `pending_wrap := autowrap`.

Without autowrap, an ASCII run longer than the room left piles onto the
last column: only its last byte shows.

Combining: a zero-width character is appended to the text of the cell at
`last_pos` (the glyph just printed, also under a pending wrap) if that
cell is not a spacer and the text stays within `CELL_TEXT_MAX = 32`
bytes; otherwise dropped. Nothing happens if `last_pos` was forgotten.

REP repeats `last_char`, the last character printed (after charset
mapping), which controls and sequences do not forget.

## Saved cursor

Two slots, one per screen (`saved[alt_screen]`). DECSC, SCOSC, `?1048h`
and `?1049h` store col, row, pending wrap, pen (link included), DECOM,
G0, G1 and SO. Restore clamps to the screen, re-applies them, clamps the
row into the margins under DECOM, and keeps pending wrap only if
autowrap is on and the column is the last. An unused slot restores the
defaults (home, default pen).

## Limits and constants

| Constant | Value | Meaning |
|---|---|---|
| `OSC_MAX` | 4096 | OSC payload bytes kept |
| `LINKS_MAX` | 65536 | hyperlink table size |
| `EVENTS_MAX` | 1024 | event queue; half dropped when full |
| `CELL_TEXT_MAX` | 32 | bytes of a cell's text after combining |
| CSI parameters | 32 | `Params::vals` |
| CSI intermediates | 2 | more: sequence ignored |
| title | 1024 bytes | truncation |
| REP count | `cols * rows` | upper bound |

## Tests

- `rust/ptyrc-vt/tests/vt.rs`: behaviour feature by feature (wrap,
  margins, SU/SD/IL/DL, erase, SGR forms and round trip, alt screen,
  origin, charsets, tabs, wide and combining, UTF-8, `in_ground`, title,
  links, modes, REP and unknown sequences, CAN, resize, RIS, clone).
- `rust/ptyrc-vt/tests/replay.rs`: recorded output of vim, less and tmux
  at 60x16 (`tests/fixtures/*.raw`), compared with what tmux showed
  (`*.txt`); also fed in chunks of 1, 7, 64, 1000 bytes with a repair
  between chunks.
- `rust/ptyrc-vt/tests/throughput.rs`: `#[ignore]` benchmarks;
  `cargo test --release -p ptyrc-vt --test throughput -- --ignored --nocapture`.
- Unit tests in `width.rs`, `palette.rs`, `grid.rs`, `sgr.rs`.
- All: `cargo test -p ptyrc-vt` (see [[build-test-lint]]).

## Divergences

- `plan/design.md` documents `same_state` as comparing cursor, pen and
  modes; the code also compares the scroll margins.

## See also

- [[vt-grid]] — cells, styles, grid operations, width, palette
- [[rendering-repair]] — how two `Vt` and `repair` keep sprites on the host
- [[screen-pipeline]] — the server engine that feeds the emulators
- [[frames]] — consumers of `VtEvent` and the app grid
- [[input-keys-mouse]] — uses the tracked input modes
