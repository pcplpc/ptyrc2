# ptyrc-box: OS profile, assets, manifest view, errors

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

Four small modules of `ptyrc-box`: the OS profile that confines the
runner process (`profile.rs`), the app's read-only asset tree
(`assets.rs`), what the runner is told of the manifest and how it
turns `[limits]` into `Limits` (`manifest.rs`), and how a guest ends
(`error.rs`).

Sources: `rust/ptyrc-box/src/profile.rs`, `assets.rs`, `manifest.rs`,
`error.rs`, `main.rs`, `rust/ptyrc-box/README.md`,
`rust/ptyrc-box/tests/profile.rs`, `rust/ptyrc-box/tests/protocol.rs`

## OS profile

The third wall (after the engine and the driver's checks):
`profile::apply() -> Status`. Applied once, never undone.

### When

- Live: after the module is read, compiled and instantiated, the
  socket connected, `/dev/urandom` opened, assets read; before `init`
  (`live::run_confined`'s `confine`).
- Headless: after every file is read (`--tape`, `--screen`,
  `--assets`, `--storage`, `--file`, `--probe`, the zone database)
  and `--storage-out` created; stdout is already open.
- Unit: after `--assets` is read.
- After it, the process opens no file. The engine makes no memfd
  (`memory_init_cow(false)`), so compiling under the profile works.

### Linux, every thread

1. Landlock (`landlock` crate, `LATEST = ABI::V9`): a ruleset that
   handles every filesystem access right, every network right and
   every scope of the newest known ABI, with no rule added, then
   `restrict_self` with `all_threads(true)`:
   - files: no open, create, execute;
   - ABI 2: renames across directories (refer); ABI 3: truncate;
   - ABI 4: no TCP bind or connect; ABI 5: ioctl on devices;
   - ABI 6: no abstract unix socket, no signal outside the process;
   - ABI 8: applied to every thread at once (before: the calling
     thread only; seccomp covers the others).
   The applied line reads `landlock ABI N (the kernel's: K): files,
   ...; every thread`. Each capability lacking is a `missing` line.
2. `PR_SET_NO_NEW_PRIVS`, set by `seccompiler` when it installs a
   filter (not a direct call in `profile.rs`; as the README states).
3. seccomp, three filters on every thread
   (`seccompiler::apply_filter_all_threads`), for `x86_64`, `aarch64`,
   `riscv64` (other arch: missing):
   - kill filter: these kill the process: `execve`, `execveat`,
     `ptrace`, `process_vm_readv`, `process_vm_writev`,
     `process_madvise`, `pidfd_getfd`, `io_uring_setup`,
     `io_uring_enter`, `io_uring_register`, `bpf`, `perf_event_open`,
     `userfaultfd`, `keyctl`, `add_key`, `request_key`, `unshare`,
     `setns`, `mount`, `umount2`, `pivot_root`, `chroot`,
     `open_by_handle_at`, `init_module`, `finit_module`,
     `delete_module`, `kexec_load`, `reboot`; on x86_64 also `fork`,
     `vfork`, `kexec_file_load`.
   - `clone3` answers `ENOSYS` (its flags are in memory; libc falls
     back to `clone`).
   - allow filter, everything else `EPERM`. Allowed: `read`, `readv`,
     `write`, `writev`, `recvfrom`, `recvmsg`, `sendto`, `sendmsg`,
     `close`, `futex`, `mmap`, `munmap`, `mprotect`, `mremap`,
     `madvise`, `brk`, `membarrier`, `clock_gettime`, `clock_getres`,
     `gettimeofday`, `clock_nanosleep`, `nanosleep`,
     `restart_syscall`, `sched_yield`, `sched_getaffinity`,
     `sigaltstack`, `rt_sigaction`, `rt_sigprocmask`, `rt_sigreturn`,
     `getrandom`, `getpid`, `gettid`, `set_robust_list`, `rseq`,
     `exit`, `exit_group`. Allowed with conditions: `clone` with
     `CLONE_THREAD` set; `setsockopt(SOL_SOCKET, SO_RCVTIMEO |
     SO_SNDTIMEO)`; `fcntl(_, F_GETFD)`; `tgkill(own pid, ...)`;
     `prctl(PR_SET_NAME | PR_GET_NAME)`.
   EPERM rather than kill for the rest: std and the engine probe some
   calls (`open*`, `socket`, cgroups, on a panic) on cold paths; a
   probe must fail, not end the app.

Not Linux: nothing applied; `missing`: `no OS profile on OS`.

### Status and reporting

- `Status { applied, missing }`; `full()`: nothing missing;
  `landlock_partial()`: a missing line starts with `landlock`;
  `lines()`: `profile: LINE`, `profile: MISSING: LINE`.
- `main.rs` `confine(cli, told)`: live logs every line; headless and
  unit log only `MISSING` lines; Landlock partial adds `ptyrc-box:
  warning: sandbox landlock is partial`. With `PTYRC_PROFILE=full`
  and something missing: refused, status 5.
- `--no-profile`: not applied, a WARNING on stderr. Not for
  production.

### Tests

`tests/profile.rs` (applies the profile in child processes: files,
sockets, processes refused, the socket kept; stop/continue; `exec`,
`ptrace`, `process_vm`, `kill` killed by SIGSYS). `tests/abi.rs`,
`tests/hostile/`, `tests/script.rs` run their guests under the
profile (`tests/common::confine`, once per test process).

### Not done (README)

macOS profile; W^X after the drop (no `PROT_EXEC` once compiled,
live); the driver setting `PTYRC_PROFILE=full`.

## Assets

The tree under the manifest's `[app] assets`, as installed, read whole
by the runner before the profile, answered by the runner itself
(`asset.list`, `asset.read`: [[host-functions#`asset.list`, `asset.read`|host-functions]]).
The driver never sees these calls.

- `Assets::read(dir)`: regular files under `dir`; a name component
  outside the rule is skipped; links not followed (`file_type`, and
  on Linux the open uses `O_NOFOLLOW | O_NONBLOCK`); a non-regular
  file opened: error. Subdirectories walked while the depth stays
  under `MAX_DEPTH`.
- Constants: `MAX_TREE` 8 MiB in all (more: `assets: more than N
  bytes`, a start error, status 2), `MAX_READ` 1 MiB per answer,
  `MAX_DEPTH` 4 components.
- Names (`valid_name`): components by `valid_component` (1 to 64
  bytes of `[A-Za-z0-9._-]`, not starting with `.`), `/` between, 4 at
  most. `NAME_RULE` is the hint text. `ptyrc-store/src/tree.rs` keeps
  the same rule at install ([[store-build]]).
- Helpers shared with `hostfn`: `read_answer(bytes, params, method)`
  (`offset`, `len`, `as`), `base64_encode`, `base64_decode` (padding
  optional; `None` on a bad character).
- Passed by the driver as `--assets TREE/ASSETS` (`store.rs`), by
  `ptyrc dev test`/`dev run` from the manifest. Without it: an empty
  tree.

## Manifest view

`--manifest JSON`: the manifest as its reader (the driver's
`store.rs`, `ptyrc dev test`) read it; the guest never reads the TOML
([[app-manifest]]).

### Input (`Given::parse`)

```json
{"id": "...", "version": "...",
 "permissions": [{"name": "words", "words": ["fish"]}, {"name": "clock"}],
 "granted": ["clock", ...],
 "limits": {"memory-mib": 128},
 "frame": 3}
```

- `permissions[].name` required. `limits` keys must be in `CEILINGS`
  (else `--manifest: limits: KEY: not a limit`), values unsigned
  integers. `frame`: a frame id or null. `granted` absent: `None`
  (headless takes the grants instead).
- Live, `granted` is what the driver says is held now
  (`store::command_line` adds it at each start); headless, the
  `--grant`/`--deny` result (all permissions without them); unit, all.

### `[limits]` (`manifest::CEILINGS`)

| key | default | ceiling | permission | sets |
|---|---|---|---|---|
| `calls-per-second` | 1000 | 10000 | `limit-time` | `Limits::calls` |
| `canvas-screens` | 4 | 16 | `limit-memory` | `Limits::canvas_screens` |
| `init-ms` | 2000 | 10000 | `limit-time` | `Limits::init` |
| `log-mib` | 1 | 16 | `limit-memory` | `Limits::log` |
| `memory-mib` | 64 | 512 | `limit-memory` | `Limits::memory` |
| `tick-ms` | 50 | 200 | `limit-time` | `Limits::late` |

- `Given::limits(granted)`: for each declared key whose permission is
  granted, the value clamped to `[default, ceiling]`; otherwise the
  default. A value below the default is raised to it.
- Not configurable: `hard` (2 s), `stop` (500 ms), `late_row`,
  `pause`, `json`, stack, `random` size.
- `limit_permission(key)`; `ptyrc-store` refuses a manifest past a
  ceiling (`LIMITS`); `tests/protocol.rs` pins both tables and
  `PROTOCOL.md`.

### The `ptyrc:manifest` member (`Given::member`, `with_member`)

Added to the `init` JSON under `MEMBER = "ptyrc:manifest"`, winning
over an argument of that name:

```json
{"id", "version", "permissions": [{"name", "words"?}], "granted": [...],
 "limits": {KEY: N}, "frame"?}
```

- `limits`: only the keys whose permission is granted, each
  `min(value, ceiling)` (not raised to the default, unlike
  `Given::limits`).
- `frame`: present when given; the frame id from `layout` up (a
  degree of the ladder: `shape`, `words`, `text` count), else 0.
  Headless and unit runs force `frame` to `RAW` (0).
- Without `--manifest`: no member, default limits.

## Errors

`ptyrc_box::Error` (`error.rs`): how a guest ends. `Error::name()` is
the name logged and tested; `Display` is `NAME: detail`.

| variant | name | when | display detail |
|---|---|---|---|
| `Module(String)` | `bad-module` | not a module the engine takes; engine creation failed | engine message |
| `Import(String)` | `bad-import` | an import outside `ptyrc`, unknown, not a function, or of the wrong signature | `M.N: a guest imports from the module ptyrc alone` |
| `Export(String)` | `bad-export` | an export missing or mistyped (`memory`, `alloc`, `free`, `init`, `tick`, `event`, `stop`); `_start` present | the export |
| `Memory` | `memory` | the module asks more memory than the limit at instantiation | `more than the limit at the start` |
| `Time(&'static str)` | `time` | `start`, `init`, `tick`, `event`, `stop` past its bound | `WHAT ran past its bound` |
| `Pointer(String)` | `bad-pointer` | a pointer/length outside memory, a text over 4 MiB, `random` over 65536, a bad `alloc` result | the place |
| `Stack` | `stack` | stack overflow | `the stack ran out` |
| `Trap(String)` | `trap` | any other trap (`unreachable`, division, ...) | trap text |
| `Exit(i32)` | `exit` | the guest called `exit(code)`; also set by `Runner::stop` as `Exit(0)` | the code |
| `Host(String)` | `gone` | the driver's connection lost; also used for profile refusal live | the cause |

- A guest error is logged by the runner (`Runner::enter`) and becomes
  the runner's permanent state.
- Errors answered to the guest inside `call` are not `Error`s; they
  are `CallError { code, message, hint }` (`core.rs`), serialized as
  `{"error": {...}}` ([[host-functions#`call`|host-functions]]).
- Limits met without ending the guest are names in `Runner::met()`:
  `memory`, `late`, `paused`, `call`, `canvas`, `log`.

## Divergences

- `profile.rs` module doc says "seccomp, two filters"; the code
  installs three (kill, `clone3`→`ENOSYS`, allow/EPERM).
- The README lists `PR_SET_NO_NEW_PRIVS` as a step; `profile.rs`
  makes no such call itself and relies on `seccompiler` (not
  verified in the dependency's source here).

## See also

- [[box-overview]] — where the profile sits in the process model
- [[box-engine]] — `Limits` and how they are enforced
- [[host-functions]] — `asset.*` and the guest ABI
- [[app-manifest]] — the TOML these values come from
- [[permissions]] — `limit-memory`, `limit-time` at the pop-up
- [[server-hosted-apps]] — the driver building `--manifest`
