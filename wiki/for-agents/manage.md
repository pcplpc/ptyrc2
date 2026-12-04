# ptyrc manage

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

`ptyrc manage` controls the apps of a session: the driver's app table
(`app.*` methods, [[apps-table]]). It has scriptable sub-verbs and an
interactive menu. The menu runs either on the caller's terminal (tty
front) or inside the session as a modal widget (overlay front); the
overlay is what the hotkey ctrl+t ctrl+t opens.

Sources: `rust/ptyrc-cli/src/manage/{mod,menu,ui,overlay,tty,catalog,favorites}.rs`,
`rust/ptyrc-cli/src/storeapp.rs`, `rust/ptyrc-server/src/hotkey.rs`,
`rust/ptyrc-server/src/driver.rs` (`hotkey_pressed`),
`rust/ptyrc-cli/tests/{manage,overlay,hotkey,focus}.rs`,
`scripts/e2e-manage.sh`, `plan/design.md` ("Hotkey", "`ptyrc manage`").

## Command line

```
ptyrc manage                        menu on a terminal; else `ls`
ptyrc manage --overlay              menu in a modal widget of the session
ptyrc manage ls
ptyrc manage start [--cmd] WORDS...
ptyrc manage stop    APP... | --all
ptyrc manage pause   APP... | --all
ptyrc manage resume  APP... | --all     (alias: unpause)
ptyrc manage restart APP [OPTION...]
ptyrc manage forget  APP... | --all
ptyrc manage move [--restart] APP FRAME
ptyrc manage frames
ptyrc manage log APP
```

No verb: when stdout is not a terminal and no `--overlay`, it is `ls`;
else `ui::interactive(common, overlay)`.

Examples: `ptyrc manage start bricks -a`, `ptyrc manage start --cmd
python3 mine.py`, `ptyrc manage pause --all`, `ptyrc manage move clock
idle`, `ptyrc manage restart 3 --speed 20`.

### APP words

`named(apps, word, wanted)`: a number is an id (exact, any state);
otherwise every app whose `label` equals the word and that `wanted`
accepts. `label(info)`: a store app → its `name`; an `argv` containing
`ptyrc-app` followed by a word → that word (`bricks`); else the
driver's `name`. None found: status 4 `no such app: W`, hint listing
`ID (label)` of the apps.

| verb | selection |
|---|---|
| `stop`, `pause`, `resume` | apps not exited |
| `forget` | exited apps |
| `restart` without options | live ones, else any of that name |
| `restart` with options, `move`, `log` | exactly one (`one`): live preferred over exited; several → status 2 naming ids |
| `--all` | all but `me` and managers (`is_manager`: name `manage`, or argv `ptyrc manage ...`) |

### Verbs

| verb | requests | notes |
|---|---|---|
| `ls` | `app.list` | `ID KIND STATE SINCE PID NAME ARGS`; `me` omitted; `STATE` is `exited N` for an exited app; to a terminal NAME/ARGS as glyphs only (`ptyrc_vt::glyphs_only`). Empty: stderr `ptyrc: no app`, status 0 |
| `start WORDS` | `app.start` | see [Starting an app](#starting-an-app) |
| `stop` | `app.stop {app}` each | waits until each is exited or gone, `END_WAIT` 5 s; past it status 1 `N app(s) did not end`. Driver: SIGTERM, SIGKILL after 2 s |
| `pause`, `resume` | `app.pause`, `app.resume` | pause freezes the app and hides what it draws ([[apps-table]]) |
| `forget` | `app.forget` | drops exited entries; printed as `gone` |
| `restart APP [OPTION...]` | `app.restart {app, argv?, name?, frame?}` | options given replace the old: `with_options` keeps `argv` up to the app name (or the program for a `--cmd` app) and appends them; waits for `runs` to increase and watches `START_WAIT` for an early end; 5 s bound, status 1 `not started again within 5 s` |
| `move [--restart] APP FRAME` | `app.move` or `frame.get` + `app.restart` | live when the app `moves` (state kept); else, or with `--restart`, checks the frame exists then restarts with `-f FRAME` substituted (`with_frame`) |
| `frames` | `frame.list`, `app.list` | `ID KIND SIZE KEY IDLE APPS`, non-inactive frames; `KEY` is the key else the preset; `APPS` labels of apps whose `frames` hold it |
| `log APP` | `app.list` | reads the file at `info.log`; to a terminal glyphs only, line ends kept; a client app has none → status 4; read error → status 5 |

Each verb that acts prints one line per app `ID NAME: STATE`
(`running`, `paused`, `exited N`, `gone`; live move: `ID NAME: frame
N`). `--json`: the app infos (`report`).

FRAME for `move`: an id or `raw`, `active`, `largest`, `quietest`,
`idle` (`menu::FRAME_NAMES`).

`with_frame(argv, frame)`: among the app's options, the first `-f X`,
`--frame X`, `--frame=X` or `-fX` is replaced by `-f FRAME`, others
dropped; none → `-f FRAME` appended. `frame_in(argv)`: the last such
value, sent as `frame` so the driver records it as the user's choice.

### Starting an app

`start_verb(common, cmd, words)`:

1. Without `--cmd`: a store app (`store_app(words[0])`, as `ptyrc app`
   resolves it, [[cli#`ptyrc app`]]) → `storeapp::start_params` (manifest
   options parsed; `--help` → status 2), then `start_with`. A native app
   hiding a store app prints the `note:` line first.
2. `--cmd`: `argv = words`, name = file name of `words[0]`.
3. Else `app_argv`: `[path of ptyrc-app, words...]`, name `words[0]`.
   `ptyrc-app` not found → 127.
4. `start(client, argv, name)` = `start_with(start_params(argv,
   name))`.

`start_params`: `{argv, name}`, plus `declares` when `declares(argv)`
answers, plus `frame` from `frame_in`. `declares(argv)` runs
`ptyrc-app --declares NAME ARGS...` (only when `argv[0]`'s file name is
`ptyrc-app`), stdin and stderr null, `DECLARES_WAIT` 2 s, killed past
it; a successful JSON object is the declaration; otherwise none and the
app holds the whole session ([[permissions]]).

`start_call` sends `app.start`, prints each `warnings[]` as `ptyrc:
warning: ...` (a store app granted without asking, no screen), returns
`result.app`. `start_with` then polls `app.list` every `LOOK_EVERY`
(25 ms) for `START_WAIT` (400 ms): an app exited with non-zero status
in that window is status 1 `app ID (NAME) ended at once, status N`,
hint the last non-blank log line as glyphs.

Constants (`manage/mod.rs`): `START_WAIT` 400 ms, `END_WAIT` 5 s,
`LOOK_EVERY` 25 ms, `DECLARES_WAIT` 2 s.

## Architecture of the menu

```
          keys (named as input.grab names them)
front ───────────────────────────────► Menu (menu.rs)
(tty.rs | overlay.rs)                  no clock, no I/O
   ▲          rows of styled Runs  ◄──  render(w, h)
   │                                    │ Vec<Action>
   │                                    ▼
   └──── Runner<B: Backend> (ui.rs) ── B = ui::Session (a Client) or a fake in tests
```

- `Menu` (`menu.rs`): state machine over a stack of `Screen`s;
  `key(&str) -> Vec<Action>`; `render(w, h) -> Vec<Row>` with exactly
  `h` rows of exactly `w` cells (min 8x3); inputs `apps(Vec<AppInfo>)`,
  `app(AppInfo)`, `frames(Vec<FrameInfo>)`, `catalog(Option<Catalog>)`,
  `favorites(Favorites)`, `note(text, bad)`, `log(id, lines)`.
- `Action`: `Start{name,args}`, `Stop(id)`, `Pause(id)`, `Resume(id)`,
  `Restart{id, argv: Option<Vec<String>>}`, `Forget(id)`,
  `Permissions(id)`, `Move{id, frame}`, `Highlight(Option<u64>)`,
  `Log(id)`, `Remember{name,args}`, `Session(name)`, `Quit`.
- `Backend` trait (`ui.rs`): `apps`, `frames`, `start(name,args) ->
  id`, `stop`, `pause`, `resume`, `restart(id, argv)`, `forget`,
  `permissions` (`app.permissions`: the driver's pop-up), `move_to`
  (`app.move`), `log` (last `LOG_LINES` = 200 lines of the log file),
  `highlight(frame)`, `remember(name,args)`.
- `Runner::key` applies actions; on success refreshes the table, selects
  an app just started, and watches it until `EARLY` (= 400 ms): if it
  exited non-zero the note line shows `LABEL: last log line` (`tick`).
  A refusal refreshes and shows `message: hint` on the note line.
  `Runner::event` handles topics `apps` (one info, else refresh) and
  `frames`. `beat()` refreshes once a second.
- `ui::Session::new` builds the catalog: `catalog::load()` plus
  `storeapp::catalog_apps(taken)` (installed and shipped store apps; an
  id clashing with a native name, or present twice, goes by its
  origin; help starts `store, TIER:`).
- `Backend::start` on `ui::Session`: a store app → `storeapp::
  start_params`; else `app_argv` + `start_params`; returns `app.id`.

### Overlay front (`overlay.rs`)

`ptyrc manage --overlay` (session from `-s`, else selection):

1. `widget.declare` four variants, tag `manage`, names `WxH`, inner
   sizes `SIZES = [(34,9), (48,13), (64,18), (78,22)]`.
2. `widget.show {tag: "manage", modal: true, border: "alert", prefer:
   "center", fill: 1.0, title: "manage"}` ([[modal-ask-focus]],
   [[widget-borders-layout]]).
3. `input.grab {}`: every key, escape ctrl+t.
4. Subscribe `apps frames widgets exit`.
5. Loop: render the size of the variant the driver placed and
   `widget.set {id, content: {cells}}` when it changed; wait for an
   event up to the next tick or `BEAT` (1 s).
6. Ends on: `exit`; an `input` event with `released` (ctrl+t);
   `Flow::Quit`/`Session`; the widget `gone`; connection closed.
7. Cleanup in order: highlight removed, `input.release`,
   `widget.hide`.

Highlight (overlay only, `Session::lights`): the selected frame of the
frames screens gets a sprite `draw.put {frame, anchor at 0,0 view,
content: rows of spaces, bg yellow, opaque, blend tint, layer front,
alpha 0.3}`; the previous one is removed.

`cells(rows)`: each run → `{"t", "fg"?, "bold"?, "dim"?, "inverse"?}`.

### Tty front (`tty.rs`)

- Needs stdin and stdout terminals, else status 2 `the menu needs a
  terminal`.
- `Term::open`: raw mode (`Host::terminal`), alternate screen, cursor
  hidden; restored on drop. Size capped at `MAX = (100, 30)`.
- Keys: bytes split by `ptyrc_server::key_len` and named by
  `key_name`, as the overlay receives them (`a`, `up`, `enter`,
  `space`, `backspace`, `ctrl+t`, `é`; a lone `ESC` is `esc`).
- No session given and several live (`Ambiguous`): `Menu::sessions`
  picker; enter chooses, esc/q leaves (status 0).
- Events come on a second connection (subscribes `apps frames exit`)
  through a channel, so calls never wait behind them. Session end:
  `ptyrc: the session ended: NAME`.
- Colours: `red`/`green`/`yellow` as SGR 31/32/33; bold 1, dim 2,
  inverse 7. Text passes `glyphs_only`.

## Menu screens and keys

Common: `↑`/`k`/`shift+tab` up, `↓`/`j`/`tab` down, `home`, `end`,
`pageup`/`pagedown` (5 rows); `esc`, `q`, `←`, `h` go back. `alt+X`
(esc and a key in one read) is treated as `esc` then `X`. A list
longer than the room shows `↑`/`↓` marks and a counter. The foot line
lists keys, dropping the least useful first, always keeping the way
back. The selected row is an inverse bar.

| screen | content | keys |
|---|---|---|
| `Main` | apps (manager excluded) by id: mark `●` running (green), `‖` paused (yellow), `○` ended (dim; red when status ≠ 0), label and args, state, since; then `start an app…` (with a catalog), `random app` (some app has `random` lists), `frames…` | `enter`/`→` actions or open; `s` start; `p`/`space` pause or resume; `r` restart; `e` restart with options; `x`/`delete` stop, or forget if exited; `m` move; `l` log; `g` permissions; `f` frames; `esc`/`q` quit |
| `Actions` | the acts valid for the app (below) | `enter`/`→`/`space` do; the act's letter |
| `Start` | catalog filtered by the typed text (name prefix, then name contains, then help contains; case ignored) | letters type (incl. `j k q h`); `↑↓` move; `backspace` edits; `esc`/`←` clears, then back; `enter` opens the form |
| `Form` | `▶ start NAME` (or `restart`), one row per option (`--frame` last), positionals, `more arguments` | flag: `space`/`enter`/`←→` toggle; count: `→` +1 (mod 10), `←` −1; choice: `→`/`←` cycle (incl. unset); value/words: `enter` edits, `enter`/`esc` ends, `backspace`/`delete` clears; `--frame` value opens the frame picker; submit row: `enter`/`space` |
| `Frames` | frames on screen, with a map of the screen from 48 columns; as a picker, also `raw active largest quietest idle` | `enter` on a frame: apps on it; in a picker: choose |
| `FrameApps` | apps whose `frames` contain it | `enter` actions |
| `Log` | last 200 log lines | `↑↓ jk`, page keys, `space` page down, `home`, `end`; `esc q ← h enter` back |
| `Sessions` | session names (tty picker) | `enter` choose, `esc`/`q` leave |

Acts per app (`Menu::acts`), by state and `child` (started by the
driver):

| state | child | acts |
|---|---|---|
| running | yes | pause, restart, options, move, stop |
| paused | yes | resume, restart, options, move, stop |
| running | no, `moves` | pause, move, stop |
| running | no | pause, stop |
| paused | no | resume, stop |
| exited/gone | yes | start again, start again with options, move, forget |
| exited/gone | no | — |

Plus `permissions…` (`g`) when the app `declares` and is not gone, and
`log` (`l`) when it has a log. Act letters: `p` pause/resume, `r`
restart, `e` options, `m` move, `x` stop/forget, `l` log, `g`
permissions. An invalid act writes the reason on the note line (e.g.
`started outside the driver: stop it, then start it here`).

Move: the picker opens on the app's current frame; its hint says
`moves live: state kept` (app `moves` and running) or `restarts there:
state lost`. Choosing yields `Action::Move` or `Action::Restart` with
`with_frame`.

Options form for a restart: filled from the running `argv`
(`Form::fill`); words not matching a catalog option go to `more
arguments`; a program that is not a catalog app (or not run by
`ptyrc-app`) has only that line.

`random app`: an app with `random` lists, never the one drawn last
(when more than one), xorshift64 seeded from the pid; arguments: its
favorite if any, else one of its `random` lists.

## Catalog

`catalog::load()`: runs `ptyrc-app --catalog` (found by `apps::program`,
stdin/stderr null), parses `{"apps":[{name, help, options:[{flags,
kind, choices, default, help}], positionals:[{name, help}], random:
[[arg...]], widgets}]}`. `kind`: `flag`, `count`, `choice`, `value`;
an unknown kind is skipped (its words fall into `more arguments`).
Numbers as defaults print without `.0`. No `ptyrc-app`, failure, or an
empty list → `None`: no `start an app…` row, `s` says `ptyrc-app was
not found`. The full catalog schema (incl. `reads`, `asks`):
[[client-apps-python]]. Test fixture: `rust/ptyrc-cli/tests/catalog.json`
(12 apps).

## Favorites

`favorites.rs`. File `$XDG_CONFIG_HOME/ptyrc/favorites.json`, else
`$HOME/.config/ptyrc/favorites.json` (a relative `XDG_CONFIG_HOME` or
`HOME` is ignored). Format `{"apps": {NAME: [ARG, ...]}}`; entries
that are not string lists are skipped.

- Read when the menu opens (`load`).
- Written on each submitted form of a catalog app (`Action::Remember`):
  re-read, entry replaced, written to `favorites.json.<pid>` then renamed.
  A `--frame` given as an id is left out (`Form::lasting`). A write
  failure is a note; the app starts anyway.
- A start form opens with the favorite; without one, `Form::first`
  sets `--all` (if the app has it) and `--front` for apps made of
  widgets.
- The `manage` sub-verbs neither read nor write favorites.

## Hotkey

Driver side (`ptyrc_server::hotkey`, `Driver::hotkey_pressed`): ctrl+t
(`0x14`) twice within `WINDOW` = 350 ms on the host keyboard, while no
key is grabbed, starts `Config::hotkey` as a child app named `manage`;
the pair again while it runs stops it (`app.stop`). A command that
fails to start rings the bell. Details: [[hotkey-focus-grab]].

CLI side: `hotkey_command()` = words of `$PTYRC_HOTKEY`, else
`[current_exe, "manage", "--overlay"]`. Set by `ptyrc run` (unless
`--no-hotkey`/`--transparent`) and `ptyrc tmux wrap`. The child gets
`PTYRC_SESSION`/`PTYRC_SOCKET` from the driver, so `--overlay` connects
to its own session. Inside the overlay ctrl+t is the grab's escape: it
releases and the menu closes.

When a widget asks for the keyboard, ctrl+t ctrl+t cycles focus through
the asking widgets first; past the last, the pair opens the manager
(`tests/focus.rs`).

## Tests

- `tests/manage.rs`: sub-verbs on a headless session with a stand-in
  client app.
- `tests/overlay.rs`: ctrl+t twice in a pty, menu keys, leaving.
- `tests/hotkey.rs`, `tests/focus.rs`.
- Unit tests in `manage/menu.rs` (`menu::tests::menu()` builds a menu on
  `catalog::sample()`), `overlay.rs`, `tty.rs`, `favorites.rs`,
  `catalog.rs`, `mod.rs` (glyph-only logs, shadow note).
- `scripts/e2e-manage.sh [--show]`: the menu in real tmux under `ptyrc
  tmux attach` (two private tmux servers; `host` stands for the
  terminal); private `XDG_RUNTIME_DIR`, `XDG_CONFIG_HOME` with a
  `permissions.toml` that pre-answers the pop-up. PASS/FAIL per check.

## See also

- [[apps-table]] — `app.*` on the driver: states, pause, move
- [[hotkey-focus-grab]] — the hotkey and grabs on the driver
- [[permissions]] — `declares`, enrolment, the pop-up
- [[client-apps-python]] — `ptyrc-app`, `--catalog`, `--declares`
- [[cli-store]] — store apps in `app` and the menu
- [[widgets]] — declare/show/set used by the overlay
