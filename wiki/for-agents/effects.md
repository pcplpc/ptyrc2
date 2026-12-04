# Effects

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

An effect is a native generator that owns the cells of a sprite: every
render it draws its state at a time `t` on a cleared canvas. Effects
may look at the app cells under their canvas (and their heat). The crate
has no clock: `t` and the scheduling come from `Scene::tick_on`. Two
effects are built in (`confetti`, `sparkle`); draw extensions add more.

Sources: `rust/ptyrc-core/src/scene/effect.rs`, `rust/ptyrc-core/src/scene/mod.rs`
(`Fx`, `advance`), `rust/ptyrc-core/src/scene/raster.rs` (`Canvas`),
`rust/ptyrc-core/src/plugin.rs` (`DrawExt::effects`), `plan/design.md`
("ptyrc-core: scene", Effects).

## The Effect trait

```rust
pub trait Effect: Send {
    fn render(&mut self, t: Duration, canvas: &mut Canvas) -> bool;
    fn looks(&self) -> Looks { Looks::No }
    fn look(&mut self, _under: &Under) {}
    fn shift(&mut self, _from: i64, _to: i64, _dy: i64) {}
    fn tune(&mut self, _params: &serde_json::Value) -> Result<(), String>; // default: refuses
    fn period(&self) -> Duration { 50 ms }
}
pub type EffectFactory =
    Box<dyn Fn(&serde_json::Value) -> Result<Box<dyn Effect>, String> + Send>;
```

| Method | Contract |
|--------|----------|
| `render(t, canvas)` | draw the state at `t` (time since the sprite was first drawn) on a cleared canvas; return `false` when finished: the sprite is removed |
| `looks()` | what `look` is given: `Looks::No` (not called, nothing read), `Cells`, `Heat` |
| `look(under)` | the app under the canvas; called before each render while the frame is usable and `tick_on` was used |
| `shift(from, to, dy)` | frame rows `from..=to` moved by `dy` (splice, island merge): move what is kept on them; the effect renders at the next tick, off its period |
| `tune(params)` | new params, state kept; nothing changed on error. Default refuses: `this effect cannot be changed while it runs` |
| `period()` | time between two renders; the scene uses at least 1 ms |

The factory's error string becomes `SceneError::BadParams` verbatim
(`bad-params` on the wire).

## Timing model

Per effect sprite (`Fx` in `scene/mod.rs`), on each `advance(now, ...)`:

- While the sprite was never drawn (`shown` false: no usable frame,
  anchor without a spot), `born` is reset to `now`: `t` stays 0 and the
  show starts when first seen. `ttl_ms` still counts from the add.
- A render happens when `now >= fx.next`, or when a looking effect's
  canvas origin changed in frame space (the app scrolled under it): it
  is then shown and rendered in the same tick, so what it keeps on frame
  rows moves with the text.
- Render: swap `canvas` and `before`; resize to `size`, else the frame
  view's size, else 0x0; clear; `look` if applicable; `render(now - born)`.
- `fx.next = now + max(period, 1 ms)` only when the render was due by time.
- The scene is marked dirty only if the new canvas differs from the
  previous one (`Canvas::same_as`, cost proportional to cells drawn).
- `next_wake()` includes `fx.next`.
- A hidden owner freezes the effect; on show, `fx.next` and `born` are
  shifted by the time away.
- `Scene::shift` sets `fx.next = 0`: render at the next tick.

Because renders are functions of `t`, deterministic effects (both
built-ins) give the same picture for the same `t` whatever the tick rate.

## What an effect sees: Under

`Under<'a>` borrows the app grid; nothing is copied, nothing is read for
an effect with `Looks::No`. Built by the scene with the sprite's screen
cell, the frame's view as clip, the heat (for `Looks::Heat`) and the
frame (for `row`).

| Member | Meaning |
|--------|---------|
| `size: (u16, u16)` | canvas size in cells |
| `cursor: Option<(u16, u16)>` | cursor as a canvas cell; `None` outside the canvas |
| `origin: (i64, i64)` | frame position of canvas cell `(0,0)`; changes when the app scrolls under a canvas fixed in the view |
| `new(grid, at, clip)` | canvas at screen cell `at`, clipped to `clip ∩ grid` |
| `of(grid)` | a canvas covering the grid (for tests and tools) |
| `with_heat(Option<&HeatView>)`, `with_frame(&dyn Surfaces, FrameId)` | builders |
| `cell(x, y) -> Option<&Cell>` | app cell under canvas cell; `None` outside the view |
| `ink(x, y) -> bool` | `Cell::has_ink`; both halves of a wide glyph count |
| `inked() -> Vec<bool>` | `ink` of every canvas cell, row-major |
| `heat(x, y) -> Option<Warmth>` | `None` unless `Looks::Heat` and inside |
| `row(y: i64) -> Option<Vec<bool>>` | for a canvas row outside the view (above: negative), ink of the canvas columns as the frame remembers it (`Surfaces::ink_row`); `None` in the view or not remembered |

Cells are screen cells, one per canvas cell: a tab or a wide glyph shifts
nothing. A canvas cell outside the frame's view shows nothing.

`Warmth {class: HeatClass, still: f32 (seconds without visible change),
activity: f32 (0..=1, decaying)}` — see [[heatmap]]. With `Looks::Heat`,
the heat (`Surfaces::heat(frame, now)`) is re-read at most every
`HEAT_EVERY` (200 ms), or when the view size changed.

## Drawing on the canvas

`Canvas` (`scene/raster.rs`), the public part an effect uses:

| Method | Semantics |
|--------|-----------|
| `new(w, h)`, `width()`, `height()` | |
| `clear()` | all transparent (the scene clears before each render) |
| `put(x: i32, y: i32, text, &StyleSpec)` | draw `text` rightwards; cells outside dropped; a space is drawn as a blank glyph (not a hole); control characters become spaces, hidden ones dropped; combining marks join the previous glyph |
| `put_faded(x, y, text, style, opacity)` | same with an own opacity `0..=1` (stored as `u8`), multiplied by the sprite's `alpha` at composition |
| `Canvas::text_width(text) -> u16` | width in cells |

Absent colours in the style inherit from below at composition
([[layers-compose]]). A canvas is at most `MAX_CELLS` (2^20) cells.

## Rng

`Rng(u64)`: xorshift64*, deterministic. `new(seed)` (seed multiplied by
`0x9E3779B97F4A7C15`, forced odd), `next_u64()`, `unit()` in `[0,1)`,
`range(lo, hi)` in `[lo, hi)`. Used by both built-ins; available to
extensions.

## Built-in: confetti

`confetti(params)`. A burst thrown from one point, slowed by air,
falling and fluttering, dimming before it goes. `Looks::No`. Period
33 ms. Stateless in `t` (drag in closed form).

| Param | Default | Meaning |
|-------|---------|---------|
| `count` | 64 | pieces, capped at 2000 |
| `colors` | `[9,10,11,12,13,14]` (bright red..bright cyan) | non-empty |
| `duration_ms` | 3000 | total; the effect ends at it (0 read as 1) |
| `origin` | absent: `[w/2, h/3]` | `[x, y]` canvas cell (floats, finite) |
| `spread` | 1.0 | speed scale, finite |
| `shape` | `fan` | `fan` (upward fan, wider than tall), `ball` (every direction, every speed), `ring` (every direction, one speed 19..21), `star` (five points), `fountain` (narrow upward jet) |
| `seed` | 1 | |

Physics: gravity 16 rows/s², drag 2.2/s (terminal speed 16/2.2);
horizontal speed doubled (cells are about twice as tall as wide). Each
piece lives `0.55..1.0` of the duration. Glyphs cycle `❋ ✦ * ·` while
turning, `·` past 85 % of its life; bold under 35 %, dim over 70 %. A
piece below the canvas bottom is gone. `render` returns false when no
piece is alive or `t >= duration`.

`tune`: only `duration_ms` and `origin` (null resets to default); pieces
keep their flight. Other keys: `confetti: KEY cannot be changed while it
runs`. Factory errors: `confetti: colors is empty`, `confetti: spread is
not finite`, `confetti: origin is not finite`, `confetti: <serde error>`
(e.g. unknown `shape`). Unknown keys are ignored at creation.

## Built-in: sparkle

`sparkle(params)`. Twinkles at random cells: a dot opens into a star and
closes. `Looks::No`. Stateless in `t`: each of `count` lanes plays one
twinkle after another (cycle = life + life/3), slightly out of phase;
position and colour derive from `(seed, lane, round)`.

| Param | Default | Meaning |
|-------|---------|---------|
| `count` | 6 | twinkles alive at once (lanes), capped at 500 |
| `colors` | `[9..14]` | non-empty |
| `life_ms` | 900 | life of one twinkle (at least 7) |
| `duration_ms` | absent: until removed | |
| `seed` | 1 | |

Twinkle frames `· * ✦ ❋ ✦ * ·`; bold for steps 2..4, dim for the first
and last. Period: `max(life_ms, 7) / 7`, clamped to 33..250 ms (128 ms
by default). Behind the app (default layer) twinkles show only where the
screen has no ink.

`tune`: `count`, `colors`, `life_ms`, `duration_ms`; `seed` is refused.

## Registration and requests

- `Scene::new` registers `confetti` and `sparkle`;
  `Scene::register_effect(name, factory)` adds or replaces one;
  `Scene::effects()` lists names sorted.
- Draw extensions contribute `DrawExt::effects() -> Vec<(&'static str,
  EffectFactory)>`; the driver registers them at start
  (`ptyrc-server/src/screen.rs`). See [[plugin-api]] and [[draw-ext]]
  (rain, sand, snow, ...).
- `draw.put {effect: {name, params}, size}` creates an effect sprite;
  `draw.update {id, effect}` tunes the running effect of the same name or
  starts another in place (frame, anchor, layer, `size` kept). See
  [[scene#Updating|scene]] and [[rpc-methods]].

## Tests

`scene/effect.rs` `tune_tests`: `confetti_tuned_keeps_its_pieces`,
`confetti_shapes`, `sparkle_tuned`. `scene/tests.rs`: `effect_lifecycle`,
`confetti_is_deterministic_and_ends`, `sparkle_twinkles_in_place`,
`effects_leave_nothing_behind`, `an_effect_sees_the_text_and_the_cursor_under_it`,
`an_effect_sees_cells_not_strings`,
`an_effect_with_a_size_sees_what_is_under_its_canvas`,
`a_scroll_is_shown_to_an_effect_at_once`,
`an_effect_is_shown_the_heat_when_it_asks`,
`an_effect_is_shown_rows_out_of_the_view_and_told_a_shift`,
`a_running_effect_is_tuned_in_place`, `an_effect_fades_its_own_glyphs`,
`an_effect_that_draws_the_same_is_not_dirty`,
`cost_effect_tick_300x80` (ignored, timing).

## See also

- [[scene]] — tick loop that schedules renders
- [[scene-spec]] — `effect` and `size` members of a sprite
- [[layers-compose]] — how the effect's canvas is composed
- [[heatmap]] — `HeatView`, `HeatClass` given to `Looks::Heat`
- [[draw-ext]] — extension effects built on this trait
- [[plugin-api]] — `DrawExt` registration
