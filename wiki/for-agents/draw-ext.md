# Draw extensions

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

Rust crates that extend what an app can draw: sprite-producing
functions (`draw.ext`), native effects run by the scene every frame,
and border presets for widgets. Six are shipped: `shapes`, `bigtext`,
`sand`, `rain`, `snow`, `borders`. They run in the driver and in the
headless box; an app reaches them by name over the protocol.

Sources: `rust/ptyrc-core/src/plugin.rs`, `rust/ptyrc-cli/src/plugins.rs`,
`rust/ptyrc-box/src/headless.rs` (`draw_ext()`, `draw_ext_call`),
`plugins/draw-ext/{shapes,bigtext,borders,rain,sand,snow}/src/lib.rs`,
`plugins/draw-ext/{rain,sand,snow}/src/tests.rs`,
`sdk/template/PROTOCOL.md`, `plan/design.md` ("Plugins", "draw.update").

## The contract

`ptyrc_core::plugin::DrawExt` ([[plugin-api]]):

| method | returns | default |
|---|---|---|
| `name()` | `&'static str` | — |
| `functions()` | `Vec<FnDoc {name, params, doc}>`; `params` a one-line sketch | — |
| `draw(function, params: &Value)` | `Result<SpriteSpec, String>` | — |
| `effects()` | `Vec<(&'static str, EffectFactory)>` registered in the scene by name | `vec![]` |
| `borders()` | `Vec<(&'static str, BorderSpec)>` registered as widget border presets | `vec![]` |

An effect implements `ptyrc_core::scene::Effect` ([[effects]]):
`render(t, &mut Canvas) -> bool` (false: the effect ends), `period()`,
`looks() -> Looks` (all three shipped effects return `Looks::Heat`:
they receive the text and the heat map, [[heatmap]]), `look(&Under)`,
`shift(from, to, dy)` (rows moved by a splice or island merge),
`tune(&Value)`.

Registration: `rust/ptyrc-cli/src/plugins.rs::draw_ext()` and
`rust/ptyrc-box/src/headless.rs::draw_ext()`, both in the order
`Shapes, BigText, SandExt, RainExt, SnowExt, Borders`. Crates are
`ptyrc-draw-<name>`. Built-in effects of the core (`confetti`,
`sparkle`) are not plugins.

## Protocol surface

See [[rpc-methods]] and [[host-functions]].

- `draw.exts` → `{"exts": [{"name", "functions"}], "effects": [name]}`.
- `draw.ext {name, function, params, ...sprite members}`: calls
  `DrawExt::draw`; the resulting `SpriteSpec` (nulls dropped) is merged
  with the other members (frame, anchor, layer...) and sent as
  `draw.put`. With `id`: only `content`, `frames`, `loop`, `effect` of
  the spec are kept and sent as `draw.update` of that sprite. Errors
  are `bad-params` carrying the extension's message (`no draw extension
  NAME`, `no function F`, parameter messages).
- An effect is a sprite `{"effect": {"name", "params"}, "size": [w,h]}`
  ([[scene-spec]]). `draw.update {id, effect: {name, params}}` with the
  running effect's name calls `tune`: refused params give `bad-params`
  and change nothing.
- Driver-owned effect params (PROTOCOL.md): `"pointer": true` — the
  driver tunes `hover` with the canvas cell under the host pointer (or
  null); `"bomb": true` — on release of a press on its canvas, the
  driver tunes `bomb` (`[x,y,ms]`, or `[x,y,ms,dx,dy]` if released
  elsewhere); the press is taken with `clicks-grab`.
- Every effect deserialises with `deny_unknown_fields`: an unknown
  parameter or a wrong type is refused. Function extensions check
  types explicitly.

## shapes (`ptyrc-draw-shapes`)

Curves in braille (a cell is 2x4 dots; dots square on a usual font).
Sizes in cells. Common optional style keys copied into the sprite:
`fg`, `bg`, `bold`, `dim`. `fill`: bool, default false.

| function | params (defaults) | result |
|---|---|---|
| `line` | `x1,y1,x2,y2` (0), each 0..499 | Bresenham on dots from `(x1*2, y1*4+1)` to `(x2*2+1, y2*4+2)`; canvas `(max x + 1) x (max y + 1)` cells |
| `rect` | `w` 4, `h` 3 (1..500, at least 2), `border` `light`\|`heavy`\|`double`\|`round` (`light`), `fill` | box-drawing frame; fill uses `█` |
| `circle` | `r` 3 (1..500) | ellipse inscribed in `4r x 2r` cells |
| `ellipse` | `w` 8, `h` 3 (1..500) | ellipse inscribed in `w x h` cells |

Ellipse outline: dots with `d <= 1` and `d >= (1 - 1.6/min(rx,ry))^2`
(about one dot thick); filled: `d <= 1`. Errors: `KEY: an integer, not
V`, `KEY: 1 to 500`, `coordinates: 0 to 499`, `w, h: at least 2`,
`border: NAME`, `fill: true or false, not V`.

## bigtext (`ptyrc-draw-bigtext`)

- Function `text`: `text` (required, one line, 1..64 chars), `scale`
  1..4 (default 1), style `fg`, `bg`, `bold`, `dim`.
- Font: 3x5 pixels, `A-Z` (case-folded), `0-9`, `: . , - + ! ? / '`
  and space; any other char is a full 3x5 block. One blank pixel column
  between glyphs.
- `scale` 1: half blocks (`▀ ▄ █`), two pixel rows per cell: 3 rows,
  4 columns per glyph including the gap. `scale` n >= 2: full blocks,
  each pixel `2(n-1)` columns by `n-1` rows.
- `pub fn render(text, scale) -> Vec<String>` is public; no other crate
  calls it.

## borders (`ptyrc-draw-borders`)

No function (`draw` always errs). `borders()` returns `presets()`:

| name | corners | edges (top, bottom, left, right) | colour | title style |
|---|---|---|---|---|
| `painting` | `╔╗╚╝` | `═╤`, `═╧`, `║╟`, `║╢` | fg 178 (gold) | italic |
| `baroque` | `╬╬╬╬` | `═╦`, `═╩`, `║╠`, `║╣` | fg 137 (bronze) | italic |
| `mat` | `▛▜▙▟` | `▀`, `▄`, `▌`, `▐` | fg 250 | fg 236 on bg 250 |
| `sketch` | `╭╮╰╯` | `┄`, `┄`, `┆`, `┆` | dim | italic |

Edge strings repeat along the edge (two-char strings give ticks). `chase`
is `None`. The border model is in [[widget-borders-layout]];
`widget.borders` lists every preset.

## rain (`ptyrc-draw-rain`)

Effect `rain`; no function (`draw` errs: `use the effect rain`).
Drops fall behind the text and splash on the top of lines, on the
cursor and on the floor.

Params (`Params`, defaults): `rate` 20.0 (drops/s per 80 columns,
0..=2000), `transparent` false, `duration_ms` none (until removed),
`seed` 1. `tune` merges `rate`, `transparent`, `duration_ms`; the seed
is kept; drops in the air stay and re-land under the new
`transparent`.

Constants: `FRAME_MS` 40, `CATCH_UP_MS` 200 (largest step of a late
render), `HEAT_MS` 200 (heat read period), `MAX_CELLS` 2^18 (larger
canvas: nothing drawn), `MAX_DROPS` 4096, `TAKE` 0.45, `REACH` 3,
`STILL_MS` 10000, `THIN` 0.1, `NEAR` 26..38 rows/s, `FAR` 12..18
rows/s, `FAR_SHARE` 0.45, `SPLASH_MS` 280; palette indices `HEAD` 110,
`TAIL` 67, `DARK` 24, `SPRAY` 153.

Rules:

- Spawn: `owed += rate * w / 80 * dt`; each whole drop picks a random
  column `x` and is kept with probability `weight(x)`; dropped when
  `MAX_DROPS` is reached. Far with probability `FAR_SHARE`; speed
  uniform in `NEAR` or `FAR`.
- Weight (cold columns): stillness of a column = the minimum `still`
  seconds of its cells, then minimum over `x ± REACH`;
  `weight = THIN + (1 - THIN) * min(still*1000 / STILL_MS, 1)`; 1 when
  heat is unknown.
- Landing: a ledge is a free cell over text, over the cursor, or the
  last row. Searching down from the drop, each ledge is taken with
  probability `TAKE`; the cursor and the floor always. If the last row
  holds text the drop ends behind it (no splash). `transparent`: the
  floor only. Text change (or cursor move) recomputes landings below
  each drop.
- Draw: far drops `╎` (colour 24) first; near drops `│` (110) with a
  tail `╷` (67) above. Splash over `SPLASH_MS` in three phases: `.`,
  then `'` at ±1, then `·` at ±2.
- A wide glyph is two walls.

## sand (`ptyrc-draw-sand`)

Effect `sand`; no function. A thin stream from one spout piles on the
text and the floor and avalanches. Grains are braille dots (2x4 per
cell).

Params (defaults): `rate` 60.0 grains/s (0..=10000), `cursor` false
(spout over the cursor column), `colors` 10 sand tones `#e8c98a
#d9a65a #c47f3c #a65a32 #c9825e #e6b89a #f0dcb4 #cdb27a #9c8a5c
#d6b25e` (1..250 entries), `color_ms` 20000 (>= 1), `hover` `[x,y]` or
null, `bomb` `[x,y,ms]` or `[x,y,ms,dx,dy]` (tune only), `walls` rows
of text standing for the app's until it is seen, `duration_ms`, `seed`
1. `tune` merges `rate, cursor, colors, color_ms, hover, duration_ms`;
`walls` and `bomb` are cleared after use, the seed kept; new `colors`
remaps existing grains' shades. Colours: `per = clamp(250 / n, 1,
SHADES=16)` shades interpolated from each colour to the next; the
stream cycles every `color_ms`.

Constants: `STEP_MS` 12, `FRAME_MS` 48, `CATCH_UP` 16 steps, `NOZZLE`
1, `LINGER_MS` 3000, `FUSE_MS` 1500, `BLAST` 5..14 dots, `THROW`
0.9..2.4 dots/step, `AIM` 12 dots, `SPREAD` 0.4 rad, `LIFT` 0.25,
`BORE` 3 radii, `GRAVITY` 0.03 dots/step², `MAX_CELLS` 2^18, `SHADES`
16, `CLIFF` 3, `FRICTION` 96/256, `CHOKE` 60 steps, `FLOW` 1.2,
`REACH` 8, `ATTIC` 1024 rows, `WIDE` 1024 cells, `MARGIN` 16 rows.

Rules (module doc of `sand/src/lib.rs`):

- Walls: every cell showing foreground, read each render. A cell that
  gains text loses its grains; one that loses text lets them fall. A
  resize keeps grains top-left fixed; those outside are lost.
- Scroll: grains are fixed to frame rows; they move with the text.
  What leaves the canvas is stored (at most `ATTIC` rows of `WIDE`
  cells, farthest forgotten first) and returns with its text. `shift`
  moves the grains of moved rows.
- Out of sight: the world includes up to `MARGIN` remembered rows above
  and below the view; their text is a wall; the first row not
  remembered is a floor; further rows are frozen.
- Spout: topmost free cell of a column, chosen near the middle, over
  text, away from the ends of its run; kept until the pile reaches it
  (choked `CHOKE` steps, then moved). Hot columns (heat class `Hot`)
  are worse spouts. With `cursor`: the cursor column unless it is
  outside the canvas or at column 0.
- Step (every 12 ms, bottom row first), per grain: (1) falls one dot if
  free below; (2) else, awake, slides down a diagonal, or half the time
  rolls two dots aside and one down; on a one-dot drop it may stop and
  sleep (`FRICTION`); (3) asleep, topples only off a drop of `CLIFF`
  dots. A moving grain wakes the three above it.
- Heavy stream: above `FLOW` grains per step, reach `r` = excess, at
  most `REACH`: a grain slides up to `r` dots per step, stops `r` times
  less often, pushes sideways through `r-1` grains and wakes what it
  lands on.
- Pointer: cells `hover ± NOZZLE` lose their grains when `hover` is
  tuned and at each step, for `LINGER_MS` after the last `hover`.
- Bomb: blast radius from `BLAST.0` to `BLAST.1` as `ms` goes to
  `FUSE_MS`. Grains inside are thrown away from the centre (those
  under it upward), `LIFT` up, at most `THROW` dots/step; with an aim,
  a share up to all (aim length / `AIM`) goes along the aim within
  `SPREAD`, never down. Thrown grains fly (gain `GRAVITY` per step),
  bounce off world sides, bore through `BORE` radii of grains, then
  land awake on a wall, the pile or the floor; under text or over a
  full column they are lost.
- `Sand::grains()` (public) counts pile and airborne grains.

## snow (`ptyrc-draw-snow`)

Effect `snow`; no function. Flakes drift behind the text, optionally
settle on lines and the floor, and melt where the screen is warm.

Params (defaults): `rate` 14.0 flakes/s per 80 columns (0..=1000),
`wind` -1.0 columns/s rightward (-20..=20), `cover` false (snow lies),
`max_depth` 3 cells (`DEEP`; 0 = no limit, the view may fill), `hover`,
`duration_ms`, `seed` 1. `tune` merges all but `seed`; snow over a
lowered `max_depth` falls again.

Constants: `FRAME_MS` 50, `CATCH_UP_MS` 400, `MAX_CELLS` 2^18,
`MAX_FLAKES` 4096, `TAKE` 0.5, `GAIN` 3 eighths, `FULL` 8, `DEEP` 3,
`MELT_MS` 1500, `THAW_MS` 60000, `SLOPE` 2 eighths, `SLIDE` 4/s,
`EASE_MS` 1500, `WARM` 3, `NOZZLE` 1, `LINGER_MS` 3000, `ATTIC` 2000,
`NEAR` 2.6..4.2 rows/s, `FAR` 1.2..2.0, `FAR_SHARE` 0.4, `SWAY` 1.1
columns, `TURN` 0.15..0.4 turns/s, `FAINT` 0.5; glyphs `FLAKES`
`* + * ·`, `SPECKS` `˙ · .` (far, by height in cell), `DRIFT`
`▁▂▃▄▅▆▇█`; colours `BRIGHT` (238,243,255), `PALE` (150,165,190),
`WHITE` (226,232,245).

Rules:

- Flakes: near (bright) or far (slow, half opacity, glyph by height);
  sway; ease into a new wind over `EASE_MS`; not drawn in the blank
  between two words.
- Settling (`cover`): a ledge is a cell without ink and none beside
  it, over ink, over the blank between two inked cells, over a full
  snow cell, or the last row. A stack holds at most `max_depth` cells
  over its support; without a limit, the blank beside a word holds
  snow too. A flake takes a ledge over text with probability `TAKE`,
  any other always, adding `GAIN` eighths to the cell, or to the lower
  neighbour if that is a ledge lower by more than `GAIN`.
- Slumping: surface steps by at most `SLOPE` eighths between columns;
  excess slides at `SLIDE`/s into the neighbour (or the cell under it)
  when it holds snow and is not warm, or off a ledge end as flakes.
- Scroll: snow lies on frame rows, scrolls with text, kept out of
  sight within `ATTIC` rows/columns; `shift` carries it.
- Thaw: the top of a stack loses an eighth every `THAW_MS` on average.
- Melt: in `MELT_MS` where the cell or its support is `Hot`, and
  within `WARM` columns of the cursor on its row and the row above.
  Overwritten snow is gone; unsupported snow falls again as flakes.
- Pointer: as sand (`hover ± NOZZLE`, `LINGER_MS`).

## Adding an extension

1. `plugins/draw-ext/<name>/` with `Cargo.toml` (`ptyrc-draw-<name>`,
   deps `ptyrc-core`, `ptyrc-vt`, `serde`, `serde_json` as needed) and
   `src/lib.rs` (SPDX header).
2. Implement `DrawExt`. For functions: validate every parameter type
   and range, return `Err` with `KEY: rule`; build the sprite as
   `{"content": {"rows": [...], "style": {...}}}` deserialised into
   `SpriteSpec`. For an effect: a `Params` struct with
   `#[serde(default, deny_unknown_fields)]`, a `checked()` that
   validates ranges, a factory `fn(&Value) -> Result<Box<dyn Effect>,
   String>`, and `tune` that merges the current params with the new
   ones and calls `checked()` again. Bound the work (`MAX_CELLS`, a
   catch-up cap) so a late or huge render stays cheap.
3. Register in both `rust/ptyrc-cli/src/plugins.rs::draw_ext()` and
   `rust/ptyrc-box/src/headless.rs::draw_ext()`, plus both
   `Cargo.toml` files. Without the box entry, headless tests and
   `ptyrc dev test` do not see it.
4. Tests: deterministic by `seed` (`same_seed_same_*`), parameter
   refusal, behaviour on synthetic `Under` screens; an ignored `bench`.

## Tests

- `rain/src/tests.rs`: falls to floor, lands or passes behind lines,
  always lands on the cursor, new text takes a drop, less rain where
  text changes, wide glyph, transparent, tune rate, same seed, factory
  checks, `bench` (ignored).
- `sand/src/tests.rs`: pile from a thin stream, fills the canvas,
  spills, text eats/drops sand, resize, spout follows cursor, spout
  holds until blocked, colour strata, avalanche, determinism, bounded
  catch-up, scroll (vertical, sideways), attic bounds, shift, sand out
  of sight, hot column, heavy stream, pointer, bombs (plain, under the
  pile, aimed), airborne sand scrolls.
- `snow/src/tests.rs`: settles, eighths and faint flakes, no cover,
  stacks, `max_depth` and 0, melting, overwrite and let-go, scroll,
  view follows a shift, pointer, determinism, tune checks.
- `shapes`, `bigtext`, `borders`: unit tests in `lib.rs`.

Run one crate: `cargo test -p ptyrc-draw-sand` ([[build-test-lint]]).

## See also

- [[plugin-api]] — trait definitions
- [[effects]] — the `Effect` trait and the scene's effect runner
- [[heatmap]] — the heat the effects read (`Looks::Heat`)
- [[widget-borders-layout]] — where border presets are used
- [[store-apps]] — `rain`, `sand`, `snow` apps are thin wrappers over these effects
- [[tui-support]] — the other plugin family
