# Plugin API

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

The core knows no application. Per-app knowledge (presets, trait
`TuiSupport`) and extra drawing functions (draw extensions, trait
`DrawExt`) are Rust crates under `plugins/`, linked into the binaries
and handed to the core at startup. This page is the contract between
those crates and `ptyrc-core`: the traits, what each method is asked
and when, how answers are used, and how plugins are registered.

Sources: `rust/ptyrc-core/src/plugin.rs`, `rust/ptyrc-core/src/frames/mod.rs`
(`detect`, `advise`, `segment`, `segment_nested`, `nest`, `observe`),
`rust/ptyrc-core/src/frames/segment.rs` (`split`), `rust/ptyrc-cli/src/plugins.rs`,
`rust/ptyrc-server/src/screen.rs` (`ScreenEngine::new`),
`rust/ptyrc-server/src/rpc.rs` (`draw_ext`, `draw_exts`),
`rust/ptyrc-box/src/headless.rs`, `plan/design.md` ("Plugins")

## Registration

No dynamic loading. Each plugin is a workspace member
(`Cargo.toml`: `members = ["rust/*", "plugins/tui-support/*", "plugins/draw-ext/*"]`)
and a path dependency of the binary that links it.

`rust/ptyrc-cli/src/plugins.rs`:

| function | returns |
|---|---|
| `tui_support()` | `Vec<Box<dyn TuiSupport>>` in order of precedence: `Tmux`, `Vim`, `Ranger`, `Htop`, `Glances`, `AgentTui` |
| `draw_ext()` | `Vec<Box<dyn DrawExt>>`: `Shapes`, `BigText`, `SandExt`, `RainExt`, `SnowExt`, `Borders` |
| `engine(transparent, presets)` | `PassThrough` when transparent; else `ScreenEngine::new(presets ? tui_support() : [], draw_ext())` |

`ptyrc --no-presets` (and `--transparent`) runs without presets
([[cli]]); `ptyrc replay` follows the tape header unless
`--presets`/`--no-presets` is given ([[cli-verbs-tools]]).

`ScreenEngine::new(supports, exts)` (`ptyrc-server/src/screen.rs`):
`supports` go to `Frames::new(FrameConfig::default(), supports)`; for
each ext, every `effects()` entry is registered with
`Scene::register_effect(name, factory)` and every `borders()` entry with
`Widgets::register_border(name, spec)`; the exts are kept for
`draw.ext`.

`ptyrc-box` (`headless.rs`) has its own `draw_ext()` with the same six
draw extensions and builds `Frames` with no presets ([[box-headless]]).

Adding a plugin: create the crate under `plugins/tui-support/<name>` or
`plugins/draw-ext/<name>` depending on `ptyrc-core` (and `ptyrc-vt`),
add it as a path dependency of `ptyrc-cli` (and `ptyrc-box` for a draw
extension), and add it to the list in `plugins.rs` (and
`headless.rs`). Order in `tui_support()` matters on equal confidence.
Details per plugin: [[tui-support]], [[draw-ext]].

## PaneView

```rust
#[derive(Clone, Copy)]
pub struct PaneView<'a> {
    pub grid: &'a Grid,        // the whole screen
    pub rect: Rect,            // the pane, screen coordinates
    pub area: Rect,            // the area a preset segmented to make this pane; rect otherwise
    pub cursor: Option<(u16, u16)>,  // screen cursor, if inside rect
    pub title: &'a str,        // terminal title
    pub alt_screen: bool,
}
impl PaneView<'_> { pub fn row_text(&self, row: u16) -> String; }
```

`row_text(row)`: text of pane row `row` (relative to `rect`), spacer
cells skipped. `grid` is the full grid: a plugin may read outside
`rect` (vim reads the status line below a window).

## TuiSupport

```rust
pub trait TuiSupport: Send {
    fn name(&self) -> &'static str;
    fn detect(&self, pane: &PaneView) -> f32;
    fn chrome(&self, _: &PaneView) -> Option<Chrome> { None }
    fn view_hint(&self, _: &PaneView) -> Option<ViewHint> { None }
    fn frame_key(&self, _: &PaneView) -> Option<String> { None }
    fn segment(&self, _area: &PaneView) -> Option<Vec<Rect>> { None }
    fn tuning(&self, _: &PaneView) -> Tuning { Tuning::default() }
}
```

| method | contract |
|---|---|
| `name` | stable identifier; shown as `FrameInfo.support` |
| `detect` | confidence 0..1 that the pane shows this app. A preset is used at ≥ 0.5; among several, the highest wins, the first on ties. Called often: keep it cheap |
| `chrome` | static margins of the pane ([[plugin-api#Chrome]]) |
| `view_hint` | absolute frame position of the view ([[plugin-api#ViewHint]]) |
| `frame_key` | identity of what the pane shows (`vim:<file>`, a tmux window) |
| `segment` | panes of an area, replacing the generic segmentation ([[plugin-api#Segmentation by presets]]) |
| `tuning` | per-pane overrides ([[plugin-api#Tuning]]) |

All methods take `&self`: presets are stateless; the core holds every
piece of state. They must be `Send`.

### Chrome

```rust
pub struct Chrome { pub top: u16, pub bottom: u16, pub left: u16, pub right: u16 }
```

Rows and columns that do not scroll. Effects in the pane tracker:

- `top`, `bottom`: imposed; chrome learning is off for the pane (`fixed_tb`).
  Ignored when `top + bottom ≥` pane height.
- `left`: a minimum; a detected line-number gutter wider than it
  replaces it ([[frames-raw-extended#Absolute row witnesses]]).
- `right`: imposed; a change resets the view.

The content rect (`FrameInfo.rect`) is the pane less this chrome.
Returning `None` leaves learning on.

### ViewHint

```rust
pub struct ViewHint { pub row: Option<i64>, pub col: Option<i64> }
```

`row`: absolute frame row of the first pane row below the top chrome
(the plugin's top chrome is subtracted: the core uses `row - top` as
the frame row of pane row 0). Vim returns `n - 1` for line number `n`
at the top. `col`: frame column of the first content column, set
directly. A hint outranks the status row and is outranked by a
detected gutter. A hint that places the view on remembered rows with
other content makes the frame another document. Rules:
[[frames-raw-extended#Absolute row witnesses]].

### frame_key

Used to match a pane with an inactive frame ([[frames-dynamic#Identity]]):
same key scores `2 + share`, different keys 0. A key from a preset
sure of the whole screen prefixes the keys of every pane:
`<screen>/<pane>` when both exist and differ. A change of key on an
on-screen pane is a change of document: the frame leaves and another is
attached or created.

### Tuning

```rust
pub struct Tuning { pub settle_ms: Option<u32>, pub commit_ms: Option<u32>, pub monitor: bool }
```

`None` keeps `FrameConfig`'s value. `monitor`: every change of the pane
is an edit of the rows in view (no scroll, jump, island, nor learned
chrome), with no way out while declared ([[frames-dynamic#Monitors]]).

### When presets are asked

| question | asked of | when |
|---|---|---|
| `detect` on the whole screen | every preset | on a burst with a change (screen or title), when due |
| `frame_key` on the whole screen | presets at ≥ 0.5, first answer | same |
| `segment` on the whole screen | the surest preset only | at each segmentation |
| `detect` on a rectangle below the screen | every preset | when the generic segmentation reaches it, when due |
| `segment` on a rectangle | presets found there (≥ 0.5) in order, first `Some` wins | at each segmentation |
| `detect` on a pane | every preset | on a burst when the pane is dirty, new, or re-read, when due |
| `chrome`, `view_hint`, `frame_key`, `tuning` on a pane | the pane's preset | on a burst when the pane is dirty, new or never asked; for a pending layout, at once for each future pane, kept for the commit tick |

"When due" (`detect_due`, `DETECT_EVERY` = 1 s): the title changed, or
1 s passed since the last detection on that rectangle, or two rows or
more changed, or one row changed that is not the row that changed alone
at the last detection. Typing on one line therefore does not re-detect
on every key (`presets_are_not_looked_for_on_every_key`). A
resize or alt-screen switch re-detects the whole screen at once.

A preset found on a pane is kept for `SUPPORT_HOLD` (4 s) after
`detect` stops returning ≥ 0.5 (vim's ruler hidden by a command line).
Without input (a tick) presets are not called.

### Segmentation by presets

- Whole screen: the preset with the highest whole-screen confidence
  (≥ 0.5, first on ties) is asked; if it returns `Some(rects)`, those
  are the panes and the generic segmentation does not run. Only that
  preset: an app at the top left of a tmux looks like the screen to its
  own preset (`the_screen_is_cut_by_the_surest_preset_only`).
- Below the screen: before the generic segmenter cuts a rectangle
  further (a tmux pane, a box interior, a panel), presets detected on
  it are asked. A vertical rule from top to bottom inside the rectangle
  cuts before any preset is asked
  (`a_rule_from_top_to_bottom_cuts_before_a_preset_is_asked`).
  With presets present, horizontal rules cut before bars.
- Rects returned are clipped to the area, empty ones dropped; each
  smaller than `min_pane_rows x min_pane_cols` (3 x 8) is chrome.
  They are not split further by the generic segmenter.
- Two deep: each pane returned is offered once to the other presets
  (not the one that made it); their panes are final
  (`a_preset_inside_a_pane_of_a_preset`,
  `a_preset_splits_a_pane_of_another_app`).
- Each resulting pane's `PaneView::area` is the area its preset
  segmented (for two deep, the pane of the first preset).
- Once preset-made panes exist, segmentation reruns on every change.

## DrawExt

```rust
pub trait DrawExt: Send {
    fn name(&self) -> &'static str;
    fn functions(&self) -> Vec<FnDoc>;
    fn draw(&self, function: &str, params: &serde_json::Value) -> Result<SpriteSpec, String>;
    fn effects(&self) -> Vec<(&'static str, EffectFactory)> { vec![] }
    fn borders(&self) -> Vec<(&'static str, BorderSpec)> { vec![] }
}

#[derive(Serialize)]
pub struct FnDoc { pub name: &'static str, pub params: &'static str, pub doc: &'static str }
```

| method | contract |
|---|---|
| `name` | the `name` of RPC `draw.ext` |
| `functions` | documentation for `draw.exts`; `params` is a one-line sketch (`"w, h, border (light|heavy|double|round), fill, fg, bg"`) |
| `draw` | build a sprite from `params`. Unknown function, unknown or ill-typed parameter: `Err(message)` (becomes a bad-params RPC error). Pure: no state |
| `effects` | native effects registered in the scene under these names; `EffectFactory = Box<dyn Fn(&Value) -> Result<Box<dyn Effect>, String> + Send>` ([[effects]]) |
| `borders` | widget border presets registered under these names (`BorderSpec`, [[widget-borders-layout]]) |

RPC side (`ptyrc-server/src/rpc.rs`, [[rpc-methods]]):

- `draw.exts` → `{"exts": [{"name", "functions": [FnDoc...]}], "effects": [names]}`.
- `draw.ext {name, function, params, ...rest}`: `draw` is called with
  `params` (default `{}`); the `SpriteSpec` is serialised, null members
  dropped, and the remaining request members (`frame`, `anchor`,
  `layer`, `z`, ...) laid over it; then as `draw.put`. With `id`, an
  update: only `content`, `frames`, `loop`, `effect` from the extension
  are kept and the sprite is updated in place (an effect of the same
  name is tuned, not restarted).

`SpriteSpec` is defined in `scene/spec.rs` ([[scene-spec]]).

## Divergences

- `plan/design.md` says presets are looked for on a rectangle "as on a
  pane (two rows changed, the title, else once a second)"; the code
  additionally re-detects when a single changed row differs from the
  one that changed alone last time (also in the design under "Further
  rules", for panes).

## Tests

`frames/tests.rs` uses fake presets (`Fake`, and local structs) for
`plugin_chrome_hint_key`, `plugin_segmentation_replaces_the_generic_one`,
`a_preset_splits_a_pane_of_another_app`, `a_preset_inside_a_pane_of_a_preset`,
`the_screen_is_cut_by_the_surest_preset_only`,
`a_rule_from_top_to_bottom_cuts_before_a_preset_is_asked`,
`presets_are_not_looked_for_on_every_key`, `preset_sign_alone_in_a_second_burst`,
`preset_sign_after_another_lone_row`, `a_preset_declares_a_pane_rewritten_in_place`.
Each plugin crate has its own unit tests ([[tui-support]], [[draw-ext]]).

## See also

- [[tui-support]] — the shipped presets and how to add one
- [[draw-ext]] — the shipped draw extensions
- [[frames-dynamic]] — where presets act
- [[frames-raw-extended]] — how chrome and hints steer tracking
- [[effects]] — `Effect`, `EffectFactory`
- [[cli-verbs-tools]] — `plugins.rs` in the CLI
