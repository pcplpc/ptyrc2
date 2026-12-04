# App manifest: ptyrc-app.toml

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

`ptyrc-app.toml` at the root of an app tree declares what the app is,
what it runs, where it draws, what it asks and how it is launched.
`ptyrc_store::manifest` parses and validates it; every check, install,
build, registry and driver start reads it through this module.

Sources: `rust/ptyrc-store/src/manifest.rs`,
`rust/ptyrc-store/src/options.rs` (`[options]`, `[args]`),
`rust/ptyrc-store/tests/manifest.rs`, `sdk/template/*/ptyrc-app.toml`,
`plugins/store-apps/*/ptyrc-app.toml`, `plan/store-model.md` (Manifest)

## API

```rust
pub fn parse_bytes(bytes: &[u8]) -> Result<Manifest>   // UTF-8, <= MAX_MANIFEST
pub fn parse(src: &str) -> Result<Manifest>
pub fn todos(m: &Manifest) -> Vec<String>
pub fn colour(name: &str) -> Colour                     // unknown: Red
pub fn limit_permission(name: &str) -> &'static str
```

```rust
pub struct Manifest {
    pub app: App,
    pub permissions: Vec<Permission>,   // sorted by name
    pub limits: Vec<Limit>,             // sorted by name
    pub options: Vec<AppOption>,        // sorted by name
    pub args: Option<Positional>,       // [args]
}
pub struct App { id, version, summary, license: String, api: i64, entry: Entry,
                 rustc: Option<String>, assets: Option<String>, surface: Surface,
                 frame: Option<String>, tape: Option<String>, wait: bool,
                 random: Vec<Vec<String>> }
pub enum Entry { Script(String), Rust(String) }          // Entry::path()
pub enum Surface { Widget /* default */, Frame, Screen } // Surface::as_str()
pub struct Permission { name: String, why: String, words: Vec<String> }
pub struct Limit { name: String, value: u64 }
pub enum Colour { Plain, Amber, Red }                    // serde lowercase
```

`AppOption`, `OptionType`, `OptionValue`, `Positional` are re-exported
from `options` ([[app-options]]).

## Constants

| name | value |
|---|---|
| `MANIFEST` | `"ptyrc-app.toml"` |
| `LICENSE` | `"GPL-3.0-or-later"` (the only licence accepted) |
| `API` | `1` (guest ABI version) |
| `MAX_MANIFEST` | 64 KiB (65536 bytes) |
| `MAX_WORDS` | 32 |
| `WORD_LEN` | `3..=32` characters |
| `RANDOM_MAX` | `(16, 16, 64)`: lists, words per list, bytes per word |
| `FRAMES` | `active`, `idle`, `largest`, `quietest`, `raw` |
| `RESERVED_OPTIONS` | `alpha`, `back`, `border`, `frame`, `front`, `help`, `no-wait`, `prefer`, `seed`, `wait` |
| `PERMISSIONS`, `COLOURS`, `LIMITS` | tables below |

## Parse order and general rules

1. `parse_bytes`: more than 64 KiB, or not UTF-8: refused.
2. TOML syntax error: `ptyrc-app.toml:LINE: MESSAGE`, hint the TOML URL.
3. Top level: only the sections `app`, `args`, `limits`, `options`,
   `permissions`; any other key is `unknown key`; a known section that
   is not a table: `` `X` is not a table ``.
4. `[app]` required. Then `[permissions]`, `[limits]`, `[options]`,
   `[args]`, each optional.
5. `options::check_across` (cross-section rules, below).

Every table refuses unknown keys (`[S] KEY: unknown key`, hint lists
the keys). Every error is `ErrorKind::Manifest`, located by line where a
span exists (missing keys report line 1).

## [app]

Keys: `api`, `assets`, `frame`, `id`, `license`, `random`, `rust`,
`rustc`, `script`, `summary`, `surface`, `tape`, `version`, `wait`.

| key | type | required | default | rule |
|---|---|---|---|---|
| `id` | string | yes | | `[a-z][a-z0-9-]*`, at most 64 bytes. Display name; a shipped app's id must equal its directory name; a hosted app's NAME is its id |
| `version` | string | yes | | 1 to 64 chars of `[A-Za-z0-9._+-]`. Display only |
| `summary` | string | yes | | 1 to 200 characters, no control character. Starting with `TODO`: refused at install (`todos`) |
| `license` | string | yes | | exactly `GPL-3.0-or-later`; the tree must also hold the GPL-3 text ([[store-build#Tree check]]) |
| `api` | integer | yes | | the decimal literal `1` only (`0x1`, `+1`, `1.0` refused) |
| `script` | string | one of | | relative path ending `.js`; `Entry::Script` |
| `rust` | string | one of | | relative path ending `.rs`; `Entry::Rust`. Both or neither of `script`/`rust`: refused |
| `rustc` | string | no | none | Rust apps only (given on a script app: refused); `N.N` or `N.N.N`, each part 1 to 4 digits. The oldest `rustc` that builds; the build refuses an older toolchain (`ErrorKind::Toolchain`) |
| `assets` | string | no | none | relative path of a directory, trailing `/` stripped. Must exist as a directory; each file under it must satisfy `tree::ASSET_RULE` |
| `surface` | string | no | `widget` | `widget`, `frame` or `screen` |
| `frame` | string | no | none (driver's `active`) | one of `FRAMES`; `all` refused with its own message (a store app draws on one frame; use `surface = "screen"`) |
| `tape` | string | no | none | relative path of a file in the tree (a replay for the store page) |
| `wait` | bool | no | `false` | `ptyrc app ID` waits for the app's result by default (as `--wait`) |
| `random` | array of arrays of strings | no | `[[]]` | the option words of each draw of the menu's random app; `[]`: never drawn. At most 16 lists, 16 words each, 64 bytes per word, no control character |

Path keys (`script`, `rust`, `assets`, `tape`) pass `check_rel_path`:
non-empty, at most 1024 bytes, not absolute, no `\` or control
character, no empty/`.`/`..`/`.git` component.

`surface`: `widget` draws widgets only (a canvas or sprite is shown
nowhere); `frame` clips sprites and widgets to the pane it starts on;
`screen` draws anywhere with `screen-wide` granted, else behaves as
`frame` (template comment; enforcement is the driver's, [[rules]]).

## [permissions]

One key per permission, from `PERMISSIONS`. Value forms:

```toml
shape = "why, one line"                 # string
clock = { why = "why, one line" }       # table with `why` only
words = { list = ["food", "fish"], why = "..." }   # `words`: table required
```

- Name not in `PERMISSIONS`, or starting `limit-`: refused (hint for
  `limit-*`: use `[limits]`).
- `why`: 1 to 200 characters, no control character. Missing `why` in a
  table: refused.
- `words`: a table with `list` and `why` only. `list`: 1 to 32
  strings; each 3 to 32 characters, all alphanumeric (Unicode
  `char::is_alphanumeric`), distinct ignoring case. Kept as written.

| name | colour | | name | colour |
|---|---|---|---|---|
| `clicks` | red | | `keys-send` | red |
| `clicks-grab` | red | | `layout` | plain |
| `clock` | plain | | `limit-memory` | plain |
| `files` | plain | | `limit-time` | plain |
| `files-write` | red | | `pointer` | plain |
| `front` | amber | | `probe-git` | plain |
| `front-widget` | plain | | `probe-system` | plain |
| `keys-arrows` | amber | | `screen-wide` | amber |
| `keys-grab` | red | | `shape` | plain |
| `keys-read` | red | | `storage` | plain |
| `text` | red | | `words` | plain |

Colours: plain (one yes for all), amber (can confuse, cannot leak), red
(can leak or act). `COLOURS` duplicates the driver's pop-up table
(`ptyrc-server`, `popup::told`), pinned by `ptyrc-cli/tests/store.rs`.
`colour()` of an unknown name is `Red`. What each permission grants:
[[permissions]], [[rules]].

## [limits]

Only values above the default. Keys, defaults, ceilings (`LIMITS`;
the ceilings are the runner's `ptyrc-box` `manifest::CEILINGS`, pinned
by a test there, [[box-profile-assets]]):

| key | default | ceiling | granted by |
|---|---|---|---|
| `calls-per-second` | 1000 | 10000 | `limit-time` |
| `canvas-screens` | 4 | 16 | `limit-memory` |
| `init-ms` | 2000 | 10000 | `limit-time` |
| `log-mib` | 1 | 16 | `limit-memory` |
| `memory-mib` | 64 | 512 | `limit-memory` |
| `tick-ms` | 50 | 200 | `limit-time` |

Value: a TOML integer (any radix TOML allows); `> default` and
`<= ceiling`, else refused (`not an integer above the default`, or
`above the ceiling`). A limit is never declared in `[permissions]`; the
driver asks it as `limit_permission(name)` without a reason, showing the
figures.

## [options] and [args]

The app's own options and its positionals. Full grammar, types,
defaults and runtime semantics: [[app-options]]. Summary of what the
parser enforces:

- `[options] NAME = { type, doc, default?, short?, choices?, list?,
  needs?, write?, regex?, min?, max? }`; NAME `[a-z][a-z0-9-]*`, at
  most 32 bytes; not `seed`, not in `RESERVED_OPTIONS`, not `no-*`.
- `[args]`: exactly one entry `NAME = { type, doc, default?, choices?,
  needs?, write?, regex?, min?, max? }`; always a list; `min`, `max`
  are counts `0..=16`.
- types: `int`, `float`, `bool`, `string`, `word`, `pattern`, `file`,
  `dir`.

## Cross-section rules (`options::check_across`)

Error text `ptyrc-app.toml: [options.NAME] ...` (no line), hint
`sdk/template/PROTOCOL.md, Manifest`:

- each `needs` name must be declared in `[permissions]` and must not be
  `limit-*`;
- a `file` or `dir` option requires `files` in `[permissions]`;
- `write = true` requires `files-write`;
- the `[args]` name must not be the name of an option.

## todos()

Lists texts left as the template wrote them (trimmed start begins with
`TODO`): `[app] summary`, each `[permissions] NAME` reason, each
`[options] NAME doc`, the `[args] NAME doc`. `ptyrc dev check` notes
them; `install::install_built` refuses (`ErrorKind::Install`,
`ptyrc-app.toml: TODO left in ...`).

## Annotated example

```toml
# SPDX-License-Identifier: GPL-3.0-or-later
[app]
id = "pond"                       # [a-z][a-z0-9-]*, <= 64
version = "0.2.0"                 # display only
summary = "Still water behind the text."   # 1..200 chars, not TODO...
license = "GPL-3.0-or-later"      # the only one
api = 1                           # literal 1
rust = "src/lib.rs"               # or: script = "app.js"
rustc = "1.88"                    # Rust only
assets = "assets/"                # a directory of the tree
surface = "frame"                 # widget (default) | frame | screen
frame = "largest"                 # active (absent) | idle | largest | quietest | raw
tape = "demo.tape"                # a file of the tree
wait = false                      # default
random = [[], ["-a"]]             # draws of the random app; [] never drawn

[permissions]
shape = "where the text is, to ripple around it"
keys-arrows = "with --grab: the arrows steer"
files = "the file named (--log)"
words = { list = ["food", "fish"], why = "the words that get a fish" }

[limits]
memory-mib = 128                  # > 64, <= 512; asked as limit-memory

[options]
count = { type = "int", default = 8, min = 0, max = 64, doc = "drops [default: 8]" }
rate  = { type = "float", default = 3.0, min = 0.0, doc = "drops a second" }
all   = { type = "bool", short = "a", doc = "every effect" }       # default false
grab  = { type = "bool", needs = ["keys-arrows"], doc = "the arrows steer" }
style = { type = "string", default = "calm", choices = ["calm", "storm"], doc = "the look" }
mark  = { type = "pattern", list = true, regex = true, short = "e", doc = "a regex to mark" }
log   = { type = "file", doc = "a file to read" }

[args]
words = { type = "word", min = 0, max = 4, doc = "words to float" }
```

Real manifests: `plugins/store-apps/note/ptyrc-app.toml` (`[args]` of
`file` with `write` and a default), `fishes`, `snake` (`needs`), `git`
(`dir` option), `marks` (`pattern` + `regex` + `words`), `pace`
(`assets`). Templates: `sdk/template/script/ptyrc-app.toml`,
`sdk/template/rust/ptyrc-app.toml` ([[app-template]]).

## Tests

`rust/ptyrc-store/tests/manifest.rs`: `good`, `minimal_and_rust`,
`bad_app`, `bad_permissions`, `bad_limits_options`, `syntax_and_size`;
unit tests in `options.rs` (`the_new_keys`, `what_dev_check_refuses`,
`the_bounds_of_a_value`, ...).

## Divergences

- `plan/store-model.md` (Manifest) annotates `[permissions]` "names
  TBD"; the list is built (`PERMISSIONS`).
- `[options] seed` is refused with a hint saying that without `--seed`
  the app's `random` is seeded from `/dev/urandom`; `options::help`
  prints `--seed N ... [default: the clock]`. Which one the runner uses
  is not verified here.

## See also

- [[app-options]] — `[options]`, `[args]`, command line, `init`
- [[store-build]] — the tree check that reads the manifest
- [[permissions]] — what each permission grants, the pop-up
- [[box-profile-assets]] — the runner's manifest view, ceilings, assets
- [[app-template]], [[writing-an-app]] — authoring
