# Store build: tree check, Rust build, archive

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

How an app tree is validated (`tree`), how a Rust app becomes
`app.wasm` with `rustc` alone under an OS profile (`build`,
`build/scan`), and how a tree is packed and read as a deterministic
`.tar.gz` (`tar`). Every install, `ptyrc dev check`, `dev push`, `dev
vet` and registry review goes through these.

Sources: `rust/ptyrc-store/src/tree.rs`, `rust/ptyrc-store/src/build.rs`,
`rust/ptyrc-store/src/build/scan.rs`, `rust/ptyrc-store/src/tar.rs`,
`rust/ptyrc-store/BUILD-PROFILE.md`, `rust/ptyrc-store/tests/build.rs`,
`rust/ptyrc-store/tests/fetch.rs`, `rust/ptyrc-store/tests/tar.rs`

## Trees

```rust
pub trait Tree {
    fn nodes(&self) -> Result<Vec<Node>>;          // every entry, dirs included, any order
    fn read(&self, node: &Node) -> Result<Vec<u8>>; // at most node.size bytes accepted
}
pub struct Node { pub path: String, pub kind: Kind, pub size: u64, pub id: String }
pub enum Kind { File, Dir, Symlink, Submodule, Other }
```

Implementations:

| type | source | notes |
|---|---|---|
| `git::GitTree` | a commit of a bare repo (`Repo::tree(commit, sub)`) | `id` is the git object id; read with `git cat-file` ([[store-install-sync#Git]]) |
| `tree::DirTree::new(root)` | a directory | skips at its root `.git` and any directory holding `CACHEDIR.TAG` (cargo `target/`); non-UTF-8 names refused; more than 2048 entries (`4 * MAX_FILES`) refused; symlinks are not followed (`Kind::Symlink`) |
| `tar::TarTree::parse(bytes)` | a `.tar.gz` | below |
| `tree::Subset::new(tree, keep)` | a filter | the files of `keep`, and the directories that are in `keep` or hold one of its files |

## Tree check

```rust
pub fn check(tree: &dyn Tree) -> Result<Checked>                        // first problem
pub fn check_all(tree: &dyn Tree) -> Result<Checked, Vec<Error>>        // every problem, never empty
pub struct Checked { pub manifest: Manifest, pub files: Vec<Node>, pub dirs: Vec<Node>, pub size: u64 }
```

Constants: `MAX_TREE` 8 MiB (sum of file sizes), `MAX_FILES` 512
regular files, `MAX_SCRIPT` 1 MiB (each `.js`), `MAX_MANIFEST` 64 KiB.

Checks, all `ErrorKind::Tree` unless the manifest parser raises
`Manifest`:

1. Each path passes `check_rel_path` (no `..`, `.`, empty, `.git`
   component, absolute, `\`, control; at most 1024 bytes).
2. Kinds: `File` and `Dir` only; a symlink, a submodule, anything else
   is refused, each with its own message.
3. Each `.js` at most 1 MiB; at most 512 files; at most 8 MiB.
4. `ptyrc-app.toml` at the root, at most 64 KiB, parses
   ([[app-manifest]]).
5. Licence: the first root file (in path order) whose name matches
   `LICENSE_FILES` ignoring case (`COPYING`, `COPYING.md`,
   `COPYING.txt`, `LICENSE`, `LICENSE.md`, `LICENSE.txt`) must contain
   both `GNU GENERAL PUBLIC LICENSE` and `Version 3`.
6. With a manifest: the entry file exists; `assets` is a directory of
   the tree and every file under it satisfies `asset_name` (`ASSET_RULE`:
   components of `[A-Za-z0-9._-]`, 1 to 64 bytes, none starting `.`,
   at most 4 components); `tape` is a file of the tree.

A Rust app passes `check` without a build; the build is separate.
What needs the manifest is skipped when it is absent or invalid.

### Text only, used files

- `tree::text_only(tree, checked) -> Vec<Error>`: each file that is not
  UTF-8 or contains NUL (hint `source and text only: no image, no
  binary`). Applied to registry-server archives (`dev push`, `dev
  vet`), not to git trees or shipped apps.
- `tree::used(tree, checked, built) -> Result<Vec<String>>` (sorted) and
  `tree::unused`: `dev push` packs used files only; `dev vet` refuses an
  unused one. Used:
  - `ptyrc-app.toml`; the licence file `check` read;
  - root files of `KEPT`: `README.md`, `README`, `AGENTS.md`,
    `.gitignore`, `test.sh`, `PROTOCOL.md`, `ptyrc.d.ts`, `Cargo.lock`;
  - everything under `[app] assets`, the `tape`, everything under
    `tests/`;
  - everything under `vendor/ptyrc-app/` when `vendored_differs` is
    empty;
  - script app: the entry, every `tests.js` and `*.tests.js`, and,
    transitively, every `.js`/`.mjs` named in them by a quoted
    (`"`, `'`, `` ` ``) path starting `./` or `../`, resolved from the
    naming file's directory, inside the tree;
  - Rust app: `Cargo.toml`; with `built` (`Built::sources`), the files
    `rustc` read; without it, every file under the entry's directory
    (entry at the root: every `.rs`).

## Rust build

A Rust store app is built by `rustc` alone (decision 20): `std` and
`ptyrc-app`, no other crate, no build script, no macro crate. Cargo is
not used; `Cargo.toml` is kept for the author's `cargo test` only.

### Source rule (`build::sources` = `scan::sources`)

`sources(tree, checked) -> Vec<Error>`, all `ErrorKind::Build`, each
hint naming `RULE` (`"a store app is built by rustc alone: std and
ptyrc-app, no other crate, no build.rs, no macro crate"`). Files under
`VENDORED` (`vendor/ptyrc-app/`) are not read. Refused:

- a file `build.rs` (at the root);
- a root `app.wasm` (`MODULE`, the name the install writes);
- `Cargo.toml` that is not TOML; any dependency other than `ptyrc-app`
  in `[dependencies]`, `[build-dependencies]`,
  `[target.*.dependencies]`, `[target.*.build-dependencies]`
  (`[dev-dependencies]` are allowed); `[package] build`; `[lib]
  proc-macro` / `proc_macro`;
- a `.rs` file not UTF-8;
- in any `.rs` (a light lexer: comments and literals skipped):
  attributes `#[link]`, `#[proc_macro]`, `#[proc_macro_derive]`,
  `#[proc_macro_attribute]`, `#![crate_type]`, `#![no_core]`;
  `#![feature]`; `extern crate X` for X other than `std`, `core`,
  `alloc`, `ptyrc_app`, `self`; `include!`, `include_str!`,
  `include_bytes!`, `#[path]` unless with a literal path inside the
  tree; one of these macro names used other than as a call (e.g.
  re-exported or aliased).

The scan explains; the profile is the wall (a path built by `concat!`
or passed through a macro is stopped by Landlock).

### Toolchain

```rust
pub struct Toolchain { pub rustc: PathBuf, pub sysroot: PathBuf, pub release: String }
Toolchain::find() -> Result<Toolchain>      // PTYRC_RUSTC, else rustc on PATH
Toolchain::version() -> Option<(u32, u32, u32)>
```

`find` asks the found `rustc` its sysroot from `/` (so a
`rust-toolchain.toml` of a tree chooses nothing), then uses
`<sysroot>/bin/rustc` (not the rustup proxy) and requires the standard
library for `TARGET` = `wasm32-unknown-unknown`. Failure:
`ErrorKind::Toolchain`, hint `GET` (rustup, `rustup target add
wasm32-unknown-unknown`, or the distribution's rust and rust-wasm
packages).

### `build::build`

```rust
pub fn build(tree: &dyn Tree, checked: &Checked, work: &Path,
             toolchain: &Toolchain, options: &Options) -> Result<Built>
pub struct Options { pub bounds: Bounds, pub unconfined: bool }   // Default: BOUNDS, false
pub struct Built { pub wasm: Vec<u8>, pub profile: Vec<String>, pub missing: Option<String>,
                   pub rustc: String, pub messages: String, pub sources: Vec<String> }
```

1. Not `Entry::Rust`: refused. `sources()` first error returned.
2. `[app] rustc` newer than the toolchain: `Toolchain` error, hint
   `rustup update`.
3. `work`: created, or emptied only if it holds the marker file
   `.ptyrc-build`; an existing directory without it: `Toolchain` error
   (`exists, and not made by a build`). Directories 0700.
4. Layout: `work/app/` (the tree minus `vendor/ptyrc-app/`),
   `work/ptyrc-app/` (the embedded `PTYRC_APP`), `work/out/`,
   `work/tmp/`.
5. Three `rustc` runs, common flags `--edition 2024 --target
   wasm32-unknown-unknown -C opt-level=s -C panic=abort -C
   codegen-units=1 --color never`, environment cleared but
   `TMPDIR=work/tmp`:
   - in `ptyrc-app/`: `--crate-type rlib --crate-name ptyrc_app
     --cap-lints allow -o ../out/libptyrc_app.rlib src/lib.rs`; failure
     is `Toolchain` (hint: edition 2024 needs rustc 1.85, or "not the
     app's sources");
   - in `app/`: `--crate-type cdylib --crate-name app -C lto -C
     strip=symbols --extern ptyrc_app=../out/libptyrc_app.rlib -L
     dependency=../out --out-dir ../out --emit
     link=../out/app.wasm,dep-info=../out/app.d ENTRY`; failure is
     `Build` (paths in messages relative to the app root);
   - in `app/`: `--test ... --emit dep-info=../out/test.d ENTRY`,
     outcome ignored (collects test-only sources).
6. `Built::sources`: files named by `app.d` and `test.d`
   (`build::dep_info` parses the first rule; `\ ` is an escaped space),
   made relative to `app/`, kept if files of the tree; sorted.
7. Module size at most `bounds.module`; `imports(wasm)` must all be of
   module `ptyrc` (`Build` errors).

`PTYRC_APP`: the nine sources of `sdk/rust/ptyrc-app/src/` (`lib.rs`,
`canvas.rs`, `deck.rs`, `dice.rs`, `ffi.rs`, `host.rs`, `json.rs`,
`sight.rs`, `native.rs`) embedded with `include_str!`; never fetched,
never the tree's copy. `vendored_differs(tree, checked)` lists files of
`vendor/ptyrc-app/` (`.rs` only) that differ from, are missing from, or
are extra to `PTYRC_APP`; empty without that directory.

### Bounds

```rust
pub const BOUNDS: Bounds = Bounds { time: 300 s, memory: 4 GiB, module: 16 MiB };
```

- `time`: one deadline for all `rustc` runs; past it the process group
  is killed (`SIGKILL`).
- `memory`: `RLIMIT_AS` of each process.
- `RLIMIT_FSIZE`: four times `module` (64 MiB); `RLIMIT_CORE` 0.
- `module`: size of `app.wasm`, checked after.
- `rustc` stderr kept up to `MAX_MESSAGES` (1 MiB).

### The profile (Linux, Landlock)

Each run is spawned from a thread that restricts itself (Landlock
applies per thread and is inherited by children); the rest of the
process is not restricted. Process group 0 (own group).

| access | paths |
|---|---|
| read + execute | sysroot, `/usr/lib`, `/usr/lib64`, `/lib`, `/lib64` |
| read | `/etc/ld.so.cache`, `work/app/`, `work/ptyrc-app/` |
| write | `work/out/`, `work/tmp/`, `/dev/null` |
| network (ABI >= 4) | no TCP bind or connect |
| scopes (ABI >= 6) | no abstract unix socket, no signal out |

Newest ABI requested: V9. A lower kernel ABI records `MISSING: ...`
lines in `Built::profile`. No Landlock (not enabled, not implemented,
not Linux): `Toolchain` error, unless `Options::unconfined`, which
builds without and sets `Built::missing` to the reason. `unconfined` is
used by `ptyrc dev` (the author's own tree), `store add --force`, and
`Shipped::build` (ptyrc's own sources).

Not held (`BUILD-PROFILE.md`): no network namespace (UDP not covered);
no seccomp; memory bound is per process; toolchains with libraries
outside the listed paths (NixOS) fail closed.

### Locking

`build::lock(path) -> File`: exclusive `flock` on `PATH.lock`
(created with its directory, left on disk), held until dropped; waits
for any other holder. `ptyrc dev` and `Shipped::build` take it around a
build; an install relies on the store lock ([[store-install-sync]]).

### `imports(wasm)`

`build::imports(&[u8]) -> Result<Vec<(String, String)>>`: a minimal
WebAssembly parser (magic `\0asm\x01\0\0\0`, LEB128 section sizes,
import section id 2, kinds function/table/memory/global/tag). Used by
the build, `hosted::fetch_module` and the runner's own check
([[box-overview]]).

### Error ownership

| kind | cases |
|---|---|
| `Build` (the app's) | the source rule, `rustc` failing on the app, time/size bound, module too large, non-`ptyrc` import, not WebAssembly |
| `Toolchain` (the builder's) | no `rustc`/target, older than `[app] rustc`, no profile without `unconfined`, `rustc` not spawned, `ptyrc-app` not built, work directory not ours |
| `Io` | file system |

`ptyrc dev vet` exits 1 for `Build`, 3 for `Toolchain` and `Io`.

## Archive (`tar`)

The source of a hosted app: gzip over ustar, in memory; one tree gives
one byte string, so its sha256 (`tar::sha256_hex`, lower-case hex) is
the revision.

### `pack(tree, checked) -> Result<Vec<u8>>`

- Entries: `checked.files` and `checked.dirs`, sorted by path;
  directories as `PATH/`, typeflag `5`, mode 0755, size 0; files
  typeflag `0`, mode 0644; uid, gid 0; no user or group name; mtime 0;
  devmajor/devminor 0.
- ustar magic `ustar\0` version `00`; a path longer than 100 bytes is
  split at a `/` into `prefix` (at most 155) and `name` (at most 100),
  else refused (`too long for ustar`).
- Checksum: six octal digits, NUL, space.
- A file whose read length differs from `size`: refused (`changed
  while read`).
- Data padded to 512; two zero blocks at the end.
- gzip: `flate2` best compression, mtime 0, no name, OS 255.

### `TarTree::parse(bytes) -> Result<TarTree>`

- Inflated to at most `MAX_INFLATED` (16 MiB); never holds more.
- Magic `ustar\0` + `00`, or old GNU `ustar  \0`.
- Typeflags `0`, `\0` (file), `5` (directory) only. Links, devices,
  FIFOs, pax `x`/`g`, GNU `L`/`K`/`S`: the archive is refused.
- Header checksum verified; size fields octal only (base-256 refused).
- A leading `./` dropped; the entry `./` skipped; paths then by
  `check_rel_path`; no path twice; no file used as a directory; parent
  directories implied are listed as nodes.
- At most `MAX_ENTRIES` (1024) entries; ends at a zero block or EOF,
  only zeros after.
- All errors `ErrorKind::Tree`. Run `check` on the result, as on a git
  tree.

`hosted::MAX_ARCHIVE` bounds the packed archive at 8 MiB.

## Reproducibility

- Archive: deterministic by construction (sorted entries, fixed
  metadata, gzip without timestamp); test `deterministic` in
  `tests/tar.rs`.
- Module: same `rustc` release, same flags, same embedded
  `ptyrc-app`; not asserted byte-for-byte by a test. A hosted
  prebuilt module is trusted by sha256 from the server index only
  ([[registry#Hosted apps]]).
- Shipped Rust build cache key: a `DefaultHasher` (SipHash) over
  ptyrc's version, `PTYRC_APP`, and each file path and content
  ([[store-install-sync#Shipped apps]]).

## Tests

- `tests/build.rs`: `the_examples_build_and_import_ptyrc_only`,
  `a_work_directory_not_ours_is_kept`, `a_plain_app_builds`,
  `hostile_sources_refused`, `an_endless_const_meets_the_time`,
  `a_macro_that_doubles_is_ended`, `a_huge_static_meets_the_size`,
  `an_old_toolchain_is_named`, `no_rustc_says_how_to_get_it`,
  `two_builds_at_once_in_one_work_directory`. Need `rustc` and the
  wasm target; slow.
- `tests/fetch.rs`: tree check on git trees (`symlink`, `submodule`,
  `dotdot`, `too_large`, `missing_parts`, `check_refuses_names`,
  `check_all_lists_every_problem`, `dir_tree`).
- `tests/tar.rs`: `round_trip`, `deterministic`, `long_paths`,
  `hand_built_parses`, `refusals`, `bomb_and_truncation`,
  `other_tools`, `text_only_and_used`.

## Divergences

- `BUILD-PROFILE.md` and the crate README speak of "two runs" / "both
  runs" of `rustc`; the code makes three (rlib, cdylib, `--test`
  dep-info), all under the one 300 s deadline.
- The crate README says the build environment is "cleared";
  `BUILD-PROFILE.md` and the code keep `TMPDIR` (set to `work/tmp`).

## See also

- [[app-manifest]] — what `check` parses
- [[store-install-sync]] — where `check` and `build` are called on install
- [[registry]] — `dev push` packing, server-side vetting
- [[sdk-rust]] — `ptyrc-app`, the embedded crate
- [[cli-dev]] — `dev check`, `dev build`, `dev vet`, `dev push`
- [[box-profile-assets]] — the runner's own profile and asset rule
