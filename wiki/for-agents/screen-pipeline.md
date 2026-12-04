# Screen pipeline

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

`ScreenEngine` (`screen.rs`) is the engine that turns the program's
output into what the host terminal shows. App bytes reach the host
unmodified; while sprites are up, the engine follows each burst with a
minimal repair so the host shows the program's screen with the scene
composed over it. With no sprite it writes nothing of its own.

Sources: `rust/ptyrc-server/src/screen.rs`,
`rust/ptyrc-server/src/screen_tests.rs`,
`rust/ptyrc-server/src/glyph_tests.rs`,
`rust/ptyrc-server/src/veil.rs`, `rust/ptyrc-server/src/engine.rs`,
`plan/design.md` ("Rendering: pass-through and repair")

## Models

| Field | Type | Meaning |
|-------|------|---------|
| `app` | `Vt` | Fed with program bytes only: what the program means to show |
| `host` | `Vt` | Fed with every byte written to the host, ours included: what the host shows |
| `base` | `Grid` | `app` grid at the end of the last cycle |
| `painted` | bool | The host may show sprite cells |
| `host_stale` | bool | No sprite since `host` was last fed: `host` is `app`, copied on the first sprite (`fresh_host`) |
| `unpainted` | bool | The host may differ from the composition: next `paint` composes and repairs |
| `frames` | `Frames` | Frame detection ([[frames]]) |
| `scene`, `composer` | `Scene`, `Composer` | Sprites and incremental composition ([[scene]], [[layers-compose]]) |
| `widgets`, `focus` | `Widgets`, `focus::Focus` | [[widgets]], [[hotkey-focus-grab]] |
| `modal` | `Option<Modal>` | The driver's pop-up: a grid and its corner |
| `veil` | `Veil` | The hide-all state |
| `waits` | `Vec<Wait>` | Pending `screen.wait` |
| counters | `injected`, `bursts`, `ticks`, `paints`, `burst_time` | For `debug.dump` |

`ScreenEngine::host()` returns `app` while `host_stale`, else `host`.

Invariant at every injection point (design): `host` cursor, pen and
modes equal `app`'s; `host.grid()` equals the desired grid (app grid
plus scene). Tests assert it (`Rig::check` in `screen_tests.rs`).

The vt side (`Vt`, `repair`, `in_ground`, `same_state`) is described in
[[rendering-repair]] and [[vt-emulator]].

## Constants

| Name | Value | Meaning |
|------|-------|---------|
| `BSU` | `ESC [ ? 2026 h` | Begin synchronized update |
| `ESU` | `ESC [ ? 2026 l` | End synchronized update |
| `DEBUG_OWNER` | `u64::MAX` | Owner of `debug.overlay` sprites |
| `DEBUG_PERIOD` | 400 ms | Overlay refresh |
| `IDLE_PERIOD` | 250 ms | Idle watch looks at most this often while the screen changes |
| `IDLE_STEP` | 20 ms | Least delay to a look the heat asked for |
| anti-spin | 10 ms | `next_wake` never returns a deadline at or before the last tick; it returns last tick + 10 ms |

## on_burst

```
burst ─► app.feed ─► events
           │
 sprites? (painted || scene non-empty || modal)
   no ──► host_stale = true; out += burst                  (pass-through)
   yes ─► fresh_host
          [host & app in ground, host not in sync update] out += BSU
          [painted && burst scrolled into scrollback]
               leaving(events, base, host) = Some(n):
                    repair host to `kept` (top n rows from base)
               None: repair(host, base); painted = false
          body = burst, minus a trailing ESU that closes the app's own update
          out += body; host.feed(body)
 changed_rows = rows where app grid != base (all on size change)
 observe(events)  -> frames.update, widgets.touch, shift_sprites, `frames` event
 paint(now, out)  -> compose + repair
 [split ESU] out += ESU; host.feed(ESU)
 close_sync       -> ESU if we opened an update the app does not hold
 base updated (changed rows, or clone on size change)
 emit `screen` {rows}, `cursor`, `text`; watch_idle; settle_waits
```

Details:

1. `leaving` returns the number of top rows the burst sends to the host
   scrollback when its only events are main-screen scrolls into
   scrollback (`Scroll { dy < 0, scrollback: true }`), titles and bells,
   and fewer than the screen height. Those rows are unpainted before
   the burst so sprites never enter the scrollback; the other rows
   scroll with their sprites and are repaired after. Any other event
   (region scroll, insert, delete, clear): `repair(host, base)`, all
   unpainted.
2. Synchronized update: opened (`BSU`) only when sprites are up, both
   models are in ground state, and the host is not already in one.
   When the burst ends with `ESU` closing the app's own update, the
   repair is inserted before that `ESU` (inside the app's update), then
   the `ESU` is written. If the `ESU` would not close an open update,
   it is written with the body.
3. Nothing is injected while `app` or `host` is inside an escape or
   UTF-8 sequence: `paint` returns early if `!app.in_ground()`; the next
   burst completes it.

## paint

Called by `on_burst`, `on_tick`, `on_resize`.

1. Refresh the debug overlay if due; `tick_widgets` (layout, `widgets`
   events, `sync_focus`); `scene.tick_on`; `unpainted |=
   scene.take_dirty()`.
2. Return if nothing can be shown (scene empty, no modal, not painted),
   or nothing changed (`!unpainted && !host_stale`).
3. `fresh_host`; return if `app` is not in ground or the column counts
   differ.
4. Desired grid, by priority:

| State | Desired | `painted` after |
|-------|---------|-----------------|
| `modal` set | app grid with the modal grid laid over at `modal.at` (cells of width > 0); no client sprite | true |
| `Veil::Hidden` | app grid | true |
| `Veil::Told(names)` | composition (or app grid) with `veil::tell` boxes and names | true |
| scene empty | app grid | false |
| otherwise | `scene.compose_with(app grid, frames, composer)` | true |

5. `repair(&mut host, desired, out)`; `injected += bytes`; `unpainted =
   false`; `paints += 1`.

A tick or a requested repaint composes and repairs only if something
changed since the last repair. A static sprite costs nothing at rest
(`static_sprite_costs_nothing_at_rest`, `nothing_is_composed_at_rest`).

## on_tick

`frames.tick(now)` (pool promotion, timeouts); sprites shifted with
their frames; on change: `unpainted`, idle poke, `frames` and `cursor`
events, `text` watch. A first `text` subscriber gets a base taken.
Then `paint`, `close_sync`, `watch_idle`, `settle_waits`.

`next_wake` = min of `scene.next_wake`, `frames.next_wake`,
`widgets.next_wake`, overlay due, idle due (when watched), each wait's
deadline and `last_change + stable`; clamped past the last tick by
10 ms.

## on_resize

`resize(cols, rows)`: `app` and (unless stale) `host` are resized
alike, crop and pad, no reflow; `base` cloned; `unpainted`. Then
`observe` (frames return to the pool), `paint`, `close_sync`, cursor
and text events. A host that reflows its main screen is out of reach
of both models until the program redraws.

## on_exit

`fresh_host`; if `host` is not in ground, feed and write CAN (`0x18`)
to end the sequence; if painted, `repair(host, app grid)`; if `host`
is in a synchronized update (ours or the program's), write `ESU`. The
driver then restores termios ([[pty-host-io]]).

## Events emitted

| Topic | When | Data |
|-------|------|------|
| `screen` | rows of the app grid changed in a burst | `{rows: [y...]}` |
| `cursor` | cursor moved on screen or in its frame | `{x, y, visible, frame, pos}` |
| `frames` | frame list changed | `{frames: [...]}` |
| `text` | per frame on screen, rows whose text hash changed, or origin/rect moved | `{frame, rows, origin, rect}` |
| `idle` | a frame's idleness changed (only frames seen) | `{frame, idle, score, free}` |
| `draw` | sprites removed with forgotten rows or dropped frames | `{removed, frame, rows}` |
| `widgets` | widget info changed | widget info |

`snapshot(topic)` answers `cursor`, `frames`, `widgets`, `idle`;
`resume_events("text")` names every row in view per frame.

## Pointer queries

- `sprite_at(x, y)`: topmost sprite whose box holds the cell, excluding
  `DEBUG_OWNER` and kinds starting with `effect`; `None` while the veil
  is not `Off`. Returns `{sprite, at, x, y, frame, pos, owner, widget,
  layer}` (`owner`, `widget`, `layer` are for the driver).
- `canvas_at(sprite, x, y)`: the cell in the sprite's canvas, if inside
  and inside its usable frame view.
- `mouse_mode()`: from `app.modes()`: `on`, `press_only`, `sgr`,
  `bits`.

## Veil rendering

`veil::tell(grid, boxes, names)`: each owner's boxes get a background
tint from `TINTS = [52, 22, 53, 23, 58]` (256-colour indices, never
blue), in owner-id order; each owner's name, padded with one blank on
each side, is laid at its top-left box in `veil::mark()` (bold, fg 15
on bg 4), moved left to fit the screen, `?` when unnamed. Names are
laid last. `boxes()` computes each sprite's screen rect cut to the
screen and to its frame view. See [[hotkey-focus-grab]].

## Pitfalls

- Any byte written to the host outside `out` breaks the `host` model.
  Engine code that writes must use `inject` (feeds `host`).
- `host_stale` means `host` was not fed: read through `host()`, and
  call `fresh_host` before feeding it.
- A burst that ends mid-sequence leaves the repair pending; tests feed
  split sequences (`no_injection_inside_a_sequence`).
- The driver appends a mouse-mode sequence after `on_burst` when the
  burst contains `ESC [ ?` ([[driver-loop#Output from the program]]);
  it is not fed to `host`.

## Tests

`rust/ptyrc-server/src/screen_tests.rs`, with a `Rig` holding an engine
and a real `Vt` playing the host; `Rig::check` asserts the invariants
after each step. Notable: `transparent_without_sprites`,
`repair_is_inside_one_update`, `repair_goes_inside_the_apps_update`,
`no_injection_inside_a_sequence`, `sprites_stay_out_of_the_scrollback`,
`a_scroll_unpaints_only_the_rows_that_leave`,
`animation_cost_follows_changed_cells`, `wake_deadlines_do_not_spin`,
`exit_leaves_the_host_clean`, `resize_forgets_painted_sprites`,
`host_colours_set_at_run_time_remix_in_one_repaint`, `bench_burst_path`,
`speed_200x60`.

`glyph_tests.rs`: every string member of drawing requests is fed
hostile text; the host bytes must hold no control character, no escape
sequence but the painter's own, no hidden character
(`sprite_text_is_glyphs_only`, `widget_text_is_glyphs_only`,
`glyph_members_refuse_controls`).

Run: `cargo test -p ptyrc-server screen_tests` ([[build-test-lint]]).

## See also

- [[rendering-repair]] — `repair` and the vt models
- [[driver-loop]] — who calls the hooks and writes `out`
- [[scene]], [[layers-compose]] — what is composed
- [[frames]] — frames observed per burst
- [[widgets]] — widget layout ticked in `paint`
- [[hotkey-focus-grab]] — modal pop-up and veil
