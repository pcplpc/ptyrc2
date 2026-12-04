# Registry

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

A registry lists apps and puts a tier on a version. It is never a root
of trust for the sandbox: the client fetches and checks every tree
itself, and an app runs under its manifest's grants whatever a registry
says. Two kinds exist: a git repository of pointer files (`registry/`
in this repository), and an HTTP registry server (`registry/API.md`;
its implementation lives in a separate repository, `registry-server/`,
ignored here). A third, `path`, is a local directory read as it is.

Sources: `registry/README.md`, `registry/API.md`, `registry/MAINTAINERS`,
`registry/ci/check.sh`, `registry/ci/merge.sh`, `registry/apps/`,
`rust/ptyrc-store/src/{registry,sync,index,page,review,http,hosted,push,tokens}.rs`,
`rust/ptyrc-store/tests/{registry,index,hosted}.rs`

## Repository layout (`registry/`)

```
registry/
  README.md        how to list an app, tiers, checks
  API.md           the registry server protocol, version 1
  MAINTAINERS      who may set a tier: NAME [tested|approved] per line
  ci/check.sh      check of a pull request (ptyrc dev registry-check)
  ci/merge.sh      after a merge: index.json and site/index.html (ptyrc dev index)
  apps/<host>/<owner>/<repo>[/<path>].toml   one pointer file per app
```

Present pointer: `apps/github.com/pcplpc/ptyrc2/sdk/js/examples/confetti.toml`
(origin `github.com/pcplpc/ptyrc2#sdk/js/examples/confetti`).
`MAINTAINERS` holds only comments: nobody may raise a tier.

## Pointer files

Path: `Origin::registry_path()` = `apps/<host>/<path>[/<sub>].toml`
(`:` in host as `_`); hosted: `apps/<host>/<NAME>.toml`.

```toml
origin = "https://example.org/someone/sand-garden"   # https:// (http:// loopback hosted only); no '#'
manifest = "ptyrc-app.toml"        # default; a path ending in ptyrc-app.toml -> the #path
yanked = false                     # default; true withdraws the app

[[version]]                        # oldest first
commit = "3f9c..."                 # full lower-case hex, 40 or 64
tier = "approved"                  # untested | tested | approved ("shipped" refused)
by = "maintainer"                  # optional
date = 2026-11-17                  # optional, TOML date
yanked = false                     # optional
```

```rust
pub struct Pointer { origin: String, manifest: String, yanked: bool, versions: Vec<Version> }
pub struct Version { commit: String, tier: Tier, by: Option<String>,
                     date: Option<toml::value::Datetime>, yanked: bool }
Pointer::parse(name, src) -> Result<Pointer>   // deny_unknown_fields
Pointer::origin() -> Result<Origin>            // origin + dir of manifest as #path
Pointer::tier_of(commit, force) -> Result<Tier>
```

`Pointer::parse` refuses a TOML error (`NAME:LINE: ...`), an origin
that does not parse, a non-`is_oid` commit, tier `shipped`. Readers
(`Registry::pointers`, `read_pointer`, review) also require that the
file's place equals `origin().registry_path()` (`speaks for X`).
`read_pointer` refuses non-regular files and files over 1 MiB; symlinks
are not followed. `Registry::pointers` walks `apps/` (depth at most 16,
hidden directories skipped) up to `MAX_POINTERS` = 100 000 files.

## Tiers and the choice of a version

`Tier::Untested < Tested < Approved < Shipped`.

| tier | means | set by |
|---|---|---|
| `untested` | listed; nobody vouches | anyone (a merged pull request) |
| `tested` | runs and looks fine | a `MAINTAINERS` name marked `tested` or `approved` |
| `approved` | that version was read: no danger | a `MAINTAINERS` name marked `approved` |

A tier is on a commit. A commit not listed is `untested`.

```rust
pub struct Want { pub reference: Option<Reference>, pub latest: bool, pub force: bool }
pub struct Pick { pub reference: Reference, pub tier: Tier }
registry::choose(pointer: Option<&Pointer>, want: &Want) -> Result<Pick>
registry::tier_of(pointer: Option<&Pointer>, commit, force) -> Result<Tier>
registry::latest(pointer) -> Option<&Version>   // last listed, not yanked
```

git pointer:

1. App `yanked` and not `force`: refused.
2. `@COMMIT`: that commit, its listed tier (yanked: refused unless
   `force`).
3. `@NAME` or `@HEAD`: that ref, `untested` until fetched; then
   `tier_of(pointer, fetched_commit, force)`.
4. `--latest`, or no pointer: `HEAD`, `untested`.
5. Else the best: highest tier among non-yanked versions, then the
   latest `date` (string order; absent sorts first), then the later in
   the file. None: `HEAD`, `untested`.

Hosted pointer (no head): `@NAME` refused; `@REV` its tier; `@HEAD`,
`--latest`, or no best: `latest()` (with `force`, the last version even
if yanked); none: refused (`no version listed but yanked ones`).

## store.toml

`<config>/ptyrc/store.toml`, the registries in order; the first that
lists an origin speaks for it.

```toml
[[registry]]
name = "main"                          # 1..64 of [A-Za-z0-9._-], not starting . or -; unique
url = "https://example.org/ptyrc-store" # or an absolute path of a git repo (no ':'); fetched
# path = "/abs/dir"                    # read as it is
# api = "https://store.example.org"    # a registry server (parse_base)
```

Exactly one of `url`, `path`, `api`. `url`/`api` copies live in
`<cache>/ptyrc/registry/<name>/`; a `path` registry's `dir` is the path.

```rust
pub struct Registry { pub name: String, pub dir: PathBuf, pub url: Option<String>, pub api: Option<String> }
pub struct Registries { pub list: Vec<Registry> }
Registries::load(dirs)          // absent file: defaults(default_api()); empty file: none
Registries::defaults(dirs, Option<(name, base)>)
Registries::parse(dirs, src) / to_toml() / save(dirs)   // save: 0600, re-parsed first
Registries::add(dirs, name, source, path: bool) / add_api(dirs, name, base)
Registries::lookup(origin)          // first that lists it; an absent copy is an error
Registries::lookup_present(origin)  // Present { found, absent }: absent copies before `found`
Registry::remote() / max_age() / api_host() / pointers()
```

Default registry: `DEFAULT_API` = `("ptyrc", "https://store.ptyrc.top")`,
used only when `store.toml` does not exist. `PTYRC_NO_DEFAULT_REGISTRY`
(set, non-empty) turns it off; in debug builds
`PTYRC_TEST_DEFAULT_REGISTRY` replaces its base URL.
`Registry::max_age()`: `MAX_AGE_API` (60 s) for `api`, `MAX_AGE` (24 h)
otherwise. Sync: [[store-install-sync#Sync]].

## The git registry flow

Listing an app (README): `ptyrc dev entry [DIR]` prints the pointer
path on its first line, then its content ([[cli-dev]]); a pull request
adds the file or a `[[version]]` with `tier = "untested"`.

### Pull-request check (`review`)

`ci/check.sh BASE HEAD AUTHOR` runs `${PTYRC:-ptyrc} dev registry-check
--repo ROOT --maintainers ROOT/MAINTAINERS --author AUTHOR -- BASE
HEAD`; status 1 on a problem, 2 on usage.

```rust
review::Maintainers::parse(src)     // NAME [tested|approved]; default approved; '#' comments
Maintainers::may(who, tier)         // untested: anyone; else listed with tier >= asked
review::is_pointer_path(p)          // apps/**.toml
review::review(base: &dyn Tree, head: &dyn Tree, author, &Maintainers,
               check: &mut CheckCommit) -> Result<Review { problems, checked }>
type CheckCommit = dyn FnMut(&Origin, &str) -> Result<(), Vec<Error>>;
```

Rules, per changed path (blob id or kind differs):

- not `apps/**.toml`, or a pointer removed: needs an `approved`
  maintainer;
- the new pointer must parse, sit at its `registry_path`, and list each
  commit once;
- app `yanked` or `manifest` changed: maintainer;
- a listed version removed: maintainer (hint: `yanked = true`);
- a new version above `untested`: `may(author, tier)` and `by ==
  author`; new and yanked: maintainer;
- a listed version changed: if its tier rose and `yanked` is
  unchanged, `may(author, tier)` and `by == author`; any other change:
  maintainer;
- every commit new to the pointer is passed to `check` (the CLI fetches
  it with `index::fetch_checked` and runs the install check); problems
  are prefixed `PATH: COMMIT12: `.

All problems `ErrorKind::Registry` (or the check's own kinds).
`Repo::commit(rev)` resolves BASE and HEAD to trees.

### After merge: index and page

`ci/merge.sh` runs `${PTYRC:-ptyrc} dev index ROOT --out
ROOT/index.json --html ROOT/site/index.html`.

`index::build(dirs, registry, remote) -> Index`: for each pointer,
`choose(pointer, force)` gives `commit` and `tier`; each listed commit
is fetched and checked (`fetch_checked`); a failure is that version's
`error`, not a build failure. The app's fields come from the chosen
version's manifest.

`index.json` (`FORMAT` = 1, `INDEX` = `"index.json"`, pretty JSON +
newline):

```rust
pub struct Index { format: u32, apps: Vec<IndexApp> }
pub struct IndexApp { origin, url, manifest: String, yanked: bool,
    id, summary, version, license, surface, tape: Option<String>,
    commit: Option<String>, tier: Option<Tier>,
    permissions: Vec<IndexPermission /* name, why, colour, words */>,
    versions: Vec<IndexVersion /* commit, tier, by, date, yanked, version, error,
                                  entry?, wasm?, size? */>,
    kind: Option<String>, description: Option<String> }   // kind/description/entry/wasm/size: server only
```

`Index::parse` refuses another `format`; `Index::load(reg)` returns
`None` on any failure; `Index::get(origin)`. Read for display (`store
search`, `show`, `ls -a`), never for trust.

`page::render(index, title) -> String`: one HTML page; inline `<style>`
(light and dark), no script, no external resource, CSP `default-src
'none'; style-src 'unsafe-inline'`; per app: origin, summary, tier,
permissions in their colours, a table of versions (commit, version,
tier, date, by; yanked struck through). `page::escape`: `& < > " '` as
entities, control characters except `\n` dropped.

## Registry server

Protocol version 1 (`registry/API.md`); the client side is `sync`
(`api`), `hosted`, `push`, `http`, `tokens`.

| kind | name | revision | source |
|---|---|---|---|
| `tar` | `[app] id` | sha256 of the `.tar.gz`, 64 hex | on the server |
| `git` | origin id `host/owner/repo[#path]` | commit, 40 hex | its repository |

### Endpoints

| method, path | body / query | answer | client function |
|---|---|---|---|
| `GET /v1/index.json` | `If-None-Match` supported by the server | `{"format": 1, "apps": [...]}`, `ETag` | `sync::fetch_api` (cap 32 MiB) |
| `GET /v1/search?q=WORD` | | `{"apps": [...]}` | none in this crate |
| `GET /v1/blob/<rev>.tar.gz` | | the archive | `hosted::fetch_archive` (cap 8 MiB) |
| `GET /v1/blob/<rev>.wasm` | | the module | `hosted::fetch_module` (cap 16 MiB) |
| `POST /v1/push/tar?description=TEXT` | `.tar.gz`, `application/gzip` | 201/200 `{name, kind, rev, tier, token?}` | `push::push_tar` |
| `POST /v1/push/git` | JSON `{origin, path, commit, manifest, manifest_path, description}` | same | `push::push_git` |
| `POST /v1/tier` | `{name, rev, tier}`, maintainer token | | none in this crate |
| `POST /v1/yank` | `{name, rev or null, yanked}`, owner or approved maintainer token | | none in this crate |
| `GET /`, `/healthz`, `/readyz` | | page; `ok`; `ok` or 503 | none |

Errors: 4xx/5xx with `{"error": TEXT, "hint": TEXT|null}`: 400 refused
body/archive/manifest, 401 name taken and token absent or wrong, 403
maintainer may not say that tier, 404, 413 too large, 429 rate bound or
proof of work, 507 full.

Server bounds (API.md, enforced by the server, not this crate): data
directory 500 MB; archive 8 MiB; 50 MB of archives per address; JSON
body 128 KiB; description 2000 characters; 20 untested versions kept per
app; 30 pushes/hour/address; 5 names/day/address; 150 pushes/hour and 25
names/day per IPv4 /24 or IPv6 /64; proof of work after 1 name/day per
address, 5 per prefix; 18 leading zero bits.

Server-side vetting (`builder.py`, a separate process): each untested
`tar` version is unpacked and `ptyrc dev vet DIR --out FILE` runs in a
container without network; status 0 marks it `vetted` and stores
`<tier>/<rev>.wasm` for a Rust app; status 1 evicts the version
(a later push of the same archive answers 400 with the reason); other
statuses change nothing.

### HTTP client (`http`)

The only module that speaks HTTP; it spawns `curl` (preferred when on
`PATH`) or `python3`.

```rust
http::get(base, path, cap) -> Result<Response { status, body, etag }>
http::post(base, path_and_query, body, content_type, token: Option<&str>, cap)
http::encode(s)    // percent-encode all but A-Za-z0-9 - . _ ~
http::is_token(t)  // 1..=512 bytes, ASCII graphic, no '"' or '\'
http::PYTHON       // the python3 script
```

- Transport: thread-local override (tests: `with_transport`), else
  `PTYRC_HTTP=curl|python` (other values: `Fetch` error), else `curl`
  if an executable on `PATH`, else `python3`, else `Fetch` error
  `neither curl nor python3 on PATH`.
- `base` via `parse_base`; `path` must start `/` and contain only
  `[A-Za-z0-9/-._~%?=&]`; `content_type` only `[A-Za-z0-9/-.+]`.
- Child environment: only `PATH`, `SSL_CERT_FILE`, `SSL_CERT_DIR`,
  plus `LC_ALL=C` (no `HOME`, `.curlrc`, `.netrc`, proxy).
- One protocol (`https`, `http` only for a loopback base given as
  `http://`), no redirect (3xx is an error), connect 15 s, total 300 s,
  headers at most 64 KiB, body at most `cap` (child killed past it).
- URL, headers and token go on stdin, never in `argv`.
  `curl -q ... --dump-header - --output - --config -`; the config holds
  `url`, `header = "Expect:"`, `Authorization: Bearer TOKEN`,
  `X-Ptyrc-Work`, `Content-Type`, and `data-binary = "@FILE"` where FILE
  is a 0600 file in a fresh 0700 directory under `TMPDIR`
  (`ptyrc-http-PID-N-NANOS`), removed after.
- `python3 -I -S -c PYTHON`: stdin is one JSON line (`url`, `scheme`,
  `method`, `headers`, `length`, `cap`, `connect`, `total`) then the
  body; stdout `STATUS ETAG\n` (ETAG JSON string or `null`), then at
  most `cap + 1` bytes; `http.client` with the default `ssl` context;
  `SIGALRM` at the total timeout.
- 2xx: `Response`. 429 whose body has `work: {challenge, difficulty}`:
  solved once and retried (below). Other statuses: `Fetch` error with
  the server's `error` and `hint`.

Proof of work (`solve_work`): `challenge` 1 to 768 bytes of
`[A-Za-z0-9-._]`, `difficulty` 1 to 28 bits (else `Fetch` error);
find the least hex `COUNTER` such that SHA-256 of `CHALLENGE:COUNTER`
has at least `difficulty` leading zero bits; retry with
`X-Ptyrc-Work: CHALLENGE.COUNTER`. At most one retry.

### Server index to pointers

`sync::fetch_api` turns `GET /v1/index.json` into the same layout as a
git registry copy:

- `format` must be 1 (`a newer ptyrc reads it`); unknown fields
  ignored; at most 100 000 apps; an app or version that does not parse
  or agree is dropped silently.
- `tar` app: `name` by `is_name(_, 64)`; origin URL `base_of(host)/NAME`
  of the registry's own host; a `url` that differs drops the app;
  revisions must be 64 hex.
- `git` app: `url` and `manifest_path` (default `ptyrc-app.toml`) form
  the origin, whose `id()` must equal `name`; revisions 40 hex.
- Versions with tier `shipped` or an unknown tier are dropped.
- A pointer per app is written at its `registry_path()` (at most 1 MiB,
  no duplicates), plus an `index.json` of `Index` (if at most 32 MiB),
  with `kind`, `description` (2000 chars), and per version `entry`
  (`script`/`rust` only), `wasm` (64 hex only), `size`. Text fields are
  stripped of control characters and truncated (`id`, `summary`, ...
  256; `by` 64; permission name 64, why 512, 64 permissions, 32 words
  of 32).
- Stamp commit: sha256 of the response body. The client sends no
  `If-None-Match`; the whole index is fetched each time the copy is
  older than 60 s.

### Hosted apps

```rust
hosted::MAX_ARCHIVE = 8 MiB
hosted::fetch_archive(base, rev) -> Result<TarTree>      // sha256(body) == rev, then TarTree::parse
hosted::fetch_module(base, rev, sha256) -> Result<Vec<u8>> // cap BOUNDS.module, sha256 == index's, imports of ptyrc only
hosted::pick(origin, pointer, want) -> Result<Pick>       // no pointer: "listed by no registry here"
hosted::resolve_name(registries, NAME) -> Result<Option<Origin>> // first api registry, copy present, listing NAME
```

`rev` and `sha256` must be 64 hex (`Fetch` error otherwise). A sha256
mismatch is a `Fetch` error; a foreign import is `Build`. The archive is
then `check`ed as any tree ([[store-build]]). A Rust hosted app is built
locally; without `rustc`, or with `store add --prebuilt`, the server's
module is taken: the client verifies its hash against the index and its
imports, not that it was built from that source (decided by the owner,
2026-11-25, `plan/store-model.md`).

### Push

```rust
push::push_tar(base, archive, description: Option<&str>, token) -> Result<Pushed>
push::push_git(base, origin, commit, manifest_text, manifest_path, description, token) -> Result<Pushed>
pub struct Pushed { name, kind, rev: String, tier: Tier, token: Option<String>, created: bool }
```

- Answer cap `MAX_ANSWER` 64 KiB; JSON `{name, kind, rev, tier,
  token?}`. Refused (`Fetch`): another `kind`, tier `shipped`, `rev` not
  the archive's sha256 (tar) or the commit (git), a token failing
  `is_token`, a tar `name` not an id, a git `name` not `origin.id()`.
- `created`: status 201 (200: revision listed already).
- `push_git`: origin must be `Remote::Https`; commit 40 hex; body
  `{"origin": URL, "path": sub|null, "commit", "manifest",
  "manifest_path", "description"}`.
- `ptyrc dev push` packs `tree::used` files only (text only, via
  `Subset` and `tar::pack`); `--git` pushes HEAD's commit; `--dry-run`
  compares revisions to the listing ([[cli-dev]]).

### Tokens

`<config>/ptyrc/tokens.toml`, 0600, written by rename:

```toml
["store.ptyrc.top"]
confetti = "TOKEN"
"github.com/someone/sand" = "TOKEN"   # a git app: its origin id
```

`tokens::get(dirs, host, name) -> Result<Option<String>>`,
`tokens::set(dirs, host, name, token)` (refuses a token failing
`is_token`). Errors `ErrorKind::Io`. The first push of a name answers
its token once; later pushes and yanks send `Authorization: Bearer`.

## Tests

- `tests/registry.rs`: `best_tier_newest`, `ties_and_yanked`,
  `bad_pointers`, `registries_in_order`, `registry_pointers`.
- `tests/index.rs`: `colours`, `sync_registry`, `sync_bounded`,
  `index_built`, `page_escapes`, `review_rules`.
- `tests/hosted.rs`: `sync_api_registry`, `fetch_archive_and_module`,
  `python_script_holds`, `push_and_tokens`, `push_solves_registry_work`,
  `hosted_origins` (a local fake server on loopback, both transports).

## Divergences

- `registry/README.md` (Tiers) and `plan/store-model.md` say `tested`
  is set by "someone other than the author" / "not the author". The
  review checks only that the pull-request author may set the tier and
  equals `by`; it has no notion of the app's author.
- `registry/API.md` documents `ETag` / `If-None-Match` on
  `/v1/index.json`; the client never sends `If-None-Match` and ignores
  the `ETag`.
- `registry/API.md`'s index example lists a permission `"keys"`, which
  is not a permission name (`manifest::PERMISSIONS`); `sync` would keep
  it for display with colour red.
- The index's `vetted` field (API.md) is not read by the client.

## See also

- [[store-overview]] — model, error kinds
- [[store-install-sync]] — origins, sync, install
- [[store-build]] — `tar`, `check`, `used`, the build the vetting runs
- [[cli-store]] — `store add/sync/search/show/registry`
- [[cli-dev]] — `dev entry/index/registry-check/push/vet`
- [[app-manifest]] — permission colours shown in the index and page
