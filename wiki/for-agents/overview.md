# Overview

> Frozen on 2026-12-04 for the split: no longer follows the code (`plan/split/README.md`, decision 10).

ptyrc2, the pty remote controller: a driver wraps a terminal program in a
pseudo-terminal, keeps a model of its screen, draws on top of it without
disturbing it, and serves a socket protocol through which other programs
read the screen, draw and type. Selenium for terminals, plus animations
and small tools ("head-up displays") over any TUI.

Sources: `README.md`, `AGENTS.md`, `plan/intent.md`, `plan/design.md`
(Layout, Vocabulary, Rendering), `Cargo.toml`, `pyproject.toml`,
`rust/*/src/lib.rs`.

## What it does

Goals, in the owner's order (`plan/intent.md`):

1. Read the screen of a wrapped pty: plain text, styles, cursor, find,
   grep, keyword coordinates ([[frames]], [[rpc-methods]]).
2. Draw on it: sprites, animations, effects (confetti, rain, sand,
   snow), widgets; placed where the screen is calm ([[scene]],
   [[heatmap]], [[widgets]]).
3. Expose remote-control handles: send text and keys, wait for text,
   grab keys, click, take a picture, record and replay a session
   ([[cli]], [[tapes-hands]]).

Constraints that shape every module:

- Pass-through rendering: the wrapped program's bytes reach the real
  terminal unmodified; the driver injects only minimal repairs, and none
  when nothing is drawn ([[rendering-repair]]).
- App-agnostic core: nothing in `rust/` names a program; per-program
  knowledge lives in `plugins/tui-support/` ([[tui-support]]).
- Animations run in the driver (native effects), not over the socket.
- No clock in `ptyrc-vt` and `ptyrc-core`: time is an argument; tests are
  deterministic.

## The pieces

| piece | kind | role | page |
|---|---|---|---|
| `ptyrc` (`rust/ptyrc-cli`) | binary | every verb: `run`, `app`, `text`, `draw`, `manage`, `tmux`, `store`, `dev`... | [[cli]] |
| `ptyrc-server` | lib | the driver: pty, event loop, socket, RPC | [[server-overview]] |
| `ptyrc-vt` | lib | terminal emulator and repair painter | [[vt-emulator]] |
| `ptyrc-core` | lib | frames, heatmap, scene, widgets, plugin traits | [[frames]], [[scene]] |
| `ptyrc-proto` | lib | wire format, session discovery, blocking client | [[protocol-wire]] |
| `ptyrc-rules` | lib | permission rules shared by driver and box | [[rules]] |
| `ptyrc-box` | lib + binary | sandboxed WebAssembly runner of store apps | [[box-overview]] |
| `ptyrc-store` | lib | store apps: manifest, fetch, build, install, registry | [[store-overview]] |
| `ptyrc-probe` | lib | `probe.git`, `probe.system` | [[probe]] |
| `plugins/tui-support/*` | Rust crates | per-program presets (tmux, vim, ranger, htop, glances, agent-tui) | [[tui-support]] |
| `plugins/draw-ext/*` | Rust crates | draw functions and effects (shapes, bigtext, rain, sand, snow, borders) | [[draw-ext]] |
| `python/ptyrc` | Python package | the pilot library, `import ptyrc`; `ptyrc-python` | [[python-client]], [[python-pilot]] |
| `plugins/client-apps/python` | Python package `ptyrc-apps` | the native client apps; `ptyrc-app` | [[client-apps-python]] |
| `plugins/store-apps/*` | store apps | the shipped sandboxed apps (JS or Rust to wasm) | [[store-apps]] |
| `sdk/` | SDKs | app SDKs (JS, Rust), template, `PROTOCOL.md` | [[sdk-overview]] |
| `registry/` | data | the store's registry of pointers | [[registry]] |

The full crate graph is in [[architecture]]; the directory map in
[[repository-layout]].

## The run-time picture

```
 host terminal (the user's)
      ^  | keys, mouse, replies
      |  v
 +----------------- ptyrc run (driver) -----------------+
 | host Vt  <- repair --  scene/widgets <- frames <- app Vt |
 +-----------^---------------------------------|-----------+
   socket    |                                  | pty
   $XDG_RUNTIME_DIR/ptyrc/<session>.sock        v
   |      |       |                       wrapped program
 ptyrc  ptyrc-app  ptyrc-box (store app)   (vim, tmux, htop...)
 verbs  (Python)   (wasm guest)
```

- `ptyrc run CMD` starts a driver. The driver owns the pty of `CMD`
  and sits between it and the host terminal ([[driver-loop]]).
- Clients ("pilots") connect to the session socket and speak JSON
  lines: the CLI verbs, the Python pilot, the client apps, the store
  app runner ([[protocol-wire]]).
- `ctrl+t ctrl+t` on the host keyboard opens the manager
  (`ptyrc manage --overlay`) in a modal widget ([[manage]],
  [[hotkey-focus-grab]]).
- `ptyrc tmux attach` puts a driver under a running tmux session
  ([[tmux]]).

## Typical commands

```sh
ptyrc run vim ~/.vimrc               # terminal 1: a driver around vim
ptyrc app confetti                   # terminal 2: a client app
ptyrc text; ptyrc find PATTERN       # read the screen
ptyrc draw text --auto top-right 'hi'   # draw; sprites persist
ptyrc run --headless --size 80x24 -- sh   # no host terminal (tests)
ptyrc store ls -a                    # store apps
```

## Where to go next

- Modify the code: [[architecture]], [[conventions]], [[build-test-lint]],
  [[testing]].
- Write an app: [[writing-an-app]], [[sdk-overview]], [[python-pilot]].
- Vocabulary: [[glossary]].
- The documents that bind the design: [[plan-documents]].

## See also

- [[architecture]] — crates, processes and data flow in detail
- [[glossary]] — every project term
- [[gallery]] — the shipped apps as a user sees them
