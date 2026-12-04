# Storage and files

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

Two host functions give an app a disk without a path: `storage.*`, a small key-value table per identity, and `file.*`, the files the user named at the start, reached by handle. Both run on the driver's disk worker; both open by descriptor without following links. `store.rs`, which finds an installed store app and its named files at `app.start {store}`, is covered here for the file part.

Sources: `rust/ptyrc-server/src/{storage,files,store}.rs`, `rust/ptyrc-server/src/driver/hostfn.rs` (`host_call`, `count_write`, `admit`, `no_app`), `rust/ptyrc-server/src/driver/own.rs` (`file_of`), `rust/ptyrc-server/src/apps.rs` (`Given`, `App::file`, `Named`), `rust/ptyrc-server/src/hostio.rs` (`State::storage`, `Lane::Disk`), `plan/design.md` ("Protocol", Host functions).

## Common rules

- Gate: `storage.*` needs `storage`; `file.stat`, `file.read`, `file.list` are open (the handle is the grant); `file.write` needs `files-write` ([[permissions]]).
- Only a connection bound to an app (`auth`) with an identity has storage or files; else `not-usable` "no app: storage/a file belongs to an app". A native app is served as a store app: storage under `native/NAME`; it is given no files (only `app.start {store, files}` sets handles).
- Not in a `batch`: `bad-request`.
- Pending: the job runs on the disk lane (one thread, `Lane::Disk`, jobs in order), answered when done. 64 queued jobs per lane, then `not-usable` ("host busy").
- Rate: `storage.set` and `file.write` share one window per app: `WRITES_A_SECOND` = 16 per second (`Driver::writes`, `admit`), then `not-usable` with hint "keep the value in memory...". The window map is pruned past 256 entries.
- I/O failures are `not-usable` with the errno text.

## storage.*

Root: `storage::root()` = `<state>/ptyrc/storage`, `<state>` = `$XDG_STATE_HOME` if absolute, else `$HOME/.local/state` (`ptyrc_store::Dirs::from_env`). No home: `not-usable` "storage: no home".

Directory of an identity: `storage::dir_name(key)`: bytes outside `[A-Za-z0-9._-]` as `%XX` (uppercase hex), as `ptyrc_store::Origin::dir_name`. Examples: `native/clock` -> `native%2Fclock`; `example.org/a/b` -> `example.org%2Fa%2Fb`.

```
$XDG_STATE_HOME/ptyrc/storage/          0700
└── native%2Fclock/                     0700
    ├── settings                        0600, one value
    └── .settings.new                   transient temp of a write
```

| constant | value |
|---|---|
| `MAX_VALUE` | 256 KiB a value |
| `MAX_KEYS` | 64 keys |
| `QUOTA` | 1 MiB all values |
| key rule | 1..=64 bytes of `[A-Za-z0-9._-]`, not starting with `.` (`valid_key`) |

| method | params | result | notes |
|---|---|---|---|
| `storage.get` | `key` | `{"value": str \| null}` | absent, a link, not a regular file: `null`; read lossily as UTF-8 |
| `storage.set` | `key`, `value`: str | `{"used": bytes, "quota": 1048576}` | over a bound: `not-usable` "storage: full", nothing written |
| `storage.remove` | `key` | `{}` | absent: ok; a directory under the name is left |
| `storage.list` | none | `{"keys": [{"key","size"}], "used", "quota"}` | regular files of valid names, sorted |

Bad key: `bad-params`, hint the key rule. `value` not a string: `bad-params` (the app encodes JSON or base64 itself).

`storage::Table` mechanics: the root is opened `O_RDONLY|O_DIRECTORY|O_NOFOLLOW|O_CLOEXEC`; the app's directory made by `mkdirat` 0700 (on `set` only) and opened the same way; values by `openat` with `O_NOFOLLOW|O_NONBLOCK`. A write: `.KEY.new` created `O_EXCL|O_NOFOLLOW` 0600, written, `fsync`ed, `renameat` over the key (a link in its place is replaced, never followed). Quota check before writing: new total, key count, value size.

Lifetime: kept across updates of an app; removed by `ptyrc store rm --purge` ([[cli-store]]).

## file.* and handles

### Where handles come from

`app.start {store, args, files}`: the launcher resolves file and dir options against the manifest ([[app-options]]) and sends `files: [{"handle": "f0", "path", "kind": "file"|"dir", "write", "default"}]`, paths absolute and canonical. `store::resolve` checks each again on disk (`options::check_named`: canonical; a regular file or a directory; a file to write may be absent but its directory canonical); else `bad-params`. The option's value in `args` becomes `{"file": HANDLE, "name"}`.

The handles are stored on the app entry (`App::given.files: Vec<Handle>`), kept across a restart, written to no file, never told to the app as paths. `App::file(handle) -> Option<Named { path, kind, writable }>`; `writable` = the manifest's `write` and `files-write` held. `Driver::file_of(conn, handle)` looks it up for the connection's app.

### Methods

| method | params | result |
|---|---|---|
| `file.stat` | `file`; `name` for a dir handle | `{"exists": false}` or `{"exists": true, "size", "mtime_ms"}` |
| `file.read` | `file`, `name`, `as`: `text` (default) \| `base64`, `offset` = 0, `len` = 1 MiB (capped) | `{"text" \| "base64", "size", "mtime_ms", "eof"}` |
| `file.list` | `file` (a dir handle) | `{"entries": [{"name","size"}]}` |
| `file.write` | `file` (a file handle); `text` or `base64` (exactly one); `if_mtime_ms` | `{"size","mtime_ms"}` |

| constant | value |
|---|---|
| `MAX_READ` | 1 MiB per answer |
| `MAX_FILE` | 16 MiB file size readable |
| `MAX_WRITE` | 1 MiB per write (the whole content) |
| `MAX_ENTRIES` | 1024 entries listed |
| name rule | as a storage key |

Errors (`files::request`, checked on the loop before the job):

- Unknown handle: `no-file` `no file "f0"`, hint `[options] x = { type = "file" }` (`files::no_handle`).
- `name` breaking the rule: `bad-params`. `name` or `file.list` on a file handle: `bad-params`. A dir handle without `name` (but `file.list`): `bad-params`. `file.list {name}`: `bad-params` (never deeper).
- `file.write` on a dir: `bad-params`; not writable: `denied`, hint "`write = true` and `files-write`"; neither or both of `text`/`base64`, bad base64, over 1 MiB: `bad-params`.
- `file.read` `as` other than `text`/`base64`, non-integer `offset`/`len`: `bad-params`.

On the worker (`Request::run`):

- `place()`: the directory holding the name (the handle itself for a dir, the parent for a file) is opened `O_DIRECTORY|O_NOFOLLOW`; its real path (`readlink /proc/self/fd/N`) must equal the path named, else `not-usable` "moved since it was named".
- `open_leaf`: `openat(name, O_NOFOLLOW|O_NONBLOCK)`; a regular file or nothing (absent, a link, a FIFO, a device: absent).
- `file.read` of an absent leaf: `no-file`; over 16 MiB: `not-usable`. Text is decoded lossily; `eof` when the piece reaches the end.
- `file.list`: regular files with valid names, sorted, truncated to 1024.
- `file.write`: `if_mtime_ms` given and not the current mtime (or a non-number, or no regular file): `not-usable` "changed since it was read", nothing written. A directory under the name: `not-usable`. Temp `.<pid>.ptyrc-new` in the same directory (`O_EXCL|O_NOFOLLOW`), mode of the file replaced (0600 for a new one) via `fchmod`, written, `fsync`ed, `renameat` over the name.

`mtime_ms` is `st_mtime * 1000 + nsec / 1e6`.

## probe.git and dir handles

`probe.git {repo}` takes a dir handle (a file handle: `bad-params`; unknown: `no-file`); absent, it reads `/proc/<wrapped pid>/cwd` at each request. See [[rpc-methods#Host functions]] and [[probe]].

## Tests

Unit tests in `rust/ptyrc-server/src/storage.rs` (`set_get_remove_list`, `bad_keys`, `the_quota`, `origins_do_not_meet`, `links_are_not_followed`, `the_directory_agrees_with_the_store`), `files.rs` (`read_stat_write`, `the_checks_of_the_params`, `a_directory`, `a_link_planted_after_the_naming`, `bounds`), `rust/ptyrc-server/src/driver/hostfn.rs` (`sixteen_writes_a_second`); end to end `rust/ptyrc-cli/tests/hostfn.rs` (`held_by_an_app`, `not_held_lowered_or_denied`, `the_users_connection`, `files_and_probes_of_a_store_app`).

## See also

- [[host-functions]] — the same functions as the guest calls them, and the headless runner's twin
- [[permissions]] — `storage`, `files`, `files-write`
- [[app-options]] — file and dir options that make handles
- [[server-hosted-apps]] — how a store app is started
- [[rpc-methods]] — the other host functions
