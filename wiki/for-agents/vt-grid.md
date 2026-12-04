# VT grid, cells, width and palette

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

The cell grid is the screen model shared by the emulator, the frames and
the compositor: one `Grid` type, one `Cell` type, one notion of width and
of wide-glyph integrity. This page covers `grid.rs` (cells, styles,
rectangles, grid operations), `width.rs` (glyph widths, untrusted text),
`palette.rs` (RGB colours) and the SGR encoding of a `Style`.

Sources: `rust/ptyrc-vt/src/grid.rs`, `rust/ptyrc-vt/src/width.rs`,
`rust/ptyrc-vt/src/palette.rs`, `rust/ptyrc-vt/src/sgr.rs`,
`rust/ptyrc-vt/src/vt.rs`, `plan/design.md` ("ptyrc-vt").

## Colour

```rust
pub enum Color { Default, Indexed(u8), Rgb(u8, u8, u8) }   // Copy, Hash, Default = Default
```

`Default` is the terminal's default colour for that slot.
`Indexed(0..=15)` are the ANSI and bright
colours, `16..=255` the xterm cube and greys. The emulator never turns
one form into another; conversion to RGB is `palette::rgb`.

## Style and attributes

```rust
pub struct Attrs(pub u16);                          // bit set
pub struct Style { pub fg: Color, pub bg: Color, pub ul: Color,
                   pub attrs: Attrs, pub link: u32 }  // Copy, Hash, Default
```

| Constant | Bit | SGR on |
|---|---|---|
| `BOLD` | 0 | 1 |
| `DIM` | 1 | 2 |
| `ITALIC` | 2 | 3 |
| `UNDERLINE` | 3 | 4 |
| `BLINK` | 4 | 5, 6 |
| `INVERSE` | 5 | 7 |
| `HIDDEN` | 6 | 8 |
| `STRIKE` | 7 | 9 |
| `OVERLINE` | 8 | 53 |
| `UL_DOUBLE` | 9 | 4:2, 21 |
| `UL_CURLY` | 10 | 4:3 |
| `UL_DOTTED` | 11 | 4:4 |
| `UL_DASHED` | 12 | 4:5 |
| `UL_SHAPES` | 9-12 | mask of the four shapes |

Invariant: at most one `UL_*` shape, and only with `UNDERLINE` set. A
single underline is `UNDERLINE` alone.

`Attrs::contains(bits)` (all of `bits`), `insert(bits)`, `remove(bits)`.

`Style::ul`: underline colour (SGR 58/59). `Style::link`: hyperlink id in
the link table of the owning `Vt` (`Vt::link`), 0 for none. A link id is
meaningful only with its `Vt`; cells moved between emulators must carry
ids of the target (`Vt::set_grid` requires it).

The parsing of SGR into a `Style` is on [[vt-emulator#SGR]].

### SGR encoding

`pub fn write_sgr(out: &mut Vec<u8>, style: &Style)`: the sequence that
sets `style` from any state, hyperlink excluded:

`CSI 0` then `;1` `;2` `;3` `;5` `;7` `;8` `;9` `;53` for the set
attributes, then the underline (`;4`, `;4:2`, `;4:3`, `;4:4`, `;4:5`),
then fg and bg, then the underline colour, then `m`.

| Colour | fg | bg | ul |
|---|---|---|---|
| `Default` | omitted | omitted | omitted |
| `Indexed(0..8)` | `30+n` | `40+n` | `58:5:n` |
| `Indexed(8..16)` | `90+n-8` | `100+n-8` | `58:5:n` |
| `Indexed(16..)` | `38;5;n` | `48;5;n` | `58:5:n` |
| `Rgb(r,g,b)` | `38;2;r;g;b` | `48;2;r;g;b` | `58:2::r:g:b` |

The underline colour is written in colon form only, so a host that does
not know it ignores it whole.

Crate-private `write_sgr_from(out, from, to)` (used by
[[rendering-repair]]): when `attrs` and `ul` are equal, only the changed
colours (`39`/`49` for `Default`, otherwise as above), e.g.
`CSI 38;5;46 m`; otherwise `write_sgr(to)`. Numbers are written without
a formatter (`push_num`, a 256-entry decimal table) for speed.

## Cell

```rust
pub struct Cell { pub text: SmolStr, pub width: u8, pub style: Style }  // Clone, Eq, Hash
```

- `width == 1`: a narrow glyph.
- `width == 2`: the head of a wide glyph; the cell to its right is its
  spacer.
- `width == 0`: a spacer, empty `text`, same style as its head.
- `text`: one base character followed by zero-width characters
  (combining marks, joiners, variation selectors), at most 32 bytes when
  built by the emulator. `" "` for a blank. Text is untrusted: it may
  hold anything when a cell is built directly; the painter sanitises it
  ([[rendering-repair#Glyph safety]]).

Constructors:

| Function | Result |
|---|---|
| `Cell::default()` | `Cell::blank(Style::default())` |
| `Cell::blank(style)` | `" "`, width 1 |
| `Cell::narrow(text, style)` | `text`, width 1 |
| `Cell::wide(text, style)` | `text`, width 2 (head only; `Grid::put` adds the spacer) |
| `Cell::glyph(c, width, style)` | `c` alone; for `c < U+3000` the text is a slice of a static UTF-8 table (`GLYPHS`), cheaper than an inline string |
| `Cell::spacer(style)` | `""`, width 0 |

Foreground and background, the one notion shared by frames, heatmap and
layers ([[frames]], [[heatmap]], [[layers-compose]]):

| Method | Definition |
|---|---|
| `is_blank()` | `text == " "`, or width 1 with empty text. A spacer (width 0) is not blank. |
| `is_empty()` | blank, `bg == Default`, not `INVERSE`: nothing visible |
| `has_ink()` | foreground. Blank: true iff `UNDERLINE`, `STRIKE` or `OVERLINE`. Otherwise: true unless `HIDDEN`. A spacer has ink (unless hidden). |
| `backdrop()` | background colour: `fg` when `INVERSE`, else `bg` |
| `looks_like(other)` | same on screen: both without ink and equal backdrops; or both with ink and `==`; never one with and one without |

`looks_like` makes a clear of a clean area, or a blank redrawn with
another pen, a non-change.

## Rect

```rust
pub struct Rect { pub x: u16, pub y: u16, pub w: u16, pub h: u16 }  // Copy, Hash, Default
```

`new`, `right()` (`x + w`), `bottom()` (`y + h`), `is_empty()` (`w == 0
|| h == 0`), `contains(col, row)` (half-open), `intersect(other)`
(`Rect::default()` when disjoint), `intersects(other)`. No overflow
check on `right`/`bottom`. [[core-types]] has the core's own geometry.

## Grid

`cols x rows` cells. Rows are stored through an indirection table
(`lines: Vec<u16>`, storage row of each screen row), so a vertical scroll
rotates indices and moves no cell.

```rust
impl Grid {
    pub fn new(cols: u16, rows: u16) -> Grid;            // default cells
    pub fn from_lines(cols: u16, lines: &[&str]) -> Grid; // tests, tools
    pub fn cols(&self) -> u16;
    pub fn rows(&self) -> u16;
    pub fn rect(&self) -> Rect;                          // (0, 0, cols, rows)
    pub fn cell(&self, col: u16, row: u16) -> &Cell;
    pub fn cell_mut(&mut self, col: u16, row: u16) -> &mut Cell;
    pub fn row(&self, row: u16) -> &[Cell];
    pub fn row_mut(&mut self, row: u16) -> &mut [Cell];
    pub fn row_stamp(&self, row: u16) -> (u64, u64);
    pub fn put(&mut self, col: u16, row: u16, cell: Cell) -> bool;
    pub fn put_ascii(&mut self, col: u16, row: u16, bytes: &[u8], style: Style);
    pub fn clear_row(&mut self, row: u16, fill: &Cell);
    pub fn erase(&mut self, row: u16, c0: u16, c1: u16, fill: &Cell);
    pub fn scroll_up(&mut self, top: u16, bottom: u16, n: u16, fill: &Cell);
    pub fn scroll_down(&mut self, top: u16, bottom: u16, n: u16, fill: &Cell);
    pub fn insert_cells(&mut self, col: u16, row: u16, n: u16, fill: &Cell);
    pub fn delete_cells(&mut self, col: u16, row: u16, n: u16, fill: &Cell);
    pub fn row_text(&self, row: u16) -> String;
    pub fn text(&self) -> Vec<String>;
    pub fn resize(&mut self, cols: u16, rows: u16);
}
```

Traits: `Debug`, `Clone` (new identity), `PartialEq`/`Eq` (same size and
same cells row by row; identities and stamps ignored).

### Accessors

- `cell`, `row`, `cell_mut`, `row_mut`: coordinates must be in range.
  Only a `debug_assert!` checks the column: in release, a column past
  the edge silently reads the next storage row. Use `rect().contains`
  first when unsure.
- `cell_mut`, `row_mut`: raw access; the caller keeps wide pairs
  consistent. They count as a write to the row (stamp changes).
- `from_lines`: one narrow default-style cell per `char`, cut at `cols`;
  `rows = lines.len()`. Wide characters are not given width 2.

### Writing glyphs

`put(col, row, cell)` is the writer of glyphs for the emulator and the
compositor alike, so both agree on what a partial overwrite leaves:

- Refused (`false`): out of range, a spacer (`width == 0`), or a wide
  cell on the last column.
- A glyph that cuts a wide pair orphans the other half: writing over a
  spacer blanks its head, writing over a head blanks its spacer; the
  blank keeps that half's style.
- A wide cell writes its head at `col` and `Cell::spacer(style)` at
  `col + 1`, orphaning whatever pairs both cells belonged to.

`put_ascii(col, row, bytes, style)`: printable ASCII run as narrow cells;
same result as `put` per byte; no-op if empty or if the run does not fit
in the row. Edge pairs are orphaned.

### Erasing and shifting

`fill` is the cell written into freed space; the emulator passes a blank
with only the pen background ([[vt-emulator#CSI sequences|erase fill]]).
A `fill` equal to a default-text blank is built in place, other fills are
cloned.

- `clear_row(row, fill)`: whole row.
- `erase(row, c0, c1, fill)`: columns `c0..c1` (`c1` clamped to
  `cols`), edge pairs orphaned.
- `scroll_up(top, bottom, n, fill)` / `scroll_down(...)`: rotate rows
  `top..bottom` (`bottom` clamped, `n` clamped to the height); freed rows
  cleared with `fill`. Every row of the range is stamped.
- `insert_cells(col, row, n, fill)`: tail shifts right, `n` cells of
  `fill` at `col`; a spacer at `col` is first orphaned and replaced; a
  wide head pushed onto the last column becomes a blank.
- `delete_cells(col, row, n, fill)`: tail shifts left, `fill` enters at
  the right edge; a spacer left at `col` becomes a blank.

### Text

- `row_text(row)`: texts of non-spacer cells concatenated, trailing
  blanks kept (combining marks included).
- `text()`: one string per row, trailing spaces trimmed.

### Resize

`Grid::resize(cols, rows)`: a new grid, top-left kept, cropped or padded
with default cells, no reflow. A wide head left on the new last column
becomes a blank. The grid gets a new identity. The emulator-level resize
(rows leaving by the top, cursor) is [[vt-emulator#Resize]].

### Row stamps

`row_stamp(row) -> (epoch, tick)`: identity of a row's content. Equal
values, from this grid or another, mean the same cells. Every write to
the row changes it, whether or not the cells differ afterwards; rows not
written keep theirs.

- `epoch`: unique per grid in the process (global atomic counter).
  `new`, `clone` and `resize` take a fresh one, so stamps of a clone
  never equal the original's.
- `tick`: per-grid counter bumped on each write; the row records it.

Writes that stamp: `cell_mut`, `row_mut`, `put`, `put_ascii`,
`clear_row`, `erase`, `insert_cells`, `delete_cells`, and every row of a
`scroll_up`/`scroll_down` range. Consumers use stamps to skip unchanged
rows (the composer, `ptyrc-core/src/scene/compose.rs`, and
`ptyrc-core/src/frames/screen.rs`; see [[layers-compose]],
[[frames-dynamic]]).

## Width

`width.rs`, re-exported at the crate root.

| Function | Semantics |
|---|---|
| `char_width(c) -> usize` | ASCII: 1, 0 for ASCII controls. Else `unicode-width` 0.2 `UnicodeWidthChar::width`, `None` as 0. 0 means combining (joins the previous glyph) or control. |
| `str_width(s)` | sum of `char_width` |
| `is_hidden(c)` | characters with no glyph whose effect or width terminals disagree on (list below) |
| `drawn(c) -> Option<char>` | untrusted text entering a cell: a control (C0, DEL, C1) is `Some(' ')`, a hidden character is `None`, anything else itself |
| `glyphs_only(s) -> Cow<str>` | `s` filtered through `drawn`; borrowed when unchanged |

`is_hidden` set: U+00AD, U+0600-0605, U+061C, U+06DD, U+070F,
U+0890-0891, U+08E2, U+180E, U+200B-200F, U+2028-202E, U+2060-2064,
U+2066-206F, U+FE0E-FE0F (VS15, VS16), U+FEFF, U+FFF9-FFFB, U+110BD,
U+110CD, U+13430-1343F, U+1BCA0-1BCA3, U+1D173-1D17A, U+E0001,
U+E0020-E007F. That is the format characters (Cf: bidi controls,
joiners, zero-width space, word joiner, invisible operators, BOM, soft
hyphen, tags, prepended marks), line and paragraph separators, and VS15
and VS16. Other variation selectors (e.g. U+FE00) are not hidden.

Rules:

- The emulator uses the same width as `char_width` for printing (ASCII
  1, otherwise `unicode-width`). It does not apply `drawn`: an app's
  hidden characters of width 0 combine into the previous cell.
- Client text (canvas, widget lay-out, menu) goes through `drawn` /
  `glyphs_only` before entering a cell; widths are counted after. See
  [[widgets]], [[sdk-deck-canvas-sight]].
- Wide glyph placement rules are in [[vt-emulator#Printing]] and
  [[vt-grid#Writing glyphs|Writing glyphs]].

## Palette

`palette.rs`; only `Rgb` is re-exported, the functions are reached as
`ptyrc_vt::palette::*`.

```rust
pub type Rgb = [u8; 3];
pub fn xterm(n: u8) -> Rgb;
pub fn rgb(color: Color, default: Rgb) -> Rgb;
pub fn mix(under: Rgb, over: Rgb, alpha: f32) -> Rgb;
pub fn parse_color_spec(spec: &[u8]) -> Option<Rgb>;
```

- `xterm(n)`: 0-15 the xterm defaults (`BASE`: 0 `000000`, 1 `cd0000`,
  2 `00cd00`, 3 `cdcd00`, 4 `0000ee`, 5 `cd00cd`, 6 `00cdcd`, 7
  `e5e5e5`, 8 `7f7f7f`, 9 `ff0000`, 10 `00ff00`, 11 `ffff00`, 12
  `5c5cff`, 13 `ff00ff`, 14 `00ffff`, 15 `ffffff`); 16-231 the 6x6x6
  cube with steps `0, 95, 135, 175, 215, 255` (index `16 + 36r + 6g +
  b`); 232-255 greys `8 + 10 (n - 232)`. The host's actual palette is
  not queried; only its default fg/bg are ([[pty-host-io]]).
- `rgb(color, default)`: `Default` maps to `default` (the caller passes
  the host fg or bg), `Indexed` through `xterm`, `Rgb` as is.
- `mix(under, over, alpha)`: per channel `round(u + (o - u) * alpha)`,
  linear on sRGB values; `alpha` clamped to `0..=1`, NaN taken as 1.
  Used for `alpha` blending in [[scene]] and [[layers-compose]].
- `parse_color_spec`: the colour of an OSC 10/11 reply or of a user
  option. `rgb:R/G/B` with 1 to 4 hex digits per channel, scaled to 8
  bits with rounding (`f` → 255, `8` → 136, `80` → 128, `8080` → 128);
  `rgba:R/G/B/A`, alpha dropped; `#RRGGBB`. Anything else (`red`, two
  channels, 5 digits, a fourth channel after `rgb:` ... ) is `None`.
  Note: a fourth part is accepted after `rgb:` as well as `rgba:` (the
  check is only "at most one part after three").

Users: `ptyrc-server/src/hostcolors.rs`, `record.rs`;
`ptyrc-core/src/scene/mod.rs`, `scene/compose.rs`.

## Tests

Unit tests in `grid.rs` (glyph table, wide-pair cuts, ink and backdrop,
stamps per write, clone stamps, text trim), `width.rs` (widths,
`glyphs_only`), `palette.rs` (table, mix, specs), `sgr.rs` (every colour
pair written by `write_sgr_from` and read back). `cargo test -p
ptyrc-vt`.

## See also

- [[vt-emulator]] — the parser that writes into the grid
- [[rendering-repair]] — the painter that reads it back out to a host
- [[core-types]] — geometry and colours of `ptyrc-core` built on these
- [[layers-compose]] — composition of sprite cells over the app grid
- [[glossary]] — grid, cell, ink, backdrop
