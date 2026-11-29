// SPDX-License-Identifier: GPL-3.0-or-later
//! A run in a session: the driver's socket, its events, real time.

use crate::core::{CallError, Host, Limits};
use crate::error::Error;
use crate::runner::Runner;
use crate::ticks::Ticks;
use ptyrc_proto::{Client, ClientError};
use serde_json::Value;
use std::fs::File;
use std::io::{Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How often the signals are looked at with no tick due.
const IDLE: Duration = Duration::from_millis(200);

/// The line logged once `init` returned: `ptyrc app` waits for it.
pub const STARTED: &str = "ptyrc-box: init done";

/// The host of a live run. The connection has presented the token
/// already (`Client::connect`).
pub struct Live {
    client: Client,
    size: (u32, u32),
    log: Box<dyn Write + Send>,
    urandom: Option<File>,
    /// `--seed N`: `random` as a headless run of that seed draws it.
    seeded: Option<u64>,
    /// `--untimed`: `Runner::untimed`.
    untimed: bool,
    gone: Option<String>,
    /// The instant of the last `period` call.
    asked: Option<Instant>,
    /// The app's assets, read before the profile.
    pub assets: Option<crate::assets::Assets>,
}

fn size_of(v: &Value) -> Option<(u32, u32)> {
    let a = v.as_array()?;
    Some((a.first()?.as_u64()? as u32, a.get(1)?.as_u64()? as u32))
}

impl Live {
    pub fn new(client: Client, log: Box<dyn Write + Send>) -> Live {
        let size = size_of(&client.hello()["size"]).unwrap_or((80, 24));
        Live {
            client,
            size,
            log,
            urandom: File::open("/dev/urandom").ok(),
            seeded: None,
            untimed: false,
            gone: None,
            asked: None,
            assets: None,
        }
    }

    /// `random` drawn from `seed`, as `ptyrc dev test --seed` draws it;
    /// else from `/dev/urandom`.
    pub fn seeded(mut self, seed: u64) -> Live {
        self.seeded = Some(crate::headless::mix(seed));
        self
    }

    /// No call late, the app never paused (`Runner::untimed`): a
    /// recording on a loaded machine. The bounds that end the app stay.
    pub fn untimed(mut self) -> Live {
        self.untimed = true;
        self
    }
}

impl Host for Live {
    fn assets(&self) -> Option<&crate::assets::Assets> {
        self.assets.as_ref()
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value, CallError> {
        if let Some(gone) = &self.gone {
            return Err(CallError::new("gone", gone.clone()));
        }
        match self.client.call(method, params) {
            Ok(v) => Ok(v),
            Err(ClientError::Rpc(e)) => Err(CallError {
                code: e.code.as_str().to_string(),
                message: e.message,
                hint: e.hint,
            }),
            Err(e) => {
                self.gone = Some(e.to_string());
                Err(CallError::new("gone", e.to_string()))
            }
        }
    }

    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn period_asked(&mut self) {
        self.asked = Some(Instant::now());
    }

    fn log(&mut self, text: &str) {
        let _ = writeln!(self.log, "{text}");
    }

    fn random(&mut self, buf: &mut [u8]) {
        if let Some(rng) = &mut self.seeded {
            // xorshift64, as the headless host.
            for b in buf {
                *rng ^= *rng << 13;
                *rng ^= *rng >> 7;
                *rng ^= *rng << 17;
                *b = (*rng >> 32) as u8;
            }
            return;
        }
        let read = self.urandom.as_mut().map(|f| f.read_exact(buf));
        if !matches!(read, Some(Ok(()))) {
            buf.fill(0);
            self.gone = Some("no /dev/urandom".into());
        }
    }
}

/// Run a module until it ends, the driver goes, or `term` is set
/// (`stop`, then the end). `rate`: session time over real time
/// (`PTYRC_CLOCK_RATE`). The exit status.
pub fn run(
    wasm: &[u8],
    host: Live,
    args: &Value,
    limits: Limits,
    rate: f64,
    term: Arc<AtomicBool>,
) -> Result<i32, Error> {
    run_confined(wasm, host, args, limits, rate, term, || Ok(()))
}

/// `run`, with `confine` called once the module is compiled and
/// instantiated, before `init`: the place of the OS profile
/// (`profile::apply`).
pub fn run_confined(
    wasm: &[u8],
    host: Live,
    args: &Value,
    limits: Limits,
    rate: f64,
    term: Arc<AtomicBool>,
    confine: impl FnOnce() -> Result<(), Error>,
) -> Result<i32, Error> {
    let untimed = host.untimed;
    let mut runner = Runner::load(wasm, host, limits)?;
    if untimed {
        runner.untimed();
    }
    confine()?;
    let start = Instant::now();
    let ms = |at: Instant| at.saturating_duration_since(start).as_secs_f64() * 1000.0 * rate;
    let now = || ms(Instant::now()) as u64;
    // When the period was asked in the step, rounded up: a tick never
    // before it.
    let asked = |runner: &mut Runner<Live>| {
        runner.take_asked();
        (runner.host_mut().asked.take()).map(|at| ms(at).ceil() as u64)
    };
    let exit = |done: Result<(), Error>| match done {
        Err(Error::Exit(code)) => Ok(Some(code)),
        Err(e) => Err(e),
        Ok(()) => Ok(None),
    };
    let at = now();
    if let Some(code) = exit(runner.init(args, at))? {
        return Ok(code);
    }
    runner.host_mut().log(STARTED);
    let mut ticks = Ticks::new(runner.period(), asked(&mut runner).unwrap_or(at));
    let mut told = false;
    loop {
        if term.load(Ordering::Relaxed) {
            return Ok(exit(runner.stop(now()))?.unwrap_or(0));
        }
        if let Some(gone) = runner.host().gone.clone() {
            return Err(Error::Host(gone));
        }
        if runner.paused() != told {
            told = runner.paused();
            let l = runner.limits();
            let line = if told {
                format!(
                    "paused: {} late in a row; no tick, no event for {} ms",
                    l.late_row,
                    l.pause.as_millis()
                )
            } else {
                "resumed".to_string()
            };
            runner.host_mut().log(&line);
        }
        let wait = match ticks.next() {
            Some(t) => {
                Duration::from_secs_f64(t.saturating_sub(now()) as f64 / 1000.0 / rate).min(IDLE)
            }
            None => IDLE,
        };
        let event = match runner.host_mut().client.next_event(Some(wait)) {
            Ok(e) => e,
            Err(e) => return Err(Error::Host(e.to_string())),
        };
        if let Some(e) = event {
            if e.event == "size"
                && let Some(size) = size_of(&e.data["size"]).or_else(|| size_of(&e.data))
            {
                runner.host_mut().size = size;
            }
            let at = now();
            if let Some(code) = exit(runner.event(&e.event, &e.data, at))? {
                return Ok(code);
            }
            let asked = asked(&mut runner);
            ticks.step(runner.period(), at, asked, false);
        }
        let at = now();
        if ticks.due(at) {
            if let Some(code) = exit(runner.tick(at))? {
                return Ok(code);
            }
            let asked = asked(&mut runner);
            ticks.step(runner.period(), at, asked, true);
        }
    }
}
