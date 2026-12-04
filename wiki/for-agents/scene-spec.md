# Scene spec (wire form of sprites)

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

The declarative description of a sprite as clients send it (`draw.*`
requests) and as the driver reports it (`draw.list`): serde types in
`ptyrc-core`, JSON on the wire. This page lists every field, its default
and the errors raised.

Sources: `rust/ptyrc-core/src/scene/spec.rs`, `rust/ptyrc-core/src/scene/grid.rs`,
`rust/ptyrc-core/src/scene/raster.rs` (`Canvas::from_content`),
`rust/ptyrc-core/src/scene/mod.rs` (checks in `Scene::add`/`update`),
`plan/design.md` ("ptyrc-core: scene").

## SpriteSpec

A sprite as a client sends it (`draw.put` and friends). Exactly one of
`content`, `frames`, `effect`.

| Field | Type | Default | Meaning |
|-------|------|---------|---------|
| `frame` | `FrameSel`: integer id or name | `0` (raw) | frame anchored in; names `raw`, `active`, `largest`, `quietest`, `idle` ([[frames]]) |
| `anchor` | `Anchor` | `{"at":[0,0],"space":"view"}` | see [Anchor](#anchor) |
| `content` | `Content` | absent | static cells |
| `frames` | `[AnimFrame]` | absent | animation |
| `loop` | `LoopSpec` | `false` | `true` forever, `false` once, `n` that many plays (0 counts as 1) |
| `layer` | `Layer` | absent: `back` (-1); `front` (1) for `blend` `tint`/`over` | see [Layer](#layer) |
| `blend` | `Blend` | `normal` | `normal`, `tint`; drafts `over`, `behind` |
| `panel` | `ColorSpec` | absent | drawn only on app cells whose backdrop is this colour ([[layers-compose#Panels|layers-compose]]) |
| `alpha` | `f32` | absent = 1 | opacity `0..=1` |
| `z` | `i32` | 0 | order inside a layer |
| `ttl_ms` | `u64` or null | null | lifetime from the add |
| `persist` | bool | false | survives its connection |
| `motion` | `Motion` | absent | velocity/acceleration added to the anchor |
| `effect` | `EffectSpec` | absent | `{name, params}`, see [[effects]] |
| `size` | `[w, h]` | absent: the frame's view | canvas of an effect only |

Paint order is `(layer, z, id)`, id = insertion order.

## SpritePatch

`draw.update {id, ...}`: every `SpriteSpec` field optional (`frame`,
`anchor`, `content`, `frames`, `loop`, `effect`, `layer`, `blend`,
`panel`, `alpha`, `z`, `ttl_ms`, `persist`, `motion`), plus `rows`.
Absent fields are kept. Semantics of each change: [[scene#Updating|scene]].
Note: a patch has no `size`; an effect started in place keeps the old
effect's `size`.

### rows patch

`rows: {"<y>": "<base64 grid row>", ...}` (`BTreeMap<u16, String>`):
redraw rows of what the sprite shows, each as one row of `content.grid`.
Conditions (`Scene::grid_rows`):

- the patch has no `content`, `frames`, `effect` (`rows: excludes content, frames and effect`);
- the sprite shows one untimed content (`rows: the sprite shows no content`);
- `y` < content height (`rows: Y: past the last row`);
- the decoded row is no wider than the content (`rows: Y: wider than the content`).

A row shorter than the width leaves holes after it. The base style and
`opaque` of the original content apply.

## Content

What a sprite (or an animation frame) shows. One of `rows`, `cells`,
`grid`.

| Field | Type | Meaning |
|-------|------|---------|
| `rows` | `[String]` | text rows, one `style` for all |
| `cells` | `Vec<Vec<Run>>` (JSON: array of arrays of runs) | rows of runs; a `Run` is `{"t": text, ...StyleSpec fields}` flat (`fg`, `bg`, `bold`, ...) |
| `grid` | `[String]` | rows of 16-byte binary cells, base64 ([below](#content-grid-binary-rows)) |
| `style` | `StyleSpec` | base style; for `cells`, each run's style is merged over it (colours of the run win when set, flags add) |
| `opaque` | bool | spaces are drawn, not holes |

Transparency (a hole = `Slot::Empty`, nothing drawn):

- `rows`: a space is a hole unless `opaque`. The style's `bg` does not
  change that.
- `cells`: a space is a hole unless `opaque` or the run has a `bg`.
- `grid`: scalar 0 is a hole; a space is a hole unless `opaque` or a `bg`
  (the cell's or the base style's).

Width = the widest row (in cells, `ptyrc_vt::char_width`); height = row
count. Text goes through `ptyrc_vt::drawn`: a control character is a
space, a hidden character dropped. A combining mark (width 0) joins the
glyph before it, up to 32 bytes a cell (`CELL_BYTES`); a wide glyph takes
two cells and is dropped if it would cross the right edge.

Errors: `content: rows and cells are exclusive`, `content: rows, cells
and grid are exclusive`, `content: rows or cells required`, `content: too
many rows` (> 65535), and the cell cap (`content: WxH is N cells, over
1048576 a sprite: the widest row sets the width of all; draw it as
several sprites`).

Constructors: `Content::rows(&[S])`, `Content::styled(self, StyleSpec)`.

### Content grid binary rows

`scene/grid.rs`. The cell is the canvas cell of `ptyrc-box` ABI 1
([[host-functions]]), 16 bytes, little-endian:

| Bytes | Field |
|-------|-------|
| 0..4 | scalar, `u32`; 0 = hole |
| 4..8 | `fg`: kind byte then 3 bytes |
| 8..12 | `bg`: same encoding |
| 12..14 | attributes `u16`: 1 bold, 2 dim, 4 italic, 8 underline, 16 inverse, 32 strike, 64 blink |
| 14..16 | repeats `u16`: the cell is repeated that many times more |

Colour: `[0,_,_,_]` absent (inherit / base style), `[1,..]` default,
`[2,i,..]` palette index, `[3,r,g,b]` RGB; any other kind: absent.

Decoding (`grid::decode_row`): standard base64 alphabet, padding
required, length a multiple of 4, `=` only at the end; the decoded length
must be whole cells; repeats are expanded, a row at most `MAX_WIDTH`
(4096) cells. Errors: `content: grid: not base64`, `content: grid: a row
is not whole cells of 16 bytes`, `content: grid: a row wider than 4096
cells`, `content: grid: too wide`.

Cell to slot (`raster::grid_slot`): ASCII 0x20..0x7e directly; else the
scalar through `ptyrc_vt::drawn` (not drawn: hole; invalid scalar: space);
a zero-width glyph becomes a space; a wide glyph in the last column
becomes a space; a wide glyph takes the next cell (whose bytes are
ignored). Absent `fg`/`bg`/attributes take the base `style`.

Public helpers: `grid::CELL` (16), `grid::MAX_WIDTH` (4096),
`grid::encode(bytes, &mut String)`, `grid::decode_row(text, &mut Vec<u8>)`,
`grid::encode_row(cells, trim, &mut String)` (runs of equal cells packed
as one cell plus repeats; with `trim`, a trailing hole run is left out).

## AnimFrame

`{...Content, "ms": 100}`: the content members flattened beside `ms`
(default 100; 0 is read as 1). `frames: []` is refused (`frames is
empty`). Each frame is its own canvas; the sprite's extent for placement
is the largest over frames.

## StyleSpec

| Field | Type | Default |
|-------|------|---------|
| `fg`, `bg` | `ColorSpec` | absent: inherit the cell below |
| `bold`, `dim`, `italic`, `underline`, `inverse`, `strike`, `blink` | bool | false |

`StyleSpec::fg(Color)` builds a foreground-only style; `attrs()` returns
the `ptyrc_vt::Attrs` bits. False flags and absent colours are omitted
when serialised.

## ColorSpec

`ColorSpec(pub Color)`. Parsed (`FromStr`, case-insensitive, trimmed):

- `"default"` → `Color::Default`;
- `"#rrggbb"` → RGB (exactly 6 hex digits);
- an integer `0..=255` (JSON number or string) → palette index;
- `"gray"`/`"grey"` → 8;
- `black red green yellow blue magenta cyan white` → 0..7;
  with prefix `bright`, `bright-` or `bright_` → 8..15.

Otherwise `bad colour: X`. Serialised: `"default"`, names for 0..15
(`"bright-red"`), an integer for 16..255, `"#rrggbb"` lowercase for RGB.

## Anchor

Untagged enum: the variant is chosen by its members.

| Variant | JSON | Defaults |
|---------|------|----------|
| `At` | `{"at": [x, y], "space": "frame" \| "view"}` | `space` `frame` when `at` is given without it |
| `Text` | `{"text", "regex", "ignore_case", "nth", "side", "gap", "slide"}` | `regex` false, `ignore_case` false, `nth` 0, `side` `right`, `gap` 1 for `left`/`right` else 0, `slide` true |
| `Auto` | `{"auto": {"prefer": P}}` | `prefer` `any` |
| `Cursor` | `{"cursor": {"dx", "dy"}}` | 0, 0 |

`Anchor::default()` is `At {at: [0,0], space: View}` (what an absent
`anchor` gives). `Side`: `right`, `left`, `above`, `below`, `over`.
`Space`: `frame`, `view`. `Prefer` (kebab-case): `top-left`, `top`,
`top-right`, `left`, `center`, `right`, `bottom-left`, `bottom`,
`bottom-right`, `any` ([[core-types]]). Geometry: [[scene#Tick|scene]].
Errors: `anchor: text is empty`, `anchor: <regex error>`.

## Blend

`normal` (default): the sprite cell replaces what is below. `tint`: the
glyph below stays, the sprite's colours and attributes are applied.
`over` and `behind` (protocol drafts) are stored as `normal`
(`Blend::canonical`) but pick the default layer: `over` → `front`,
`behind` → `back`. `Blend::default_layer()`: `tint`, `over` → 1;
`normal`, `behind` → -1.

## Layer

`Layer(pub i32)`. On the wire: an integer other than 0, or a name:
`wallpaper` (-100), `back` (-1), `front` (1), `hud` (100) (`Layer::NAMES`,
constants `WALLPAPER`, `BACK`, `FRONT`, `HUD`). Serialised as the integer.
Errors: `the layer app is the app's: ...`, `layer 0 is the app: use a
negative or a positive layer`, `bad layer: X (wallpaper, back, front,
hud, or an integer other than 0)`. Names declared with `layer.define` are
replaced by their integer before deserialisation (`Scene::name_layer`),
see [[layers-compose#Named layers|layers-compose]].

## Motion

`{"vx", "vy", "ax", "ay", "bounce"}`, all default 0/false. Velocity in
cells per second, acceleration in cells per second squared, added to the
anchor's position. `bounce`: reflect on the edges of the frame's view.
Non-finite values: `motion: not finite`.

## EffectSpec

`{"name": String, "params": Value}`; `params` default null (the
effect's defaults). See [[effects]].

## HostColors

`{fg: Rgb, bg: Rgb}` (not on the wire; set by the driver from the host
terminal's reported colours, [[pty-host-io]]). Default: `#e5e5e5` on
`#000000`. What `Color::Default` resolves to when a colour must be mixed
(`alpha`).

## SpriteInfo

`draw.list` entry.

| Field | Meaning |
|-------|---------|
| `id`, `owner` | |
| `frame` | null until a frame name is resolved |
| `anchor` | as given |
| `kind` | `content`, `animation`, `effect:<name>` |
| `size` | `[w, h]`, largest over frames |
| `style` | content style, or first frame's, or first run's; absent for an effect |
| `layer` | integer |
| `blend` | canonical |
| `panel` | absent when none |
| `alpha` | default 1 when deserialised |
| `z`, `persist` | |
| `screen` | `[x, y]` top-left at the last tick; null while not drawn |
| `visible` | a glyph inside the view of a usable frame (`list_on` only) |
| `covered` | back layers: share of visible glyphs under app ink; 0 in front |

## Validation errors

`SceneError` (`code()` is the wire error code, see [[errors]]):

| Variant | Code | Display |
|---------|------|---------|
| `NoFrame(name)` | `no-frame` | `no such frame: NAME` |
| `NoSprite(id)` | `no-sprite` | `no such sprite: ID` |
| `BadParams(why)` | `bad-params` | `why` |

`BadParams` messages produced by the scene:

- `one of content, frames, effect required`; `frames is empty`;
  `effect excludes content and frames`; `unknown effect: NAME`;
- `alpha: 0 to 1, not A`; `motion: not finite`; `anchor: ...`;
- `size: WxH is N cells, over 1048576 a sprite: draw it as several sprites`;
- content and grid errors above; `rows: ...` errors above;
- the effect factory's or `tune`'s own message ([[effects]]);
- layer declaration errors ([[layers-compose#Named layers|layers-compose]]).

Deserialisation errors (unknown enum value, bad colour, bad layer) are
raised by serde before the scene sees the spec; the server maps them to
`bad-params` ([[rpc-methods]]). `SpriteSpec` does not deny unknown
members.

## Example

```json
{"frame": "active",
 "anchor": {"text": "error", "side": "right"},
 "content": {"rows": ["<- here"], "style": {"fg": "bright-red", "bold": true}},
 "layer": "front", "ttl_ms": 5000}
```

## Tests

`scene/tests.rs`: `minimal_spec_defaults`, `design_json_round_trips`,
`colours_parse_and_print`, `colours_and_runs_on_the_wire`,
`bad_specs_are_refused`, `spaces_are_holes_unless_opaque`,
`grid_content_and_rows`, `sprite_cells_are_capped`,
`alpha_is_checked_and_listed`, `layer_names_and_defaults`;
`scene/grid.rs` own tests: `round_trip`, `repeats`, `refuses`.

## See also

- [[scene]] — the model that consumes these specs
- [[effects]] — `effect.params` of each built-in effect
- [[layers-compose]] — how `layer`, `blend`, `panel`, `alpha` are composed
- [[rpc-methods]] — the `draw.*` requests carrying these objects
- [[sdk-deck-canvas-sight]] — app-side canvases that produce `grid` rows
- [[python-pilot]] — Python wrappers building sprite specs
