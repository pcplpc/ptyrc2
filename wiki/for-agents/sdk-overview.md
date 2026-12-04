# SDK overview

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

A store app is a WebAssembly guest of ABI 1 that the runner
(`ptyrc-box`) loads, drives with callbacks, and connects to the driver
by one function, `call`. `sdk/` holds what an author writes against:
the Rust crate `ptyrc-app`, the JavaScript interpreter and its API,
the app protocol (`PROTOCOL.md`) and the template `ptyrc dev new`
copies. This page is the model common to both languages.

Sources: `sdk/template/PROTOCOL.md`, `sdk/rust/README.md`,
`sdk/rust/ptyrc-app/README.md`, `sdk/rust/ptyrc-app/src/lib.rs`,
`sdk/rust/ptyrc-app/src/ffi.rs`, `sdk/js/README.md`, `sdk/js/ptyrc.d.ts`,
`sdk/js/interp/ptyrc.c`, `rust/ptyrc-box/README.md` (Guest ABI),
`plugins/store-apps/README.md`

## Layout of `sdk/`

| path | what |
|---|---|
| `sdk/template/PROTOCOL.md` | the protocol as an app sees it: permissions, methods, topics, errors, headless, manifest, limits. Copied into every new app |
| `sdk/template/{rust,script}/`, `test.sh`, `tests/` | the template of `ptyrc dev new` ([[app-template]]) |
| `sdk/rust/ptyrc-app/` | the Rust guest crate ([[sdk-rust]]); vendored into Rust apps |
| `sdk/rust/examples/` | `clockface`, `confetti`, `sand`, `snake`, `tally` |
| `sdk/rust/tests/` | the Rust examples built as the store builds them, run headless |
| `sdk/js/ptyrc.d.ts` | the whole script API, typed ([[sdk-js]]) |
| `sdk/js/interp/` | the interpreter guest: QuickJS-ng, `ptyrc.c`, `prelude.js`, `deck.js`, `canvas.js`, `sight.js`, `build.sh` |
| `sdk/js/examples/` | `clockface`, `confetti`, `dots`, `sand`, `snake`, `tally` |

## Two tiers

| | Rust ("native") | Script |
|---|---|---|
| manifest entry | `[app] rust = "src/lib.rs"`, `rustc = "1.88"` | `[app] script = "app.js"` |
| guest module | the app itself, built by `rustc` alone to `wasm32-unknown-unknown` | `ptyrc-js.wasm`, one interpreter for every script app |
| sources | compiled at install / `dev check`/`test`/`run` ([[store-build]]) | every `.js`/`.mjs` of the tree sent in `init` JSON |
| when to use | a picture where every cell of a frame-sized area is computed each tick | anything else (the default) |
| API | `ptyrc_app` crate | modules `"ptyrc"`, `"ptyrc/deck"`, `"ptyrc/canvas"`, `"ptyrc/sight"` |
| unit tests | `cargo test`, native build (`native::serve`) | `ptyrc dev test --unit` (`tests.js`, `test_*`) |

The choice rule is from `plugins/store-apps/README.md` (Moving an app,
step 2): a script, unless the app computes every cell of a frame-sized
picture at each tick.

## The guest ABI in one table

Full spec: [[host-functions]] and `rust/ptyrc-box/README.md`, Guest
ABI. Both SDKs hide it; an app never writes `extern` or `unsafe`.

| exports (guest) | |
|---|---|
| `memory`, `alloc(len) -> ptr`, `free(ptr, len)` | memory the host writes arguments into; 0 from `alloc`: none left |
| `init(ptr, len)` | once, JSON: options, positionals, reserved members |
| `tick(now_ms: i64)` | at the period asked; session time since the app started |
| `event(tp, tl, dp, dl)` | a topic subscribed; data JSON |
| `stop()` | optional; SIGTERM, 500 ms |

| imports (module `ptyrc`) | |
|---|---|
| `call(m, ml, p, pl) -> i64` | one protocol request; answer `(ptr << 32) \| len`, guest frees it; 0: alloc failed |
| `canvas(w, h) -> id`, `cells(id) -> ptr`, `present(id, place, len) -> 0\|1`, `sprite(id) -> i64`, `release(id)` | a cell buffer in guest memory, shown as one sprite |
| `period(ms)`, `log(ptr, len)`, `random(ptr, len)`, `exit(code)` | tick period, log line, host random bytes (≤ 65536 a call), end |

Ten imports. A module imports only those it uses; a module importing
one the runner lacks does not start (`bad-import`).

## What an app is

```
init(args) ──► state lives in the guest ─┬─ tick(now_ms)   every period(ms)
                                         ├─ event(topic, data)  per subscribed topic
                                         └─ stop()          on SIGTERM (500 ms)
           each callback may call(method, params) → result | error
```

- One value of the app lives from `init` to the end. The host calls
  one export at a time, never concurrently; events arrive between
  calls, in order. No thread, no sleep, no timer: `tick` is the only
  clock.
- `init(args)`: every `[options]` value (default filled in; `null`
  when none; `[]` for a list), positionals of `[args]` under their
  name, and `args["ptyrc:manifest"]` (below). Bound 2 s.
- `tick(now)`: only after `period(ms)` with `ms > 0`; under 33 is 33;
  0 stops ticks (default). A period counts from its call. `now` is
  session time in ms (headless: simulated, deterministic).
- `event(topic, data)`: only after `subscribe`. Subscriptions only
  add; there is no unsubscribe. A `Deck` and a `Sight` subscribe on
  their own; the app receives each event once and must hand it to them
  ([[sdk-deck-canvas-sight]]).
- `stop()`: optional; 500 ms. Headless, it runs at the end of `--for`.
- Bounds: `tick`/`event` late past 50 ms, ten late in a row paused 1 s,
  ended past 2 s; `call` 1000/s then `limit`; memory 64 MiB; canvases
  in all 4 screens of cells; log 1 MiB. Raised via `[limits]` up to a
  ceiling ([[app-manifest]], PROTOCOL.md Limits).
- Ends: a Rust panic logs `panic: ...` and traps (`ended: trap`); a JS
  error in a module or `init` ends with status 1; in `tick`/`event`
  a `PtyrcError` is logged once and the app continues, any other error
  ends it. `exit(code)` ends it. Nothing survives the end.

`args["ptyrc:manifest"]` (set by the runner from `--manifest`):
`{"id", "version", "permissions": [{"name", "words"?}], "granted":
[name], "limits": {KEY: N}, "frame"}`. `frame` is the id of the frame
its surface is on at the start; live it is a real id only with
`layout` or above held, else 0; headless always 0. Rust:
`manifest() -> Option<&'static Manifest>`; JS: `manifest()`
(a copy, `null` without one).

## Drawing

Three ways, all on the app's own layer, behind the program's text
unless in front is asked and `front` held:

1. A canvas: a `w × h` cell buffer in guest memory (`Canvas`), shown
   by `present(place)`. The first `present` is a `draw.put`; later ones
   send `draw.update` with only the changed rows; nothing changed,
   nothing sent. `place` holds sprite members except content
   (`anchor`, `frame`, `layer`, `z`, `alpha`, `ttl_ms`, `motion`, ...).
   Dropping/releasing it removes the sprite.
2. A sprite as JSON: `call("draw.put", {...})` (Rust `put`, `text`),
   including driver effects (`{"effect": {"name", "params"}}`,
   `draw.exts` lists them).
3. Widgets: small windows the driver places and sizes from variants
   the app declares (`widget.declare`, `widget.show`, `widget.set`).
   The `Deck` helper keeps them drawn ([[sdk-deck-canvas-sight]],
   [[widgets]]).

Cell model (canvas): glyph (`None`/unset: the cell below shows; a
space is a hole unless `bg` is set), `fg`, `bg` (below / terminal
default / palette 0..255 / RGB), attributes bold 1, dim 2, italic 4,
underline 8, inverse 16, strike 32, blink 64. No per-cell opacity:
`alpha` in the place applies to the whole canvas. Anchor `{"at": [x,
y], "space": "view"}`: a negative `x` puts the canvas's right edge
`-x - 1` columns from the view's last (`-1`: on it); `y` likewise from
the bottom. `"space": "frame"` scrolls with the frame. Other anchors:
`{"text": "word", "side": ...}`, `{"auto": {"prefer": ...}}`,
`{"cursor": {"dx", "dy"}}`.

`surface` (manifest) clips what the app draws: `widget` (default;
widgets only, a bare canvas is put but never shown), `frame` (the view
of the frame it starts on, which it follows), `screen` (anywhere, needs
`screen-wide`). See [[app-manifest]].

## Reading the screen

`screen.*` reads the wrapped program's cells, never sprites (with
`text`, `screen.text`/`screen.cells {sprites: true}` compose the app's
own sprites only). Readings are graded by permission degree: `layout`
< `shape` < `words` < `text`. A reading not held is never an error: it
is answered in the same form, cut to the degree held, with `"degree"`
in the answer (`"none"`, `"layout"`, `"shape"`, `"words"`). An act not
held answers `denied`. Full table: PROTOCOL.md, Permissions and Cut
answers; server side: [[permissions]].

Read on events, not by polling: subscribe to `text` or `screen` and
read when told; `size` is always worth subscribing. A `Sight` does
exactly this for the shape of one frame.

## Errors

Protocol codes: `denied`, `bad-params`, `bad-request`,
`unknown-method`, `no-frame`, `no-sprite`, `not-usable`, `timeout`,
`gone`, `cancelled`, `no-file`, `internal`; host codes `limit`,
`headless`. SDK-made codes: Rust `alloc` (answer not allocated),
`bad-answer` (unparsable answer or missing field), `native` (no host
in a native test). JS: a `PtyrcError` with `code`, `message`, `hint`;
`call` out of memory throws `RangeError`. See [[errors]].

## Host functions

Answered by the runner, not the driver (except `probe.*` which reaches
the driver): `clock.now`, `clock.zone`, `storage.*`, `asset.*`,
`file.*`, `app.result`, `probe.*`. Those that read disk or run `git`
are refused inside a `batch` (`bad-request`). Keys and file names:
1..64 bytes of `[A-Za-z0-9._-]`, not starting with `.`. Both SDKs wrap
them with the same names (Rust snake_case, JS camelCase). Detail:
[[host-functions]], [[sdk-rust#Host functions (`host.rs`)|sdk-rust]],
[[sdk-js|sdk-js]].

## Headless and determinism

`ptyrc dev test` runs the app headless ([[box-headless]], [[cli-dev]]):
session time is an argument, `random` comes from `--seed` (default 1),
the clock from `--clock` (default `2000-01-01T00:00:00Z`). The same
arguments give the same report byte for byte, which is what test
cases compare. Keep every result a function of `now`, `args` and
`random`.

## Divergences

- `sdk/js/README.md` (The interpreter) says the module "imports nine
  functions of `ptyrc`"; `sdk/js/interp/ptyrc.c` imports ten (`call`,
  `canvas`, `cells`, `present`, `sprite`, `release`, `period`, `log`,
  `random`, `exit`), as does `ffi.rs`. `sprite` was added later
  (`rust/ptyrc-box/README.md` names it as the added import).

## See also

- [[sdk-rust]] — the Rust crate, item by item
- [[sdk-js]] — the interpreter and the script API
- [[sdk-deck-canvas-sight]] — the three helper layers in both languages
- [[app-template]] — what `ptyrc dev new` writes; test cases
- [[writing-an-app]] — the ordered walk-through
- [[host-functions]] — the ABI and host functions, host side
- [[box-engine]] — how the runner drives the callbacks and enforces limits
- [[app-manifest]], [[app-options]] — `ptyrc-app.toml`
- [[rpc-methods]] — the driver methods behind `call`
