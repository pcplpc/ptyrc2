// SPDX-License-Identifier: GPL-3.0-or-later
//! The event loop: app pty, host terminal, signals, clients, one timer.

use crate::apps::{Apps, Given, Refused, State};
use crate::conn::Conn;
use crate::engine::{ConnId, Ctx, Effects, Engine, Reply, SessionInfo, Token};
use crate::grab::{self, Grab};
use crate::grants::{self, Degree, Grants, Identity, Surface, Verdict, Why};
use crate::hands::Hands;
use crate::host::Host;
use crate::hostcolors::{Known, QUERY_BG, QUERY_FG, Replies};
use crate::hotkey::{self, Hotkey};
use crate::keys;
use crate::layer::{self, AppChange, Before, How, Layer, Peer, Req, ReqId};
use crate::lower::{self, Cut, Plan};
use crate::mouse;
use crate::paging;
use crate::permissions::{self, Declared, Entry};
use crate::player::{Player, Replay, Step};
use crate::pty::{self, Pty};
use crate::record::{Header, Record, Recorder};
use crate::start::{self, RunError, RunErrorKind};
use ptyrc_proto::envelope::{event, response};
use ptyrc_proto::session::{self, ENV_SESSION, ENV_SOCKET};
use ptyrc_proto::suggest;
use ptyrc_proto::{ErrorCode, PROTOCOL, Request, RpcError, SERVER, TOPICS};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::Mode;
use rustix::io::Errno;
use rustix::process::{Pid, Signal, kill_process_group};
use serde_json::{Value, json};
use signal_hook::consts::{SIGCHLD, SIGHUP, SIGINT, SIGTERM, SIGWINCH};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fs;
use std::io::{self, Read};
use std::os::fd::AsFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod asks;
mod hostfn;

/// Upper bounds of a burst (design: "Coalescing").
const BURST_MAX_BYTES: usize = 1 << 20;
/// Below this size a burst is written at once, without the quiet time.
const BURST_MIN_WAIT: usize = 32;
const BURST_MAX_TIME: Duration = Duration::from_millis(8);
/// Keyboard input is not read while this much waits for the app.
const PTY_QUEUE_HIGH: usize = 1 << 20;
const DEFAULT_SIZE: (u16, u16) = (80, 24);
/// An unfinished key at the end of a read waits this long for its rest.
const PARTIAL_KEY: Duration = Duration::from_millis(25);
/// Connections at once; one more is closed at accept.
const MAX_CONNS: usize = 256;
/// How long the host has to tell its colours.
const HOST_COLORS_WAIT: Duration = Duration::from_millis(1000);
/// How long the app has to leave after the hang-up of a handoff.
const HANDOFF_WAIT: Duration = Duration::from_millis(1000);

/// How to run a session.
#[derive(Clone, Debug)]
pub struct Config {
    /// The app and its arguments.
    pub argv: Vec<String>,
    /// Session name; the driver pid when absent.
    pub name: Option<String>,
    /// No host terminal.
    pub headless: bool,
    /// Initial `(cols, rows)`; required meaning only without a host
    /// terminal, where it defaults to 80x24.
    pub size: Option<(u16, u16)>,
    /// Headless: append the host stream to this file.
    pub host_log: Option<PathBuf>,
    /// Quiet time that ends a burst, in milliseconds. 0: no coalescing.
    pub coalesce_ms: u64,
    /// Default foreground and background of the host. One that is
    /// absent is asked of the host terminal (OSC 10, OSC 11) when
    /// `ask_host_colors`; without an answer: light grey, black.
    pub host_fg: Option<ptyrc_vt::Rgb>,
    pub host_bg: Option<ptyrc_vt::Rgb>,
    pub ask_host_colors: bool,
    /// Write the session to this tape (`record.rs`).
    pub record: Option<PathBuf>,
    /// Record what is typed into the app too.
    pub record_input: bool,
    /// Whether the engine has the per-app presets: written on the tape.
    pub presets: bool,
    /// The hotkey: ctrl+t twice on the host keyboard, while no key is
    /// grabbed, runs this command as a child app named `manage`; twice
    /// again while it runs ends it. `None`: no hotkey.
    pub hotkey: Option<Vec<String>>,
    /// The key that hides all: ctrl+t, then this key, on the host
    /// keyboard, whoever holds the keys. `None`: none.
    pub hide: Option<u8>,
    /// Commands started as child apps once the program has started,
    /// each with what it declares (`app.start {declares}`; `None`: the
    /// whole session); terminated at the end.
    pub apps: Vec<(Vec<String>, Option<Value>)>,
    /// Nothing is drawn (`PassThrough`): no app table, `app.*` refused.
    pub transparent: bool,
    /// The caller has a successor for the host terminal: `session.handoff`
    /// is served, and `run` tells when the session ended by it.
    pub handoff: bool,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            argv: Vec::new(),
            name: None,
            headless: false,
            size: None,
            host_log: None,
            coalesce_ms: 1,
            host_fg: None,
            host_bg: None,
            ask_host_colors: true,
            record: None,
            record_input: false,
            presets: true,
            hotkey: None,
            hide: Some(b'h'),
            apps: Vec::new(),
            transparent: false,
            handoff: false,
        }
    }
}

/// How a session ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exit {
    /// Exit status of the app; 128 + signal when killed.
    pub status: i32,
    /// Ended by `session.handoff`: the host terminal is the caller's.
    pub handoff: bool,
}

struct Signals {
    wake: UnixStream,
    winch: Arc<AtomicBool>,
    chld: Arc<AtomicBool>,
    term: [(i32, Arc<AtomicBool>); 3],
}

impl Signals {
    fn install() -> io::Result<Signals> {
        let (wake, notify) = UnixStream::pair()?;
        wake.set_nonblocking(true)?;
        notify.set_nonblocking(true)?;
        let flag = |signal: i32| -> io::Result<Arc<AtomicBool>> {
            let flag = Arc::new(AtomicBool::new(false));
            signal_hook::flag::register(signal, flag.clone())?;
            signal_hook::low_level::pipe::register(signal, notify.try_clone()?)?;
            Ok(flag)
        };
        Ok(Signals {
            winch: flag(SIGWINCH)?,
            chld: flag(SIGCHLD)?,
            term: [
                (SIGTERM, flag(SIGTERM)?),
                (SIGHUP, flag(SIGHUP)?),
                (SIGINT, flag(SIGINT)?),
            ],
            wake,
        })
    }

    fn drain(&mut self) {
        let mut buf = [0u8; 256];
        while matches!(self.wake.read(&mut buf), Ok(n) if n > 0) {}
    }

    fn terminated(&self) -> Option<i32> {
        self.term
            .iter()
            .find(|(_, f)| f.swap(false, Ordering::Relaxed))
            .map(|(s, _)| *s)
    }
}

/// The session's clock: real time times `$PTYRC_CLOCK_RATE` (default 1),
/// so that tests see seconds pass faster. Programs in the pty keep real
/// time.
#[derive(Clone, Copy)]
struct Clock {
    start: Instant,
    rate: f64,
}

impl Clock {
    fn new() -> Clock {
        let rate = std::env::var("PTYRC_CLOCK_RATE")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|r| r.is_finite() && *r > 0.0)
            .unwrap_or(1.0);
        Clock {
            start: Instant::now(),
            rate,
        }
    }

    /// Session time since the start.
    fn elapsed(&self) -> Duration {
        self.start.elapsed().mul_f64(self.rate)
    }

    /// The real time that `d` of session time takes.
    fn real(&self, d: Duration) -> Duration {
        d.div_f64(self.rate)
    }
}

/// Below `layout`, the frame an app reads and the corner of its view on
/// the screen (`Driver::read_view`).
type ReadView = (u32, [u16; 2]);

pub(crate) struct Driver {
    cfg: Config,
    info: SessionInfo,
    clock: Clock,
    /// The app; `None` in a replay.
    pty: Option<Pty>,
    recorder: Option<Recorder>,
    /// The tape of a replay, in place of an app.
    player: Option<Player>,
    /// A client holds keys of the host keyboard.
    grab: Option<Grab>,
    /// The sorter of the hotkey; `None`: no hotkey.
    hotkey: Option<Hotkey>,
    /// The end of the last read of the host keyboard, an unfinished
    /// key, and when it is given up as it is.
    partial: Option<(Vec<u8>, Duration)>,
    /// A bracketed paste is under way on the host keyboard.
    pasting: bool,
    /// An escape or close key ended the last read: the release event of that
    /// key, if it comes first, reaches nobody.
    drop_release: bool,
    /// Sorts what the user types from what the host answers.
    hands: Hands,
    /// When the user last typed on the host keyboard, or used its
    /// mouse: real time, milliseconds since the epoch.
    active_at: Option<u64>,
    /// The child the hotkey started, while in the table.
    hotkey_app: Option<u64>,
    /// The key that hides all: where it is.
    veil: crate::veil::Veil,
    /// The keys at hand come from `input.send {host}`, not the host.
    typed_by_client: bool,
    /// The app table; `None` in a replay and when transparent.
    apps: Option<Apps>,
    /// The pty returned end of file or EIO.
    pty_eof: bool,
    /// Bytes waiting to be typed into the app.
    pty_queue: Vec<u8>,
    host: Host,
    stdin_open: bool,
    signals: Signals,
    listener: UnixListener,
    conns: BTreeMap<ConnId, Conn>,
    /// Union of the topics clients subscribed to.
    topics: HashSet<String>,
    pending: HashMap<Token, (ConnId, Value)>,
    /// The pending requests whose answer is cut to a degree.
    cuts: HashMap<Token, (Cut, Degree, Option<ReadView>)>,
    /// Events to send once the request being answered is: connection,
    /// topic, data.
    after: Vec<(ConnId, String, Value)>,
    next_conn: u64,
    next_token: u64,
    repaint: bool,
    exit_status: Option<i32>,
    colors: Known,
    replies: Replies,
    /// When to stop waiting for the host's colours.
    replies_until: Option<Duration>,
    /// What the host was asked of its mouse, for the clients.
    host_mouse: mouse::HostMouse,
    /// The sprite the last `hover` event named.
    hovered: Option<Value>,
    /// Who heard the last `hover`: told of the leave.
    hover_heard: BTreeSet<ConnId>,
    /// A press went to this sprite: so do the moves and the release.
    mouse_held: Option<Value>,
    /// A replay: makes the engine again when the tape is rewound.
    factory: Option<Box<dyn FnMut() -> Box<dyn Engine>>>,
    /// `session.handoff` was asked.
    handoff: bool,
    /// The app was hung up for it; when it is killed if it stays.
    handoff_kill: Option<Duration>,
    /// Starts held by the pop-up, the one shown first (`asks.rs`).
    asks: VecDeque<asks::Asking>,
    /// The sprites each narrowed connection put (`own`).
    drawn: HashMap<ConnId, HashSet<u64>>,
    /// The surfaces that follow their panes (`heir`).
    follow: heir::Follow,
    /// The effects told the pointer (`nozzle`).
    nozzles: nozzle::Nozzles,
    /// Narrowed connections that showed a widget or put a sprite in
    /// front: what they own may be pointed at.
    pointable: HashSet<ConnId>,
    /// The answers of the pop-up for the start it lets go on.
    given: Option<Entry>,
    /// The worker of the host functions; None: it did not start.
    hostio: Option<crate::hostio::Hostio>,
    /// `storage.set` of each app in the present second: since, count.
    writes: HashMap<u64, (Instant, u32)>,
    /// Taken out while one of its hooks runs.
    layer: Option<Box<dyn Layer>>,
    /// A hook of the layer runs: what happens is queued (`lx.rs`).
    busy: bool,
    queued: Vec<lx::Queued>,
    /// The union of topics was asked for while busy.
    stale: bool,
    next_req: u64,
    /// The requests the layer holds: connection, request id.
    held: HashMap<ReqId, (ConnId, Value)>,
    /// The pending requests the layer saw: for `after` at completion.
    asked: HashMap<Token, (ReqId, String)>,
    /// With a layer: the process of each connection.
    peers: HashMap<ConnId, Peer>,
    /// The topics the layer hears itself.
    listens: HashSet<String>,
}

/// Real time, milliseconds since the epoch.
/// The names of the permissions held, for the runner's `--manifest`.
fn held_names(grants: &Grants) -> Vec<&'static str> {
    let all = grants::Permission::ALL.iter();
    all.filter(|p| grants.holds(**p))
        .map(|p| p.name())
        .collect()
}

/// `front`, `prefer`, `alpha`, `border` of `app.start {store}`: the
/// launcher's options (principle 4).
fn launched(params: &Value) -> Result<Given, RpcError> {
    let member = |name: &str| params.get(name).filter(|v| !v.is_null());
    let front = match member("front") {
        None => None,
        Some(v) => Some(
            v.as_bool()
                .ok_or_else(|| RpcError::bad_params("front: true (in front) or false (behind)"))?,
        ),
    };
    let prefer = match member("prefer") {
        None => None,
        Some(v) => Some(
            v.as_str()
                .filter(|p| ptyrc_store::options::PREFER.contains(p))
                .ok_or_else(|| {
                    RpcError::bad_params("prefer: a side")
                        .with_hint(ptyrc_store::options::PREFER.join(", "))
                })?
                .to_string(),
        ),
    };
    let alpha = match member("alpha") {
        None => None,
        Some(v) => Some(
            v.as_f64()
                .filter(|a| (0.0..=1.0).contains(a))
                .ok_or_else(|| RpcError::bad_params("alpha: a number of 0 to 1"))?,
        ),
    };
    let border = match member("border") {
        None => None,
        Some(v) => Some(
            v.as_str()
                .filter(|b| ptyrc_store::options::is_border_name(b))
                .ok_or_else(|| RpcError::bad_params("border: a border name"))?
                .to_string(),
        ),
    };
    Ok(Given {
        front,
        prefer,
        alpha,
        border,
        files: Vec::new(),
    })
}

/// Granted without an answer (no screen to ask: the headless rule,
/// decision 18): the warning naming each. `None`: nothing so granted.
fn unasked(resolved: &permissions::Resolved, headless: bool) -> Option<String> {
    let names: Vec<&str> = (resolved.missing.iter())
        .filter(|p| headless && resolved.grants.holds(**p))
        .map(|p| p.name())
        .collect();
    (!names.is_empty()).then(|| {
        format!(
            "no screen to ask: granted as declared: {}",
            names.join(", ")
        )
    })
}

fn unix_ms() -> Option<u64> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    u64::try_from(now.as_millis()).ok()
}

/// Name the session and listen on its socket.
fn bind_session(cfg: &Config) -> Result<(String, PathBuf, UnixListener), RunError> {
    let name = cfg
        .name
        .clone()
        .unwrap_or_else(|| std::process::id().to_string());
    if name == session::AUTO {
        return Err(RunError::new(RunErrorKind::Usage, "bad session name: auto")
            .with_hint("`-s auto` is the session the user typed in last; choose another --name"));
    }
    if !session::valid_name(&name) {
        return Err(
            RunError::new(RunErrorKind::Usage, format!("bad session name: {name}")).with_hint(
                "a name is made of letters, digits, `.`, `_`, `-`, and does not start with `.`",
            ),
        );
    }
    let dir = session::ensure_runtime_dir().map_err(|e| {
        RunError::new(
            RunErrorKind::Session,
            format!(
                "no socket directory {}: {}",
                session::runtime_dir().display(),
                start::describe(&e)
            ),
        )
        .with_hint("XDG_RUNTIME_DIR must be a directory of yours, closed to others")
    })?;
    let socket = session::socket_path(&name);
    if socket.exists() {
        if session::is_live(&socket) {
            return Err(RunError::new(
                RunErrorKind::Session,
                format!("session {name} is already running"),
            )
            .with_hint(format!(
                "choose another --name, or pilot it: ptyrc -s {name} text"
            )));
        }
        fs::remove_file(&socket)?;
    }
    let bind = |e: io::Error| {
        RunError::new(
            RunErrorKind::Session,
            format!("no socket in {}: {}", dir.display(), start::describe(&e)),
        )
    };
    // Mode 0600 from its first instant, as tmux: no window before a chmod.
    let mask = rustix::process::umask(Mode::from_raw_mode(0o177));
    let listener = UnixListener::bind(&socket);
    rustix::process::umask(mask);
    let listener = listener.map_err(bind)?;
    fs::set_permissions(&socket, fs::Permissions::from_mode(0o600))?;
    listener.set_nonblocking(true)?;
    Ok((name, socket, listener))
}

/// Run a session to its end: spawn the app, serve, return how it ended.
/// `layer`: a policy above the driver (`layer.rs`).
pub fn run(
    cfg: Config,
    mut engine: Box<dyn Engine>,
    layer: Option<Box<dyn Layer>>,
) -> Result<Exit, RunError> {
    let mut driver = Driver::start(cfg)?;
    driver.layer = layer;
    let result = driver.serve(&mut engine);
    let status = driver.finish(engine.as_mut(), result.as_ref().ok().copied());
    let handoff = driver.handoff;
    result
        .and(Ok(Exit { status, handoff }))
        .map_err(RunError::from)
}

/// Replay a tape in place of an app: a headless session whose clock is
/// the tape's. Returns the status the tape ended with.
/// `factory` makes the engine: once at the start, and again each time the
/// tape is rewound.
pub fn replay(
    cfg: Config,
    replay: Replay,
    mut factory: Box<dyn FnMut() -> Box<dyn Engine>>,
) -> Result<i32, RunError> {
    let mut driver = Driver::start_replay(cfg, replay)?;
    let mut engine = factory();
    driver.factory = Some(factory);
    let result = driver.serve(&mut engine);
    let status = driver.finish(engine.as_mut(), result.as_ref().ok().copied());
    result.and(Ok(status)).map_err(RunError::from)
}

/// The engine of a hook, borrowed or boxed (`hook!`).
pub(crate) trait AsEngine {
    fn engine(&mut self) -> &mut dyn Engine;
}

impl AsEngine for dyn Engine + '_ {
    fn engine(&mut self) -> &mut dyn Engine {
        self
    }
}

impl AsEngine for Box<dyn Engine> {
    fn engine(&mut self) -> &mut dyn Engine {
        &mut **self
    }
}

/// Run an engine hook with a `Ctx`, then apply what it asked for (the
/// engine read for the answers left pending).
macro_rules! hook {
    ($driver:expr, $engine:ident, $now:expr, |$ctx:ident| $body:expr) => {{
        let mut fx = Effects::default();
        let value = {
            let mut $ctx = Ctx {
                info: &$driver.info,
                topics: &$driver.topics,
                now: $now,
                fx: &mut fx,
            };
            let $ctx = &mut $ctx;
            $body
        };
        $driver.apply(fx, $crate::driver::AsEngine::engine(&mut *$engine));
        value
    }};
}

/// Run a hook of the layer with an `Lx`, then deliver what it made
/// happen. `None`: no layer, or one of its hooks runs already.
macro_rules! lhook {
    ($driver:expr, $engine:expr, |$layer:ident, $lx:ident| $body:expr) => {{
        match $driver.layer.take() {
            None => None,
            Some(mut $layer) => {
                $driver.busy = true;
                let value = {
                    let engine = $crate::driver::AsEngine::engine(&mut *$engine);
                    let $lx = &mut $crate::driver::Lx::new(&mut *$driver, engine);
                    $body
                };
                $driver.busy = false;
                $driver.layer = Some($layer);
                $driver.settle($crate::driver::AsEngine::engine(&mut *$engine));
                Some(value)
            }
        }
    }};
}

// After `hook!`: they use it.
mod heir;
mod lx;
mod nozzle;
mod own;
pub use lx::Lx;

impl Driver {
    fn start(cfg: Config) -> Result<Driver, RunError> {
        let Some(program) = cfg.argv.first() else {
            return Err(RunError::new(RunErrorKind::Usage, "no command")
                .with_hint("ptyrc run -- CMD [ARG...]"));
        };
        start::check_command(program)?;
        let (name, socket, listener) = bind_session(&cfg)?;

        // From here the socket file exists: remove it on any failure.
        let built = (|| {
            let signals = Signals::install()?;
            let host = if cfg.headless {
                let log = match &cfg.host_log {
                    Some(path) => Some(start::private_file(path, true)?),
                    None => None,
                };
                Host::headless(log)
            } else {
                Host::terminal()?
            };
            let (cols, rows) = match (cfg.headless, cfg.size) {
                (true, size) => size.unwrap_or(DEFAULT_SIZE),
                (false, size) => host.size().or(size).unwrap_or(DEFAULT_SIZE),
            };
            let mut env = vec![
                (ENV_SESSION.to_string(), name.clone()),
                (
                    ENV_SOCKET.to_string(),
                    socket.to_string_lossy().into_owned(),
                ),
            ];
            let keys = cfg.hotkey.is_some() || cfg.hide.is_some();
            let hotkey = (keys && !cfg.transparent).then(|| Hotkey::new(cfg.hide));
            let apps = (!cfg.transparent).then(|| Apps::new(env.clone(), &socket));
            if std::env::var_os("TERM").is_none() {
                env.push(("TERM".to_string(), "xterm-256color".to_string()));
            }
            let header = Header {
                size: (cols, rows),
                argv: cfg.argv.clone(),
                host_colors: Some(Known::new(cfg.host_fg, cfg.host_bg).colors),
                presets: cfg.presets,
            };
            let recorder = match &cfg.record {
                Some(path) => Some(Recorder::create(path, &header, cfg.record_input).map_err(
                    |e| {
                        RunError::new(
                            RunErrorKind::Usage,
                            format!("no tape {}: {}", path.display(), start::describe(&e)),
                        )
                    },
                )?),
                None => None,
            };
            let pty = pty::spawn(&cfg.argv, &env, cols, rows)
                .map_err(|e| start::exec_error(program, &e))?;
            Ok::<_, RunError>((signals, host, pty, cols, rows, recorder, hotkey, apps))
        })();
        let (signals, host, pty, cols, rows, recorder, hotkey, apps) = match built {
            Ok(parts) => parts,
            Err(e) => {
                let _ = fs::remove_file(&socket);
                return Err(e);
            }
        };

        let info = SessionInfo {
            name,
            socket,
            argv: cfg.argv.clone(),
            pid: pty.child.id(),
            cols,
            rows,
            headless: cfg.headless,
        };
        let colors = Known::new(cfg.host_fg, cfg.host_bg);
        Ok(Driver {
            stdin_open: host.interactive || !cfg.headless,
            cfg,
            info,
            clock: Clock::new(),
            pty: Some(pty),
            recorder,
            player: None,
            grab: None,
            hotkey,
            hotkey_app: None,
            veil: crate::veil::Veil::Off,
            typed_by_client: false,
            partial: None,
            pasting: false,
            drop_release: false,
            hands: Hands::default(),
            active_at: None,
            apps,
            pty_eof: false,
            pty_queue: Vec::new(),
            host,
            signals,
            listener,
            conns: BTreeMap::new(),
            topics: HashSet::new(),
            pending: HashMap::new(),
            cuts: HashMap::new(),
            hostio: crate::hostio::Hostio::spawn(
                crate::hostio::State::from_env(),
                crate::hostio::State::from_env(),
            )
            .ok(),
            writes: HashMap::new(),
            after: Vec::new(),
            next_conn: 1,
            next_token: 1,
            repaint: false,
            exit_status: None,
            colors,
            replies: Replies::default(),
            replies_until: None,
            host_mouse: mouse::HostMouse::Off,
            hovered: None,
            hover_heard: BTreeSet::new(),
            mouse_held: None,
            factory: None,
            handoff: false,
            handoff_kill: None,
            asks: VecDeque::new(),
            drawn: HashMap::new(),
            follow: heir::Follow::default(),
            nozzles: nozzle::Nozzles::default(),
            pointable: HashSet::new(),
            given: None,
            layer: None,
            busy: false,
            queued: Vec::new(),
            stale: false,
            next_req: 1,
            held: HashMap::new(),
            asked: HashMap::new(),
            peers: HashMap::new(),
            listens: HashSet::new(),
        })
    }

    fn start_replay(cfg: Config, replay: Replay) -> Result<Driver, RunError> {
        let (name, socket, listener) = bind_session(&cfg)?;
        let signals = match Signals::install() {
            Ok(signals) => signals,
            Err(e) => {
                let _ = fs::remove_file(&socket);
                return Err(e.into());
            }
        };
        let (cols, rows) = replay.tape.header.size;
        let info = SessionInfo {
            name,
            socket,
            argv: replay.tape.header.argv.clone(),
            pid: 0,
            cols,
            rows,
            headless: true,
        };
        let colors = Self::tape_colors(&cfg, &replay.tape.header);
        Ok(Driver {
            stdin_open: false,
            cfg,
            info,
            clock: Clock::new(),
            after: Vec::new(),
            pty: None,
            recorder: None,
            player: Some(Player::new(replay)),
            grab: None,
            hotkey: None,
            hotkey_app: None,
            veil: crate::veil::Veil::Off,
            typed_by_client: false,
            partial: None,
            pasting: false,
            drop_release: false,
            hands: Hands::default(),
            active_at: None,
            apps: None,
            pty_eof: true,
            pty_queue: Vec::new(),
            host: Host::headless(None),
            signals,
            listener,
            conns: BTreeMap::new(),
            topics: HashSet::new(),
            pending: HashMap::new(),
            cuts: HashMap::new(),
            hostio: crate::hostio::Hostio::spawn(
                crate::hostio::State::from_env(),
                crate::hostio::State::from_env(),
            )
            .ok(),
            writes: HashMap::new(),
            next_conn: 1,
            next_token: 1,
            repaint: false,
            exit_status: None,
            colors,
            replies: Replies::default(),
            replies_until: None,
            host_mouse: mouse::HostMouse::Off,
            hovered: None,
            hover_heard: BTreeSet::new(),
            mouse_held: None,
            factory: None,
            handoff: false,
            handoff_kill: None,
            asks: VecDeque::new(),
            drawn: HashMap::new(),
            follow: heir::Follow::default(),
            nozzles: nozzle::Nozzles::default(),
            pointable: HashSet::new(),
            given: None,
            layer: None,
            busy: false,
            queued: Vec::new(),
            stale: false,
            next_req: 1,
            held: HashMap::new(),
            asked: HashMap::new(),
            peers: HashMap::new(),
            listens: HashSet::new(),
        })
    }

    /// The colours a replay starts with: the options, else the tape's.
    fn tape_colors(cfg: &Config, header: &Header) -> Known {
        let tape = header.host_colors;
        Known::new(
            cfg.host_fg.or(tape.map(|c| c.fg)),
            cfg.host_bg.or(tape.map(|c| c.bg)),
        )
    }

    /// The tape was rewound: a new engine, the session as at its start.
    /// Sprites are gone; requests the old engine held are refused.
    fn rewind(&mut self, engine: &mut Box<dyn Engine>) {
        let Some(player) = &self.player else {
            return;
        };
        let header = player.tape().header.clone();
        let held: Vec<Token> = self
            .pending
            .keys()
            .filter(|token| !player.waiters.contains(token))
            .copied()
            .collect();
        for token in held {
            if let Some((conn, id)) = self.pending.remove(&token) {
                let error = RpcError::new(ErrorCode::NotUsable, "the tape was rewound")
                    .with_hint("ask again: the session started over");
                self.respond(conn, &id, Err(error));
            }
        }
        if let Some(focus) = engine.focus() {
            // Its widget is gone with the engine.
            let data = json!({"widget": focus.widget, "released": "hidden"});
            self.send_event(focus.conn, "input", data, engine.as_mut());
        }
        if let Some(factory) = &mut self.factory {
            *engine = factory();
        }
        (self.info.cols, self.info.rows) = header.size;
        self.colors = Self::tape_colors(&self.cfg, &header);
        self.grab = None;
        (self.partial, self.pasting, self.drop_release) = (None, false, false);
        hook!(self, engine, Duration::ZERO, |ctx| engine.on_start(ctx));
        let colors = self.colors.colors;
        hook!(self, engine, Duration::ZERO, |ctx| engine
            .on_host_colors(colors, ctx));
        self.emit(
            "size",
            json!({"size": [header.size.0, header.size.1]}),
            engine.as_mut(),
        );
        self.repaint = true;
    }

    /// Monotonic time: since the start, or the tape's in a replay.
    fn now(&self) -> Duration {
        match &self.player {
            Some(player) => player.now(),
            None => self.clock.elapsed(),
        }
    }

    /// Feed what the tape holds up to its present time.
    fn play_tape(&mut self, engine: &mut dyn Engine) -> io::Result<()> {
        loop {
            let Some(player) = &mut self.player else {
                return Ok(());
            };
            match player.step() {
                Step::Feed(Record::Output(burst)) => {
                    let now = self.now();
                    let mut out = Vec::with_capacity(burst.len() + 256);
                    hook!(self, engine, now, |ctx| engine
                        .on_burst(&burst, now, &mut out, ctx));
                }
                Step::Feed(Record::Input(bytes)) => self.paged(&bytes, engine),
                Step::Feed(Record::Resize(cols, rows)) => self.resize(engine, cols, rows)?,
                Step::Feed(Record::HostColors(colors)) => {
                    self.colors.learn(0, colors.fg);
                    self.colors.learn(1, colors.bg);
                    self.colors_changed(engine);
                }
                Step::Feed(_) => {}
                Step::Paused => {
                    let status = player.status_json();
                    for token in std::mem::take(&mut player.waiters) {
                        if let Some((conn, id)) = self.pending.remove(&token) {
                            self.respond(conn, &id, Ok(status.clone()));
                        }
                    }
                    return Ok(());
                }
                Step::Done => {
                    self.exit_status = Some(player.status);
                    return Ok(());
                }
                Step::Wait => return Ok(()),
            }
        }
    }

    fn hello(&self) -> Value {
        json!({
            "protocol": PROTOCOL,
            "server": SERVER,
            "session": self.info.name,
            "pid": self.info.pid,
            "driver_pid": std::process::id(),
            "argv": self.info.argv,
            "size": [self.info.cols, self.info.rows],
            "headless": self.info.headless,
            "active_at": self.active_at,
            "host_colors": self.colors.json(),
        })
    }

    /// The loop. Returns the exit status of the app.
    fn serve(&mut self, engine: &mut Box<dyn Engine>) -> io::Result<i32> {
        hook!(self, engine, self.now(), |ctx| engine.on_start(ctx));
        let colors = self.colors.colors;
        hook!(self, engine, self.now(), |ctx| engine
            .on_host_colors(colors, ctx));
        self.ask_host_colors()?;
        self.start_apps(engine.as_mut());
        lhook!(self, engine, |layer, lx| layer.on_start(lx));
        loop {
            if self.player.as_mut().is_some_and(Player::take_rewound) {
                self.rewind(engine);
            }
            let engine = engine.as_mut();
            self.play_tape(engine)?;
            // Tick: deadline passed, or repaint asked.
            let now = self.now();
            let wake = engine.next_wake(now);
            if self.repaint || wake.is_some_and(|w| w <= now) {
                self.repaint = false;
                let mut out = Vec::new();
                hook!(self, engine, now, |ctx| engine.on_tick(now, &mut out, ctx));
                self.host.write(&out)?;
                self.follow_panes(engine);
            }

            if let Some(status) = self.exit_status
                && (self.pty_eof || self.drain_pty(engine)?)
            {
                return Ok(status);
            }

            let now = self.now();
            if self.replies_until.is_some_and(|t| t <= now) {
                // The host does not tell: the defaults stand.
                self.replies_until = None;
                let held = self.replies.give_up();
                self.host_input(&held, engine);
            }
            if self.handoff_kill.is_some_and(|t| t <= now) && self.exit_status.is_none() {
                // The app did not leave on the hang-up.
                self.handoff_kill = Some(now + HANDOFF_WAIT);
                self.signal_app(Signal::KILL);
            }
            if self.partial.as_ref().is_some_and(|(_, t)| *t <= now) {
                // No rest came: the key is whole as it is.
                self.host_keys(&[], false, engine);
            }
            if let Some(hotkey) = &mut self.hotkey
                && hotkey.due().is_some_and(|t| t <= now)
            {
                // One ctrl+t: the app's.
                let held = hotkey.flush();
                self.forward_input(&held, engine);
            }
            if let Some(apps) = &mut self.apps
                && apps.due().is_some_and(|t| t <= now)
            {
                apps.tick(now);
            }
            let timeout = if self.repaint {
                Some(Duration::ZERO)
            } else if let Some(player) = &mut self.player {
                // Tape time: nothing is due while paused; a tape run
                // without waiting moves its clock in place of sleeping.
                let wake = match (engine.next_wake(now), player.due()) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                };
                match wake {
                    Some(at) if !player.paused() => {
                        Some(player.sleep_until(at).unwrap_or(Duration::ZERO))
                    }
                    // The clock stands still: what waits on it is held
                    // to the real one.
                    _ if player.paused() => engine
                        .stall_wake()
                        .map(|at| at.saturating_duration_since(Instant::now())),
                    _ => None,
                }
            } else {
                let wake = engine.next_wake(now);
                let due = self.hotkey.as_ref().and_then(Hotkey::due);
                let kill = self.handoff_kill.filter(|_| self.exit_status.is_none());
                let apps = self.apps.as_ref().and_then(Apps::due);
                let partial = self.partial.as_ref().map(|(_, at)| *at);
                let layer = self.layer.as_ref().and_then(|l| l.next_wake());
                let wake = [wake, self.replies_until, due, kill, apps, partial, layer]
                    .into_iter()
                    .flatten()
                    .min();
                wake.map(|w| self.clock.real(w.saturating_sub(now)))
            };
            let ready = self.wait(timeout)?;
            if self.player.as_ref().is_some_and(Player::paused) {
                hook!(self, engine, self.now(), |ctx| engine.on_stall(ctx));
            }

            if ready.signal {
                self.signals.drain();
            }
            if let Some(signal) = self.signals.terminated() {
                return Ok(self.terminate(signal));
            }
            if self.signals.winch.swap(false, Ordering::Relaxed) {
                self.resize_from_host(engine)?;
            }
            if self.signals.chld.swap(false, Ordering::Relaxed) || self.pty_eof {
                self.reap()?;
            }
            if ready.pty_in {
                self.pump_pty(engine)?;
            }
            if ready.stdin {
                self.pump_stdin(engine)?;
            }
            if ready.pty_out || !self.pty_queue.is_empty() {
                self.flush_pty();
            }
            if ready.listener {
                self.accept(engine);
            }
            if ready.hostio {
                self.host_done();
            }
            let now = self.now();
            let due =
                (self.layer.as_ref()).is_some_and(|l| l.next_wake().is_some_and(|w| w <= now));
            if ready.layer || due {
                lhook!(self, engine, |layer, lx| layer.on_wake(lx));
            }
            for id in ready.conns_in {
                self.pump_conn(id, engine);
            }
            for id in ready.conns_out {
                if let Some(conn) = self.conns.get_mut(&id) {
                    conn.flush();
                }
            }
            self.reap_conns(engine);
            self.follow_panes(engine);
            self.feed_nozzles(engine);
            self.flush_apps(engine);
        }
    }

    /// Sleep until something is ready or `timeout` passes.
    fn wait(&mut self, timeout: Option<Duration>) -> io::Result<Ready> {
        #[derive(Clone, Copy)]
        enum Src {
            Pty,
            Stdin,
            Signal,
            Listener,
            Hostio,
            Layer,
            Conn(ConnId),
        }
        let stdin = rustix::stdio::stdin();
        let mut srcs = Vec::new();
        let mut fds = Vec::new();
        if let Some(pty) = self.pty.as_ref().filter(|_| !self.pty_eof) {
            let mut flags = PollFlags::IN;
            if !self.pty_queue.is_empty() {
                flags |= PollFlags::OUT;
            }
            srcs.push(Src::Pty);
            fds.push(PollFd::new(&pty.master, flags));
        }
        if self.stdin_open && self.pty_queue.len() < PTY_QUEUE_HIGH {
            srcs.push(Src::Stdin);
            fds.push(PollFd::new(&stdin, PollFlags::IN));
        }
        srcs.push(Src::Signal);
        fds.push(PollFd::new(&self.signals.wake, PollFlags::IN));
        srcs.push(Src::Listener);
        fds.push(PollFd::new(&self.listener, PollFlags::IN));
        if let Some(hostio) = &self.hostio {
            srcs.push(Src::Hostio);
            fds.push(PollFd::new(hostio.fd(), PollFlags::IN));
        }
        let layer_fd = self.layer.as_ref().and_then(|l| l.wake_fd());
        if let Some(fd) = &layer_fd {
            srcs.push(Src::Layer);
            fds.push(PollFd::new(fd, PollFlags::IN));
        }
        for (id, conn) in &self.conns {
            let mut flags = PollFlags::IN;
            if conn.wants_write() {
                flags |= PollFlags::OUT;
            }
            srcs.push(Src::Conn(*id));
            fds.push(PollFd::new(&conn.stream, flags));
        }
        let timeout = timeout.map(|t| Timespec {
            tv_sec: t.as_secs() as i64,
            tv_nsec: t.subsec_nanos() as _,
        });
        let mut ready = Ready::default();
        match poll(&mut fds, timeout.as_ref()) {
            Ok(_) => {}
            Err(Errno::INTR) => {
                ready.signal = true;
                return Ok(ready);
            }
            Err(e) => return Err(e.into()),
        }
        let hup = PollFlags::HUP | PollFlags::ERR;
        for (src, fd) in srcs.iter().zip(&fds) {
            let got = fd.revents();
            let readable = got.intersects(PollFlags::IN | hup);
            match src {
                Src::Pty => {
                    ready.pty_in = readable;
                    ready.pty_out = got.contains(PollFlags::OUT);
                }
                Src::Stdin => ready.stdin = readable,
                Src::Signal => ready.signal = readable,
                Src::Listener => ready.listener = readable,
                Src::Hostio => ready.hostio = readable,
                Src::Layer => ready.layer = readable,
                Src::Conn(id) => {
                    if readable {
                        ready.conns_in.push(*id);
                    }
                    if got.contains(PollFlags::OUT) {
                        ready.conns_out.push(*id);
                    }
                }
            }
        }
        Ok(ready)
    }

    /// Read one burst from the app: all that is readable, then what comes
    /// within `coalesce_ms`, bounded in time and size.
    fn read_burst(&mut self) -> Vec<u8> {
        let first = Instant::now();
        let quiet = Duration::from_millis(self.cfg.coalesce_ms);
        let mut burst = Vec::new();
        let mut buf = [0u8; 65536];
        let Some(pty) = &self.pty else {
            return burst;
        };
        while burst.len() < BURST_MAX_BYTES {
            match rustix::io::read(&pty.master, &mut buf) {
                Ok(0) => {
                    self.pty_eof = true;
                    break;
                }
                Ok(n) => {
                    burst.extend_from_slice(&buf[..n]);
                    if first.elapsed() >= BURST_MAX_TIME {
                        break;
                    }
                }
                Err(Errno::INTR) => {}
                Err(Errno::AGAIN) => {
                    let left = BURST_MAX_TIME.saturating_sub(first.elapsed()).min(quiet);
                    // A few bytes are a key echo or a cursor move: no wait.
                    if burst.len() < BURST_MIN_WAIT || left.is_zero() {
                        break;
                    }
                    let wait = Timespec {
                        tv_sec: 0,
                        tv_nsec: left.subsec_nanos() as _,
                    };
                    let mut fds = [PollFd::new(&pty.master, PollFlags::IN)];
                    match poll(&mut fds, Some(&wait)) {
                        Ok(n) if n > 0 => {}
                        Err(Errno::INTR) => {}
                        _ => break,
                    }
                }
                // EIO: the app side of the pty is closed.
                Err(_) => {
                    self.pty_eof = true;
                    break;
                }
            }
        }
        burst
    }

    fn pump_pty(&mut self, engine: &mut dyn Engine) -> io::Result<bool> {
        let burst = self.read_burst();
        if burst.is_empty() {
            return Ok(false);
        }
        let now = self.now();
        if let Some(recorder) = &mut self.recorder {
            recorder.output(now, &burst);
        }
        let mut out = Vec::with_capacity(burst.len() + 256);
        hook!(self, engine, now, |ctx| engine
            .on_burst(&burst, now, &mut out, ctx));
        if burst.windows(3).any(|w| w == b"\x1b[?") {
            // The app may have set the mouse of the host: ours again.
            out.extend_from_slice(self.host_mouse.sequence());
        }
        self.host.write(&out)?;
        Ok(true)
    }

    /// After the app exited: forward what it left in the pty. `true` when
    /// nothing is left.
    fn drain_pty(&mut self, engine: &mut dyn Engine) -> io::Result<bool> {
        for _ in 0..64 {
            if self.pty_eof || !self.pump_pty(engine)? {
                return Ok(true);
            }
        }
        Ok(true)
    }

    fn pump_stdin(&mut self, engine: &mut dyn Engine) -> io::Result<()> {
        let mut buf = [0u8; 65536];
        match rustix::io::read(rustix::stdio::stdin(), &mut buf) {
            Ok(0) => self.stdin_open = false,
            Ok(n) => {
                let fed = self.replies.feed(&buf[..n]);
                let mut changed = false;
                for (which, rgb) in fed.colors.into_iter().enumerate() {
                    if let Some(rgb) = rgb {
                        changed |= self.colors.learn(which, rgb);
                    }
                }
                if !self.replies.waiting() {
                    self.replies_until = None;
                }
                if changed {
                    self.colors_changed(engine);
                }
                if self.hands.touch(&fed.forward) {
                    self.active_at = unix_ms();
                }
                self.host_or_ask(&fed.forward, engine);
            }
            Err(Errno::INTR | Errno::AGAIN) => {}
            Err(_) => self.stdin_open = false,
        }
        Ok(())
    }

    /// Ask the host for mouse reports while a client listens to `mouse`,
    /// for the moves too while one listens to `hover`; give it back the
    /// modes of the app after.
    fn sync_host_mouse(&mut self, engine: &dyn Engine) {
        let listens = |topic| self.host.interactive && self.topics.contains(topic);
        let wanted = mouse::HostMouse::wanted(listens("mouse"), listens("hover"));
        if wanted == self.host_mouse {
            return;
        }
        let out = self.host_mouse.leave(wanted, engine.mouse_mode());
        self.host_mouse = wanted;
        if wanted == mouse::HostMouse::Off {
            self.mouse_held = None;
        }
        if wanted != mouse::HostMouse::Hover {
            self.hovered = None;
        }
        let _ = self.host.write(&out);
    }

    /// A move of the host mouse with no button down: a `hover` event
    /// when on a sprite, one more (`sprite` null) when it leaves the
    /// last one told.
    fn hover(&mut self, report: mouse::Report, engine: &mut dyn Engine) {
        if self.host_mouse != mouse::HostMouse::Hover {
            return;
        }
        let canvas = |id, x, y| engine.canvas_at(id, x, y);
        self.nozzles.hover(report.x, report.y, &canvas);
        match engine.sprite_at(report.x, report.y) {
            Some(mut data) => {
                self.hovered = Some(data["sprite"].clone());
                data["mods"] = json!(report.mods());
                self.emit_pointer("hover", data, &BTreeSet::new(), engine);
            }
            None if self.hovered.take().is_some() => {
                let data = json!({"sprite": null, "at": null, "x": report.x, "y": report.y,
                                  "frame": null, "pos": null, "mods": report.mods()});
                let heard = std::mem::take(&mut self.hover_heard);
                self.emit_pointer("hover", data, &heard, engine);
            }
            None => {}
        }
    }

    /// Take the mouse reports out of keyboard bytes: one on a sprite is
    /// a `mouse` event, when a client listens to `mouse`; another is
    /// written again as the app asked, or dropped when it did not. A
    /// move with no button down takes nothing from the app: a `hover`
    /// event, and the app's when it asked 1003.
    fn sort_mouse(&mut self, bytes: &[u8], engine: &mut dyn Engine) -> Vec<u8> {
        let mut out = Vec::with_capacity(bytes.len());
        let mut rest = bytes;
        while let Some(start) = mouse::find(rest) {
            out.extend_from_slice(&rest[..start]);
            rest = &rest[start..];
            let Some((report, len)) = mouse::parse(rest) else {
                out.extend_from_slice(&rest[..3]);
                rest = &rest[3..];
                continue;
            };
            rest = &rest[len..];
            let taken =
                lhook!(self, engine, |layer, lx| layer.on_pointer(report, lx)) == Some(true);
            if report.hover() {
                self.hover(report, engine);
                if !taken {
                    out.extend(report.encode(engine.mouse_mode()).unwrap_or_default());
                }
                continue;
            }
            // Told to an effect; taken from the program by its app's grab.
            let now = self.now();
            let canvas = |id, x, y| engine.canvas_at(id, x, y);
            let (conns, apps) = (&self.conns, &self.apps);
            let takes = |conn: ConnId| {
                let app = conns.get(&conn).and_then(|c| c.app);
                let app = app.and_then(|id| apps.as_ref()?.get(id));
                app.is_none_or(|a| {
                    !a.grants.narrowed() || a.grants.holds(grants::Permission::ClicksGrab)
                })
            };
            let by_effect = self.nozzles.click(report, now, &canvas, &takes);
            let mode = engine.mouse_mode();
            let app = |report: mouse::Report| match by_effect || taken {
                true => None,
                false => report.encode(mode),
            };
            if !self.topics.contains("mouse") {
                // Listeners of `hover` only: the clicks are the app's.
                out.extend(app(report).unwrap_or_default());
                continue;
            }
            let hit = match self.mouse_held.clone() {
                // Held: the sprite of the press, the cell of the report.
                Some(mut held) if !report.press() => {
                    let at = engine.sprite_at(report.x, report.y);
                    let same = at.as_ref().is_some_and(|at| at["sprite"] == held["sprite"]);
                    match at {
                        Some(at) if same => Some(at),
                        _ => {
                            held["x"] = json!(report.x);
                            held["y"] = json!(report.y);
                            held["at"] = Value::Null;
                            held["frame"] = Value::Null;
                            held["pos"] = Value::Null;
                            Some(held)
                        }
                    }
                }
                _ => engine.sprite_at(report.x, report.y),
            };
            match hit {
                Some(mut data) => {
                    if report.press() {
                        self.mouse_held = Some(data.clone());
                    } else if report.release {
                        self.mouse_held = None;
                    }
                    data["button"] = json!(report.button());
                    data["action"] = json!(report.action());
                    data["mods"] = json!(report.mods());
                    if !self.emit_pointer("mouse", data, &BTreeSet::new(), engine) {
                        out.extend(app(report).unwrap_or_default());
                    }
                }
                None => out.extend(app(report).unwrap_or_default()),
            }
        }
        out.extend_from_slice(rest);
        out
    }

    /// The mouse reports of keyboard bytes, the host mouse not asked:
    /// to the layer, and those it does not take to the program.
    fn offer_pointer(&mut self, bytes: &[u8], engine: &mut dyn Engine) -> Vec<u8> {
        let mut out = Vec::with_capacity(bytes.len());
        let mut rest = bytes;
        while let Some(start) = mouse::find(rest) {
            out.extend_from_slice(&rest[..start]);
            rest = &rest[start..];
            let Some((report, len)) = mouse::parse(rest) else {
                out.extend_from_slice(&rest[..3]);
                rest = &rest[3..];
                continue;
            };
            if lhook!(self, engine, |layer, lx| layer.on_pointer(report, lx)) != Some(true) {
                out.extend_from_slice(&rest[..len]);
            }
            rest = &rest[len..];
        }
        out.extend_from_slice(rest);
        out
    }

    /// Bytes of the host keyboard. An unfinished key at their end is
    /// held a moment while a widget is focused or a paste is under
    /// way: the rest of it comes with the next read. A bracketed paste
    /// holds no key: neither the hotkey nor an escape key.
    fn host_input(&mut self, bytes: &[u8], engine: &mut dyn Engine) {
        self.host_keys(bytes, true, engine);
    }

    fn host_keys(&mut self, bytes: &[u8], hold: bool, engine: &mut dyn Engine) {
        let mut all = self
            .partial
            .take()
            .map(|(held, _)| held)
            .unwrap_or_default();
        all.extend_from_slice(bytes);
        if hold && (self.pasting || engine.focus().is_some()) {
            let cut = all.len() - grab::incomplete(&all);
            if cut < all.len() {
                let tail = all.split_off(cut);
                self.partial = Some((tail, self.clock.elapsed() + PARTIAL_KEY));
            }
        }
        for piece in grab::pieces(&all, &mut self.pasting) {
            match piece {
                grab::Piece::Keys(keys) => self.host_typed(&keys, engine),
                paste => self.host_paste(paste, engine),
            }
        }
    }

    /// Keys typed on the host keyboard: ctrl+t twice in a row, while no
    /// key is grabbed, is the hotkey: the next widget that asks is
    /// focused; past the last, or when none asks, the manager. Each pair
    /// of a read in its turn; the keys between go to who has the
    /// keyboard then.
    fn host_typed(&mut self, bytes: &[u8], engine: &mut dyn Engine) {
        let bytes = match std::mem::take(&mut self.drop_release) {
            true => grab::skip_release(bytes),
            false => bytes,
        };
        let Some(hotkey) = &mut self.hotkey else {
            return self.forward_input(bytes, engine);
        };
        let armed = self.grab.is_none() && self.cfg.hotkey.is_some();
        let hides = !self.typed_by_client;
        for part in hotkey.parts(bytes, self.clock.elapsed(), armed, hides) {
            match part {
                hotkey::Part::Keys(keys) => self.forward_input(&keys, engine),
                hotkey::Part::Hide => self.veil_next(engine),
                hotkey::Part::Pair => {
                    // The manager up and no widget focused: the pair ends it.
                    let now = self.now();
                    let menu = engine.focus().is_none() && self.manager_runs();
                    let focused = !menu && hook!(self, engine, now, |ctx| engine.focus_next(ctx));
                    if !focused && !self.hotkey_pressed() {
                        let _ = self.host.write(b"\x07");
                    }
                }
            }
        }
    }

    /// Pasted text: the focused widget's, as text; under a grab of
    /// every key, key by key; else the app's.
    fn host_paste(&mut self, paste: grab::Piece, engine: &mut dyn Engine) {
        // A ctrl+t held is not the first of a pair.
        if let Some(hotkey) = &mut self.hotkey {
            let held = hotkey.flush();
            self.forward_input(&held, engine);
        }
        if let Some(grab) = &self.grab {
            let sorted = grab.sort_paste(&paste.bytes());
            let conn = grab.conn;
            for (name, key) in sorted.taken {
                let data = json!({"key": name, "bytes": keys::base64_encode(&key),
                                  "grabbed": true});
                self.send_event(conn, "input", data, engine);
            }
            return self.forward_app(&sorted.forward, engine);
        }
        match (engine.focus(), &paste) {
            (Some(focus), grab::Piece::Paste { text, .. }) => {
                if !text.is_empty() {
                    let data = json!({"widget": focus.widget,
                                      "paste": String::from_utf8_lossy(text)});
                    self.send_event(focus.conn, "input", data, engine);
                }
            }
            _ => self.forward_app(&paste.bytes(), engine),
        }
    }

    /// The key that hides all, pressed: hidden, told apart, shown.
    /// Each connection told by the identity of its app, else its name;
    /// one of no app is the user's hand.
    fn veil_next(&mut self, engine: &mut dyn Engine) {
        let apps = self.apps.as_ref();
        let names = self.conns.keys().map(|conn| {
            let app = apps.and_then(|apps| apps.get(apps.of_conn(*conn)?));
            let name = match app {
                Some(app) => (app.identity.as_ref()).map_or_else(|| app.name.clone(), |i| i.key()),
                None => "user".to_string(),
            };
            (conn.0, name)
        });
        self.veil = self.veil.next(names.collect());
        engine.veil(self.veil.clone());
        self.repaint = true;
    }

    /// The child of the hotkey runs.
    fn manager_runs(&self) -> bool {
        (self.hotkey_app.zip(self.apps.as_ref()))
            .and_then(|(id, apps)| apps.get(id))
            .is_some_and(|app| app.state != State::Exited)
    }

    /// The hotkey: end its app when it runs, else start it. False: it
    /// did not start.
    fn hotkey_pressed(&mut self) -> bool {
        let now = self.now();
        let (Some(apps), Some(command)) = (&mut self.apps, &self.cfg.hotkey) else {
            return false;
        };
        // One that ended and is still in the table does not run.
        let state = |id: &u64| apps.get(*id).map(|app| app.state);
        match self.hotkey_app.and_then(|id| Some((id, state(&id)?))) {
            Some((id, State::Exited)) => {
                let _ = apps.forget(id);
            }
            Some((id, _)) => return apps.stop(id, now).is_ok(),
            None => {}
        }
        self.hotkey_app = apps
            .start(command.clone(), Some("manage".into()), true, now)
            .ok();
        self.hotkey_app.is_some()
    }

    /// Keyboard bytes on their way to the app.
    fn forward_input(&mut self, bytes: &[u8], engine: &mut dyn Engine) {
        let sorted;
        let bytes = if self.host_mouse != mouse::HostMouse::Off {
            sorted = self.sort_mouse(bytes, engine);
            &sorted[..]
        } else if self.layer.is_some() {
            sorted = self.offer_pointer(bytes, engine);
            &sorted[..]
        } else {
            bytes
        };
        let held;
        let bytes = match &self.grab {
            Some(grab) => {
                let sorted = grab.sort(bytes);
                let conn = grab.conn;
                for (name, key) in sorted.taken {
                    let data = json!({"key": name, "bytes": keys::base64_encode(&key),
                                      "grabbed": true});
                    self.send_event(conn, "input", data, engine);
                }
                if sorted.released {
                    self.grab = None;
                    self.send_event(conn, "input", json!({"released": "escape"}), engine);
                    self.drop_release = sorted.forward.is_empty();
                }
                held = sorted.forward;
                &held[..]
            }
            None => match engine.focus() {
                // The keys are the focused widget's; a report of the
                // mouse or of the host's window is no key.
                Some(focus) => {
                    let sorted =
                        grab::sort_keys(bytes, &focus.escape, &focus.close, false, |_| true);
                    for (name, key) in sorted.taken {
                        let data = json!({"key": name, "bytes": keys::base64_encode(&key),
                                          "widget": focus.widget});
                        self.send_event(focus.conn, "input", data, engine);
                    }
                    if sorted.released || sorted.closed {
                        let now = self.now();
                        match sorted.closed {
                            true => hook!(self, engine, now, |ctx| engine.focus_close(ctx)),
                            false => hook!(self, engine, now, |ctx| engine.focus_escape(ctx)),
                        }
                        self.drop_release = sorted.forward.is_empty();
                    }
                    held = sorted.forward;
                    &held[..]
                }
                None => bytes,
            },
        };
        self.forward_app(bytes, engine);
    }

    /// Keyboard bytes for the app.
    fn forward_app(&mut self, bytes: &[u8], engine: &mut dyn Engine) {
        if bytes.is_empty() {
            return;
        }
        let forward = hook!(self, engine, self.now(), |ctx| {
            if ctx.has_subscribers("input") {
                ctx.emit("input", json!({"bytes": keys::base64_encode(bytes)}));
            }
            engine.on_input(bytes, ctx)
        });
        if forward {
            self.paged(bytes, engine);
            self.pty_queue.extend_from_slice(bytes);
        }
    }

    /// Tell the engine of the page keys and wheel notches among bytes
    /// on their way to the app.
    fn paged(&self, bytes: &[u8], engine: &mut dyn Engine) {
        let now = self.now();
        for (dy, at) in paging::scan(bytes) {
            engine.on_paged(dy, at, now);
        }
    }

    /// The host colours changed: the engine mixes with them in the next
    /// repaint; topic `colors`.
    fn colors_changed(&mut self, engine: &mut dyn Engine) {
        let (colors, data) = (self.colors.colors, self.colors.json());
        let now = self.now();
        if let Some(recorder) = &mut self.recorder {
            recorder.host_colors(now, colors);
        }
        hook!(self, engine, now, |ctx| {
            engine.on_host_colors(colors, ctx);
            ctx.emit("colors", data);
            ctx.request_repaint();
        });
    }

    /// `session.colors {fg, bg, ask}`: set the host colours; `ask`: ask
    /// the host again for those not given. The colours as they are now.
    fn session_colors(
        &mut self,
        params: &Value,
        engine: &mut dyn Engine,
    ) -> Result<Value, RpcError> {
        use crate::hostcolors::{Change, Source};
        let change = Change::parse(params).map_err(RpcError::bad_params)?;
        let mut changed = false;
        for (which, rgb) in change.colors.into_iter().enumerate() {
            if let Some(rgb) = rgb {
                changed |= self.colors.set(which, rgb, Source::Client);
            }
        }
        let asked = change.ask
            && self
                .ask_host(change.colors[0].is_none(), change.colors[1].is_none())
                .map_err(|e| RpcError::new(ErrorCode::Internal, e.to_string()))?;
        if changed {
            self.colors_changed(engine);
        }
        let mut out = self.colors.json();
        out["asked"] = json!(asked);
        Ok(out)
    }

    /// Ask the host terminal for the default colours nobody gave. The
    /// replies come with the keys.
    fn ask_host_colors(&mut self) -> io::Result<()> {
        use crate::hostcolors::Source;
        let ask = |source: Source| source == Source::Default;
        let (fg, bg) = (ask(self.colors.from[0]), ask(self.colors.from[1]));
        self.ask_host(fg, bg).map(|_| ())
    }

    /// Ask the host for its foreground, its background. Whether asked.
    fn ask_host(&mut self, fg: bool, bg: bool) -> io::Result<bool> {
        if !self.cfg.ask_host_colors
            || !self.host.interactive
            || !rustix::termios::isatty(rustix::stdio::stdout())
            || !(fg || bg)
        {
            return Ok(false);
        }
        self.replies.expect(fg, bg);
        self.replies_until = Some(self.now() + HOST_COLORS_WAIT);
        if fg {
            self.host.write(QUERY_FG)?;
        }
        if bg {
            self.host.write(QUERY_BG)?;
        }
        Ok(true)
    }

    /// Type queued bytes into the app, as much as the pty takes.
    fn flush_pty(&mut self) {
        let mut sent = 0;
        let Some(pty) = &self.pty else {
            // A tape reads nothing.
            self.pty_queue.clear();
            return;
        };
        while sent < self.pty_queue.len() {
            match rustix::io::write(&pty.master, &self.pty_queue[sent..]) {
                Ok(0) => break,
                Ok(n) => sent += n,
                Err(Errno::INTR) => {}
                Err(Errno::AGAIN) => break,
                Err(_) => {
                    // The app is gone; nobody will read this.
                    sent = self.pty_queue.len();
                }
            }
        }
        if let Some(recorder) = &mut self.recorder {
            recorder.input(self.clock.elapsed(), &self.pty_queue[..sent]);
        }
        self.pty_queue.drain(..sent);
    }

    fn reap(&mut self) -> io::Result<()> {
        if self.exit_status.is_none()
            && let Some(pty) = &mut self.pty
            && let Some(status) = pty.child.try_wait()?
        {
            self.exit_status = Some(
                status
                    .code()
                    .unwrap_or_else(|| 128 + status.signal().unwrap_or(0)),
            );
        }
        let now = self.now();
        if let Some(apps) = &mut self.apps {
            apps.reap(now);
        }
        Ok(())
    }

    /// A fatal signal reached the driver: hang up the app.
    fn terminate(&mut self, signal: i32) -> i32 {
        if let Some(pty) = &mut self.pty
            && let Some(pid) = Pid::from_raw(self.info.pid as i32)
        {
            let _ = kill_process_group(pid, Signal::HUP);
            let deadline = Instant::now() + Duration::from_millis(300);
            while Instant::now() < deadline && matches!(pty.child.try_wait(), Ok(None)) {
                std::thread::sleep(Duration::from_millis(10));
            }
            if matches!(pty.child.try_wait(), Ok(None)) {
                let _ = kill_process_group(pid, Signal::KILL);
                let _ = pty.child.wait();
            }
        }
        128 + signal
    }

    fn resize_from_host(&mut self, engine: &mut dyn Engine) -> io::Result<()> {
        match self.host.size() {
            Some((cols, rows)) => self.resize(engine, cols, rows),
            None => Ok(()),
        }
    }

    fn resize(&mut self, engine: &mut dyn Engine, cols: u16, rows: u16) -> io::Result<()> {
        if (cols, rows) == (self.info.cols, self.info.rows) {
            return Ok(());
        }
        self.info.cols = cols;
        self.info.rows = rows;
        let now = self.now();
        if let Some(pty) = &self.pty {
            // Also signals SIGWINCH to the app.
            pty::set_winsize(pty.master.as_fd(), cols, rows)?;
        }
        if let Some(recorder) = &mut self.recorder {
            recorder.resize(now, cols, rows);
        }
        self.show_ask(engine);
        let mut out = Vec::new();
        hook!(self, engine, now, |ctx| {
            engine.on_resize(cols, rows, now, &mut out, ctx);
            ctx.emit("size", json!({"size": [cols, rows]}));
        });
        lhook!(self, engine, |layer, lx| layer.on_resize(cols, rows, lx));
        self.host.write(&out)
    }

    fn accept(&mut self, engine: &mut dyn Engine) {
        let me = rustix::process::getuid().as_raw();
        while let Ok((stream, _)) = self.listener.accept() {
            // This user or root, whatever the modes on the way say.
            let cred = rustix::net::sockopt::socket_peercred(&stream).ok();
            let ours = cred.is_some_and(|c| c.uid.as_raw() == me || c.uid.is_root());
            if !ours || self.conns.len() >= MAX_CONNS {
                continue;
            }
            let Ok(mut conn) = Conn::new(stream) else {
                continue;
            };
            let mut hello = self.hello();
            let id = ConnId(self.next_conn);
            self.next_conn += 1;
            let now = self.now();
            if let Some(apps) = &mut self.apps {
                let peer = cred.map(|cred| cred.pid.as_raw_nonzero().get() as u32);
                match apps.attach(id, peer, true, now) {
                    // One more connection of a paused child: paused too.
                    Some(app) => {
                        let app = apps.get(app);
                        conn.paused = app.is_some_and(|app| app.state == State::Paused);
                        // A child that holds less than `text`: its
                        // `hello` tells no more, token or not.
                        if let Some(degree) = app.and_then(|app| app.grants.cut()) {
                            hello = lower::hello(hello, degree);
                        }
                    }
                    // A client is entered at its first request.
                    None => conn.peer = peer,
                }
            }
            if self.layer.is_some() {
                let peer = Peer {
                    pid: cred.map(|c| c.pid.as_raw_nonzero().get() as u32),
                    uid: cred.map(|c| c.uid.as_raw()),
                };
                self.peers.insert(id, peer);
                if let Some(layer) = &self.layer {
                    hello["layer"] = json!(layer.name());
                }
                lhook!(self, engine, |layer, lx| layer
                    .on_hello(id, peer, &mut hello, lx));
            }
            conn.send(&event("hello", hello));
            let paused = conn.paused;
            self.conns.insert(id, conn);
            if paused {
                hook!(self, engine, now, |ctx| engine.hide_owner(id, true, ctx));
            }
        }
    }

    fn pump_conn(&mut self, id: ConnId, engine: &mut dyn Engine) {
        let Some(conn) = self.conns.get_mut(&id) else {
            return;
        };
        for line in conn.read() {
            let request: Request = match serde_json::from_slice(&line) {
                Ok(request) => request,
                Err(e) => {
                    let id_value = serde_json::from_slice::<Value>(&line)
                        .ok()
                        .and_then(|v| v.get("id").cloned())
                        .unwrap_or(Value::Null);
                    let error = RpcError::new(ErrorCode::BadRequest, e.to_string());
                    self.respond(id, &id_value, Err(error));
                    continue;
                }
            };
            let Request {
                id: request_id,
                mut method,
                params,
            } = request;
            let asked = self.request(id, &mut method, params, engine, false);
            if let Some(conn) = self.conns.get_mut(&id) {
                conn.asked = true;
            }
            match asked {
                Asked::Done(result) => {
                    // A token not known: answered, then closed.
                    let refused = method == "auth"
                        && matches!(&result, Err(e) if e.code == ErrorCode::Denied);
                    self.respond(id, &request_id, result);
                    if let Some(conn) = self.conns.get_mut(&id).filter(|_| refused) {
                        conn.dead = true;
                    }
                    for (to, topic, data) in std::mem::take(&mut self.after) {
                        self.tell(to, &topic, data, How::Snapshot, engine);
                    }
                }
                Asked::Pending => {
                    // The engine holds the token allocated last.
                    self.pending
                        .insert(Token(self.next_token - 1), (id, request_id));
                }
                Asked::Held(held) => {
                    self.held.insert(held, (id, request_id));
                }
            }
        }
    }

    fn respond(&mut self, conn: ConnId, id: &Value, result: Result<Value, RpcError>) {
        if let Some(conn) = self.conns.get_mut(&conn) {
            conn.send(&response(id, result));
        }
    }

    /// A request through the layer: `before`, the driver, `after`.
    fn request(
        &mut self,
        conn: ConnId,
        method: &mut String,
        mut params: Value,
        engine: &mut dyn Engine,
        in_batch: bool,
    ) -> Asked {
        if self.layer.is_none() {
            return match self.dispatch(conn, method, params, engine, in_batch) {
                Some(answer) => Asked::Done(answer),
                None => Asked::Pending,
            };
        }
        let id = ReqId(self.next_req);
        self.next_req += 1;
        let first = !in_batch && self.conns.get(&conn).is_some_and(|c| !c.asked);
        let before = lhook!(self, engine, |layer, lx| {
            let mut req = Req {
                conn,
                id,
                method: &mut *method,
                params: &mut params,
                in_batch,
                first,
            };
            layer.before(&mut req, lx)
        });
        let mut answer = match before.unwrap_or(Before::Pass) {
            Before::Pass => match self.dispatch(conn, method, params, engine, in_batch) {
                Some(answer) => answer,
                None => {
                    let token = Token(self.next_token - 1);
                    self.asked.insert(token, (id, method.clone()));
                    return Asked::Pending;
                }
            },
            Before::Answer(answer) => answer,
            Before::Hold if in_batch => Err(RpcError::new(
                ErrorCode::BadRequest,
                format!("{method}: held, not allowed in a batch"),
            )),
            Before::Hold => return Asked::Held(id),
        };
        lhook!(self, engine, |layer, lx| layer.after(
            conn,
            id,
            method,
            &mut answer,
            lx
        ));
        Asked::Done(answer)
    }

    /// Deliver what a hook of the layer made happen.
    fn settle(&mut self, engine: &mut dyn Engine) {
        while !self.queued.is_empty() {
            for queued in std::mem::take(&mut self.queued) {
                match queued {
                    lx::Queued::Fx(fx) => self.apply(fx, engine),
                    lx::Queued::Emit(topic, data) => self.emit(&topic, data, engine),
                    lx::Queued::Tell(conn, topic, data, how) => {
                        self.tell(conn, &topic, data, how, engine)
                    }
                }
            }
        }
        if std::mem::take(&mut self.stale) {
            self.refresh_topics();
            self.sync_host_mouse(engine);
        }
    }

    /// Answer a request. `None`: the engine left it pending.
    fn dispatch(
        &mut self,
        conn: ConnId,
        method: &str,
        mut params: Value,
        engine: &mut dyn Engine,
        in_batch: bool,
    ) -> Option<Result<Value, RpcError>> {
        // The pointer told to an effect: the driver's flags.
        let flags = nozzle::take_flags(method, &mut params);
        let id = params.get("id").and_then(Value::as_u64);
        let answer = self.dispatch_checked(conn, method, params, engine, in_batch);
        if let (Some(flags), Some(Ok(answer))) = (flags, &answer)
            && let Some(id) = id.or_else(|| answer.get("id").and_then(Value::as_u64))
        {
            self.nozzles.note(conn, id, flags);
            self.refresh_topics();
            self.sync_host_mouse(engine);
        }
        answer
    }

    fn dispatch_checked(
        &mut self,
        conn: ConnId,
        method: &str,
        mut params: Value,
        engine: &mut dyn Engine,
        in_batch: bool,
    ) -> Option<Result<Value, RpcError>> {
        // A process that came from elsewhere is an app (a client) from
        // its first request that is not on the table itself: a verb of
        // `ptyrc manage` is none.
        if !method.starts_with("app.")
            && let Some(apps) = &mut self.apps
            && let Some(peer) = self.conns.get_mut(&conn).and_then(|c| c.peer.take())
        {
            apps.attach(conn, Some(peer), false, self.clock.elapsed());
        }
        if method == "auth" {
            return Some(self.auth(conn, &params, in_batch));
        }
        // The check: every request of an app, the calls of a batch one
        // by one. A connection without a token is the user's.
        if let Verdict::Denied(why) = self.verdict(conn, method, &params) {
            return Some(Err(grants::denied(method, why)));
        }
        // Host functions: answered by the driver.
        if hostfn::is_host(method) {
            return self.host_call(conn, method, params, in_batch);
        }
        // An app that does not hold the whole session sees its own.
        let own = self.own(conn);
        if let Some(own) = &own {
            let now = self.now();
            if let Err(e) = self.own_params(own, method, &mut params) {
                return Some(Err(e));
            }
            // Its frame gone: what it draws is shown nowhere, not refused.
            let frame = params.get("frame").and_then(Value::as_u64);
            if let Some(frame) = frame.filter(|f| *f != 0 && own.frame() == Some(*f as u32))
                && self.frame_id(conn, json!(frame), engine).is_err()
            {
                params["frame"] = json!(crate::rpc::NOWHERE);
            }
            if let Err(e) = self.own_limits(conn, own, method, &params, engine, now) {
                return Some(Err(e));
            }
            // Below `shape`, told unscrolled: its frame cells, the view's.
            if own.degree < Degree::Shape
                && matches!(method, "draw.put" | "draw.update" | "draw.ext")
            {
                let frame = params.get("frame").and_then(Value::as_u64);
                let frame = (frame.and_then(|f| u32::try_from(f).ok())).or(own.frame());
                let origin = engine.view_of(frame.unwrap_or(ptyrc_core::RAW));
                lower::in_view(&mut params, origin.map_or([0, 0], |(_, origin)| origin));
            }
            // Below `layout`: its reads of its surface, told as frame 0.
            let view = self.read_view(conn, own, engine);
            // What it may be pointed at by default: a widget, a sprite in
            // front (the host mouse is asked for it).
            let front = params
                .get("layer")
                .and_then(Value::as_i64)
                .is_some_and(|l| l > 0);
            let pointable = method == "widget.show"
                || (front && matches!(method, "draw.put" | "draw.ext" | "draw.update"));
            let answer = self.cut_answer(conn, method, params, engine, in_batch, view);
            let answer = answer.map(|answer| {
                let mut answer = answer.map_err(lower::scrub)?;
                self.own_answer(conn, own, method, &mut answer);
                if own.degree < Degree::Shape {
                    let origin = |f: u64| Some(engine.view_of(u32::try_from(f).ok()?)?.1);
                    lower::unscrolled(&mut answer, &origin);
                }
                if let Some((_, at)) = view {
                    lower::on_surface(&mut answer, at);
                }
                Ok(answer)
            });
            if pointable && matches!(answer, Some(Ok(_))) && self.pointable.insert(conn) {
                self.refresh_topics();
                self.sync_host_mouse(engine);
            }
            return answer;
        }
        self.cut_answer(conn, method, params, engine, in_batch, None)
    }

    /// `answer`, cut to the degree of an app below `text`; `view`: the
    /// frame it reads below `layout` and the corner of its view.
    fn cut_answer(
        &mut self,
        conn: ConnId,
        method: &str,
        params: Value,
        engine: &mut dyn Engine,
        in_batch: bool,
        view: Option<ReadView>,
    ) -> Option<Result<Value, RpcError>> {
        let lower = matches!(self.verdict(conn, method, &params), Verdict::Lower(_));
        // An app below `text`: its answers cut to its degree.
        let Some((degree, words, hand)) = self.cut_of(conn) else {
            return self.answer(conn, method, params, engine, in_batch);
        };
        let read = view.map_or(ptyrc_core::RAW, |(frame, _)| frame);
        let answer = match lower::plan(method, &params, degree, &words, &hand, read) {
            // Fail closed: lowered by the table, not planned.
            Plan::Pass if lower => Some(Err(grants::denied(method, Why::Unlisted))),
            Plan::Pass => self.answer(conn, method, params, engine, in_batch),
            Plan::Answer(mut value) => {
                value["degree"] = json!(degree.name());
                Some(Ok(value))
            }
            Plan::Ask(method, params, cut) => {
                match self.answer(conn, method, params, engine, in_batch) {
                    Some(answer) => Some(answer.map(|value| cut.apply(value, degree))),
                    None => {
                        // Pending: cut when the engine completes it.
                        self.cuts
                            .insert(Token(self.next_token - 1), (cut, degree, view));
                        None
                    }
                }
            }
        };
        answer.map(|answer| answer.map_err(lower::scrub))
    }

    /// The degree and the words of `conn` when its answers are cut: an
    /// app that holds less than `text`.
    fn cut_of(&self, conn: ConnId) -> Option<(Degree, Vec<String>, grants::Hand)> {
        let (_, held) = self.asker(conn).ok()??;
        Some((held.cut()?, held.words.clone(), held.hand.clone()))
    }

    /// Answer a request that passed the check.
    fn answer(
        &mut self,
        conn: ConnId,
        method: &str,
        params: Value,
        engine: &mut dyn Engine,
        in_batch: bool,
    ) -> Option<Result<Value, RpcError>> {
        Some(match method {
            "session.info" => Ok(self.session_info(engine)),
            "session.resize" => self.session_resize(&params, engine),
            "session.colors" => self.session_colors(&params, engine),
            "session.handoff" => self.session_handoff(&params),
            "subscribe" => self.subscribe(conn, &params, engine),
            "input.send" => self.input_send(&params, engine),
            "input.click" => self.input_click(&params, engine),
            "input.grab" if engine.focus().is_some() => Err(RpcError::new(
                ErrorCode::NotUsable,
                "a widget is focused: it has the keys",
            )
            .with_hint("`widget.blur` drops the focus (ptyrc focus --none)")),
            "input.grab" => self.input_grab(conn, &params),
            "widget.ask"
                if self.cfg.hotkey.is_none() && params.get("escape") == Some(&json!(false)) =>
            {
                Err(RpcError::new(
                    ErrorCode::NotUsable,
                    "escape: false, and the session has no hotkey: the focus could not be left",
                )
                .with_hint("name an escape key (esc when absent)"))
            }
            "widget.focus" if self.grab.is_some() => Err(RpcError::new(
                ErrorCode::NotUsable,
                "a client holds the keys (`input.grab`)",
            )
            .with_hint("the focus is given once the keys are released")),
            "input.release" => {
                self.grab.take_if(|g| g.conn == conn);
                Ok(json!({}))
            }
            _ if method.starts_with("tape.") => self.tape(method, &params, in_batch)?,
            _ if method.starts_with("app.") => {
                match self.ask_first(conn, method, &params, in_batch) {
                    Ok(true) => {
                        self.show_ask(engine);
                        return None;
                    }
                    Ok(false) => self.app_call(conn, method, &params, engine),
                    Err(e) => Err(e),
                }
            }
            "batch" if in_batch => Err(RpcError::new(ErrorCode::BadRequest, "batch inside batch")),
            "batch" => self.batch(conn, params, engine),
            _ => {
                let token = Token(self.next_token);
                self.next_token += 1;
                let now = self.now();
                match hook!(self, engine, now, |ctx| engine
                    .handle(conn, token, method, params, ctx))
                {
                    Reply::Ok(value) => Ok(value),
                    Reply::Err(error) => Err(error),
                    Reply::Pending if in_batch => Err(RpcError::new(
                        ErrorCode::BadRequest,
                        format!("{method}: not allowed in a batch"),
                    )),
                    Reply::Pending => return None,
                }
            }
        })
    }

    /// Who `conn` is and what it holds. `Ok(None)`: the user's hand.
    /// `Err`: bound to an app (`auth`) that left the table.
    fn asker(&self, conn: ConnId) -> Result<Option<(&Identity, &Grants)>, Why> {
        let Some(id) = self.conns.get(&conn).and_then(|c| c.app) else {
            return Ok(None);
        };
        let app = self.apps.as_ref().and_then(|apps| apps.get(id));
        match app.and_then(|a| Some((a.identity.as_ref()?, &a.grants))) {
            Some(asker) => Ok(Some(asker)),
            None => Err(Why::Gone),
        }
    }

    /// The check of a request of `conn`.
    fn verdict(&self, conn: ConnId, method: &str, params: &Value) -> Verdict {
        match self.asker(conn) {
            Ok(None) => Verdict::Allow,
            Ok(Some((who, held))) => grants::check(who, held, method, params),
            Err(why) => Verdict::Denied(why),
        }
    }

    /// `auth`: bind the connection to the child whose token it is.
    fn auth(&mut self, conn: ConnId, params: &Value, in_batch: bool) -> Result<Value, RpcError> {
        let first = self.conns.get(&conn).is_some_and(|c| !c.asked);
        if in_batch || !first {
            return Err(RpcError::new(
                ErrorCode::BadRequest,
                "auth: the first request of a connection, or none",
            ));
        }
        let token = params
            .get("token")
            .and_then(Value::as_str)
            .ok_or_else(|| RpcError::bad_params("token: a string"))?;
        let now = self.now();
        let app = self
            .apps
            .as_mut()
            .and_then(|apps| apps.auth(conn, token, now));
        let Some((id, who)) = app.and_then(|a| Some((a.id, a.identity.as_ref()?.key()))) else {
            return Err(
                RpcError::new(ErrorCode::Denied, "auth: token not known").with_hint(
                    "a token is of one app the driver started or enrolled, for its own \
                     connections ($PTYRC_TOKEN, with $PTYRC_SOCKET); without one a connection \
                     is the user's",
                ),
            );
        };
        if let Some(conn) = self.conns.get_mut(&conn) {
            conn.app = Some(id);
        }
        Ok(json!({"app": id, "identity": who}))
    }

    fn session_info(&self, engine: &dyn Engine) -> Value {
        let mut info = self.hello();
        let object = info.as_object_mut().expect("hello is an object");
        object.insert("exited".into(), json!(self.exit_status.is_some()));
        object.insert("grabbed".into(), json!(self.grab.is_some()));
        object.insert("handoff".into(), json!(self.cfg.handoff));
        if let Value::Object(extras) = engine.session_extras() {
            object.extend(extras);
        }
        if let Some(player) = &self.player {
            object.insert("tape".into(), player.status_json());
        }
        info
    }

    /// The end of the app is a handoff: `run` tells its caller to take the
    /// host terminal. The app is hung up, unless `hangup` is false: the
    /// client makes it leave.
    fn session_handoff(&mut self, params: &Value) -> Result<Value, RpcError> {
        if !self.cfg.handoff {
            return Err(
                RpcError::new(ErrorCode::BadRequest, "this session has no successor")
                    .with_hint("a session of `ptyrc tmux attach` has one"),
            );
        }
        let hangup = match params.get("hangup") {
            None | Some(Value::Null) => true,
            Some(Value::Bool(hangup)) => *hangup,
            Some(_) => return Err(RpcError::bad_params("hangup: not a boolean")),
        };
        self.handoff = true;
        if hangup && self.handoff_kill.is_none() {
            self.handoff_kill = Some(self.now() + HANDOFF_WAIT);
            self.signal_app(Signal::HUP);
        }
        Ok(json!({}))
    }

    fn signal_app(&self, signal: Signal) {
        if self.pty.is_some()
            && self.exit_status.is_none()
            && let Some(pid) = Pid::from_raw(self.info.pid as i32)
        {
            let _ = kill_process_group(pid, signal);
        }
    }

    fn session_resize(
        &mut self,
        params: &Value,
        engine: &mut dyn Engine,
    ) -> Result<Value, RpcError> {
        if !self.info.headless {
            return Err(
                RpcError::new(ErrorCode::BadRequest, "the host terminal sets the size")
                    .with_hint("only a headless session is resized: ptyrc run --headless"),
            );
        }
        let size = params
            .get("size")
            .and_then(Value::as_array)
            .filter(|s| s.len() == 2);
        let dim = |i: usize| {
            size.and_then(|s| s[i].as_u64())
                .filter(|&n| (1..=4096).contains(&n))
        };
        let (Some(cols), Some(rows)) = (dim(0), dim(1)) else {
            return Err(RpcError::bad_params("size: [cols, rows]"));
        };
        self.resize(engine, cols as u16, rows as u16)
            .map_err(|e| RpcError::new(ErrorCode::Internal, e.to_string()))?;
        Ok(json!({}))
    }

    fn subscribe(
        &mut self,
        conn: ConnId,
        params: &Value,
        engine: &mut dyn Engine,
    ) -> Result<Value, RpcError> {
        let topics = params
            .get("topics")
            .and_then(Value::as_array)
            .and_then(|a| {
                a.iter()
                    .map(|t| t.as_str().map(str::to_string))
                    .collect::<Option<Vec<_>>>()
            })
            .ok_or_else(|| RpcError::bad_params("topics: array of strings"))?;
        if let Some(bad) = topics.iter().find(|t| !TOPICS.contains(&t.as_str())) {
            return Err(
                RpcError::bad_params(format!("no such topic: {bad}")).with_hint(format!(
                    "{}topics: {}",
                    suggest::did_you_mean(bad, TOPICS),
                    TOPICS.join(", ")
                )),
            );
        }
        // A topic the app does not hold: subscribed, no event comes
        // (`ear`, at each event: a grant given later is heard).
        let cut = self.cut_of(conn);
        let mut silent = Vec::new();
        if let Some((who, held)) = self
            .asker(conn)
            .map_err(|why| grants::denied("subscribe", why))?
        {
            for topic in &topics {
                match grants::check_topic(who, held, topic) {
                    Verdict::Allow => {}
                    Verdict::Lower(_) => silent.push(topic.clone()),
                    Verdict::Denied(why) => {
                        return Err(grants::denied(&format!("subscribe: {topic}"), why));
                    }
                }
            }
        }
        let snapshot = match params.get("snapshot") {
            None => false,
            Some(Value::Bool(snapshot)) => *snapshot,
            Some(_) => return Err(RpcError::bad_params("snapshot: true or false")),
        };
        if snapshot {
            // Sent after the answer, to this client only.
            for topic in topics.iter().filter(|t| !silent.contains(t)) {
                let state = self.topic_state(topic, engine, false);
                let state = (state.into_iter()).filter_map(|data| match topic == "widgets" {
                    true => self.widget_to(conn, &data).unwrap_or(Some(data)),
                    false => Some(data),
                });
                let state: Vec<Value> = state.collect();
                let state = state.into_iter().map(|data| match &cut {
                    Some((degree, _, _)) => lower::event(topic, data, *degree),
                    None => data,
                });
                self.after
                    .extend(state.map(|data| (conn, topic.clone(), data)));
            }
        }
        if let Some(apps) = self
            .apps
            .as_mut()
            .filter(|_| topics.iter().any(|t| t == "move"))
        {
            // Its app now moves by itself: told on the topic `apps`.
            apps.touch(conn);
        }
        if let Some(conn) = self.conns.get_mut(&conn) {
            conn.topics.extend(topics);
        }
        self.refresh_topics();
        self.sync_host_mouse(engine);
        // A tick, so that the engine sees the new topics.
        self.repaint = true;
        Ok(json!({}))
    }

    /// The state of `topic` now, as the data of events. `resume`: for a
    /// connection that was paused, and missed what was sent meanwhile.
    fn topic_state(&mut self, topic: &str, engine: &mut dyn Engine, resume: bool) -> Vec<Value> {
        let now = self.now();
        match topic {
            "size" => vec![json!({"size": [self.info.cols, self.info.rows]})],
            "apps" => self.app_infos(None, engine),
            topic if resume => engine.resume_events(topic, now),
            topic => engine.snapshot(topic, now),
        }
    }

    /// The info of every app, by id. `me`: the connection that asks.
    fn app_infos(&self, me: Option<ConnId>, engine: &dyn Engine) -> Vec<Value> {
        let ids = self.apps.iter().flat_map(|apps| apps.iter().map(|a| a.id));
        ids.filter_map(|id| self.app_info(id, me, engine)).collect()
    }

    /// The info of an app: the table's, and `moves`.
    fn app_info(&self, id: u64, me: Option<ConnId>, engine: &dyn Engine) -> Option<Value> {
        let apps = self.apps.as_ref()?;
        let owned = |conn| engine.owned(conn);
        let mut info = apps.info(id, self.now(), me, &owned)?;
        info["moves"] = json!(self.moves(id));
        Some(info)
    }

    /// `app.move` moves it live: a connection subscribed to `move`, or
    /// a surface on a frame, moved by the driver.
    fn moves(&self, id: u64) -> bool {
        !self.movers(id).is_empty() || self.surface_frame(id).is_some()
    }

    /// The connections of an app subscribed to `move`.
    fn movers(&self, id: u64) -> Vec<ConnId> {
        let conns = (self.apps.as_ref())
            .and_then(|apps| apps.get(id))
            .map(|app| app.conns.iter());
        let moves = |c: &&ConnId| self.conns.get(c).is_some_and(|c| c.topics.contains("move"));
        conns.into_iter().flatten().filter(moves).copied().collect()
    }

    fn no_app(apps: &Apps, id: u64) -> RpcError {
        let names: Vec<String> = (apps.iter())
            .map(|a| format!("{} ({})", a.id, a.name))
            .collect();
        RpcError::new(ErrorCode::NoSprite, format!("no such app: {id}")).with_hint(
            match names.is_empty() {
                true => "no app; start one: ptyrc manage start APP".to_string(),
                false => format!("apps: {}", names.join(", ")),
            },
        )
    }

    /// `app.move`: an app with a surface on a frame moved there; one
    /// that moves by itself told.
    fn app_move(
        &mut self,
        conn: ConnId,
        params: &Value,
        engine: &mut dyn Engine,
    ) -> Result<Value, RpcError> {
        let id = (params.get("app").and_then(Value::as_u64))
            .ok_or_else(|| RpcError::bad_params("app: the id of an app"))?;
        let frame = (params.get("frame").filter(|f| !f.is_null()))
            .ok_or_else(|| RpcError::bad_params("frame: an id or a name"))?;
        let apps = self.apps.as_ref().expect("checked by the caller");
        let app = apps.get(id).ok_or_else(|| Self::no_app(apps, id))?;
        let movers = self.movers(id);
        let why = match app.state {
            State::Exited => Some("has exited"),
            State::Paused => Some("is paused"),
            State::Running if !self.moves(id) => Some("does not move by itself"),
            State::Running => None,
        };
        if let Some(why) = why {
            return Err(
                RpcError::new(ErrorCode::NotUsable, format!("app {id} {why}")).with_hint(format!(
                    "restart it there: ptyrc manage move --restart {id} FRAME"
                )),
            );
        }
        let frame = self.frame_id(conn, frame.clone(), engine)?;
        // An app with a surface is clipped to the frame it is moved to,
        // its sprites along, told; another is told.
        if !self.move_surface(id, frame, engine) {
            for mover in movers {
                self.send_move(mover, frame, engine);
            }
        }
        Ok(json!({"app": self.app_info(id, Some(conn), engine), "frame": frame}))
    }

    /// The id of a frame named as any frame name, with the same errors.
    fn frame_id(
        &mut self,
        conn: ConnId,
        frame: Value,
        engine: &mut dyn Engine,
    ) -> Result<u32, RpcError> {
        let found = self.frame_info(conn, frame, engine)?;
        (found["id"].as_u64())
            .and_then(|id| u32::try_from(id).ok())
            .ok_or_else(|| RpcError::new(ErrorCode::Internal, "frame.get: no id"))
    }

    /// The info of `frame`, as `frame.get` tells it to the user.
    fn frame_info(
        &mut self,
        conn: ConnId,
        frame: Value,
        engine: &mut dyn Engine,
    ) -> Result<Value, RpcError> {
        let token = Token(self.next_token);
        self.next_token += 1;
        let now = self.now();
        let asked = json!({"frame": frame});
        let found = hook!(self, engine, now, |ctx| engine.handle(
            conn,
            token,
            "frame.get",
            asked,
            ctx
        ));
        match found {
            Reply::Ok(mut found) => Ok(found["frame"].take()),
            Reply::Err(error) => Err(error),
            Reply::Pending => Err(RpcError::new(ErrorCode::Internal, "frame.get")),
        }
    }

    /// Below `layout`, the frame its reads are of and the corner of its
    /// view on the screen; `None`: the raw one, or its frame gone.
    fn read_view(
        &mut self,
        conn: ConnId,
        own: &own::Own,
        engine: &mut dyn Engine,
    ) -> Option<ReadView> {
        let frame = own.read().filter(|_| own.degree < Degree::Layout)?;
        let info = self.frame_info(conn, json!(frame), engine).ok()?;
        let corner = |i: usize| info["rect"][i].as_u64().and_then(|v| u16::try_from(v).ok());
        Some((frame, [corner(0)?, corner(1)?]))
    }

    /// Topic `apps`: the entries that changed, those that left.
    fn flush_apps(&mut self, engine: &mut dyn Engine) {
        let now = self.now();
        let Some(apps) = &mut self.apps else {
            return;
        };
        let changed = apps.take_changed();
        let mut infos = apps.take_gone(now);
        if changed.is_empty() && infos.is_empty() {
            return;
        }
        let gone: Vec<u64> = infos.iter().filter_map(|i| i["id"].as_u64()).collect();
        self.probes_gone(&gone);
        let Some(apps) = &mut self.apps else {
            return;
        };
        self.hotkey_app.take_if(|id| apps.get(*id).is_none());
        if self.layer.is_some() {
            let changes = (changed.iter().map(|id| (*id, AppChange::Changed)))
                .chain(gone.iter().map(|id| (*id, AppChange::Gone)));
            for (id, change) in changes {
                lhook!(self, engine, |layer, lx| layer.on_app(id, change, lx));
            }
        }
        if !self.topics.contains("apps") {
            return;
        }
        let changed = changed.iter();
        infos.extend(changed.filter_map(|id| self.app_info(*id, None, engine)));
        for info in infos {
            self.emit("apps", info, engine);
        }
    }

    /// `app.*`: the app table.
    fn app_call(
        &mut self,
        conn: ConnId,
        method: &str,
        params: &Value,
        engine: &mut dyn Engine,
    ) -> Result<Value, RpcError> {
        const METHODS: [&str; 9] = [
            "app.list",
            "app.start",
            "app.enrol",
            "app.stop",
            "app.pause",
            "app.resume",
            "app.restart",
            "app.forget",
            "app.move",
        ];
        if !METHODS.contains(&method) {
            return Err(RpcError::unknown_method(method).with_hint(format!(
                "{}app methods: {}",
                suggest::did_you_mean(method, METHODS),
                METHODS.join(", ")
            )));
        }
        let now = self.now();
        if self.apps.is_none() {
            let what = match self.player {
                Some(_) => "a replay has no apps",
                None => "a transparent session has no apps",
            };
            return Err(RpcError::new(ErrorCode::BadRequest, what));
        }
        let members: &[&str] = match method {
            "app.list" => &[],
            "app.start" => &[
                "argv", "name", "declares", "store", "args", "frame", "files", "front", "prefer",
                "alpha", "border", "seed",
            ],
            "app.enrol" => &["name", "argv", "declares"],
            "app.restart" => &["app", "argv", "name", "declares", "frame"],
            "app.move" => &["app", "frame"],
            _ => &["app"],
        };
        let given = params.as_object().into_iter().flatten();
        if let Some((bad, _)) = given.clone().find(|(k, _)| !members.contains(&k.as_str())) {
            return Err(RpcError::bad_params(format!("{method}: no member `{bad}`"))
                .with_hint(format!("members: {}", members.join(", "))));
        }
        let member = |name: &str| params.get(name).filter(|v| !v.is_null());
        let argv = match member("argv") {
            None => None,
            Some(list) => Some(
                list.as_array()
                    .filter(|a| !a.is_empty())
                    .and_then(|a| {
                        a.iter()
                            .map(|w| w.as_str().map(str::to_string))
                            .collect::<Option<Vec<_>>>()
                    })
                    .ok_or_else(|| {
                        RpcError::bad_params("argv: [program, arg...], strings")
                            .with_hint(r#"as in {"argv": ["ptyrc-app", "clock"]}"#)
                    })?,
            ),
        };
        let name = match member("name") {
            None => None,
            Some(name) => Some(
                name.as_str()
                    .filter(|n| !n.is_empty())
                    .ok_or_else(|| RpcError::bad_params("name: a string"))?
                    .to_string(),
            ),
        };
        let declares = member("declares").map(Declared::from_wire).transpose()?;
        if method == "app.list" {
            return Ok(json!({"apps": self.app_infos(Some(conn), engine)}));
        }
        if method == "app.move" {
            return self.app_move(conn, params, engine);
        }
        // A screen that cannot be shown: the rule of a headless session.
        let headless = !self.can_ask();
        let given = self.given.take();
        // Told to the client and in the app's log (a store app granted
        // without asking).
        let mut warnings: Vec<String> = Vec::new();
        let apps = self.apps.as_mut().expect("checked above");
        let refused = |apps: &Apps, id: u64, e: Refused| match e {
            Refused::Unknown => Self::no_app(apps, id),
            Refused::NotUsable(message) => RpcError::new(ErrorCode::NotUsable, message),
            Refused::Spawn(message) => RpcError::bad_params(message)
                .with_hint("argv: a program of the driver's PATH, or its path, then its arguments"),
        };
        let store =
            match member("store") {
                None => None,
                Some(store) => Some(store.as_str().filter(|s| !s.is_empty()).ok_or_else(|| {
                    RpcError::bad_params("store: an origin, or the id of an app")
                })?),
            };
        let id = if method == "app.enrol" {
            // The process that asks, by the credentials of its socket.
            let stream = self.conns.get(&conn).map(|c| &c.stream);
            let cred = stream.and_then(|s| rustix::net::sockopt::socket_peercred(s).ok());
            let pid = cred
                .map(|c| c.pid.as_raw_nonzero().get() as u32)
                .ok_or_else(|| RpcError::new(ErrorCode::Gone, "app.enrol: no peer"))?;
            let name = name.ok_or_else(|| {
                RpcError::bad_params("name: the app's name").with_hint(r#"as in {"name": "cat"}"#)
            })?;
            let id = apps
                .enrol(pid, name, argv.unwrap_or_default(), now)
                .map_err(|e| refused(apps, 0, e))?;
            Self::grant(apps, id, declares, headless, given);
            let token = apps.token_of(id).map(str::to_string);
            let info = self.app_info(id, Some(conn), engine);
            return Ok(json!({"app": info, "token": token}));
        } else if let (true, Some(store)) = (method == "app.start", store) {
            // The driver finds the tree and the runner: no program, no
            // name, no declaration is the client's to give.
            if argv.is_some() || name.is_some() || declares.is_some() {
                return Err(RpcError::bad_params("app.start: store, or argv: not both")
                    .with_hint(r#"a store app: {"store": ORIGIN, "args": {OPTION: VALUE}}"#));
            }
            let seed = match member("seed") {
                None => None,
                Some(seed) => Some(seed.as_u64().ok_or_else(|| {
                    RpcError::bad_params("seed: an integer of 0 to 2^64-1")
                        .with_hint(r#"as in {"store": "sand", "seed": 7}"#)
                })?),
            };
            let found = crate::store::find(store, member("args"), member("files"), seed)?;
            let mut hand = launched(params)?;
            hand.files = found.files.clone();
            if let Some(border) = &hand.border {
                let known = self.answer(conn, "widget.borders", json!({}), engine, false);
                let known = known.and_then(Result::ok).unwrap_or_default();
                let names = known["borders"].as_array().cloned().unwrap_or_default();
                if !names.iter().any(|n| n.as_str() == Some(border.as_str())) {
                    return Err(RpcError::bad_params(format!(
                        "border: {border:?}: no such border"
                    ))
                    .with_hint("ptyrc widget borders lists them"));
                }
            }
            // The frame it is clipped to: the one given, else the
            // manifest's, else the active.
            let frame = (member("frame").cloned())
                .or_else(|| found.frame.as_ref().map(|f| json!(f)))
                .unwrap_or(json!("active"));
            let frame = self.frame_id(conn, frame, engine)?;
            let apps = self.apps.as_mut().expect("checked above");
            let identity = Identity::Store(found.origin.clone());
            // The grants first: the runner is told them, and the limits.
            let (resolved, notes) =
                Self::resolved(Some(identity.key()), &found.declared, headless, given);
            let argv = found.argv(&held_names(&resolved.grants), frame);
            let id = apps
                .start_as(argv, Some(found.name.clone()), Some(identity), false, now)
                .map_err(|e| match e {
                    Refused::Spawn(message) => RpcError::new(ErrorCode::NotUsable, message),
                    e => refused(apps, 0, e),
                })?;
            for note in &notes {
                apps.note(id, note);
            }
            for name in &found.unknown {
                apps.note(id, &format!("permission `{name}`: not known, not held"));
            }
            apps.set_surface(id, Surface::of(found.surface, frame));
            apps.set_given(id, hand);
            warnings.extend(unasked(&resolved, headless));
            apps.grant(id, Some((found.declared.clone(), resolved.grants)));
            found.started();
            id
        } else if method == "app.start" {
            let store_only = [
                "args", "files", "front", "prefer", "alpha", "border", "seed",
            ];
            if let Some(m) = store_only.iter().find(|m| member(m).is_some()) {
                return Err(
                    RpcError::bad_params(format!("app.start: {m}: of a store app"))
                        .with_hint("the arguments of a program are in argv"),
                );
            }
            let argv = argv.ok_or_else(|| {
                RpcError::bad_params("argv: [program, arg...]")
                    .with_hint(r#"as in {"argv": ["ptyrc-app", "clock"]}"#)
            })?;
            // The frame the user gave: told to the app in its argv;
            // resolved here for the surface of one below `layout`.
            let frame = match member("frame") {
                Some(frame) => Some(self.frame_id(conn, frame.clone(), engine)?),
                None => None,
            };
            let apps = self.apps.as_mut().expect("checked above");
            let id = apps
                .start(argv, name, false, now)
                .map_err(|e| refused(apps, 0, e))?;
            Self::grant(apps, id, declares, headless, given);
            if let Some(frame) = frame {
                self.give_frame(id, frame);
            }
            id
        } else {
            let id = member("app")
                .and_then(Value::as_u64)
                .ok_or_else(|| RpcError::bad_params("app: the id of an app"))?;
            let frame = match member("frame") {
                Some(frame) => Some(self.frame_id(conn, frame.clone(), engine)?),
                None => None,
            };
            // A store app restarted is told the frame given, else that of
            // its surface now (moved, or an heir's).
            let told = frame.or_else(|| self.surface_frame(id));
            let apps = self.apps.as_mut().expect("checked above");
            if apps.get(id).is_none() {
                return Err(refused(apps, id, Refused::Unknown));
            }
            let me = apps.of_conn(conn) == Some(id);
            let verb = &method["app.".len()..];
            // A store app is its origin: started again as it is.
            let of_store = apps.get(id).is_some_and(|a| a.store().is_some());
            if of_store && (argv.is_some() || name.is_some() || declares.is_some()) {
                return Err(RpcError::new(
                    ErrorCode::NotUsable,
                    format!("app {id} is a store app: restarted as it is"),
                )
                .with_hint("other options: stop it, then ptyrc app ORIGIN OPTION..."));
            }
            if me && matches!(verb, "stop" | "pause" | "restart") {
                return Err(RpcError::new(
                    ErrorCode::NotUsable,
                    format!("app {id} is the one that asks: it may not {verb} itself"),
                ));
            }
            let done = match verb {
                "stop" => apps.stop(id, now).map(|()| None),
                "pause" => apps.pause(id, now).map(|was| was.then_some(true)),
                "resume" => apps.resume(id, now).map(|was| was.then_some(false)),
                "restart" if of_store => {
                    // The answers of now, the runner told them anew.
                    let declared = apps.get(id).and_then(|a| a.declares.clone());
                    warnings.extend(Self::grant(apps, id, declared, headless, None));
                    let app = apps.get(id).expect("checked above");
                    let argv = crate::store::regranted(&app.argv, &held_names(&app.grants), told);
                    apps.restart(id, argv, None, now).map(|()| None)
                }
                "restart" => {
                    // New words, or a new declaration: what it holds anew.
                    let anew = argv.is_some() || declares.is_some();
                    let done = apps.restart(id, argv, name, now);
                    if done.is_ok() && anew {
                        Self::grant(apps, id, declares, headless, given);
                    }
                    done.map(|()| None)
                }
                _ => apps.forget(id).map(|()| None),
            };
            let hint = |e: RpcError| match verb {
                _ if e.code != ErrorCode::NotUsable => e,
                "restart" => {
                    e.with_hint("stop it, then start it as a child: ptyrc manage start APP")
                }
                "forget" => e.with_hint(format!("stop it first: ptyrc manage stop {id}")),
                _ => e.with_hint(format!("start it again: ptyrc manage restart {id}")),
            };
            let paused = done.map_err(|e| hint(refused(apps, id, e)))?;
            if let Some(frame) = frame.filter(|_| verb == "restart") {
                self.give_frame(id, frame);
            }
            if let Some(paused) = paused {
                self.set_paused(id, paused, engine);
            }
            if verb == "forget" {
                return Ok(json!({}));
            }
            id
        };
        self.refresh_topics();
        let mut reply = json!({"app": self.app_info(id, Some(conn), engine)});
        if !warnings.is_empty() {
            for w in &warnings {
                if let Some(apps) = &self.apps {
                    apps.note(id, &format!("warning: {w}"));
                }
            }
            reply["warnings"] = json!(warnings);
        }
        Ok(reply)
    }

    /// What the child `id` holds from what it declares: the answers of
    /// the pop-up when `given`, else of `permissions.toml`
    /// (`permissions::resolve`). Nothing declared: the whole session.
    /// What the file holds that is not understood is told in the
    /// child's log.
    /// The warning of a store app granted without asking: none
    /// otherwise.
    fn grant(
        apps: &mut Apps,
        id: u64,
        declares: Option<Declared>,
        headless: bool,
        given: Option<Entry>,
    ) -> Option<String> {
        let Some(declared) = declares else {
            apps.grant(id, None);
            return None;
        };
        let identity = apps.get(id).and_then(|a| a.identity.clone());
        let key = identity.as_ref().map(|i| i.key());
        let (resolved, notes) = Self::resolved(key, &declared, headless, given);
        for note in &notes {
            apps.note(id, note);
        }
        let store = matches!(identity, Some(Identity::Store(_)));
        let warning = unasked(&resolved, headless).filter(|_| store);
        apps.grant(id, Some((declared, resolved.grants)));
        warning
    }

    /// `permissions::resolve` of `declared`, from the answers of the
    /// pop-up when `given`, else of the file under `key`; the lines of
    /// the file not understood.
    fn resolved(
        key: Option<String>,
        declared: &Declared,
        headless: bool,
        given: Option<Entry>,
    ) -> (permissions::Resolved, Vec<String>) {
        let (answers, notes) = permissions::dir()
            .map(|dir| permissions::load(&dir))
            .unwrap_or_default();
        let entry = given
            .as_ref()
            .or(key.and_then(|key| answers.apps.get(&key)));
        (permissions::resolve(declared, entry, headless), notes)
    }

    /// An app was paused or resumed: hide or show what its connections
    /// own. Paused, a connection gets no event and holds no key;
    /// resumed, it is sent the state of its topics.
    fn set_paused(&mut self, id: u64, paused: bool, engine: &mut dyn Engine) {
        let conns: Vec<ConnId> = (self.apps.as_ref())
            .and_then(|apps| apps.get(id))
            .map(|app| app.conns.iter().copied().collect())
            .unwrap_or_default();
        let now = self.now();
        for id in conns {
            let Some(conn) = self.conns.get_mut(&id) else {
                continue;
            };
            // A focus lost by the pause is told before the silence.
            conn.paused = false;
            let topics: Vec<String> = conn.topics.iter().cloned().collect();
            hook!(self, engine, now, |ctx| engine.hide_owner(id, paused, ctx));
            if let Some(conn) = self.conns.get_mut(&id) {
                conn.paused = paused;
            }
            if paused {
                self.grab.take_if(|g| g.conn == id);
                continue;
            }
            for topic in topics {
                let ear = (self.conns.get(&id)).map(|c| ear(self.apps.as_ref(), c, &topic));
                let degree = match ear {
                    Some(Ear::Whole) => None,
                    Some(Ear::Cut(degree)) => Some(degree),
                    Some(Ear::Deaf) | None => continue,
                };
                for data in self.topic_state(&topic, engine, true) {
                    let data = match topic == "widgets" {
                        true => self.widget_to(id, &data).unwrap_or(Some(data)),
                        false => Some(data),
                    };
                    let Some(data) = data else { continue };
                    let data = match degree {
                        Some(degree) => lower::event(&topic, data, degree),
                        None => data,
                    };
                    self.tell(id, &topic, data, How::Resume, engine);
                }
            }
        }
        self.repaint = true;
    }

    /// `topic` of `conn`, when `mouse` or `hover`, turns the host mouse
    /// on (`sync_host_mouse`): of the user's; of an app that may hear
    /// it elsewhere (`clicks`, `pointer`), or on what it owns (a widget,
    /// a sprite in front); else it is told nothing, and asks nothing of
    /// the host.
    fn asks_host_mouse(&self, id: ConnId, conn: &Conn, topic: &str) -> bool {
        let needs = match topic {
            "mouse" => grants::Permission::Clicks,
            "hover" => grants::Permission::Pointer,
            _ => return true,
        };
        let app = conn.app.and_then(|a| self.apps.as_ref()?.get(a));
        app.is_none_or(|app| {
            !app.grants.narrowed() || app.grants.holds(needs) || self.pointable.contains(&id)
        })
    }

    fn refresh_topics(&mut self) {
        if self.busy {
            // `hears` is asked once the hook returns.
            self.stale = true;
            return;
        }
        // The topics heard: one an app does not hold wakes nothing.
        let apps = self.apps.as_ref();
        let mut heard = HashSet::new();
        let layer = self.layer.as_deref();
        for (id, conn) in &self.conns {
            let topics = conn.topics.iter();
            let mouse = |t: &&String| self.asks_host_mouse(*id, conn, t);
            let hears = |t: &&String| layer.is_none_or(|l| l.hears(*id, t));
            heard.extend(
                (topics.filter(|t| ear(apps, conn, t) != Ear::Deaf))
                    .filter(mouse)
                    .filter(hears)
                    .cloned(),
            );
        }
        heard.extend(self.listens.iter().cloned());
        // A surface on a frame, widgets on a pane, follow their pane: the
        // driver hears `frames`.
        let follows = (apps.iter().flat_map(|apps| apps.iter())).any(|app| {
            matches!(
                heir::surface(app),
                Some(Surface::Frame(_) | Surface::Screen(_))
            ) || matches!(heir::surface(app), Some(Surface::Widget(f)) if f != 0)
        });
        if follows {
            heard.insert("frames".to_string());
        }
        // An effect told the pointer: the driver hears the host mouse.
        let (moves, clicks) = self.nozzles.wants();
        for (topic, wanted) in [("hover", moves), ("mouse", clicks)] {
            if wanted {
                heard.insert(topic.to_string());
            }
        }
        self.topics = heard;
    }

    fn input_send(&mut self, params: &Value, engine: &mut dyn Engine) -> Result<Value, RpcError> {
        let mut bytes = Vec::new();
        let mut given = false;
        if let Some(text) = params.get("text") {
            let text = text
                .as_str()
                .ok_or_else(|| RpcError::bad_params("text: string"))?;
            let paste = params
                .get("paste")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if paste && engine.bracketed_paste() {
                // The end marker in the text would end the paste: the
                // rest typed as keys. Left out, as terminals do.
                let mut text = text.to_string();
                while text.contains("\x1b[201~") {
                    text = text.replace("\x1b[201~", "");
                }
                bytes.extend_from_slice(b"\x1b[200~");
                bytes.extend_from_slice(text.as_bytes());
                bytes.extend_from_slice(b"\x1b[201~");
            } else {
                bytes.extend_from_slice(text.as_bytes());
            }
            given = true;
        }
        if let Some(list) = params.get("keys") {
            let list = list
                .as_array()
                .ok_or_else(|| RpcError::bad_params("keys: array of strings"))?;
            let app_cursor = engine.app_cursor_keys();
            for key in list {
                let key = key
                    .as_str()
                    .ok_or_else(|| RpcError::bad_params("keys: array of strings"))?;
                let key = keys::encode_key(key, app_cursor)
                    .map_err(|e| RpcError::bad_params(e.message).with_hint(e.hint))?;
                bytes.extend(key);
            }
            given = true;
        }
        if let Some(raw) = params.get("bytes") {
            let raw = raw.as_str().and_then(keys::base64_decode);
            bytes.extend(raw.ok_or_else(|| RpcError::bad_params("bytes: base64"))?);
            given = true;
        }
        if !given {
            return Err(RpcError::bad_params("one of text, keys, bytes"));
        }
        match params.get("host") {
            None | Some(Value::Null | Value::Bool(false)) => self.type_in(bytes, engine),
            // As typed on the host keyboard: the hotkey, the focus, a
            // grab take what is theirs.
            Some(Value::Bool(true)) => {
                self.can_type()?;
                self.typed_by_client = true;
                self.host_input(&bytes, engine);
                self.typed_by_client = false;
                Ok(json!({}))
            }
            Some(_) => Err(RpcError::bad_params("host: true or false")),
        }
    }

    /// The session takes input: no replay, the app runs.
    fn can_type(&self) -> Result<(), RpcError> {
        if self.player.is_some() {
            return Err(RpcError::new(
                ErrorCode::BadRequest,
                "a replay takes no input",
            ));
        }
        if self.exit_status.is_some() {
            return Err(RpcError::new(ErrorCode::Gone, "the app exited"));
        }
        Ok(())
    }

    /// Queue bytes for the app, on behalf of a client.
    fn type_in(&mut self, bytes: Vec<u8>, engine: &mut dyn Engine) -> Result<Value, RpcError> {
        self.can_type()?;
        self.paged(&bytes, engine);
        self.pty_queue.extend(bytes);
        Ok(json!({}))
    }

    /// A click at a screen cell, in the form the app asked for.
    fn input_click(&mut self, params: &Value, engine: &mut dyn Engine) -> Result<Value, RpcError> {
        let cell = |key: &str| {
            params
                .get(key)
                .and_then(Value::as_u64)
                .and_then(|n| u16::try_from(n).ok())
        };
        let (Some(x), Some(y)) = (cell("x"), cell("y")) else {
            return Err(RpcError::bad_params("x, y: a screen cell"));
        };
        let on_screen = |x: u16, y: u16| {
            if x >= self.info.cols || y >= self.info.rows {
                return Err(RpcError::bad_params(format!(
                    "{x},{y} is off the screen ({}x{})",
                    self.info.cols, self.info.rows
                )));
            }
            Ok((x, y))
        };
        let at = on_screen(x, y)?;
        let to = match params.get("to") {
            None | Some(Value::Null) => None,
            Some(to) => {
                let cell = |i: usize| to.get(i).and_then(Value::as_u64);
                let cell = |i: usize| cell(i).and_then(|n| u16::try_from(n).ok());
                match (cell(0), cell(1)) {
                    (Some(x), Some(y)) => Some(on_screen(x, y)?),
                    _ => return Err(RpcError::bad_params("to: [x, y], a screen cell")),
                }
            }
        };
        let mut mods = 0;
        if let Some(list) = params.get("mods").filter(|m| !m.is_null()) {
            let names = list.as_array().map(|a| a.iter().map(Value::as_str));
            for name in names.ok_or_else(|| RpcError::bad_params("mods: array of names"))? {
                let name = name.unwrap_or("");
                mods |= mouse::mod_bits(name).ok_or_else(|| {
                    RpcError::bad_params(format!("mods: no such modifier: {name}")).with_hint(
                        format!(
                            "{}modifiers: {}",
                            suggest::did_you_mean(name, mouse::MODS),
                            mouse::MODS.join(", ")
                        ),
                    )
                })?;
            }
        }
        let count = match params.get("count") {
            None | Some(Value::Null) => 1,
            Some(count) => match count.as_u64() {
                Some(n @ 1..=3) => n as u8,
                _ => return Err(RpcError::bad_params("count: 1, 2 or 3 clicks")),
            },
        };
        let button = params
            .get("button")
            .map_or(Some("left"), Value::as_str)
            .filter(|b| mouse::BUTTONS.contains(b))
            .ok_or_else(|| {
                let given = params.get("button").and_then(Value::as_str).unwrap_or("");
                RpcError::bad_params("button: no such button").with_hint(format!(
                    "{}buttons: {}",
                    suggest::did_you_mean(given, mouse::BUTTONS),
                    mouse::BUTTONS.join(", ")
                ))
            })?;
        let mode = engine.mouse_mode();
        if !mode.on {
            return Err(RpcError::new(
                ErrorCode::NotUsable,
                "the app does not listen to the mouse",
            )
            .with_hint("it asked for no mouse reports (modes 9, 1000, 1002, 1003)"));
        }
        let gesture = mouse::Gesture {
            button,
            mods,
            at,
            to,
            count,
        };
        let bytes = mouse::gesture(mode, gesture).ok_or_else(|| {
            RpcError::new(
                ErrorCode::NotUsable,
                "the app's mouse mode (X10) cannot tell a cell past 222",
            )
        })?;
        self.type_in(bytes, engine)
    }

    fn input_grab(&mut self, conn: ConnId, params: &Value) -> Result<Value, RpcError> {
        if self.grab.as_ref().is_some_and(|g| g.conn != conn) {
            return Err(RpcError::new(
                ErrorCode::NotUsable,
                "another client holds the keys",
            ));
        }
        let keys = match params.get("keys") {
            None | Some(Value::Null) => None,
            Some(list) => Some(
                list.as_array()
                    .and_then(|a| {
                        a.iter()
                            .map(|k| k.as_str().map(str::to_string))
                            .collect::<Option<Vec<_>>>()
                    })
                    .ok_or_else(|| RpcError::bad_params("keys: array of key names"))?,
            ),
        };
        for key in keys.iter().flatten() {
            let known = keys::encode_key(key, false)
                .is_ok_and(|b| grab::name(&b).as_deref() == Some(key.as_str()));
            if !known {
                return Err(RpcError::bad_params(format!("not a key: {key}"))
                    .with_hint(format!("keys: {}", keys::KEY_NAMES)));
            }
        }
        let escape = match params.get("escape") {
            None | Some(Value::Null) => grab::ESCAPE,
            Some(key) => key
                .as_str()
                .ok_or_else(|| RpcError::bad_params("escape: a key name"))?,
        };
        let grab = Grab::new(conn, keys, escape).map_err(|e| {
            RpcError::bad_params(e)
                .with_hint("a named key, as ctrl+t or f12: it never reaches the app")
        })?;
        self.grab = Some(grab);
        Ok(json!({"escape": escape}))
    }

    /// `tape.*`: the clock of a replay. `None`: answered at the next
    /// pause.
    fn tape(
        &mut self,
        method: &str,
        params: &Value,
        in_batch: bool,
    ) -> Option<Result<Value, RpcError>> {
        let Some(player) = &mut self.player else {
            return Some(Err(RpcError::new(
                ErrorCode::BadRequest,
                format!("{method}: this session is not a replay"),
            )
            .with_hint("ptyrc run --record FILE -- CMD, then ptyrc replay FILE")));
        };
        let seconds = |key: &str| {
            params
                .get(key)
                .and_then(Value::as_f64)
                .filter(|s| s.is_finite() && *s >= 0.0)
        };
        let moved = match method {
            "tape.status" => return Some(Ok(player.status_json())),
            "tape.quit" => {
                self.exit_status = Some(player.status);
                return Some(Ok(json!({})));
            }
            "tape.pause" => {
                player.pause();
                return Some(Ok(player.status_json()));
            }
            "tape.play" => {
                if params.get("speed").is_some() && seconds("speed").is_none() {
                    return Some(Err(RpcError::bad_params("speed: a number, 0 or more")));
                }
                player.play(seconds("speed"));
                return Some(Ok(player.status_json()));
            }
            "tape.seek" => match seconds("t") {
                Some(t) => {
                    player.seek(Duration::from_secs_f64(t));
                    Ok(())
                }
                None => Err("t: seconds of tape time".to_string()),
            },
            "tape.step" => {
                let records = params.get("records").map_or(Some(1), Value::as_u64);
                match records.filter(|n| *n > 0) {
                    Some(n) => player.step_records(n as usize),
                    None => Err("records: a count, 1 or more".to_string()),
                }
            }
            _ => return Some(Err(RpcError::unknown_method(method).with_hint(
                "tape methods: tape.status, tape.step, tape.seek, tape.play, tape.pause, tape.quit",
            ))),
        };
        if let Err(message) = moved {
            return Some(Err(RpcError::bad_params(message)));
        }
        if in_batch {
            return Some(Ok(json!({})));
        }
        let token = Token(self.next_token);
        self.next_token += 1;
        player.waiters.push(token);
        None
    }

    fn batch(
        &mut self,
        conn: ConnId,
        mut params: Value,
        engine: &mut dyn Engine,
    ) -> Result<Value, RpcError> {
        let Some(Value::Array(calls)) = params.get_mut("calls").map(Value::take) else {
            return Err(RpcError::bad_params("calls: array of {method, params}"));
        };
        let mut results = Vec::with_capacity(calls.len());
        for call in calls {
            let result = match serde_json::from_value::<Request>(call) {
                Ok(mut call) => {
                    match self.request(conn, &mut call.method, call.params, engine, true) {
                        Asked::Done(answer) => answer,
                        Asked::Pending | Asked::Held(_) => {
                            unreachable!("no pending reply in a batch")
                        }
                    }
                }
                Err(e) => Err(RpcError::new(ErrorCode::BadRequest, e.to_string())),
            };
            results.push(match result {
                Ok(value) => json!({"result": value}),
                Err(error) => json!({"error": error}),
            });
        }
        // The whole batch shows in one repaint.
        self.repaint = true;
        Ok(json!({"results": results}))
    }

    /// Apply what an engine hook asked for.
    fn apply(&mut self, fx: Effects, engine: &mut dyn Engine) {
        if self.busy {
            self.queued.push(lx::Queued::Fx(fx));
            return;
        }
        self.pty_queue.extend(fx.pty_input);
        self.repaint |= fx.repaint;
        for (topic, data) in fx.events {
            self.emit(&topic, data, engine);
        }
        for (conn, topic, data) in fx.direct {
            self.send_event(conn, &topic, data, engine);
        }
        for (token, result) in fx.completions {
            let cut = self.cuts.remove(&token);
            let asked = self.asked.remove(&token);
            if let Some((conn, id)) = self.pending.remove(&token) {
                let mut result = match cut {
                    Some((cut, degree, view)) => result
                        .map(|value| {
                            let mut value = cut.apply(value, degree);
                            if degree < Degree::Shape {
                                // Its frame's origin now; below `layout`,
                                // the frame it reads alone.
                                let origin = |f: u64| {
                                    let f = u32::try_from(f).ok()?;
                                    view.is_none_or(|(read, _)| read == f).then_some(())?;
                                    Some(engine.view_of(f)?.1)
                                };
                                lower::unscrolled(&mut value, &origin);
                            }
                            if let Some((_, at)) = view {
                                lower::on_surface(&mut value, at);
                            }
                            value
                        })
                        .map_err(lower::scrub),
                    None => result,
                };
                if let Some((req, method)) = asked {
                    lhook!(self, engine, |layer, lx| layer.after(
                        conn,
                        req,
                        &method,
                        &mut result,
                        lx
                    ));
                }
                self.respond(conn, &id, result);
            }
        }
    }

    /// An event for one client, subscribed or not.
    fn send_event(&mut self, conn: ConnId, topic: &str, data: Value, engine: &mut dyn Engine) {
        self.tell(conn, topic, data, How::Direct, engine);
    }

    /// Send an event to one connection, through the layer's `on_event`.
    /// Every path but `emit` comes here. A paused connection gets
    /// snapshots only.
    fn tell(&mut self, conn: ConnId, topic: &str, data: Value, how: How, engine: &mut dyn Engine) {
        if self.busy {
            (self.queued).push(lx::Queued::Tell(conn, topic.to_string(), data, how));
            return;
        }
        let ear = lhook!(self, engine, |layer, lx| layer
            .on_event(conn, topic, &data, how, lx));
        let data = match ear {
            None | Some(layer::Ear::Whole) => data,
            Some(layer::Ear::Cut(data)) => data,
            Some(layer::Ear::Deaf) => return,
        };
        let told = |c: &&mut Conn| !c.paused || how == How::Snapshot;
        if let Some(conn) = self.conns.get_mut(&conn).filter(told) {
            conn.send(&event(topic, data));
        }
    }

    /// A `widgets` event to a narrowed app (Its own): its own widget
    /// alone, `frame` 0 below `layout`, as `move` and `frame.get` tell
    /// it; of `surface = "widget"`, in its own cells. `None`: not narrowed, told as it is; `Some(None)`: not told.
    fn widget_to(&self, conn: ConnId, data: &Value) -> Option<Option<Value>> {
        let own = self.own(conn)?;
        let owner = data.get("owner").and_then(Value::as_u64);
        let mine = owner.is_some_and(|o| own.conns.contains(&ConnId(o)));
        Some(mine.then(|| {
            let mut told = data.clone();
            own::told_widget(&own, &mut told);
            told
        }))
    }

    /// An event on a topic, to each connection that subscribed to it.
    fn emit(&mut self, topic: &str, data: Value, engine: &mut dyn Engine) {
        if self.busy {
            (self.queued).push(lx::Queued::Emit(topic.to_string(), data));
            return;
        }
        if topic == "frames" {
            self.follow.seen = Some(data.clone());
            lhook!(self, engine, |layer, lx| layer.on_frames(&data, lx));
        }
        if !self.topics.contains(topic) {
            return;
        }
        // The layer's ear of each reader, before the driver's.
        let mut ears = HashMap::new();
        if self.layer.is_some() {
            let readers = (self.conns.iter())
                .filter(|(_, c)| c.topics.contains(topic) && !c.paused)
                .map(|(id, _)| *id)
                .collect::<Vec<_>>();
            for id in readers {
                let ear = lhook!(self, engine, |layer, lx| layer.on_event(
                    id,
                    topic,
                    &data,
                    How::Topic,
                    lx
                ));
                if let Some(ear) = ear.filter(|ear| *ear != layer::Ear::Whole) {
                    ears.insert(id, ear);
                }
            }
        }
        let mut widget = HashMap::new();
        if topic == "widgets" {
            let readers = (self.conns.iter())
                .filter(|(_, c)| c.topics.contains(topic) && !c.paused)
                .map(|(id, _)| *id)
                .collect::<Vec<_>>();
            for id in readers {
                if let Some(told) = self.widget_to(id, &data) {
                    widget.insert(id, told);
                }
            }
        }
        let message = event(topic, data.clone());
        let apps = self.apps.as_ref();
        let reads = |c: &(&ConnId, &mut Conn)| c.1.topics.contains(topic) && !c.1.paused;
        for (id, conn) in self.conns.iter_mut().filter(reads) {
            match ears.remove(id) {
                Some(layer::Ear::Cut(told)) => {
                    conn.send(&event(topic, told));
                    continue;
                }
                Some(_) => continue,
                None => {}
            }
            match widget.remove(id) {
                Some(Some(told)) => {
                    conn.send(&event(topic, told));
                    continue;
                }
                Some(None) => continue,
                None => {}
            }
            match ear(apps, conn, topic) {
                Ear::Whole => conn.send(&message),
                Ear::Cut(degree) => {
                    conn.send(&event(topic, lower::event(topic, data.clone(), degree)))
                }
                Ear::Deaf => {}
            }
        }
    }

    /// Close the connections marked dead.
    fn reap_conns(&mut self, engine: &mut dyn Engine) {
        let dead: Vec<ConnId> = self
            .conns
            .iter()
            .filter(|(_, c)| c.dead)
            .map(|(id, _)| *id)
            .collect();
        if dead.is_empty() {
            return;
        }
        for id in dead {
            self.conns.remove(&id);
            self.drawn.remove(&id);
            self.nozzles.forget_conn(id);
            self.pointable.remove(&id);
            if let Some(apps) = &mut self.apps {
                apps.detach(id);
            }
            self.grab.take_if(|g| g.conn == id);
            self.pending.retain(|_, (conn, _)| *conn != id);
            self.cuts
                .retain(|token, _| self.pending.contains_key(token));
            self.refresh_topics();
            self.sync_host_mouse(engine);
            hook!(self, engine, self.now(), |ctx| engine
                .on_disconnect(id, ctx));
            if self.layer.is_some() {
                self.held.retain(|_, (conn, _)| *conn != id);
                self.asked
                    .retain(|token, _| self.pending.contains_key(token));
                self.peers.remove(&id);
                lhook!(self, engine, |layer, lx| layer.on_disconnect(id, lx));
            }
        }
    }

    /// The end: clean the host, tell the clients, remove the socket.
    /// `status`: the app's exit status, or `None` after a driver error.
    fn finish(&mut self, engine: &mut dyn Engine, status: Option<i32>) -> i32 {
        let status = status.unwrap_or(1);
        if let Some(apps) = &mut self.apps {
            apps.finish();
        }
        if let Some(recorder) = &mut self.recorder {
            recorder.exit(self.clock.elapsed(), status);
        }
        let mut out = Vec::new();
        if self.host_mouse != mouse::HostMouse::Off {
            out.extend_from_slice(mouse::HOST_OFF);
        }
        hook!(self, engine, self.now(), |ctx| engine
            .on_exit(&mut out, ctx));
        let _ = self.host.write(&out);
        self.emit("exit", json!({"status": status}), engine);
        let held = self.held.drain().map(|(_, v)| v);
        let pending: Vec<(ConnId, Value)> =
            (self.pending.drain().map(|(_, v)| v)).chain(held).collect();
        for (conn, id) in pending {
            self.respond(
                conn,
                &id,
                Err(RpcError::new(ErrorCode::Gone, "the app exited")),
            );
        }
        for conn in self.conns.values_mut() {
            conn.drain_blocking(Duration::from_millis(200));
        }
        self.conns.clear();
        let _ = fs::remove_file(&self.info.socket);
        crate::host::restore();
        status
    }
}

/// What a connection is told of a topic it subscribed to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ear {
    /// Its app does not hold the topic, or left the table.
    Deaf,
    Whole,
    /// Its app holds less than `text`: the data cut to the degree.
    Cut(Degree),
}

/// Asked at each event: a change of the grants holds from the next.
fn ear(apps: Option<&Apps>, conn: &Conn, topic: &str) -> Ear {
    let Some(id) = conn.app else {
        return Ear::Whole;
    };
    let app = apps.and_then(|apps| apps.get(id));
    let Some((who, held)) = app.and_then(|a| Some((a.identity.as_ref()?, &a.grants))) else {
        return Ear::Deaf;
    };
    match grants::check_topic(who, held, topic) {
        Verdict::Allow => held.cut().map_or(Ear::Whole, Ear::Cut),
        _ => Ear::Deaf,
    }
}

/// What became of a request.
enum Asked {
    Done(Result<Value, RpcError>),
    /// The engine holds the token allocated last.
    Pending,
    /// The layer holds it.
    Held(ReqId),
}

/// What `wait` found ready.
#[derive(Default)]
struct Ready {
    pty_in: bool,
    pty_out: bool,
    stdin: bool,
    signal: bool,
    listener: bool,
    hostio: bool,
    layer: bool,
    conns_in: Vec<ConnId>,
    conns_out: Vec<ConnId>,
}
