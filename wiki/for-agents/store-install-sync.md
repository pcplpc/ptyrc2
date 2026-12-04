# Store install and sync

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

Where an app comes from (origins), how it is fetched without trusting
the remote (git), where and how it is installed (`Dirs`, `apps.lock`,
the store lock), how ptyrc's own apps are found (shipped), and how a
registry copy is refreshed (sync).

Sources: `rust/ptyrc-store/src/origin.rs`, `rust/ptyrc-store/src/git.rs`,
`rust/ptyrc-store/src/install.rs`, `rust/ptyrc-store/src/shipped.rs`,
`rust/ptyrc-store/src/sync.rs`, `rust/ptyrc-store/src/index.rs`
(`fetch_checked`), `rust/ptyrc-store/tests/{fetch,install,shipped,index,manifest}.rs`

## Origins

```rust
pub struct Origin { /* host, path, sub, local, hosted: private */ }
pub enum Reference { Head, Name(String), Commit(String) }
pub enum Remote { Https(String), Local(PathBuf), Registry(String) }
Origin::parse_spec(spec) -> Result<(Origin, Option<Reference>)>   // ORIGIN[@REF], split at the last '@'
Origin::parse(spec) -> Result<Origin>
Origin::local(dir, sub) -> Result<Origin>
origin::parse_base(base) -> Result<String /* host */>
```

Accepted spellings (`ErrorKind::Origin` otherwise; hint lists the
forms):

| form | kind | `id()` |
|---|---|---|
| `host/owner/repo[#path]` | git | `host/owner/repo[#path]` |
| `https://host/owner/repo[.git][/][#path]` | git | same, `.git` stripped |
| `host/NAME`, `https://host/NAME` | hosted | `host/NAME` |
| `http://127.0.0.1[:port]/NAME`, `http://localhost[:port]/NAME` | hosted, loopback | `127.0.0.1:port/NAME` |
| `local:/abs/dir[#path]` | local (dev, tests) | `local:/abs/dir[#path]` |

Rules:

- No whitespace or control character; no `::` (git transports); a
  scheme other than `https://` (or `http://` for a loopback hosted
  origin): `https only`. No `?`, `@`, `%` after the scheme.
- Host: lower-cased; labels `[a-z0-9-]`, 1 to 63, not starting or
  ending `-`; at most 253; optional `:port` of 1 to 5 digits.
- git path: at least two segments `owner/repo[/...]`; each segment 1 to
  100 of `[A-Za-z0-9._-]`, not starting `.` or `-`.
- Exactly one segment: hosted. Its host must contain a `.` or be
  loopback (so `ptyrc/NAME` is refused); NAME by `is_name(_, 64)`; no
  `#path`.
- `#path`: trailing `/` stripped, `check_rel_path`, each component as a
  segment.
- local: absolute, no `:`, no `.`/`..` component, no control.
- `id()` at most `MAX_ID` = 200 bytes.
- Two spellings of one repository compare equal (normalised fields).

Accessors: `id()`, `Display` (= `id()`), `is_local()`, `is_hosted()`,
`name()` (hosted NAME), `host()`, `sub()`, `remote()` (`Https("https://host/path")`,
`Local(path)`, `Registry(base_of(host))` where `base_of` is `https://host`,
or `http://host` for loopback), `dir_name()`, `registry_path()`.

- `dir_name()`: `id()` with every byte outside `[A-Za-z0-9._-]` as
  `%XX` (upper-case hex). One file name; never `.`, `..`, or holding
  `/`. Example: `github.com/a/b#x` -> `github.com%2Fa%2Fb%23x`.
- `registry_path()`: `apps/<host>/<path>[/<sub>].toml` with `:` in the
  host as `_`; `None` for local.
- `parse_base(base)`: `https://HOST`, or `http://HOST` only when HOST is
  loopback; nothing after the host; error kind `Registry`.

`Reference::parse(s)`: `HEAD`; 40 or 64 hex digits (any case, stored
lower) as `Commit`; else a ref name as `git check-ref-format` accepts:
1 to 255 bytes, not starting `-`, `/`, `.`, not ending `/`, `.`,
`.lock`, no `..`, `//`, `@{`, `/.`, no space, control, `~ ^ : ? * [ \ @`.

## Git

`git::Repo`: a bare repository of ours, holding fetched commits, at
`<cache>/ptyrc/git/<dir_name>.git` (`Dirs::git`).

```rust
Repo::open(dir) -> Result<Repo>            // creates bare: init.defaultBranch=main, empty template
Repo::max_fetch(self, bytes) -> Repo       // default MAX_FETCH
repo.fetch(&Remote, &Reference) -> Result<String /* commit */>
repo.commit(rev) -> Result<String>         // resolve main, HEAD~1, an id (review)
repo.tree(commit, sub) -> Result<GitTree>  // GitTree: Tree, id()
git::is_oid(s) -> bool                     // 40 or 64 lower-case hex
```

### Safety rules

Every `git` command (`Repo::git`):

- environment cleared except `PATH`, `HTTPS_PROXY`/`https_proxy`,
  `ALL_PROXY`/`all_proxy`, `NO_PROXY`/`no_proxy`, `SSL_CERT_FILE`,
  `SSL_CERT_DIR`; then `HOME` and `XDG_CONFIG_HOME` = the bare repo
  (no user config, `.netrc`), `LC_ALL=C`, `GIT_CONFIG_NOSYSTEM=1`,
  `GIT_CONFIG_GLOBAL=/dev/null`, `GIT_ATTR_NOSYSTEM=1`,
  `GIT_TERMINAL_PROMPT=0`, `GIT_PROTOCOL_FROM_USER=0`,
  `GIT_NO_LAZY_FETCH=1`, `GIT_NO_REPLACE_OBJECTS=1`,
  `GIT_ALLOW_PROTOCOL` = the one protocol (or `none`);
- `-c` settings: `protocol.allow=never` then
  `protocol.<p>.allow=always` for the one protocol (`https`, or `file`
  for a local origin); `core.hooksPath=/dev/null`,
  `core.fsmonitor=false`, `core.askPass=`, `credential.helper=`,
  `fetch.fsckObjects=true`, `transfer.fsckObjects=true`,
  `fetch.recurseSubmodules=false`, `submodule.recurse=false`,
  `gc.auto=0`, `maintenance.auto=false`,
  `http.followRedirects=initial`, `http.lowSpeedLimit=1000`,
  `http.lowSpeedTime=30`, `protocol.version=2`,
  `fetch.unpackLimit=1`, `transfer.unpackLimit=1` (packs kept whole so
  the size bound watches one growing file);
- `--git-dir=<repo>`; stdin null.

`fetch`:

- `Remote::Https(u)` re-checked (starts `https://`, no `::`, no space or
  control); `Remote::Local(p)` absolute, no `:`, as `file://p`;
  `Remote::Registry` refused (`hosted::fetch_archive` instead).
- Ref deletes `refs/ptyrc/want`, then `git fetch --quiet --no-tags
  --no-recurse-submodules --no-write-fetch-head --no-auto-gc
  --no-auto-maintenance --depth=1 -- URL +SRC:refs/ptyrc/want`, SRC
  `HEAD`, the ref name (re-validated) or the commit id.
- Bounded: new pack files are polled every 10 ms; past `max_fetch`
  bytes (`MAX_FETCH` 64 MiB) the process tree is killed, new packs and
  lock files (`shallow.lock`, `packed-refs.lock`,
  `refs/ptyrc/want.lock`) removed, `refs/ptyrc/want` deleted; error
  hint: a repository of the app alone, or a `#path` in a smaller one.
- stderr: last 64 KiB kept; shown cleaned (`clean`: newlines to spaces,
  control characters dropped, last 500 characters).
- The commit is `refs/ptyrc/want^{commit}`; for `Reference::Commit`, it
  must equal the asked id (`asked X, got Y`).
- Errors `ErrorKind::Fetch`; hints by reference kind; `fsck` failures
  hint at a path with `..`/`.git` or a bad mode. `git` absent: hint
  `install git`.

`tree(commit, sub)`: resolves the (sub)tree with `git cat-file -t`;
`GitTree::nodes` lists it with `git ls-tree -r -t -l -z --full-tree
--end-of-options TREE` (nothing checked out): mode `100644`/`100755` is `File`, `040000`
`Dir`, `120000` `Symlink`, `160000` `Submodule`, other `Other`;
non-UTF-8 paths refused. `GitTree::read` runs `git cat-file blob ID`
and refuses a blob whose length differs from the listed size.

## On-disk layout

```rust
pub struct Dirs { pub data, pub state, pub cache, pub config: PathBuf, pub shipped: Option<PathBuf> }
Dirs::from_env() -> Result<Dirs>   // XDG_* (absolute only), else HOME/.local/share, .local/state, .cache, .config
Dirs::under(root) -> Dirs          // root/{data,state,cache,config}, shipped = root/shipped (tests)
```

| method | path | mode / writer |
|---|---|---|
| `apps()` | `<data>/ptyrc/apps/` | 0700 |
| `app(o)` | `<data>/ptyrc/apps/<dir_name>/` | 0700 |
| `tree(o, c)` | `<data>/ptyrc/apps/<dir_name>/<commit>/` | dirs 0700, files 0400; `app.wasm` at its root for Rust |
| `lock()` | `<data>/ptyrc/apps.lock` | 0600 |
| `store_lock()` | `<data>/ptyrc/store.flock` | 0600 |
| `storage(o)` | `<state>/ptyrc/storage/<dir_name>/` | the driver's ([[storage-files]]) |
| `registry()` | `<cache>/ptyrc/registry/` | registry copies |
| `git(o)` | `<cache>/ptyrc/git/<dir_name>.git` | bare repos |
| `permissions()` | `<config>/ptyrc/permissions.toml` | the driver's grants ([[permissions]]) |
| `tokens()` | `<config>/ptyrc/tokens.toml` | 0600 ([[registry#Tokens]]) |
| `store()` | `<config>/ptyrc/store.toml` | 0600 ([[registry#store.toml]]) |

`install::mkdir` creates directories recursively with mode 0700.
`write_private(p, bytes)` writes `.<name>.tmp` (0600, `create_new`),
`fsync`, renames over `p`.

## Store lock

`StoreLock::take(dirs, on_wait) -> Result<StoreLock>`: exclusive
`flock` on `store.flock`; `on_wait` is called once if another holds it,
then blocks. The caller of every write (install, remove, sync, prune)
holds it. Not reentrant: a second `take` in one process waits for the
first.

## apps.lock

TOML, `deny_unknown_fields`, written by rename, sorted by origin:

```toml
[[app]]
origin = "github.com/someone/sand"   # Origin::id
id = "sand"
version = "0.3.0"
commit = "3f9c...40 or 64 hex"
tier = "approved"                     # untested | tested | approved
date = "2026-11-30"                   # YYYY-MM-DD, given by the caller
previous = "a41b..."                  # optional: kept until the new commit started
started = true                        # optional, omitted when false
```

```rust
pub struct Installed { origin, id, version, commit: String, tier: Tier, date: String,
                       previous: Option<String>, started: bool }
Lock::load(dirs) / save(dirs) / get(origin) / resolve(name)
```

`Lock::load`: absent file is empty; unparsable is `Install` error (hint:
remove it and add the apps again). `Lock::resolve(name)`: exact origin
id; else `Origin::parse(name)` normalised; else the one app whose `id`
is `name` (none: `not installed`; several: `the id of several apps`,
hint lists origins).

## Install

```rust
install::install(dirs, origin, tree, checked, commit, tier, date) -> Result<Installed>  // script app
install::install_built(dirs, origin, tree, checked, module: Option<&[u8]>, commit, tier, date)
```

1. `commit` must be `is_oid`; `date` `YYYY-MM-DD`.
2. `manifest::todos` non-empty: refused.
3. Rust without a module, or script with one: refused.
4. If `<app>/<commit>/` is absent: write into `<app>/.tmp-<commit>/`
   (removed first if present), files created 0600 then chmod 0400,
   `app.wasm` added for Rust, then rename to `<commit>/`. An existing
   tree is kept as is.
5. Lock entry replaced. `previous`/`started` transition:

| old entry | new `previous` | new `started` |
|---|---|---|
| none | none | false |
| same commit | old `previous` | old `started` |
| other commit, old started | old commit | false |
| other commit, old not started | old `previous` | false |

The caller holds the store lock and runs `install::prune` after.

Other calls:

| function | effect |
|---|---|
| `list(dirs)` | lock entries, sorted by origin |
| `trees(dirs, o)` | commit directories on disk (names that are `is_oid`), sorted |
| `prune(dirs, o)` | removes trees other than `commit` and `previous`; returns them |
| `started(dirs, o)` | sets `started`, clears `previous`, prunes (called at first start) |
| `all(dirs)` | lock entries, then shipped apps (`Shipped::installed`) whose manifest reads |
| `resolve(dirs, name)` | `ptyrc/NAME` -> shipped; else `Lock::resolve`; else a shipped app of that id. `(Installed, Option<Shipped>)` |
| `locate(dirs, name)` | `(Installed, tree dir)`; shipped Rust via `Shipped::tree`; absent tree: error, hint `ptyrc store add ORIGIN` |
| `remove(dirs, name)` | lock entry and `<app>/` removed; storage and grants kept |
| `purge_storage(dirs, o)` | removes `<state>/ptyrc/storage/<dir_name>/`; false if absent |
| `purge_grants(dirs, o)` | removes the table `[app."<origin id>"]` from `permissions.toml`, other lines kept verbatim; false if absent |

`purge_grants` keeps text outside the table untouched: a header line
starts the skipped region only if it parses as exactly `[app."ID"]`.

## Shipped apps

ptyrc's own store apps (`plugins/store-apps/NAME/`, [[store-apps]]).

| constant | value |
|---|---|
| `shipped::PREFIX` | `ptyrc/` |
| `shipped::ENV` | `PTYRC_STORE_APPS` |
| `shipped::CHECKOUT` | `plugins/store-apps` |
| stamp file | `.ptyrc-source` |

`shipped::root(data)`, first found is the only one:

1. `$PTYRC_STORE_APPS`, if absolute and a directory (set but not a
   directory: no shipped apps at all);
2. `plugins/store-apps` in the first ancestor of the canonical
   executable's directory that has it (a checkout, `target/debug/ptyrc`);
3. `<data>/ptyrc/shipped/` (an installed ptyrc).

- A shipped app is a directory `NAME` (`[a-z][a-z0-9-]*`, at most 64)
  holding `ptyrc-app.toml` whose `[app] id` equals `NAME` (else
  `Install` error). `shipped::list(dirs)` (sorted, each a `Result`),
  `shipped::get(dirs, NAME | ptyrc/NAME)`, `shipped::read(root, name)`,
  `origin(name)`, `name_of(origin)`.
- `Shipped::installed()`: tier `Shipped`, commit = ptyrc's
  `CARGO_PKG_VERSION`, `date` empty, `started` true. Never in
  `apps.lock`; never fetched, updated or removed by the store.
- `Shipped::tree(dirs)`: a script's tree; a Rust app's tree when
  `app.wasm` is in it; else `<cache>/ptyrc/shipped/NAME/tree/` if the
  stamp equals `source()`; else `ErrorKind::Build` `not built`, hint
  `ptyrc app ptyrc/NAME builds it`.
- `source()`: `DefaultHasher` over `CARGO_PKG_VERSION`, `PTYRC_APP`,
  each checked file's path and bytes; 16 hex digits and a newline.
- `Shipped::build(dirs, on_build)`: under `build::lock(cache)`
  (re-checks after waiting, so a second caller takes the first's
  result); `check`, `Toolchain::find`, `on_build(&toolchain)`, build
  `unconfined` in `cache/work` (removed after), copy files and
  `app.wasm` to `cache/tree.new`, rename to `cache/tree`, write the
  stamp.

## Sync

```rust
sync::sync(reg: &Registry, now: SystemTime, max_age: Option<Duration>) -> Synced
pub enum Synced { Local, Fresh, Fetched { commit }, Stale { error, since: Option<u64> }, Missing { error } }
sync::stamp(reg) -> Option<(u64 /* seconds */, String /* commit */)>
sync::export(tree, out) -> Result<()>
```

| constant | value |
|---|---|
| `MAX_AGE` | 24 h (git or local-repo registry) |
| `MAX_AGE_API` | 60 s (registry server) |
| `MAX_REGISTRY_FETCH` | 64 MiB of packs |
| `MAX_EXPORT` | 64 MiB of pointer files in all |
| `MAX_POINTER` | 1 MiB per pointer |
| `MAX_INDEX` | 32 MiB (`index.json`, also the server GET cap) |
| `MAX_FILES` | 100 000 pointer files (server: apps) |
| `STAMP` | `.fetched`, content `SECONDS COMMIT\n` |

- `path` registry: `Local`, nothing done.
- Copy younger than `max_age` (`None`: always fetch): `Fresh`.
- git registry (`url`): `Repo::open(<registry>/.NAME-git)`
  `.max_fetch(MAX_REGISTRY_FETCH)`, fetch `HEAD` (depth 1, same
  hardening), `export` the tree into `.NAME-new`: keep `index.json`
  and `.toml` files under `apps/`, 2 to 18 components, none hidden;
  pointer over 1 MiB refused; `index.json` over 32 MiB silently
  skipped; files 0600. Then stamp, `swap_in` (old copy renamed to
  `.NAME-old`, new renamed in, old removed). The bare repo and
  `.NAME-new` are removed in every case.
- Registry server (`api`): `GET /v1/index.json` (cap `MAX_INDEX`),
  converted to pointer files plus an `index.json` ([[registry#Server index to pointers]]);
  stamp commit = sha256 of the response body.
- Failure with an existing copy: `Stale` (the old copy stays); without:
  `Missing`.
- No clock inside: `now` is an argument. The caller holds the store
  lock.

`index::fetch_checked(dirs, origin, remote, commit) -> Checked`:
fetch `commit` into `<cache>/ptyrc/git/`, then `check`; used by
`index::build` and the review.

## Tests

- `tests/manifest.rs`: `origins`, `hostile_origins`, `hostile_refs`.
- `tests/fetch.rs`: `good_tree`, `by_commit_branch_and_sub`,
  `absent_commit_and_ref`, `hostile_remotes`, `remote_config_ignored`,
  `shallow`, `local_origin_fetch`, `fetch_bounded` (local bare repos
  made in a temp dir; need `git`).
- `tests/install.rs`: `install_ls_prune_rm`, `refused`,
  `resolve_ambiguous`, `dirs_paths`, `previous_kept_until_started`,
  `store_lock_excludes`, `purge_grants`.
- `tests/shipped.rs`: `found_without_add`,
  `an_installed_app_hides_a_shipped_one`,
  `a_rust_app_built_into_the_cache`,
  `a_rust_app_built_once_for_two_at_once`.
- `tests/index.rs`: `sync_registry`, `sync_bounded`.

## Divergences

- `plan/store-model.md` (Install) says the fetch uses "no filter, no
  LFS"; the code sets no explicit LFS or filter option (configuration
  is isolated, so none is configured) — not verified beyond that.
- `git` keeps the proxy variables; `http` clears them. The crate README
  states both; the plan's "no system or user configuration" holds for
  git config only.

## See also

- [[store-overview]] — model and flows
- [[store-build]] — `check`, `build`, used on every install
- [[registry]] — pointers, `choose`, `store.toml`, server index
- [[cli-store]] — `store add`, `rm --purge`, `update`, `sync`
- [[storage-files]], [[permissions]] — files the driver writes under `Dirs`
- [[store-apps]] — the shipped trees
