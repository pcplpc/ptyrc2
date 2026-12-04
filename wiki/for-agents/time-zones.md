# Time zones

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

`ptyrc_core::zone` is a time-zone reader: it parses the system's TZif
files (RFC 8536, version 2 and later; version 1 by its 32-bit body) and
POSIX TZ rules, and answers the UTC offset and abbreviation in force at
an instant, with the instant of the next change. Apps use it through
host functions to show local or named-zone wall time without a C
library. Unix only (`#[cfg(unix)]`). Not to be confused with screen
regions: it has nothing to do with frames or panes.

Sources: `rust/ptyrc-core/src/zone.rs`, `rust/ptyrc-server/src/hostio.rs`,
`rust/ptyrc-server/src/driver/hostfn.rs`, `rust/ptyrc-box/src/hostfn.rs`,
`rust/ptyrc-box/src/main.rs`

## Conventions

- Instants are Unix seconds (`i64`).
- Offsets are seconds east of UTC (`i32`): Paris in winter is `3600`.
- No clock is read in this module; the caller passes `t`.

## Public items

```rust
pub struct Offset { pub offset_s: i32, pub abbr: String, pub next: Option<i64> }
pub struct Zone { pub name: String, /* private: times, kinds_at, kinds, rule */ }
pub enum Missing { Unknown, NoDatabase }

impl Zone {
    pub fn utc() -> Zone;
    pub fn parse(name: &str, bytes: &[u8]) -> Option<Zone>;
    pub fn posix(name: &str, text: &str) -> Option<Zone>;
    pub fn at(&self, t: i64) -> Offset;
}
pub fn valid_name(name: &str) -> bool;
pub fn database() -> PathBuf;
pub fn load(dir: &Path, name: &str) -> Result<Zone, Missing>;
pub fn local(dir: &Path, tz: Option<&str>, localtime: &Path) -> Zone;
pub fn days_from_civil(y: i64, m: u8, d: u8) -> i64;
pub fn civil_from_days(z: i64) -> (i64, u8, u8);
```

| item | semantics |
|---|---|
| `Offset.next` | the next instant at which the offset or the abbreviation changes; transitions that change neither are passed over (up to 1024 steps). `None`: no further change |
| `Missing::Unknown` | not a valid zone name, no such zone, not a regular TZif file, or unparsable |
| `Missing::NoDatabase` | the database directory cannot be resolved |
| `Zone::utc()` | name `UTC`, offset 0, abbreviation `UTC` |
| `Zone::parse` | TZif bytes; `None` on any malformation |
| `Zone::posix` | a POSIX TZ rule alone (`CET-1CEST,M3.5.0,M10.5.0/3`); `None` if invalid |
| `Zone::at(t)` | offset in force at `t` |
| `valid_name` | IANA name: 1 to 3 `/`-separated components, each 1 to 64 bytes of `[A-Za-z0-9._+-]`, none starting with `.` |
| `database()` | `$TZDIR` if absolute, else `/usr/share/zoneinfo` |
| `load(dir, name)` | read a zone from the database (below) |
| `local(dir, tz, localtime)` | the machine's zone (below) |
| `days_from_civil`, `civil_from_days` | days since 1970-01-01 to and from a proleptic Gregorian date (H. Hinnant's algorithms) |

## Lookup

`Zone::at(t)`:

1. With a rule and `t` at or after the last table transition (or no
   table): the rule decides.
2. Else the table: the kind of the last transition at or before `t`;
   before the first transition, the first kind (RFC 8536, 3.2).
3. Next change: the next table transition, else the rule's next
   transition; repeated until the kind differs.

POSIX rule evaluation: for the year of `t`, changes are computed for
the years `y - 1`, `y`, `y + 1` (start: local standard time; end: local
daylight time), sorted; the kind in force is the one of the last change
at or before `t`. Southern-hemisphere rules (summer across the new
year) work by this ordering.

## Parsing

TZif:

- Header 44 bytes, magic `TZif`, version byte `0` or `'2'..'9'`. Counts
  bounded: at most 256 types, 1024 abbreviation bytes, 65 536
  transitions.
- Version 2+: the v1 body is skipped and the 64-bit body read; the
  footer between newlines is a POSIX rule (empty footer: no rule).
  Version 1: 32-bit body, no rule.
- Rejected: an offset outside `-89 999..=93 599`, a transition index
  out of range, transition times not strictly increasing, any
  truncation.
- Leap-second, standard/wall and UT/local indicators are skipped.

POSIX TZ rule: `std offset [dst [offset] [,start[/time],end[/time]]]`.

| part | rule |
|---|---|
| abbreviation | 3 to 16 characters, `[A-Za-z]+` unquoted, or `<...>` quoted of `[A-Za-z0-9+-]` |
| offset | `[+-]hh[:mm[:ss]]`, hours ≤ 24, west positive (sign inverted to east) |
| dst offset | default: standard + 1 h |
| no `,start,end` | the glibc default `M3.2.0,M11.1.0` (United States) |
| date `Jn` | 1..=365, February 29 never counted |
| date `n` | 0..=365, February 29 counted |
| date `Mm.w.d` | day `d` (0 Sunday..6) of week `w` (1..5, 5 = last) of month `m` (1..12) |
| time | default 02:00; `[+-]hh[:mm[:ss]]`, hours ≤ 167 |

`;` is accepted in place of `,` before the dates. Invalid: `""`, `C`,
`CET` (no offset), a single date, month 13, offset hours > 24.

## Database access

`load(dir, name)`:

- `valid_name` fails → `Unknown` (rejects `..`, `/etc/passwd`,
  `a//b`, `Europe/.hidden`, NUL, four components, trailing space).
- `dir` cannot be canonicalised → `UTC` still loads (built in); any
  other name → `NoDatabase`.
- `dir/name` is canonicalised (links inside the database are
  followed); a path that leaves the database → `Unknown`.
- The file is opened with `O_NOFOLLOW | O_NONBLOCK`, must be a regular
  file of at most `MAX_FILE` (256 KiB); a directory or a non-TZif file
  (`zone.tab`) → `Unknown`.

`local(dir, tz, localtime)` (the caller passes `$TZ` and the path of
`/etc/localtime`):

1. `tz` present and non-empty (a leading `:` stripped):
   - starts with `/`: that file is read (same size and type rules);
     name = what follows `zoneinfo/` in the path, else `local`;
   - else a database name (`load`);
   - else a POSIX rule (name = the rule text);
   - none understood: UTC, as the C library does.
2. Else `localtime`: its link target gives the name (what follows
   `zoneinfo/`, else `local`); the file is read (regular, ≤ 256 KiB);
   unreadable or invalid → UTC.

## Users

- `ptyrc-server/src/hostio.rs`: `HostIo::zone(name)`; `local` is read
  again on every call (the machine's zone may change); other zones are
  cached (cache cleared when full). The tzdir is `zone::database()`.
  `driver/hostfn.rs` accepts `local` or a `valid_name` ([[server-hosted-apps]]).
- `ptyrc-box/src/hostfn.rs`: `Zones` preloads the database files
  (walking it with `valid_name`) and answers `get(name)` with the same
  rules as `load` ([[host-functions]]).
- `ptyrc-box/src/main.rs`: `days_from_civil` for dates.

## Tests

`zone.rs` unit tests: `the_calendar`, `a_posix_rule` (Paris, Sydney,
`<+0530>-5:30`, `EST5EDT`, invalid rules), `hostile_names`,
`the_database_knows_its_transitions` (needs `/usr/share/zoneinfo`;
skipped without), `as_date_tells` (cross-checks against `date(1)` when
present), `the_local_zone`. Run `cargo test -p ptyrc-core zone::`.

## See also

- [[host-functions]] — the guest-facing time and zone functions
- [[server-hosted-apps]] — host functions on the server side
- [[sdk-overview]] — what apps can ask of the host
- [[core-types]] — crate map
