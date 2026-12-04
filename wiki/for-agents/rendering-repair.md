# Rendering: pass-through and repair

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

The core idea of ptyrc2's output path. The app's bytes go to the host
terminal unmodified; the driver never re-renders the screen. When sprites
are drawn, the driver models what the host shows, computes what it
should show (app grid plus sprites), and appends a minimal byte sequence,
the repair, that paints only the differing cells and leaves the host
terminal in exactly the state the app left it in. With no sprite the
driver writes nothing of its own.

Sources: `rust/ptyrc-vt/src/repair.rs`, `rust/ptyrc-vt/src/sgr.rs`,
`rust/ptyrc-vt/tests/repair.rs`, `rust/ptyrc-vt/tests/replay.rs`,
`rust/ptyrc-server/src/screen.rs`, `plan/design.md` ("Rendering:
pass-through and repair", "ptyrc-vt").

## The model

Two [[vt-emulator|`Vt`]] in the server's `ScreenEngine`
(`ptyrc-server/src/screen.rs`):

- `app`: fed with the app's bytes only. What the app means to show.
- `host`: fed with every byte written to the host, the app's and the
  driver's. What the host shows.

Plus `base`: the app grid at the end of the last cycle.

Invariant at every injection point:

- `host.same_state(&app)`: same cursor (position, visibility, pending
  wrap), pen (hyperlink included), modes, margins.
- `host.grid() == desired`, where `desired` is the composition of the app
  grid and the sprites ([[scene]], [[layers-compose]]).

The app keeps writing as if it were alone: its relative cursor moves,
its pen, its REP and combining marks still act on the host as on its own
model, because the repair restores all of them.

While no sprite is up the host model is not fed at all (`host_stale`);
`fresh_host()` clones `app` into `host` when the first sprite comes.
`ScreenEngine::host()` returns `app` while stale.

## What passes through, what is tracked

| Concern | Handling |
|---|---|
| App bytes | written to the host verbatim, in bursts (no filtering, no re-encoding) |
| App state (cursor, pen, modes, charsets, margins, links, title) | tracked in `app`; never altered on the host by the driver except transiently inside a repair |
| Sprite cells | composed into `desired`; written only by `repair` |
| Host cells | tracked in `host`; compared with `desired` |
| Input modes (mouse, paste, keys) | tracked in `app.modes()`, used by the input side ([[input-keys-mouse]]) |
| Host scrollback | never receives sprite cells (rows leaving are unpainted first) |
| Host palette | not modelled; only default fg/bg are known ([[pty-host-io]]) |

## `repair`

```rust
pub fn repair(host: &mut Vt, desired: &Grid, out: &mut Vec<u8>);
```

Append to `out` the bytes that make `host.grid()` equal `desired`, and
feed them to `host`. Afterwards `host` has the cursor, pen, hyperlink,
charset, insert and origin modes it had on entry.

Emits nothing when: sizes differ, `host` is not `in_ground()` (never
inject inside an escape, control string or UTF-8 sequence), or the grids
are already equal. A second call with the same `desired` emits nothing
(idempotent).

It does not use DECSC/DECRC (`ESC 7`/`ESC 8`): there is one slot and the
app may own it.

### Byte layout

```
[CSI ?2026h]          unless the host is already in a synchronized update
[CSI ?6l]             if DECOM is on
[CSI 4l]              if IRM is on
[SI]                  if G1 is invoked
[ESC ( B]             if G0 is DEC special graphics
  cell paints ...     moves, OSC 8, SGR, glyphs, ECH/EL
[CSI ?6h]             if DECOM was on
reprint or CUP        cursor restore (see below)
[OSC 8 / SGR]         back to the entry pen and link
[ESC ( 0]             if G0 was DEC special graphics
[SO]                  if G1 was invoked
[CSI 4h]              if IRM was on
[CSI ?2026l]          if opened above
```

G1 is never touched. Restoration order is chosen so no step undoes an
earlier one.

### Painting cells

Rows equal in `host` and `desired` are skipped. Within a row, the walk
goes cell by cell in `desired`, stepping by the cell width; a cell is
painted when the slice `col..col+width` differs.

- Cursor moves (`Painter::goto`): nothing if already there; `CSI C` for
  one column right; `CSI n C` further right on the same row; `CSI n G`
  backwards on the same row; `CSI row;col H` otherwise. The painter
  tracks the host cursor; it starts unknown if DECOM is on or a wrap is
  pending, and becomes unknown after a glyph ending on the last column.
- Style (`Painter::style`): OSC 8 when the link id changes (built from
  `host.link(id)`; a link whose params or URI hold a control character
  is emitted as a close, `ESC ]8;; ESC \`); SGR when anything else
  changes, by `write_sgr_from` ([[vt-grid#SGR encoding]]): colours alone
  when only colours differ, a full `CSI 0;...m` otherwise.
- Glyph: the sanitised text of the cell ([[rendering-repair#Glyph safety|below]]).
- Spacer differing alone: its head is repainted; a spacer without a head
  in `desired` is painted as a blank of its style.
- Default blanks under a non-default pen: when the current pen has
  default background and is not inverse, a run of `Cell::default()`
  cells is erased rather than printed, avoiding a pen reset and set: `CSI
  K` if the run reaches the end of the row, else `CSI n X` up to the last
  cell of the run that differs. The erase fill is the pen background,
  default here, as on a host without BCE.

### Restoring the cursor

The repair moves the cursor; restoring it exactly includes pending wrap,
which no cursor sequence can set. The method:

1. If `last_pos` (the cell of the glyph the app printed last, still
   known) is on the cursor row and the cursor sits right after it (or,
   for a glyph ending on the last column, on the last column with
   `pending_wrap == autowrap`): `CUP` to that cell and print its
   `desired` glyph again with its style. This restores position, pending
   wrap, `last_pos` and the REP character, so a following REP or late
   combining mark from the app refers to the same glyph as on the app
   model.
2. Else, with a pending wrap: reprint the last-column glyph of the cursor
   row (its head if the last cell is a spacer).
3. Else `CUP` to the cursor if the painter is not already there.

`CUP` rows are origin-relative (`row - top`) when DECOM was on.

### Feeding the host model

The output is fed to `host`, except colours-only SGR changes: those are
applied directly (`Vt::sgr_colours`), not parsed. This is an
optimisation for frames where every cell has its own colour; `tests/
repair.rs` checks that the result equals feeding all bytes to a clone.

### Glyph safety

Cell text is untrusted (sprites, widgets). `glyph(cell)` prints:

- printable ASCII of width 1 as is;
- otherwise the text only if its first character is neither control nor
  hidden, has the cell's width, the text is at most 32 bytes, and every
  following character is a zero-width non-control or a hidden one;
  hidden characters ([[vt-grid#Width|`is_hidden`]]) are then removed;
- otherwise one space, or two for a wide cell.

The painter's own sequences are CSI, `ESC ( B`/`ESC ( 0`, SI/SO and the
app's OSC 8 links. No other control character can leave a repair,
whatever a cell holds (`repair_prints_glyphs_only`). Upstream, text from
clients already passes `drawn`/`glyphs_only`;
`ptyrc-server/src/glyph_tests.rs` is the server-side regression suite.

Pitfall: a cell holding a hidden character in `desired` that differs
from the host is printed without it, so the host cell never equals it
and every repair repaints it. Scene input is cleaned by `drawn`, so this
only arises from cells built directly.

## `render_ansi`

```rust
pub fn render_ansi(grid: &Grid, links: Option<&Vt>) -> Vec<String>;
```

Each row as a string: sanitised glyphs, spacers skipped, a full
`write_sgr` whenever the style (link excluded) changes, OSC 8 when
`links` is given and the link changes (closed at the end of the row),
`CSI 0m` at the end if the pen is not default. Used by `rpc.rs`:
`screen.text` with `ansi` (links of `app`) and `debug.dump`
(`host_ansi`, `desired_ansi`, `same_state`); see [[rpc-methods]].

## The burst cycle (server side)

Detailed in [[screen-pipeline]] and [[driver-loop]]; summary of
`ScreenEngine::on_burst` and `paint`:

1. `sprites` = painted, or a non-empty scene, or a modal. Without
   sprites: mark `host_stale`, feed `app`, write the burst, go to step 6.
2. Feed `app`, take its events.
3. If the host is in ground and the app too, and no synchronized update
   is open on the host: inject `CSI ?2026h`.
4. If sprites are painted and the burst sends rows to the host
   scrollback (`VtEvent::Scroll { scrollback: true }`): unpaint before
   the burst goes out. `leaving()` returns the row count when the only
   events are upward scrollback scrolls (plus Title, Bell) totalling
   fewer than `rows`: those top rows are repaired to `base`, the rest
   keep their sprites and scroll with them. Any other event (region
   scroll, IL/DL, clear, alt screen) returns `None`: `repair(host, base)`
   unpaints everything. Sprites never enter the scrollback.
5. Write the burst and feed it to `host`. If the burst ends with
   `CSI ?2026l` closing the app's own update, that tail is held back so
   the repair lands inside the app's update.
6. `paint`: tick widgets and scene, compose `desired` (app grid + scene;
   a modal or a veil override it), and if `app.in_ground()` and sizes
   match, `repair(host, desired)`. Otherwise wait for the next burst.
   `paint` is skipped when nothing changed (`unpainted`, scene dirty,
   stale host).
7. Emit the held tail; `close_sync` injects `CSI ?2026l` if the driver
   opened the update and the app holds none.
8. `base` updated from the app grid (changed rows only).

A timer tick runs steps 6 and 7 alone. Resize: both models are cropped
or padded alike (`Vt::resize`), `base` reset, and the host repaired from
there. Exit: CAN if the host is mid-sequence, `repair(host, app.grid())`
to unpaint, and `CSI ?2026l` if any update is left open.

## Time

Neither `repair` nor `Vt` reads a clock: `ptyrc-vt` has none. All timing
(coalescing, ticks, animation) is in the server and passed in as `now:
Duration` arguments to `ptyrc-core` ([[driver-loop]]).

## Tests

`rust/ptyrc-vt/tests/repair.rs`:

- `repair_property`: 300 seeds, sizes from 1x1 to 80x24, 150 steps of
  random valid sequences (cut at random points, fed whole and byte by
  byte) and random desired grids (app grid + random sprite cells,
  styles, links). After each repair: `host.grid() == desired`,
  `host.same_state(&app)`, host in ground, the effect equals feeding
  the bytes to a clone, and a second repair is empty.
- `repair_is_silent_when_equal`, `repair_restores_pending_wrap`,
  `repair_unpaints` (no `ESC 7`/`ESC 8`; wrapped in 2026),
  `repair_inside_app_sync_update` (no 2026 of its own),
  `repair_then_rep_and_combining`, `colour_changes_alone_are_sent_alone`,
  `blanks_under_a_coloured_pen_are_erased` (exact byte output),
  `repair_prints_glyphs_only`.

`rust/ptyrc-vt/tests/replay.rs`: real vim/less/tmux recordings in chunks
with a sprite repaired between chunks; the host must end equal to the
app. `throughput.rs` `repaint` (ignored): cost of a colour-per-cell
repair. Server-level: `ptyrc-server/src/screen_tests.rs` asserts
`host().same_state(&app)` through bursts.

## Limits and pitfalls

- A host that reflows its main screen on resize is out of reach of both
  models until the app redraws.
- A REP following a repair repeats the app's character only if the
  reprint path applied (step 1 above); when the app's last glyph
  position was forgotten (a control in between), REP repeats the last
  glyph the painter printed.
- Injection waits for `app.in_ground()`: a burst ending inside a
  sequence delays the repair to the next burst.
- `Vt::set_grid` and copying cells between emulators require link ids of
  the target `Vt`.

## See also

- [[vt-emulator]] — the `Vt` both models are
- [[vt-grid]] — cells, styles and SGR encoding the painter emits
- [[screen-pipeline]] — the server engine running the cycle
- [[driver-loop]] — bursts, coalescing, ticks
- [[layers-compose]] — how `desired` is built
- [[hotkey-focus-grab]] — veil and modal overlays painted the same way
