# Shipped store apps

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

`plugins/store-apps/` holds ptyrc's own apps as store app trees: 29
apps, 22 scripts (JavaScript on the QuickJS interpreter) and 7 Rust
apps (built to wasm). Each tree `NAME/` is origin `ptyrc/NAME`, tier
`shipped`: found without `ptyrc store add`, never fetched, updated or
removed by the store. They replaced the Python client apps (their
"twins") and are the models for new apps.

Sources: `plugins/store-apps/README.md`, `plugins/store-apps/*/ptyrc-app.toml`,
`plugins/store-apps/_shared/{js,rust}/`, `rust/ptyrc-cli/tests/store_apps.rs`,
`rust/ptyrc-store/README.md` ("Shipped"),
`plan/sessions/22112026-01-migration/{rules.md,twins-removal.md}`.

## Catalogue

Columns: language; surface and default frame (`[app] surface`,
`[app] frame`; absent = the launcher's default, see [[app-manifest]]);
options count (`[options]` entries); permissions declared in
`[permissions]`; options carrying `needs`; cases (`tests/*.args`).

| app | lang | surface / frame | one line (manifest `summary`) | opts | permissions | `needs` | cases |
|---|---|---|---|---|---|---|---|
| `ask` | JS | widget / raw, `wait = true` | A question in a widget, the answer to the caller. | 7 + `[args]` | — | — | 12 |
| `bricks` | JS | frame / largest | Brick breaker game that plays alone. | 7 | shape, keys-arrows | `grab`: keys-arrows | 7 |
| `cat` | Rust | frame / largest | Cats on the text; they sleep when nothing moves. | 8 | shape, words, pointer | `hunt`, `all`: pointer | 10 |
| `clock` | JS | widget / raw | A clock in a quiet room of the screen, from HH:MM to a dial. | 4 | clock | — | 11 |
| `confetti` | JS | frame / — | Pops of confetti, behind the text, where it does not change. | 9 | shape | — | 7 |
| `fire` | JS | widget / raw | A fire in a quiet room of the screen, from a candle to a hearth. | 7 | front-widget | `all`: front-widget | 7 |
| `fishes` | JS | frame / largest | Fishes hides behind the text. | 6 | shape | — | 7 |
| `flock` | Rust | frame / largest | Starlings dance before a sunset, behind the text. | 14 | shape, pointer | — | 13 |
| `flower` | JS | frame / largest | Flowers planted next to a word of the screen. | 3 | shape, words, front, text | `anywhere`: text | 10 |
| `gallery` | JS | widget / raw, `assets = "pictures/"` | Framed pictures, hung one after the other. | 11 | files | — | 13 |
| `git` | JS | widget / raw | A repository in widgets: head, status, log, pulse. | 16 | probe-git, clock, files | — | 21 |
| `globe` | JS | widget / raw | A snow globe in a quiet room of the screen, shaken now and then. | 7 | — | — | 8 |
| `life` | Rust | frame / largest | Conway's game of life in Braille, behind the text. | 10 | shape, pointer | `cursor`, `all`: pointer | 14 |
| `marks` | JS | frame / active | Highlight the matches of patterns. | 4 + `[args]` | shape, front, words | `demo`: words | 8 |
| `minimap` | Rust | frame / largest | The text of a frame in Braille, the view marked. | 8 | shape, text, front, keys-send | `demo`: keys-send | 12 |
| `monitor` | JS | widget / raw | Load, logins, open ports and disks in widgets. | 5 | probe-system, clock | — | 13 |
| `note` | JS | widget / raw | A file as a sticky note; -i: one to write on. | 9 + `[args]` | files, files-write | — | 12 |
| `pace` | JS | widget / raw, `assets = "words/"` | Keys a minute, and the words typed most. | 11 | keys-read, shape, text, clock, storage, files | `words`, `bars`, `all`: shape, text, clock, storage | 12 |
| `pond` | Rust | frame / largest | Still water behind the text, rings that break against the words. | 13 | shape, pointer, clock | — | 15 |
| `rain` | JS | frame / raw | Quiet rain behind the text. | 2 | — | — | 4 |
| `sand` | JS | frame / — | A thin stream of sand piles on the text of an idle pane. | 6 | shape, clicks-grab | `bomb`, `all`: clicks-grab | 9 |
| `shore` | Rust | frame / largest | A beach behind the text, from above: waves, their lace, a tide. | 12 | shape, pointer | — | 10 |
| `snake` | JS | frame / largest | A snake that plays alone between the words. | 6 | shape, keys-arrows | `grab`: keys-arrows | 9 |
| `snow` | JS | frame / raw | Snow; --cover: it lies on the text and melts where it changes. | 6 | — | — | 6 |
| `stars` | Rust | frame / largest | A night sky behind the text: a crossing moon, grass in a breeze. | 14 | shape, pointer, clock | — | 14 |
| `tank` | JS | widget / largest | Fishes in one widget, a bowl to a tank. | 5 | — | — | 5 |
| `timer` | JS | frame / raw | Countdown, pomodoro, an hourglass that empties on time. | 12 + `[args]` | keys-grab, front-widget, clock | `until`: clock; `modal`: keys-grab, front-widget | 15 |
| `train` | JS | widget / raw | The land going by a train window. | 15 | clock, front-widget | `all`: front-widget | 15 |
| `window` | JS | widget / raw | A house window on a landscape, by day and by night. | 14 | clock, front-widget | `all`: front-widget | 16 |

`[app] random` (draws of the manager menu's random app; `[]` never
drawn, absent drawn bare): absent for `cat`, `clock`, `rain`, `snow`;
`[]` for `ask`, `marks`, `note`; `sand` `[["--now"]]`; `flower`
`[["-a"]]`; `timer` `[["5m"], ["5m","-a"]]`; `monitor` `[[],
["--merged","--cycle","3"]]`; the rest `[[], ["-a"]]`.

`rain`, `sand`, `snow` are thin wrappers over the native effects of
[[draw-ext]] (one `draw.put {effect: {name, params}}` in `init`, seed
from `random(4)`).

## Anatomy of a tree

```
NAME/
  ptyrc-app.toml    [app] id = "NAME" (must equal the directory), version, summary,
                    license, api = 1, script = "app.js" | rust = "src/lib.rs",
                    rustc = "1.88" (Rust), surface, frame, random, assets, wait;
                    [permissions] name = "reason"; [options]; [args]
  LICENSE.txt       the repository's GPL text, byte for byte (one git blob)
  app.js            script entry (JS) — or Cargo.toml, Cargo.lock, src/lib.rs (Rust)
  x.js, x.tests.js  a module and its tests; tests.js re-exports them
  tests.js          unit tests: exported test_* functions (`ptyrc dev test --unit`)
  twin.js | src/twin.*  reference data generated from the Python twin
  tests/CASE.args   the words after `ptyrc dev test NAME/`
  tests/CASE.txt    the expected report (`--cases --bless` writes it)
  tests/*.screen, *.json, ...  inputs named by cases (--screen, --probe)
  pictures/, words/ assets ([app] assets)
```

Manifest keys are documented in [[app-manifest]], options in
[[app-options]], permissions in [[permissions]]. Script API: `sdk/js/ptyrc.d.ts`
([[sdk-js]]); Rust: `sdk/rust/ptyrc-app` ([[sdk-rust]]); widgets via
`ptyrc/deck` ([[sdk-deck-canvas-sight]]); protocol `sdk/template/PROTOCOL.md`
([[sdk-overview]]).

Rust tree specifics: `Cargo.toml` with its own `[workspace]` (not a
member of the repository workspace), `crate-type = ["cdylib"]`,
`ptyrc-app = { path = "../../../sdk/rust/ptyrc-app" }` (for `cargo
test` only; the store builds `src/lib.rs` with `rustc` and its own
SDK copy); `Cargo.lock` committed; `[app] rustc = "1.88"` floor. A
local `target/` may exist from `cargo test`.

Model apps per feature (README list): `confetti` (sprites, effects,
own clock), `sand` (effect, pointer relayed, permission by option),
`clock` (deck, size variants, wall clock, zone, option refused in
`init`), `snake` (arrow grab by option), `timer` (modal by option,
click on its own widget), `ask` (keyboard, result to caller), `gallery`
(several widgets, assets, files), `train` (pure scene 24 fps), `note`
(files written with `ifMtime`), `life` (Rust model: braille canvas,
`Sight`), `minimap` (`frame.text`, `screen.find`), `cat` (Rust,
batches, `draw.list`, `idle`), `pace` (`keys-read`, storage), `git`
(`probe.git`), `monitor` (`probe.system`; [[probe]]).

## `_shared/`: family code

One source copied into every tree that uses it, so each tree stays
self-contained; the store and runner know nothing of `_shared` (not an
app: no manifest, a name the store refuses).

| source | copies (tenants) | content |
|---|---|---|
| `_shared/js/digits.js` | `clock`, `timer` | big-digit fonts |
| `_shared/js/reef.js` | `fishes`, `tank` | the reef |
| `_shared/js/arcade.js` | `snake`, `bricks` | arcade helpers |
| `_shared/js/twister.js` | `snake`, `bricks`, `gallery`, `train`, `window` | Python's `random.Random` (Mersenne Twister), so draws for a seed match the twin |
| `_shared/js/foot.js` | `ask`, `note` | the twin's `ui.foot` |
| `_shared/js/rows.js` | `git`, `monitor` | `fit`, `items`, `table` |
| `_shared/js/sky.js`, `strip.js` | `train`, `window` | the twin's `_sky`, `_strip`; `strip.js` needs `sky.js` beside it |
| `_shared/rust/grid.rs` | `flock`, `pond`, `shore`, `stars` | `Grid`, `Dots`, `DOTS`, `noise`, `clear`, `walls_of`, `phase_of` |
| `_shared/rust/sky.rs` | `flock`, `stars` | `Sky`, `breeze` (needs `grid`, `twister`) |
| `_shared/rust/twister.rs` | `flock`, `pond`, `shore`, `stars`, `cat` | `random.Random` incl. `gauss` |

Rules:

- JS: copied anywhere in a tree (`NAME/x.js`, `NAME/lib/x.js`); any
  file of a tree named as a `_shared/js/` file is its copy and must be
  identical byte for byte. `_shared/js/*.tests.js` are not copied; the
  harness runs them once in a tree of their own.
- Rust: copied as `NAME/src/x.rs`, declared `mod x;`; never `lib.rs`
  or `main.rs`. Files name their dependencies (`crate::grid`) and
  allow `dead_code`. Unit tests inside, run once natively.
- Edit the source in `_shared/`, then `PTYRC_SYNC=1` with the harness
  rewrites every copy; without it a differing copy fails with
  `PATH: not a copy of _shared/X (PTYRC_SYNC=1 copies it)`.

## Twins

The twin of an app is the Python client app of the same name
(`plugins/client-apps/python/src/ptyrc_apps/NAME.py`, [[client-apps-python]];
`tank` is `fishes --tank`). Each store app was migrated to match its
twin's look and behaviour at the twin's default frame
(`plan/sessions/22112026-01-migration/`, one directory per app or
family: `decks-*`, `games-*`, `scenes-*`, `probes-*`, `files-minimap`,
`keys-pace`, `cat-1`, `cat-2`, `wave1-*`). The twins still exist;
`ptyrc app NAME` runs the Python twin while it exists, the store app
is `ptyrc app ptyrc/NAME`. `twins-removal.md` lists what removing each
twin entails (not done).

Twin files are reference data generated by a `twin.py` script in that
session directory, which runs the Python twin; the store app's unit
tests compare against them:

| file | apps | content |
|---|---|---|
| `twin.js` | `ask`, `gallery`, `note`, `timer` | faces/scenarios: per state, size, look, the hashes of the rendered rows |
| `twin.js` | `git`, `monitor` | `STATES` (probe answers), `FACES`, `TRIMS`, `WHOLE`, ... (TZ=UTC) |
| `twin.js` | `pace` | `VIEWS`, `FACES` hashes |
| `twin.js` | `train`, `window` | `CASES` (scene hashes), `SKIES` (exact floats), `DRAWS` (`-r` per seed); pixels to the bit |
| `twin.js` | `snake`, `bricks` | games, rooms, draws |
| `src/twin.rs` | `flock`, `pond`, `shore`, `stars` | digests of the twin's pictures (`Grid::text`) |
| `src/twin.json` | `minimap` | sizes, looks and face hashes |
| `src/twin.txt`, `src/world.txt` | `cat` | look digests; the world step for step |

A colour rounding difference is accepted: `mix` rounds half up, the
twin half to even; cases differing by one colour step are blessed.

## Cases

`tests/CASE.args`: whitespace-split words, `#` comment to end of line,
no quoting (JSON without spaces); the first comment names the Python
test carried. Run in the tree. App options that collide with `dev
test` flags (`--size`, `--at`, ...) go after `--`.

```
ptyrc dev test NAME/ --cases [CASE...] [--bless]
```

Each case prints `ok` or `FAIL` with a diff. A non-zero exit fails
unless the report records it (`ended: exit: N`). A value refused by the
manifest stops before the app with status 2 and the launcher's line
(`ptyrc: --NAME: WHY`), which is the case's report (e.g.
`life/tests/kind`). Deterministic inputs: `--clock ISO` (default
`2000-01-01T00:00:00Z`), `--zone`, `--deny clock`, `--pointer/--press/
--release/--click MS:X,Y`, `--key`, `--focus`, `--paste`, `--resize`,
`--screen T:FILE`, `--probe git=FILE.json`, `--storage DIR`. Widgets
are not placed before 1000 ms nor for 1 s after a resize; a larger
variant after 2 s. `--timing` is never used in a case. Details:
[[cli-dev]], [[box-headless]], [[app-template]].

## Harness, build, ship

```
cargo test -p ptyrc-cli --test store_apps                 # every tree
PTYRC_STORE_APP=NAME cargo test -p ptyrc-cli --test store_apps
PTYRC_BLESS=1 ...     # --cases --bless
PTYRC_SYNC=1 ...      # rewrite _shared copies
```

Per tree (`rust/ptyrc-cli/tests/store_apps.rs`): `ptyrc dev check`;
`ptyrc dev vet` as the registry builder; id equals the directory;
`LICENSE.txt` equals the repository's; `_shared` copies identical; each
`random` draw parses against the options; every case against its
`.txt`; `dev test --unit` when `tests.js` exists; `cargo test` for a
Rust app. `_shared/js` tests and `_shared/rust` tests run once. Needs
`sdk/js/interp/build.sh` (else script apps skipped, or fail with
`PTYRC_REQUIRE_JS=1`) and `rustc` with the wasm target (else Rust apps
skipped, or fail with `PTYRC_REQUIRE_RUSTC=1`). Cases use
`target/release/ptyrc-box` when newer than the debug one; `PTYRC_BOX`
names another.

Lookup ([[store-install-sync]]): `$PTYRC_STORE_APPS` if set (absolute);
else `plugins/store-apps/` of the first ancestor of the program's
directory (a checkout); else `<data>/ptyrc/shipped/` (an installed
ptyrc). A Rust app is built on demand from the tree into
`<cache>/ptyrc/shipped/NAME/` (keyed by a hash of its files, `PTYRC_APP`
and ptyrc's version) at `ptyrc app`; an installed release is meant to
carry `app.wasm` beside each tree. `scripts/install.sh` does not
mention shipped trees (how a release installs them: not verified).
Grants go in `permissions.toml` under `[app."ptyrc/NAME"]`
([[permissions]]).

## Moving or writing an app (README rules, condensed)

1. Tier: a script, unless every cell of a frame-sized picture is
   computed each tick (then Rust).
2. Manifest: `surface` as small as possible (`frame` for an effect on
   the pane, `widget` for a deck); permissions as low as possible; a
   permission one option alone needs goes in that option's `needs`,
   never the default set; `keys-arrows` is amber (unticked in the
   pop-up). No `seed` option (the launcher's `--seed`); no launcher
   options (`--frame`, `--front`, `--back`, `--prefer`, `--alpha`,
   `--border`, `--wait`). `--no-X` of the twin becomes `X = { type =
   "bool", default = true }`. A rule the manifest cannot express is
   checked in `init`: `exit(2)` with a log line.
3. Code: export pure parts so `tests.js` drives them on its own clock;
   session time is `tick(now)`, wall time via `clock.*` and
   `period(until(unixMs, 1000))` to tick on the second. Colours are
   numbers. `subscribe` only adds topics. Dense integer keys: arrays.
4. Rust: draws through `&mut impl Dice` seeded from `Host`; steps
   counted from `now_ms`, never one per tick; cost measured on 200x60
   with the release runner against `tick-ms` 50 ms (`life`: 1.1 ms,
   3.6 ms with `-a`).
5. Tests: every twin test carried as a unit test or a case.
6. Live check without a human: a headless driver with private `XDG_*`
   directories under `temp/`, `PTYRC_STORE_APPS`, `PTYRC_BOX`,
   `PTYRC_JS`; `ptyrc -s s app ptyrc/NAME`; `ptyrc -s s shot --ansi
   --sprites --no-cursor`. Pre-answer the pop-up via a private
   `permissions.toml`, never the user's.

See [[writing-an-app]] for a full walk-through.

## Divergences

- README, "A case": "a tree's `test.sh` calls it"; no tree under
  `plugins/store-apps/` contains a `test.sh` (the template has one,
  [[app-template]]).

## See also

- [[gallery]] — how these apps look to a user
- [[client-apps-python]] — the twins
- [[draw-ext]] — effects behind `rain`, `sand`, `snow`
- [[probe]] — data behind `git`, `monitor`
- [[store-overview]], [[store-build]], [[store-install-sync]] — the store side
- [[sdk-overview]], [[writing-an-app]] — how to write one
