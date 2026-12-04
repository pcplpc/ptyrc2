# Layers and composition

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

How sprites become cells and how those cells meet the wrapped program's
screen. The app is layer 0; sprites on negative layers are behind its
text, on positive layers in front. Composition takes the app grid and
produces the desired grid that the driver repairs the host towards.

Sources: `rust/ptyrc-core/src/scene/compose.rs`, `rust/ptyrc-core/src/scene/raster.rs`,
`rust/ptyrc-core/src/scene/mod.rs` (`define_layer`, `paint`, `paint_alpha`,
`on_backdrop`, `is_open`, `faded`), `rust/ptyrc-core/src/scene/spec.rs`
(`Layer`, `Blend`), `plan/design.md` ("ptyrc-core: scene", Layers).

## Layers

| Name | Value | Use |
|------|-------|-----|
| `wallpaper` | -100 | static background, behind every `back` drawing |
| `back` | -1 | default for `normal` sprites |
| (app) | 0 | the wrapped program; refused as a sprite layer |
| `front` | 1 | default for `tint` (and draft `over`) |
| `hud` | 100 | displays, in front of every `front` drawing; default for modal widgets |

Any other non-zero integer is a layer; integers between two names sit
between them. Paint order: `(layer, z, id)` ascending; the scene keeps
its sprite list sorted this way. Back layers = `layer < 0`, front layers =
`layer > 0` (the split point is `partition_point(layer < 0)`).

### Named layers

`Scene::define_layer(name, z)` (`layer.define`), session-wide, every
client, until the driver exits. Rules:

- `name`: 1 to 32 ASCII alphanumerics, `-`, `_` (error text says
  `a-z, 0-9, - and _`; upper case is accepted by the check);
- not `app`, not parseable as an integer (`layer name: X is taken`);
- not a fixed name (`layer name: X is fixed at Z`);
- `z != 0`; at most 64 declared names (`layer names: 64 at most`).

Declared again, a name moves; sprites already placed keep their integer
layer. `Scene::name_layer(&mut Value)` substitutes a declared name in the
`"layer"` member of an incoming `draw.put`, `draw.update` or
`widget.show` before deserialisation (`ptyrc-server/src/rpc.rs`); an
unknown name then fails `Layer` parsing (`bad layer: ...`).
`Scene::layers()` lists fixed and declared names, by `(z, name)`.

## Rasterisation

Every sprite body is a `Canvas` (`scene/raster.rs`): `w x h` slots.

```rust
pub(crate) enum Slot { Empty, Glyph(Glyph), Spacer }
pub(crate) struct Glyph {
    pub cell: Cell,           // text and width (style unused)
    pub fg: Option<Color>,    // None: inherit from below
    pub bg: Option<Color>,
    pub attrs: Attrs,
    pub opacity: u8,          // 255 opaque; multiplies the sprite's alpha
}
```

- `Empty` is transparent. `Spacer` is the right half of a wide glyph.
- Overwriting half of a wide pair empties the other half (`orphan`).
- `Canvas::drawn` lists indices written since the last `clear`, making
  `clear` and `same_as` proportional to cells drawn.
- Sources: `Canvas::from_content` (`rows`, `cells`, `grid`, see
  [[scene-spec#Content|scene-spec]]); `Canvas::put`/`put_faded` for
  effects ([[effects]]); `Canvas::grid_row` for `rows` patches.
- Limits: `MAX_CELLS` = 2^20 cells per canvas (four 512x512 screens, about
  64 MiB of slots); `CELL_BYTES` = 32 bytes of text per cell.
- `char_width` and the glyph filter come from `ptyrc_vt` (`char_width`,
  `drawn`), the same as the emulator's ([[vt-grid]]).

## Composition

```rust
impl Scene {
    pub fn compose(&self, base: &Grid, surfaces: &dyn Surfaces) -> Grid;
    pub fn compose_of(&self, base: &Grid, surfaces: &dyn Surfaces, owners: &[OwnerId]) -> Grid;
    pub fn compose_with<'c>(&self, base: &Grid, surfaces: &dyn Surfaces,
                            c: &'c mut Composer) -> &'c Grid;
}
pub struct Composer;  // new(), grid(), recomposed()
```

`compose` and `compose_of` build a fresh `Composer` (whole recomposition);
`compose_of` draws only the sprites of the given owners. Both serve
screen reads with `sprites: true` in `ptyrc-server/src/rpc.rs` (`shown`);
`owners` is set by the driver for an app that sees only its own sprites
(`driver/own.rs`, [[server-hosted-apps]]). The driver keeps one `Composer` and
calls `compose_with`: same result as `compose` (tested:
`kept_compose_equals_whole`), but only the rows that may differ are
recomposed.

Composition uses the anchor state of the last `tick` and the surfaces as
they are now: a scroll between the two moves frame-anchored sprites.

### Placement and clipping

`place_of(sprite)`: none when the owner is hidden, the frame unknown or
not usable, or `locate` gives nothing. The clip is the frame's view
intersected with the screen; empty means not drawn. A glyph is drawn
only if all its columns are inside the clip (a wide glyph crossing the
clip edge is dropped). With `panel`, a glyph is drawn only if every app
cell under it has `Cell::backdrop() == panel`.

### Incremental recomposition (`Composer`)

A row is recomposed when:

- the size or host colours changed (all rows; `out` reset to `base`);
- the app grid row changed (`Grid::row_stamp` differs);
- a sprite appeared, disappeared, moved, or changed what it draws
  (`Sprite::rev > seen`): rows it covered and rows it covers;
- a `rows` patch replaced rows of an unmoved sprite (`Anim::row_rev`).

Each dirty row is reset from `base`, then back layers, then front layers
are applied for that row only. `Composer::recomposed()` reports the row
count of the last call.

## Back layers

Back sprites are first flattened among themselves into a per-cell
`BackCell` buffer (`Back`, allocated at the first glyph), farther first:

- a non-tint glyph replaces the glyph there (and its wide partner),
  sets `fg`, `attrs`, and a `fade` when its alpha is under 1;
- a glyph's `bg` is laid: opaque replaces the background (and records
  `cover` when the sprite has a `panel`), translucent accumulates a
  premultiplied glaze;
- a `tint` behind the app lays only its `bg` (a background colour).
- A glyph without `bg` keeps the colour of the layers behind it.

Then the flattened layer is seen through the app, cell by cell
(`Back::resolve`):

- **Glyph**: shows where the app cell has no ink (`Cell::has_ink`). A
  wide back glyph needs both cells without ink and the same resulting
  style on both; otherwise neither half is drawn.
- **Colour**: shows where the app cell's background is `Color::Default`
  and the cell is not inverse. There an app glyph keeps its text,
  foreground and attributes and stands on the sprite's colour. A wide app
  glyph takes the colour behind its head for both halves.
- Any other backdrop the app chose (a panel, a status bar, inverse video)
  wins: a back glyph is still seen in its ink-less cells, on the app's
  colour; a back colour is not.
- Style of a back glyph in an "open" app cell (`is_open`: default bg, not
  inverse): `fg` = glyph fg or the app's, `bg` = back colour or default,
  attrs = glyph's. In another cell: `on_backdrop` (inherits the app's
  colours; on an inverse cell stays inverse with colours swapped).
- **Alpha**: a translucent back `bg` (glaze) is mixed with the opaque back
  colour or the host default where the app left the background default,
  with the app's backdrop where it chose one; inverse cells stay the
  app's. A back glyph with a `fade` has its `fg` mixed with the background
  it stands on (on an inverse cell: with the app's foreground, the cell
  stays inverse).

### Panels

`panel: COLOUR` clips a sprite (any layer) to app cells whose backdrop is
that colour, inverse ones included. Behind the app, its opaque `bg`
replaces the panel's colour in cells that are not inverse (`cover`); a
glaze mixes with it. Without `panel`, an opaque back colour never shows
on a non-default backdrop.

Invariant (property-tested, `back_layers_never_touch_ink`): with back
layers only, every app cell with ink keeps its glyph, foreground and
attributes; every backdrop the app chose is kept except the one a sprite
names as its `panel`; inverse cells are kept.

## Front layers

Applied after the back layers, in paint order, over whatever is below,
app text included (`paint`, `paint_alpha` in `scene/mod.rs`):

- `normal`, opaque (`alpha * glyph opacity >= 1`): the glyph replaces the
  cell through `Grid::put`; absent `fg`/`bg` inherit from the cell below
  (`on_backdrop`; below inverse and no `bg`: stays inverse, swapped).
  Spaces are holes unless drawn (see transparency rules in
  [[scene-spec#Content|scene-spec]]).
- `tint`: the glyph below stays; the sprite's `fg`, `bg` replace its
  colours, attributes are added. A wide glyph below is tinted on both
  halves from its head.
- A wide front glyph without `bg` over two different backdrops is not
  drawn (`splits`).
- With alpha under 1 (`paint_alpha`), colours are mixed in RGB
  (`palette::mix`; palette colours through the xterm table, `default`
  through `HostColors`) and written as `Color::Rgb`:
  - a glyph replaces the glyph below; its `bg` is mixed with the
    background below, its `fg` with the result; colours not given stay as
    the app wrote them (unless the cell below was inverse);
  - a blank with a `bg` is glass: the glyph below stays, both its colours
    mixed with the `bg`;
  - a tint mixes `fg` with the foreground below and `bg` with the
    background below;
  - glass or a tint over a wide glyph: over its head both halves are
    mixed, over its right half alone none.

`HostColors` default: fg `#e5e5e5`, bg `#000000`; set by
`Scene::set_host_colors` from the host terminal's answer ([[pty-host-io]]).
A change forces a whole recomposition.

## How a scene meets the child's screen

```
child pty bytes -> ptyrc-vt Grid (app grid, layer 0)
                         |
   Scene::compose_with(app grid, frames)   back layers seen through ink-less cells,
                         |                  app, front layers on top
                         v
                  desired Grid -> repair(host, desired) -> host terminal
```

The app grid is never modified; the composed grid is a separate buffer
the driver diffs against the host model ([[rendering-repair]],
[[screen-pipeline]]). A driver-level modal (permission pop-up, veil)
replaces composition entirely while shown (`ScreenEngine::paint`); that
is distinct from modal widgets ([[modal-ask-focus]]).

## Tests

`scene/tests.rs`: `blend_modes`, `colours_inherit_from_below`,
`spaces_are_holes_unless_opaque`, `wide_glyphs`, `z_then_insertion_order`,
`layer_names_and_defaults`, `named_layers_are_ordered`,
`a_client_declares_layer_names`, `layer_patch_reorders`,
`back_layer_shows_through_cells_without_ink`, `back_colour_is_a_sandwich`,
`back_layers_stack_and_wide_glyphs_need_room`, `four_layers`,
`back_layers_never_touch_ink`, `back_alpha_mixes_with_the_backdrop`,
`front_alpha_is_glass_fade_and_tint`, `alpha_one_changes_nothing`,
`a_wide_front_glyph_needs_one_backdrop`,
`a_back_sprite_on_a_panel_is_clipped_to_it_and_replaces_its_colour`,
`a_back_glyph_fades_on_an_inverse_cell`, `front_alpha_veils_a_wide_glyph_whole`,
`composed_wide_pairs_are_whole`, `kept_compose_equals_whole`,
`kept_compose_redoes_the_rows_that_changed`,
`composed_with_the_sprites_of_some_owners`, `cost_scene_200x60` (ignored).

## See also

- [[scene]] — sprite model, ticks, anchors
- [[scene-spec]] — `layer`, `blend`, `panel`, `alpha`, content transparency
- [[vt-grid]] — `Grid`, `Cell::has_ink`, `Cell::backdrop`, palette
- [[rendering-repair]] — what happens to the composed grid
- [[widgets]] — widget sprites are opaque `cells` contents on `back` or `hud`
