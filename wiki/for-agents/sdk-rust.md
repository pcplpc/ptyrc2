# Rust SDK: `ptyrc-app`

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

`ptyrc-app` is the guest crate of Rust store apps: a library for
`wasm32-unknown-unknown`, ABI 1, with no dependency. An app implements
`App` and exports it with `app!`; everything else is plain functions
over one host call. The same crate builds natively for `cargo test`,
where the host is replaced by an in-thread fake. The crate's
`README.md` is copied into every Rust app as its API reference.

Sources: `sdk/rust/ptyrc-app/src/{lib,ffi,native,host,json,dice}.rs`,
`sdk/rust/ptyrc-app/Cargo.toml`, `sdk/rust/ptyrc-app/README.md`,
`sdk/rust/README.md`, `sdk/rust/examples/*`, `sdk/rust/tests/*`

Deck, canvas (Braille/Half) and sight: [[sdk-deck-canvas-sight]].

## Crate and build

- `Cargo.toml`: `name = "ptyrc-app"`, `edition = "2024"`,
  `rust-version = "1.85"`, `publish = false`, an empty `[workspace]`.
  No dependencies, no features.
- The store does not use cargo. It builds by `rustc` alone, with its
  own embedded copy of the crate ([[store-build]]):

  ```
  rustc --edition 2024 --target wasm32-unknown-unknown -C opt-level=s -C panic=abort \
    -C codegen-units=1 --crate-type rlib --crate-name ptyrc_app -o out/libptyrc_app.rlib ptyrc-app/src/lib.rs
  rustc ... -C lto -C strip=symbols --crate-type cdylib --crate-name app \
    --extern ptyrc_app=out/libptyrc_app.rlib -L dependency=out -o out/app.wasm src/lib.rs
  ```

- App rules enforced by `ptyrc dev check` and install: std and
  `ptyrc_app` only; no other crate, `build.rs`, procedural macro,
  `#![feature]`, `#[link]`, `extern` block; `include_str!`,
  `include_bytes!`, `#[path]` name a file of the tree as a literal.
  `[app] rustc = "1.88"` is the floor every Rust store app declares.
  `rustup target add wasm32-unknown-unknown` once.
- `std` without OS: `std::fs`, `std::time`, `std::net`, `std::thread`
  fail; `println!` prints nothing (use `log`).

## Module map

| module | visibility | role |
|---|---|---|
| `lib.rs` | root | `App`, `app!`, `call`, `Error`, `Manifest`, drawing primitives (`Canvas`, `Cell`, `Color`, `Run`, `attr`), `period`, `log`, `random*`, `exit`, `subscribe`, `size`, `put`, `text`, `remove`, `width`, `cells`; `pub mod native` (non-wasm only); hidden `__rt` |
| `ffi.rs` | private, `wasm32` only | the ten imports of `ptyrc`, exports `alloc`/`free`, `Cells`, `Slot`; all the `unsafe` of the crate |
| `native.rs` | private, mounted as `ffi` off `wasm32` | the same items with no host |
| `host.rs` | re-exported | `clock`, `storage`, `asset`, `File`, `Stat`, `result`, `base64` |
| `json.rs` | `pub mod json` | `Value`, `Map`, `json!`, parser |
| `dice.rs` | `pub mod dice` | `Dice`, `Host`, `Seeded` |
| `canvas.rs`, `deck.rs`, `sight.rs` | `pub mod` | [[sdk-deck-canvas-sight]] |

Root re-exports: `alloc`, `free` (from ffi), `File`, `Stat`, `asset`,
`base64`, `clock`, `result`, `storage`, `Map`, `Value`. The macros
`app!` and `json!` are `#[macro_export]` (crate root), so
`use ptyrc_app::{json, ...}` imports both the module and the macro.

## `App` and `app!`

```rust
pub trait App: Sized + 'static {
    fn init(args: Value) -> Self;
    fn tick(&mut self, now_ms: u64) {}
    fn event(&mut self, topic: &str, data: Value) {}
    fn stop(&mut self) {}
}
ptyrc_app::app!(MyApp);   // once per module
```

`app!(T)` declares `static __PTYRC_APP: Slot<T>` and four
`#[unsafe(no_mangle)] extern "C"` functions `init(ptr, len)`,
`tick(now_ms: i64)`, `event(tp, tl, dp, dl)`, `stop()` that forward to
`__rt`:

- `__rt::init`: installs a panic hook that logs `panic: {info}`;
  parses the argument JSON (invalid: `Value::Null`); stores
  `Manifest::of(&args)` in a `OnceLock`; calls `T::init(args)`; puts the
  value in the slot.
- `__rt::tick`: `now_ms.max(0) as u64`, then `T::tick`. Before `init`
  finished (empty slot): nothing.
- `__rt::event`: topic decoded lossily as UTF-8, data parsed (invalid:
  `Null`).
- `Slot<T>`: `RefCell<Option<T>>` with `unsafe impl Sync` (one thread,
  one export at a time). A re-entrant borrow would panic; the host
  never re-enters.

A panic ends the app (`panic = "abort"`, the host reports `trap`).

## Requests

| item | semantics |
|---|---|
| `call(method: &str, params: Value) -> Result<Value, Error>` | `params` serialized compactly; `Value::Null` sends an empty text (`{}`). `Ok`: the `result` member taken out. `Err`: the `error` object; missing `code`: `bad-answer`. Host answer not allocatable: `Error{code:"alloc"}`; unparsable: `bad-answer` |
| `Error { code: String, message: String, hint: Option<String> }` | `Error::new(code, message)`, `.with_hint(h)`; `Display`: `code: message (hint)`; implements `std::error::Error` |
| `subscribe(topics: &[&str]) -> Result<(), Error>` | `subscribe {topics}`; only adds; unknown topic: `bad-params`, none added |
| `size() -> Result<(u32, u32), Error>` | `session.info` → `size`; missing: `bad-answer` |
| `put(sprite: Value) -> Result<u64, Error>` | `draw.put`; the `id` (missing: `bad-answer`) |
| `text(x: i32, y: i32, rows: &[&str], style: Value) -> Result<u64, Error>` | `draw.put` of `{"anchor": {"at": [x, y]}, "content": {"rows", "style"}}`; a space a hole |
| `remove(id: u64) -> Result<(), Error>` | `draw.remove` |

Everything else (`draw.update`, `widget.*`, `screen.*`, `frame.*`,
`batch`, effects) goes through `call` ([[rpc-methods]]).

## Runtime functions

| item | semantics |
|---|---|
| `period(ms: u32)` | ticks every `ms`; under 33: 33; 0: none (default) |
| `log(text: &str)` | one log line; 1 MiB per app in all |
| `random(buf: &mut [u8])` | host bytes, in chunks of 65536 per import call |
| `random_u32() -> u32` | 4 bytes LE |
| `random_below(n: u32) -> u32` | `(random_u32() as u64 * n) >> 32`: `0..n`, 0 for 0 (multiply-shift, slight bias) |
| `exit(code: i32) -> !` | ends the app |
| `manifest() -> Option<&'static Manifest>` | set at `init`; `None` before, or when the runner had no `--manifest` |
| `width(c: char) -> u32` | terminal columns: `< U+0300` 1; zero-width ranges (combining marks, ZW chars, variation selectors, tags) 0; East Asian wide and some emoji ranges 2; else 1. Same table as `width_of` in `ptyrc.c` |
| `cells(text: &str) -> u32` | sum of `width` |

## `Manifest`

`Manifest { id, version: String, permissions: Vec<String>, words:
Vec<String>, granted: Vec<String>, limits: Vec<(String, u64)>, frame:
Option<u64> }`, `Clone + Debug + Default + Eq`.

- `Manifest::of(args: &Value) -> Option<Manifest>`: from
  `args["ptyrc:manifest"]`; `None` if absent or not an object.
  `permissions`: the `name` of each entry; `words`: the `words` of all
  entries flattened; `limits`: entries whose value is a `u64`.
- `holds(name) -> bool`: `name` is in `granted`.
- `sees(degree) -> bool`: on the ladder `layout`, `shape`, `words`,
  `text`, that degree or one above is held; a name off the ladder:
  `holds`.
- `frame`: the app's frame at start; 0 below `layout`; headless 0;
  `None` if not told.

## Canvas primitives

| item | semantics |
|---|---|
| `Color` | `Below` (default: the cell beneath), `Default` (terminal's), `Palette(u8)`, `Rgb(u8,u8,u8)`. Wire bytes `[0,0,0,0]`, `[1,0,0,0]`, `[2,i,0,0]`, `[3,r,g,b]` |
| `attr::{BOLD=1, DIM=2, ITALIC=4, UNDERLINE=8, INVERSE=16, STRIKE=32, BLINK=64}` | `u16` flags |
| `Cell { ch: Option<char>, fg, bg, attrs: u16 }` | `Default`: nothing drawn. Encoded as 16 bytes: scalar `u32` LE, fg, bg, attrs `u16` LE, 2 zero bytes |
| `Run { t: String, fg, bg, attrs }` | `Run::new(t)` (no style), `.fg(c)`, `.bg(c)`, `.attrs(a)` (or'ed), `run.with(t)` (same style), `to_value()` → `{"t", "fg"?, "bg"?, "bold"?...}`: palette as number, RGB as `"#rrggbb"`, `Default` as `"default"`, `Below` omitted |
| `Canvas::new(w, h) -> Option<Canvas>` | `None`: `w*h == 0`, or the host refused (all canvases exceed 4 screens of cells), or `cells` returned 0 |
| `width()`, `height()` | |
| `set(x, y, Cell)`, `get(&mut self, x, y) -> Cell` | outside: ignored / `Cell::default()` |
| `set_char(x, y, Option<char>)`, `set_fg`, `set_bg`, `set_attrs` | one member |
| `text(x, y, &str)` | one `char` per cell, rightward, style kept. Does not account for width: put a wide glyph in its first cell and leave the next `None` |
| `fill(Cell)`, `clear()` | every cell; `clear` = fill with default |
| `runs(&mut self) -> Vec<Vec<Run>>` | rows of runs for a widget's `cells`; cells without glyph become blanks of no style |
| `present(&mut self, place: &Value) -> bool` | first time `draw.put`, then `draw.update` of changed rows/place; `Null` place = `{}`. `false`: refused, reason in the log |
| `sprite(&self) -> Option<u64>` | sprite id once presented (compare with `sprite` of `hover`/`mouse`); new id after the driver removed it and `present` put it again; `None` natively |
| `Drop` | `release`: sprite removed, cells freed by the host |

Host side of the cell buffer and `present`: [[host-functions]].

## The ffi layer (`ffi.rs`)

- Imports (`#[link(wasm_import_module = "ptyrc")]`): `call`, `canvas`,
  `cells`, `present`, `sprite`, `release`, `period`, `log`, `random`,
  `exit`.
- Exports `alloc(len) -> u32` (`alloc_zeroed` aligned to 16; `len` 0
  returns 16, a non-null address; 0 on failure) and `free(ptr, len)`.
  Both `#[cfg_attr(target_arch = "wasm32", unsafe(no_mangle))]`, so a
  native build does not shadow libc's.
- `call`: passes method and params slices; the answer `i64` is split
  into `ptr = hi32`, `len = lo32`; 0 → `None`; the bytes are copied
  and `free`d.
- `Cells`: pointer from `cells(id)`, viewed as `&mut [ [u8; 16] ]`; the
  host reads them only inside `present`.
- `sprite(id)`: `i64` → `u64::try_from` (−1 → `None`).

## Native mode

`native.rs` is mounted as `ffi` off `wasm32`; `pub mod native` (in `lib.rs`) exposes `serve`.

Off `wasm32` the crate mounts `native.rs` as `ffi`. Used by `cargo
test` of an app's `#[cfg(test)]` code.

| item | native behaviour |
|---|---|
| `call` | answered by the thread's handler set by `native::serve`; none: `Err{code:"native", hint:"native::serve answers calls in a test"}` |
| `canvas` | ids counted per thread from 1; cells a `Vec` in memory; `present` returns `true`, shows nothing; `sprite` `None`; `release` nothing |
| `log` | `eprintln!` |
| `random` | xorshift per thread, seed `0x9e3779b97f4a7c15`, byte = `x >> 24`: a fixed sequence |
| `period` | nothing |
| `exit(code)` | `panic!("exit({code})")` |
| `alloc`, `free`, `arg` | inert |

```rust
pub fn serve(f: impl FnMut(&str, Value) -> Result<Value, Error> + 'static)
```

Sets the handler of the current thread (each test sets its own);
`params` arrive parsed (`Null` for `{}`). The handler is taken out
while it runs, so it may itself call `call` (that inner call sees no
handler and gets `native`).

## JSON (`json.rs`)

| item | semantics |
|---|---|
| `Value` | `Null`, `Bool`, `Number(f64)`, `String`, `Array(Vec<Value>)`, `Object(Map)`; `Map = BTreeMap<String, Value>` (keys sorted) |
| `json!(...)` | JSON syntax; leaves are literals, arrays, objects, or expressions `Into<Value>`; keys string literals or `(expr)` |
| `From` | all integer and float types, `bool`, `char`, `&str`, `String`, `Map`, `Vec<T>`, `&[T]`, `[T; N]`, `Option<T>` (`None` → `Null`), `&T`; `FromIterator` |
| `v["k"]`, `v[0]` | never panic: `Null` where absent |
| `v["k"] = x` | a `Null` becomes an object; panics on another kind. `v[i] = x` panics past the end or on a non-array |
| `get`, `get_mut`, `pointer("/a/0")` (RFC 6901 `~0`, `~1`) | `Option` |
| `as_bool`, `as_f64`, `as_i64`, `as_u64` (integral and in range only), `as_str`, `as_array(_mut)`, `as_object(_mut)`, `is_null`, `take` | |
| `PartialEq` | with `str`, `&str`, `String`, `bool`, every number type (compared as `f64`) |
| `Display` / `to_string()` | compact JSON; non-finite numbers `null`; integral values with `|n| < 1e17` printed without fraction |
| `json::parse(&str)`, `parse_bytes(&[u8])`, `str::parse::<Value>()` | `Result<Value, json::Error>`; `Error { at: usize, message: &'static str }`; nesting past `MAX_DEPTH = 128` refused; trailing text refused; invalid UTF-8 refused |

Numbers are `f64`: integers exact to 2^53; `3.0` is the integer 3.

## Randomness (`dice.rs`)

```rust
pub trait Dice {
    fn next_u64(&mut self) -> u64;
    fn below(&mut self, n: usize) -> usize;        // 0..n, 0 for 0
    fn below_u64(&mut self, n: u64) -> u64;        // (next * n) >> 64 in u128
    fn chance(&mut self, p: f64) -> bool;          // unit() < p
    fn unit(&mut self) -> f64;                     // (next >> 11) / 2^53, [0, 1)
    fn uniform(&mut self, a: f64, b: f64) -> f64;  // [a, b)
    fn weighted(&mut self, w: &[f64]) -> Option<usize>;  // None if sum NaN or <= 0
}
```

- `Host`: `next_u64` from 8 host bytes (LE): the launcher's `--seed`,
  else system entropy; `dev test --seed N` (default 1).
- `Seeded(u64)`: splitmix64 (`+0x9e3779b97f4a7c15`, finalizer
  `0xbf58476d1ce4e5b9`, `0x94d049bb133111eb`). Pattern: pure code takes
  `&mut impl Dice`; `init` seeds `Seeded::new(Host.next_u64())`; a unit
  test seeds from a constant.

## Host functions (`host.rs`)

| item | semantics |
|---|---|
| `clock::now() -> Result<Wall, Error>` | `Wall { unix_ms: i64, zone, offset_s: i32, abbr, next: Option<i64>, degree: Option<String> }`; without `clock`: session time from 1970, UTC, `degree: Some("none")` |
| `clock::wall_of(&Value) -> Option<Wall>` | parse a `clock.now` answer (pub, not in README) |
| `clock::zone(zone: &str, at: &[i64]) -> Result<Vec<Offset>, Error>` | `Offset { at, offset_s, abbr, next }`; IANA name or `"local"`; `at` empty: now; 1..64 instants; unknown zone `bad-params` |
| `clock::civil(unix_ms, offset_s) -> Civil` | pure; `Civil { year: i64, month 1..12, day 1..31, hour, minute, second, weekday 0=Sunday }`, proleptic Gregorian |
| `clock::until(unix_ms, every_ms) -> u32` | pure; `every - unix_ms mod every`, plus `every` while under 33 (`every_ms` 0 treated as 1) |
| `storage::get(key) -> Result<Option<String>>`, `set(key, value) -> Result<u64>` (bytes used), `remove(key)`, `keys() -> Result<Vec<String>>` (sorted) | needs `storage`; 64 keys, 256 KiB a value, 1 MiB in all; full: `not-usable`; 16 writes/s shared with `file.write` |
| `asset::text(name)`, `bytes(name)`, `list()` | files of `[app] assets`; absent `no-file` |
| `File { handle, name, child: Option<String> }` | `File::new("f0")`, `File::of(&args["opt"])` (an object `{file, name}`, or the first of a list), `File::all(&v)`, `child(name)` |
| `File` methods | `text()`, `bytes()`, `text_with_mtime() -> (String, i64)`, `bytes_with_mtime()`, `stat() -> Stat { exists, size, mtime_ms }`, `write(&str, Option<i64>) -> Stat`, `write_bytes(&[u8], Option<i64>)`, `list() -> Vec<String>` |
| `result(value: Value, status: u8) -> Result<(), Error>` | `app.result`; the last holds; `ptyrc app ID --wait` prints it and exits with the status |
| `base64::encode(&[u8]) -> String`, `decode(&str) -> Option<Vec<u8>>` | RFC 4648 standard alphabet, padded on encode; padding optional on decode |

Reads: `text` first asks `as: "text"`; if the answer is complete
(`eof` not `false`) it is used, else the file is read as base64 in
pieces of 1 MiB (`PIECE = 1 << 20`, `offset`, `len`). The `mtime_ms`
of each piece must match the first, else `not-usable` ("changed while
read"). Text is UTF-8 with invalid bytes replaced. Guarded write:

```rust
let (text, mtime) = file.text_with_mtime()?;
match file.write(&edited, Some(mtime)) {
    Ok(stat) => { /* stat.mtime_ms guards the next write */ }
    Err(e) if e.code == "not-usable" => { /* changed since: read again */ }
    Err(e) => log(&e.to_string()),
}
```

`file.write` needs `write = true` on the option and `files-write`
held; else `denied`. A tick on the second: `period(clock::until(
clock::now()?.unix_ms, 1000))` at each tick.

## Examples (`sdk/rust/examples/`)

Each is an app tree with `ptyrc-app.toml`, `Cargo.toml` (path
dependency on `../../ptyrc-app`), `Cargo.lock`, `LICENSE.txt`,
`src/lib.rs`, `test.sh`, `tests/*.args|txt`.

| example | shows |
|---|---|
| `confetti` | sprites/effects; twin of Python `confetti` without `--fancy`, `--random`, `--fireworks`, `--sparkle`; `one-shot` exits after the last pop |
| `sand` | the driver's `sand` effect by one `draw.put`, no permission; its own pile where the effect is missing |
| `snake` | `screen.shape` as walls; `grab` option → `input.grab` of arrows; plays on when denied |
| `clockface` | a stopwatch widget via `Deck`; click pauses, right click resets |
| `tally` | storage, `clock::now`/`civil`, `result`; each denied in a case |

`sand`, `snake`, `clockface`, `tally` are twins of
`sdk/js/examples/`: identical `tests/` files byte for byte, enforced by
`examples()` in `rust/ptyrc-cli/tests/dev.rs` (at least 4 twins).

## Tests

- `cargo test` in `sdk/rust/ptyrc-app`: unit tests inside each module
  (native).
- `sdk/rust/tests/` (`ptyrc-app-tests`, dev-deps `ptyrc-box`,
  `ptyrc-store`, `serde_json`): `tests/confetti.rs` (imports only
  `ptyrc`, determinism, `one-shot`, manifest bounds),
  `tests/clockface.rs` (deck kept drawn, keys), `tests/host.rs`
  (guarded write and `until` in both SDKs), `tests/sprite.rs`
  (`sprite()` in both SDKs). Run: `cd sdk/rust/tests && cargo test`.
- Each example: `./test.sh` (`ptyrc dev test . --cases`, then `cargo
  test`; `--update` blesses).

## See also

- [[sdk-overview]] — the app model shared with scripts
- [[sdk-deck-canvas-sight]] — `deck`, `canvas`, `sight` modules
- [[sdk-js]] — the script twin of this API
- [[host-functions]] — the host side of every import and host function
- [[store-build]] — how the store builds `src/lib.rs`
- [[app-template]] — the Rust template and `vendor/ptyrc-app/`
- [[writing-an-app]] — the walk-through
