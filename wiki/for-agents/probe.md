# ptyrc-probe: system and git probes

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

The crate that reads the machine for store apps: `probe.git` (a
repository) and `probe.system` (processor, memory, network, logins,
listening ports, disks). It answers JSON. Parsers are pure (text in,
typed values out, no clock, no I/O); readers block and run on the
probe lane of the driver's worker. The `git` reader is hardened so a
hostile repository cannot make `git` run anything.

Sources: `rust/ptyrc-probe/README.md`, `rust/ptyrc-probe/src/{lib,git,system}.rs`,
`rust/ptyrc-probe/src/git/{parse,run}.rs`, `rust/ptyrc-probe/src/system/parse.rs`,
`rust/ptyrc-probe/tests/{git_parse,git_repo,system}.rs`, `.cargo/config.toml`,
`rust/ptyrc-server/src/driver/hostfn.rs`, `rust/ptyrc-cli/src/dev/probe.rs`,
`rust/ptyrc-box/src/hostfn.rs`.

## Crate

- `ptyrc-probe`, modules `git` (`git::parse`, `git::run`) and `system`
  (`system::parse`). Dependencies: `rustix` (`fs`, `param`, `process`:
  clock ticks, page size, `statvfs`, process-group kill),
  `serde_json`.
- Ported from the Python modules `_gitprobe.py` and `_probe.py` of
  [[client-apps-python]].

## Consumers

| consumer | use |
|---|---|
| `ptyrc-server` `driver/hostfn.rs` | host functions `probe.git`, `probe.system` for apps ([[host-functions]], [[server-hosted-apps]]) |
| `ptyrc-server` `hostio.rs` | per-app `Sampler`, the `git` program path (`PathBuf "git"`, replaced by a fake in tests) |
| `ptyrc-cli` `dev/probe.rs` | `ptyrc dev probe git [DIR]`, `ptyrc dev probe system`: a live answer as JSON, used as a fixture for `ptyrc dev test --probe git=FILE.json` ([[cli-dev]]) |
| `ptyrc-box` `hostfn.rs` | does not link the crate: headless answers come from `--probe` fixtures; not held: `{"repo": null, "degree": "none"}` / every system part empty with `"degree": "none"` ([[box-headless]]) |
| store apps `git`, `monitor` | the only shipped apps that ask ([[store-apps]]) |

Permissions: `probe-git`, `probe-system` (manifest names, `ptyrc-store/src/manifest.rs`;
[[permissions]], [[app-manifest]]). Not held: the `not_held()` answers.

## probe.git

### API (`git.rs`)

| item | meaning |
|---|---|
| `enum Part` | `Head, Changes, Log, Stashes, Branches, Worktrees, Days, State`; `Part::ALL`, `name()`, `parse(&str)` |
| `struct Ask {parts, log: u32, since: Option<String>}` | default: all parts, `log = LOG` |
| `Ask::from_json(&Value) -> Result<Ask, String>` | `null` → default; `parts` a list of names (duplicates dropped); `log` an integer clamped to `1..=LOG_MAX`; `since` a string. `repo` is ignored (the driver's). Err text becomes the `bad-params` hint |
| `struct Now {at: f64, offset: i64}` | epoch seconds; zone offset east of UTC (for `days`) |
| `probe(dir, &Ask, Now) -> Value` | uses `git` from `PATH` |
| `probe_with(program, dir, &Ask, Now)` | another `git` (tests, driver's configurable path) |
| `discover(dir) -> Option<(gitdir, common)>` | without `git`: walk ancestors for `.git` (directory, or file `gitdir: PATH`), then `commondir` inside; canonical paths; files read at most 4096 bytes |
| `stamp(gitdir, common, &Ask) -> String` | 16 hex digits |
| `progress(gitdir) -> (String, Option<f64>)` | open operation and its start mtime |
| `not_held()` | `{"repo": null, "degree": "none"}` |

Constants: `LOG` 30, `LOG_MAX` 200, `CHANGES` 500, `LIST` 500,
`parse::DAYS` 112, `parse::SEP` `\x1f`.

### Answer

- `since` equal to the current stamp (computed via `discover`, no
  `git` run): `{"unchanged": true, "stamp": S}`.
- No repository, no `git`, or `rev-parse` fails (including
  `safe.directory` refusal): `{"repo": null, "stamp": ""}`.
- Else `{"repo": {...}, "stamp": S}`. `repo` holds `name` (last
  component of the work-tree root), `now` (`Now::at`), and per part
  asked:

| part | value |
|---|---|
| `head` | `{oid (7 chars, "" when initial), branch (null detached), upstream, ahead, behind, gone, initial}` |
| `changes` | `changes: [{kind, code, path, added, deleted}]` (first 500; `added`/`deleted` from numstat, null for untracked/conflict/binary) and `counts: {staged, unstaged, untracked, conflict}` (over all) |
| `log` | `[{oid, at, author, subject, refs, graph}]`; empty when initial |
| `stashes` | `[{n, at, subject}]` |
| `branches` | `[{name, current, at, upstream, ahead, behind, gone, subject}]`, by committer date descending |
| `worktrees` | `[{name (last component), oid, branch, flags, current}]` |
| `days` | 112 commit counts per local day, today last |
| `state` | `state` (`"rebase N/M"`, `"am N/M"`, `merge`, `cherry-pick`, `revert`, `bisect`, or `""`), `state_since`, `dirty_since` (oldest mtime of a changed tracked file; the index's mtime if none readable) |

Lists capped at `LIST`. No absolute path appears in an answer.

### Stamp

Hash (`DefaultHasher`) of the git and common directories, `ask.parts`,
`ask.log`, and the mtimes (ns, 0 when absent) of:

- in the git directory (`WATCH`): `HEAD`, `index`, `logs/HEAD`,
  `MERGE_HEAD`, `CHERRY_PICK_HEAD`, `REVERT_HEAD`, `BISECT_LOG`,
  `rebase-merge/msgnum`, `rebase-apply/next`;
- in the common directory (`SHARED`): `refs/stash`, `FETCH_HEAD`,
  `packed-refs`, `worktrees`, `refs/heads`, `config`.

The work tree is not watched: an edited, unstaged file keeps the
stamp.

### Commands (`git/run.rs`)

`COMMANDS` = verbs ever run: `rev-parse status diff-files diff-index
log stash for-each-ref worktree`. `enum Cmd` fixes every argument
(only `Log`'s count and `Days`' start vary):

| `Cmd` | arguments after the common prefix |
|---|---|
| `Locate` | `rev-parse --show-toplevel --absolute-git-dir --git-common-dir --show-object-format` |
| `Status` | `status --porcelain=v2 --branch -z --ignore-submodules=all` |
| `DiffFiles` | `diff-files --numstat -z --no-ext-diff --no-textconv --ignore-submodules=all` |
| `DiffIndex` | `diff-index --cached --numstat -z --no-ext-diff --no-textconv --ignore-submodules=all HEAD` |
| `Log(n)` | `log --graph --no-color --no-show-signature --format=<SEP>%h<SEP>%ct<SEP>%an<SEP>%D<SEP>%s -n N` |
| `Days(since)` | `log --no-show-signature --format=%ct --since=@SINCE` (`SINCE` = now - 113 days) |
| `Stashes` | `stash list --format=%gd<SEP>%ct<SEP>%gs` |
| `Branches` | `for-each-ref --sort=-committerdate --format=%(refname:short)<SEP>%(HEAD)<SEP>%(committerdate:unix)<SEP>%(upstream:short)<SEP>%(upstream:track)<SEP>%(contents:subject) refs/heads` |
| `Worktrees` | `worktree list --porcelain -z` |

Common prefix built by `Git::argv`: `--no-pager --no-optional-locks -C
DIR`, then (all but `Locate`) `--attr-source=<empty tree>` (sha1
`4b825dc6…`, sha256 `6ef19b41…`; unknown format: the command does not
run), then `-c` for each of `core.fsmonitor=false
core.hooksPath=/dev/null core.pager=cat core.quotePath=false
core.attributesFile=/dev/null log.showSignature=false color.ui=false
protocol.allow=never submodule.recurse=false`. For commands that read
the work tree (`Status`, `DiffFiles`, `DiffIndex`): each filter driver
named `filter=NAME` in `info/attributes` of the git and common
directories gets `-c filter.NAME.clean= -c filter.NAME.smudge= -c
filter.NAME.process= -c filter.NAME.required=false`; more than
`FILTERS` (32) names or an unreadable file: these commands are not run.

Environment and process (`Git::run`): every `GIT_*` variable of the
driver removed, then `GIT_OPTIONAL_LOCKS=0`, `GIT_TERMINAL_PROMPT=0`,
`GIT_CONFIG_NOSYSTEM=1`, `GIT_ATTR_NOSYSTEM=1`, `GIT_NO_LAZY_FETCH=1`,
`SSH_ASKPASS` removed, `LC_ALL=C`; stdin null, stderr null, own
process group. `bounded()`: output read on a thread; past `TIMEOUT`
(2 s) or `LIMIT` (4 MiB) the whole group is SIGKILLed and the result is
`None`; non-zero exit is `None`.

Flow of `read()`: `Locate` → `parse_locate` (4 lines: root, git dir,
common dir relative to `dir` or absolute, object format) → stamp →
`Git::arm(format, filters)` → `Status` once if `head`, `changes` or
`state` is asked → `DiffFiles`, `DiffIndex` (skipped when initial) for
line counts → the other parts.

The README's "Audit" table maps each code-execution vector (fsmonitor,
hooks, pager, filters via `.gitattributes`/`core.attributesFile`/
`info/attributes`, external diff, textconv, signature verification,
lazy fetch, submodules, aliases, includes, colour, credentials) to the
switch that closes it. Residual: `core.worktree` may point elsewhere;
the user's global config is read (not the system's).

### Parsing rules (`git/parse.rs`)

A field that does not parse gives its zero, never an error.

- `parse_status`: `# branch.oid` (`(initial)` → `initial`, else first
  7 chars), `# branch.head` (`(detached)` → none), `#
  branch.upstream` (sets `gone` until a `# branch.ab` line clears it),
  `# branch.ab +A -B`; entries `1`/`2` give a `Staged` change for X
  and an `Unstaged` change for Y when not `.` (`2` consumes the next
  NUL field, the original path); `u` → `Conflict` `U`; `?` →
  `Untracked` `?`.
- `parse_numstat`: path → `(added, deleted)`; binary files count none.
- `parse_log`: a line with `SEP` starts a commit (graph prefix before
  it, `*` if empty; refs split on `,`); a line without it appends to
  the previous commit's `graph`.
- `parse_stashes`: `stash@{N}` → `n`.
- `parse_branches`: `%(upstream:track)` `[ahead A, behind B]` and
  `gone`.
- `parse_worktrees`: blocks split on `\0\0`; `HEAD` → 7 chars,
  `branch` without `refs/heads/`, flags of `bare detached locked
  prunable`.
- `parse_days(text, now, offset, days)`: commit times bucketed per
  local day (midnight from `now + offset`), today at index `days-1`.

## probe.system

### API (`system.rs`)

| item | meaning |
|---|---|
| `enum Part` | `Glance, Logins, Listeners, Disks` |
| `struct Ask {parts, top}` | default all parts, `top = TOP` (5) |
| `Ask::from_json` | `parts` names (`glance, logins, listeners, disks`); `top` integer, `min(TOP_MAX = 16)` (0 allowed) |
| `not_held(&Ask)` | each asked part empty, `"degree": "none"` |
| `struct Paths {proc, sys, dev, utmp, sessions, passwd}` | default `/proc`, `/sys`, `/dev`, `/run/utmp`, `/run/systemd/sessions`, `/etc/passwd`; tests substitute a fake tree |
| `Sampler::new()`, `with_paths(Paths)` | state kept per app (last two samples, process scan, socket owners) |
| `Sampler::probe(&Ask, now) -> Value` | `now` epoch seconds; non-Linux: each part empty plus `"unsupported": true` |
| `Sampler::glance/logins/listeners/disks` | each part alone |
| `glance_json(&Glance)` | serialisation |

Constants: `TOP` 5, `TOP_MAX` 16, `SAMPLE` 1.0 s, `OWNED` 5.0 s,
`READ` 16 MiB per file read.

### Parts and sources

| part | JSON | read from |
|---|---|---|
| `glance` | `{cpu, cores: [..], load: [1,5,15], memory {total, available, swap_total, swap_free}, uptime, rx, tx, top [{pid, name, cpu, mem}]}` | `/proc/stat`, `/proc/meminfo`, `/proc/loadavg`, `/proc/uptime`, `/proc/net/dev` minus `lo` and `/sys/devices/virtual/net/*`, `/proc/<pid>/stat` |
| `logins` | `{now, seats [{user, origin, ttys, login, idle, what}]}` | `/run/utmp` (else `/run/systemd/sessions/*`, `*.ref` skipped), `/dev/<tty>` atime, `/proc/<tpgid>/comm` |
| `listeners` | `[{addr, port, user, process}]` | `/proc/net/tcp`, `/proc/net/tcp6`, `/proc/*/fd` links `socket:[INODE]`, `/proc/<pid>/comm`, `/etc/passwd` |
| `disks` | `[{point, device, size, used, free}]` | `/proc/mounts`, `stat` (device id), `statvfs` |

Rules:

- `glance`: a new sample when the last is `SAMPLE` old or `now` went
  back; otherwise the last two again. Shares between the last two
  samples; the first answer has zero rates and an empty `top`. `cpu`,
  `cores` in [0,1] from `(idle incl. iowait, total of first 8 fields)`
  ticks. `top`: processes present in both samples, `cpu` = ticks delta
  / `hz` / seconds (share of one core), `mem` = rss pages × page size;
  sorted by cpu, then mem, then pid; truncated to `top`.
  `available` = `MemAvailable`, else `MemFree + Buffers + Cached`.
  `rx`, `tx` bytes/s.
- `logins`: utmp records (`UTMP` = 384-byte glibc 64-bit record,
  `ut_type == USER_PROCESS` (7), non-empty user; a torn last record
  ignored) or logind files with `CLASS=user`; kept only when the
  leader pid exists. `idle` = now − atime of `/dev/<tty>`; `what` =
  `comm` of the tty's foreground group (matched via `tty_nr` =
  `st_rdev`). A tty name that is absolute or has `..`/empty components
  is not looked up. `origin`: `local` (empty host or `:N`), `tmux`,
  `screen`, else the host. `seats`: grouped by (user, origin), `login`
  the earliest, `idle`/`what` of the least idle, most recent login
  first.
- `listeners`: state `0A` (LISTEN) only; addresses decoded from host
  order words; loopback excluded (mapped IPv4 too). Owners rescanned
  when the socket set changes or after `OWNED` s; only readable
  `/proc/<pid>/fd` (own processes, all for root). `0.0.0.0` and `::`
  of the same port/user/process merge into `*`. Sorted by port, `*`
  first.
- `disks`: `/dev/*` devices except `/dev/loop*` and `squashfs`,
  `iso9660`, `udf`; one per device at its shortest mount point, then
  one per filesystem by `st_dev`; `f_blocks == 0` skipped. Sizes use
  `frsize` (or `bsize` when 0); `free` = `bavail` (unprivileged).
  `\NNN` octal escapes of `/proc/mounts` decoded.

## Rate and caching in the driver

`driver/hostfn.rs`:

- `git_job`: repo is either a named directory or a child's cwd
  (`/proc/<pid>/cwd`, re-read each call). `PROBE_EVERY` = 1 s per app:
  within the second, the same params (key = dir, parts, log) get the
  last answer (or `unchanged` if `since` matches its stamp); different
  params get `not-usable` "probe.git: one read a second". `Now` from
  the driver's wall clock and its `local` zone offset.
- `system_job`: one `Sampler` per app, created on first use.
- A `repo` naming a file is refused (`probe.git: repo: … is a file,
  not a directory`).

## Tests

- `tests/git_parse.rs`: fixtures for every parser, `Ask::from_json`,
  `commands_fixed` (argv), `attribute_filters`.
- `tests/git_repo.rs`: real repositories under
  `CARGO_TARGET_TMPDIR/probe-git/<name>-<pid>`, with a `git-wrap`
  setting `GIT_CONFIG_GLOBAL=/dev/null` and `GIT_CEILING_DIRECTORIES`.
  Cases: answer shape, `no_path`, `read_only` (nothing written),
  `stamp`, `hostile` (markers at each vector of the audit table; after
  probes none exists while plain `git status`/`git log` trigger them),
  `info_attributes`, `no_lazy_fetch`, `hang_cut` (a fake `git` that
  hangs is cut at 2 s with its child), `output_bounded` (5 MiB gives
  nothing).
- Git safety of the test suite itself:
  - `.cargo/config.toml` (repository root) sets
    `GIT_CEILING_DIRECTORIES = { value = "target", relative = true }`:
    `git` started under `target/` cannot reach the checkout's `.git`.
  - `isolated(cwd)` builds fixture commands with the ceiling at
    `CARGO_TARGET_TMPDIR` and the repository-selecting variables
    (`GIT_DIR`, `GIT_WORK_TREE`, `GIT_INDEX_FILE`, `GIT_COMMON_DIR`,
    `GIT_OBJECT_DIRECTORY`, `GIT_ALTERNATE_OBJECT_DIRECTORIES`,
    `GIT_NAMESPACE`) removed.
  - `tree_out_of_reach`: plain `git rev-parse --absolute-git-dir` in a
    fixture directory must fail (the ceiling works).
  - `tree_config_clean`: the checkout's `.git/config` must not mention
    `CARGO_TARGET_TMPDIR` (no fixture leaked into it).
  - `script()` writes executables via `cp` from a child process to
    avoid `ETXTBSY` under parallel test threads.
- `tests/system.rs`: parsers on fixtures, a fake `Paths` tree
  (`sampler_glance`, `sampler_logins`, `sampler_listeners`), and
  `the_machine` on the real host.

Run: `cargo test -p ptyrc-probe` ([[build-test-lint]]).

## Divergences

- The brief and some notes refer to `rust/ptyrc-probe/.cargo/config.toml`;
  the file is `.cargo/config.toml` at the repository root.

## See also

- [[host-functions]] — `probe.*` among the host functions
- [[server-hosted-apps]] — the driver's worker lanes
- [[cli-dev]] — `ptyrc dev probe`, `dev test --probe`
- [[store-apps]] — `git` and `monitor`
- [[permissions]] — `probe-git`, `probe-system`
- [[conventions]] — git rules for agents and tests
