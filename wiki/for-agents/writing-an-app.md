# Writing a store app

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

An ordered walk-through for an agent asked to write a new store app,
in JavaScript or Rust: scaffold, manifest, options, drawing, input,
timers, storage, permissions, tests, twins, vetting, publishing. Each
step names the exact commands and the mistakes that cost time. The
reference behind each step is linked; this page is the order.

Sources: `sdk/template/PROTOCOL.md`, `sdk/template/{script,rust}/AGENTS.md`,
`sdk/rust/ptyrc-app/README.md`, `sdk/js/README.md`, `sdk/js/ptyrc.d.ts`,
`plugins/store-apps/README.md`, `plugins/store-apps/{clock,cat}`,
`rust/ptyrc-cli/src/dev.rs`, `rust/ptyrc-cli/src/dev/{new,app,cases,push,vet}.rs`

## 0. Decide the tier and where the app lives

- Tier: a script unless the app computes every cell of a frame-sized
  picture each tick; then Rust ([[sdk-overview#Two tiers|sdk-overview]]).
  A JS `Canvas.set` costs ~0.7 µs, the tick bound is 50 ms.
- Location:
  - a user's app: any directory, its own git repository, published
    with `ptyrc dev push`;
  - an app shipped with ptyrc: `plugins/store-apps/NAME/`, origin
    `ptyrc/NAME`, tested by the store-apps harness, never pushed
    ([[store-apps]]). Read `plugins/store-apps/README.md` first: it
    fixes the tree layout, the case conventions and the migration
    rules.

## 1. Scaffold

```
ptyrc dev new NAME            # script app
ptyrc dev new NAME --rust     # Rust app, ptyrc-app vendored
cd NAME && ./test.sh          # passes out of the box
```

The last path component is the id (`[a-z][a-z0-9-]{0,63}`); the
directory must be empty or absent; `git init` is run. Read the
generated `AGENTS.md`, then `ptyrc.d.ts` (script) or
`vendor/ptyrc-app/README.md` (Rust), and `PROTOCOL.md`. Details:
[[app-template]].

Rust once per machine: `rustup target add wasm32-unknown-unknown`.

Shipped app: create `plugins/store-apps/NAME/` the same way (or copy a
model: `clock` for a script deck, `life`/`cat` for Rust); for Rust set
`ptyrc-app = { path = "../../../sdk/rust/ptyrc-app" }` in `Cargo.toml`
(no `vendor/`), keep `[workspace]` and commit `Cargo.lock`.
`LICENSE.txt` must be the repository's.

## 2. Manifest (`ptyrc-app.toml`)

Replace every `TODO` (a `TODO` summary, reason or doc is a `dev check`
note and refused at install). Choose:

- `surface`: the least that holds the app. `widget` (default) for a
  deck-only app: a bare canvas is put but never shown. `frame` for
  drawing over the pane it starts on. `screen` only with `screen-wide`
  (amber, asked).
- `[app] frame` (optional): `active` (default), `largest`, `quietest`,
  `idle`, `raw`.
- `wait = true` if `ptyrc app ID` should wait for `app.result`.
- `assets = "assets/"` for files read with `asset.*`.
- `random = [[], ["--opt"]]`: argument sets the menu's random draw may
  use; `[]` never drawn; checked by `dev check`.

Every key: [[app-manifest]]; PROTOCOL.md, Manifest.

## 3. Options and arguments

- `[options]`: `NAME = { type, default?, min?, max?, choices?, short?,
  list?, needs?, doc }`; types `int`, `float`, `bool`, `string`,
  `word`, `pattern`, `file`, `dir`. `[args]`: one positional list,
  `min`/`max` count values.
- `init(args)` gets every option (default filled in; `null` when none;
  `[]` for a list) and positionals by name. A `file`/`dir` arrives as
  `{"file": "f0", "name": "..."}`, never a path.
- Reserved names (never declare): `alpha`, `back`, `border`, `frame`,
  `front`, `help`, `no-wait`, `prefer`, `seed`, `wait`, and `no-NAME`.
  No seed option: `--seed` is the launcher's.
- A rule the manifest cannot express (two options exclusive): check in
  `init`, `log` the reason, `exit(2)`; a case then asserts `ended:
  exit: 2`.
- `needs = ["perm"]`: a permission asked only when the option is given;
  keeps the default grant set small.

Details: [[app-options]].

## 4. Lifecycle skeleton

Script:

```js
import { Canvas, period, call } from "ptyrc";
let canvas;
export function init(args) { canvas = new Canvas(20, 1); period(100); call("subscribe", { topics: ["size"] }); }
export function tick(now) { /* draw from now */ canvas.present({ anchor: { at: [-1, 0], space: "view" } }); }
export function event(topic, data) { /* hand to deck/sight first */ }
```

Rust:

```rust
use ptyrc_app::{App, Canvas, Value, json, period, subscribe};
struct A { canvas: Canvas }
impl App for A {
    fn init(args: Value) -> A { period(100); let _ = subscribe(&["size"]); A { canvas: Canvas::new(20, 1).expect("canvas") } }
    fn tick(&mut self, now_ms: u64) { self.canvas.present(&json!({"anchor": {"at": [-1, 0], "space": "view"}})); }
    fn event(&mut self, topic: &str, data: Value) {}
}
ptyrc_app::app!(A);
```

Rules: no threads, timers, sleeps, fs, network; `println!`/`console`
print nothing (use `log`). Everything a function of `now`, `args`,
`random`. Model: [[sdk-overview#What an app is|sdk-overview]].

## 5. Draw

- One or a few `Canvas`es, `present(place)` after changes (only
  changes are sent). `Cell::default()` / unset is a hole; a space is a
  hole unless it has a `bg`.
- Behind the program's text by default. In front: `"layer": "front"`
  and `front` declared (amber); widgets in front need `front-widget`.
- Widgets: a `Deck` with variants; the driver picks size and place.
  Headless, no widget is placed before 1000 ms.
- Fine pictures: `Braille`, `Half` ([[sdk-deck-canvas-sight]]). A
  `Half` hides the text under it: empty background cells after `draw`.
- Driver effects: `call("draw.put", {"effect": {"name", "params"}})`;
  list with `draw.exts` ([[draw-ext]]).

## 6. Read the screen

- Decide the lowest degree that works: `layout` < `shape` < `words` <
  `text`. Declare it in `[permissions]` with a one-line reason. A lower
  grant never errors: answers come cut, with `"degree"`. Design the app
  to work lowered and say so in the reason.
- Use a `Sight` (shape of one frame, kept by events) rather than
  polling `screen.*` in `tick`. Hand every event to it first.
- `words = { list = [...], why = "..." }` reveals only those words;
  `word` / `pattern` options reveal the user's own.

Table of what each permission opens and what a no gives: PROTOCOL.md,
Permissions; [[permissions]].

## 7. Input

| want | how | permission |
|---|---|---|
| clicks/hover on own widget | deck `click`/`hover` handler | none |
| clicks/hover on own canvas | `layer: "front"` + compare `data.sprite` with `canvas.sprite()` | `front`; behind the text: `clicks` / `pointer` |
| keys of a focused widget | deck `key`/`paste` (widget asks quietly; user focuses with ctrl+t twice) | none |
| arrow keys always | `call("input.grab", {keys: ["up", ...], escape: "ctrl+t"})` | `keys-arrows` (amber) |
| any key grabbed, modal widget | `input.grab`, `widget.show {modal}` | `keys-grab` (red) |
| every key, read-only | topic `input` | `keys-read` (red) |

An act refused in `init` (e.g. `input.grab` → `denied`) throws in JS
and ends the app unless caught; catch `PtyrcError` with `code ===
"denied"` and go on. In Rust it is an `Err`.

## 8. Timers

- `period(ms)`: the only clock; ≥ 33 ms; 0 stops. Re-call to change.
- Count time from `now`, never one step per tick (`life`: generation
  `now_ms * speed / 1000`), so the result does not depend on when
  ticks fall.
- Wall-clock aligned ticks: each tick `period(until(now().unixMs,
  1000))` (Rust `period(clock::until(clock::now()?.unix_ms, 1000))`).
  Needs `clock`; without it `now()` is session time from 1970, UTC.
- Event-driven apps: raise the period when idle, lower it on events
  (`cat` sets `period(SOON)` on each event).

## 9. Storage, files, assets, result

- `storage` permission; ≤ 64 keys, 256 KiB a value, 1 MiB total, 16
  writes a second (with `file.write`). Write within a second of a
  change and in `stop` (headless: at the end of `--for`).
- Files: an option of type `file`/`dir` and `files` in
  `[permissions]`; writing needs `write = true` and `files-write`.
  Guard writes with `text_with_mtime` / `textWithMtime` and
  `if_mtime_ms` / `ifMtime`; `not-usable` means changed since.
- Assets: `[app] assets = "assets/"`; `asset.*` needs no permission.
- Result: `result(value, status)` then usually `exit`; `[app] wait =
  true` for `ptyrc app ID` to wait.

Host-function reference: [[sdk-rust#Host functions (`host.rs`)|sdk-rust]],
[[sdk-js]], [[host-functions]].

## 10. Limits

Defaults: 50 ms per tick/event (ten late in a row: paused 1 s; 2 s:
ended), `init` 2 s, 64 MiB, 1000 calls/s, canvases 4 screens, log
1 MiB. Raise in `[limits]` (`tick-ms` ≤ 200, `init-ms` ≤ 10000,
`memory-mib` ≤ 512, `calls-per-second` ≤ 10000, `canvas-screens` ≤ 16,
`log-mib` ≤ 16); each raise is asked as `limit-time` or
`limit-memory`, and a no means the default. Measure first:

```
ptyrc dev test . --size 200x60 --for 10s --timing     # alone, quiet machine, release ptyrc-box
```

## 11. Test

```
ptyrc dev check                                  # manifest, licence, sizes, Rust build rules, build
ptyrc dev test . --size 80x24 --for 3s --at 0,1s,3s [--screen F] [--deny shape] [-- --NAME V]
ptyrc dev test . --cases                         # every tests/*.args against its .txt
ptyrc dev test . --cases NAME --bless            # write NAME.txt from the run; read the diff first
ptyrc dev test --unit                            # script: test_* of tests.js
cargo test                                       # Rust: #[cfg(test)] natively
./test.sh [--update]                             # all of the above
```

- Write a case per behaviour: the default run, each option, each
  permission denied (`--deny`), each refusal (`init` `exit(2)`, a
  manifest bound), input (`--key`, `--click`), screens (`--screen
  T:FILE`), storage round trips (`--storage-out tests/stored` once,
  then `--storage tests/stored`).
- Ask `--at` times after widget placement delays (1 s, 2 s for a
  larger variant).
- Keep pure logic (faces, world steps) separate and unit-test it;
  test decks in cases. JS code that calls the host takes `call` as a
  parameter so `--unit` can fake it.
- A live check: `ptyrc run -- $SHELL` in one terminal, `ptyrc dev run
  [--NAME VALUE]` in the app directory (rebuilt/restarted on save).
  Without a human: `plugins/store-apps/README.md`, Moving an app, step
  8 (a private driver under `temp/`, `ptyrc -s s shot`).

Format of cases and reports: [[app-template]].

## 12. Twins

The repository uses "twin" in two senses:

- SDK examples: `sdk/js/examples/X` and `sdk/rust/examples/X` (`sand`,
  `snake`, `clockface`, `tally`) implement the same app; their
  `tests/` directories must be identical byte for byte
  (`rust/ptyrc-cli/tests/dev.rs`, `examples()`). If you add an example
  in both languages, write the cases once and copy them.
- Shipped store apps migrated from the Python client apps: the twin is
  `plugins/client-apps/python/src/ptyrc_apps/NAME.py`. The store app
  carries every option and every test of its twin (as a unit test or a
  case, the first comment line naming the Python test), may reproduce
  its output via hash tables generated by scripts under
  `plan/sessions/.../twin.py`, and while the twin exists `ptyrc app
  NAME` runs the twin; the store app is `ptyrc app ptyrc/NAME`. When a
  wave is done the twins are removed (`plugins/store-apps/README.md`,
  At the end of a wave). A brand-new app has no twin.

Shared family code for shipped apps lives in `_shared/js/`,
`_shared/rust/` and is copied into each tree (`PTYRC_SYNC=1` in the
harness writes the copies); edit the source, not the copy
([[store-apps]]).

## 13. Shipped app harness

```
cargo test -p ptyrc-cli --test store_apps                          # every tree
PTYRC_STORE_APP=NAME cargo test -p ptyrc-cli --test store_apps     # one
PTYRC_BLESS=1 ... ; PTYRC_SYNC=1 ...
```

Per tree: `dev check`, id = directory name, `LICENSE.txt`, `_shared`
copies, each `random` draw, the cases, `--unit` if `tests.js`, `cargo
test` for Rust. Needs `sdk/js/interp/build.sh` built (else scripts
skip; `PTYRC_REQUIRE_JS=1` fails instead) and the wasm target (else
Rust skips; `PTYRC_REQUIRE_RUSTC=1`). Cases run faster on
`target/release/ptyrc-box` (`cargo build --release -p ptyrc-box`);
`PTYRC_BOX` names another runner.

## 14. Vet and push (user apps)

```
ptyrc dev vet [DIR] [--out FILE]   # what a registry's builder runs; Rust needs --out
ptyrc dev push --dry-run           # check, build, pack, compare; send nothing
ptyrc dev push [DIR...] [--registry NAME] [--description TEXT]
```

- `dev vet` status: 0 accepted, 1 the app's fault (the archive would
  be evicted), 3 not the app's fault (toolchain, OS profile, I/O).
- `dev push`: no git, no account. The first push of a name stores its
  token in `tokens.toml` (`--show-token` prints it); later pushes reuse
  it. The archive holds text only and the files the app uses; others
  are left out and named (`left out: ...`). It prints `others install
  it: ptyrc store add ID`. `--git` pushes the commit at HEAD on its
  remote instead of an archive.

Details: [[cli-dev]], [[registry]].

## Pitfalls

- Forgetting to pass events to a `Deck`/`Sight`: widgets never update,
  the sight never reads. Hand every event over, then handle `size` and
  `move` yourself.
- Expecting an `unsubscribe`: there is none.
- Drawing in front without `front`: silently behind the text.
- `surface = "widget"` with a bare canvas: never shown.
- An uncaught `denied` in JS `init`: the app ends (status 1).
- Rust `Canvas::text` writes one `char` per cell; leave the cell after
  a wide glyph `None`. JS `text` is width-aware.
- Rust `json!` numbers are `f64`; `v["k"] = x` on a non-object panics.
- `screen.*` never shows sprites (other apps' or its own unless
  `sprites: true` with `text`).
- Calls that read disk (`storage.*`, `file.*`, `clock.*`, `probe.*`)
  inside a `batch`: `bad-request`.
- An app option named like a `dev test` flag (`--size`, `--at`,
  `--zone`): put it after `--` in cases.
- Cases run in parallel: never one case reading storage another
  writes.
- `--timing` in a case: forbidden (wall time varies).
- Editing `sdk/template/*` or `sdk/rust/ptyrc-app/*` changes what `dev
  new` writes only after `ptyrc` is rebuilt (`include_str!`); apps with
  an old `vendor/ptyrc-app` get a `dev check` note.

## See also

- [[sdk-overview]] — the model
- [[sdk-rust]], [[sdk-js]], [[sdk-deck-canvas-sight]] — the APIs
- [[app-template]] — scaffold, cases, reports
- [[app-manifest]], [[app-options]] — the manifest
- [[permissions]] — what each grant opens
- [[cli-dev]] — every dev command
- [[store-apps]] — the shipped apps, harness, twins
- [[cli-store]], [[store-install-sync]] — how users install the result
