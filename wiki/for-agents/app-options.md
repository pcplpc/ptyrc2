# App options

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

`ptyrc_store::options` defines the options language of a store app
(`[options]`, `[args]` of the manifest), reads a command line against
it, and checks what reaches the driver. One reader serves every
launcher (`ptyrc app`, `ptyrc manage`, `dev test`, `dev run`); one check
serves the driver (`app.start {store}`). The guest receives the result
as the argument of `init`.

Sources: `rust/ptyrc-store/src/options.rs`,
`rust/ptyrc-store/src/manifest.rs`, `rust/ptyrc-server/src/store.rs`
(`resolve`), `rust/ptyrc-cli/src/dev/app.rs`,
`rust/ptyrc-cli/src/storeapp.rs`

## Pipeline

```
words after `ptyrc app ID`
  └─ options::read(manifest, words, cwd) ─> Launch { args, files, launcher }
       (files made absolute and canonical, handles f0.., default files added,
        then resolve() run once as the driver will)
  └─ Launch::params(store) ─> app.start {store, args, files?, frame?, front?,
                                         prefer?, alpha?, border?, seed?}
driver (ptyrc-server store::resolve)
  └─ FileGiven::from_wire, check_named on each, options::resolve
       ─> Resolved { init, needs, words, patterns, files }
guest: init(Resolved.init)
```

## Constants

| name | value | bounds |
|---|---|---|
| `MAX_VALUES` | 16 | values of one list option; `[args]` `max` |
| `MAX_FILES` | 16 | files and directories named, a run |
| `MAX_PATTERN` | 256 | bytes of a pattern |
| `MAX_PATTERNS` | 16 | distinct patterns, a run |
| `MAX_CHOICES` | 64 | choices of an option |
| `PREFER` | `any`, `bottom`, `bottom-left`, `bottom-right`, `center`, `left`, `right`, `top`, `top-left`, `top-right` | `--prefer` |

## Types

```rust
pub enum OptionType { Int, Float, Bool, String, Word, Pattern, File, Dir }
pub enum OptionValue { Int(i64), Float(f64), Bool(bool), Str(String) }
pub struct AppOption {
    pub name: String, pub ty: OptionType, pub default: Option<OptionValue>,
    pub doc: String, pub short: Option<char>, pub choices: Vec<String>,
    pub list: bool, pub needs: Vec<String>, pub write: bool, pub regex: bool,
    pub min: Option<OptionValue>, pub max: Option<OptionValue>,
}
pub struct Positional { pub option: AppOption, pub min: usize, pub max: usize }
```

| type | JSON value in `init` | metavar | value rule |
|---|---|---|---|
| `int` | number (i64) | `N` | within `min`/`max` |
| `float` | number, finite | `X` | within `min`/`max` |
| `bool` | `true`/`false` | none | typed forms `true yes on` / `false no off` |
| `string` | string | `TEXT` | one of `choices` when set |
| `word` | string | `WORD` | 3 to 32 chars, all alphanumeric (`is_word`); collected into `Resolved.words` (held for the run) |
| `pattern` | string | `PATTERN` | 1 to 256 bytes, no NUL; with `regex`, compiles with the `regex` crate as the driver's `screen.find` does; collected into `Resolved.patterns` |
| `file` | `{"file": HANDLE, "name": NAME}` | `FILE` | a regular file; a handle |
| `dir` | `{"file": HANDLE, "name": NAME}` | `DIR` | a directory; a handle |

`OptionType::named()`: `file` or `dir`. `OptionType::parse`, `as_str`,
`ALL`. `AppOption::type_name()` (`"word list"`), `on_by_default()` (a
bool with default `true`), `flag()` (`--no-NAME` when on by default,
else `--NAME`), `range()` (`"1 to 10"`, `"at least 1"`, `"at most
10"`).

## Declaration rules (manifest parse)

Keys of `[options] NAME`: `choices`, `default`, `doc`, `list`, `max`,
`min`, `needs`, `regex`, `short`, `type`, `write`.
Keys of `[args] NAME`: the same without `list` and `short`.

| rule | error |
|---|---|
| NAME `[a-z][a-z0-9-]*`, at most 32 bytes | `not a name` |
| NAME `seed` | `an option of ptyrc's own` (hint: `--seed N`) |
| NAME in `RESERVED_OPTIONS` or `no-*` | `an option of ptyrc's own, or no-NAME` |
| value is a table | `not a table` |
| `type` and `doc` present | `type and doc are wanted` |
| `type` one of the eight | `types: int, float, ...` |
| `doc` 1 to 200 chars, no control | |
| `list` true with `bool` (`[args]` is always a list) | `a list of bool` |
| `short` one ASCII letter or digit, not `h` | |
| `short` unique across options | `-c is also of OTHER` |
| `choices`: only on `string`; 1 to 64 entries; each 1 to 64 bytes, not starting `-`, distinct | |
| `write`: only on `file` | `of a file only` |
| `regex`: only on `pattern` | `of a pattern only` |
| `min`/`max` in `[options]`: only on `int`/`float`, of that type (`float` accepts an integer literal; must be finite) | `of an int or a float only` |
| `min <= max` | `min X above max Y` |
| `default` of the declared type (`float` accepts an integer; `string`, `word`, `pattern`, `file`, `dir` take a string) | `default: not of type T` |
| `default` within `min`/`max`, and valid by the type's rule (`choices`, word rule, pattern rule) | |
| `default` on a list: only for `file`/`dir` | `a list starts empty` |
| `default` of `file`/`dir`: a plain name: one component of `[A-Za-z0-9._-]`, 1 to 64 bytes, not starting `.` | |
| `[args]`: exactly one entry | `one entry wanted` |
| `[args]` `min`, `max`: integers `0..=16` (default `0`, `16`), `min <= max` | |

`[args]` `min`/`max` are counts of positionals, not value bounds; they
are not stored in `AppOption::min/max` (always `None` for `[args]`).
Cross-section rules (`needs` declared, `files`, `files-write`, `[args]`
name not an option name): [[app-manifest#Cross-section rules (`options::check_across`)]].

### Defaults

- `bool` without `default`, not a list: `false`.
- Any other option without `default`: `null` in `init`; shown nowhere.
- A list (and `[args]`): `[]` when not given.
- A `file`/`dir` with `default = "NAME"`: if `NAME` exists in the
  working directory (as the kind, writable rules below), `read` names it
  as if typed, `FileGiven.default = true`; otherwise the option is
  absent (`null` or `[]`).
- A bool with `default = true` is on unless `--no-NAME`; its `needs`
  are asked whenever it is on.

## Launcher options (ptyrc's, for every app)

`Launcher { frame, front, prefer, alpha, border, wait, seed }`, read
before the app's options, never told to the app:

| flag | field | rule | `app.start` member |
|---|---|---|---|
| `--frame F` | `frame` | any text (an id or a name; the driver resolves it) | `frame` |
| `--front`, `--back` | `front` = true/false | no value | `front` |
| `--prefer P` | `prefer` | one of `PREFER` | `prefer` |
| `--alpha A` | `alpha` | float in `0..=1` | `alpha` |
| `--border B` | `border` | `is_border_name`: `[a-z0-9-]`, 1 to 32 | `border` |
| `--wait`, `--no-wait` | `wait` | no value | none (the CLI's) |
| `--seed N` | `seed` | `u64` | `seed` |

`--front`, `--back`, `--wait`, `--no-wait` with `=VALUE`: refused.
`Launcher::members(&mut params)` inserts the set members.

## Command-line grammar (`read`)

```rust
pub fn read(m: &Manifest, words: &[String], cwd: &Path) -> Result<Option<Launch>>
pub struct Launch { pub args: Map<String, Value>, pub files: Vec<FileGiven>, pub launcher: Launcher }
```

Processed word by word:

1. `--help` or `-h` (before `--`): return `Ok(None)`.
2. `--`: every later word is a positional.
3. A word not starting with `-`, or exactly `-`, or any word after
   `--`: a positional of `[args]`, unless it is `NAME=VALUE` with NAME a
   declared option (the `dev run` form). No `[args]`: `W: no such
   argument; an option is --NAME` (or `NAME: no such option` for
   `NAME=VALUE`).
4. `--NAME VALUE`, `--NAME=VALUE`: launcher options first, then the
   app's. A bool takes only an inline value (`--grab=yes`); `--NAME`
   alone is true. `--no-NAME` of a bool sets false (`--no-NAME=yes` is
   false too: the inline value is inverted).
5. `-c`, `-abc`, `-n5`, `-n 5`: a cluster of shorts; bools set true and
   continue; the first non-bool takes the rest of the cluster or the
   next word, ending the cluster.
6. A repeated non-list option: the last wins. A list gathers into an
   array.

After the loop: each `file`/`dir` value is made a handle by
`file_value` (absolute and canonical by `name_path`), handles `f0`,
`f1`, ... in order; at most `MAX_FILES`. Default files of the working
directory are added. Then `resolve(m, Some(&args), &files)` is run;
any failure is returned.

All errors are `ErrorKind::Usage`.

## Files

```rust
pub enum FileKind { File, Dir }
pub struct FileGiven { handle: String, path: PathBuf, kind: FileKind, write: bool, default: bool }
pub fn name_path(cwd: &Path, typed: &str, kind: FileKind, write: bool) -> Result<PathBuf, String>
pub fn check_named(path: &Path, kind: FileKind, write: bool) -> Result<(), String>
```

- `name_path`: `cwd.join(typed)`, canonicalised; a `file` with `write`
  that does not exist yet: its parent canonicalised, joined with the
  name (not `.`/`..`). Then `check_named`.
- `check_named`: the path must equal its canonical form; `symlink_metadata`
  must be a regular file (`File`) or directory (`Dir`); a missing
  `File` with `write` passes when its parent is canonical and a
  directory.
- Wire form (`files` of `app.start`), `FileGiven::to_wire` /
  `from_wire`: `{"handle", "path", "kind": "file"|"dir", "write",
  "default"}`; unknown members refused; `handle` 1 to 8 of `[a-z0-9]`;
  `path` absolute; `write`, `default` bool or null/absent (false).
- The guest sees `{"file": HANDLE, "name": NAME}`; NAME is the last
  component of what was typed, control characters removed, at most 255
  chars; `""`, `.`, `..` become `dir`. The path is never shown to the
  guest. File host functions take the handle ([[host-functions]]).

## Driver check (`resolve`)

```rust
pub fn resolve(m: &Manifest, args: Option<&Value>, files: &[FileGiven]) -> Result<Resolved>
pub struct Resolved {
    pub init: Map<String, Value>,   // argument of init
    pub needs: Vec<String>,         // sorted, deduplicated
    pub words: Vec<String>,         // user's words, case-insensitively distinct
    pub patterns: Vec<UserPattern>, // { pattern, regex }
    pub files: Vec<Handle>,         // { handle, path, kind, write }
}
```

- `args`: absent or `null` = `{}`; not an object: refused.
- More than `MAX_FILES` files: refused.
- Each member: a declared option or the `[args]` name, else `args: no
  option NAME` (hint lists the names). `null` value: skipped (then
  filled by its default). A list option wants an array; count within
  `0..=16`, or `[args]` `min..=max`.
- `file`/`dir` value: `{"file": H, "name": S}`; H in `files`, named
  once, of the option's kind, and `f.write` only if the option has
  `write`. Adds `files` to `needs` for a default file, `files-write`
  for a `write` option.
- Other values: `item` (type and rule as in the table above); words
  and patterns collected; more than 16 distinct patterns: refused.
- An option given and "on" (bool `true`, non-empty array, any other
  value) adds its `needs`.
- A handle in `files` named by no option: refused.
- Missing options: `[args]` with `min > 0` refused (`NAME: N at
  least`); else `init[name]` = `[]` for a list, the default (not for
  `file`/`dir`), or `null`. A default `true` bool adds its `needs`.

`Resolved::asked(m)`: the `[permissions]` names asked for this run:
those not tied to an option (by `needs`, or `files`/`files-write` when
a `file`/`dir` option exists) plus the tied ones present in `needs`.
`asked_with(m, name)`: what makes `name` asked (`--OPT`, the positional
name, `a file`); empty means always asked. The driver feeds `init`,
`needs`, `words`, `patterns`, `files` to the grants and the pop-up
([[server-hosted-apps]], [[permissions]]).

## init example

Manifest `note` (`plugins/store-apps/note`), command
`ptyrc app note -c notes.md`:

```json
{"count": true, "done": false, "open": false, "postit": false, "all": false,
 "interactive": false, "merged": false, "cycle": 10.0, "demo": false,
 "files": [{"file": "f0", "name": "notes.md"}]}
```

`needs` = `["files-write"]` (option `files` has `write`).

## help()

`help(m, program) -> String`: `usage: PROGRAM [OPTION...] [ARGS]`
(positional shown as `[NAME]`, `NAME`, `[NAME...]`, `NAME...` by
`min`/`max`), the summary, `arguments:`, `options:` (one line each,
flag padded to 24: `-c, --NAME METAVAR  doc (choices) (range)
[default: X] [repeated] [asks: P, ...]`; a bool on by default is shown
as `--no-NAME` with `[default: --NAME]` and no short), `--no-NAME` when
any bool exists, then "options of ptyrc, for every app" (`--frame F`
with the manifest's default frame, `--front, --back`, `--prefer SIDE`,
`--alpha A`, `--border B`, `--seed N`, `--wait, --no-wait` with the
manifest's `wait`). Used by `ptyrc app ID --help`, the menu of `ptyrc
manage`, `dev test` listing.

## Tests

Unit tests in `options.rs`: `the_new_keys`, `what_dev_check_refuses`,
`a_command_line`, `needs_only_when_given`, `files_named`,
`positionals`, `the_bounds_of_a_value`, `an_option_without_a_default`,
`a_bool_on_by_default_is_turned_off`, `help_of_the_manifest`.
Every shipped app's `random` draws are read through `read` in
`rust/ptyrc-cli/tests/store_apps.rs`.

## Divergences

- `--seed` help says `[default: the clock]`; the manifest error hint
  for `[options] seed` says `/dev/urandom`. Not verified which the
  runner does.

## See also

- [[app-manifest]] — the rest of the manifest
- [[cli-store]] — `ptyrc app ID [OPTION...]`
- [[cli-dev]] — `dev test`, `dev run` (`NAME=VALUE`)
- [[server-hosted-apps]] — `app.start {store}` in the driver
- [[manage]] — the menu built from `[options]`
- [[host-functions]] — file handles, `screen.find` patterns
