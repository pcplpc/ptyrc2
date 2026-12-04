# Store commands (CLI side)

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

`ptyrc store` installs, updates, lists and removes store apps; `ptyrc
app ID|ORIGIN` and the menu of `ptyrc manage` start them. This page
describes the CLI layer: verbs, arguments, outputs, statuses and the
flow it drives. The model, file layout, origins, tiers, registries and
the build are `ptyrc-store`'s ([[store-overview]],
[[store-install-sync]], [[registry]], [[store-build]],
[[app-manifest]], [[app-options]]). `store` is a *local* verb: no
session, `-s auto` not resolved.

Sources: `rust/ptyrc-cli/src/store.rs`, `rust/ptyrc-cli/src/storeapp.rs`,
`rust/ptyrc-cli/src/manage/mod.rs` (`store_app`, `shadowed`),
`rust/ptyrc-cli/tests/{store,hosted,storeapp,storerust,store_apps}.rs`,
`plan/design.md` ("CLI"), `plan/store-model.md` ("Install").

## Command tree

| verb | arguments | example |
|---|---|---|
| `store add NAME\|ORIGIN[@REF]` | `--latest --force -y/--yes --prebuilt -v/--verbose` | `ptyrc store add clock` |
| `store rm ID\|ORIGIN` | `--purge` | `ptyrc store rm clock --purge` |
| `store update [ID\|ORIGIN...]` | same pick flags as `add` | `ptyrc store update` |
| `store ls` | `-a/--available`, `-r/--registry NAME` | `ptyrc store ls -a` |
| `store show ID\|ORIGIN` | — | `ptyrc store show clock` |
| `store search WORD` | — | `ptyrc store search snow` |
| `store sync` | — | `ptyrc store sync` |
| `store registry ls` | — | |
| `store registry add NAME URL\|DIR` | `--path` (read DIR as is) \| `--api` (a registry server `https://host`) | `ptyrc store registry add mine https://reg.example --api` |
| `store registry rm NAME` | — | |

`--json` (global) applies to `ls`, `ls -a`, `search`.

Pick flags (`PickArgs`):

| flag | meaning |
|---|---|
| `--latest` | take the head, whatever the registry lists; on `update`, accept a lower tier |
| `--force` | take a yanked version; build without an OS profile (unconfined) |
| `-y, --yes` | take an untested version without asking |
| `--prebuilt` | Rust app of a registry server: the registry's module, not a local build |
| `-v, --verbose` | say the OS profile a Rust build ran under |

Spec forms (`Add.spec`; after help: `host/owner/repo[#path],
https://..., or /dir; @REF`):

- `NAME[@REV]` (no `/`, `:`, `#`, not starting with `.`, not a shipped
  app's name; `bare_name`): the first registry *server* that lists
  NAME (`hosted::resolve_name`); not found → registries re-fetched once
  (`refresh_api`), then status 4 `NAME: listed by no registry server
  here`.
- An origin: `Origin::parse_spec` ([[store-install-sync]]).
- A path starting `/` or `.` (`parse_spec`): canonicalised to
  `local:/abs[#sub][@ref]`; must exist (status 2 otherwise).
- A shipped app's name (`ptyrc/NAME`, [[store-apps]]): `add` refuses
  (status 2, `shipped with ptyrc`), `rm` refuses, `update` says
  `updated with it`.

## `store add` flow

`add(dirs, args)`:

1. Resolve the spec (above).
2. Take the store lock (`StoreLock::take`; `ptyrc: another ptyrc is
   installing; waiting` when held).
3. `Registries::load`, `refresh(.., all=false)`: registries whose copy
   is older than `max_age` are fetched; a failure is a warning (`the
   copy of DATE is used` / `no copy here`).
4. `lookup(registries, origin, want)`: the pointer of the first
   registry listing the origin; for a hosted origin not found, a
   re-fetch and a second lookup.
5. `obtain(..)`:
   - pick: `hosted::pick` (hosted origin) or `choose` (git origin)
     against the pointer and `Want{reference, latest, force}`;
   - the commit in use already → `Current`;
   - fetch: a hosted origin's archive (`hosted::fetch_archive`) or
     `Repo::fetch` of the git remote (`remote_of`: in debug builds
     `PTYRC_TEST_GIT_ROOT` maps `https://host/o/r` to a local repo);
   - `check(tree)`: failure hint gains `` `ptyrc dev check` lists every
     problem``;
   - tier (`registry::tier_of`); `untested` → `confirm`: stderr
     `ORIGIN (ID) at COMMIT: untested: nobody vouches for this version`;
     with `--yes` proceed; no terminal → status 2 (`--yes`); a prompt
     `install it? [y/N]`, anything but `y`/`Y`/`yes` → status 1;
   - Rust app: `module_of`: built locally (`build_rust` in
     `<cache>/ptyrc/build/<origin>/`, removed after; `ptyrc: building
     ID with rustc X`) unless `--prebuilt` or no `rustc`; then, for a
     registry-server app, the module the registry lists for that
     revision (`hosted::fetch_module`, said on stderr). `--prebuilt` on a
     git origin → status 2; no module listed → status 4;
   - `install::install_built`, `install::prune`.
6. Output: `added ORIGIN: ID VERSION at COMMIT12, TIER` (`said`) and,
   on a terminal, `  start it in
   a session: ptyrc app WORD` (`app_word`: the id, or the origin when
   ambiguous or hidden by a native app). Already current: `ORIGIN:
   already ...`.

## `store update`

No names: every entry of `apps.lock`. Each: lookup, `obtain` with
`hold = true`: an update to a lower tier than installed is refused
unless `--latest` (`kept at ...; the version found is TIER (--latest
takes it)`); `up to date, ...`; `updated ORIGIN: ...`. A yanked commit
in use with nothing else listed: status 2 unless `--force`. With
several entries, a failure is printed and the last failing status is
returned; with one, its error is returned directly. None installed:
stderr note, status 0.

## `store rm`

`rm ID|ORIGIN [--purge]`: `install::remove` → `removed ORIGIN: ID
VERSION`. `--purge` also removes its storage and grants
(`purge_storage`, `purge_grants`) → `purged ORIGIN: its storage and its
grants` (or part, or `nothing to purge`). `--purge` of an origin already
removed is accepted. Not installed → status 4.

## Listing

- `store ls`: installed apps (`install::all`): `ORIGIN ID VERSION
  COMMIT(12) TIER`; `TIER` is what the registries say now (`now_of`)
  else the installed tier; `untested` and `yanked` red on a terminal;
  a yanked one gets an extra stderr line. `--json`: each `Installed`
  plus `listed` (`yanked`, a tier, or null). None: stderr `no store app
  installed`.
- `store ls -a [-r NAME]`: what the registries list (`registries_for`
  refreshes them): `* ORIGIN VERSION TIER SUMMARY`, `*` = installed,
  summary cut to the terminal width. On a terminal: `* installed; to
  install one: ptyrc store add NAME`.
- `store search WORD`: rows whose origin, id, summary or description
  contain WORD (lowercase); none → `no app matches "WORD"`.
- `store show NAME`: a shipped app: origin, id, version, summary,
  `commit ptyrc ...`; else the installed entry (id, version, summary,
  `commit C (TIER, DATE)`, `listed now`, `previous`), then `surface`,
  `tree`, `permissions`, `options` from the manifest (`describe`);
  then, if listed, the index's word (for a not installed one) and
  `listed in REGISTRY` with each version, tier, date, `yanked`. Neither
  installed nor listed → status 4. Registry text has control characters
  removed (`plain`).

## Registries

- `store sync`: `sync::sync` every registry now. Lines: `NAME: a
  directory, read as it is`, `NAME: fetched COMMIT`; failures printed
  with `the copy of DATE is kept` or a hint; status 5 if one failed; no
  registry in `store.toml` → status 2.
- `store registry ls`: `NAME  api|url|path SOURCE  fetched DATE at
  COMMIT|not fetched`. Without `store.toml` the default registry
  applies (`store.ptyrc.top`, see [[registry]]).
- `store registry add NAME SOURCE`: `--api` → `add_api`; else an https
  URL (git), or a local directory that must be a git repository unless
  `--path` (`--path` with a URL → 2). First fetch immediately; a failure
  is a warning (`ptyrc store sync, later`).
- `store registry rm NAME`: removed from `store.toml`, its fetched copy
  deleted when under the registry cache directory; unknown → status 4.

## `ptyrc app` on a store app

`storeapp.rs`. Resolution (`manage::store_app(name)`): `storeapp::find`
finds an installed or shipped app by id or origin (`install::resolve`,
`install::locate`; manifest `ptyrc-app.toml` read from the tree), and
it is taken when NAME is an origin (`is_origin`: contains `/` or `:`)
or no native app of the `ptyrc-app` catalog has that name. A native app
of the same id wins; a note says how to reach the store one by origin
(`shadowed`). A shipped tree that does not read is an error, not a
fall-through.

`storeapp::run(common, app, words)`:

1. `parse_options` = `options::read(manifest, words, cwd)`: the app's
   options (`--NAME VALUE`, `--NAME=VALUE`, `--NAME`/`--no-NAME`), its
   positionals, and the launcher options. Error → status 2, hint
   `ptyrc app ID --help lists the options`. `--help` → `usage()`
   (`options::help` plus `ORIGIN VERSION, TIER COMMIT10`), status 0.
2. `wait` = launcher `--wait`/`--no-wait`, else `[app] wait`.
3. `prepare`: a shipped Rust app is rebuilt when its tree changed
   (`Shipped::build`; `ptyrc: building ORIGIN with rustc X`).
4. Params: `launch.params(origin)` → `app.start {store, args, ...}`
   ([[server-hosted-apps]]).
5. `--no-wait`: `manage::start_with` (400 ms early-end watch), report,
   status 0.
6. Otherwise `start_call` (permission pop-up first if needed), then
   `until_started`: poll `app.list` every 25 ms until the app's log
   contains the line `ptyrc-box: init done`, the app exits, or
   `INIT_WAIT` (60 s).
   - exited in `init` with status 1..127: `ptyrc: app ID (NAME) ended
     in init, status N`, its last `LAST_LINES` = 5 log lines (profile
     lines and `ptyrc: warning:` lines removed, glyphs only), exit
     status N;
   - not waiting: report (`ID NAME: STATE`); a note if `init` did not
     end within 60 s; status 0;
   - waiting: poll until exited; print `result.value` (`shown_result`:
     a string as is, a list one item per line, else JSON; `--json`:
     JSON; control characters escaped; glyphs only to a terminal);
     status: no result → 1; runner failed (non-zero) → that; else the
     result's `status`. The app forgotten meanwhile → 1.

In the menu ([[manage]]), installed and shipped store apps are catalog
entries built by `catalog_apps`: options from `[options]` (a bool on by
default shown as `--no-NAME`), positionals from `[args]`, `random`
draws that parse, help `store, TIER: SUMMARY`; an id taken by a native
app or by two store apps is listed by origin.

## Errors

`ptyrc_store::Error` → `Fail` (`impl From` in `store.rs`): kind `Fetch`
or `Io` → status 5; every other kind → 2. The message and hint pass
through unchanged. CLI-specific: not installed → 4; untested refused at
the prompt → 1; `sync` failure → 5. See [[errors]].

## Tests

- `tests/store.rs`: `store` and `dev` against local bare repositories;
  private XDG directories and `HOME`; https origins from
  `PTYRC_TEST_GIT_ROOT` (debug builds), never the network.
- `tests/hosted.rs`: registry server stubbed on 127.0.0.1, archives in
  memory; needs `curl`; `PTYRC_TEST_DEFAULT_REGISTRY`.
- `tests/storeapp.rs`, `tests/storerust.rs`: install, then `app.start
  {store}` end to end (need the JS interpreter module / `rustc` with
  the wasm target; skipped otherwise, `PTYRC_REQUIRE_RUSTC=1` forces).
- `tests/store_apps.rs`: every `plugins/store-apps/` tree.

## Divergences

- `plan/design.md` says `ptyrc app ID|ORIGIN` "ends once the app has
  started (the pop-up answered)". The code also waits for `init` to end
  (log line `ptyrc-box: init done`, up to 60 s), and with `wait` until
  the app exits, printing its result.
- The design synopsis omits `store ls -a/-r` and `-v/--verbose`.

## See also

- [[store-overview]] — the store crate and its flows
- [[store-install-sync]] — install, lock file, sync, shipped apps
- [[registry]] — registries, pointers, hosted servers, tokens
- [[cli-dev]] — the author's side: check, push, vet
- [[server-hosted-apps]] — how the driver runs a store app
