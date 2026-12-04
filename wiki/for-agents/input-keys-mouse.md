# Input: keys and mouse

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

The codecs of the driver's input side: key names to bytes for
`input.send` (`keys.rs`), bytes to key names for events, grabs and
focus (`grab.rs`), mouse reports read from the host and written as the
program asked (`mouse.rs`), page keys and wheel notches as hints for
frames (`paging.rs`). `hints.rs`, despite its name, builds the hints of
error messages.

Sources: `rust/ptyrc-server/src/keys.rs`,
`rust/ptyrc-server/src/grab.rs`, `rust/ptyrc-server/src/mouse.rs`,
`rust/ptyrc-server/src/paging.rs`, `rust/ptyrc-server/src/hints.rs`,
`rust/ptyrc-server/src/driver.rs`

## Key names (`keys.rs`)

```
pub fn encode_key(key: &str, app_cursor: bool) -> Result<Vec<u8>, KeyError>
pub struct KeyError { pub message: String, pub hint: String }
pub const KEY_NAMES: &str   // the list shown in errors
pub fn base64_encode(bytes: &[u8]) -> String
pub fn base64_decode(text: &str) -> Option<Vec<u8>>
```

Named keys (`app_cursor`: the program set DECCKM, `engine.app_cursor_keys()`):

| Name | Bytes |
|------|-------|
| `enter` | `CR` |
| `tab` | `HT` |
| `esc` | `ESC` |
| `space` | ` ` |
| `backspace` | `DEL` (0x7f) |
| `insert`, `delete` | `CSI 2 ~`, `CSI 3 ~` |
| `pageup`, `pagedown` | `CSI 5 ~`, `CSI 6 ~` |
| `up` `down` `right` `left` `home` `end` | `CSI A/B/C/D/H/F`; `SS3 A..F` (`ESC O x`) with `app_cursor` |
| `shift+tab` | `CSI Z` |
| `f1`..`f4` | `SS3 P/Q/R/S` |
| `f5`..`f12` | `CSI 15/17/18/19/20/21/23/24 ~` |

Composed names:

- `ctrl+<c>`: `a..z` (either case) → 0x01..0x1a; `@ [ \ ] ^ _` → `c &
  0x1f`; `?` → 0x7f; `ctrl+space` → 0x00.
- `alt+<key>`: `ESC` then the named key, or one character.
- Modifiers on special keys (`keys::MODIFIED`, xterm form): prefixes
  in the fixed order `ctrl+`, `alt+`, `shift+`, with at least ctrl or
  shift, on `up down right left home end insert delete pageup pagedown
  f1..f12`: `CSI <code> ; <1+bits> <final>`, bits shift 1, alt 2,
  ctrl 4. Example `ctrl+up` → `CSI 1;5A`, `shift+f5` → `CSI 15;2~`.
  `alt+up` alone is `ESC CSI A`.

Anything else is sent as literal text, except strings plainly meant as
keys, refused with `bad-params` and a hint:

- a known name in another case (`Enter` → "did you mean enter?");
- an alias (`ALIASES`, 17): `return`, `cr` → `enter`; `escape` →
  `esc`; `bs` → `backspace`; `del` → `delete`; `ins` → `insert`;
  `pgup`, `page-up`, `page_up`, `prior` → `pageup`; `pgdn`,
  `pgdown`, `page-down`, `page_down`, `next` → `pagedown`; `backtab`
  → `shift+tab`; `spc` → `space`;
- `f<1-2 digits>` out of range;
- a prefix `ctrl+ alt+ shift+ control+ meta+ ctrl- alt-` with an
  unknown rest (`control+x` suggests `ctrl+x`, `meta+x` → `alt+x`);
- a bare `ctrl+`, `alt+`, `shift+`.

Pitfall: modifier order is fixed. `shift+ctrl+up` is refused;
write `ctrl+shift+up`.

Base64: encode is standard and padded; decode accepts standard or
URL-safe, padding optional; `None` on any other byte or a length of 1
mod 4.

## Key names from bytes (`grab.rs`)

```
pub fn key_len(bytes: &[u8]) -> usize          // re-exported as ptyrc_server::key_len
pub fn name(key: &[u8]) -> Option<String>      // re-exported as ptyrc_server::key_name
pub(crate) fn legacy(key: &[u8]) -> Option<Vec<u8>>
pub(crate) fn is_release(key: &[u8]) -> bool
pub(crate) fn is_report(key: &[u8]) -> bool
pub(crate) fn incomplete(bytes: &[u8]) -> usize
```

`key_len` splits the first key: `CSI` + parameter/intermediate bytes
(0x20..0x3f) + final; X10 mouse `CSI M` + 3 bytes = 6; `SS3 x` = 3;
`ESC ESC [`/`O` … = alt + sequence; `ESC ESC` = 2; `ESC` + one UTF-8
character; else one UTF-8 character or byte.

`name(key)` gives the name `input.send` takes, so a name round-trips
to the same bytes:

1. `legacy(key)`: kitty keyboard protocol `CSI code[:alt];mods[:event] u`
   and xterm modifyOtherKeys `CSI 27;mods;code ~` are first converted
   to legacy bytes (shift 1, alt 2, ctrl 4; caps lock 64 and num lock
   128 ignored; private-use code points and shift+ctrl give none; a
   release event, `:3`, gives none). Then named.
2. One of 27 names (`enter` … `f12`, `shift+tab`), in either cursor
   mode.
3. Modified special keys `CSI n;m X` → `ctrl+alt+shift+<base>` (that
   order).
4. `ESC ESC …` and `ESC <x>` (not `[`/`O`) → `alt+<name>`.
5. ` ` → `space`, 0x00 → `ctrl+space`, 0x01..0x1a → `ctrl+a..z`,
   0x1c..0x1f → `ctrl+\ ] ^ _`.
6. One printable character is its own name (`a`, `A`, `é`).

`is_report`: `CSI <`, `CSI M` (mouse), `CSI I`, `CSI O` (focus 1004):
reports, not keys. `is_release`: `CSI … :3u`. `incomplete(bytes)`:
length of an unfinished tail (lone `ESC`, `ESC [`, an open CSI, an X10
report missing bytes, a cut UTF-8 character).

`pieces(bytes, &mut pasting)` cuts the stream at bracketed paste
markers `CSI 200~` / `CSI 201~` into `Piece::Keys` and
`Piece::Paste { text, start, end }`; `pasting` carries across reads.

Tests: `grab.rs` `names`, `csi_u_and_modify_other_keys_are_named`,
and the sort tests.

## Mouse (`mouse.rs`)

```
pub struct MouseMode { pub on: bool, pub press_only: bool, pub sgr: bool, pub bits: u8 }
pub struct Report { pub code: u8, pub x: u16, pub y: u16, pub release: bool }
pub enum HostMouse { Off, Clicks, Hover }
pub struct Gesture<'a> { pub button: &'a str, pub mods: u8, pub at: (u16,u16),
                         pub to: Option<(u16,u16)>, pub count: u8 }
pub fn parse(bytes: &[u8]) -> Option<(Report, usize)>
pub fn find(bytes: &[u8]) -> Option<usize>
pub fn gesture(mode: MouseMode, g: Gesture) -> Option<Vec<u8>>
pub fn mod_bits(name: &str) -> Option<u8>
pub const BUTTONS: [&str; 7]  // left middle right wheel-up wheel-down wheel-left wheel-right
pub const MODS: [&str; 3]     // shift alt ctrl
pub const HOST_ON, HOST_HOVER, HOST_OFF: &[u8]
```

`MouseMode.bits`: bit 0 mode 9 (X10 presses), bit 1 1000, bit 2 1002
(drags), bit 3 1003 (all moves). `press_only`: 9 alone. `sgr`: 1006.
`drags()`: 1002 or 1003. `set_sequence()` re-emits the program's modes.

`Report.code` is xterm's: bits 0-1 button (3: none), 4 shift, 8 alt,
16 ctrl, 32 motion, 64 wheel. Coordinates 0-based.

| Query | Rule |
|-------|------|
| `press()` | not release, not motion, not wheel |
| `hover()` | motion, no wheel, button bits 3 |
| `button()` | `left/middle/right`, `wheel-*` when wheel, `none` for button 3 |
| `action()` | `wheel`, `release`, `move` (motion, no button), `drag`, `press` |
| `mods()` | names of shift, alt, ctrl held |

Wire forms:

| Protocol | Parse | Encode |
|----------|-------|--------|
| SGR 1006 | `CSI < code ; x+1 ; y+1 (M|m)`; `m` = release; code ≤ 255, x,y ≥ 1 | same |
| X10/normal | `CSI M cb cx cy`, each +32 (+33 for coords); release when button bits 3 and no motion/wheel | release written as button 3; coordinates > 222 cannot be encoded → `None` |

`encode(mode)` returns `None` when the program did not ask: mode off,
a motion without 1002/1003, a move with no button without 1003, a
non-press under mode 9.

`gesture(mode, g)` (for `input.click`): per click (`count` 1..3), a
press; for a non-wheel button not under mode 9: a motion to `to` when
dragged and the program follows drags, then a release at `to` or `at`.
Wheel buttons send the press only.

### Host mouse

The host is asked for mouse reports only while a client listens:

| `HostMouse` | When | Sequence |
|-------------|------|----------|
| `Off` | no listener | on leave: `HOST_OFF`, then the program's `set_sequence()` |
| `Clicks` | a listener of `mouse` | `HOST_ON` = `?1002h ?1006h` |
| `Hover` | a listener of `hover` | `HOST_HOVER` = `?1003h ?1006h`; to `Clicks` writes `?1003l` first |

`sync_host_mouse` applies it when topics change; the host must be
interactive. Listeners are filtered by grants (`Clicks` for `mouse`,
`Pointer` for `hover`, or a narrowed app that showed a widget or front
sprite: `pointable`); an effect told the pointer adds them too
([[server-hosted-apps]]).

`Driver::sort_mouse(bytes)` runs on keyboard bytes when the host mouse
is not `Off`. For each report:

- hover (no button): `hover` event when on a sprite, one more with
  `sprite: null` when it leaves; re-encoded for the program if it asked
  1003.
- otherwise: offered to effects (`nozzles.click`; taken from the
  program if the effect's app holds `ClicksGrab` or is not narrowed).
  Without `mouse` listeners: re-encoded for the program. With them: the
  sprite under the cell (or the sprite held since the press, for
  drags and the release) gets a `mouse` event `{sprite, at, x, y,
  frame, pos, button, action, mods}`; when no client took it, or on no
  sprite, the report goes to the program in its mode, else is dropped.

Malformed reports pass 3 bytes through and parsing resumes.

## input.send and input.click

`input.send {text, paste, keys, bytes, host}`; at least one of `text`,
`keys`, `bytes`, concatenated in that order:

- `text`: UTF-8 as is. With `paste: true` and the program in bracketed
  paste mode: wrapped in `CSI 200~ … CSI 201~`, any `CSI 201~` inside
  removed.
- `keys`: array of names (`encode_key`, cursor mode of the program).
- `bytes`: base64.
- `host: true`: as typed on the host keyboard (hotkey, focus, grab
  apply; the hide key does not); else queued for the program.

Refused in a replay (`BadRequest`) and after the program exited
(`Gone`).

`input.click {x, y, to, button, mods, count}`: `x, y` on screen;
`to: [x, y]` for a drag; `button` from `BUTTONS` (default `left`);
`mods` from `MODS`; `count` 1..3. `not-usable` when the program asked
for no mouse mode, or X10 cannot encode a cell past 222. Hints suggest
the nearest button or modifier name.

## Paging hints (`paging.rs`)

`scan(bytes) -> Vec<(i8, Option<(u16, u16)>)>` on every byte stream on
its way to the program (keyboard, `input.send`, tapes): `CSI 5 ~`
(pageup, dy -1) and `CSI 6 ~` (pagedown, dy 1) with no modifier (caps
and num lock ignored) and not a release (`:3`); wheel up/down reports
with no modifier and not released, with their cell. Each is passed to
`Engine::on_paged`, which tells `Frames::paged` ([[frames]]).

## hints.rs

Error hints shared by every client:

- `METHODS` (73 names): `unknown_method` suggests the nearest.
- `bad_params`: colours (names, `bright-<name>`, `0..255`,
  `#rrggbb`), layers (fixed `wallpaper back front hud`, declared ones),
  borders, anchors, draw extensions and their functions, effects,
  `debug.overlay` names (`frames heat off`), JSON shape, regex.
- `FRAME_NAMES`: `raw active largest quietest idle`.
- `words(WordError)`: `screen.shape` word rules.
- `widget(engine, owner, id, error)`: widget ids and variants.
- `explain(engine, error)`: entry point used by `rpc.rs`.

See [[errors]], [[rpc-methods]].

## See also

- [[hotkey-focus-grab]] — where key names are matched
- [[driver-loop]] — keyboard path and `sort_mouse` placement
- [[rpc-methods]] — `input.*` in the method list
- [[python-pilot]] — client side of `send`, `click`
- [[frames]] — paging hints consumer
