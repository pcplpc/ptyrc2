# Permissions

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

What an app may do and read in a session, from who asks to what is answered. Trust is the user, as in tmux: a connection without a token is the user's hand and holds the whole session. An app started by the driver (or enrolled) presents a token; when it declared permissions, every request it makes is checked against what the user granted, and its answers are cut to the degree of the screen it holds.

Sources: `rust/ptyrc-server/src/{permissions,grants,lower,apps}.rs`, `rust/ptyrc-server/src/driver.rs` (`auth`, `asker`, `verdict`, `dispatch_checked`, `cut_answer`, `cut_of`, `grant`, `resolved`, `unasked`, `subscribe`, `ear`, `asks_host_mouse`), `rust/ptyrc-server/src/driver/{asks,own}.rs`, `rust/ptyrc-server/src/popup.rs`, `rust/ptyrc-rules/src/{grants,lower}.rs`, `plan/design.md` ("Protocol", Permissions), `plan/notes-app-permissions.md`, `plan/store-model.md` (Permissions).

## Vocabulary

- **Identity** (`grants::Identity`): `Native(name)` keyed `native/NAME` (a child, `NAME` its table name), or `Store(origin)` keyed by the origin (`host/owner/repo[#path]`). `Identity::key()` is the key of `permissions.toml` and of storage.
- **Permission** (`ptyrc_rules::grants::Permission`, 22): `layout`, `shape`, `words`, `text`, `front-widget`, `front`, `screen-wide`, `keys-arrows`, `keys-grab`, `keys-read`, `keys-send`, `pointer`, `clicks`, `clicks-grab`, `clock`, `storage`, `files`, `files-write`, `probe-git`, `probe-system`, `limit-memory`, `limit-time`. `Permission::{ALL, name, parse, degree}`.
- **Degree** (`Degree`): the ladder `None < Layout < Shape < Words < Text`. The four screen permissions are degrees.
- **Grants** (`Grants`): `whole` (the whole session, closed methods included) or a set `held`, plus `words` (the declared words, when `words` is held) and `hand` (the user's words and patterns, given at start). `Grants::whole()`, `Grants::of(set)`, `narrowed()`, `holds(p)`, `degree()` (highest held; `Text` when whole), `cut()` (`Some(degree)` when narrowed and below `Text`).
- **Gate** (`Gate`): `Open`, `Read(Degree)`, `Needs(Permission)`, `Lowered(Permission)`, `Never`.
- **Verdict** (`Verdict`): `Allow`, `Lower(Degree)`, `Denied(Why)`; `Why`: `Lacks(p)`, `Never`, `Unlisted`, `Gone`.

The rules (table, check, cuts) are in `ptyrc-rules`, shared with the headless runner `ptyrc-box`; the server re-exports them (`grants.rs`, `lower.rs`) and adds identities, surfaces and errors. Crate-level details: [[rules]].

## Who asks

```
child spawned with PTYRC_TOKEN ──connect──> accept: Apps::attach by process group
                                             │  (conn in app.conns, hello cut if app below text)
                                             v
                               first request: auth {token}
                                             │  Apps::auth: conn already of that app,
                                             │  token equal (constant-time), app live
                                   ok ───────┴────── no
                      Conn::app = id                  denied, connection closed
                      every request checked
```

- The token: 128 bits hex, one per run of a child, `PTYRC_TOKEN` in its environment; a restart makes another; an exited child has none. Compared by `apps::same` (no early exit).
- The token alone is not enough: `Apps::auth` accepts it only for a connection already attached to that app by its peer (process group of a child; pid or group leader of an enrolled process). A token read by another process is useless.
- `auth` must be the first request, not in a batch: else `bad-request`. Answer `{"app": id, "identity": key}`.
- Foreground apps (`app.enrol`, `ptyrc app NAME`): the asking process is entered with a token, bound to its pid; it must present it within `ENROL_WITHIN` = 30 s, after which it is accepted for the life of the process (`Enrolment::{Waits, Bound, Lapsed}`).
- A connection without `auth` is the user's: never checked, even from a child. The token holds a careless app; only the sandbox ([[box-overview]]) holds a hostile one.
- A connection bound to an app that left the table: every request `denied` (`Why::Gone`).
- Client side: `session::token_for(path)` presents `$PTYRC_TOKEN` only on `$PTYRC_SOCKET` ([[protocol-wire#Session selection (client side)]]).

## Declaring

`permissions::Declared { permissions: BTreeMap<Permission, String /* reason */>, words, limits: Vec<(String, u64)>, hand: Hand }`.

- Native: `declares` of `app.start`, `app.enrol`, `app.restart`: `{"permissions": {NAME: REASON}, "words": [WORD]}`, both optional (`Declared::from_wire`; another member, an unknown name, a non-string reason: `bad-params`). Absent: the app holds the whole session (`Apps::grant(id, None)`). Launchers obtain it from `ptyrc-app --declares`.
- Store: from the manifest (`store::declared`): `[permissions]` entries asked for this run (an option's `needs` only when the option is given), the words of a permission, each `[limits]` entry as `limit-memory` or `limit-time` with an empty reason; the user's `word`/`pattern` options go to `hand`. Unknown names are not held and noted in the app's log. A store app never holds the whole session: nothing declared is the default profile.
- The hotkey's child and `Config::apps` without declaration hold the whole session.

## The file

`permissions.toml` in `permissions::dir()`: `$XDG_CONFIG_HOME/ptyrc`, else `$HOME/.config/ptyrc` (a relative path is ignored).

```toml
# Written by the ptyrc driver: the answers of each app.

[app."native/flower"]
allow = ["shape", "words"]
deny = ["text"]
```

- Parser (`permissions::parse`): only this form: `[app."KEY"]` tables, `allow`/`deny` as one-line arrays of TOML basic strings, `#` comments. Anything else (another table, member, unknown name, malformed line) is ignored with a warning line `permissions.toml:N: ..., ignored`, written into the app's log. A permission both allowed and denied is denied.
- `load(dir) -> (Answers, Vec<String>)`: missing file is empty; unreadable file is empty plus one warning.
- Writer: `remember(dir, key, entry)` re-reads the file then `save`s: directory made 0700 (fixed to 0700 if open), a temp `.permissions.toml.<pid>.<n>` created 0600 `O_EXCL`, written, `fsync`ed, renamed over. Only the driver writes it (from the pop-up).

## Resolving a start

`permissions::resolve(declared, entry, headless) -> Resolved { grants, missing }`:

1. For each declared permission: denied in the file: not held; allowed: held; neither: `missing`, held only when `headless`.
2. `ladder`: a screen degree is held only with every declared degree below it; a no to a degree removes those above.
3. `words` held: `grants.words = declared.words`. `grants.hand = declared.hand`.

What is not declared is never held. The driver calls it through `Driver::resolved(key, declared, headless, given)`, where `given` is the pop-up's answers when the start went through it, else the file's entry for `key`.

Headless (`!Driver::can_ask()`: `--headless`, no interactive host, or stdin closed): missing permissions are granted as declared, nothing is written; for a store app the answer carries `"warnings": ["no screen to ask: granted as declared: ..."]` and the line goes to its log (`unasked`).

## The pop-up

The driver's own modal screen, shown between a start and its spawn when a permission has no answer and a screen can be shown. Code: `driver/asks.rs` (flow), `popup.rs` (`Ask`, rendering, keys; see [[hotkey-focus-grab]]).

- `ask_first(conn, method, params, in_batch)`: `app.permissions` always goes to `review`; `app.start {store}`, `app.start {declares}`, `app.enrol`, `app.restart {declares}` resolve against the file; nothing missing or no screen: `Ok(false)` and `app_call` serves at once; else `fits` then `hold`.
- `fits`: in a batch: `bad-request`; the screen smaller than `popup::MIN_SIZE` = 24x8: `not-usable`, hint "enlarge the terminal".
- `hold`: queued (`Driver::asks`, a `VecDeque<Asking>`); the request is pending. `show_ask` shows the first; a queued start whose answers were given meanwhile proceeds unshown. Shown through `Engine::modal`: above every layer, the scene hidden while it is.
- Keys: only real host keyboard bytes (`host_or_ask`); `input.send` never reaches it, `{host}` included; pastes dropped. `↑↓`/`jk`, `home`, `end`, space ticks; unticking a degree unticks those above, ticking one ticks those below. Each permission is shown in plain words with a colour (`popup::told`; the same colours as `ptyrc_store::manifest::COLOURS`): plain permissions start ticked; red (`text`, `keys-grab`, `keys-read`, `keys-send`, `clicks`, `clicks-grab`, `files-write`) and amber (`front`, `screen-wide`, `keys-arrows`) start unticked.
- enter (`Outcome::Answered(entry)`): `remember` (failure noted in the app's log, the start proceeds), then `go_on`: the request is replayed through `app_call` with `Driver::given = entry`. esc (`Outcome::Cancelled`): `cancelled` ("cancelled: not started" / "nothing changed"), nothing written.
- `app.permissions {app}` (`review`): the same screen with every declared permission, ticked from the file. Unknown id or app without declaration: `not-usable`; no screen: `not-usable`. On enter: written, grants set at once (`Apps::grant`), topics and host mouse refreshed; answer `{"app": INFO}`.

## The check

`Driver::verdict(conn, method, params)`: the user's connection `Allow`; else `grants::check(identity, grants, method, params)` = `ptyrc_rules::grants::judge(grants, gate(method, params))`:

| gate | whole | held | not held |
|---|---|---|---|
| unlisted | Allow | — | Denied(Unlisted) |
| `Open` | Allow | Allow | Allow |
| `Read(d)` | Allow | Allow when degree >= d | Lower(degree held) |
| `Needs(p)` | Allow | Allow | Denied(Lacks(p)) |
| `Lowered(p)` | Allow | Allow | Lower(None) |
| `Never` | Allow | Denied(Never) | Denied(Never) |

`gate` refines by params: `screen.shape` with non-empty `words` is `Read(Words)`; `screen.wait` without `pattern` is `Read(Shape)`; `input.send` other than `keys` of moves alone is `Never`; `input.grab` of only non-text keys is `Needs(keys-arrows)`, else `Needs(keys-grab)`; `widget.show {modal: true}` is `Needs(keys-grab)`. The full method table is in [[rpc-methods]] (gate column).

Denied: `grants::denied(what, why)`: `denied`, message `<method>: denied`, hint naming the permission, "closed to apps...", "not open to apps", or "the app of this connection has left the table".

Topics (`check_topic`): `Lacks` becomes `Lower` (subscribed, silent); `Never` (`apps`) is `denied`. Each event is re-checked per connection (`ear`).

Topic gates: `screen`, `cursor`, `text`, `idle`, `colors`: read:shape; `frames`: read:layout; `input`: needs:keys-read; `draw`, `mouse`, `hover`, `size`, `widgets`, `move`, `exit`: open; `apps`: never.

## The cut answers

For an app that holds less than `text` (`cut_of`), `Driver::cut_answer` asks `lower::plan(method, params, degree, words, hand, read_frame)`:

- `Plan::Pass`: answered as asked (but a method the table lowered and `plan` does not know: `denied`, fail closed).
- `Plan::Answer(v)`: answered without the engine, `v` plus `"degree": NAME`.
- `Plan::Ask(method, params, cut)`: the engine is asked a lesser request; `Cut::apply(answer, degree)` builds the answer from the members known. A pending one is cut when completed (`Driver::cuts`).

Then, below `shape`, frame cells are told unscrolled (`lower::unscrolled`); below `layout`, everything is told relative to its one frame, the surface, as frame 0 (`lower::on_surface`); errors lose `no-frame`/`no-sprite` hints (`lower::scrub`). Summary of answers:

| asked | held | answered |
|---|---|---|
| `screen.text`, `screen.cells` | shape, words | rows of `screen.shape` with words held; cells one unstyled run a row |
| `screen.text`, `.cells`, `.shape` | below shape | empty lines, size and rect |
| `frame.text` | shape, words | each line as its shape (`lower::mask`) |
| `frame.text` | below shape | `{"lines": [], "y0": 0}` |
| `frame.heat` | below shape | all cold |
| `frame.idle`, `screen.wait` without pattern | below shape | idle, matched at once |
| `screen.cursor` | below shape | invisible at 0,0, no frame, empty trail |
| `screen.find`, `screen.wait {pattern}` | words | a held word, literal, whole, case ignored |
| the same | below words | no match; a wait answers at once `matched` false (true with `gone`) |
| `frame.list`, `frame.get` | layout+ | `key`, `support` null |
| any `frame` | below layout | the surface, told as frame 0 |
| `session.info`, `hello` | below text | `protocol`, `server`, `size`, `headless`; `host_colors` from shape |

User-given words and patterns (`hand`) are found at any degree. Full rules: [[rules]] and `plan/design.md` (The cut answers).

## Its own

`Driver::own(conn)` is `Some(Own)` for a connection bound to a narrowed app (a store app, or a native app that declared). `driver/own.rs`:

- Lists cut to its own: `app.list` its entry; `draw.list`, `widget.list` items whose `owner` is one of its connections; `widgets` events and snapshots likewise.
- By id (`draw.update`, `draw.remove`, `draw.ext {id}`): a sprite not put by its connections (`Driver::drawn`) is `no-sprite`.
- `draw.clear {all}`: `all` dropped. `screen.text`/`screen.cells {sprites}`: `owners` set to its connections.
- Below `layout`: `frame` of any request becomes its surface (or 0); below `shape`, names resolved by the cursor or heat (`active`, `quietest`, `idle`) become raw. A frame gone: draws go to `NOWHERE`, not refused.
- Reserved looks lowered, not refused: border `alert` or double lines on a background become `plain`; a non-store app's `hud`/z>=100 layer or layerless modal becomes 99.
- Store apps besides: band, surface, limits ([[server-hosted-apps#Store apps under the driver]]).

## The pointer

`emit_pointer(topic, data, also, engine)` for each `mouse`/`hover` report on a sprite and each leave:

- The user's connection or a whole-session app: hears and takes.
- A narrowed app: hears and takes on its own widget or its own sprite in front (layer > 0); elsewhere hears with `clicks` (`mouse`) or `pointer` (`hover`), and takes only with `clicks-grab` too.
- A leave goes to those told the last `hover` plus those holding `pointer`.
- Cells told as the app may know them (`pointer_told`): unscrolled below `shape`, on the surface below `layout`, in its widget's cells for `surface = "widget"` below `layout` (not told when none is placed).
- `asks_host_mouse`: a narrowed app's `mouse`/`hover` subscription turns the host mouse on only with `clicks`/`pointer`, or once it showed a widget or put a sprite in front (`Driver::pointable`).

## Keys

Keys of its focused widget and of its grab come without a topic; the `input` topic (every key) needs `keys-read`; a grab needs `keys-arrows` or `keys-grab` by its keys; a modal needs `keys-grab`; `input.send` needs `keys-send` and only for moves.

## Tests

`rust/ptyrc-server/src/permissions.rs` (parse, render, resolve, ladder), `grants.rs` (`every_method_and_topic_is_listed_once`, `denied_names_the_permission`), `rust/ptyrc-rules/src/{grants,lower}.rs`, `rust/ptyrc-server/src/driver/own.rs`; end to end `rust/ptyrc-cli/tests/popup.rs` (pop-up on a pty), `hostfn.rs` (`not_held_lowered_or_denied`), `storeapp.rs`; `python/ptyrc/tests/test_degrees.py`.

## Divergences

- `plan/notes-app-permissions.md` opens with "Not done"; the mechanism it describes is implemented (it defers to `plan/store-model.md`).
- `plan/design.md` says of the store identity "its origin (not made yet)"; the code makes and uses `Identity::Store(origin)`.
- `plan/design.md` (The pop-up) lists the red permissions without `keys-send`; `popup::told` and `COLOURS` make it red.

## See also

- [[rules]] — `ptyrc-rules`: the table, `lower`, `surface`, `nozzle`
- [[apps-table]] — tokens, enrolment, grants on the entry
- [[server-hosted-apps]] — store apps: band, surface, limits, heirs
- [[rpc-methods]] — the gate of every method
- [[storage-files]] — `storage`, `files`, `files-write`
- [[hotkey-focus-grab]] — `popup.rs`, grabs and focus
