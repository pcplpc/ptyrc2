# Widgets

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

A widget is a small window a client keeps on screen: a content in a
border. The client says what (tags and size variants); the driver says
where, in which variant, and when it moves. Widgets of all clients pave
the free parts of the screen without overlapping. `ptyrc-core` holds the
whole model; it has no clock and draws each widget as one sprite of the
[[scene]].

Sources: `rust/ptyrc-core/src/widgets/mod.rs`, `rust/ptyrc-core/src/widgets/tests.rs`,
`rust/ptyrc-server/src/screen.rs` (call sites), `plan/design.md`
("ptyrc-core: widgets": Declared/shown/set, Hidden owners, Events).

## Vocabulary

- **Variant**: one way to show a piece of information: a `name`, an inner
  `size [w, h]`, a content of that size.
- **Tag**: names the information; its variants show the same thing at
  different sizes. Declared per connection (owner).
- **Widget**: a tag shown. At most one variant at a time, in a border, as
  one scene sprite owned by the client's connection. One widget per
  `(owner, tag)`.

Layout, borders: [[widget-borders-layout]]. Modal, asking, focus:
[[modal-ask-focus]].

## Public API

```rust
pub type WidgetId = u64;
pub struct Widgets;
impl Widgets {
    pub fn new(cfg: WidgetConfig) -> Widgets;           // core border presets registered
    pub fn config(&self) -> &WidgetConfig;
    pub fn register_border(&mut self, name: &str, border: BorderSpec);
    pub fn borders(&self) -> Vec<String>;               // core's first, then extensions'
    pub fn declare(&mut self, owner: OwnerId, decl: Declare) -> Result<Vec<String>, WidgetError>;
    pub fn show(&mut self, owner: OwnerId, show: Show) -> Result<WidgetId, WidgetError>;
    pub fn set(&mut self, owner: OwnerId, set: Set) -> Result<(), WidgetError>;
    pub fn hide(&mut self, owner: OwnerId, id: WidgetId) -> bool;
    pub fn ask(&mut self, owner: OwnerId, id: WidgetId, quiet: bool) -> Result<(), WidgetError>;
    pub fn release(&mut self, owner: OwnerId, id: WidgetId) -> bool;
    pub fn order(&self) -> Vec<WidgetId>;
    pub fn next(&self) -> Option<WidgetId>;
    pub fn focus(&mut self, id: WidgetId) -> Result<(), WidgetError>;
    pub fn blur(&mut self) -> Option<WidgetId>;
    pub fn focused(&self) -> Option<(WidgetId, OwnerId)>;
    pub fn drop_owner(&mut self, owner: OwnerId);
    pub fn hide_owner(&mut self, owner: OwnerId, hidden: bool);
    pub fn move_owner(&mut self, owner: OwnerId, from: FrameId, to: FrameId) -> usize;
    pub fn owner_hidden(&self, owner: OwnerId) -> bool;
    pub fn touch(&mut self);
    pub fn is_empty(&self) -> bool;
    pub fn list(&self) -> Vec<WidgetInfo>;               // oldest first
    pub fn info(&self, id: WidgetId) -> Option<WidgetInfo>;
    pub fn ids_of(&self, owner: OwnerId) -> Vec<WidgetId>;
    pub fn tags_of(&self, owner: OwnerId) -> Vec<String>;
    pub fn variants_named(&self, id: WidgetId) -> Vec<String>;
    pub fn next_wake(&self) -> Option<Duration>;
    pub fn tick(&mut self, now: Duration, base: &Grid, cursor: Option<(u16, u16)>,
                surfaces: &dyn Surfaces, scene: &mut Scene) -> Vec<WidgetInfo>;
}
```

`ask`, `release`, `order`, `next`, `focus`, `blur`, `focused` are
described in [[modal-ask-focus]].

## Configuration and limits

`WidgetConfig` (times in ms). The driver uses `WidgetConfig::default()`.

| Field | Default | Meaning |
|-------|---------|---------|
| `quiet_ms` | 1000 | a cell is open after this long without visible change |
| `gap` | (2, 1) | columns, rows kept between a widget and what is around it |
| `margin` | 1 | cells kept from the view edges when `widget.show` gives none |
| `evict_ms` | 300 | a widget pressed this long is laid out again |
| `replace_ms` | 2000 | a larger place must hold this long before a move |
| `look_ms` | 250 | least time between two looks |

| Constant | Value |
|----------|-------|
| `MAX_TAGS` | 64 tags per connection |
| `MAX_VARIANTS` | 16 variants per tag |
| `MAX_SIZE` | inner `[200, 60]` at most; at least 1x1 |
| `MAX_MARGIN` | 4 |
| tag length | 1 to 64 characters |

## Wire types

All of `VariantDecl`, `Declare`, `Show`, `Set` are `deny_unknown_fields`
(an unknown member is `bad-params`); members given as JSON null are
treated as absent where marked.

### Declare (`widget.declare`)

`{"widgets": [VariantDecl], "border": Border}` (`widgets` null = empty).

`VariantDecl`: `tag` (required), `name` (default `"WxH"`; unique in the
tag, non-empty), `size [w, h]` (required, inner), `content` (optional,
a sprite `Content`: `rows`, `cells` or `grid`; see [[scene-spec#Content|scene-spec]]).

- A `grid` content is converted to the `cells` it spells (`grid_cells`):
  a run per cell, a hole or an undrawable glyph becomes a blank, the
  column after a wide glyph is skipped, cut to `MAX_SIZE`.
- `border` (preset name or object, [[widget-borders-layout#Borders|widget-borders-layout]])
  becomes the connection's default; absent keeps the previous default.
- A tag declared again has its variants replaced; a new variant with the
  same name and size and no content inherits the old variant's content;
  a widget of that tag keeps its shown variant (re-indexed) if it still
  exists, else loses its place until the next look; it is laid out again.
  A changed connection border re-lays out widgets without their own.
- Returns every tag of the connection, in order of first declaration.
- Nothing is applied on error.

Errors: `tag: 1 to 64 characters, not "X"`; `size of TAG: from 1x1 to
200x60, not WxH`; `variant of TAG: an empty name`; `variant NAME of TAG:
declared twice`; `variants of TAG: 16 at most`; `tags: 64 a connection at
most`; content errors (`content: rows, cells and grid are exclusive`,
`content: rows and cells are exclusive`, `content: rows, cells or grid`,
grid decoding errors); border errors.

### Show (`widget.show`)

| Field | Default | Meaning |
|-------|---------|---------|
| `tag` | required | a declared tag (`no such tag: X`) |
| `frame` | raw (null = default) | id or name; see below |
| `prefer` | `any` (null = default) | side of a room to place on ([[widget-borders-layout#Placement in a room|layout]]) |
| `fill` | 0.5 (null = 0.5) | target share of a room's area, `0.1..=1` (`fill: 0.1 to 1, not F`) |
| `margin` | `WidgetConfig::margin` | `0..=MAX_MARGIN` (`margin: 0 to 4, not M`) |
| `title` | the tag | `""`: none |
| `border` | connection default, else `plain` | preset name or object |
| `layer` | `back`; `hud` for a modal | `Layer` (declared names substituted by the server) |
| `modal` | false (null = false) | see [[modal-ask-focus]] |

One widget per connection and tag: shown again, the same widget (same
id) takes the new options, absent ones at their defaults, and is laid
out again. A new widget starts with no place (`state: hidden`) and is
laid out at the next tick (`urgent`). `Show::new(tag)` builds the
defaults. Frame: an id or `raw` resolve at once; `active`, `largest`,
`quietest`, `idle` at the first tick where `Surfaces::resolve` answers;
other names `WidgetError::NoFrame`.

### Set (`widget.set`)

`{id, variant, content, title}`; `content` and `title` optional, one at
least (`content or title: one at least`). Content goes to the named
variant, or the one shown (`NotUsable`: `widget N shows no variant: name
one with variant` when none is); `no such variant: X`. The content is
kept by the core across relayouts; a variant never set is blank. The
title replaces the widget's title. Only the owner's widget is found
(`NoWidget`).

### Hide (`widget.hide`)

`hide(owner, id) -> bool`: the widget goes (focus dropped if it had
it), its declaration stays. Its sprite is removed and a `gone` info
emitted at the next tick.

## State machine

```
                show()                 look finds a place
  (declared) ─────────► hidden ───────────────────────────► placed
                         ▲  │◄──── no room / frame gone ───── │
                         │  │◄──── evicted, no room ───────── │
                         │  └── hide_owner(true): info hidden, place kept
                         │
   hide(), drop_owner(), sprite removed by another request
                         ▼
                       gone (reported once, then forgotten)
```

`WidgetState`: `placed`, `hidden`, `gone`. `placed` when the widget has a
place and its owner is not hidden; otherwise `hidden`. `gone` appears
only in the info returned by the tick after removal.

A widget is removed (gone) by:

- `hide`; `drop_owner` (connection closed: widgets and declarations);
- its sprite disappearing from the scene by other means (`draw.remove`,
  `draw.clear`, a forgotten frame): detected at the next tick.

The declaration outlives `hide` but not `drop_owner`.

## The widget's sprite

`Widgets::tick` keeps one sprite per drawable placed widget (`sync`):

- owner: the widget's owner; listed by `draw.list`;
- frame: the widget's frame id; anchor `{"at": [x, y], "space": "view"}`
  at the top-left of the widget's outer rect (including a modal's
  blackout margin);
- layer: the widget's layer, `hud` while focused unless a layer was
  given at `widget.show`;
- content: one opaque `cells` content from `border::compose_at` (border,
  title, chevrons, chase step, inner content clipped and padded, blackout
  margin). Every cell gets explicit default colours: nothing behind shows
  through. On the default `back` layer, the app's text still shows over
  it: a widget never hides what the app writes.

The sprite is updated (`Scene::update`) only when something drawn
changed (frame, position, layer, `rev`, motion step); recreated if the
update fails. It is removed when the widget has no place, its variant is
gone, or its owner is hidden. Being a scene sprite, it is hidden with
its frame when the frame is not usable and comes back with it.

## Tick

`tick(now, base, cursor, surfaces, scene) -> Vec<WidgetInfo>`; the
driver calls it before ticking the scene, with `cursor` = the cursor's
screen cell when visible (`ScreenEngine::tick_widgets`).

1. Gone widgets: remove their sprites, report their `gone` info.
2. No widgets: clear timers, return.
3. Widgets whose sprite vanished from the scene: removed, reported gone.
4. Per widget: resolve the frame, `live` = frame usable; a frame gone
   clears the place; a modal (or focused) widget whose view changed size
   is marked for relayout. The focus is dropped if the focused widget's
   frame is gone or its tag has no variant left.
5. `press` when dirty, urgent or a timer is due.
6. `look` when urgent, a timer is due, or dirty and `look_ms` passed
   since the last look; after it, `press` again if any modal exists.
7. `sync` the sprites; `schedule` the next timer.
8. Return the infos that differ from the last returned (`told`), gone
   ones included.

Press, look, eviction, growth: [[widget-borders-layout#Layout|widget-borders-layout]].

`touch()` marks the widgets dirty; the driver calls it on every output
burst, resize and frame change (`screen.rs`). `next_wake()` is the
minimum of: the next eviction/growth/quiet-cell timer, the next chase or
chevron step of a drawn widget, `last_tick` when work is pending, and
`last_look + look_ms` when dirty. `None` when there are no widgets: a
quiet screen costs nothing.

## Hidden owners

`hide_owner(owner, true)` (app paused): the owner's widgets are not drawn
(sprites removed, info `hidden`), keep their place and variant, are
neither laid out nor pressed, and are no obstacle to others; a focused
one loses the focus. `hide_owner(owner, false)`: each is back where it
was, unless another widget took the place meanwhile (then laid out
again); pressed as usual if text came under it. Contents set meanwhile
are kept. The scene side is `Scene::hide_owner` ([[scene#Hidden owners|scene]]).

`move_owner(owner, from, to)`: the owner's widgets on frame `from` move
to frame `to` (the pane that took its place, [[apps-table]]) and are laid
out there at the next look; returns the count.

## WidgetInfo and events

Each changed info is emitted by the driver as one event on topic
`widgets` (`ctx.emit("widgets", info)`); `subscribe {snapshot}` sends one
per widget ([[protocol-wire]]).

| Field | Meaning |
|-------|---------|
| `id`, `owner`, `tag` | |
| `frame` | null until a name is resolved |
| `state` | `placed`, `hidden`, `gone` |
| `variant` | name shown; null when hidden or gone |
| `size` | inner `[w, h]` of the variant shown; null when hidden or gone |
| `rect` | outer `[x, y, w, h]`, screen cells; null when hidden or gone |
| `sprite` | sprite id; null when hidden or gone |
| `title` | as drawn (`""` for none) |
| `border` | preset name; null for a border object |
| `variants` | `[{name, size}]` of the tag |
| `modal` | as shown |
| `over` | a modal put over the text for want of a room |
| `asks` | null, `loud`, `quiet` |
| `focused` | it has the keyboard |

## Errors

`WidgetError` (`code()` is the wire code, [[errors]]):

| Variant | Code | Display |
|---------|------|---------|
| `NoWidget(id)` | `no-sprite` | `no such widget: N` |
| `NoFrame(name)` | `no-frame` | `no such frame: NAME` |
| `NotUsable(why)` | `not-usable` | `why` |
| `BadParams(why)` | `bad-params` | `why` |

## Tests

`rust/ptyrc-core/src/widgets/tests.rs`: `declare_checks_and_replaces`,
`null_members_are_absent`, `show_and_set_errors`,
`set_content_title_and_hide`, `declaration_replaced_lays_out_again`,
`variant_gone_on_a_declare`, `sprite_removed_by_hand_hides_the_widget`,
`frame_layer_and_view_cells`, `moved_with_the_owner_to_another_pane`,
`a_grid_is_the_cells_it_spells`, `hidden_owner_keeps_its_place`,
`quiet_screen_costs_nothing`, `look_cost_at_200x60` (ignored).
Server-level tests: `rust/ptyrc-server/src/screen_tests.rs`
(`widget.show` cases). Run: `cargo test -p ptyrc-core widgets::`.

## Divergences

- `plan/design.md` says the `widget.show` frame name is "resolved once,
  at the call". In the code an id and `raw` resolve at the call; other
  names resolve at the first tick where `Surfaces::resolve` answers.
- The widget info of `plan/design.md` § Events omits `asks` and
  `focused`; they are added in § Asking and focus and present in
  `WidgetInfo`.

## See also

- [[widget-borders-layout]] — borders, title, rooms, placement, pressing, growth
- [[modal-ask-focus]] — modal widgets, asking, focus
- [[scene]] — sprites that draw the widgets
- [[python-ui-widgets]] — Python `Widget` wrappers
- [[manage]] — the manager overlay, a modal widget
- [[rpc-methods]] — `widget.*` requests
