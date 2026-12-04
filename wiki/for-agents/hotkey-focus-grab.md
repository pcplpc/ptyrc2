# Hotkey, focus, grab, pop-up, veil

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

Who receives a key typed on the host keyboard. The driver sorts the
stream in a fixed order: the permission pop-up, then the hotkey and the
hide key, then a client's key grab or a focused widget, then the
program. This page gives that order, each state machine, its keys and
timeouts.

Sources: `rust/ptyrc-server/src/hotkey.rs`,
`rust/ptyrc-server/src/focus.rs`, `rust/ptyrc-server/src/grab.rs`,
`rust/ptyrc-server/src/popup.rs`, `rust/ptyrc-server/src/veil.rs`,
`rust/ptyrc-server/src/driver.rs`,
`rust/ptyrc-server/src/driver/asks.rs`, `plan/design.md` ("Hotkey",
"Asking and focus", "Pause")

## Routing order

```
host bytes
  │ hostcolors::Replies::feed        OSC 10/11 replies removed
  ▼
host_or_ask ── pop-up shown? ──► keys named, given to Ask::key; paste dropped
  │ no
  ▼
host_keys   ── hold an unfinished tail 25 ms if a widget is focused or a paste runs
  │ grab::pieces
  ├─ Paste ─► host_paste: flush held ctrl+t;
  │            grab(all keys): each key an `input` event; grab(some): program
  │            focus: `input {widget, paste}`; else program
  └─ Keys ──► host_typed: drop a kitty release left from the last escape
               │ Hotkey::parts(armed = no grab && cfg.hotkey,
               │               hides = not typed by a client)
               ├─ Hide ─► veil_next
               ├─ Pair ─► manager up & nothing focused? end it
               │          else focus_next; none focused -> hotkey_pressed;
               │          neither -> BEL to host
               └─ Keys ─► forward_input
                           sort_mouse (host mouse on)
                           grab?  Grab::sort  -> taken: `input` events
                           focus? sort_keys(escape, close) -> `input` events
                           else as is
                           ▼
                         forward_app -> `input {bytes}` event, on_input, paged,
                                        pty_queue
```

`input.send {host: true}` enters at `host_input`, with
`typed_by_client` set: the hide key is not recognised for it.

## Hotkey (`hotkey.rs`)

| Constant | Value |
|----------|-------|
| `KEY` | `0x14` (ctrl+t); CSI u and modifyOtherKeys forms match via `grab::legacy` |
| `WINDOW` | 350 ms (session clock) for the second ctrl+t |

`Config::hotkey: Option<Vec<String>>` is the command; the CLI gives
`$PTYRC_HOTKEY` split on whitespace, else `<ptyrc exe> manage
--overlay`; none with `--no-hotkey` or `--transparent`.
`Config::hide: Option<u8>`: the key after ctrl+t that hides all; the
CLI gives the single letter or digit of `$PTYRC_HIDE_KEY`, none when
empty, else `h`; none with `--transparent`. A `Hotkey` sorter exists
when either is set (and not transparent).

`Hotkey { held: Option<(Vec<u8>, Duration)>, paired: bool, hide:
Option<u8> }`. `parts(bytes, now, armed, hides) -> Vec<Part>`, `Part`
= `Keys(bytes)`, `Pair`, `Hide`:

| Held ctrl+t? | Next key | Result |
|--------------|----------|--------|
| no | ctrl+t | hold it until `now + WINDOW` |
| yes | ctrl+t, `armed` | `Pair`; the kitty release of the second press is skipped (also at the start of the next read: `paired`) |
| yes | ctrl+t, not `armed` | first goes on; second held (hide may still follow) |
| yes | kitty release of the first press | forwarded, ctrl+t stays held |
| yes | the hide key (legacy form), `hides` | `Hide`; its release skipped |
| yes | other | ctrl+t and the key go on |
| — | not `armed` and no hide | everything goes on untouched |

Keys before a `Pair` or `Hide` in the same read are emitted first as a
separate `Keys` part, so they reach whoever has the keyboard before the
pair; keys after reach whoever has it after.

Timer: when `due()` passes, the loop calls `flush()` and forwards the
lone ctrl+t to `forward_input` (it reaches a grab, a focused widget, or
the program, late). A paste flushes it too.

Pair handling (`Driver::host_typed`):

1. Manager running (`hotkey_app` in the table, not exited) and no
   widget focused → `hotkey_pressed` stops it (`apps.stop`).
2. Else `engine.focus_next`: the next widget of the order is focused.
3. Past the last (or none asks) → `hotkey_pressed`: forget an exited
   manager, then `apps.start(command, name "manage", ...)`.
4. If nothing was focused and nothing started → BEL (`0x07`) to the host.

Armed: no grab held and a hotkey command configured. Not armed under
an `input.grab`; armed while a widget is focused. The hide key works
under a grab (a first ctrl+t is held as well), not in a replay (no
`Hotkey`).

## Grab (`grab.rs`, `input.grab`)

```
pub(crate) const ESCAPE: &str = "ctrl+t";
pub(crate) struct Grab { pub conn: ConnId, keys: Option<HashSet<String>>, escape: String }
pub(crate) struct Sorted { pub forward, pub taken: Vec<(Option<String>, Vec<u8>)>,
                           pub released: bool, pub closed: bool }
```

`input.grab {keys, escape}`:

- `keys`: array of key names (each must round-trip through
  `encode_key`/`name`, else `bad-params` listing `KEY_NAMES`); absent:
  every key.
- `escape`: a named key that is not text (`escape_key`: its `name` has
  more than one character), default `ctrl+t`. Matched by name, so any
  byte form (DECCKM, CSI u) works. It releases the grab and reaches
  nobody; its kitty release is dropped. The answer is `{"escape":
  name}`.
- Refused (`not-usable`) when another connection holds a grab, or when
  a widget is focused.

`Grab::sort(bytes)`: under an all-keys grab, mouse and focus reports
are taken too; each taken key is an `input` event to the grabbing
connection only: `{"key": name|null, "bytes": base64, "grabbed": true}`.
After the escape key: grab dropped, `input {"released": "escape"}`,
the rest of the read goes to the program. A paste under an all-keys
grab is sent key by key; under a partial grab it goes to the program.

`input.release`: drops the caller's grab. A grab also ends when its
connection closes; `app.pause` releases a grab its app held
([[apps-table]]). `widget.focus` is refused while a grab is held.

## Focus (`focus.rs`)

Core state (`Widgets::ask`, `focused`, `order`, `next`) lives in
`ptyrc-core` ([[modal-ask-focus]]); here: escape and close keys, the
requests, and the `released` notices.

| Constant | Value |
|----------|-------|
| `focus::ESCAPE` | `esc` |
| `focus::CLOSE` | `ctrl+x` |

`pub struct Held { conn, widget, escape: String, close: String }`
(empty string: none) is what `Engine::focus()` returns.

Requests:

| Method | Params | Rules |
|--------|--------|-------|
| `widget.ask` | `id`, `quiet`, `escape` (name or `false`), `close` (name or `false`) | unknown member refused; `close` must differ from `escape`; refused by the driver with `escape:false` and no hotkey; `no-sprite` for a widget of another connection |
| `widget.release` | `id` | asks no more; no `released` notice |
| `widget.focus` | `id` (absent: next of the order) | `{"widget": info|null}`; refused under a grab |
| `widget.blur` | — | drops the focus |

While a widget is focused, `forward_input` runs `grab::sort_keys(bytes,
escape, close, reports=false, take all)`: every key is an `input` event
to its connection `{"key", "bytes", "widget": id}`; mouse and focus
reports pass on to their usual path. Escape → `focus_escape` (blur,
reason `escape`); close → `focus_close` (the widget hidden as by
`widget.hide`, reason `close`). The rest of the read goes to the
program. A bracketed paste is one event `{"widget", "paste": text}`.

An unfinished tail of a read (`grab::incomplete`) waits `PARTIAL_KEY` =
25 ms while focused or pasting; then it is taken as whole.

`released` reasons sent as `input {"widget": id, "released": REASON}`
when the focus is lost by no doing of its owner (`sync_focus`):
`escape`, `close`, `hotkey`, `blur` (`widget.blur` or another
focused), `pause` (owner paused), `hidden` (frame forgotten, sprite
removed by another, replay rewound). None for `widget.release`,
`widget.hide`, the owner's own `draw.remove`/`draw.clear`, or its
disconnect (`ended`, `removed_by`).

## Pop-up (`popup.rs`, `driver/asks.rs`)

The driver's own screen asking for permissions an app declares and has
no answer for ([[permissions]]). Pure: `Ask::new(name, key, tier,
declared, entry, shown, review)`, `key(name) -> Option<Outcome>`,
`answers() -> Entry`, `render(cols, rows) -> (Grid, (x, y))`.

| Key | Effect |
|-----|--------|
| `up`, `k` / `down`, `j` | move |
| `home`, `end` | first, last |
| `space` | toggle; unticking a degree unticks those above, ticking ticks those below |
| `enter` | `Outcome::Answered(entry)` |
| `esc` | `Outcome::Cancelled`: nothing written, nothing started |

- Starting ticks: plain-coloured permissions ticked, amber and red
  not; a review (`app.permissions` from `ptyrc manage`) starts from the
  file's answers.
- `MIN_SIZE` = 24x8; smaller screens are refused at the request. The
  box is double-lined, border bold fg 15 on bg 4, title ` name ─ tier
  `, mark ` ptyrc `, centred; the list scrolls with `↑ more`/`↓ more`.
- Queue: `Driver::asks` (one shown at a time). `show_ask` skips
  entries already answered meanwhile and passes the front's render to
  `Engine::modal`; `ScreenEngine::paint` then shows only the app grid
  plus the box, no client sprite. Re-rendered on resize.
- `host_or_ask`: while the queue is non-empty, the host keyboard goes
  only to the pop-up: keys are named (`sort_keys(..., reports=true)`),
  releases and reports skipped, pastes dropped, and keys after an
  answer in the same read are dropped. `input.send {host}` does not
  reach it (it enters below, at `host_input`).

## Veil (`veil.rs`)

`enum Veil { Off, Hidden, Told(BTreeMap<u64, String>) }`;
`next(names)`: `Off → Hidden → Told → Off`.

- Pressed by ctrl+t then the hide key on the host keyboard, whoever
  holds the keys; never by a client.
- `Hidden`: nothing a client drew is shown; `sprite_at` and
  `canvas_at` return none (no clicks, no hover).
- `Told`: each connection's sprites tinted (`TINTS = [52, 22, 53, 23,
  58]`, never blue) and named once at its first box in the driver's
  mark (bold, fg 15 on bg 4): the app identity key, else the app name,
  else `user` for a connection of no app.
- The pop-up stays above any veil state. See
  [[screen-pipeline#Veil rendering]].

## Pitfalls

- The hotkey window and the partial-key wait are in session time:
  `PTYRC_CLOCK_RATE` shortens them.
- A grab's escape defaults to ctrl+t, the hotkey key. Under a grab the
  hotkey is disarmed, so a single ctrl+t releases the grab; with a hide
  key configured that ctrl+t is first held for `WINDOW` (350 ms), so
  ctrl+t then the hide key still hides, and the release comes late.
- `widget.ask {escape: false}` without a hotkey would trap the user:
  refused.
- Bytes inside a bracketed paste never form a pair, an escape or a
  close key.
- After an escape or close key ends a read, `drop_release` makes the
  next read drop a leading kitty release event.

## Tests

- Units: `hotkey.rs` (`twice_in_a_row`, `once_goes_on`,
  `pairs_in_order`, `kitty_keys`), `grab.rs`, `veil.rs`
  (`three_presses`, `each_owner_tinted_and_named_once`), `popup.rs`.
- End to end in `rust/ptyrc-cli/tests/`: `hotkey.rs`
  (`ctrl_t_twice_runs_the_command_then_ends_it`), `focus.rs`
  (`the_pair_focuses_the_widgets_that_ask_then_the_manager`,
  `keys_typed_as_on_the_host`), `hide.rs`
  (`hidden_told_apart_shown_and_never_an_apps`), `popup.rs`
  (`asked_on_the_host_answered_by_it_alone_and_kept`,
  `one_screen_at_a_time_and_a_screen_too_small`), `close.rs`.

## See also

- [[modal-ask-focus]] — the core side of asking and focus
- [[input-keys-mouse]] — key names and splitting
- [[driver-loop]] — the keyboard path in the loop
- [[permissions]] — what the pop-up asks
- [[manage]] — the manager the hotkey runs
- [[apps-table]] — start, stop, pause of the manager and apps
- [[screen-pipeline]] — how modal and veil are painted
