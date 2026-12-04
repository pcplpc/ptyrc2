# JavaScript SDK

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

Script store apps are ES modules run by one shared guest,
`ptyrc-js.wasm`: QuickJS-ng compiled to WebAssembly with a C glue
(`ptyrc.c`) that implements ABI 1 and exposes the host to JavaScript.
The API is the module `"ptyrc"` (`prelude.js`) plus three helper
modules; `ptyrc.d.ts` is its typed contract and is copied into every
new script app.

Sources: `sdk/js/README.md`, `sdk/js/ptyrc.d.ts`,
`sdk/js/interp/{build.sh,ptyrc.c,prelude.js,deck.js,canvas.js,sight.js}`,
`sdk/js/interp/quickjs-map-hash.patch`, `sdk/js/interp/NOTICES`,
`sdk/js/examples/*`, `rust/ptyrc-box/src/script.rs`

Helper modules `"ptyrc/deck"`, `"ptyrc/canvas"`, `"ptyrc/sight"`:
[[sdk-deck-canvas-sight]].

## Building the interpreter

```
sdk/js/interp/build.sh      # -> sdk/js/interp/target/ptyrc-js.wasm
```

- Needs `clang` and `wasm-ld` of LLVM 19 or later (C23 `#embed`),
  `curl`, `tar`, `sha256sum`, `patch`.
- Fetches three pinned inputs into `sdk/js/interp/target/cache/`
  (about 122 MB, never committed), each checked by SHA-256, unpacked
  once: QuickJS-ng 0.18.0 source tarball, `wasi-sysroot-34.0`,
  `libclang_rt-34.0` (wasi-sdk 34). A cached file that does not match
  its hash: error "not the pinned file; remove it".
- Applies `quickjs-map-hash.patch` once (detected by a reverse
  dry-run); a patch that does not apply aborts.
- Compiles `quickjs.c`, `libregexp.c`, `libunicode.c`, `dtoa.c` and
  `ptyrc.c` (`-std=gnu23`) for `--target=wasm32-wasip1 -O2 -DNDEBUG
  -D_GNU_SOURCE -fno-exceptions`, in parallel; links as a reactor:
  `-nostartfiles -Wl,--no-entry -Wl,-z,stack-size=1048576
  -Wl,--strip-all -Wl,--gc-sections`, `-lc` and the compiler-rt
  builtins. Output about 1.0 MiB.
- The artefact is not in the repository: built with a release, shipped
  with `interp/NOTICES` beside it.

The patch: in `map_hash_key` of `quickjs.c`, the hash of a number key
(its float64 bits) and of an object/symbol key (its pointer) goes
through the MurmurHash3 64-bit finalizer (`map_hash_mix`) instead of a
product by 3163, which left the low bucket bits zero for integers below
2^21 and aligned pointers. Iteration order is unchanged.

Licences (`NOTICES`): QuickJS-ng MIT; wasi-libc (MIT, with musl MIT,
cloudlibc BSD-2-Clause, dlmalloc CC0); compiler-rt builtins
Apache-2.0 WITH LLVM-exception. The interpreter as a whole:
GPL-3.0-or-later.

Where the runner finds it (`ptyrc_box::script::interpreter_path`):
`$PTYRC_JS`; else `ptyrc-js.wasm` beside the program; else
`../share/ptyrc/ptyrc-js.wasm` from there; else, from
`target/<profile>/` of a source tree, `sdk/js/interp/target/`.
Without it, script tests skip (`script tests SKIPPED`) unless
`PTYRC_REQUIRE_JS=1`. See [[box-engine]].

## The C glue (`ptyrc.c`)

- One runtime, one context, one thread. Imports the ten functions of
  module `ptyrc` (`call`, `canvas`, `cells`, `present`, `sprite`,
  `release`, `period`, `log`, `random`, `exit`) and nothing else.
- WASI functions the libc needs are defined locally, so the module
  imports no WASI: `clock_time_get` returns session time (the `now` of
  the last `tick`, in ns); `random_get` calls `random` in chunks of
  65536; `fd_write` writes to the log; `proc_exit` calls `exit`;
  environment and args are empty; file descriptors fail `EBADF`,
  `path_open` etc. `ENOSYS`.
- Exports `alloc` (`calloc`; `len` 0 → 16) and `free`.
- Canvases: a table of `{id, w, h, ptr}`; cells written directly into
  the host-allocated buffer (16 bytes: scalar LE, fg BE, bg BE, attrs
  LE). `width_of` is the same table as Rust's `width`: `text` skips
  zero-width scalars and advances 2 for wide ones; `fill` steps by 2
  for a wide glyph.
- The natives (module `"ptyrc:native"`, 18 functions): `call`,
  `canvas`, `set`, `fill`, `text`, `clear`, `present`, `release`,
  `period`, `log`, `random`, `mathRandom`, `exit`, `manifest`, `hooks`,
  `cells`, `bytes`, `sprite`. `"ptyrc:native"` resolves only until the
  API is loaded (`SEALED`); after that, no import can reach it.
- The four SDK modules are embedded with `#embed` and compiled only
  when imported.

`init(ptr, len)`:

1. Runtime with `JS_SetMaxStackSize(352 KiB)` (a `RangeError` past it;
   the 1 MiB wasm stack is the runner's own bound).
2. Parse the JSON; take out the reserved members `ptyrc:sources`
   (name → text), `ptyrc:main` (default `app.js`), `ptyrc:manifest`
   (kept as JSON text for `manifest()`), `ptyrc:unit`.
3. Load and evaluate `"ptyrc"` (the prelude), then seal the natives.
4. Load the main module. Unit mode: collect `test_*` exports and
   return. Else read the exports `init`, `tick`, `event`, `stop`; an
   export that is not a function, or none of `init`/`tick`/`event`:
   the app dies with a hint. Call `init(args)` with the rest of the
   JSON.

Each export call runs pending jobs to completion before returning (a
promise chain without end hits the runner's `time` bound). An `async`
export whose promise is rejected counts as its error; a module whose
top-level await is still pending after its jobs: error "a module
awaits what never comes". No promise outlives a call.

Errors (`report`): the text is the prelude's `describe(e)`. Not soft
(module load, `init`, or a non-`PtyrcError`): logged, `exit(1)`. Soft
(`PtyrcError` in `tick`/`event`/`stop`): logged unless identical to
the last logged one, and the app continues.

## Module loading

| specifier | resolves to |
|---|---|
| `"ptyrc"` | the prelude |
| `"ptyrc/deck"`, `"ptyrc/canvas"`, `"ptyrc/sight"` | the embedded modules |
| `"./x.js"`, `"../lib/y.js"` | a file of the tree, relative to the importer, normalized |
| anything else (bare name, absolute, URL) | `no such module` with a hint |
| a path escaping the tree | `outside the app` |
| a file named `ptyrc:native` or an SDK module name | refused: no file answers to those names (`ptyrc.js` is `"./ptyrc.js"`) |

Sources are every `.js` and `.mjs` of the app tree, collected by the
runner (`script::sources(dir)`: 1 MiB, 512 files) and put in the
`init` JSON (`script::init_args`). The reserved members win over app
arguments of the same name.

## The environment

- `Date.now()` is session time (0 at start), the zone UTC; no
  `performance`. Wall clock: `now()` (permission `clock`).
- `Math.random` draws from the host `random` (seeded by `--seed`).
- No `setTimeout`, `setInterval`, `requestAnimationFrame`, `fetch`,
  `XMLHttpRequest`, `WebSocket`, `require`, `process`, `console`,
  `document`, `window`: undefined; `describe` adds a hint naming the
  replacement (e.g. `no timer: ask a period (period(50)) and count in
  tick(now)`).
- Bytes: the engine's `Uint8Array.fromBase64`, `toBase64`, `atob`,
  `btoa`; the prelude defines global `TextEncoder` / `TextDecoder`
  (UTF-8 only, U+FFFD for invalid; `{fatal: true}` throws `TypeError`).
- Limits: the runner's ([[sdk-overview]]). Memory growth refused at
  64 MiB: `InternalError: out of memory`, the app ends.

## Module `"ptyrc"` (prelude.js)

Lifecycle exports: `init(args)`, `tick(now)`, `event(topic, data)`,
`stop()`; at least one of the first three; any may be `async`.

| export | semantics |
|---|---|
| `call(method, params?)` | `JSON.stringify(params)` (absent: empty = `{}`); returns `result`; throws `PtyrcError` on `error`; non-string method: `TypeError` |
| `class PtyrcError extends Error` | `name "PtyrcError"`, `code`, `message`, `hint?` |
| `type Color` | `"#rrggbb"`, `rgb(r,g,b)`, `0..255` palette, `"default"`, `null`/absent = below; else `TypeError` |
| `rgb(r, g, b)` | `0x03000000 \| r<<16 \| g<<8 \| b`, the canvas wire form; faster than a string |
| `class Style(spec)`, `style(spec)` | frozen `{fg, bg, attrs}` checked once; spec `{fg, bg, bold, dim, italic, underline, inverse, strike, blink}` |
| `class Canvas(width, height)` | integers ≥ 1 else `RangeError`; refused by host: `RangeError` with hint "four screens" |
| `canvas.set(x, y, ch, style?)` | `ch` a string (first code point) or a scalar; `""`/0 empties; returns `this` |
| `canvas.text(x, y, text, style?)` | clipped, no wrap; width-aware; returns the `x` after the last glyph |
| `canvas.fill(x, y, w, h, ch, style?)` | rectangle of one glyph; `this` |
| `canvas.clear()` | every cell empty; `this` |
| `canvas.runs()` | rows of `Run`; a hole is a blank run without style |
| `canvas.present(place?)` | as Rust `present`; `false` refused |
| `canvas.sprite()` | sprite id or `null` |
| `canvas.release()` | removes the picture, frees the cells |
| `period(ms)` | as Rust |
| `log(...values)` | strings as is, `Error` as `name: message`, else JSON; joined by a space |
| `random(length)` | `Uint8Array`, 0..65536 bytes, else `RangeError` |
| `manifest()` | a parsed copy, or `null` |
| `exit(code = 0)` | does not return |
| `now()` | `{unixMs, zone, offsetS, abbr, next, degree?}` |
| `zone(zone, at?)` | `at` a number or array; `{zone, offsets: [{at, offsetS, abbr, next}], degree?}` |
| `until(unixMs, everyMs)`, `civil(unixMs, offsetS = 0)` | pure; `civil` uses whole seconds and `Date` UTC getters |
| `storage` (frozen) | `get(key) → string \| null`, `set(key, value) → used bytes`, `remove(key)`, `keys()` |
| `asset(name)`, `assetBytes(name)`, `assets()` | text, `Uint8Array`, names |
| `file(handle)` | handle `"f0"`, `{file, name}`, or a list (first); else `TypeError` |
| `File` | `handle`, `name`, `text()`, `bytes()`, `textWithMtime() → {text, mtimeMs}`, `bytesWithMtime() → {bytes, mtimeMs}`, `stat() → {exists, size, mtimeMs}`, `write(string \| Uint8Array, {ifMtime}) → {size, mtimeMs}`, `list()`, `child(name)` |
| `result(value, status = 0)` | `app.result` |
| `interface Run` | `{t, fg?, bg?, bold?, ...}` |
| `cells(text)` | columns (native `width_of`) |
| `AssertionError`, `assert(v, msg?)`, `assertEqual(a, b, msg?)`, `assertThrows(f, kind?, msg?)` | for unit tests; deep equality over arrays, plain objects, typed arrays, `Map`, `Set`; numbers by `Object.is`; `assertThrows` returns the error |

Reads by pieces of 1 MiB, `not-usable` when the mtime changes between
pieces, exactly as Rust ([[sdk-rust#Host functions (`host.rs`)|sdk-rust]]).

Not in JS (Rust only): `subscribe`, `size`, `put`, `text`, `remove`
helpers (use `call`), `random_u32`/`random_below`/`dice` (use
`Math.random`), a `base64` module (engine built-ins), `Canvas::get`,
`Manifest::holds`/`sees` (inspect `manifest().granted`).

## Unit tests

`ptyrc dev test --unit [FILE]` (default `tests.js`) runs `ptyrc-box
--unit FILE --script APP.js`: FILE is the main module, `ptyrc:unit`
is true, the app's `init` is not called.

- Exports named `test_*`, in name order; none: error "no export
  test_*". The glue logs `ptyrc:tests NAME...`, then the runner sends
  one `event` of topic `ptyrc:unit` per test.
- Each logs `ok   NAME` or `FAIL NAME` and the described error
  (`file:line:col`); after the last, `P passed, F failed` and exit 1
  if any failed.
- Bounds: 10 s per test (and for loading FILE), 60 s for the file;
  memory and stack as usual. A test ended by the runner (`time`,
  `stack`) stops the rest.
- No session: `call` answers `not-usable`. Code that calls the host
  must take the request function as a parameter: `new Deck({call})`,
  `new Sight({call})`, or the app's own injection (e.g. `Wall` in
  `plugins/store-apps/clock`). `sdk/js/examples/dots/sight.tests.js`
  shows a fake host.
- Several test files: re-export from `tests.js`
  (`export * from "./canvas.tests.js"`).

## Error messages

```
app.js:2:3: ReferenceError: setTimeout is not defined
    at init (app.js:2:3)
  hint: no timer: ask a period (period(50)) and count in tick(now)
```

Place: the first frame of the app (frames of `ptyrc`, the SDK modules,
`native` and `<...>` dropped); for a `SyntaxError` the token's place.
At most 6 frames. Hint: `e.hint` if a string, else the cure for an
undefined global from the table above.

## Examples (`sdk/js/examples/`)

| example | shows |
|---|---|
| `clockface` | a deck: two sizes, a canvas, a key and a click of its widget; unit tests on a fake host (`face.js`, `tests.js`) |
| `dots` | a Braille curve over the frame, kept a cell off the text by a `Sight`; `shape` denied; unit tests of `"ptyrc/canvas"` and `"ptyrc/sight"` |
| `confetti` | paper falling behind the text, `rate` 1..200 by the manifest; no test of its own (`rust/ptyrc-cli/tests/storeapp.rs`) |
| `sand` | one driver effect, no permission |
| `tally` | storage, wall clock, `civil`, result, each denied |
| `snake` | `screen.shape`, `input.grab` of arrows, each denied in turn |

`sand`, `snake`, `clockface`, `tally` are twins of
`sdk/rust/examples/` with identical cases.

## Performance

Measured figures from `sdk/js/README.md` (release runner, loaded machine).

- `Canvas.set` about 0.7 µs; a loop step about 65 ns; `fill` of a row
  cheap. A 200×60 canvas set cell by cell: 8.5–8.9 ms a tick.
- `Braille.set` about 0.45 µs: 96000 dots one by one ≈ 41–48 ms, at
  the 50 ms bound; via `bits` ≈ 2–3 ms.
- `xterm`: 3.4 µs a new colour, 0.34 µs cached (4096 kept).
- Dense integer keys: arrays or typed arrays beat `Map`/`Set`.
- Start: 0.18–0.20 s the first time in a process (Cranelift compiles
  the module; not cached between starts), then 1.1 ms.

Rule: paint by runs and changed cells; a simulation over every cell
each tick belongs in Rust.

## Tests

- `rust/ptyrc-box/tests/script.rs` (through `headless::run`): the API,
  errors, hostile scripts (loops, memory, recursion, a module named as
  the API, natives asked for, imports outside the tree, reserved
  members as arguments, floods, escape bytes), `manifest()`.
- `sdk/rust/tests/tests/host.rs`, `sprite.rs`: both SDKs.
- `rust/ptyrc-cli/tests/dev.rs`: `dev new`/`check`/`test`/`run` on the
  template; every example passes `dev check`, `dev test`, `dev test
  --unit`.

## Divergences

- `sdk/js/README.md` says "imports nine functions of `ptyrc`"; the
  code imports ten (`sprite` included).
- `ptyrc.d.ts` documents `Canvas.set` with "A wide glyph takes the next
  cell too"; `n_set` in `ptyrc.c` writes one cell only (the runner
  skips the next cell when it renders a wide glyph,
  `rust/ptyrc-box/README.md`). Same visible effect; the second cell is
  not written by the guest.

## See also

- [[sdk-overview]] — the shared app model
- [[sdk-deck-canvas-sight]] — `"ptyrc/deck"`, `"ptyrc/canvas"`, `"ptyrc/sight"`
- [[sdk-rust]] — the Rust twin of this API
- [[box-engine]] — `script.rs`, how sources and the interpreter are found
- [[host-functions]] — the imports, host side
- [[app-template]] — the script template, `tests.js`
- [[writing-an-app]] — the walk-through
