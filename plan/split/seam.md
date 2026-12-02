# Split: the seam

`ptyrc-server` is where the two sides are one today. This file says
what leaves it, what stays, and the interface between.

## Today

Of 18 116 lines, about 5 000 are the app system, and `driver.rs`
(3 353) calls into them on every request:

```
dispatch -> nozzle flags -> attach to app -> auth -> verdict (grants)
         -> host functions -> own (params, limits, answer)
         -> lower (cut to a degree) -> engine
```

`Driver` holds their state beside its own: `asks`, `drawn`, `follow`,
`nozzles`, `pointable`, `given`, `hostio`, `writes`, `cuts`.

Modules that name `ptyrc-store`, `ptyrc-rules` or `ptyrc-probe`:
`apps`, `driver`, `files`, `grants`, `hostio`, `lower`, `permissions`,
`popup`, `rpc`, `storage`, `store`, `driver/{asks,heir,hostfn,nozzle,
own}`.

## Stays in ptyrc-server

- The loop, pty, host, signals, connections, bursts, colours, mouse,
  hands, keys, paging, tapes, replay, handoff.
- `Engine`, `ScreenEngine`, `PassThrough`, the protocol methods of the
  screen (`rpc.rs`, less its one use of `lower`).
- Focus, grab, the hide key (`veil`).
- The hotkey as a mechanism: two ctrl+t run `Config::hotkey`; `None` by
  default.
- **The bare process table** (`apps.rs`, reduced). Children the driver
  started and clients that connected; `app.list`, `start {argv, name,
  frame}`, `stop`, `pause`, `resume`, `restart`, `forget`; the
  environment `PTYRC_SESSION`, `PTYRC_SOCKET`, `PTYRC_APP`; the log;
  the events. An entry is a process, nothing more: no token, no
  `declares`, no `store`, no `result`, no grants. `apps.rs` has 89
  lines that name those, of 1 110.

## Leaves

To `confetti-driver`:

| what | from |
|---|---|
| identity, token, `auth`, `app.enrol` | `apps.rs`, `driver.rs`, `grants.rs` |
| the check of a request | `grants.rs`, `driver.rs` (`verdict`, `asker`) |
| declared, answered, `permissions.toml` | `permissions.rs` |
| the pop-up, starts held | `popup.rs`, `driver/asks.rs` |
| an app sees its own; its limits | `driver/own.rs` |
| answers cut to a degree | `lower.rs`, `driver.rs` (`cut_answer`, `cuts`) |
| the pointer told to an effect | `driver/nozzle.rs` |
| host functions: `clock.*`, `storage.*`, `file.*`, `probe.*`, `app.result` | `driver/hostfn.rs`, `hostio.rs`, `storage.rs`, `files.rs` |
| `app.start {store}`, the runner's command line | `store.rs` |
| `app.permissions`, the fields `declares`, `store`, `result` of app info | `driver.rs` (`app_call`) |

## The interface

One trait, given to `run` beside the engine. Every hook has a default
that changes nothing; `ptyrc run` passes none.

```rust
pub fn run(cfg: Config, engine: Box<dyn Engine>,
           layer: Box<dyn Layer>) -> Result<Exit, RunError>;

pub trait Layer {
    /// A connection, and its peer: pid, uid, process group.
    fn on_accept(&mut self, conn: ConnId, peer: Peer, lx: &mut Lx) {}
    fn on_disconnect(&mut self, conn: ConnId, lx: &mut Lx) {}

    /// A request, before the driver answers it. May change the
    /// params, answer in the driver's place, or hold it.
    fn before(&mut self, conn: ConnId, method: &str,
              params: &mut Value, lx: &mut Lx) -> Before { Before::Pass }

    /// Its answer, before it is written.
    fn after(&mut self, conn: ConnId, method: &str,
             answer: &mut Result<Value, RpcError>, lx: &mut Lx) {}

    /// An event on its way to a connection. False: not sent.
    fn on_event(&mut self, conn: ConnId, topic: &str,
                data: &mut Value) -> bool { true }

    /// The process table changed: started, exited, paused, forgotten.
    fn on_app(&mut self, app: u64, change: AppChange, lx: &mut Lx) {}

    /// Host keys, while the layer holds the keyboard (`Lx::modal`).
    fn on_keys(&mut self, bytes: &[u8], lx: &mut Lx) {}

    /// The host pointer moved, pressed, released.
    fn on_pointer(&mut self, report: mouse::Report, lx: &mut Lx) {}

    /// The frames changed.
    fn on_frames(&mut self, lx: &mut Lx) {}

    /// A descriptor to poll and a deadline: workers off the loop.
    fn wake_fd(&self) -> Option<BorrowedFd<'_>> { None }
    fn next_wake(&self) -> Option<Duration> { None }
    fn on_wake(&mut self, lx: &mut Lx) {}
}

pub enum Before {
    Pass,
    Answer(Result<Value, RpcError>),
    /// Answered later: `Lx::answer`, or `Lx::resume` to let it pass.
    Hold,
}
```

`Lx`, the driver as a layer sees it:

- `call(method, params)`: a request as the user's hand, not passed
  through the layer again. Engine and table alike.
- `answer(held, result)`, `resume(held)`: end a `Hold`.
- `send(conn, topic, data)`, `close(conn)`.
- `modal(Some(Modal))`, `modal(None)`: the driver's own box over every
  layer, and the host keyboard with it (`engine::Modal` exists).
- `spawn(argv, name, env)`: a child on the table with more environment
  (the token). Returns its id.
- `app_of(conn)`, `conns_of(app)`: the table's matching, by process
  group.
- `view_of(frame)`, `info()`, `now()`.

Each capability answers one thing that leaves:

| leaves | needs |
|---|---|
| `auth`, the check, host functions | `before` (`Answer`), `on_accept`, `app_of` |
| the pop-up before a start | `before` (`Hold`), `modal`, `on_keys`, `resume` |
| `app.start {store}` | `before` (`Answer`), `spawn` |
| own objects, cut answers | `before` (params), `after`, `on_event`, `view_of` |
| the pointer of an effect | `before`, `on_pointer`, `call` (`draw.update`) |
| the surface that follows its pane | `on_frames`, `call` |
| disk and `git` off the loop | `wake_fd`, `on_wake`, `answer` |
| token of a restart, entry gone | `on_app` |
| `declares`, `store`, `result` in app info | `after` on `app.*` |

The signatures settle in phase 1; the list of needs is from the code
and is the contract.

## Rules

- The layer never sees a request it made itself (`Lx::call`).
- A `batch` is passed call by call, as the check is today.
- Order of a request: `before`, the driver, `after`. Order of the loop
  is the driver's; a hook may not block.
- No hook: no cost. `ptyrc run` with no layer does not allocate for
  one.
- `ptyrc-server` keeps its rule: no `unsafe` but in `pty.rs`,
  `host.rs`. No async runtime either side.
- The seam is public API of `ptyrc2`: documented, covered by tests of
  its own (a layer that denies, one that holds, one that rewrites),
  shown in `examples/embed.rs`. Not a private door for confetti.

## What a plain session answers

- `auth`, `app.enrol`, `app.permissions`, `clock.*`, `storage.*`,
  `file.*`, `probe.*`: `unknown-method`.
- `app.start {store}`, `{declares}`: `bad-params`.
- `hello` names the layer when there is one: `"layer": "confetti"`.
  A client that needs the app system reads it there.

## Fallback

If the trait cannot carry the cut answers and the own objects without
the layer copying the driver's knowledge of every method, the second
line is: `ptyrc-server` keeps a generic **scope** per connection (the
frames and sprites it may name, the degree of what it reads), set by
the layer, enforced by the driver; the layer decides who has which
scope and why. More in ptyrc2, less in the trait; still no identity,
no permission file, no store below the line. Chosen in phase 1 after
the first two moves (`auth` and the check, then `own`), not before.
