# ptyrc-box: overview

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

`ptyrc-box` is the runner of store apps: one process runs one
WebAssembly guest (a module of ABI 1, or the JavaScript interpreter
carrying a script app), binds its imports, bounds its time, memory and
calls, turns its canvases into sprites, and forwards its protocol
requests to the driver. The same crate, without a driver, is the
headless runner used by `ptyrc dev test`.

Sources: `rust/ptyrc-box/src/lib.rs`, `rust/ptyrc-box/src/main.rs`,
`rust/ptyrc-box/README.md`, `rust/ptyrc-box/Cargo.toml`,
`rust/ptyrc-server/src/store.rs`, `rust/ptyrc-server/src/apps.rs`,
`rust/ptyrc-cli/src/dev/app.rs`

## What it is

- A separate binary, `ptyrc-box` (a `bin` target, `src/main.rs`), and
  a library `ptyrc_box` (headless runs, tests, `ptyrc dev`).
- The driver never links the WebAssembly engine. `ptyrc-cli`
  (`dev/app.rs`) does not either: it starts the `ptyrc-box` program.
- One guest a process. The guest is untrusted; three walls hold it:
  the engine (WebAssembly sandbox, [[box-engine]]), the driver's
  permission checks on every request ([[permissions]], [[rules]]),
  and the OS profile of the process (Landlock, seccomp:
  [[box-profile-assets#OS profile|box-profile-assets]]).

## Process model

```
 ptyrc (driver)                         ptyrc-box (one per app)
 ───────────────                        ─────────────────────────
 app.start {store}                      main.rs: parse argv
  store.rs: command_line()  ──spawn──▶  read MODULE / scripts, --assets
  apps.rs:  spawn()                     Client::connect($PTYRC_SOCKET)
   env PTYRC_TOKEN, PTYRC_APP            presents $PTYRC_TOKEN
   stdin, stdout: /dev/null             Runner::load (compile, instantiate)
   stderr: <socket>.app-<id>.log        profile::apply  (no file after this)
   own process group                    init(args) ── log "ptyrc-box: init done"
                                        live::run_confined loop:
 the socket  ◀──── protocol requests ──  call(...)  (draw.*, widget.*, ...)
             ───── events ────────────▶  event(topic, data)
 SIGTERM     ─────────────────────────▶  stop(), exit status
```

- Launched by the driver for `app.start {store}`
  ([[server-hosted-apps]], [[apps-table]]): `store.rs` finds the
  runner (`$PTYRC_BOX`; else `ptyrc-box` beside the `ptyrc` binary;
  else on `PATH`; else `not-usable`), builds the command line
  (`command_line()`: `--manifest JSON` inserted as `argv[1..3]`, then
  `--seed N`, `--assets DIR`, `--script APP.js` or the built module,
  `ARGS`), and `apps.rs` `spawn()` runs it in its own process group,
  stdin and stdout null, stderr appended to `<socket>.app-<id>.log`,
  with `PTYRC_APP=<id>` and a fresh `PTYRC_TOKEN`.
- `ptyrc dev run`, `ptyrc dev test` ([[cli-dev]]) find the runner the
  same way (`$PTYRC_BOX`, beside, `PATH`; exit 127 when absent) and
  run it live or with `--headless`.
- Live, the runner connects to `$PTYRC_SOCKET` with
  `ptyrc_proto::Client::connect`, which presents `$PTYRC_TOKEN`
  (`ptyrc_proto::session`). The driver keys the connection to the
  app's identity by the token; every request is then checked as a
  store app's ([[permissions]]). See [[protocol-wire]].
- Once `init` has returned, the runner logs `ptyrc-box: init done`
  (`live::STARTED`); `ptyrc app` waits for that line.
- SIGTERM or SIGINT sets a flag (`signal-hook`); the loop calls the
  guest's `stop` (500 ms) and exits 0, or the code of `exit`.
- A restart, a re-grant: the driver kills and spawns again with a new
  `--manifest` (`store::regranted`). The runner keeps no state across
  runs.

## Modes of the binary

| mode | flag | host | report |
|---|---|---|---|
| live | (none) | `live::Live`: the driver's socket | log on stderr |
| headless | `--headless` | `headless::Headless`: the scene of `ptyrc-core` in memory | stdout (text or `--json`), log on stderr |
| unit tests | `--unit FILE --script APP.js` | `script::Bench`: no session | stdout, status 0/1 |

Every flag: [[box-headless]].

## Module map

| module | role | page |
|---|---|---|
| `lib.rs` | re-exports `Runner`, `Host`, `Limits`, `CallError`, `Error` | |
| `abi.rs` | ABI constants, the 16-byte cell, colours | [[host-functions]] |
| `engine.rs` (private) | wasmtime: engine, compile cache, linker, imports, epoch bounds | [[box-engine]] |
| `core.rs` | what the imports do: `Host` trait, `Limits`, canvases and their diff, call rate, log cap | [[box-engine]], [[host-functions]] |
| `runner.rs` | `Runner<H>`: lateness, pause, end, `Timing` | [[box-engine]] |
| `ticks.rs` | `Ticks`: when `tick` is due, one rule live and headless | [[box-engine]] |
| `live.rs` | `Live` host and the live loop | [[box-engine]] |
| `script.rs` | script apps: sources, interpreter lookup, unit tests | [[box-engine]] |
| `hostfn.rs` | `clock.*`, `storage.*`, `app.result`, `file.*`, `probe.*` from memory (headless) | [[host-functions]] |
| `headless.rs` | `Headless` host, `Options`, `Report`, `run`, tapes, injections | [[box-headless]] |
| `grants.rs` | the headless view of permissions over `ptyrc_rules::grants` | [[box-headless]], [[rules]] |
| `nozzle.rs` (private) | pointer told to effects, over `ptyrc_rules::nozzle` | [[rules]] |
| `manifest.rs` | `--manifest`: `Given`, `CEILINGS`, the `ptyrc:manifest` member | [[box-profile-assets]] |
| `profile.rs` | the OS profile: Landlock, seccomp | [[box-profile-assets]] |
| `assets.rs` | `--assets DIR`, `asset.list`, `asset.read`, name rule, base64 | [[box-profile-assets]] |
| `error.rs` | `Error`: how a guest ends | [[box-profile-assets]] |

## Dependencies

- `wasmtime` 49, `default-features = false`, features `cranelift`,
  `parallel-compilation`, `runtime`, `std`. Named in `engine.rs` only.
- `ptyrc-core` (scene, widgets, frames, zones), `ptyrc-vt` (the
  emulator of the headless screen, `char_width`), `ptyrc-proto`
  (`Client`, `suggest`, `TOPICS`), `ptyrc-rules` ([[rules]]).
- The six draw extensions of `plugins/draw-ext` (`bigtext`, `borders`,
  `rain`, `sand`, `shapes`, `snow`), for headless `draw.ext` and
  effects ([[draw-ext]]).
- Linux only: `landlock` 0.4.7, `seccompiler` 0.5, `libc`.
- `signal-hook` 0.4; `serde_json`.
- Dev: `wat` (guests written as text), `nix` (profile tests: ptrace,
  signals).

## Environment

| variable | read by | meaning |
|---|---|---|
| `PTYRC_SOCKET` | live | the driver's socket; unset: exit 2 |
| `PTYRC_TOKEN` | live (`Client::connect`) | the app's token |
| `PTYRC_CLOCK_RATE` | live | session time over real time; positive finite float, default 1.0 |
| `PTYRC_PROFILE` | all modes | `full`: refuse to start (status 5) when part of the OS profile is missing |
| `PTYRC_JS` | `--script` | path of `ptyrc-js.wasm` |
| `PTYRC_BOX` | the driver, `ptyrc dev` | which runner to start |
| `TZDIR` | headless, via `ptyrc_core::zone::database` | zone database |

## Exit status

| status | when |
|---|---|
| code of `exit(code)` | the guest called `exit` (live: clamped to 0..255; headless: 1..255 when non-zero) |
| 0 | the run ended (SIGTERM live; `--for` headless) with no `exit` |
| 0, or `app.result`'s status | headless, the run ended well |
| 1 | headless `--timing` with a slow call; `--unit` with a failure |
| 70 | the runner ended the guest (`Error` other than `Exit`/`Host`), or a module that does not load |
| 2 | usage: bad flag, unreadable file, bad `ARGS` |
| 5 | the connection (`Error::Host`), signal registration, or `PTYRC_PROFILE=full` refused |

## Tests

`rust/ptyrc-box/tests/`: `abi.rs` (the ABI with small text guests),
`hostile/` (guests that must end contained, under the OS profile),
`script.rs` (script apps; need `sdk/js/interp/build.sh`, else they
pass and print `script tests SKIPPED`; `PTYRC_REQUIRE_JS=1` makes them
fail), `ticks.rs` (live against headless tick times), `profile.rs`
(the OS profile), `cli.rs` (the binary), `protocol.rs`
(`sdk/template/PROTOCOL.md` held to `METHODS`, `TOPICS`, `CEILINGS`,
`SERVED`), `live.rs` (ignored; a speed bound needing
`target/release/ptyrc`). `tests/common/mod.rs`: the import prelude
and a bump allocator. Run with `cargo test -p ptyrc-box` (see
[[build-test-lint]]).

## See also

- [[box-engine]] — the engine, the runner, ticks, live loop, script apps
- [[host-functions]] — the guest ABI and every host function
- [[box-headless]] — the CLI and headless runs
- [[box-profile-assets]] — OS profile, assets, manifest view, errors
- [[rules]] — the permission rules shared with the driver
- [[server-hosted-apps]] — the driver's side of a hosted app
- [[sdk-overview]] — what a guest is, from the app's side
