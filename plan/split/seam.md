# Split: the seam

`ptyrc-server` is where the two sides are one today. This file says
what stays, what leaves, and the interface between. Evidence, with
`file:line`: `temp/split-review/seam.md`.

## Today

Of 18 116 lines, about 5 400 are the app system, and `driver.rs`
(3 353) calls into them on every request:

```
dispatch -> nozzle flags -> attach to app -> auth -> verdict (grants)
         -> host functions -> own (params, limits, answer)
         -> lower (cut to a degree) -> engine
```

`Driver` holds their state beside its own: `asks`, `drawn`, `follow`,
`nozzles`, `pointable`, `given`, `hostio`, `writes`, `cuts`.

## Stays in ptyrc-server

- The loop, pty, host, signals, connections, bursts, colours, mouse,
  hands, keys, paging, tapes, replay, handoff.
- `ScreenEngine`, `PassThrough`, the protocol methods of the screen.
- Focus, grab, the hide key.
- The hotkey as a mechanism: two ctrl+t run `Config::hotkey`, `None`
  by default.
- **The bare process table** (`apps.rs`, reduced). It keeps: children
  started (`start`, `stop`, `pause`, `resume`, `restart`, `forget`,
  kill after 2 s, the last 16 exited); clients entered at their first
  request, matched by process group; the log; `PTYRC_SESSION`,
  `PTYRC_SOCKET`, `PTYRC_APP`; the topic `apps`. It gains an
  environment per entry, applied at each spawn.
- A bare `app.move {app, frame}`: `move` is told to the connections
  subscribed to it.

## Leaves, to `confetti-driver`

| what | from |
|---|---|
| identity, token, `auth`; `app.enrol`, `foreground` and the identity `native/` are removed | `apps.rs`, `driver.rs`, `grants.rs` |
| the check of a request | `grants.rs`, `driver.rs` (`verdict`, `asker`) |
| declared, answered, `permissions.toml` | `permissions.rs` |
| the pop-up, starts held, `warnings` of a start | `popup.rs`, `driver/asks.rs` |
| an app sees its own; its limits; reserved looks | `driver/own.rs` |
| answers and events cut to a degree; the `hello` cut | `lower.rs`, `driver.rs` (`cut_answer`, `cuts`) |
| which topics a connection hears | `driver.rs` (`refresh_topics`) |
| the pointer told to an effect | `driver/nozzle.rs`, `pointable` |
| the surface that follows its pane | `driver/heir.rs` |
| host functions: `clock.*`, `storage.*`, `file.*`, `probe.*`, `app.result` | `driver/hostfn.rs`, `hostio.rs`, `storage.rs`, `files.rs` |
| `app.start {store}`, the runner's command line. `{declares}` on an argv and the declared start-up apps of `Config::apps` are removed | `store.rs`, `driver.rs` |
| `app.permissions`; the fields `store`, `result` of app info | `driver.rs` (`app_call`) |

Wire of the bare table:

| | bare | added by the layer |
|---|---|---|
| app info | `id kind name argv pid state status runs since conns log sprites widgets frames me moves` | `store`, `result` |
| `app.start` | `argv`, `name` | `store`, `args`, `files`, `frame`, `front`, `prefer`, `alpha`, `border`, `seed` |
| `app.restart` | `app`, `argv`, `name` | `frame` |

A member the bare table does not know is `bad-params` already.

The layer passes a bare `app.start {argv}`: the child is a plain client
with the session, as the one that asked (`README.md`, 31). A token is
given to the runner of a store app and to nothing else.

## The interface

One trait, given to `run` beside the engine. Every hook has a default
that changes nothing. `ptyrc run` passes `None`.

```rust
pub fn run(cfg: Config, engine: Box<dyn Engine>,
           layer: Option<Box<dyn Layer>>) -> Result<Exit, RunError>;

pub struct Req<'a> {
    pub conn: ConnId,
    pub id: ReqId,              // the same in `after` and `Lx::answer`
    pub method: &'a mut String, // may be replaced
    pub params: &'a mut Value,
    pub in_batch: bool,
    pub first: bool,            // first request of the connection
}
pub enum Before { Pass, Answer(Result<Value, RpcError>), Hold }
pub enum How { Topic, Snapshot, Resume, Direct }
pub enum Ear { Whole, Cut(Value), Deaf }
pub struct Hit { pub told: Option<Value>, pub takes: bool }

pub trait Layer {
    fn name(&self) -> &'static str;                  // `hello.layer`
    fn methods(&self) -> &'static [&'static str] { &[] }

    fn on_start(&mut self, lx: &mut Lx) {}
    fn on_hello(&mut self, conn: ConnId, peer: Peer,
                hello: &mut Value, lx: &mut Lx) {}
    fn on_disconnect(&mut self, conn: ConnId, lx: &mut Lx) {}

    /// A request, before the driver answers it.
    fn before(&mut self, req: &mut Req, lx: &mut Lx) -> Before { Before::Pass }
    /// Its answer, also when a pending answer completes.
    fn after(&mut self, conn: ConnId, id: ReqId, method: &str,
             answer: &mut Result<Value, RpcError>, lx: &mut Lx) {}

    /// Pure. False: this topic wakes nothing for this connection.
    fn hears(&self, conn: ConnId, topic: &str) -> bool { true }
    /// Every event to a connection, whatever its path.
    fn on_event(&mut self, conn: ConnId, topic: &str, data: &Value,
                how: How, lx: &Lx) -> Ear { Ear::Whole }
    /// `mouse` or `hover` on a sprite. None: the driver's rule.
    fn on_hit(&mut self, conn: ConnId, topic: &str, hit: &Value,
              lx: &Lx) -> Option<Hit> { None }
    /// True: taken from the program.
    fn on_pointer(&mut self, report: mouse::Report, lx: &mut Lx) -> bool { false }
    fn on_frames(&mut self, frames: &Value, lx: &mut Lx) {}
    fn on_app(&mut self, app: u64, change: AppChange, lx: &mut Lx) {}
    /// Host keys, while the layer holds the keyboard (`Lx::modal`).
    fn on_keys(&mut self, keys: &[Key], lx: &mut Lx) {}
    fn on_resize(&mut self, cols: u16, rows: u16, lx: &mut Lx) {}

    /// A descriptor to poll and a deadline: workers off the loop.
    fn wake_fd(&self) -> Option<BorrowedFd<'_>> { None }
    fn next_wake(&self) -> Option<Duration> { None }
    fn on_wake(&mut self, lx: &mut Lx) {}
}
```

`Lx`, the driver as a layer sees it:

| call | for |
|---|---|
| `call(as_conn, method, params)` | a request not passed through the layer; its objects belong to `as_conn` |
| `answer(id, result)` | ends a `Hold`; not passed through `after` |
| `send(conn, topic, data)`, `close(conn)` | not passed through `on_event` |
| `modal(Option<Modal>)`, `can_ask()` | the driver's box over every layer, and the keyboard |
| `spawn(argv, name, env)`, `restart(app, argv, name, env)` | a child on the table; `env` carries the token |
| `app_of(conn)`, `conns_of(app)`, `peer(conn)`, `app(id)` | the table |
| `touch(app)`, `note(app, line)` | app info told again; the log |
| `owned(conn)`, `placed_widgets()`, `view_of(frame)`, `move_widgets(conn, from, to)` | the engine, read inside a hook |
| `topics_of(conn)`, `listen(topics)`, `refresh()` | the union of topics |
| `info()`, `now()`, `repaint()` | |

The signatures settle in S1. The list of needs comes from the code
(the gaps G1 to G14 of the review) and is the contract.

## Rules

- A hook is never called for what the layer does through `Lx`.
- The effects of `Lx::call` are queued until the hook returns.
- A `batch` is passed call by call. `Hold` inside a batch is
  `bad-request`.
- Order of a request: `before`, the driver, `after`. A hook may not
  block; disk and `git` go through `wake_fd`.
- No layer: one branch per site and no allocation.
- A replay has no layer.
- `ptyrc-server` keeps its rule: no `unsafe` but in `pty.rs` and
  `host.rs`; no async runtime.
- `Layer` must be served by `Headless` as well as by the loop
  (`architecture.md`, Headless). No hook may assume a pty or a socket.
- The seam is public API of ptyrc2: documented, covered by tests of its
  own (`rust/ptyrc-server/tests/layer.rs`: a layer that denies, one
  that holds, one that rewrites, one that cuts an event, one that takes
  a click), shown in `examples/embed.rs`. It is marked unstable until
  confetti has followed one tag.

## Drift

`confetti-rules` knows the wire method by method (`grants.rs`: a gate
per method; `lower.rs`: the shape of 13 answers). After the cut it is
in another repository. It fails closed today; to keep it so:

1. `METHODS` moves to `ptyrc-proto`, public, beside `TOPICS`. The test
   that every method has a gate compares against it, and fails on the
   tag that adds a method.
2. ptyrc2 ships one sample answer per read method, made by its own
   tests. Confetti cuts each at each degree and asserts that no cell
   text survives below `text`.
3. A change of an answer's shape bumps `PROTOCOL`. The layer checks it
   at start and refuses another.
4. `Cut::Mark` passes an answer whole: its uses are audited once.
5. `NOWHERE` moves from `lower.rs` to `ptyrc-core`: `rpc.rs` uses it.

## Rejected

- **The fallback of the first draft**: a scope per connection, set by
  the layer and enforced by the driver. It keeps about 2 000 lines of
  permission semantics in ptyrc2, and `confetti-box` needs the same
  rules outside the driver.
- **Ownership groups in the engine** ("a connection sees the objects of
  its group"): sound, and it would shrink the layer, but it changes the
  engine during the riskiest phase. An entry for later.
