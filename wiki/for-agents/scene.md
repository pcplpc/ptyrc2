# Scene

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

The scene is the set of sprites clients draw over the wrapped program's
screen: their anchors, animations, effects, motion and lifetimes, and the
composition of all of them with the app's grid. It lives in
`ptyrc-core`, has no clock (every time is an argument) and no I/O; the
driver owns one `Scene` and ticks and composes it after each screen
update.

Sources: `rust/ptyrc-core/src/scene/mod.rs`, `rust/ptyrc-core/src/scene/spec.rs`,
`rust/ptyrc-core/src/scene/compose.rs`, `rust/ptyrc-core/src/scene/tests.rs`,
`rust/ptyrc-server/src/screen.rs` (call sites), `plan/design.md`
("ptyrc-core: scene").

## Module map

| File | Content | Page |
|------|---------|------|
| `scene/mod.rs` | `Scene`, sprite state, `tick`, anchors, motion, painting helpers (`paint`, `paint_alpha`, `on_backdrop`) | this page |
| `scene/spec.rs` | wire types: `SpriteSpec`, `SpritePatch`, `Content`, `Anchor`, `Layer`, ... | [[scene-spec]] |
| `scene/effect.rs` | `Effect` trait, `Under`, `confetti`, `sparkle` | [[effects]] |
| `scene/raster.rs` | `Canvas`, `Glyph`, `Slot`, `MAX_CELLS` | [[layers-compose]] |
| `scene/compose.rs` | `Composer`, `compose*`, back-layer flattening | [[layers-compose]] |
| `scene/grid.rs` | binary `content.grid` rows (base64) | [[scene-spec#Content grid binary rows|scene-spec]] |
| `scene/tests.rs` | unit tests | below |

Re-exports from `scene`: `Composer`, `Effect`, `EffectFactory`, `Looks`,
`Rng`, `Under`, `Warmth`, `confetti`, `sparkle`, `Canvas`, `MAX_CELLS`,
everything of `spec` (`pub use spec::*`); `scene::grid` is a public module.

## Driver contract

From the module doc and `ptyrc-server/src/screen.rs` (`ScreenEngine::paint`):

1. On each frame event, `Scene::shift`, `Scene::forget_rows` or
   `Scene::drop_frame` (see [[frames-dynamic]]).
2. `Widgets::tick` first (it adds/moves widget sprites, see [[widgets]]).
3. `Scene::tick_on(now, app_grid, frames)`; then `take_dirty()`.
4. When dirty, `Scene::compose_with(app_grid, frames, &mut composer)`; the
   result is the desired grid handed to repair ([[rendering-repair]]).
5. Between screen updates the driver wakes at `Scene::next_wake()` and
   ticks again; a compose is due only when `take_dirty()` is true.

The driver never calls `Scene::tick` (it is `tick_on` without the grid:
effects see nothing of the app). The `Surfaces` argument is the frame
pool (`Frames`), see [[core-types]] and [[frames]].

## Public API of `Scene`

| Method | Semantics |
|--------|-----------|
| `new()` / `Default` | empty; effects `confetti` and `sparkle` registered |
| `set_host_colors(HostColors)` | default colours of the host; marks dirty when changed; forces a whole recomposition |
| `host_colors() -> HostColors` | |
| `define_layer(name, z) -> Result<(), SceneError>` | declare a named layer, see [[layers-compose#Named layers|layers-compose]] |
| `layers() -> Vec<(String, i32)>` | fixed and declared names, sorted by `(z, name)` |
| `name_layer(&mut serde_json::Value)` | replaces a declared name in the `"layer"` member of a wire object by its integer; unknown names are left for `Layer` deserialisation to refuse |
| `register_effect(name, EffectFactory)` | add or replace an effect factory |
| `effects() -> Vec<String>` | registered names, sorted |
| `is_empty()`, `contains(SpriteId)` | |
| `dirty()`, `take_dirty()` | something visible may have changed since the last `take_dirty` |
| `add(owner, SpriteSpec, now) -> Result<SpriteId, SceneError>` | see [Adding](#adding) |
| `update(id, SpritePatch, now) -> Result<(), SceneError>` | see [Updating](#updating); nothing applied on error |
| `remove(id) -> bool` | |
| `clear(Option<OwnerId>) -> usize` | remove the owner's sprites, or all with `None`; returns the count |
| `hide_owner(owner, hidden, now)` | see [Hidden owners](#hidden-owners) |
| `owner_hidden(owner) -> bool` | |
| `drop_owner(owner)` | connection gone: remove its sprites except `persist` ones; those kept are un-hidden |
| `shift(frame, from, to, dy)` | frame rows `from..=to` moved by `dy` (splice, island merge): frame-anchored sprites on those rows and held text matches move; effects on the frame get `Effect::shift` and render at the next tick |
| `forget_rows(frame, from, to) -> Vec<SpriteId>` | sprites anchored (`space: frame`) on those rows are removed and returned; a text anchor held there loses its match only |
| `drop_frame(frame) -> Vec<SpriteId>` | removes every sprite on the frame |
| `list() -> Vec<SpriteInfo>` | paint order; `visible` false, `covered` 0 |
| `list_on(base, surfaces) -> Vec<SpriteInfo>` | `list` plus `visible` and `covered` as `compose` would draw now (`draw.list`) |
| `tick(now, surfaces)` | advance; effects see nothing |
| `tick_on(now, base, surfaces)` | advance; effects that look are shown `base` |
| `next_wake() -> Option<Duration>` | when a tick is next due; `None`: nothing changes by itself |
| `compose`, `compose_of`, `compose_with` | see [[layers-compose#Composition|layers-compose]] |

`SpriteId` and `OwnerId` are `u64` aliases in `types.rs`; ids start at 1
and are never reused within a `Scene`.

## Sprite state

Private `Sprite` fields worth knowing (`scene/mod.rs`):

- `sel: FrameSel` and `frame: Option<FrameId>`: the selector as given and
  its resolution. An id or `"raw"` resolves at `add`; `active`,
  `largest`, `quietest`, `idle` resolve at the first tick where
  `Surfaces::resolve` answers, then stay fixed. Any other name is
  `SceneError::NoFrame` at `add`.
- `body`: `Anim` (a content is an animation of one untimed frame) or `Fx`
  (an effect with its canvas and the previous canvas `before`).
- `layer: i32` (never 0), `layer_set` (given by the client; otherwise the
  layer follows `blend`), `blend` (canonical: `Normal` or `Tint`), `panel`,
  `alpha`, `z`, `persist`.
- `shown`: drawn at least once. Until then the clock of an animation
  (`Anim::since`) and of an effect (`born`) is reset to `now` on every
  tick: a show starts when it is first seen.
- `born`, `expires` (`ttl_ms` counts from `add`, or from the `update`
  that set it, regardless of `shown`).
- `mover: Option<Mover>`: motion state (velocity, fractional offset).
- `auto: AutoState`: spot of an `auto` anchor, next check, pending spot.
- `text_at`: frame position and length of the match a text anchor holds.
- `screen`: top-left screen cell at the last tick; `None` = not drawn.
- `clip`: view rect of its frame at the last tick.
- `hidden: Option<Duration>`: its owner is hidden, since when.
- `rev`: `Scene::rev` at the last change of what it draws (used by
  `Composer` to know which rows to recompose).

Sprites are kept sorted by `(layer, z, id)`: paint order, back to front.

## Adding

`Scene::add` checks, in order: frame selector; text anchor (`text`
non-empty, valid regex when `regex`); motion finite; `alpha` in `0..=1`;
then the body:

- `effect` given: `content`/`frames` must be absent; the effect name must
  be registered; `size` (default `[0, 0]` meaning "the frame's view")
  within `MAX_CELLS`; the factory may refuse its params.
- else exactly one of `content`, a non-empty `frames`.

Errors are listed in [[scene-spec#Validation errors|scene-spec]]. The
layer is `spec.layer` or `Blend::default_layer()` (`back`, `front` for
`tint` and the draft `over`). A sprite added by a hidden owner starts
hidden.

## Updating

`Scene::update` (`draw.update`) applies a `SpritePatch`; absent fields
are kept. All checks run before any change.

- `frame`: re-resolved; resets the auto spot and the held text match.
- `anchor`: when different, resets the auto spot and the text match.
- `content` or `frames`: replace the body, restart the animation
  (`loop` from the patch or its default `false`).
- `loop` alone on an animation: resets its remaining plays.
- `effect`: same name as the running effect: `Effect::tune(params)`,
  state kept, rendered at once. Other name, or a sprite showing a content:
  a new effect starts in place, `size` of the old effect kept, `shown`
  reset, `born = now`. `effect` with `content`/`frames`: refused.
- `rows`: replace rows of a single-content sprite from binary `grid`
  rows, see [[scene-spec#rows patch|scene-spec]]. A patch with only `rows`
  does not bump the sprite's `rev`: the composer recomposes just those
  rows (`Anim::row_rev`).
- `blend`: canonicalised; if the layer was never given and the patch has
  no `layer`, the layer follows the new blend's default.
- `layer`: set, and marked as given.
- `ttl_ms`: expires `now + ttl_ms`.
- `motion`: restarts from the current offset with the new velocity.
- `layer`, `z`, or a blend-driven layer change re-sorts the sprites.

## Tick

`advance(now, base, surfaces)` (behind `tick` and `tick_on`) for each
sprite whose owner is not hidden:

1. **Motion step gate.** All moving sprites move together, once per
   `MOTION_STEP` (33 ms) since the last step, however often the scene is
   ticked. A sprite that moves is `held` between steps: its animation
   frames and its end (`ttl_ms`, last play) wait for the next step.
2. **Expiry.** `now >= expires` (and not held): removed.
3. **Frame resolution** for a named selector not yet resolved.
4. **Clock hold** while not `shown` (see above).
5. **Animation**: advance `cur` across every frame whose time ended
   (`since + ms[cur] <= now`), counting plays; a finite animation removes
   its sprite after the last frame of the last play.
6. **Effect**: render when `now >= fx.next`, or at once when the frame
   position under a looking effect changed (the app scrolled under it).
   See [[effects#Timing model|effects]].
7. **Motion**: on a step, `vel += a*dt; off += vel*dt` (cells per second).
8. **Anchor state**: a text anchor searches matches (`Surfaces::find`,
   remembered rows included); it keeps the match closest to the one it
   held when within `TEXT_STICKY_ROWS` (3) rows, else takes the `nth`.
   An auto anchor asks `Surfaces::place(frame, w, h, prefer, taken)`
   every `PLACE_EVERY` (500 ms), `taken` being the spots of other auto
   sprites on the same frame; a different spot must be proposed
   continuously for `REPLACE_AFTER` (2000 ms) before the sprite moves; a
   spot that no longer fits is dropped at once.
9. **Locate** (only on a usable frame), then **bounce**: with
   `motion.bounce`, a sprite that fits the view on an axis is pushed back
   inside it and its velocity on that axis reflected.
10. `screen`/`clip` recorded; a change marks the scene dirty.

Anchor geometry (`Sprite::locate`), `(w, h)` the largest extent over the
animation's frames, `rect` the frame's view, `origin` its frame position:

| Anchor | Top-left screen cell |
|--------|----------------------|
| `at`, `space: frame` | `rect.xy + at - origin`: scrolls with the frame |
| `at`, `space: view` | `rect.xy + at`; a negative coordinate is `rect.w - w + at + 1` (`-1`: flush right/bottom) |
| `text`, `right` | `(m.x + len + gap, m.y - (h-1)/2)`, gap default 1 |
| `text`, `left` | `(m.x - gap - w, m.y - (h-1)/2)`, gap default 1 |
| `text`, `above` | `(m.x + (len-w)/2, m.y - gap - h)`, gap default 0 |
| `text`, `below` | `(m.x + (len-w)/2, m.y + 1 + gap)`, gap default 0 |
| `text`, `over` | `(m.x, m.y)` |
| `auto` | `rect.xy + spot` |
| `cursor` | `cursor + (dx, dy)`, screen cells |

With `slide` (default true) and the match row inside the view, a text
sprite is clamped along its centred axis (rows for `left`/`right`,
columns for `above`/`below`) to stay whole in the view, only if it fits.
The motion offset (rounded) is added last. No match, no usable frame,
or no auto spot: not drawn.

Drawing is always clipped to the frame's view intersected with the
screen ([[layers-compose#Composition|layers-compose]]).

## Wake-up and dirtiness

`next_wake()` is the minimum over non-hidden sprites of:

- moving: `moved + MOTION_STEP`;
- not moving: `expires`, and the end of the current frame of a shown
  timed animation, each no sooner than `looked + LOOK_STEP`;
- an effect: `fx.next`;
- an auto anchor: `auto.next_check` (not before `last_tick`);
- an unresolved frame name: `last_tick + PLACE_EVERY`.

`LOOK_STEP` (16.5 ms, half a motion step) batches out-of-phase
animations: a frame or lifetime ending less than that after the last one
that ended waits and ends with the others, so many animations ask for
about 60 ticks a second at most.

The scene is marked dirty by any add/update/remove, a frame change of an
animation, an effect whose canvas differs from its previous render
(`Canvas::same_as`), a changed screen position or clip, host colours.
An effect redrawing the same picture and a tick between motion steps
leave it clean.

## Hidden owners

`hide_owner(owner, true, now)` (app paused, [[apps-table]]): the owner's
sprites are neither ticked nor drawn (`screen = None`). Shown again,
every clock is shifted by the time away (`born`, `expires`, the mover's
`last`, `Anim::since`, `Fx::next`): animation, effect, `ttl_ms` and motion
resume where they stopped. `drop_owner` forgets the hidden mark and
un-hides kept `persist` sprites.

## Constants

| Name | Value | Role |
|------|-------|------|
| `PLACE_EVERY` | 500 ms | auto anchor re-placement period; retry for unresolved frame names |
| `REPLACE_AFTER` | 2000 ms | a better auto spot must hold this long |
| `HEAT_EVERY` | 200 ms | heat shown to a `Looks::Heat` effect is re-read after this |
| `MOTION_STEP` | 33 ms | motion step, shared by all sprites |
| `LOOK_STEP` | 16.5 ms | batching of frame ends and lifetimes |
| `TEXT_STICKY_ROWS` | 3 | text anchor keeps a match this close |
| `FRAME_NAMES` | `raw active largest quietest idle` | accepted frame names |
| `MAX_CELLS` | 2^20 | cells of any canvas ([[layers-compose]]) |

## SpriteInfo and listing

`list()` / `list_on()` return `SpriteInfo` ([[scene-spec#SpriteInfo|scene-spec]]):
`kind` is `"content"`, `"animation"` (timed frames) or
`"effect:<name>"`; `size` the largest extent; `style` the content's style
or its first run's. `list_on` computes per sprite: `visible` = at least
one glyph inside the view of a usable frame; `covered` (layers < 0 only)
= share of those glyphs that sit on app cells with ink (where they do
not show).

## Tests

`rust/ptyrc-core/src/scene/tests.rs` (unit tests, about 70). Relevant
names: `minimal_spec_defaults`, `design_json_round_trips`,
`frame_name_resolves_once`, `text_anchor_sides_follow_and_hide`,
`text_anchor_slides_to_stay_whole`, `auto_placement_is_stable`,
`cursor_anchor_follows`, `animation_timing_and_loops`,
`motion_and_bounce`, `what_moves_changes_at_the_steps_only`,
`animations_at_rest_end_their_frames_together`, `motions_share_one_clock`,
`ttl_and_patch`, `owners_and_persist`, `hidden_owner_stands_still`,
`a_show_waits_to_be_seen`, `shift_moves_frame_rows`,
`forgotten_rows_and_frames_take_their_sprites`, `list_on_tells_what_shows`,
`a_view_that_changes_under_a_still_sprite_is_dirty`.
`cost_scene_200x60` and `cost_effect_tick_300x80` are `#[ignore = "timing"]`.

Run: `cargo test -p ptyrc-core scene::` (see [[build-test-lint]]; do not
run timing tests on a loaded machine).

## Divergences

- `plan/design.md` says a frame name "is resolved when the sprite is
  added". In the code only an id and `"raw"` resolve at `add`; other names
  resolve at the first `tick` where `Surfaces::resolve` answers (doc of
  `Scene::add`), then stay fixed.
- `plan/design.md` gives `clear(&mut self, owner: Option<OwnerId>)`
  without a result; the code returns the count removed.

## See also

- [[scene-spec]] — every wire field of a sprite and its validation
- [[effects]] — the `Effect` trait and the built-in effects
- [[layers-compose]] — layers, rasterisation, composition with the app grid
- [[widgets]] — widgets are drawn as scene sprites
- [[core-types]] — `Surfaces`, `SurfaceInfo`, `FrameSel`, `Prefer`
- [[frames]] — the frames sprites are anchored in
- [[screen-pipeline]] — the driver steps that tick and compose the scene
- [[rpc-methods]] — `draw.*` and `layer.*` methods
