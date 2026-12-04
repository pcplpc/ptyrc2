// SPDX-License-Identifier: GPL-3.0-or-later
//! The apps of a session: the client programs the driver started
//! (children) and the processes connected from elsewhere (clients).
//! No clock inside: time is an argument.

use crate::engine::{ConnId, Owned};
use crate::grants::{Grants, Identity, Surface};
use crate::permissions::Declared;
use crate::start;
use rustix::process::{Pid, Signal, getpgid, kill_process, kill_process_group};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Write;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// An app that stays after SIGTERM is killed after this.
pub(crate) const KILL_AFTER: Duration = Duration::from_secs(2);
/// Exited children kept in the table.
const EXITED_KEPT: usize = 16;
/// Set for a child: its id in the table.
pub(crate) const ENV_APP: &str = "PTYRC_APP";
/// Set for a child: the secret its connections present (`auth`).
pub(crate) const ENV_TOKEN: &str = "PTYRC_TOKEN";
/// An enrolled process presents its token within this, or not at all.
pub(crate) const ENROL_WITHIN: Duration = Duration::from_secs(30);

/// A secret for one run of one child: 128 bits, hex.
fn new_token() -> Result<String, String> {
    use std::io::Read;
    let mut bytes = [0u8; 16];
    fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|e| format!("no token: /dev/urandom: {}", start::describe(&e)))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Equal, in a time that does not tell where they differ.
fn same(a: &str, b: &str) -> bool {
    let diff = a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y));
    a.len() == b.len() && diff == 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Child,
    Client,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Running,
    Paused,
    Exited,
}

impl State {
    fn name(self) -> &'static str {
        match self {
            State::Running => "running",
            State::Paused => "paused",
            State::Exited => "exited",
        }
    }
}

/// Why a request on an app is refused.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Refused {
    /// No such id.
    Unknown,
    /// Not in this state, or not for this kind.
    NotUsable(String),
    /// It did not start.
    Spawn(String),
}

/// The options of the launcher for a store app (principle 4), and the
/// files the user named: the user's hand, never told to the app.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Given {
    /// `--front`, `--back`: its band, whatever it asks.
    pub front: Option<bool>,
    /// `--prefer`: of its widgets and of `anchor {auto}`.
    pub prefer: Option<String>,
    /// `--alpha`: multiplies the opacity of its sprites.
    pub alpha: Option<f64>,
    /// `--border`: of its widgets.
    pub border: Option<String>,
    /// The handles of `app.start {files}`.
    pub files: Vec<ptyrc_store::options::Handle>,
}

pub(crate) struct App {
    pub id: u64,
    pub kind: Kind,
    pub name: String,
    pub argv: Vec<String>,
    pub pid: u32,
    pub state: State,
    /// Of an exited child; 128 + signal when killed.
    pub status: Option<i32>,
    /// Starts so far.
    pub runs: u32,
    /// When the present state began.
    pub since: Duration,
    pub conns: BTreeSet<ConnId>,
    /// Of a child: who it is, for the permissions.
    pub identity: Option<Identity>,
    /// What it holds: the whole session when it declared nothing.
    pub grants: Grants,
    /// Of a store app, and of a native app below `layout` given a frame
    /// by the user: where it draws.
    pub surface: Option<Surface>,
    /// Of a store app: what the user gave at its start, kept across a
    /// restart.
    pub given: Given,
    /// What it declared at its start (`app.start {declares}`).
    pub declares: Option<Declared>,
    /// When its present run began: 0 of its session time.
    pub started: Duration,
    /// Its last `app.result` of the present run: the value, the status.
    pub result: Option<(Value, u8)>,
    /// Of the present run of a child.
    token: Option<String>,
    child: Option<Child>,
    /// Asked to end: when it is killed if it stays.
    kill_at: Option<Duration>,
    /// Started again when it has ended.
    again: bool,
    /// Forgotten when it ends (the hotkey's).
    ephemeral: bool,
    log: Option<PathBuf>,
    /// Of a client enrolled by `app.enrol`: a foreground app.
    enrolled: Option<Enrolment>,
}

/// Where an enrolled process is with its token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Enrolment {
    /// Not presented yet; accepted until then.
    Waits(Duration),
    /// Accepted once: for the life of the process.
    Bound,
    /// Not presented in time: never accepted.
    Lapsed,
}

/// A file the user named at the start, as `file.*` serves it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Named<'a> {
    pub path: &'a std::path::Path,
    pub kind: ptyrc_store::FileKind,
    /// `write` in the manifest, and `files-write` held.
    pub writable: bool,
}

impl App {
    /// The file `handle` names for this app; `None`: not one of its
    /// handles (`no-file`).
    pub fn file(&self, handle: &str) -> Option<Named<'_>> {
        let f = self.given.files.iter().find(|f| f.handle == handle)?;
        Some(Named {
            path: &f.path,
            kind: f.kind,
            writable: f.write && self.grants.holds(crate::grants::Permission::FilesWrite),
        })
    }

    fn signal(&self, signal: Signal) {
        let Some(pid) = Pid::from_raw(self.pid as i32) else {
            return;
        };
        let _ = match self.kind {
            Kind::Child => kill_process_group(pid, signal),
            Kind::Client => kill_process(pid, signal),
        };
    }

    /// Of a store app: its origin.
    pub fn store(&self) -> Option<&str> {
        match &self.identity {
            Some(Identity::Store(origin)) => Some(origin),
            _ => None,
        }
    }

    /// As JSON, without `me`, `sprites` and `widgets`.
    fn json(&self, now: Duration) -> Value {
        let since = now.saturating_sub(self.since).as_millis() as f64 / 1000.0;
        json!({
            "id": self.id,
            "kind": match self.kind { Kind::Child => "child", Kind::Client => "client" },
            "name": self.name,
            "argv": self.argv,
            "pid": self.pid,
            "state": self.state.name(),
            "status": self.status,
            "runs": self.runs,
            "since": since,
            "conns": self.conns.iter().map(|c| c.0).collect::<Vec<_>>(),
            "log": self.log.as_ref().map(|p| p.to_string_lossy()),
            "declares": self.declares.is_some(),
            "store": self.store(),
            "foreground": self.enrolled.is_some(),
            "result": self.result.as_ref().map(|(value, status)| json!({"value": value, "status": status})),
        })
    }
}

pub(crate) struct Apps {
    entries: BTreeMap<u64, App>,
    next_id: u64,
    /// For the children: the session and its socket.
    env: Vec<(String, String)>,
    /// `<socket dir>/<session>`: the log of app N is `<that>.app-N.log`.
    log_base: PathBuf,
    /// Entries whose info changed since `take_changed`.
    changed: BTreeSet<u64>,
    /// Entries that left the table since `take_gone`.
    gone: Vec<App>,
}

fn file_name(program: &str) -> String {
    Path::new(program)
        .file_name()
        .map_or_else(|| program.to_string(), |n| n.to_string_lossy().into_owned())
}

/// The command line of `pid`; empty when it cannot be read.
fn cmdline(pid: u32) -> Vec<String> {
    let Ok(bytes) = fs::read(format!("/proc/{pid}/cmdline")) else {
        return Vec::new();
    };
    bytes
        .split(|b| *b == 0)
        .filter(|w| !w.is_empty())
        .map(|w| String::from_utf8_lossy(w).into_owned())
        .collect()
}

impl Apps {
    /// `socket`: of the session, `<dir>/<session>.sock`.
    pub fn new(env: Vec<(String, String)>, socket: &Path) -> Apps {
        Apps {
            entries: BTreeMap::new(),
            next_id: 1,
            env,
            log_base: socket.with_extension(""),
            changed: BTreeSet::new(),
            gone: Vec::new(),
        }
    }

    fn log_path(&self, id: u64) -> PathBuf {
        let mut name = self.log_base.clone().into_os_string();
        name.push(format!(".app-{id}.log"));
        PathBuf::from(name)
    }

    /// `argv` in its own process group; stdin and stdout null, stderr to
    /// `log`.
    fn spawn(&self, id: u64, argv: &[String], log: &Path) -> Result<(Child, String), String> {
        let token = new_token()?;
        let (program, args) = argv.split_first().ok_or("argv: empty")?;
        // Emptied, then appended to: a line of the driver (`note`) is
        // not written over by the child's.
        let file = start::private_file(log, false).and_then(|_| start::private_file(log, true));
        let stderr = match file {
            Ok(file) => Stdio::from(file),
            Err(_) => Stdio::null(),
        };
        Command::new(program)
            .args(args)
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .env(ENV_APP, id.to_string())
            .env(ENV_TOKEN, &token)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(stderr)
            .process_group(0)
            .spawn()
            .map(|child| (child, token))
            .map_err(|e| format!("cannot run {program}: {}", start::describe(&e)))
    }

    /// Start a child. `ephemeral`: forgotten when it ends.
    pub fn start(
        &mut self,
        argv: Vec<String>,
        name: Option<String>,
        ephemeral: bool,
        now: Duration,
    ) -> Result<u64, Refused> {
        self.start_as(argv, name, None, ephemeral, now)
    }

    /// `start`, as `identity`: a store app, its origin. `None`:
    /// `native/NAME`.
    pub fn start_as(
        &mut self,
        argv: Vec<String>,
        name: Option<String>,
        identity: Option<Identity>,
        ephemeral: bool,
        now: Duration,
    ) -> Result<u64, Refused> {
        let id = self.next_id;
        let log = self.log_path(id);
        let (child, token) = self.spawn(id, &argv, &log).map_err(|e| {
            let _ = fs::remove_file(&log);
            Refused::Spawn(e)
        })?;
        self.next_id += 1;
        let name = name.unwrap_or_else(|| file_name(&argv[0]));
        let app = App {
            id,
            kind: Kind::Child,
            name: name.clone(),
            argv,
            pid: child.id(),
            state: State::Running,
            status: None,
            runs: 1,
            since: now,
            conns: BTreeSet::new(),
            identity: Some(identity.unwrap_or_else(|| Identity::Native(name.clone()))),
            grants: Grants::whole(),
            surface: None,
            given: Given::default(),
            declares: None,
            started: now,
            result: None,
            token: Some(token),
            child: Some(child),
            kill_at: None,
            again: false,
            ephemeral,
            log: Some(log),
            enrolled: None,
        };
        self.entries.insert(id, app);
        self.changed.insert(id);
        Ok(id)
    }

    /// A connection of the process `peer`: the child whose group holds
    /// it; else, unless `child_only`, the client of that pid, made when
    /// new.
    pub fn attach(
        &mut self,
        conn: ConnId,
        peer: Option<u32>,
        child_only: bool,
        now: Duration,
    ) -> Option<u64> {
        let peer = peer?;
        let group = Pid::from_raw(peer as i32)
            .and_then(|pid| getpgid(Some(pid)).ok())
            .map(|g| g.as_raw_nonzero().get() as u32);
        let live = |a: &&mut App| a.state != State::Exited;
        // An enrolled process, or one of its group when it leads one.
        let enrolled =
            |a: &&mut App| a.enrolled.is_some() && (a.pid == peer || Some(a.pid) == group);
        let of_group = |a: &&mut App| a.kind == Kind::Child && Some(a.pid) == group;
        let of_pid = |a: &&mut App| !child_only && a.kind == Kind::Client && a.pid == peer;
        let found = match self.entries.values_mut().find(|a| live(a) && enrolled(a)) {
            Some(app) => Some(app),
            None => (self.entries.values_mut()).find(|a| live(a) && (of_group(a) || of_pid(a))),
        };
        let id = match found {
            Some(app) => {
                app.conns.insert(conn);
                app.id
            }
            None if child_only => return None,
            None => {
                let id = self.next_id;
                self.next_id += 1;
                let argv = cmdline(peer);
                let name = argv.first().map_or_else(String::new, |p| file_name(p));
                let app = App {
                    id,
                    kind: Kind::Client,
                    name,
                    argv,
                    pid: peer,
                    state: State::Running,
                    status: None,
                    runs: 1,
                    since: now,
                    conns: BTreeSet::from([conn]),
                    identity: None,
                    grants: Grants::whole(),
                    surface: None,
                    given: Given::default(),
                    declares: None,
                    started: now,
                    result: None,
                    token: None,
                    child: None,
                    kill_at: None,
                    again: false,
                    ephemeral: false,
                    log: None,
                    enrolled: None,
                };
                self.entries.insert(id, app);
                id
            }
        };
        self.changed.insert(id);
        Some(id)
    }

    /// The child, or the enrolled process, whose token `conn` presents.
    /// The token alone is not enough: the connection is one of that app
    /// already, matched at accept by its peer (`attach`). A token read
    /// by another process is of no use to it. An enrolled one: first
    /// presented within `ENROL_WITHIN`.
    pub fn auth(&mut self, conn: ConnId, token: &str, now: Duration) -> Option<&App> {
        let id = self.of_conn(conn)?;
        let app = self.entries.get_mut(&id)?;
        let live = app.state != State::Exited
            && match app.enrolled {
                None => app.kind == Kind::Child,
                Some(Enrolment::Waits(until)) => now <= until,
                Some(Enrolment::Bound) => true,
                Some(Enrolment::Lapsed) => false,
            };
        let known = app.token.as_deref().is_some_and(|t| same(t, token));
        if !(live && known) {
            return None;
        }
        if app.enrolled.is_some() {
            app.enrolled = Some(Enrolment::Bound);
        }
        Some(app)
    }

    /// `app.enrol`: the process `pid`, which asks, enrolled as the
    /// foreground app `name`: a client of the table with a token, for
    /// `exec` of the app in its place. Its token: in `token_of`.
    pub fn enrol(
        &mut self,
        pid: u32,
        name: String,
        argv: Vec<String>,
        now: Duration,
    ) -> Result<u64, Refused> {
        if self
            .iter()
            .any(|a| a.pid == pid && a.state != State::Exited)
        {
            return Err(Refused::NotUsable(format!(
                "process {pid} is in the table already"
            )));
        }
        let token = new_token().map_err(Refused::Spawn)?;
        let id = self.next_id;
        self.next_id += 1;
        let app = App {
            id,
            kind: Kind::Client,
            name: name.clone(),
            argv,
            pid,
            state: State::Running,
            status: None,
            runs: 1,
            since: now,
            conns: BTreeSet::new(),
            identity: Some(Identity::Native(name)),
            grants: Grants::whole(),
            surface: None,
            given: Given::default(),
            declares: None,
            started: now,
            result: None,
            token: Some(token),
            child: None,
            kill_at: None,
            again: false,
            ephemeral: false,
            log: None,
            enrolled: Some(Enrolment::Waits(now + ENROL_WITHIN)),
        };
        self.entries.insert(id, app);
        self.changed.insert(id);
        Ok(id)
    }

    /// The token of an enrolled app, for the one that enrolled it.
    pub fn token_of(&self, id: u64) -> Option<&str> {
        self.get(id)
            .filter(|a| a.enrolled.is_some())?
            .token
            .as_deref()
    }

    /// A connection closed. A client without one leaves the table.
    pub fn detach(&mut self, conn: ConnId) {
        let Some(id) = self.of_conn(conn) else {
            return;
        };
        let app = self.entries.get_mut(&id).expect("found");
        app.conns.remove(&conn);
        self.changed.insert(id);
        // An enrolled one waits for its token until `tick`.
        let waits = matches!(app.enrolled, Some(Enrolment::Waits(_)));
        if app.kind == Kind::Client && app.conns.is_empty() && !waits {
            self.remove(id);
        }
    }

    fn remove(&mut self, id: u64) {
        if let Some(app) = self.entries.remove(&id) {
            if let Some(log) = &app.log {
                let _ = fs::remove_file(log);
            }
            self.changed.remove(&id);
            if app.kind == Kind::Client && id + 1 == self.next_id {
                // A verb that came and went costs no id.
                self.next_id = id;
            }
            self.gone.push(app);
        }
    }

    pub fn get(&self, id: u64) -> Option<&App> {
        self.entries.get(&id)
    }

    /// Of a store app: where it draws.
    /// The result of `id` (`app.result`): the last one holds.
    pub fn set_result(&mut self, id: u64, value: Value, status: u8) {
        if let Some(app) = self.entries.get_mut(&id) {
            app.result = Some((value, status));
        }
    }

    pub fn set_given(&mut self, id: u64, given: Given) {
        if let Some(app) = self.entries.get_mut(&id) {
            app.given = given;
        }
    }

    pub fn set_surface(&mut self, id: u64, surface: Surface) {
        if let Some(app) = self.entries.get_mut(&id) {
            app.surface = Some(surface);
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &App> {
        self.entries.values()
    }

    /// The app a connection belongs to.
    pub fn of_conn(&self, conn: ConnId) -> Option<u64> {
        self.iter().find(|a| a.conns.contains(&conn)).map(|a| a.id)
    }

    /// The info of the app of `conn` changed.
    pub fn touch(&mut self, conn: ConnId) {
        self.changed.extend(self.of_conn(conn));
    }

    /// The info of an entry changed.
    pub fn touch_id(&mut self, id: u64) {
        if self.entries.contains_key(&id) {
            self.changed.insert(id);
        }
    }

    /// Set what a child declared and holds. `None`: the whole session.
    pub fn grant(&mut self, id: u64, declared: Option<(Declared, Grants)>) {
        if let Some(app) = self.entries.get_mut(&id) {
            (app.declares, app.grants) = match declared {
                Some((declares, grants)) => (Some(declares), grants),
                None => (None, Grants::whole()),
            };
        }
    }

    /// A line in the log of a child, after what it wrote.
    pub fn note(&self, id: u64, line: &str) {
        let log = self.get(id).and_then(|app| app.log.as_ref());
        if let Some(mut file) = log.and_then(|log| start::private_file(log, true).ok()) {
            let _ = writeln!(file, "ptyrc: {line}");
        }
    }

    fn entry(&mut self, id: u64) -> Result<&mut App, Refused> {
        self.entries.get_mut(&id).ok_or(Refused::Unknown)
    }

    /// SIGTERM, SIGCONT when paused; SIGKILL after `KILL_AFTER`. An
    /// exited child: nothing.
    pub fn stop(&mut self, id: u64, now: Duration) -> Result<(), Refused> {
        let app = self.entry(id)?;
        if app.state == State::Exited {
            return Ok(());
        }
        app.signal(Signal::TERM);
        if app.state == State::Paused {
            app.signal(Signal::CONT);
        }
        app.kill_at = Some(now + KILL_AFTER);
        Ok(())
    }

    /// SIGSTOP. True: it was running; the caller hides what it owns.
    pub fn pause(&mut self, id: u64, now: Duration) -> Result<bool, Refused> {
        let app = self.entry(id)?;
        match app.state {
            State::Exited => Err(Refused::NotUsable(format!("app {id} has exited"))),
            State::Paused => Ok(false),
            State::Running => {
                app.signal(Signal::STOP);
                app.state = State::Paused;
                app.since = now;
                self.changed.insert(id);
                Ok(true)
            }
        }
    }

    /// SIGCONT. True: it was paused; the caller shows what it owns.
    pub fn resume(&mut self, id: u64, now: Duration) -> Result<bool, Refused> {
        let app = self.entry(id)?;
        match app.state {
            State::Exited => Err(Refused::NotUsable(format!("app {id} has exited"))),
            State::Running => Ok(false),
            State::Paused => {
                app.signal(Signal::CONT);
                app.state = State::Running;
                app.since = now;
                self.changed.insert(id);
                Ok(true)
            }
        }
    }

    /// Stop a child and start it again when it has ended; an exited one
    /// at once. `argv`, `name`: as before when absent.
    pub fn restart(
        &mut self,
        id: u64,
        argv: Option<Vec<String>>,
        name: Option<String>,
        now: Duration,
    ) -> Result<(), Refused> {
        let app = self.entry(id)?;
        if app.kind == Kind::Client {
            return Err(Refused::NotUsable(format!(
                "app {id} was not started by the driver"
            )));
        }
        if argv.as_ref().is_some_and(Vec::is_empty) {
            return Err(Refused::Spawn("argv: empty".into()));
        }
        if let Some(argv) = argv {
            app.argv = argv;
        }
        if let Some(name) = name {
            app.identity = Some(Identity::Native(name.clone()));
            app.name = name;
        }
        let exited = app.state == State::Exited;
        app.again = !exited;
        self.changed.insert(id);
        match exited {
            true => self.respawn(id, now),
            false => self.stop(id, now),
        }
    }

    fn respawn(&mut self, id: u64, now: Duration) -> Result<(), Refused> {
        let log = self.log_path(id);
        let argv = self.entries[&id].argv.clone();
        let spawned = self.spawn(id, &argv, &log);
        let app = self.entries.get_mut(&id).expect("an entry");
        app.again = false;
        self.changed.insert(id);
        match spawned {
            Ok((child, token)) => {
                app.pid = child.id();
                app.child = Some(child);
                app.token = Some(token);
                app.state = State::Running;
                app.status = None;
                app.runs += 1;
                app.since = now;
                app.started = now;
                app.result = None;
                app.conns.clear();
                Ok(())
            }
            Err(e) => {
                let _ = fs::write(&log, format!("{e}\n"));
                app.status = Some(127);
                app.since = now;
                Err(Refused::Spawn(e))
            }
        }
    }

    /// An exited child leaves the table.
    pub fn forget(&mut self, id: u64) -> Result<(), Refused> {
        match self.entry(id)?.state {
            State::Exited => {
                self.remove(id);
                Ok(())
            }
            _ => Err(Refused::NotUsable(format!("app {id} has not exited"))),
        }
    }

    /// After SIGCHLD: note the children that ended, start again those
    /// asked to.
    pub fn reap(&mut self, now: Duration) {
        let mut ended = Vec::new();
        for app in self.entries.values_mut() {
            let Some(child) = &mut app.child else {
                continue;
            };
            if let Ok(Some(status)) = child.try_wait() {
                app.status = Some(
                    status
                        .code()
                        .unwrap_or_else(|| 128 + status.signal().unwrap_or(0)),
                );
                app.child = None;
                app.state = State::Exited;
                app.since = now;
                app.kill_at = None;
                ended.push(app.id);
            }
        }
        for id in ended {
            self.changed.insert(id);
            let app = &self.entries[&id];
            if app.again {
                let _ = self.respawn(id, now);
            } else if app.ephemeral {
                self.remove(id);
            }
        }
        loop {
            let exited = self.entries.values().filter(|a| a.state == State::Exited);
            let exited: Vec<(Duration, u64)> = exited.map(|a| (a.since, a.id)).collect();
            if exited.len() <= EXITED_KEPT {
                break;
            }
            let (_, oldest) = exited.into_iter().min().expect("more than none");
            self.remove(oldest);
        }
    }

    /// When `tick` is next due.
    pub fn due(&self) -> Option<Duration> {
        let waits = self.iter().filter_map(|a| match a.enrolled {
            Some(Enrolment::Waits(until)) => Some(until),
            _ => None,
        });
        self.iter().filter_map(|a| a.kill_at).chain(waits).min()
    }

    /// Kill the apps that stayed after they were asked to end; forget
    /// the enrolled ones whose token did not come in time.
    pub fn tick(&mut self, now: Duration) {
        let late = |a: &App| matches!(a.enrolled, Some(Enrolment::Waits(until)) if until <= now);
        let late: Vec<u64> = self.iter().filter(|a| late(a)).map(|a| a.id).collect();
        for id in late {
            let app = self.entries.get_mut(&id).expect("found");
            app.enrolled = Some(Enrolment::Lapsed);
            if app.conns.is_empty() {
                self.remove(id);
            }
        }
        for app in self.entries.values_mut() {
            if app.kill_at.is_some_and(|at| at <= now) {
                app.kill_at = None;
                if app.state != State::Exited {
                    app.signal(Signal::KILL);
                }
            }
        }
    }

    /// The end of the session: SIGTERM to every child, logs removed.
    pub fn finish(&mut self) {
        for app in self.entries.values() {
            if app.kind == Kind::Child && app.state != State::Exited {
                app.signal(Signal::TERM);
                app.signal(Signal::CONT);
            }
            if let Some(log) = &app.log {
                let _ = fs::remove_file(log);
            }
        }
    }

    pub fn take_changed(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.changed).into_iter().collect()
    }

    /// The last info of the entries that left, `state` `gone`.
    pub fn take_gone(&mut self, now: Duration) -> Vec<Value> {
        let gone = std::mem::take(&mut self.gone);
        let json = |app: App| {
            let mut info = app.json(now);
            info["state"] = json!("gone");
            info["conns"] = json!([]);
            info["log"] = Value::Null;
            info["sprites"] = json!(0);
            info["widgets"] = json!(0);
            info["frames"] = json!([]);
            info
        };
        gone.into_iter().map(json).collect()
    }

    /// The info of an app. `owned`: what a connection owns. `me`: the connection that asks.
    pub fn info(
        &self,
        id: u64,
        now: Duration,
        me: Option<ConnId>,
        owned: &dyn Fn(ConnId) -> Owned,
    ) -> Option<Value> {
        let app = self.get(id)?;
        let mut info = app.json(now);
        let mut all = Owned::default();
        for conn in &app.conns {
            let owned = owned(*conn);
            all.sprites += owned.sprites;
            all.widgets += owned.widgets;
            all.frames.extend(owned.frames);
        }
        info["sprites"] = json!(all.sprites);
        info["widgets"] = json!(all.widgets);
        info["frames"] = json!(all.frames);
        if let Some(me) = me {
            info["me"] = json!(app.conns.contains(&me));
        }
        Some(info)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: Duration = Duration::ZERO;

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    fn apps(tag: &str) -> (Apps, PathBuf) {
        let dir = std::env::temp_dir().join(format!("ptyrc-apps-{tag}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        (Apps::new(Vec::new(), &dir.join("s.sock")), dir)
    }

    fn sh(script: &str) -> Vec<String> {
        vec!["sh".into(), "-c".into(), script.into()]
    }

    fn wait(apps: &mut Apps, now: Duration, mut done: impl FnMut(&Apps) -> bool) {
        for _ in 0..2000 {
            apps.reap(now);
            if done(apps) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("timed out");
    }

    fn none(_: ConnId) -> Owned {
        Owned::default()
    }

    #[test]
    fn a_child_starts_stops_and_stays() {
        let (mut apps, dir) = apps("stop");
        let id = apps
            .start(sh("exec sleep 60"), Some("nap".into()), false, T0)
            .unwrap();
        assert_eq!(apps.take_changed(), [id]);
        let info = apps.info(id, secs(3), Some(ConnId(9)), &none).unwrap();
        assert_eq!(info["name"], "nap");
        assert_eq!(info["state"], "running");
        assert_eq!(info["since"], 3.0);
        assert_eq!(info["me"], false);
        assert_eq!(info["kind"], "child");
        assert!(dir.join("s.app-1.log").exists());
        apps.stop(id, secs(3)).unwrap();
        assert_eq!(apps.due(), Some(secs(3) + KILL_AFTER));
        wait(&mut apps, secs(4), |a| {
            a.get(id).unwrap().state == State::Exited
        });
        let app = apps.get(id).unwrap();
        assert_eq!((app.status, app.since), (Some(128 + 15), secs(4)));
        assert_eq!(apps.due(), None);
        assert_eq!(apps.take_changed(), [id]);
        // Stopped again: nothing. Forgotten: gone, with its log.
        apps.stop(id, secs(5)).unwrap();
        assert_eq!(apps.pause(id, secs(5)).map_err(|_| ()), Err(()));
        apps.forget(id).unwrap();
        assert_eq!(apps.forget(id), Err(Refused::Unknown));
        let gone = apps.take_gone(secs(5));
        assert_eq!(gone[0]["state"], "gone");
        assert!(!dir.join("s.app-1.log").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_files_named_kept_across_a_restart() {
        use crate::grants::Permission;
        use ptyrc_store::options::Handle;
        let (mut apps, dir) = apps("files");
        let id = apps.start(sh("exec sleep 60"), None, false, T0).unwrap();
        let handle = |h: &str, write: bool| Handle {
            handle: h.into(),
            path: dir.join(h),
            kind: ptyrc_store::FileKind::File,
            write,
        };
        apps.set_given(
            id,
            Given {
                files: vec![handle("f0", false), handle("f1", true)],
                ..Given::default()
            },
        );
        let held = |p: &[Permission]| Some((Declared::default(), Grants::of(p.to_vec())));
        apps.grant(id, held(&[]));
        let app = apps.get(id).unwrap();
        assert_eq!(app.file("f0").unwrap().path, dir.join("f0"));
        assert!(!app.file("f0").unwrap().writable);
        assert!(!app.file("f1").unwrap().writable, "files-write not held");
        assert_eq!(app.file("f2"), None);
        assert_eq!(app.file("/etc/passwd"), None);
        apps.grant(id, held(&[Permission::FilesWrite]));
        let app = apps.get(id).unwrap();
        assert!(app.file("f1").unwrap().writable && !app.file("f0").unwrap().writable);
        apps.restart(id, None, None, secs(1)).unwrap();
        assert!(apps.get(id).unwrap().file("f1").is_some());
        apps.stop(id, secs(2)).unwrap();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_child_that_stays_is_killed() {
        let (mut apps, dir) = apps("kill");
        let script = "trap '' TERM; echo up >&2; while :; do sleep 1; done";
        let id = apps.start(sh(script), None, false, T0).unwrap();
        assert_eq!(apps.get(id).unwrap().name, "sh");
        let log = dir.join("s.app-1.log");
        wait(&mut apps, T0, |_| {
            fs::read_to_string(&log).is_ok_and(|l| l == "up\n")
        });
        apps.stop(id, T0).unwrap();
        apps.tick(secs(1));
        std::thread::sleep(Duration::from_millis(50));
        apps.reap(secs(1));
        assert_eq!(apps.get(id).unwrap().state, State::Running);
        apps.tick(secs(2));
        wait(&mut apps, secs(2), |a| {
            a.get(id).unwrap().state == State::Exited
        });
        assert_eq!(apps.get(id).unwrap().status, Some(128 + 9));
        apps.finish();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn pause_resume_restart() {
        let (mut apps, dir) = apps("restart");
        let id = apps.start(sh("exec sleep 60"), None, false, T0).unwrap();
        let first = apps.get(id).unwrap().pid;
        assert_eq!(apps.pause(id, secs(1)), Ok(true));
        assert_eq!(apps.pause(id, secs(1)), Ok(false));
        assert_eq!(apps.get(id).unwrap().state, State::Paused);
        assert_eq!(apps.resume(id, secs(2)), Ok(true));
        assert_eq!(apps.resume(id, secs(2)), Ok(false));
        // Restarted paused, with another command: the same id.
        apps.pause(id, secs(3)).unwrap();
        apps.restart(id, Some(sh("exec sleep 61")), Some("nap".into()), secs(3))
            .unwrap();
        wait(&mut apps, secs(4), |a| {
            let app = a.get(id).unwrap();
            app.state == State::Running && app.pid != first
        });
        let app = apps.get(id).unwrap();
        assert_eq!((app.runs, app.name.as_str()), (2, "nap"));
        assert_eq!(app.argv[2], "exec sleep 61");
        // An exited one starts at once; a command that is not there
        // leaves it exited.
        apps.stop(id, secs(5)).unwrap();
        wait(&mut apps, secs(5), |a| {
            a.get(id).unwrap().state == State::Exited
        });
        apps.restart(id, None, None, secs(6)).unwrap();
        assert_eq!(apps.get(id).unwrap().runs, 3);
        apps.stop(id, secs(6)).unwrap();
        wait(&mut apps, secs(6), |a| {
            a.get(id).unwrap().state == State::Exited
        });
        let gone = apps.restart(id, Some(vec!["/no/such/program".into()]), None, secs(7));
        assert!(matches!(gone, Err(Refused::Spawn(_))));
        assert_eq!(apps.get(id).unwrap().status, Some(127));
        assert_eq!(apps.restart(77, None, None, T0), Err(Refused::Unknown));
        assert!(matches!(
            apps.start(vec!["/no/such/program".into()], None, false, T0),
            Err(Refused::Spawn(_))
        ));
        apps.finish();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn connections_find_their_app() {
        let (mut apps, dir) = apps("conns");
        let id = apps.start(sh("sleep 60"), None, false, T0).unwrap();
        let child = apps.get(id).unwrap().pid;
        // A peer of the child's group: here, the child itself.
        assert_eq!(apps.attach(ConnId(1), Some(child), true, T0), Some(id));
        // Another process: a client, one entry a pid.
        let me = std::process::id();
        let client = apps.attach(ConnId(2), Some(me), false, T0).unwrap();
        assert_ne!(client, id);
        assert_eq!(apps.attach(ConnId(3), Some(me), false, T0), Some(client));
        assert_eq!(apps.attach(ConnId(4), None, false, T0), None);
        assert_eq!(apps.attach(ConnId(4), Some(me), true, T0), None);
        let info = apps
            .info(client, T0, Some(ConnId(3)), &|c| Owned {
                sprites: 2,
                widgets: 1,
                frames: [0, c.0 as u32].into(),
            })
            .unwrap();
        assert_eq!(info["kind"], "client");
        assert_eq!(info["conns"], json!([2, 3]));
        assert_eq!((&info["sprites"], &info["widgets"]), (&json!(4), &json!(2)));
        assert_eq!(info["frames"], json!([0, 2, 3]));
        assert_eq!(info["me"], true);
        assert_eq!(info["pid"], me);
        assert!(!info["argv"].as_array().unwrap().is_empty());
        assert!(matches!(
            apps.restart(client, None, None, T0),
            Err(Refused::NotUsable(_))
        ));
        apps.detach(ConnId(2));
        assert!(apps.get(client).is_some());
        apps.detach(ConnId(3));
        assert!(apps.get(client).is_none());
        assert_eq!(apps.take_gone(T0)[0]["id"], client);
        // The last id, given back: a verb that comes and goes costs none.
        assert_eq!(apps.attach(ConnId(5), Some(me), false, T0), Some(client));
        apps.detach(ConnId(5));
        apps.detach(ConnId(1));
        assert!(apps.get(id).unwrap().conns.is_empty());
        apps.finish();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_token_is_of_one_run_of_one_child() {
        let (mut apps, dir) = apps("token");
        let a = apps
            .start(sh("sleep 60"), Some("a".into()), false, T0)
            .unwrap();
        let b = apps.start(sh("sleep 60"), None, false, T0).unwrap();
        let token = |apps: &Apps, id| apps.get(id).unwrap().token.clone().unwrap();
        let (of_a, of_b) = (token(&apps, a), token(&apps, b));
        assert_eq!(of_a.len(), 32);
        assert_ne!(of_a, of_b);
        let pid = |apps: &Apps, id| apps.get(id).unwrap().pid;
        apps.attach(ConnId(1), Some(pid(&apps, a)), true, T0);
        apps.attach(ConnId(2), Some(pid(&apps, b)), true, T0);
        let me = std::process::id();
        apps.attach(ConnId(3), Some(me), false, T0);
        // Its own token, on its own connection.
        let app = apps.auth(ConnId(1), &of_a, T0).unwrap();
        assert_eq!(app.id, a);
        assert_eq!(app.identity.as_ref().unwrap().key(), "native/a");
        assert_eq!(apps.auth(ConnId(2), &of_b, T0).unwrap().id, b);
        // Not another's, not from elsewhere, not a guess.
        assert!(apps.auth(ConnId(2), &of_a, T0).is_none());
        assert!(apps.auth(ConnId(3), &of_a, T0).is_none());
        assert!(apps.auth(ConnId(9), &of_a, T0).is_none());
        assert!(apps.auth(ConnId(1), "", T0).is_none());
        assert!(apps.auth(ConnId(1), &of_a[1..], T0).is_none());
        // A new run, a new token; the name is the identity.
        apps.restart(a, None, Some("c".into()), T0).unwrap();
        wait(&mut apps, T0, |apps| apps.get(a).unwrap().runs == 2);
        assert_ne!(token(&apps, a), of_a);
        apps.attach(ConnId(4), Some(pid(&apps, a)), true, T0);
        assert!(apps.auth(ConnId(4), &of_a, T0).is_none());
        let app = apps.auth(ConnId(4), &token(&apps, a), T0).unwrap();
        assert_eq!(app.identity.as_ref().unwrap().key(), "native/c");
        // An exited child has none.
        apps.stop(b, T0).unwrap();
        wait(&mut apps, T0, |apps| {
            apps.get(b).unwrap().state == State::Exited
        });
        assert!(apps.auth(ConnId(2), &of_b, T0).is_none());
        apps.finish();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_enrolled_process_is_bound_by_its_pid() {
        let (mut apps, dir) = apps("enrol");
        let me = std::process::id();
        let id = apps
            .enrol(me, "cat".into(), vec!["cat".into()], T0)
            .unwrap();
        assert!(apps.enrol(me, "cat".into(), Vec::new(), T0).is_err());
        let token = apps.token_of(id).unwrap().to_string();
        let info = apps.info(id, T0, None, &none).unwrap();
        assert_eq!(
            (&info["kind"], &info["foreground"]),
            (&json!("client"), &json!(true))
        );
        assert_eq!(apps.due(), Some(ENROL_WITHIN));
        // A connection of the process, at accept: its entry.
        assert_eq!(apps.attach(ConnId(1), Some(me), true, T0), Some(id));
        // Not from another process; not late.
        let other = apps.start(sh("sleep 60"), None, false, T0).unwrap();
        let pid = apps.get(other).unwrap().pid;
        apps.attach(ConnId(2), Some(pid), true, T0);
        assert!(apps.auth(ConnId(2), &token, T0).is_none());
        assert!(
            apps.auth(ConnId(1), &token, ENROL_WITHIN + secs(1))
                .is_none()
        );
        let app = apps.auth(ConnId(1), &token, secs(1)).unwrap();
        assert_eq!(app.identity.as_ref().unwrap().key(), "native/cat");
        // Bound: for the life of the process, then gone with its
        // connections.
        apps.attach(ConnId(3), Some(me), true, T0);
        assert!(apps.auth(ConnId(3), &token, secs(99)).is_some());
        assert_eq!(apps.due(), None);
        apps.detach(ConnId(1));
        apps.detach(ConnId(3));
        assert!(apps.get(id).is_none());
        // Not presented in time: forgotten, and never accepted.
        let id = apps.enrol(me, "cat".into(), Vec::new(), T0).unwrap();
        let token = apps.token_of(id).unwrap().to_string();
        apps.attach(ConnId(4), Some(me), true, T0);
        apps.tick(ENROL_WITHIN);
        assert!(apps.auth(ConnId(4), &token, T0).is_none());
        apps.detach(ConnId(4));
        assert!(apps.get(id).is_none());
        let id = apps.enrol(me, "cat".into(), Vec::new(), T0).unwrap();
        apps.tick(ENROL_WITHIN);
        assert!(apps.get(id).is_none());
        apps.finish();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn exited_are_kept_to_a_bound_and_ephemeral_ones_go() {
        let (mut apps, dir) = apps("kept");
        for n in 0..EXITED_KEPT as u64 + 2 {
            apps.start(sh("exit 3"), None, false, secs(n)).unwrap();
        }
        let hot = apps.start(sh("exit 0"), None, true, T0).unwrap();
        wait(&mut apps, secs(100), |a| {
            a.iter().all(|a| a.state == State::Exited)
        });
        assert!(apps.get(hot).is_none());
        assert_eq!(apps.iter().count(), EXITED_KEPT);
        assert_eq!(apps.get(5).unwrap().status, Some(3));
        fs::remove_dir_all(dir).unwrap();
    }
}
