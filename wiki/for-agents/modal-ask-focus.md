# Modal widgets, asking and focus (core side)

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

Three related behaviours of widgets: a **modal** widget must be seen
(placed over the text when no room takes it); a widget may **ask** for
the host keyboard; the user may **focus** one asking widget, which is
then zoomed as a modal. `ptyrc-core` keeps who is modal, who asks, the
order and who is focused, and lays them out and draws them. Keys, the
hotkey, escape/close keys and the messages to connections are the
server's.

Sources: `rust/ptyrc-core/src/widgets/mod.rs` (`ask`, `release`, `order`,
`next`, `focus`, `blur`, `focused`, `zoom`, `over`, `spec_of`, `accent`),
`rust/ptyrc-core/src/widgets/border.rs` (`Chevrons`, `chevrons_fit`),
`rust/ptyrc-server/src/focus.rs` (boundary), `plan/design.md`
("ptyrc-core: widgets": Modal, Asking and focus).

## Modal widgets

`widget.show {modal: true}` (e.g. the manager overlay, [[manage]]).
Internally `Widget::modal(focus)` is true for a modal widget **or** the
focused one: both follow the rules below.

- **Layer**: `hud` when `widget.show` gives none (not modal: `back`).
  Border and inside are opaque, in front of the app's text.
- **In a room first**: laid out as any widget ([[widget-borders-layout#Placement in a room|layout]]).
  No blackout in a room.
- **Over the text** (`Widgets::over`) when no room takes any variant
  (no squeeze is attempted for a modal): choose the largest variant
  (outer area; ties: first declared) whose outer size plus kept space on
  both sides fits the view, trying in turn:
  1. kept space `max(gap, margin)` per axis;
  2. `margin` alone;
  3. nothing (flush);
  4. otherwise the smallest variant, clipped by the view.

  Position: in the view less the kept space, on the side `prefer` names,
  centred for `any`.
- **Blackout**: the cells of `gap` around it (2 columns, 1 row), as far
  as the view goes, are blanked opaque by the same sprite (the
  `compose_at` margin). It moves and goes with the widget. `Place::over`
  holds the four margins; `Place::cover()` is the rect plus blackout.
- **It stays**: never pressed, evicted, grown, nor shrunk for another;
  it shrinks none; text written under it is hidden. Laid out again only
  when the view of its frame changes size, its declaration changes, or
  it is shown again.
- **Obstacle**: other widgets treat it (its screen rect) as taken; a
  widget under its cover is pressed, and evicted after `evict_ms`.
- Info: `"modal": true`; `"over": true` when put over the text.

## Asking

```rust
pub enum Asks { Loud, Quiet }   // wire: "loud", "quiet"
pub fn ask(&mut self, owner: OwnerId, id: WidgetId, quiet: bool) -> Result<(), WidgetError>;
pub fn release(&mut self, owner: OwnerId, id: WidgetId) -> bool;
```

- `ask`: the widget becomes focusable. `quiet` false = **loud** (a
  question, waits for an answer); true = **quiet** (e.g. an editable
  note). Asked again: loud/quiet as now told, its rank kept. The rank is
  a counter of first asks (`Widgets::asked`). Only the owner's widget
  (`NoWidget` otherwise, wire `no-sprite`).
- `release`: asks no more; if focused, `blur()` first. Returns false for
  a widget not of this owner.
- Asking survives `widget.show` again; it ends with `release`, `hide`,
  `drop_owner`, or the widget going.

## Order

`order()`: the widgets that ask and are drawable, loud ones first, then
quiet ones, each by rank (first-ask time). Drawable (`drawable`): owner
not hidden; frame usable, or not looked at yet, or the raw frame (always
counts: a widget on it can be focused from the start and is drawn when
the screen settles); the tag still has variants. A widget hidden for want
of a room is in the order.

`next()`: none focused: the first of the order; focused: the one after
it; `None` past the last (or when the focused one is not in the order).

## Focus

```rust
pub fn focus(&mut self, id: WidgetId) -> Result<(), WidgetError>;
pub fn blur(&mut self) -> Option<WidgetId>;
pub fn focused(&self) -> Option<(WidgetId, OwnerId)>;
```

- At most one focused widget in the session.
- `focus(id)`: errors `NoWidget`; `NotUsable("widget N does not ask for
  the keyboard")`; `NotUsable("widget N cannot be drawn")`. Focusing the
  focused one is a no-op. Otherwise the previous one is blurred, the
  widget marked for relayout (urgent look). Any owner may focus (no owner
  check): the request comes from the user's side.
- `blur()`: drops the focus; the widget is laid out again as a new one,
  by its own options. Returns the id that had it.
- **Zoom** (`Widgets::zoom`): at the next look the focused widget is
  placed with `over(view, Prefer::Center)` whatever its options: the
  largest variant that fits with the gap, with the modal fallbacks. The
  blackout is kept only when the cover is over text or other widgets
  (some cell of rect plus gap not open, or meeting a taken rect); those
  widgets are then pressed and evicted. Layer `hud` unless one was given
  at `widget.show` (`layer_given`).
- While focused: never pressed, evicted, grown nor shrunk (it is modal).

The core drops the focus itself when:

| Event | Where |
|-------|-------|
| `blur`, or `focus` of another | `focus`, `blur` |
| `release` of the focused widget | `release` |
| `hide`, `drop_owner` of its owner, its sprite removed by another request | `hide`, `drop_owner`, `tick` (lost sprite) |
| its owner hidden (`hide_owner(_, true)`) | `hide_owner` |
| its frame gone (frame resolved but no `SurfaceInfo`) | `tick` |
| its tag has no variant left | `tick` |

While its frame is only not usable, the focus is kept; the widget is
hidden with its frame and comes back with it.

## The look of a widget that asks

`spec_of(w)` decorates the resolved border (glyphs kept):

| State | Border style | Title | Chase |
|-------|--------------|-------|-------|
| focused (loud or quiet) | bright cyan (14), bold | bright cyan, bold | `len` 6, `ms` 50, `runs` 2, bright white (15) bold, replacing the border's own |
| loud, not focused | bright cyan, not dim | own style, bold | own |
| quiet, not focused | own | own | own |

A border `none` shows nothing of this.

### Chevrons

A widget that asks and is not focused shows `>>>` before its title (and
a blank when there is a title), when `chevrons_fit` (a border, and room
for chevrons plus the whole title); else the title alone.

```rust
pub struct Chevrons { pub accent: StyleSpec, pub step: u64 }
impl Chevrons {
    pub const MS: u64 = 200;
    pub fn step(now: Duration) -> u64;   // now_ms / 200
    pub fn next(now: Duration) -> Duration;
}
```

The lit chevron is `step % 3`, bright white (15) bold; the two others use
`accent`: bright cyan (14) for loud, cyan (6) dim for quiet. Stateless,
a function of time. While such a widget is drawn on a usable frame,
`Widgets::next_wake` names the next step; each step is a content update
of the sprite, not a look.

## Where the core stops

`ptyrc-core` has no notion of keys. The server
(`rust/ptyrc-server/src/focus.rs`, routing on `grab.rs`) owns:

- `widget.ask {id, quiet, escape, close}`: the escape key (default
  `esc`) and close key (default `ctrl+x`) are stored per widget by the
  server; the core gets only `quiet`;
- routing host keys and bracketed pastes to the focused widget's
  connection as `input` events, the escape/close keys, the hotkey pair
  (ctrl+t twice) walking `Widgets::next`, refusing `input.grab` while a
  widget is focused;
- `widget.focus`, `widget.blur` requests;
- telling a connection that lost the focus by no doing of its own:
  `input {"widget": id, "released": REASON}` (`ScreenEngine::sync_focus`;
  reason from the caller, else `pause` when its owner is hidden, else
  `hidden`).

See [[hotkey-focus-grab]] for that side and [[input-keys-mouse]] for key
names. `driver/asks.rs` is unrelated to widget asking: it is the
permission pop-up of the driver ([[server-hosted-apps]], [[permissions]]),
a driver-level modal that replaces composition, not a widget.

## Tests

`widgets/tests.rs`: `modal_in_a_room_as_any_widget`,
`modal_over_the_text_at_each_prefer`,
`modal_over_blanks_the_gap_and_hides_the_text`,
`modal_takes_no_colour_from_a_sprite_behind`,
`modal_over_without_the_gap_then_clipped`, `modal_over_keeps_the_margin`,
`modal_laid_out_again_when_the_view_changes_size`,
`modal_is_an_obstacle_and_evicts_what_is_under`,
`asks_loud_then_quiet_in_the_order`, `focus_goes_down_the_order`,
`the_look_of_one_that_asks`, `focused_is_zoomed_then_back`,
`zoomed_over_another_blacks_it_out_and_evicts_it`,
`focused_hidden_is_put_over_the_text`, `focus_lost_with_the_owner_or_the_frame`,
`chevrons_before_the_title`, `chevron_step_is_a_function_of_time`,
`chevrons_of_the_widgets_that_ask`.

## See also

- [[widgets]] — model, state machine, events (`asks`, `focused` in the info)
- [[widget-borders-layout]] — rooms, pressing, border styles and chase
- [[hotkey-focus-grab]] — keys, hotkey, escape and close on the server
- [[server-hosted-apps]] — driver-side pieces including `driver/asks.rs`
- [[manage]] — the manager overlay shown as a modal widget
- [[python-ui-widgets]] — `Widget.ask`, `release`, the dialog toolkit
