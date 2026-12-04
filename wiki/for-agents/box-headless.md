# ptyrc-box: headless runs and the CLI

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

A headless run executes a guest without a driver: the screen is a
`ptyrc-vt` emulator fed from nothing, a text, timed texts or a tape;
the scene, widgets and frames of `ptyrc-core` answer the drawing and
reading methods as the driver would; session time is an argument; the
result is a deterministic report. `ptyrc dev test` and its `--cases`
are built on it. This page also documents every flag of the
`ptyrc-box` binary.

Sources: `rust/ptyrc-box/src/main.rs`, `rust/ptyrc-box/src/headless.rs`,
`rust/ptyrc-box/src/grants.rs`, `rust/ptyrc-box/src/nozzle.rs`,
`rust/ptyrc-box/README.md`, `sdk/template/PROTOCOL.md` (Headless),
`rust/ptyrc-cli/src/dev/cases.rs`

## Usage

```
ptyrc-box [COMMON] [LIVE] [--script] MODULE [ARGS]
ptyrc-box --headless [COMMON] [HEADLESS] [--script] MODULE [ARGS]
ptyrc-box --unit FILE [COMMON] --script APP.js [ARGS]
```

`MODULE`: a `.wasm` file, or with `--script` the entry `APP.js` (its
directory's scripts ride along, see
[[box-engine#Script apps (`script.rs`)|box-engine]]). `ARGS`: JSON for
`init`, default `{}`; invalid JSON: status 2. `-h`, `--help`, no
`MODULE`: usage, status 2. An unknown `--flag`: status 2. A third
positional: status 2.

Times `T`: milliseconds, or with a unit: `500ms`, `2s`, `1.5s`
(`millis()`: non-negative, finite, rounded to ms).

### Common flags

| flag | meaning |
|---|---|
| `--profile` | apply the OS profile (default); undoes an earlier `--no-profile` |
| `--no-profile` | do not apply it; `ptyrc-box: WARNING: --no-profile: the OS profile is NOT applied` on stderr |
| `--manifest JSON` | the manifest as the driver or `ptyrc dev test` read it: [[box-profile-assets#Manifest view|box-profile-assets]] |
| `--assets DIR` | the tree `asset.*` answers, read before the profile |
| `--script` | `MODULE` is `APP.js`; the guest is the interpreter |

### Live flags

| flag | meaning |
|---|---|
| `--seed N` | `random` drawn as a headless run of seed `N` (integer) |
| `--untimed` | no call late, never paused (`Runner::untimed`); for recording on a loaded machine |

`--seed` is accepted in both modes. Live needs `PTYRC_SOCKET` (else
status 2) and `PTYRC_TOKEN` ([[box-overview#Process model|box-overview]]).

### Unit flag

`--unit FILE`: requires `--script`, refuses `--headless`
([[box-engine#Unit tests (`script::unit`, `unit_with`)|box-engine]]).

### Headless flags

Each of these without `--headless` is a usage error.

| flag | value | meaning |
|---|---|---|
| `--size CxR` | 1..4096 each | screen size; default 80x24 |
| `--for T` | | session time the run lasts; default 1000 ms |
| `--at T,...` | repeatable | times of the screens shown; default: the end. Times past `--for` are dropped |
| `--seed N` | | seed of `random`; default 1 |
| `--json` | | report as one JSON value |
| `--styles` | | text report: under each screen, a grid of its styles |
| `--timing` | | wall time of ticks/events; slow lines; status 1 on a slow call |
| `--tape FILE` | | a tape played under the app; gives the size; excludes `--size`, `--screen` |
| `--screen [T:]FILE` | repeatable | a text file as the program's screen from `T` (default 0) on |
| `--grant NAME,...` | repeatable, comma lists | permissions declared |
| `--deny NAME,...` | repeatable | permissions answered no |
| `--words WORD,...` | repeatable | the words of the `words` permission |
| `--event T:TOPIC:JSON` | repeatable | an event (`JSON` default `{}`) |
| `--key T:KEY` | repeatable | a host key (names of `input.send`; `ctrl+X` lower-cased; `ctrl+t` releases a grab) |
| `--pointer T:X,Y` | repeatable | the mouse moved, no button |
| `--click T:X,Y` | repeatable | left press and release at once |
| `--press T:X,Y`, `--release T:X,Y` | repeatable | left button down, up |
| `--focus T:TAG` | repeatable | focus the app's asking widget of that tag |
| `--paste T:TEXT` | repeatable | pasted text |
| `--resize T:CxR` | repeatable, 1..4096 | the host resized |
| `--clock ISO` | `YYYY-MM-DDThh:mm:ss[.fff](Z\|±hh:mm)` | wall time at 0; default `2000-01-01T00:00:00Z` |
| `--zone NAME` | | local zone: a database name or a POSIX rule (`UTC-2`); default UTC |
| `--storage DIR` | | initial storage: a file a key |
| `--storage-out FILE` | | storage at the end, one JSON object; file created before the profile |
| `--file NAME=PATH` | repeatable, at most 16 | a file or directory, read once, handle `f0`... given to `init` under `NAME` |
| `--write-file NAME=PATH` | repeatable | the same, writable (`write = true`) |
| `--probe git=FILE.json`, `--probe system=FILE.json` | repeatable | the probe's answer |
| `--user-word WORD` | repeatable | a word the user gave |
| `--user-pattern TEXT`, `--user-regex RE` | repeatable | a pattern the user gave |
| `--front`, `--back` | | launcher option: band of sprites and widgets |
| `--prefer P` | | launcher option: widget placement, auto anchors |
| `--alpha A` | 0..1 | launcher option: opacity multiplier |
| `--border B` | | launcher option: widget border |
| `--surface widget\|frame\|screen` | | the manifest's `[app] surface` on the one frame |

Key names (`headless::KEY_NAMES`, `key_bytes`): a single non-control
character, `ctrl+a`..`ctrl+z`, `enter`, `tab`, `esc`/`escape`,
`space`, `backspace`, `up`, `down`, `left`, `right`, `home`, `end`,
`insert`, `delete`, `pageup`, `pagedown`.

## Sequence of `headless_run` (`main.rs`)

1. Read the module (or interpreter and scripts), `ARGS`.
2. Read the screen: `--tape` (`Tape::parse`) or `--screen` files.
3. Grants: `--grant` given: `Grants::new(grant, deny, words)`; only
   `--deny`: every permission of `ALL` but these; neither: `None`
   (the whole session, nothing checked). Add `--user-word`,
   `--user-pattern`, `--user-regex`.
4. `granted`: the held names, or all of `ALL` without grants.
5. `host_fns`: `--clock`, zone database (only when `clock` is
   granted; else `--zone` is checked, unused, a note on stderr),
   `--storage`, `--file`, `--probe`. `--assets`.
6. Create `--storage-out`.
7. Apply the OS profile (`confine`); refused: status 5.
8. `given()`: the `ptyrc:manifest` member (frame forced to `RAW`, 0)
   and the limits granted.
9. `headless::run`; a module that does not load: status 70.
10. Log lines to stderr; `--storage-out` written; the report to
    stdout; status.

Status: the `app.result` status (0 without one); `--timing` with a
slow call and status 0: 1; ended by `exit(0)`: as above; `exit(n)`:
`n` clamped to 1..255; ended by the runner: 70.

## The run (`headless::run`)

`run(wasm, &Options) -> Result<Report, Error>`; `Err` only when the
module does not load.

`Options` (default in brackets): `size` [(80, 24)], `under`
[`Under::Empty`], `args` [`{}`], `duration_ms` [1000], `at` [end],
`events` (delivered whether subscribed or not) [none], `inject`
[none], `grants` [`None`], `seed` [1], `limits` [default], `host`
[`HostFns` with `wall0 = DEFAULT_CLOCK`], `assets`, `launcher`,
`surface`.

`Under`: `Empty` (blank; idle from the start); `Text(s)` (written at 0
from the top left, `\n` a line, escapes interpreted); `Screens(vec[(ms,
text)])` (each from its time: reset SGR, clear, write; topics told as
the driver tells them); `Tape(Tape)`.

Loop:

1. Write the screen of time 0 (texts at 0, tape records with `t /
   1000 == 0`) before `init`.
2. `Runner::load`, `untimed()`. Args get file handles
   (`with_handles`).
3. `init(args, 0)`; then one step: `settle()`, deliver what it told
   (`idle` of a blank screen, `widgets`).
4. `Ticks::new(period, 0)`. Repeat at `now` = the earliest of: next
   tape record, next screen text, next `--event`, next injection, next
   tick, next `--at`, the scene/widgets/idle wake
   (`Headless::next_wake`; past due: now + 10 ms):
   - feed tape records and texts due; apply injections at `now`;
     deliver pending events (from the screen and injections); deliver
     `Options::events` at `now`;
   - tick if due; `ticks.step`; `settle()`; deliver what the step told
     and settle again;
   - at an `--at` time, take the screen (`shot()`: rows as text,
     trailing spaces cut; style runs) and widget-hidden notes.
5. At the end, if not ended: `stop(end)` (500 ms), as SIGTERM.
6. Screens still asked after an early end are taken as they stay.

Determinism: session time never advances during a call; `random` is
seeded; the scene steps on its own clock, so the screen at `T` does
not depend on the other `--at` times. Never `late` nor paused.

### `Tape::parse`

JSON lines. First line: `{"ptyrc": "tape", "version": 1|2, "size":
[c, r]}` (size 1..4096). Then records `{"t": µs, ...}`, `t` never
decreasing: `"o"` (output text), `"ob"` (output base64), `"size"`
(resize). Other records (input, colours, exit) are skipped. Fed at
`t / 1000` ms. See [[tapes-hands]].

## The host (`Headless`)

Implements `Host`: `size()` is the emulator's; `log` prefixes
`{now:>6} `; `random` is xorshift64 from `mix(seed)`.

### Methods answered

`headless::SERVED`: `batch`, `draw.put`, `draw.update`,
`draw.remove`, `draw.clear`, `draw.list`, `draw.ext`, `draw.exts`,
`widget.declare`, `widget.show`, `widget.set`, `widget.hide`,
`widget.ask`, `widget.release`, `widget.list`, `widget.borders`,
`app.list`, `subscribe`, `input.grab`, `input.release`, `input.send`,
`session.info`, `screen.text`, `screen.shape`, `screen.cells`,
`screen.find`, `screen.wait`, `screen.cursor`, `frame.list`,
`frame.get`, `frame.at`, `frame.idle`, `frame.text`, `frame.heat`.
Plus the host functions (`hostfn::is_host`) and `asset.*`
([[host-functions]]).

- Another method of the driver's table (`ptyrc_rules::grants::METHODS`):
  `headless`, `METHOD: not answered without a session`, hint pointing
  to `ptyrc dev run`. A name not in the table: `unknown-method` with
  the nearest name.
- `session.info`: `{"protocol": 1, "server": "ptyrc-box", "size":
  [cols, rows], "headless": true}`.
- `input.send`: keys validated, nothing typed; the report lists `typed
  at T ms: KEYS`.
- `screen.wait`: answered at once (no session time passes): true now,
  else `{"matched": false}`; in a `batch`, a wait not true now is
  `bad-request`. Needs `pattern`, `stable_ms` or `idle`.
- `app.list`: its own entry, `pid` null, `kind` `child`, `me` true.
- `batch {calls}`: each call checked and answered as alone; nested
  `batch` refused; a batch refused as a whole is recorded once.
- `draw.ext`: the six extensions of `headless::draw_ext()`; an unknown
  effect's error hints the known ones.
- `subscribe`: unknown topic (`ptyrc_proto::TOPICS`): `bad-params`
  with the nearest. With grants: a topic not held is subscribed but
  silent (a lack recorded); a closed one is `denied`.
- Topics produced: `screen` (`{rows}` changed), `text` (per frame:
  `frame`, changed `rows`, `origin`, `rect`), `idle` (as the driver's
  `watch_idle`: looks every `IDLE_PERIOD_MS` = 250 ms after a change,
  steps of at least `IDLE_STEP_MS` = 20 ms), `widgets`, `size`,
  `input`, `mouse`, `hover`, events injected.

### The check (with grants)

`Headless::checked` mirrors the driver's handling of a store app
([[permissions]], [[server-hosted-apps]]):

1. Effect flags `pointer`, `bomb` taken out of `draw.put`/`draw.update`
   effect params (`ptyrc_rules::nozzle::take_flags`) and noted on the
   sprite.
2. Own layer and launcher options (`own_layer`, as the driver's
   `own_params`): a new sprite or a `layer` asked goes to the app's
   band `±(2 + 1 % 97)` = `±3`, in front only with `front` (widgets:
   `front-widget` or `front`; a modal widget counts as front);
   `--front`/`--back` override and suppress the lack; `--alpha`
   multiplies `alpha` of new sprites and of updates that set it;
   `--prefer` sets `prefer` of `widget.show` and of `anchor.auto`;
   `--border` sets `border` of `widget.show` and of a
   `widget.declare` that has one.
3. Surface (`--surface`): `ptyrc_rules::surface::clip` sets `frame`;
   a bare sprite under `widget` goes to `NOWHERE` (a report note).
4. Below `shape`: anchors in frame cells put in view cells
   (`lower::in_view`, origin 0,0).
5. `grants::judge`: denied → `denied`, `METHOD: denied`, hint from
   `grants::denied_hint` (names the manifest line when not
   declared), a refused lack recorded.
6. Host functions: `Lowered` and not held → answered lowered, a lack.
   `files-write` decides `file.write`.
7. At `text` or above: answered whole.
8. Below `text`: `lower::plan` with the surface's read frame; `Pass`
   (but fail-closed: a method the table lowers that the plan passes is
   `denied`), `Answer` (marked `degree`), or `Ask` then `Cut::apply`.
   `draw.list` passes through `lower::landing`. Errors of code
   `no-frame`, `no-sprite` lose their hint. The request is recorded
   as lowered (but `session.info`).
9. Under `--surface widget` below `layout`: widget infos at their own
   0,0 (`lower::own_widget`), `draw.list` without the widget sprites.

Without grants, launcher options and surface are not applied:
`--front`, `--prefer`, `--alpha`, `--border`, `--surface` take effect
only with `--grant` or `--deny`.

### Injections (`Inject`)

| injection | effect | dropped when |
|---|---|---|
| `Event(topic, data)` | delivered | not subscribed, or not held |
| `Key(k)` with a focused widget | its escape key: blur, `input {widget, released: "escape"}`; close key: hide, `released: "close"`; else `input {key, bytes, widget}` | — |
| `Key(k)` under a grab | `ctrl+t`: grab released, `input {released: "escape"}`; a grabbed key: `input {key, bytes, grabbed: true}` | — |
| `Key(k)` otherwise | to the program: `input {bytes}` if subscribed with `keys-read` | not heard |
| `Pointer(x, y)` | `hover` on the app's topmost non-effect sprite (own widget or front sprite, else needs `pointer`); effects with `pointer` tuned | no one hears |
| `Press`, `Release`, `Click` | `mouse` events; a release after a press on a sprite is of that sprite; `bomb` effects tuned; a press on a `bomb` effect without `clicks-grab`: lack | no one hears |
| `Focus(tag)` | the app's asking widget of that tag focused | no such widget asks |
| `Paste(text)` | focused widget: `input {widget, paste}`; under a grab: key by key, the rest to the program; else bracketed paste to the program | not heard |
| `Resize(c, r)` | screen resized, then `size` | — |

Bytes in events are base64.

## The report (`Report`)

Fields: `screens: Vec<(ms, rows)>`, `styles: Vec<Vec<StyleRun>>`,
`notes`, `requests: Vec<Request {t, method, params, refused, lowered}>`
(`content`, `frames`, `rows` removed from `draw.*` params), `log`,
`met`, `ticks`, `timing`, `end: Option<Error>`, `lacks: Vec<Lack
{permission, declared, refused, words}>`, `dropped`, `result`,
`storage`, `storage_given`, `storage_written`, `storage_held`,
`written: Vec<Named>`. `Report: PartialEq` ignores timing.

### Text form (`Report::text(styles)`, `Display` without styles)

In order:

```
--- T ms                     one block per screen; rows to the last non-empty one
ROW ...
--- T ms, styles             with --styles: letter grid, then "a: fg=1 bold" legend
refused at T ms: METHOD (CODE)
typed at T ms: KEY KEY
lowered at T ms: METHOD, to the degree D[, N times]
dropped at T ms: WHAT
note: NOTE
note: the screen at T ms has cells in inverse, ..., not seen as text: --styles shows them
refused: P, ... | lowered: P, ...      (Lack::line)
note: declaring less is good: ...       (LESS, once, when a lack is not declared)
result: VALUE (status S)
storage: KEY = "VALUE" | KEY = "VALUE" (given, not written) | KEY removed
files: OPTION written, N bytes
limit met: NAME
ended: ERROR
```

- Style names (`style_name`): `fg=N`, `fg=#rrggbb`, `bg=...`, `bold`,
  `dim`, `italic`, `underline`, `blink`, `inverse`, `hidden`,
  `strike`, `overline`; empty is the default. Letters `a-zA-Z` by
  first appearance, `?` beyond 52.
- Storage values quoted and escaped, cut past 60 characters with `...
  (N bytes)`. `storage` not held and storage given: one line `storage:
  not held: the storage given (--storage, N keys) not used`.
- `Lack::line`: `refused: P, declared and answered no`; `refused: P,
  not declared; the manifest would ask for it: [permissions] P =
  "..."`; `lowered: P, not declared: fine if intended; else ...`.
  For `words`: `[permissions] words = { list = ["w"], why = "..." }`.
- Notes include: a screen file that wraps or scrolls (`fit_note`); a
  widget hidden at a screen past 1 s (`quiet_ms`), with its smallest
  variant; `surface "widget"` sprite shown nowhere; a probe held with
  no fixture.
- `--timing` appends `slow at T ms: tick, X ms` / `slow at T ms: event
  TOPIC, X ms`, then `ticks: N; a tick, wall time: mean M ms, max X
  ms; events: E, max Y ms`. Not in the report otherwise.

### JSON form (`Report::to_json`)

`screens` (`[{t, rows, styles}]`, `styles` a list of `[y, x, w, style]`), `refused`
(`[{t, method, code}]`), `lowered` (`[{t, method, degree, times}]`),
`dropped` (`[{t, what}]`), `notes`, `lacks` (`[{permission,
declared, refused, words, line}]`), `limits`, `end` (string or null),
`result` (`{value, status}` or null), `storage`, `storage_given`,
`storage_written`, `storage_held`, `files` (`[{option, name, size,
text | base64}]`), `ticks`, `tick_ms` (`{mean, max}` or null),
`events`, `event_ms` (`{max}` or null), `slow` (`[{t, call, topic?,
ms}]`). Timing members are always present in JSON.

## Test cases (`ptyrc dev test --cases`)

The box does not read cases itself. `ptyrc-cli/src/dev/cases.rs`
runs each `tests/CASE.args` of an app tree (words split on white
space, `#` comments, no quoting) as `ptyrc dev test . WORDS`, which
starts `ptyrc-box --headless ...`, and compares stdout with
`tests/CASE.txt` (outcomes: same, blessed, failed, missing, differs).
The text report is therefore the compared format; timing stays out of
it. See [[cli-dev]] and [[app-template]].

## Library use

```rust
use ptyrc_box::headless::{Options, run};
let report = run(&wasm, &Options { size: (80, 24), duration_ms: 1000,
    at: vec![0, 500], ..Options::default() })?;
print!("{report}");
```

Public helpers: `headless::key_bytes`, `KEY_NAMES`, `draw_ext()`,
`style_name`, `style_runs`, `SERVED`, `DEFAULT_CLOCK`, `LESS`,
`Tape::parse`, `Report::{text, to_json, lowered, storage_lines,
timing_line, slow_lines}`.

## Divergences

- `plan/.../deck-api.md` says headless `batch` and `widget.ask`
  answer `headless`; both are in `SERVED` and answered.
- README: `--storage-out FILE`; `PROTOCOL.md`: `--storage-out DIR` —
  the latter is the `ptyrc dev test` flag, which writes DIR from the
  runner's JSON file.

## See also

- [[box-overview]] — the binary, modes, exit status
- [[box-engine]] — `Runner`, `Ticks` shared with live runs
- [[host-functions]] — methods served from memory
- [[rules]] — `grants`, `lower`, `nozzle`, `surface` used by the check
- [[cli-dev]] — `ptyrc dev test`, cases
- [[scene]], [[widgets]], [[frames]] — the core that draws the headless screen
- [[vt-emulator]] — the emulator under the app
