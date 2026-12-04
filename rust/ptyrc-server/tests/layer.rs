// SPDX-License-Identifier: GPL-3.0-or-later
//! The layer seen from a client: toy layers over a headless session of
//! `cat`.

use ptyrc_proto::{ErrorCode, RpcError, session};
use ptyrc_server::{
    Before, Config, ConnId, Ear, How, Layer, Lx, Req, ReqId, RunError, ScreenEngine, mouse,
};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(20);

/// A client of a session run on its own thread.
struct Session {
    path: std::path::PathBuf,
    thread: Option<JoinHandle<Result<ptyrc_server::Exit, RunError>>>,
    reader: BufReader<UnixStream>,
    writer: UnixStream,
    hello: Value,
    events: Vec<Value>,
    answers: Vec<Value>,
    next: u64,
}

impl Session {
    fn start(layer: impl FnOnce() -> Box<dyn Layer> + Send + 'static) -> Session {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let name = format!("layer-test-{}-{n}", std::process::id());
        let cfg = Config {
            argv: vec!["cat".into()],
            name: Some(name.clone()),
            headless: true,
            size: Some((40, 10)),
            ask_host_colors: false,
            hide: None,
            ..Config::default()
        };
        let thread = thread::spawn(move || {
            let engine = Box::new(ScreenEngine::new(Vec::new(), Vec::new()));
            ptyrc_server::run(cfg, engine, Some(layer()))
        });
        let path = session::socket_path(&name);
        let since = Instant::now();
        let stream = loop {
            if let Ok(stream) = session::connect(&path) {
                break stream;
            }
            assert!(since.elapsed() < WAIT, "no session {name}");
            thread::sleep(Duration::from_millis(10));
        };
        stream.set_read_timeout(Some(WAIT)).unwrap();
        let mut session = Session {
            path,
            thread: Some(thread),
            reader: BufReader::new(stream.try_clone().unwrap()),
            writer: stream,
            hello: Value::Null,
            events: Vec::new(),
            answers: Vec::new(),
            next: 1,
        };
        let hello = session.line();
        assert_eq!(hello["event"], "hello", "{hello}");
        session.hello = hello["data"].clone();
        session
    }

    /// A new connection in place of this one.
    fn reconnect(&mut self) {
        let stream = session::connect(&self.path).unwrap();
        stream.set_read_timeout(Some(WAIT)).unwrap();
        self.reader = BufReader::new(stream.try_clone().unwrap());
        self.writer = stream;
        let hello = self.line();
        assert_eq!(hello["event"], "hello", "{hello}");
    }

    fn line(&mut self) -> Value {
        let mut line = String::new();
        self.reader.read_line(&mut line).expect("a line in time");
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line:?}"))
    }

    fn send(&mut self, method: &str, params: Value) -> u64 {
        let id = self.next;
        self.next += 1;
        let request = json!({"id": id, "method": method, "params": params});
        writeln!(self.writer, "{request}").unwrap();
        id
    }

    /// The answer to request `id`; events meanwhile are kept.
    fn answer(&mut self, id: u64) -> Value {
        loop {
            if let Some(at) = self.answers.iter().position(|a| a["id"] == id) {
                return self.answers.remove(at);
            }
            let line = self.line();
            match line.get("event") {
                Some(_) => self.events.push(line),
                None => self.answers.push(line),
            }
        }
    }

    fn call(&mut self, method: &str, params: Value) -> Value {
        let id = self.send(method, params);
        self.answer(id)
    }

    fn ok(&mut self, method: &str, params: Value) -> Value {
        let answer = self.call(method, params);
        assert!(answer.get("error").is_none(), "{method}: {answer}");
        answer["result"].clone()
    }

    /// Wait until the screen shows `text`; its text then.
    fn screen_with(&mut self, text: &str) -> String {
        let since = Instant::now();
        loop {
            let screen = self.ok("screen.text", json!({})).to_string();
            if screen.contains(text) {
                return screen;
            }
            assert!(since.elapsed() < WAIT, "no {text:?} in {screen}");
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// End `cat`, then the session.
    fn end(mut self) {
        self.ok("input.send", json!({"text": "\r\u{4}"}));
        let exit = self.thread.take().unwrap().join().unwrap();
        assert_eq!(exit.map(|e| e.status).ok(), Some(0));
    }
}

fn error_code(answer: &Value) -> &str {
    answer["error"]["code"].as_str().unwrap_or("")
}

/// Refuses `screen.text` and counts what it saw in `after`.
struct Deny(Arc<Mutex<Vec<String>>>);

impl Layer for Deny {
    fn name(&self) -> &'static str {
        "deny"
    }
    fn before(&mut self, req: &mut Req, _: &mut Lx) -> Before {
        match req.method.as_str() {
            "screen.text" => Before::Answer(Err(RpcError::new(ErrorCode::Denied, "no reading"))),
            _ => Before::Pass,
        }
    }
    fn after(
        &mut self,
        _: ConnId,
        _: ReqId,
        method: &str,
        answer: &mut Result<Value, RpcError>,
        _: &mut Lx,
    ) {
        let told = match answer {
            Ok(_) => "ok",
            Err(_) => "err",
        };
        self.0.lock().unwrap().push(format!("{method} {told}"));
    }
}

#[test]
fn a_layer_that_denies() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let mine = seen.clone();
    let mut s = Session::start(move || Box::new(Deny(mine)));
    assert_eq!(s.hello["layer"], "deny");
    let answer = s.call("screen.text", json!({}));
    assert_eq!(error_code(&answer), "denied", "{answer}");
    let info = s.ok("session.info", json!({}));
    assert_eq!(info["size"], json!([40, 10]), "{info}");
    // Each call of a batch passes the layer.
    let batch = json!({"calls": [{"method": "screen.text"}, {"method": "session.info"}]});
    let results = s.ok("batch", batch);
    assert_eq!(
        results["results"][0]["error"]["code"], "denied",
        "{results}"
    );
    assert!(results["results"][1].get("result").is_some(), "{results}");
    s.end();
    let seen = seen.lock().unwrap().clone();
    let expected = [
        "screen.text err",
        "session.info ok",
        "screen.text err",
        "session.info ok",
    ];
    assert_eq!(seen[..4], expected, "{seen:?}");
}

/// Holds `toy.wait` until `toy.release`.
#[derive(Default)]
struct Hold {
    held: Vec<ReqId>,
}

impl Layer for Hold {
    fn name(&self) -> &'static str {
        "hold"
    }
    fn methods(&self) -> &'static [&'static str] {
        &["toy.wait", "toy.release"]
    }
    fn before(&mut self, req: &mut Req, lx: &mut Lx) -> Before {
        match req.method.as_str() {
            "toy.wait" => {
                self.held.push(req.id);
                Before::Hold
            }
            "toy.release" => {
                let n = self.held.len();
                for id in self.held.drain(..) {
                    assert!(lx.answer(id, Ok(json!({"released": true}))));
                }
                Before::Answer(Ok(json!({"released": n})))
            }
            _ => Before::Pass,
        }
    }
}

#[test]
fn a_layer_that_holds() {
    let mut s = Session::start(|| Box::<Hold>::default());
    let waiting = s.send("toy.wait", json!({}));
    // Answered in its turn, the held one is not.
    let info = s.ok("session.info", json!({}));
    assert!(info.get("size").is_some());
    assert!(s.answers.is_empty(), "{:?}", s.answers);
    let release = s.ok("toy.release", json!({}));
    assert_eq!(release, json!({"released": 1}));
    assert_eq!(s.answer(waiting)["result"], json!({"released": true}));
    // Held inside a batch: refused.
    let batch = s.ok("batch", json!({"calls": [{"method": "toy.wait"}]}));
    assert_eq!(
        batch["results"][0]["error"]["code"], "bad-request",
        "{batch}"
    );
    s.end();
}

/// `toy.info` is `session.info`, marked; `toy.cols` asks the driver itself.
struct Rewrite;

impl Layer for Rewrite {
    fn name(&self) -> &'static str {
        "rewrite"
    }
    fn before(&mut self, req: &mut Req, lx: &mut Lx) -> Before {
        match req.method.as_str() {
            "toy.info" => {
                *req.method = "session.info".into();
                *req.params = json!({});
                Before::Pass
            }
            "toy.cols" => {
                let info = lx.call(req.conn, "session.info", json!({}));
                Before::Answer(info.map(|info| info["size"][0].clone()))
            }
            _ => Before::Pass,
        }
    }
    fn after(
        &mut self,
        _: ConnId,
        _: ReqId,
        method: &str,
        answer: &mut Result<Value, RpcError>,
        _: &mut Lx,
    ) {
        if let (Ok(answer), "session.info") = (answer, method) {
            answer["rewritten"] = json!(true);
        }
    }
}

#[test]
fn a_layer_that_rewrites() {
    let mut s = Session::start(|| Box::new(Rewrite));
    let info = s.ok("toy.info", json!({"no": "such member"}));
    assert_eq!(info["rewritten"], true, "{info}");
    assert_eq!(info["size"], json!([40, 10]), "{info}");
    assert_eq!(s.ok("toy.cols", json!({})), json!(40));
    let answer = s.call("toy.nothing", json!({}));
    assert_eq!(error_code(&answer), "unknown-method", "{answer}");
    s.end();
}

/// `size` cut to its columns below 60, not told above; the paths seen.
/// `toy.resize` resizes through `Lx::call`.
struct Cut(Arc<Mutex<Vec<How>>>);

impl Layer for Cut {
    fn name(&self) -> &'static str {
        "cut"
    }
    fn before(&mut self, req: &mut Req, lx: &mut Lx) -> Before {
        match req.method.as_str() {
            "toy.resize" => Before::Answer(lx.call(req.conn, "session.resize", req.params.clone())),
            _ => Before::Pass,
        }
    }
    fn on_event(&mut self, _: ConnId, topic: &str, data: &Value, how: How, _: &Lx) -> Ear {
        self.0.lock().unwrap().push(how);
        match (topic, data["size"][0].as_u64()) {
            ("size", Some(cols)) if cols < 60 => Ear::Cut(json!({"cols": cols})),
            ("size", _) => Ear::Deaf,
            _ => Ear::Whole,
        }
    }
}

#[test]
fn a_layer_that_cuts_an_event() {
    let hows = Arc::new(Mutex::new(Vec::new()));
    let mine = hows.clone();
    let mut s = Session::start(move || Box::new(Cut(mine)));
    s.ok("subscribe", json!({"topics": ["size"], "snapshot": true}));
    s.ok("session.resize", json!({"size": [50, 12]}));
    s.ok("session.resize", json!({"size": [70, 12]}));
    // Its event held until the hook returns, then passed to `on_event`.
    s.ok("toy.resize", json!({"size": [45, 12]}));
    s.ok("session.info", json!({}));
    let sizes: Vec<&Value> = s.events.iter().filter(|e| e["event"] == "size").collect();
    let told = [
        json!({"event": "size", "data": {"cols": 40}}),
        json!({"event": "size", "data": {"cols": 50}}),
        json!({"event": "size", "data": {"cols": 45}}),
    ];
    assert_eq!(sizes, told.iter().collect::<Vec<_>>());
    assert_eq!(
        *hows.lock().unwrap(),
        [How::Snapshot, How::Topic, How::Topic, How::Topic]
    );
    s.end();
}

/// Takes every press of the mouse from the program.
struct Take(Arc<Mutex<Vec<(u16, u16)>>>);

impl Layer for Take {
    fn name(&self) -> &'static str {
        "take"
    }
    fn on_pointer(&mut self, report: mouse::Report, _: &mut Lx) -> bool {
        self.0.lock().unwrap().push((report.x, report.y));
        report.press()
    }
}

#[test]
fn a_layer_that_takes_a_click() {
    let clicks = Arc::new(Mutex::new(Vec::new()));
    let mine = clicks.clone();
    let mut s = Session::start(move || Box::new(Take(mine)));
    // A press at (4, 2), its release, then a mark: the tty of `cat`
    // echoes what reaches it.
    let typed = "\x1b[<0;5;3M\x1b[<0;5;3mdone";
    s.ok("input.send", json!({"text": typed, "host": true}));
    let screen = s.screen_with("done");
    assert!(!screen.contains("5;3M"), "{screen}");
    assert!(screen.contains("5;3m"), "{screen}");
    assert_eq!(*clicks.lock().unwrap(), [(4, 2), (4, 2)]);
    s.end();
}

/// Started, woken once by its deadline, it tells its client.
#[derive(Default)]
struct Wake {
    at: Option<Duration>,
}

impl Layer for Wake {
    fn name(&self) -> &'static str {
        "wake"
    }
    fn on_start(&mut self, lx: &mut Lx) {
        self.at = Some(lx.now() + Duration::from_millis(50));
    }
    fn next_wake(&self) -> Option<Duration> {
        self.at
    }
    fn on_wake(&mut self, lx: &mut Lx) {
        if self.at.is_none_or(|at| at > lx.now()) {
            return;
        }
        // The client may come later than the deadline.
        match lx.peer(ConnId(1)) {
            Some(_) => {
                self.at = None;
                lx.send(ConnId(1), "toy", json!({"woken": true}));
            }
            None => self.at = Some(lx.now() + Duration::from_millis(10)),
        }
    }
}

#[test]
fn a_layer_woken_by_its_deadline() {
    let mut s = Session::start(|| Box::<Wake>::default());
    let event = s.line();
    assert_eq!(event, json!({"event": "toy", "data": {"woken": true}}));
    s.end();
}

/// `toy.auth`: the table's token check; a token not known closes the
/// connection once the answer is written.
struct Bind;

impl Layer for Bind {
    fn name(&self) -> &'static str {
        "bind"
    }
    fn before(&mut self, req: &mut Req, lx: &mut Lx) -> Before {
        if req.method != "toy.auth" {
            return Before::Pass;
        }
        let token = req.params["token"].as_str().unwrap_or("");
        match lx.auth(req.conn, token) {
            Some(app) => Before::Answer(Ok(json!({"app": app}))),
            None => {
                // The test's own process is no app of the table.
                assert!(lx.app_of(req.conn).is_none());
                assert!(lx.identity(u64::MAX).is_none());
                lx.close(req.conn);
                Before::Answer(Err(RpcError::new(ErrorCode::Denied, "not known")))
            }
        }
    }
}

#[test]
fn a_layer_that_binds() {
    let mut s = Session::start(|| Box::new(Bind));
    let refused = s.call("toy.auth", json!({"token": "nothing"}));
    assert_eq!(error_code(&refused), "denied", "{refused}");
    let mut rest = String::new();
    assert_eq!(s.reader.read_line(&mut rest).unwrap(), 0, "{rest:?}");
    s.reconnect();
    s.end();
}

/// `toy.start`: what the table keeps of the start of an entry.
struct Starts;

impl Layer for Starts {
    fn name(&self) -> &'static str {
        "starts"
    }
    fn before(&mut self, req: &mut Req, lx: &mut Lx) -> Before {
        if req.method != "toy.start" {
            return Before::Pass;
        }
        let app = req.params["app"].as_u64().unwrap_or(u64::MAX);
        let start = lx.start(app);
        let start = start.map(|s| json!({"store": s.store, "surface": s.surface.is_some()}));
        Before::Answer(Ok(start.unwrap_or(Value::Null)))
    }
}

#[test]
fn a_layer_reads_a_start() {
    let mut s = Session::start(|| Box::new(Starts));
    assert_eq!(s.ok("toy.start", json!({"app": 99})), Value::Null);
    let started = s.ok(
        "app.start",
        json!({"argv": ["sleep", "60"], "name": "bare"}),
    );
    let app = started["app"]["id"].as_u64().unwrap();
    let start = s.ok("toy.start", json!({"app": app}));
    assert_eq!(start, json!({"store": false, "surface": false}));
    s.ok("app.stop", json!({"app": app}));
    s.end();
}
