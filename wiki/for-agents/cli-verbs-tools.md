# CLI verbs and tools

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

The one-shot client verbs of `ptyrc`: each opens a connection to a
driver ([[cli#Session selection]]), sends one or a few requests, prints
the result, and exits. Also the long-running client tools (`show`,
`attach`, `grab`, `--watch`), replay of tapes, and what is linked into
the binary.

Sources: `rust/ptyrc-cli/src/verbs.rs`, `rust/ptyrc-cli/src/tools.rs`,
`rust/ptyrc-cli/src/replay.rs`, `rust/ptyrc-cli/src/plugins.rs`,
`rust/ptyrc-cli/src/apps.rs`, `rust/ptyrc-cli/tests/{tools,tapes,driver,errors}.rs`.

## Common conventions

- `-f, --frame FRAME`: default `raw`. A string that parses as `u32` is
  sent as an id, otherwise as a name (`active`, `largest`, `quietest`,
  `idle`, or a frame key) (`frame_value`). Unknown: `no-frame`, status
  4, hint listing frames and names ([[errors#Hints]]).
- `--json`: the raw result object, compact, in place of the table.
- Errors of the driver map to statuses by `RpcError::exit_status`
  ([[errors]]).
- Positions: 0-based `X,Y`, x right, y down.

## Screen verbs (`verbs.rs`)

| verb | request | output / status |
|---|---|---|
| `text [-f F] [--ansi]` | `screen.text {frame, ansi}` | lines; with `--ansi` each line ends `ESC[0m` |
| `text [-f F] --shape [--word W]...` | `screen.shape {frame, words}` | `#` per inked cell, space per blank; each W shown where it stands. `--shape` conflicts with `--ansi`; `--word` requires `--shape` |
| `find [-E] [-i] [-k] [-f F] PATTERN` | `screen.find {pattern, regex, ignore_case, known, frame}` | `frame ID at X,Y  screen SX,SY  TEXT` (or `off screen`); status 1 without a match, silent |
| `cursor` | `screen.cursor` | `X,Y[ hidden]  frame ID` |
| `wait [PATTERN] [-E] [--gone] [--stable MS] [--idle] [--timeout MS] [-f F]` | `screen.wait` | status 0 matched; 1 timed out |
| `frames [-w] [-a]` | `frame.list` | table; `--watch` reprints on topic `frames` |
| `widgets [-w]` | `widget.list` | table; `--watch` prints one line per `widgets` event |
| `heat [-f F] [-c]` | `frame.heat {frame}` | rows of digits `9` free/still … `0` busy; `--classes`: `h` hot, `t` static text, `p` panel, `.` free |
| `idle [-f F]` | `frame.idle {frame}` | `SCORE idle\|busy (free FREE)`; status 0 idle, 1 busy |

`find -k/--known`: also search what the frame remembers outside its view
([[frames-dynamic]]).

`wait`:

- Needs at least one of PATTERN, `--stable MS`, `--idle`; else status 2
  `wait: nothing to wait for`.
- Params: `frame`, `timeout_ms` (default 5000), and as given `pattern`,
  `regex`, `gone` (requires PATTERN), `stable_ms`, `idle: true`.
- `--idle`: the frame is idle (80 % static for 10 s, [[heatmap]]).
- Timeout: `result.matched != true` → status 1, message `wait: timed out
  after N ms: "PAT" is not shown` (or `is still shown`, `the frame is
  not idle`, `the screen is still changing`), hint `see the screen:
  ptyrc text; wait longer: --timeout MS; a pattern: -E`.

`frames` table columns: `ID KIND STATE RECT ORIGIN EXTENT IDLE KEY`.
`STATE` gets a `-` suffix when not `usable`; `RECT` is `WxH+X+Y`; `IDLE`
is the percentage, `*` when `is_idle`; `KEY` is followed by ` [preset]`
when a preset supports it. Without `--all`, frames in state `inactive`
are dropped. `--watch` subscribes `frames`, `exit`, ends at `exit` or
when the connection closes.

`widgets` table columns: `ID OWNER TAG STATE VARIANT RECT FRAME BORDER
ASKS TITLE`. `STATE` shows `modal` or `over` for a placed modal widget;
`ASKS` shows `focus` when the widget has the keyboard, else its `asks`
(`loud`, `quiet`) ([[widgets]], [[modal-ask-focus]]).

## `draw` (`verbs.rs`)

Subverbs: `text`, `ext`, `effect`, `exts`, `rm`, `ls`, `clear`. A
sprite made by the CLI has `persist: true`: it outlives the connection
([[scene]]). The created id is printed (`--json`: the result).

Placement flags (`Place`, shared by `text`, `ext`, `effect`):

| flag | default | sent |
|---|---|---|
| `-f, --frame F` | `raw` | `frame` |
| `--at X,Y` | `0,0` | `anchor {at:[x,y], space}`; negatives count from right/bottom |
| `--space view\|frame` | `view` | with `--at` |
| `--near TEXT` | — | `anchor {text, side}` |
| `--side right\|left\|above\|below\|over` | `right` | with `--near` |
| `--auto PREFER` | — | `anchor {auto:{prefer}}` (`top-right`, `bottom`, `any`, …) |
| `--cursor DX,DY` | — | `anchor {cursor:{dx,dy}}` |
| `--layer wallpaper\|back\|front\|hud\|N` | driver's | `layer` (integer if it parses) |
| `--blend normal\|tint` | `normal` | `blend` |
| `--alpha A` | — | `alpha`, 0..1 |
| `-z N` | `0` | `z` |
| `--ttl MS` | — | `ttl_ms` |

Anchor precedence: `--near`, then `--auto`, then `--cursor`, then
`--at`. A bad `X,Y` → status 2 `not a position`. Anchors, layers and
blends: [[scene-spec]], [[layers-compose]].

| subverb | request |
|---|---|
| `draw text [PLACE] [--fg C] [--bg C] [--bold] [--opaque] ROW...` | `draw.put {..place, content:{rows, style, opaque}}`; a colour that parses as `u8` is a palette index, else a name or `#rrggbb` |
| `draw ext [PLACE] [--id SPRITE] NAME FUNCTION [JSON]` | `draw.ext {..place or id, name, function, params}`; `--id` redraws in place (keeps frame, anchor, layer) |
| `draw effect [PLACE] [--id SPRITE] NAME [JSON]` | `draw.put {..place, effect:{name, params}}`; with `--id`: `draw.update {id, effect}` |
| `draw exts` | `draw.exts`; one line per function `EXT FN  (PARAMS)  DOC`, then `effects: ...` |
| `draw rm ID...` | `draw.remove {id}` each, one connection |
| `draw ls` | `draw.list`; `ID  frame F  WxH  X,Y\|out\|hidden  layer L zZ  KIND` |
| `draw clear` | `draw.clear {all: true}` |

Examples: `ptyrc draw ext shapes circle '{"r":4}'`, `ptyrc draw effect
confetti`. Extensions: [[draw-ext]]; effects: [[effects]].

## `show` (`verbs.rs`)

Live mirror on this terminal until `exit` or the connection closes.
Subscribes `screen cursor size exit`; alternate screen and hidden cursor
(`ESC[?1049h ESC[?25l`), restored on exit. Each redraw is `screen.text
{ansi:true}` written from home; after a change it waits 15 ms quiet to
coalesce a burst. No raw mode, no keyboard handling: ^C is SIGINT with
its default action, and no handler restores the screen modes.

## `attach` (`tools.rs`)

```
ptyrc attach [--detach KEY] [--resize] [--sprites]
```

| flag | default | meaning |
|---|---|---|
| `--detach KEY` | `ctrl+t` | leaving key, not sent; must be a named non-text key (`special_key`), else status 2 |
| `--resize` | off | `session.resize` to this terminal's size, at start and on each local resize |
| `--sprites` | off | include sprites in `screen.text` |

Behaviour:

- stdin must be a terminal, else status 2 (hint: `show`, `send`, `keys`).
- Two connections: one for drawing (subscribes `screen cursor size
  exit`), one (`typist`) for input. Raw mode via
  `ptyrc_server::host::Host::terminal()`, restored on drop and panic.
- A reader thread forwards stdin bytes as `input.send {bytes: base64,
  host: true}` up to the detach sequence; the detach key ends it.
- Each redraw: `session.info`, mode mirroring, `screen.text {ansi, rect:
  [0,0,min(remote,local)...], sprites}`, `screen.cursor`. The remote
  screen is cut at the local size unless `--resize`.
- Mode mirroring (`MIRRORED = [1, 9, 1000, 1002, 1003, 1006, 2004]`):
  the app's cursor-key, mouse, SGR-mouse and bracketed-paste modes
  (`modes_on` from `session.info.modes`) are set on this terminal, so
  arrows, clicks and pastes are encoded as the app expects. Rechecked
  every 5 idle polls of 50 ms (a mode set without drawing sends no
  event); all reset on exit.
- Ends: detach key → `ptyrc: detached from NAME`; `exit`/close →
  `ptyrc: the session ended: NAME`. Status 0.

## `grab` (`tools.rs`)

`ptyrc grab [KEY...] [--escape KEY]`: `input.grab {keys: null|[...],
escape}` (default escape `ctrl+t`; no KEY: all keys), then prints each
`input` event's data as one JSON line. Ends when an event carries
`released`, at `exit`, or on close. The escape key reaches nobody
([[hotkey-focus-grab]]).

## `focus` (`tools.rs`)

`ptyrc focus [ID|TAG]`, `ptyrc focus --none`.

- `--none`: `widget.blur`.
- `ID|TAG` resolved against `widget.list` (`asking`): a number that is
  an id; else the one widget of that tag that asks. None of that tag:
  status 4 `no such widget`; tag present but not asking: status 4 `TAG
  does not ask for the keyboard`; several asking: status 2 with their
  ids.
- `widget.focus {id}` (null: the next one that asks). Result `widget`
  null → status 1, stderr `no widget asks for the keyboard` or `past the
  last widget that asks: no focus`. Else prints `ID TAG: focused`.

## `click` (`tools.rs`)

```
ptyrc click X,Y | --text [-E] [--nth N] PATTERN
            [-b BUTTON] [-m MOD]... [--count N] [--to X,Y]
```

- `--text`: `screen.find {pattern, regex}`, matches with a `screen`
  cell; the `--nth` (from 0) is clicked. None: status 1 `PAT: K on
  screen, no match N`.
- `input.click {x, y, button, mods, count, to?}`. `button`: `left`
  (default), `middle`, `right`, `wheel-up`, `wheel-down`, `wheel-left`,
  `wheel-right`. `-m`: `shift`, `alt`, `ctrl`. `--count 2`: double
  click. `--to X,Y`: drag, released there. Encoded as the app's mouse
  mode wants ([[input-keys-mouse]]).
- Bad cell → status 2 `not a cell`.

## `shot` (`tools.rs`)

```
ptyrc shot [--svg|--html|--ansi] [-f F] [--sprites] [--no-cursor] [-o FILE]
```

- `--ansi`: `screen.text {frame, sprites, ansi}`, lines ending
  `ESC[0m\n`.
- `--svg` (default) and `--html`: `session.info` for host colours
  (`host_colors.fg|bg`, defaults `#e5e5e5` on `#000000`),
  `screen.cells {frame, sprites}`, `screen.cursor`. Cells become
  `Piece`s (runs drawn alike; inverse applied; a wide glyph alone).
  The cursor is an inverse cell unless `--no-cursor` or hidden.
- SVG: font `DejaVu Sans Mono, Menlo, Consolas, Liberation Mono,
  monospace`, cell 8.4 x 18 px (14 px font). HTML: one `<pre>`.
- `-o FILE`: written there; write error → status 5.

## `snap` (`replay.rs`)

`replay::snapshot(client)`: a JSON object without ids or times, equal
for equal tapes:

```
{size, alt_screen, title, cursor:[x,y,visible], text:[lines],
 frames:[{kind,state,usable,rect,origin,extent,key,support}]}
```

`ptyrc snap` prints it pretty (compact with `--json`).

## Replay and tapes

```
ptyrc replay FILE [--name N] [--speed X] [--until T] [--step] [--hold]
             [--no-presets | --presets] [--snap | --check FILE] [--at T,...]
```

A tape is written by `ptyrc run --record FILE` ([[tapes-hands]]).
`Tape::load` failure → status 2, hint `ptyrc run --record`.

| flag | default | meaning |
|---|---|---|
| `--name N` | driver pid (snap mode: `replay-<pid>`) | session name |
| `--speed X` | `1.0` | tape seconds per second; `0`: no waiting; negative/NaN → 2 |
| `--until T` | — | pause at tape time T |
| `--step` | off | start paused; advance with `ptyrc tape step` |
| `--hold` | off | pause at the end instead of exiting |
| `--no-presets` / `--presets` | as recorded (`tape.header.presets`) | presets of the engine |
| `--snap` | off | print snapshots at `--at` times as a JSON array, then exit |
| `--at T,...` | times of `--check` file, else `end+3` | snapshot times |
| `--check FILE` | — | compare snapshots with FILE; status 1 on difference |

Tape time `T`: seconds (`2.5`), `end`, `end+N` (`tape_time`); anything
else → status 2.

Plain mode: `ptyrc_server::replay(config{headless}, Replay{tape, speed,
until, paused: step, hold}, engine factory)`; exit status is the
replay's. Every client verb works on the session.

Snapshot mode (`--snap` or `--check`): the replay runs in a thread,
paused, speed 0, hold; the CLI connects (10 s deadline), for each time
calls `tape.seek {t}` then `snapshot`, adds `t` (rounded to 1 µs), then
`tape.quit`. `--check` diffs with `differ`: one line per differing leaf,
path first (`[0].text[1]: expected "b", got "c"`); arrays of scalars
(a rect, a size) are leaves. At most 40 lines on stderr, then `and N
more`.

`ptyrc tape [VERB]` drives a replay session:

| verb | request |
|---|---|
| `status` (default) | `tape.status` |
| `step [N]` (default 1) | `tape.step {records}` |
| `seek T` | `tape.seek {t}`; `end` from `tape.status.end`; back in time replays from the start |
| `play [SPEED]` | `tape.play {speed?}` (absent: as before) |
| `pause` | `tape.pause` |
| `quit` | `tape.quit`; nothing printed |

Printed: `T / END s  record NEXT/RECORDS  paused|over|playing xSPEED`.

Recorded TUI tapes and their snapshots live in
`rust/ptyrc-cli/tests/tapes/{htop,less,ranger,tmux,vim}.{tape,snap}`,
written by `scripts/record-tapes.sh` ([[scripts]]). `tests/tapes.rs`
runs `ptyrc replay X.tape --check X.snap` for each and asserts frame
properties. A segmentation change that alters a snapshot fails there;
re-record or rewrite the `.snap` with `ptyrc replay X.tape --snap --at
...` deliberately.

## What is linked (`plugins.rs`)

```rust
pub fn tui_support() -> Vec<Box<dyn TuiSupport>>   // tmux, vim, ranger, htop, glances, agent-tui
pub fn draw_ext() -> Vec<Box<dyn DrawExt>>         // shapes, bigtext, sand, rain, snow, borders
pub fn engine(transparent: bool, presets: bool) -> Box<dyn Engine>
```

`engine(true, _)` is `PassThrough`; else `ScreenEngine::new(presets ?
tui_support() : [], draw_ext())`. Order of `tui_support` is precedence.
A new preset or extension crate is added here and in the crate's
`Cargo.toml` ([[plugin-api]], [[tui-support]], [[draw-ext]]).

## Tests

- `tests/tools.rs`: grab, click, shot, attach.
- `tests/tapes.rs`: record, replay, `--check`, `tape` verbs.
- `tests/driver.rs`: end-to-end verbs headless and in a pty.
- `tests/errors.rs`: statuses and messages of bad frames, keys,
  colours, anchors, JSON, `wait`.

Run: `cargo test -p ptyrc-cli --test tools` ([[build-test-lint]]).

## See also

- [[cli]] — command tree, session selection, `run`
- [[rpc-methods]] — the requests sent here
- [[tapes-hands]] — tape format, `tape.*` and `input.*` on the server
- [[errors]] — statuses and hints
