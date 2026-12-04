# Divergences

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

Where a document of the repository and the code disagree, as found when
this wiki was written (2026-11-30). The code holds; each entry names the
page that details it. Remove an entry when the document or the code is
fixed.

Sources: the `## Divergences` section of each page.

## AGENTS.md and rules

- `AGENTS.md` allows `unsafe` in one module of `ptyrc-box` (a cache of
  the compiled interpreter). `ptyrc-box` has no `unsafe`: the cache is
  in memory, per process; the on-disk cache is not implemented. The
  only `unsafe` is in `ptyrc-server` (`pty.rs`, `host.rs`).
  [[box-engine]], [[server-overview]]
- `plan/sessions/20112026-01-store/rules.md` prescribes
  `git commit -- PATHS`; `AGENTS.md` forbids it. [[conventions]]
- `rust/ptyrc-cli/src/manage/tests.rs` is a 1-byte file with no SPDX
  header. [[conventions]]

## plan/design.md

Layout and tests:

- `ptyrc-box` is called a `bin`; it is a library and a binary. The
  dependency sketch is incomplete. [[architecture]]
- `scripts/e2e-tmux.sh` is named; it does not exist. [[testing]]
- Vocabulary defines "app" as the wrapped program; everything else uses
  it for client programs. [[glossary]]

Emulator and frames:

- `same_state` also compares the scroll margins. [[vt-emulator]]
- Change detection runs splice before horizontal scroll and has a
  diagonal-scroll step; `settle_ms` has no enforced range; the event
  `forgotten` is unlisted; activity is not an EWMA.
  [[frames-raw-extended]], [[frames]], [[frames-dynamic]]

Scene and widgets:

- Frame names `active`, `largest`, `quietest`, `idle` resolve at the
  first tick that can answer, not at `add` / `widget.show`. [[scene]],
  [[widgets]]
- `Scene::clear` returns the number removed; widget info has `asks` and
  `focused`. [[scene]], [[widgets]]

Driver and protocol:

- `--transparent`: the driver itself coalesces and asks host colours;
  the CLI turns both off. [[driver-loop]]
- `timeout` is never sent by the server; an expired `screen.wait`
  answers `{"matched": false}`. [[protocol-wire]]
- `hello` also carries `driver_pid`, `headless`, `active_at`,
  `host_colors`; `session.info` also `exited`, `focus`; app info also
  `declares`, `store`. [[rpc-methods]], [[apps-table]]
- `app.permissions` on an unknown id answers `not-usable`, the other
  `app.*` methods `no-sprite`. [[rpc-methods]]
- The store identity exists (`Identity::Store`); `keys-send` is red in
  the pop-up. [[permissions]]

CLI:

- `ptyrc app` on a store app also waits for `ptyrc-box: init done`
  (up to 60 s). [[cli-store]]
- `store ls -a`, `store ls -r NAME`, `-v` on `store add` / `update`
  exist. [[cli-store]]
- Statuses 126 and 127 are not `run`-only; the codes `timeout`,
  `denied`, `cancelled`, `no-file` (status 4) are unlisted. [[errors]]

Python:

- `Pilot.spawn` has no `headless` parameter; `snow` defaults to frame
  `raw`; `ask` and `confetti` take no `seconds`; a `Form` step shows
  its count as a mark on the question row; `Dialog` and
  `Deck.interact` take `escape` / `close`. [[python-pilot]],
  [[python-ui-widgets]], [[client-apps-python]]

## Other documents

- `plan/notes-app-permissions.md` opens with "Not done"; it is done.
  [[permissions]]
- `plan/.../design/host-functions.md`: a headless file write also needs
  the handle's write flag. `deck-api.md`: headless `batch` and
  `widget.ask` are served. [[box-headless]]
- `rust/ptyrc-box`: `Guest::load` refuses only an export named
  `_start`; `profile.rs` installs three seccomp filters, its module doc
  says two; the README lists `PR_SET_NO_NEW_PRIVS`, which `profile.rs`
  does not call itself. [[box-engine]], [[box-profile-assets]]
- `rust/ptyrc-store`: `rustc` runs three times, not two; the build
  environment keeps `TMPDIR`; `ErrorKind::Unsupported` is never
  constructed; the seed of `random` is described two ways.
  [[store-build]], [[store-overview]], [[app-manifest]]
- `registry/README.md`: `tested` is not checked against the app's
  author. `registry/API.md`: the client sends no `If-None-Match`,
  ignores `vetted`; the example permission `keys` does not exist.
  [[registry]]
- `sdk/js/README.md` says nine imports; there are ten. `ptyrc.d.ts`:
  `Canvas.set` writes one cell for a wide glyph, the runner skips the
  next. The `ptyrc-app` README omits `clock::wall_of`, `File.child`,
  `deck::SHOW`, `deck::Sizes`. [[sdk-js]], [[sdk-rust]]
- `python/ptyrc/README.md` omits `shape` and `widgets` from the
  readers filled in a batch; `shell.py` omits `PTYRC_SOCKET`; the
  client-apps `pyproject.toml` lists 25 apps of 28. [[python-pilot]],
  [[python-client]], [[client-apps-python]]
- `plugins/tui-support/agent-tui`: a bench message names
  `ptyrc-tui-agent-tui`; the package is `ptyrc-tui-agent`.
  [[tui-support]]
- `plugins/store-apps/README.md` mentions a tree's `test.sh`; no store
  app has one. [[store-apps]]
- `GALLERY.md`: the snow image has alt text "sand";
  `doc/screenshot-monitor.jpg` is unused; the media and
  `scripts/demo-apps.sh` show the Python twins. [[gallery]]

## Not established

- How shipped app trees reach `<data>/ptyrc/shipped/` on an installed
  system: `scripts/install.sh` does not copy them. [[store-apps]]
- How the `doc/` media are recorded. [[gallery]]
- Whether the Rust module build is byte-for-byte reproducible.
  [[store-build]]

## See also

- [[plan-documents]] — which document is authoritative for what
- [[index]] — all pages
