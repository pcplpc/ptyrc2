# Tapes and hands

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

Debug tools on a session. A **tape** is the session as the engine was fed: output bursts, typed bytes, resizes, colour changes, the exit, each with its time; a **replay** feeds a tape to the same engine behind the same socket, on the tape's clock. **Hands** are the ways input reaches the app beside the user's keyboard, and the rule that tells the user's own hands from the terminal's answers.

Sources: `rust/ptyrc-server/src/{record,player,hands}.rs`, `rust/ptyrc-server/src/driver.rs` (`start`, `start_replay`, `replay`, `play_tape`, `rewind`, `tape`, `now`, `read_burst`, `flush_pty`, `colors_changed`, `resize`, `pump_stdin`, `input_send`, `input_click`, `input_grab`, `finish`), `rust/ptyrc-cli/src/replay.rs`, `plan/design.md` ("Tools": Tapes, Hands).

## Tape format

`record.rs`. UTF-8 JSON, one object per line. `VERSION` = 2 is written; versions 1 and 2 are read (`VERSION_MIN` = 1).

Header (first non-empty line):

```
{"ptyrc":"tape","version":2,"size":[80,24],"argv":["less","f"],
 "presets":true,"host_colors":{"fg":"#e5e5e5","bg":"#000000"}}
```

| member | meaning |
|---|---|
| `ptyrc` | must be `"tape"` |
| `version` | 1 or 2; another: refused |
| `size` | `[cols, rows]` at start, each 1..=4096; required |
| `argv` | the wrapped command (strings kept, others dropped) |
| `host_colors` | v2: host default colours at start (`--host-fg`/`--host-bg`, else defaults) |
| `presets` | v2: per-app presets were on; absent: true |

Records, `t` in microseconds since the driver started, never decreasing:

| record | `Record` | written by |
|---|---|---|
| `{"t","o": text}` / `{"t","ob": base64}` | `Output(bytes)` | `Recorder::output`, each burst as given to the engine (`read_burst`) |
| `{"t","i": text}` / `{"t","ib": base64}` | `Input(bytes)` | `Recorder::input`, bytes written to the pty (`flush_pty`), only with `--record-input` |
| `{"t","size": [c,r]}` | `Resize(c, r)` | `Driver::resize` |
| `{"t","host_colors": {"fg","bg"}}` | `HostColors` | `Driver::colors_changed` (host answer or `session.colors`) |
| `{"t","exit": status}` | `Exit(i32)` | `Driver::finish` |

Text form when the bytes are valid UTF-8, base64 (`keys::base64_encode`) otherwise. A reader ignores unknown members and unknown records; empty lines are skipped. `Tape::parse` errors name the line: not JSON, no `t`, time going backwards, bad base64, bad size, bad colours.

`Recorder::create(path, header, input)`: the file is created mode 0600 (`start::private_file`). A failed write drops the file handle: the recording ends, the session goes on. API: `Recorder::{create, output, input, resize, host_colors, exit}`, `Tape::{load, parse, end}`, `Header { size, argv, host_colors, presets }`.

Recording: `ptyrc run --record FILE [--record-input] -- CMD` sets `Config::record`, `Config::record_input` ([[cli]]). Tapes in the repo hold no user name, host name or `/home` path; recorded by `scripts/record-tapes.sh` ([[scripts]]).

## Replay

`driver::replay(cfg, Replay, factory)` runs `Driver::start_replay`: the socket bound as for a live session, no pty (`SessionInfo::pid` 0), headless host, stdin closed, no app table (`app.*` is `bad-request`), no hotkey, the host worker started. Colours: options first, else the tape header (`tape_colors`).

`Replay { tape, speed, until, paused, hold }`:

| field | CLI (`ptyrc replay`) | meaning |
|---|---|---|
| `speed` | `--speed` (1) | tape seconds per second; 0: no waiting |
| `until` | `--until T` | pause when the tape clock reaches T |
| `paused` | `--step` | start paused |
| `hold` | `--hold` | pause at the end instead of ending |

### The player clock

`player::Player`, driven by `Driver::play_tape`:

- `now()`: tape time. Paused or fast (`speed == 0` or a seek/step in progress, `rush`): `base`; else `base + elapsed * speed`, capped at the mark.
- `step()` returns `Step::Feed(record)` for each record due (in fast mode the clock jumps to the record's time), `Step::Paused` at the mark (or at the end with `hold`), `Step::Done` at the end, `Step::Wait` otherwise.
- `due()`, `sleep_until(at)`: the loop sleeps in real time scaled by `speed`, or jumps the clock when fast. Engine deadlines (`next_wake`) are on the same clock: ticks happen at their deadlines, bursts at their recorded times, so a tape gives the same frames on any machine.
- `seek(to)`: run to `to` without waiting, then pause; `to` before now: rewind (`next = 0`, `rewound = true`).
- `step_records(n)`: seek to the time of the n-th next record; at the end: error "the tape is over".
- `play(speed)`, `pause()`, `status_json()`.

Feeding (`play_tape`): `Output` goes to `Engine::on_burst`; `Input` only to `paged()` (page keys and wheel told to the engine; nothing is typed); `Resize` to `Driver::resize`; `HostColors` learned then `colors_changed`; `Exit` sets the status. On `Paused`, the `tape.seek`/`tape.step` waiters are answered with the status; on `Done`, the session ends with the tape's exit status.

Rewind (`Driver::rewind`, when `take_rewound`): pending requests of the old engine (not tape waiters) are answered `not-usable` "the tape was rewound"; a focused widget's owner gets `input {released: "hidden"}`; a new engine from `factory`; size, colours, grab, partial keys reset; `on_start`, `on_host_colors`, then a `size` event. Sprites do not survive.

### Waits while paused

Paused, the clock stands still, and every driver timer with it. `screen.wait` is then held to the real clock: `Engine::stall_wake` returns the earliest real deadline; `on_stall` answers expired waits `{"matched": false}`. `stable_ms` and `idle` are measured in tape time: paused, they time out. Not paused, a wait times out in tape time.

### Methods and refusals

`tape.status`, `tape.play {speed}`, `tape.pause`, `tape.seek {t}`, `tape.step {records}`, `tape.quit` ([[rpc-methods#tape.*]]). `input.send` and `input.click` are `bad-request` "a replay takes no input". `session.info` carries `tape` (the status). `ptyrc tape` is the CLI over these ([[cli-verbs-tools]]).

### Snapshots and regression

`ptyrc replay FILE --snap [--at T,...]` and `--check SNAPS` compare what the session shows at tape times; held by `rust/ptyrc-cli/tests/tapes.rs` over `rust/ptyrc-cli/tests/tapes/` (less, tmux, vim, htop, ranger). The snapshot format and CLI are in [[cli-verbs-tools]].

## Hands of the user

`hands::Hands::touch(bytes) -> bool`: whether a read of the host keyboard holds something the user did (a key, a paste, a mouse report), as opposed to an answer of the terminal. When true, `Driver::pump_stdin` sets `active_at` (Unix ms), sent in `hello` and used by `-s auto` ([[protocol-wire#Session selection (client side)]]).

- Not the user (`is_answer`): CSI sequences ending `I`/`O` with no params (focus in/out); `R` with a `;` (cursor position report; shift+f3 is lost to it); `c`, `n`, `t`, `y` finals (device attributes, status, window reports, mode reports); any CSI whose params start `?`, `>`, `=`. A CSI starting `<` (SGR mouse) is the user.
- String answers (OSC, DCS, APC, PM: `ESC ]`, `ESC P`, `ESC _`, `ESC ^` followed by more bytes) up to BEL or ST are skipped; one cut by the read continues into the next read (`Hands::string`). `ESC ]` alone at the end of a read is alt+`]`, a key.
- Keys are split with `grab::key_len`.
- Never the user: `input.send` (with `host` or not), `ptyrc attach`, a headless session, a replay (`active_at` stays null).

## Other hands

Covered in detail elsewhere; the protocol surface is in [[rpc-methods#input.*]].

- `input.send {text, keys, bytes, paste, host}`: bytes queued to the pty (`type_in`), or with `host: true` fed through the host keyboard path (hotkey, focus, grab).
- `input.click {x, y, button, mods, count, to}`: encoded per the app's mouse mode (SGR 1006 or X10; press and release, press alone under mode 9 or for the wheel; a drag adds a move when the app follows drags) by `mouse::gesture`.
- `input.grab {keys, escape}` / `input.release`: one connection takes named keys (or all) of the host keyboard before the app; each taken key is an `input` event to it alone; the escape key (`ctrl+t` by default) releases. Keys typed by clients are never grabbed. See [[hotkey-focus-grab]].
- Host mouse: while `mouse` or `hover` is heard, the driver asks the host for reports (1002/1003 with 1006), takes reports on sprites out of the stream as events, and rewrites others in the app's mode or drops them. See [[input-keys-mouse]] and [[rpc-events]].
- `Config::apps` and the hotkey start child apps ([[apps-table]]).

## Tests

`rust/ptyrc-server/src/record.rs` (`round_trip`, `refusals`), `player.rs` (`fast_to_the_end`, `until_pauses_and_steps_go_on`, `a_seek_back_starts_again`, `step_from_a_paused_start_and_hold`, `real_time_sleeps_scaled`), `hands.rs` (`keys_pastes_and_the_mouse_are_the_user`, `answers_of_the_terminal_are_not`, `a_key_among_answers_is_seen`, `a_string_cut_by_a_read_ends_in_the_next`); end to end `rust/ptyrc-cli/tests/{tapes,tools,auto}.rs`, `python/ptyrc/tests/test_tools.py`.

## See also

- [[rpc-methods]] — `tape.*`, `input.*`
- [[driver-loop]] — the loop that reads bursts and sleeps on the player
- [[cli-verbs-tools]] — `ptyrc replay`, `ptyrc tape`, `snap`, `shot`, `attach`
- [[input-keys-mouse]] — key encoding, mouse reports
- [[hotkey-focus-grab]] — grab, hotkey, focus
- [[scripts]] — `scripts/record-tapes.sh`
