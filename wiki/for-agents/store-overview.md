# Store overview

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

`ptyrc-store` is the library behind store apps: the manifest, the
origin, the fetch, the tree check, the build of a Rust app, the
install, the registries (git and HTTP server), their index, page and
review. It holds no engine and no CLI: the runner is `ptyrc-box`
([[box-overview]]), the commands are in `ptyrc-cli` ([[cli-store]],
[[cli-dev]]), the grants in `ptyrc-rules` ([[rules]]).

Sources: `rust/ptyrc-store/src/lib.rs`, `rust/ptyrc-store/src/error.rs`,
`rust/ptyrc-store/README.md`, `plan/store-model.md`,
`rust/ptyrc-store/Cargo.toml`, `rust/ptyrc-store/tests/`

## The model

- **App**: a tree of source files with `ptyrc-app.toml` at its root
  ([[app-manifest]]). What travels is source; a Rust app is compiled on
  the user's machine (one exception: a registry server's prebuilt
  module, [[registry#Hosted apps]]).
- **Two tiers of authoring** (`[app] script` or `[app] rust`,
  `manifest::Entry`):
  - script app: `Entry::Script("app.js")`, JavaScript run by a QuickJS
    interpreter guest shipped with ptyrc; nothing built ([[sdk-js]]);
  - Rust app: `Entry::Rust("src/lib.rs")`, built by `rustc` alone to
    `wasm32-unknown-unknown`, module `app.wasm` written at the root of
    the installed tree ([[store-build]], [[sdk-rust]]).
  Both run as one WebAssembly guest of ABI 1 (`manifest::API`) inside
  `ptyrc-box`; every import must be of module `ptyrc`.
- **Native apps** (Python clients, `plugins/client-apps/python`) are
  not store apps; this crate does not know them. See [[sdk-overview]],
  [[client-apps-python]].
- **Identity is the origin**, not `[app] id` (`origin::Origin`,
  [[store-install-sync#Origins]]):
  - git origin `host/owner/repo[#path]` (also `https://host/owner/repo[.git]`);
  - hosted origin `host/NAME` (an archive on a registry server);
  - local origin `local:/abs/dir[#path]` (dev, tests);
  - shipped `ptyrc/NAME` (not an `Origin`: `Origin::parse` refuses it).
  `[app] id` is for the eye and for `ptyrc app ID` when one installed
  app has it.
- **Version**: what is installed is a commit (git: 40 or 64 hex) or a
  revision (hosted: the sha256 of the archive, 64 hex). `[app] version`
  is display only. A tier is a word on a commit, never on an app.
- **Tier** (`registry::Tier`, ordered): `Untested < Tested < Approved
  < Shipped`. `shipped` is ptyrc's own apps and is refused in any
  pointer or server answer.

### Shipped, installed, hosted

| kind | origin | where the tree is | tier | in `apps.lock` |
|---|---|---|---|---|
| shipped | `ptyrc/NAME` | `shipped::root()`/`NAME/` | `shipped` | no |
| installed (git) | `host/owner/repo[#path]` | `<data>/ptyrc/apps/<dir_name>/<commit>/` | from the registry pointer, else `untested` | yes |
| installed (hosted) | `host/NAME` | same, `<commit>` = archive sha256 | from the server index | yes |
| installed (local) | `local:/dir[#path]` | same | `untested` | yes |

An installed app with the id of a shipped one hides it; the shipped
one is then reachable as `ptyrc/NAME` (`install::resolve`).

## Module map

| module | role | page |
|---|---|---|
| `manifest` | parse and validate `ptyrc-app.toml`; constants `PERMISSIONS`, `COLOURS`, `LIMITS`, `RESERVED_OPTIONS`, `FRAMES` | [[app-manifest]] |
| `options` | `[options]`/`[args]` parsing, command-line reader `read`, driver check `resolve`, `help` | [[app-options]] |
| `origin` | `Origin`, `Reference`, `Remote`, `parse_base` | [[store-install-sync]] |
| `git` | `Repo`: hardened bare fetch, `GitTree` via `git cat-file` | [[store-install-sync]] |
| `tree` | `Tree` trait, `DirTree`, `Subset`, `check`, `check_all`, `text_only`, `used`, `unused` | [[store-build]] |
| `build`, `build/scan` | `rustc`-alone build under Landlock, the source rule, `imports` | [[store-build]] |
| `tar` | deterministic `.tar.gz` `pack`, strict `TarTree::parse`, `sha256_hex` | [[store-build]] |
| `install` | `Dirs`, `StoreLock`, `Lock` (`apps.lock`), install, prune, remove, purge | [[store-install-sync]] |
| `shipped` | the shipped trees and their build cache | [[store-install-sync]] |
| `registry` | `Pointer`, `Version`, `Tier`, `choose`, `Registries` (`store.toml`) | [[registry]] |
| `sync` | refresh a registry copy (git or server) | [[store-install-sync]] |
| `index` | `index.json` build and parse | [[registry]] |
| `page` | static HTML page from an index | [[registry]] |
| `review` | the pull-request check of a git registry | [[registry]] |
| `http` | HTTP by `curl` or `python3`; proof of work | [[registry]] |
| `hosted` | archive and module of a hosted app | [[registry]] |
| `push` | `POST /v1/push/tar`, `/v1/push/git` | [[registry]] |
| `tokens` | `tokens.toml` | [[registry]] |
| `error` | `Error`, `ErrorKind` | below |

Re-exports at the crate root (`lib.rs`): `Error, ErrorKind, Result`;
`GitTree, Repo`; `Dirs, Installed, Lock, StoreLock`; `App, AppOption,
Entry, Limit, Manifest, OptionValue, Permission, Surface`; `FileGiven,
FileKind, Launch, Launcher, OptionType, Resolved`; `Origin, Reference,
Remote`; `Pick, Pointer, Registries, Registry, Tier, Version, Want,
choose`; `TarTree, sha256_hex`; `Checked, DirTree, Kind, Node, Subset,
Tree, check, check_all`.

Dependencies: `flate2` (rust backend), `regex`, `rustix` (process
groups, rlimits), `serde`, `serde_json`, `sha2`, `toml`; `landlock`
0.4.7 on Linux only. The network is reached only through spawned `git`
and `curl`/`python3`.

## Flows

### `store add ORIGIN[@REF]` (git origin), in order

```
StoreLock::take
Origin::parse_spec ─> Registries::load ─> sync::sync (each, MAX_AGE)
  ─> lookup_present(origin) ─> choose(pointer, Want)
Repo::open(dirs.git(o)) ─> fetch(remote, ref) ─> tree(commit, sub)
  ─> tree::check ─> registry::tier_of ─(untested: ask)
Rust: build::build in <cache>/ptyrc/build/<origin>/ (removed after)
install::install_built(.., date) ─> install::prune
```

An absent registry listed before the one that answered requires `@REF`
or `--latest` (`Present::absent`; enforced by the CLI).

### Hosted app (`store add NAME` or `HOST/NAME`)

`hosted::resolve_name` (bare NAME) ─> `hosted::pick` ─>
`hosted::fetch_archive(base, rev)` ─> `check` ─> Rust: build locally, or
without `rustc` / with `--prebuilt` `hosted::fetch_module(base, rev,
index.wasm)` ─> `install_built`.

### Start (`ptyrc app ID`)

`install::locate` ─> tree directory (shipped Rust: `Shipped::tree`, or
`Shipped::build`) ─> `options::read(manifest, words, cwd)` ─>
`Launch::params(origin)` ─> `app.start` ─> the driver re-checks with
`options::resolve` and `options::check_named` ([[app-options]],
[[server-hosted-apps]]). The first start calls `install::started`, which
clears `previous` and prunes.

### Author side

`ptyrc dev check` = `tree::check_all` + `build::sources` + build;
`dev push` = `check` + `tree::used` + `Subset` + `tar::pack` +
`push::push_tar`; `dev vet` = check + `text_only` + `unused` + build;
`dev entry`, `dev index`, `dev registry-check` serve a git registry
([[cli-dev]]).

## Errors

One type for the whole crate (`error.rs`):

```rust
pub struct Error { pub kind: ErrorKind, pub message: String, pub hint: Option<String> }
pub type Result<T> = std::result::Result<T, Error>;
```

`Display`: `message`, then ` (hint: HINT)` when a hint is set.
`Error::new(kind, msg)`, `.with_hint(h)`; `Error::io(what, e)` (crate)
gives `ErrorKind::Io` with `"{what}: {e}"`. Manifest errors read
`ptyrc-app.toml:LINE: [section] key: ...` (1-based line from the TOML
span).

| `ErrorKind` | raised by | meaning |
|---|---|---|
| `Manifest` | `manifest`, `options` (parse side) | syntax, unknown key, bad value of `ptyrc-app.toml` |
| `Origin` | `origin` | an origin or `@REF` refused |
| `Tree` | `tree::check`, `tar` | path, kind of file, bound, missing manifest/licence/entry/assets/tape; archive refused |
| `Fetch` | `git`, `http`, `hosted`, `push` | `git` or HTTP spawn/fetch/read; server refusal (4xx/5xx) |
| `Install` | `install`, `shipped` | `apps.lock`, trees, not installed, ambiguous id, TODO left, `permissions.toml` unreadable |
| `Registry` | `registry`, `sync`, `index`, `review`, `origin::parse_base`, `hosted::pick` | pointer file, `store.toml`, choice of a version, index format, review rule |
| `Unsupported` | none | declared, "planned, not built"; never constructed in the crate |
| `Build` | `build`, `build/scan`, `shipped`, `hosted::fetch_module` | the app's fault: source rule, `rustc` error on the app, time/size bound, non-`ptyrc` import, shipped app "not built" |
| `Toolchain` | `build` | the builder's fault: no `rustc` or target, older than `[app] rustc`, no OS profile, `rustc` not spawned, `ptyrc-app` failed, work dir not ours |
| `Io` | everywhere (`Error::io`), `tokens` | the file system; `tokens.toml` unreadable or odd token |
| `Usage` | `options::read`, `options::resolve` | a command line or `app.start` `args` against a manifest |

`ptyrc dev vet` maps `Build` to status 1 and `Toolchain`, `Io` to 3
(crate README). The CLI's rendering of these errors: [[errors]].

### Shared validators (`error.rs`, crate-private)

- `check_rel_path(path)`: non-empty, at most 1024 bytes, not absolute,
  no control character or `\`, no empty, `.`, `..` component, no `.git`
  component (case ignored). Used for tree paths, `[app]` paths,
  `#path`, tar entries.
- `line_of(src, offset)`: 1-based line.
- `manifest::is_name(s, max)`: `[a-z][a-z0-9-]*`, at most `max` bytes.

## Environment variables

| variable | read by | effect |
|---|---|---|
| `XDG_DATA_HOME`, `XDG_STATE_HOME`, `XDG_CACHE_HOME`, `XDG_CONFIG_HOME` | `Dirs::from_env` | base dirs (absolute only), else `~/.local/share`, `~/.local/state`, `~/.cache`, `~/.config` |
| `HOME` | `Dirs::from_env` | fallback base; neither absolute: `Install` error |
| `PTYRC_STORE_APPS` | `shipped::root` | directory of shipped trees (absolute; not a dir: none) |
| `PTYRC_RUSTC` | `build::Toolchain::find` | the `rustc` to use |
| `PTYRC_HTTP` | `http` | `curl` or `python`; empty or unset: auto; other: `Fetch` error |
| `PTYRC_NO_DEFAULT_REGISTRY` | `registry::default_api` | set and non-empty: no default registry server |
| `PTYRC_TEST_DEFAULT_REGISTRY` | `registry::default_api`, debug builds only | base URL replacing the default server's |
| `TMPDIR` | `http` (spool dir), `build` (set to `<work>/tmp` for `rustc`) | |
| `PATH`, `SSL_CERT_FILE`, `SSL_CERT_DIR` | passed to `git`, `curl`, `python3` | |
| `HTTPS_PROXY`, `ALL_PROXY`, `NO_PROXY` (both cases) | passed to `git` only | `http` clears them |

## On-disk paths

All relative to `Dirs` (`install.rs`); `<origin>` is
`Origin::dir_name()`. Details: [[store-install-sync#On-disk layout]].

| path | what |
|---|---|
| `<data>/ptyrc/apps/<origin>/<commit>/` | installed tree (dirs 0700, files 0400), `app.wasm` for Rust |
| `<data>/ptyrc/apps.lock` | the lock (0600) |
| `<data>/ptyrc/store.flock` | `StoreLock` |
| `<data>/ptyrc/shipped/` | shipped trees of an installed ptyrc |
| `<state>/ptyrc/storage/<origin>/` | the app's storage (written by the driver) |
| `<cache>/ptyrc/git/<origin>.git` | bare repository of fetches |
| `<cache>/ptyrc/registry/<name>/` | registry copies |
| `<cache>/ptyrc/build/<origin>/` | build work directory (CLI) |
| `<cache>/ptyrc/shipped/NAME/` | shipped Rust app build cache |
| `<config>/ptyrc/store.toml` | registries |
| `<config>/ptyrc/permissions.toml` | grants (driver) |
| `<config>/ptyrc/tokens.toml` | push tokens |

## Tests

`rust/ptyrc-store/tests/`: `manifest.rs` (manifests, origins, refs),
`fetch.rs` (git fetch against local bare repos, hostile remotes, tree
check), `build.rs` (rustc build, hostile sources, bounds; needs `rustc`
and the wasm target), `install.rs`, `shipped.rs`, `registry.rs`
(choose, pointers, `store.toml`), `index.rs` (sync, index, page, review),
`tar.rs`, `hosted.rs` (server API against a local fake, both
transports, push, proof of work). Unit tests in `options.rs`,
`shipped.rs`, `build.rs`. Run: `cargo test -p ptyrc-store` (see
[[build-test-lint]]; do not run under load, [[testing]]). End-to-end
store CLI: `rust/ptyrc-cli/tests/store.rs`, `store_apps.rs`.

## Divergences

- `plan/store-model.md` (Model) says the check lives in `rpc.rs`; as
  built it is in `ptyrc-rules` (the plan's own `[as built]` note says
  so).
- `ErrorKind::Unsupported` exists but no code path constructs it.

## See also

- [[app-manifest]] — every key of `ptyrc-app.toml`
- [[app-options]] — options, the command line, `init`
- [[store-build]] — tree check, Rust build, archive
- [[store-install-sync]] — origins, git, install, lock, shipped, sync
- [[registry]] — pointers, server API, push, review, index
- [[cli-store]], [[cli-dev]] — the commands over this crate
- [[box-overview]] — the runner that executes installed trees
- [[permissions]] — grants and the pop-up
