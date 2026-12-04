# ptyrc-box: engine, runner, ticks, live loop, script apps

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

How a guest is compiled, instantiated, entered and bounded; when its
`tick` is due; how a live run drives it from the driver's socket; how
a script app rides on the embedded JavaScript interpreter.

Sources: `rust/ptyrc-box/src/engine.rs`, `core.rs`, `runner.rs`,
`ticks.rs`, `live.rs`, `script.rs`, `rust/ptyrc-box/README.md`

## Layers

```
 live::run_confined / headless::run / script::unit_with
        │
 Runner<H: Host>      runner.rs   lateness, pause, end, Timing
        │
 Guest<H>             engine.rs   wasmtime Store, exports, epoch deadline
        │  imports bound to
 Core<H>              core.rs     canvases, call rate, log cap, period, exit
        │
 H: Host              live::Live | headless::Headless | script::Bench
```

`engine.rs` is the only file that names `wasmtime`; `Guest` and the
module are private (`mod engine`).

## The engine (`engine.rs`)

- One `wasmtime::Engine` a process (`shared()`, a `OnceLock`). Config:
  `epoch_interruption(true)`, `max_wasm_stack(STACK)` with
  `STACK = 1 MiB`, `memory_init_cow(false)` (no memfd: modules can be
  compiled under the OS profile, which refuses `memfd_create`).
  Cranelift, parallel compilation (Cargo features).
- A thread spawned at engine creation sleeps `EPOCH = 10 ms` and calls
  `increment_epoch()` forever.
- `epochs(bound) = bound_ms / 10 + 1`: a call may run up to one epoch
  past its bound.
- `ResourceLimiter` on the store context `Ctx`:
  - `memory_growing`: refused (`memory.grow` returns -1) past
    `Limits::memory`; the limit `memory` is met (logged once).
  - `table_growing`: refused past `TABLE = 65536` elements.
  - `instances() = 1`, `memories() = 1`.
- Constants: `EPOCH` 10 ms, `STACK` 1 MiB, `TABLE` 65536, `RANDOM`
  65536 (bytes per `random` call), `IMPORTS` (the ten import names).

### Compilation and its cache

`compile(engine, wasm)`:

- A module under `LARGE = 256 KiB` is compiled each time
  (`Module::new`).
- From 256 KiB on (the script interpreter is the case in view), a
  process-wide cache `CACHE: Mutex<Vec<(u64, usize, Module)>>` keyed
  by `(DefaultHasher hash of the bytes, length)` keeps the last
  `KEPT = 4` modules, oldest evicted first. The lock is held while
  compiling: a second load of the same bytes waits and reuses.
- The cache is in memory only. Live, a process runs one guest, so it
  only helps headless runs and tests that load many guests in one
  process. Each live start of a script app compiles the interpreter
  again (README, measured 2026-11-20: 0.4 s wall, 3.3 s CPU in
  release under load; 1.1 s, 12 s in debug).
- The key is a 64-bit non-cryptographic hash plus length; a colliding
  module in the same process would reuse another's compilation. Only
  relevant to a process that loads several untrusted modules.

### `unsafe`

There is no `unsafe` block in `ptyrc-box` or `ptyrc-rules`. The README
("Not done") reserves one future use: `Module::deserialize` (which is
`unsafe` in wasmtime) to keep the compiled interpreter on disk,
allowed in `ptyrc-box`, in one module, once measured worth it. Not
implemented. Syscall-level work in `profile.rs` goes through the safe
APIs of `landlock` and `seccompiler`; `libc` supplies constants only.

### Loading a guest (`Guest::load`)

1. `compile`; errors are `Error::Module`.
2. Every import must be a function of module `ptyrc` whose name is in
   `IMPORTS`; otherwise `Error::Import("module.name")`. A module
   imports only what it uses: a module built before `sprite` existed
   loads; one importing `sprite` fails on a runner that lacks it.
3. An export named `_start` is refused: `Error::Export("_start: not an
   export of ABI 1")` (a WASI command).
4. Link the ten host functions (`link()`), create the `Store` with
   `Ctx { core, fault: None }`, install the limiter,
   `epoch_deadline_trap()`, deadline `epochs(Limits::init)`.
5. Instantiate. A module's start function runs here, under the `init`
   bound. Errors: memory limit met → `Error::Memory`; epoch trap →
   `Error::Time("start")`; anything else (notably an import of the
   wrong signature) → `Error::Import`.
6. Exports, typed: `memory` (memory), `alloc (i32)->i32`, `free
   (i32,i32)`, `init (i32,i32)`, `tick (i64)`, `event
   (i32,i32,i32,i32)`, optional `stop ()`. Missing or mistyped:
   `Error::Export`.

### Entering the guest

`Guest::init`, `tick`, `event`, `stop` all go through `guarded(what,
bound, f)`: set the epoch deadline, run `f`, then map the outcome:

| outcome | error |
|---|---|
| a host function recorded a fault (`Ctx::fault`) | that fault (`Pointer`, `Export`, `Exit`, ...) |
| `Trap::Interrupt` (epoch deadline) | `Error::Time(what)` |
| `Trap::StackOverflow` | `Error::Stack` |
| other trap | `Error::Trap(trap text)` |
| other error | `Error::Trap(error text)` |

Arguments are written by `put(bytes)`: `alloc(len)`, range-checked
against current memory (a 0 pointer is refused unless `len` is 0),
copied, the export called, then `free(ptr, len)` for each argument.
The full ABI is in [[host-functions]].

## `Core` (`core.rs`)

The state behind the imports, engine-free.

- `Limits` (all fields public, `Default`):

  | field | default | meaning |
  |---|---|---|
  | `memory` | 64 MiB | linear memory cap |
  | `late` | 50 ms | a `tick`/`event` longer is late (`tick-ms`) |
  | `late_row` | 10 | late calls in a row before a pause |
  | `pause` | 1 s | pause length, wall time |
  | `hard` | 2 s | `tick`/`event` longer ends the app |
  | `init` | 2 s | `init` (and the start function) bound |
  | `calls` | 1000 | `call` per second of session time |
  | `canvas_screens` | 4 | canvas cells in all, in screens |
  | `log` | 1 MiB | log bytes kept |
  | `json` | 4 MiB | longest text the host reads from the guest |

  `stop` has its own bound, `runner::STOP = 500 ms`. The manifest can
  raise some of these: [[box-profile-assets#Manifest view|box-profile-assets]].
- `Core::meet(name)` records a limit once and logs `limit: NAME`.
  Names: `memory`, `late`, `paused`, `call`, `canvas`, `log`.
- `Core::set_now(ms)` sets the clock of the call-rate window.
- The canvas, `call`, `present`, `period`, `log`, `exit` semantics:
  [[host-functions]].

## `Runner` (`runner.rs`)

`Runner<H: Host>` wraps one `Guest`.

- `load(wasm, host, limits)`; `init(&Value, now_ms)`; `tick(now_ms)`;
  `event(topic, &Value, now_ms)`; `stop(now_ms)`.
- After any error, every later call returns that same error: a guest
  that trapped is never entered again. `stop` marks the runner ended
  (`Exit(0)`) whatever it returns.
- Lateness (`enter`, for `tick` and `event` only): a call longer than
  `Limits::late` counts late (`late` met); `late_row` in a row pauses
  the app (`paused` met); a call in time resets the count. While
  paused, `tick` and `event` return `Ok(())` without entering the
  guest (dropped). The first call after `pause` of wall time resumes
  (`frozen()`), the count at 0. `resume()` forces it.
- `untimed()`: lateness is not measured (session time does not pass
  during a call): no `late`, no pause. Headless runs always are; live
  with `--untimed`. The `hard`, `init`, `stop` bounds stay wall time.
- `Timing`: wall time of each `tick` and `event` entered (host calls
  included): `ticks`, `total`, `max`, `events`, `event_max`, `slow:
  Vec<Slow { now_ms, topic, took }>` (kept only when untimed, for
  calls over `late`). `Timing: PartialEq` always returns true, so two
  `Report`s compare equal regardless of machine speed.
- Accessors: `host()`, `host_mut()`, `period()`, `take_asked()`,
  `paused()`, `limits()`, `met()`, `ended()`, `memory_size()`,
  `timing()`.

## Ticks (`ticks.rs`)

`Ticks { period, next }`, one rule for live and headless.

- `Ticks::new(period, asked)`: `next = asked + period`, or none when
  `period` is 0.
- `step(period, now, asked, ticked)` after each step:
  - `period` was asked in the step (`asked` is `Some`) or changed:
    restart from the asking, `next = asked + period`.
  - else, a tick was given: `next = max(next + period, now)`: no
    drift, and a missed tick is not made up for.
- `due(now)`: `next <= now`.
- Headless, `asked` is the step's time. Live, it is the instant of the
  `period` call (`Host::period_asked`, `Live::asked`), rounded up to
  the next ms: an app that reads the wall clock and asks `1000 -
  unix_ms % 1000` lands on the second.
- `period(ms)`: 0 means no tick; else at least `abi::MIN_PERIOD_MS` =
  33 (30 Hz).

## The live loop (`live.rs`)

`run(wasm, host, args, limits, rate, term)`; `run_confined(...,
confine)` calls `confine` (the OS profile) after `Runner::load` and
before `init`.

- `Live::new(client, log)`: size from the driver's `hello` (`size`,
  default 80x24); `random` from `/dev/urandom` (opened before the
  profile); `.seeded(seed)`: xorshift64 seeded by `headless::mix(seed)`
  (same bytes as a headless run of that seed); `.untimed()`.
  `assets` set by `main.rs` before the run.
- `Live` as `Host`: `call` forwards to `Client::call`; an RPC error is
  passed through (`code`, `message`, `hint`); a transport error marks
  the host gone and answers `gone`, as does every later call.
  `/dev/urandom` failing also marks it gone.
- Session time: `ms(Instant) = elapsed * 1000 * rate`, `rate` from
  `PTYRC_CLOCK_RATE`.
- Sequence: `init(args, now)`; an `exit` there ends with its code;
  log `ptyrc-box: init done`; `Ticks::new(period, asked or now)`;
  then loop:
  1. `term` set: `stop(now)`, exit with `exit`'s code or 0.
  2. host gone: `Err(Error::Host)` (status 5).
  3. paused state changed: log `paused: 10 late in a row; no tick, no
     event for 1000 ms` or `resumed`.
  4. wait for the next event up to `min(time to next tick / rate,
     IDLE = 200 ms)` (`Client::next_event`).
  5. an event: `size` updates the host's size first (`data.size`, or
     `data` itself as `[cols, rows]`); deliver it; `ticks.step(...,
     ticked = false)`.
  6. a tick due: `tick(now)`; `ticks.step(..., ticked = true)`.
- The guest never sees `hello`. The canvas budget uses the host's size
  (see [[host-functions#`canvas`, `cells`|host-functions]]).

## Script apps (`script.rs`)

`--script APP.js`: the guest is the QuickJS-based interpreter of
`sdk/js` ([[sdk-js]]); the ABI is unchanged.

- `interpreter_path()`: `$PTYRC_JS`; else `ptyrc-js.wasm` beside the
  executable; else `../share/ptyrc/ptyrc-js.wasm` from there; else
  `../../sdk/js/interp/target/ptyrc-js.wasm` (the program in
  `target/<profile>/` of the source tree). None: an error naming
  `sdk/js/interp/build.sh` and `PTYRC_JS`.
- `sources(root)`: every regular `.js`, `.mjs` under the directory of
  `APP.js`, by relative path with `/`; directories `.git`, `target`,
  `node_modules` skipped; symlinks not followed; non-UTF-8 name is an
  error. Bounds: `MAX_BYTES` 1 MiB in all, `MAX_FILES` 512,
  `MAX_DEPTH` 16.
- `init_args(main, sources, args)`: `args` (non-object counts as `{}`)
  plus reserved members that win over same-named arguments:

  | member | value |
  |---|---|
  | `ptyrc:sources` (`SOURCES`) | `{path: text}` |
  | `ptyrc:main` (`MAIN`) | the entry path |
  | `ptyrc:manifest` | set later by `main.rs` from `--manifest` |
  | `ptyrc:unit` (`UNIT`) | `true` under `--unit` |

  The interpreter removes them before calling the script's `init`.
- The sources are read before the OS profile; nothing is read after.

### Unit tests (`script::unit`, `unit_with`)

`ptyrc-box --unit FILE --script APP.js` (behind `ptyrc dev test
--unit`):

- FILE (relative to the tree, `./` stripped) replaces the entry; args
  get `ptyrc:unit: true`.
- Host `Bench`: no session; every `call` answers `not-usable`
  (`NAME: no session in a unit test`, hint `test the logic; ptyrc dev
  test for the screen`) except `asset.*` from `--assets`; size 80x24;
  `random` splitmix64 from seed 1.
- `init` loads FILE; the interpreter logs `ptyrc:tests NAME NAME...`
  (consumed, not printed). Each test then runs in its own `event` of
  topic `ptyrc:unit` (data null), after `resume()`.
- Limits: those of the manifest (all permissions granted), with
  `hard`, `init`, `late` raised to `UNIT_TEST` = 10 s; `UNIT_FILE` =
  60 s checked before each test (`ended: past 60 s in all; P passed,
  the rest not run`).
- Output: the log lines (`ok   NAME`, `FAIL NAME` and the error, from
  the interpreter); a test ended by the runner inserts `FAIL NAME` and
  `P passed, F failed, the rest not run`; status 0 all passed, 1
  otherwise. Any guest error other than `exit` adds `ended: ERROR`
  once.

## Pitfalls

- A call's wall time includes the driver's answers: a slow driver
  makes an app late. Recording on a loaded machine: `--untimed`.
- `Limits::json` bounds what the host reads (method, params, place,
  log), not the answers it writes.
- `period` counts from its call; calling it every tick with the same
  value resets the phase each time.
- The canvas budget is computed at `canvas` time against the current
  screen; a later shrink does not revoke canvases.

## See also

- [[box-overview]] — process model, modes, exit status
- [[host-functions]] — the guest ABI and each import
- [[box-headless]] — the headless loop over the same `Runner` and `Ticks`
- [[box-profile-assets]] — errors, limits from the manifest, OS profile
- [[sdk-js]] — the interpreter that runs script apps
- [[sdk-rust]] — the native guest SDK
