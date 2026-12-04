# Guest ABI and host functions

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

The contract between a store app (the guest) and `ptyrc-box`: ABI
version 1 — the exports the guest provides, the ten imports the host
provides, memory and encoding conventions, the canvas cell — and the
protocol methods served by the host rather than the screen
(`clock.*`, `storage.*`, `app.result`, `file.*`, `probe.*`,
`asset.*`).

Sources: `rust/ptyrc-box/src/abi.rs`, `engine.rs`, `core.rs`,
`hostfn.rs`, `assets.rs`, `rust/ptyrc-box/README.md`,
`rust/ptyrc-rules/src/grants.rs`,
`plan/sessions/20112026-01-store/design/host-functions.md`,
`sdk/template/PROTOCOL.md`

## Conventions

- A core WebAssembly module, `wasm32`, little-endian. No WASI. Every
  import is a function of module `ptyrc` (`abi::MODULE`); anything
  else: the module does not start (`bad-import`). `abi::ABI = 1`.
- All integers are `i32` unless stated. Pointers and lengths are read
  as unsigned 32-bit.
- A text is `(ptr, len)`: UTF-8 bytes in guest memory, no terminator.
  JSON is a text.
- Every `(ptr, len)` the host reads is checked: `ptr + len` within
  current memory, and `len <= Limits::json` (4 MiB). Out of range or
  too long: the guest ends with `bad-pointer`.
- The host writes into the guest only through the guest's `alloc`.
  An `alloc` result outside memory ends the guest (`bad-pointer`).
- One export at a time; never re-entrant. Events arrive between
  calls, in order. An export that traps ends the app.

## Exports (the guest provides)

| export | signature | semantics |
|---|---|---|
| `memory` | memory | the only memory (the limiter allows one) |
| `alloc` | `(len) -> ptr` | `len` bytes, any alignment; 0: none left. Called by the host, also from inside an import (`call`, `canvas`) |
| `free` | `(ptr, len)` | releases what `alloc` gave, with its `len` |
| `init` | `(ptr, len)` | once, first; JSON of arguments and reserved members |
| `tick` | `(now_ms: i64)` | at the period asked; `now_ms` is session time since the app started |
| `event` | `(topic_ptr, topic_len, data_ptr, data_len)` | a subscribed topic; `data` JSON |
| `stop` | `()` | optional; on SIGTERM or the end of a headless run; 500 ms |

- Argument passing: the host calls `alloc(len)`, copies the bytes,
  calls the export, then `free(ptr, len)` for each argument. The bytes
  are the guest's to read during the call only.
- An export named `_start` is refused (`bad-export`). A start function
  runs at instantiation under the `init` bound.
- The `init` JSON: the launcher's `ARGS` (an object), plus reserved
  members set by the runner: `ptyrc:manifest`
  ([[box-profile-assets#Manifest view|box-profile-assets]]); for
  script apps `ptyrc:sources`, `ptyrc:main`, `ptyrc:unit`
  ([[box-engine#Script apps (`script.rs`)|box-engine]]); each file option
  replaced by a handle `{"file": "f0", "name": "TODO.md"}` (a list
  when given twice).

## Imports (module `ptyrc`)

Binding in `engine.rs` `link()`; behaviour in `core.rs`.

| import | signature | result |
|---|---|---|
| `call` | `(method_ptr, method_len, params_ptr, params_len) -> i64` | `(ptr << 32) \| len` of the JSON answer, or 0 |
| `canvas` | `(w, h) -> id` | canvas id, or 0 refused |
| `cells` | `(id) -> ptr` | pointer of its cells, or 0 no such canvas |
| `present` | `(id, place_ptr, place_len) -> status` | 0 shown, 1 refused (reason logged) |
| `sprite` | `(id) -> i64` | sprite id of the canvas, or -1 |
| `release` | `(id)` | — |
| `period` | `(ms)` | — |
| `log` | `(ptr, len)` | — |
| `random` | `(ptr, len)` | — |
| `exit` | `(code)` | does not return |

### `call`

- `method`: UTF-8 (else answered `bad-request`, `method: not UTF-8`).
  `params`: JSON, or `len` 0 for `{}` (bad JSON: `bad-request`,
  `params: ...`).
- Rate: counted in a window of 1000 ms of session time
  (`Core::set_now`); past `Limits::calls` (1000) in the window:
  answered `{"error": {"code": "limit", "message": "call: more than
  1000 a second"}}`, limit `call` met. Refused calls count.
- `asset.*` is answered by the runner (`Assets::call`; empty tree
  without `--assets`), never sent to the driver. Every other method
  goes to `Host::call` (live: the driver; headless:
  [[box-headless]]).
- The answer: `{"result": ...}` or `{"error": {"code", "message",
  "hint"?}}`, serialized, written into memory taken with the guest's
  `alloc`; the guest frees it. `alloc` returning 0: `call` returns 0.
- Codes beyond the protocol's ([[rpc-methods]], [[errors]]): `limit`
  (the rate), `gone` (the driver's connection is lost; every later
  call too), `headless` (a driver method a headless run does not
  answer).

### `canvas`, `cells`

- `canvas(w, h)`: refused (0, limit `canvas` met, a log line naming
  the budget) when `w` or `h` is 0, or when the cells of all live
  canvases plus `w * h` exceed `cols * rows * canvas_screens` of the
  current screen size (`Host::size`; default 4 screens).
- On success the host allocates `w * h * 16` bytes with the guest's
  `alloc`, zeroes them, and binds the pointer to the id. `alloc`
  returning 0: the canvas is released, 0 returned.
- Ids are slot index + 1; a released slot is reused.
- `cells(id)`: the pointer, valid until `release`. Rows first.

### The cell (`abi::Cell`, 16 bytes, `abi::CELL`)

| bytes | content |
|---|---|
| 0..4 | Unicode scalar, `u32` LE. 0: nothing drawn (the cell below shows). A control character, a non-scalar value: a space. A glyph of width 0: a space |
| 4..8 | `fg` colour |
| 8..12 | `bg` colour |
| 12..14 | attributes `u16` LE: 1 bold, 2 dim, 4 italic, 8 underline, 16 inverse, 32 strike, 64 blink (masked `& 0x7f`) |
| 14..16 | 0 (the wire form reuses them for a repeat count) |

Colour, 4 bytes (`abi::Color`): `[0,0,0,0]` `None` (that of the cell
below); `[1,0,0,0]` `Default` (the terminal's); `[2,i,0,0]`
`Palette(i)`; `[3,r,g,b]` `Rgb`. Unknown kind reads as `None`.

- A wide glyph is written in its first cell; the next cell is skipped.
  In the last column: a space.
- A space with no `bg` is a hole.
- No per-cell opacity: `alpha` in the place applies to the whole
  canvas.
- `abi::row_text(row)` decodes a row as characters, holes `None`.

### `present`

- `place`: a JSON object (or `len` 0 for `{}`): sprite members other
  than content (`anchor`, `frame`, `z`, `alpha`, `layer`, `blend`,
  `ttl_ms`, `motion`, ...; see [[scene-spec]]). Removed silently:
  `id`, `content`, `frames`, `loop`, `effect`, `persist`, `rows`
  (`core::NOT_PLACE`). Bad JSON: refused (`bad-params`), returns 1.
- First present: `draw.put` with `content: {"grid": [row, ...]}`, each
  row encoded by `ptyrc_core::scene::grid::encode_row` (base64 of the
  cells, equal cells merged with a repeat count in bytes 14..16).
- Later presents: nothing sent when neither cells nor place changed;
  else `draw.update {"id", ...place if changed, "rows": {"Y": row}}`
  with only the changed rows, trailing holes trimmed.
- `draw.update` answered `no-sprite` (removed by `ttl_ms`,
  `draw.clear`, the driver): put again with `draw.put`, a new sprite
  id.
- Any other error: logged `present: CODE: MESSAGE`, returns 1; the
  canvas state is unchanged.
- The sprite belongs to the app's connection and dies with it.

### `sprite`, `release`

- `sprite(id)`: the sprite id of the canvas's last `draw.put` (the
  id seen in `mouse`, `hover` events); -1 when never presented, the
  put was refused, or no such canvas.
- `release(id)`: forgets the canvas, sends `draw.remove {"id":
  sprite}` if presented (answer ignored), then calls the guest's
  `free(ptr, len)` on the cells. Unknown id: nothing.

### `period`

`period(ms)`: the tick wanted. Negative counts as 0. 0: no tick (the
default). 1..32: 33 (`abi::MIN_PERIOD_MS`). The period counts from
the call (see [[box-engine#Ticks (`ticks.rs`)|box-engine]]).

### `log`

- A line of the app's log (live: stderr, which the driver sends to
  `<socket>.app-<id>.log`; headless: the report's log, each line
  prefixed by session ms right-aligned in 6 columns).
- At most `Limits::log` (1 MiB) bytes in all; the rest is dropped,
  limit `log` met. Invalid UTF-8 is replaced; control characters but
  `\n` become spaces.

### `random`

Fills `[ptr, ptr+len)`; `len` at most 65536, else `bad-pointer`.
Live: `/dev/urandom`, or xorshift64 from `--seed`. Headless: xorshift64
seeded by `splitmix64(seed)` (`headless::mix`; a zero state replaced),
each byte the high 32 bits' low byte of a step.

### `exit`

`exit(code)`: records the code, traps with `Error::Exit(code)`. The
runner ends; live status is `code` clamped to 0..255.

## Limits (ABI view)

| limit | default | past it |
|---|---|---|
| memory | 64 MiB | `memory.grow` returns -1; at instantiation: `memory` |
| `tick`, `event` | 50 ms | late; 10 in a row: paused 1 s, then resumed |
| `tick`, `event` | 2 s | ends: `time` |
| `init`, start function | 2 s | `time` |
| `stop` | 500 ms | `time` |
| `call` | 1000 / s session time | answered `limit` |
| canvas cells in all | 4 screens | `canvas` returns 0 |
| log | 1 MiB | dropped |
| a text read by the host | 4 MiB | `bad-pointer` |
| `random` per call | 65536 bytes | `bad-pointer` |
| stack | 1 MiB | `stack` |
| table | 65536 elements | growth refused |

Raised by the manifest's `[limits]` with `limit-memory`,
`limit-time`: [[box-profile-assets#Manifest view|box-profile-assets]].
Error names: [[box-profile-assets#Errors|box-profile-assets]].

## Host functions (protocol methods)

Methods of the protocol that serve the host rather than the screen.
Live, the driver serves all but `asset.*`
(`ptyrc-server/src/driver/hostfn.rs`, on a worker:
[[server-hosted-apps]], [[storage-files]]). Headless, `ptyrc-box`
serves them from memory (`hostfn::HostFns`), with the driver's
answers; nothing of the machine is read after the start, nothing
written. `hostfn::is_host(method)` lists the 13 methods below
(`asset.*` apart).

| method | gate (`ptyrc_rules::grants`) | not held |
|---|---|---|
| `clock.now`, `clock.zone` | `Lowered(clock)` | answered in session time, UTC, `"degree": "none"` |
| `storage.get`, `.set`, `.remove`, `.list` | `Needs(storage)` | `denied` |
| `app.result` | `Open` | |
| `file.stat`, `file.read`, `file.list` | `Open` (the handle is the check) | |
| `file.write` | `Needs(files-write)`, and the file's `write` | `denied` |
| `probe.git` | `Lowered(probe-git)` | `{"repo": null, "degree": "none"}` |
| `probe.system` | `Lowered(probe-system)` | `{"glance": {}, "logins": {}, "listeners": [], "disks": [], "degree": "none"}` |
| `asset.list`, `asset.read` | `Open` (box: always) | |

In a `batch`: the driver answers these on its worker (pending), so a
held `clock.*`, `probe.*`, and every `storage.*`, `file.*` in a batch
is `bad-request`, `METHOD: not allowed in a batch`
(`hostfn::not_in_batch`). `clock.*`/`probe.*` not held and
`app.result` are answered in a batch. `asset.*` in a batch:
`bad-request`.

Name rule (`assets::valid_component`): 1 to 64 bytes of
`[A-Za-z0-9._-]`, not starting with `.` (so no `.`, `..`). Used for
storage keys, directory children, `--storage` file names.

### `clock.now`

- Params: none.
- Result: `{"unix_ms", "zone", "offset_s", "abbr", "next"}`; `next`:
  the Unix ms the offset changes next, or null.
- Zone: the local zone (`--zone`, default UTC).
- Headless: `unix_ms = wall0 + session ms`, `wall0` from `--clock`
  (default `946684800000`, 2000-01-01T00:00:00Z,
  `headless::DEFAULT_CLOCK`).
- Not held: `unix_ms` is session ms, zone `UTC`, offset 0, `abbr`
  `UTC`, `next` null, plus `"degree": "none"`.

### `clock.zone`

- Params: `zone` (required): `"local"` or a valid zone name
  (`ptyrc_core::zone::valid_name`); `at`: absent/null (now) or an
  array of 1 to 64 (`MAX_INSTANTS`) integers, each `|ms| <=
  8_640_000_000_000_000` (`MAX_MS`, the range of a JS `Date`).
- Result: `{"zone", "offsets": [{"at", "offset_s", "abbr", "next"}]}`.
- Errors: bad `zone` or `at`: `bad-params` (hint `an IANA name, as
  Europe/Paris; "local": the machine's`, or `1 to 64 instants, Unix
  ms; absent: now`). Unknown zone: `bad-params`, `no such zone`. No
  database: `not-usable`, `clock.zone: no zone database` (UTC and
  local alone).
- Not held: answered with UTC, `"degree": "none"` (params still
  validated).
- Headless zone database: when `clock` is held, `hostfn::Zones::read`
  reads the system database whole before the profile (TZif files
  only, at most 256 KiB each, names by the rule, 3 levels, links
  followed within the database only).

### `storage.get`, `storage.set`, `storage.remove`, `storage.list`

| method | params | result |
|---|---|---|
| `storage.get` | `key` | `{"value": string \| null}` |
| `storage.set` | `key`, `value` (string) | `{"used", "quota"}` |
| `storage.remove` | `key` | `{}` |
| `storage.list` | — | `{"used", "quota", "keys": [{"key", "size"}]}` |

- Bad key: `bad-params`, hint `a key: 1 to 64 bytes of [A-Za-z0-9._-],
  not starting with .`. `value` not a string: `bad-params`.
- Bounds (`hostfn`): `MAX_VALUE` 256 KiB a value, `MAX_KEYS` 64 keys,
  `QUOTA` 1 MiB in all (sum of value lengths). Over: `not-usable`,
  `storage: full`; nothing written.
- Writes rate: `storage.set` and `file.write` share
  `WRITES_A_SECOND = 16` per second of session time; over:
  `not-usable`, hint `keep the value in memory; write it when it
  changes, or on stop`.
- Headless: initial values from `--storage DIR`; the keys set or
  removed are tracked (`storage_written`) for the report.
- Live, values persist per app origin on disk ([[storage-files]]).

### `app.result`

- Params: `value` (any JSON, default null; serialized at most
  `MAX_RESULT` = 64 KiB, else `bad-params`), `status` (0..255, default
  0, else `bad-params` hint `0..255: what the caller's command exits
  with`).
- Result `{}`. The last call holds. Headless: the report's `result:`
  line and the exit status. Live: kept with the app's entry,
  `ptyrc app ID --wait` prints it and exits with the status
  ([[cli-store]]).

### `file.stat`, `file.read`, `file.list`, `file.write`

A file is a handle the user gave at the start (`f0`, `f1`, ... in
order, at most `MAX_HANDLES` = 16), never a path.

- `file`: the handle, `f` then a decimal without leading zero. Unknown
  or malformed: `no-file`, `no file "x"`, hint `a file is named by the
  user at the start: [options] x = { type = "file" }`.
- `name` (optional): a child of a directory handle, by the name rule;
  else `bad-params`.

| method | params | result |
|---|---|---|
| `file.stat` | `file`, `name`? | `{"exists": false}` or `{"exists": true, "size", "mtime_ms"}` |
| `file.read` | `file`, `name`?, `as`?, `offset`?, `len`? | `{"text" \| "base64", "size", "eof", "mtime_ms"}` |
| `file.list` | `file` (a directory) | `{"entries": [{"name", "size"}]}` |
| `file.write` | `file`, `text` \| `base64`, `if_mtime_ms`? | `{"size", "mtime_ms"}` |

- Reading (`assets::read_answer`): `offset` default 0, `len` default
  and maximum `MAX_READ` = 1 MiB; `as`: `"text"` (default; invalid
  UTF-8 replaced) or `"base64"`, else `bad-params`. Non-integer
  `offset`/`len`: `bad-params`. `size` is the whole file's; `eof` when
  the piece reaches its end.
- A file that does not exist: `stat` `{"exists": false}`; `read`
  `no-file`, `... does not exist`; `write` creates it.
- `file.list` with `name`, `file.list` or `name` on a file handle,
  `read`/`stat` of a directory without `name`: `bad-params`.
- `file.write`: a directory: `bad-params`; neither or both of `text`
  and `base64`, or bad base64: `bad-params`; more than `MAX_WRITE` =
  1 MiB: `bad-params`; without `files-write` held or the handle's
  `write` (manifest `write = true`, headless `--write-file`):
  `denied`, hint `a box ticked is written back: the manifest's write =
  true and files-write`; `if_mtime_ms` given and not the current
  mtime (or the file absent): `not-usable`, `file.write: changed
  since it was read`. Counted in the 16 writes a second.
- Headless: the file or directory is read once before the profile
  (`hostfn::Named::read`): a file at most `MAX_FILE` 16 MiB; a
  directory's regular files by the name rule, sorted, at most
  `MAX_ENTRIES` 1024; a symlink as the named path reads as absent;
  other kinds refused. Writes stay in memory; `mtime_ms` of a write is
  `wall0 + session ms`. The real file is never written.

### `probe.git`, `probe.system`

- Live: the driver runs `git` or reads `/proc` ([[probe]]).
- Headless: the answer is the JSON of `--probe git=FILE.json` or
  `--probe system=FILE.json` (fixtures from `ptyrc dev probe`), given
  as written. Held but no fixture: the not-held answer, and a report
  note `probe.NAME: held, no --probe NAME=FILE.json: answered as not
  held`.
- `probe.git` rate (as the driver, `PROBE_EVERY_MS` = 1000): one read
  a second of session time. Within the second, the same params (but
  `since`) get the last answer; other params: `not-usable`,
  `probe.git: one read a second`. `since` equal to the answer's
  `stamp`: `{"unchanged": true, "stamp"}`.

### `asset.list`, `asset.read`

Answered by the runner in `Core::call`, live and headless, from the
tree of `--assets DIR` read before the profile
([[box-profile-assets#Assets|box-profile-assets]]).

- `asset.list {}` → `{"assets": [{"name", "size"}]}`.
- `asset.read {"name", "as"?, "offset"?, "len"?}` → as `file.read`
  without `mtime_ms`. Bad name: `bad-params`, hint naming the rule;
  unknown: `no-file`, hint with the nearest name
  (`ptyrc_proto::suggest::did_you_mean`) and `asset.list names them`.
- Any other `asset.*`: `denied`, hint `not open to apps; asset.list,
  asset.read`.

## Divergences

- `plan/.../host-functions.md` (Files, headless): "writable with
  `files-write` alone". The code also requires the handle's `write`
  flag (`--write-file`, the manifest's `write = true`).
- `engine.rs` doc of `Guest::load` says a module with a start
  function is refused; the code refuses an export named `_start` and
  runs a start function under the `init` bound, as the README says.

## See also

- [[box-engine]] — how imports are bound and bounded
- [[sdk-overview]] — the protocol as an app sees it (`PROTOCOL.md`)
- [[sdk-rust]], [[sdk-js]] — the guest side of this ABI
- [[server-hosted-apps]] — the driver's host functions
- [[storage-files]] — storage and files on disk, live
- [[rules]] — the gates named above
- [[rpc-methods]] — the rest of the protocol
