// SPDX-License-Identifier: GPL-3.0-or-later
//! `ptyrc <verb>`.

mod apps;
mod dev;
mod manage;
mod plugins;
mod replay;
mod store;
mod storeapp;
mod tmux;
mod tools;
mod verbs;

use clap::{Args, Parser, Subcommand};
use ptyrc_proto::{Client, ClientError, TOPICS, session};
use serde_json::{Value, json};
use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Parser)]
#[command(
    name = "ptyrc",
    version,
    about = "The pty remote controller",
    after_help = START_HERE
)]
struct Cli {
    #[command(flatten)]
    common: Common,
    #[command(subcommand)]
    verb: Verb,
}

/// The main flow, after the options of `ptyrc --help`.
const START_HERE: &str = "\
`auto`: the session typed in last. Without -s nor $PTYRC_SESSION: the only one.

Start here:
  ptyrc run vim         wrap a program
  ptyrc app bricks      from another terminal: an app on its screen
  ctrl+t ctrl+t         inside: the menu of the apps
  ptyrc store ls -a     the apps of the store
  ptyrc store add NAME  install one";

#[derive(Args)]
pub struct Common {
    /// Session name, or `auto` [default: $PTYRC_SESSION]
    #[arg(
        short,
        long,
        global = true,
        value_name = "NAME",
        help_heading = "Global options"
    )]
    pub session: Option<String>,
    /// Output as JSON
    #[arg(long, global = true, help_heading = "Global options")]
    pub json: bool,
}

#[derive(Subcommand)]
#[allow(clippy::large_enum_variant)]
enum Verb {
    /// Wrap a program: it runs as before, piloted
    #[command(
        after_help = "Options of `run` come first; `--` before a program that starts with `-`.\nWithout an answer of the host: --host-fg #e5e5e5, --host-bg #000000."
    )]
    Run(Run),
    /// List sessions
    Ls,
    /// Send a raw request, print the result
    Call {
        /// As `screen.text`, `session.info`
        method: String,
        /// Parameters, a JSON value
        params: Option<String>,
    },
    /// Type text
    Send {
        /// As a paste (bracketed when the app asked for it)
        #[arg(long)]
        paste: bool,
        /// Joined with spaces
        #[arg(required = true)]
        text: Vec<String>,
    },
    /// Press keys: enter, esc, up, ctrl+c, f5...
    #[command(after_help = "A word that names no key is typed.")]
    Keys {
        /// Key names
        #[arg(required = true)]
        keys: Vec<String>,
    },
    /// Print the screen as text
    Text(verbs::Text),
    /// Find text on screen; status 1 without a match
    #[command(after_help = "Each match in frame and in screen coordinates.")]
    Find(verbs::Find),
    /// Print the cursor position
    Cursor,
    /// Wait for text, or for the screen to settle
    Wait(verbs::Wait),
    /// List frames: the screen and the panes found on it
    Frames(verbs::Frames),
    /// List widgets: variant and place
    #[command(after_help = "The widgets of every connection.")]
    Widgets(verbs::Widgets),
    /// Print the heatmap of a frame: 9 free and still, 0 busy
    Heat {
        /// Frame id or name
        #[arg(short, long, default_value = "raw")]
        frame: String,
        /// Classes instead: h hot, t static text, p panel, . free
        #[arg(short, long)]
        classes: bool,
    },
    /// Print the static share of a frame; status 0 when idle
    #[command(after_help = "Idle: 80 % of the frame static.")]
    Idle {
        /// Frame id or name
        #[arg(short, long, default_value = "raw")]
        frame: String,
    },
    /// Draw on the screen
    #[command(subcommand)]
    Draw(verbs::Draw),
    /// Mirror the session's screen here (^C to leave)
    Show,
    /// Screen here, keyboard there (ctrl+t to leave)
    Attach(tools::Attach),
    /// Take the session's keys before the app; print them
    Grab(tools::Grab),
    /// Give the keyboard to a widget that asks for it
    #[command(after_help = "The one named, else the next one. Status 1 when no widget asks.")]
    Focus(tools::Focus),
    /// Click on a cell, or on text
    #[command(after_help = "Sent as the app's mouse mode wants it. --button: left by default.")]
    Click(tools::Click),
    /// A picture of the screen: SVG, HTML, or text with escapes
    Shot(tools::Shot),
    /// What the session shows and its frames, as JSON
    Snap,
    /// Replay a tape as a session
    #[command(after_help = "Every client verb works on it.")]
    Replay(replay::Replay),
    /// The clock of a replay: step, seek, play, pause
    Tape {
        #[command(subcommand)]
        verb: Option<replay::TapeVerb>,
    },
    /// Run an app: `ptyrc app bricks`; alone, list them
    App(apps::App),
    /// Store apps: ls, add, rm, update, show, search
    #[command(subcommand)]
    Store(store::Store),
    /// For an app's author: new, check, test, run, push
    #[command(subcommand)]
    Dev(dev::Dev),
    /// A Python session with `pilot` connected
    Python(apps::Python),
    /// The session's apps: start, stop, pause; alone, a menu
    Manage(manage::Manage),
    /// Put a running tmux session under ptyrc: attach, detach
    #[command(subcommand)]
    Tmux(tmux::Tmux),
    /// Debug tools
    #[command(subcommand)]
    Debug(verbs::Debug),
    /// Print events, one JSON object per line
    #[command(
        after_help = "Topics: screen, cursor, frames, text, idle, draw, input, mouse, hover, size,\ncolors, widgets, apps, move, exit.\n--snapshot: of cursor, frames, idle, size and widgets."
    )]
    Events {
        /// Topics [default: all but mouse, hover and move]
        topics: Vec<String>,
        /// The state now as the first events
        #[arg(long)]
        snapshot: bool,
    },
}

#[derive(Args)]
struct Run {
    /// Session name [default: the driver pid]
    #[arg(long)]
    name: Option<String>,
    /// No host terminal: nothing is displayed
    #[arg(long)]
    headless: bool,
    /// Screen size [default: the host's; 80x24 headless]
    #[arg(long, value_name = "COLSxROWS", value_parser = parse_size)]
    size: Option<(u16, u16)>,
    /// Headless: append what the host would receive to FILE
    #[arg(long, value_name = "FILE", requires = "headless")]
    host_log: Option<PathBuf>,
    /// Plain pass-through: no screen model, no drawing
    #[arg(long)]
    transparent: bool,
    /// Host foreground, #rrggbb [default: asked of the host]
    #[arg(long, value_name = "COLOR", value_parser = parse_rgb)]
    host_fg: Option<[u8; 3]>,
    /// Host background, #rrggbb [default: asked of the host]
    #[arg(long, value_name = "COLOR", value_parser = parse_rgb)]
    host_bg: Option<[u8; 3]>,
    /// No per-app preset (vim, tmux...): generic heuristics
    #[arg(long)]
    no_presets: bool,
    /// Quiet time that ends a burst of output
    #[arg(long, value_name = "MS", default_value_t = 1)]
    coalesce_ms: u64,
    /// Write the session to a tape, for `ptyrc replay FILE`
    #[arg(long, value_name = "FILE")]
    record: Option<PathBuf>,
    /// Record what is typed too (passwords included)
    #[arg(long, requires = "record")]
    record_input: bool,
    /// No hotkey: ctrl+t ctrl+t goes to the program
    #[arg(long, alias = "no-demo")]
    no_hotkey: bool,
    /// Start an app too: `--app "snow -a"`; repeatable
    #[arg(long, value_name = "APP")]
    app: Vec<String>,
    /// The program and its arguments [default: $SHELL]
    #[arg(trailing_var_arg = true)]
    command: Vec<String>,
}

fn parse_rgb(text: &str) -> Result<[u8; 3], String> {
    let hex = text.strip_prefix('#').unwrap_or(text);
    let value = u32::from_str_radix(hex, 16).ok().filter(|_| hex.len() == 6);
    value
        .map(|v| [(v >> 16) as u8, (v >> 8) as u8, v as u8])
        .ok_or_else(|| format!("{text}: a colour as #rrggbb"))
}

fn parse_size(text: &str) -> Result<(u16, u16), String> {
    let parsed = text
        .split_once(['x', 'X'])
        .and_then(|(c, r)| Some((c.parse().ok()?, r.parse().ok()?)));
    match parsed {
        Some((cols, rows)) if cols > 0 && rows > 0 => Ok((cols, rows)),
        _ => Err("expected COLSxROWS, as in 80x24".into()),
    }
}

/// A verb that failed: what, what to try, the exit status.
///
/// Statuses: 1 a negative answer (`find` without a match, `wait` timed
/// out), 2 usage or a request that is wrong, 3 no session to talk to,
/// 4 the request names something that is not there (frame, sprite),
/// 5 the connection or the system; `run` adds 126 and 127, as a shell.
#[derive(Debug)]
pub struct Fail {
    pub status: u8,
    pub message: String,
    pub hint: Option<String>,
}

impl Fail {
    /// A usage error: status 2.
    pub fn usage(message: impl Into<String>, hint: impl Into<String>) -> Fail {
        Fail {
            status: 2,
            message: message.into(),
            hint: Some(hint.into()),
        }
    }
}

impl From<String> for Fail {
    fn from(message: String) -> Fail {
        Fail {
            status: 2,
            message,
            hint: None,
        }
    }
}

impl From<&str> for Fail {
    fn from(message: &str) -> Fail {
        Fail::from(message.to_string())
    }
}

impl From<std::io::Error> for Fail {
    fn from(e: std::io::Error) -> Fail {
        Fail {
            status: 5,
            message: e.to_string(),
            hint: None,
        }
    }
}

impl From<ClientError> for Fail {
    fn from(e: ClientError) -> Fail {
        Fail {
            status: e.exit_status(),
            hint: e.hint(),
            message: e.to_string(),
        }
    }
}

impl From<ptyrc_server::RunError> for Fail {
    fn from(e: ptyrc_server::RunError) -> Fail {
        Fail {
            status: e.exit_status(),
            message: e.message,
            hint: e.hint,
        }
    }
}

/// A JSON argument of the command line.
pub fn json_arg(what: &str, text: &str) -> Result<Value, Fail> {
    serde_json::from_str(text).map_err(|e| {
        Fail::usage(
            format!("{what} is not JSON: {e}"),
            format!("quote it for the shell, as in '{{\"r\": 4}}'; got: {text}"),
        )
    })
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let driver = matches!(cli.verb, Verb::Run(_) | Verb::Replay(_) | Verb::Tmux(_));
    if !driver {
        // A client verb piped into `head` ends quietly.
        ptyrc_server::host::default_sigpipe();
    }
    match run(cli) {
        Ok(code) => code,
        Err(fail) => {
            eprintln!("ptyrc: {}", fail.message);
            if let Some(hint) = fail.hint.filter(|h| !h.is_empty()) {
                eprintln!("  {hint}");
            }
            ExitCode::from(fail.status)
        }
    }
}

/// Milliseconds since the epoch.
fn unix_ms() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |d| d.as_millis() as u64)
}

/// A time gone, in its largest unit: `3s`, `12m`, `5h`, `2d`.
fn ago(ms: u64) -> String {
    match ms / 1000 {
        s @ 0..60 => format!("{s}s"),
        s @ 60..3600 => format!("{}m", s / 60),
        s @ 3600..86400 => format!("{}h", s / 3600),
        s => format!("{}d", s / 86400),
    }
}

/// `-s auto` is resolved once, here: the verb, and the program it
/// executes, keep the session whatever the user types next. A choice
/// among several is told on a terminal.
fn resolve_auto(common: &mut Common) -> Result<(), Fail> {
    if common.session.as_deref() != Some(session::AUTO) {
        return Ok(());
    }
    let auto = session::auto().map_err(ClientError::Select)?;
    common.session = Some(tell_auto(auto));
    Ok(())
}

/// The name of what `auto` chose; a choice among several is told on a
/// terminal.
pub fn tell_auto(auto: session::Auto) -> String {
    if auto.among > 1 && std::io::stderr().is_terminal() {
        let age = auto.active_at.map(|at| ago(unix_ms().saturating_sub(at)));
        eprintln!(
            "ptyrc: session {} (auto: typed in {} ago)",
            auto.session.name,
            age.as_deref().unwrap_or("?")
        );
    }
    auto.session.name
}

fn run(cli: Cli) -> Result<ExitCode, Fail> {
    let mut common = cli.common;
    let local = matches!(cli.verb, Verb::Store(_) | Verb::Dev(_));
    if !local && !matches!(cli.verb, Verb::Run(_) | Verb::Replay(_) | Verb::Ls) {
        resolve_auto(&mut common)?;
    }
    match cli.verb {
        Verb::Run(args) => verb_run(args),
        Verb::Ls => verb_ls(&common),
        Verb::Call { method, params } => {
            let params = match params {
                Some(text) => json_arg("params", &text)?,
                None => json!({}),
            };
            let result = call(&common, &method, params)?;
            print_json(&result, !common.json);
            Ok(ExitCode::SUCCESS)
        }
        Verb::Send { paste, text } => {
            call(
                &common,
                "input.send",
                json!({"text": text.join(" "), "paste": paste}),
            )?;
            Ok(ExitCode::SUCCESS)
        }
        Verb::Keys { keys } => {
            call(&common, "input.send", json!({"keys": keys}))?;
            Ok(ExitCode::SUCCESS)
        }
        Verb::Text(args) => verbs::text(&common, args),
        Verb::Find(args) => verbs::find(&common, args),
        Verb::Cursor => verbs::cursor(&common),
        Verb::Wait(args) => verbs::wait(&common, args),
        Verb::Frames(args) => verbs::frames(&common, args),
        Verb::Widgets(args) => verbs::widgets(&common, args),
        Verb::Heat { frame, classes } => verbs::heat(&common, &frame, classes),
        Verb::Idle { frame } => verbs::idle(&common, &frame),
        Verb::Draw(verb) => verbs::draw(&common, verb),
        Verb::Show => verbs::show(&common),
        Verb::Attach(args) => tools::attach(&common, args),
        Verb::Grab(args) => tools::grab(&common, args),
        Verb::Focus(args) => tools::focus(&common, args),
        Verb::Click(args) => tools::click(&common, args),
        Verb::Shot(args) => tools::shot(&common, args),
        Verb::Snap => replay::snap(&common),
        Verb::Replay(args) => replay::replay(args),
        Verb::Tape { verb } => replay::tape(&common, verb),
        Verb::App(args) => apps::app(&common, args),
        Verb::Store(verb) => store::store(&common, verb),
        Verb::Dev(verb) => dev::dev(&common, verb),
        Verb::Python(args) => apps::python(&common, args),
        Verb::Manage(args) => manage::manage(&common, args),
        Verb::Tmux(verb) => tmux::tmux(&common, verb),
        Verb::Debug(verb) => verbs::debug(&common, verb),
        Verb::Events { topics, snapshot } => verb_events(&common, topics, snapshot),
    }
}

pub fn connect(common: &Common) -> Result<Client, Fail> {
    Ok(Client::connect_session(common.session.as_deref())?)
}

/// One request on a fresh connection.
pub fn call(common: &Common, method: &str, params: Value) -> Result<Value, Fail> {
    Ok(connect(common)?.call(method, params)?)
}

pub fn print_json(value: &Value, pretty: bool) {
    let text = if pretty {
        serde_json::to_string_pretty(value)
    } else {
        serde_json::to_string(value)
    };
    println!("{}", text.expect("a Value serialises"));
}

fn verb_run(args: Run) -> Result<ExitCode, Fail> {
    let argv = if args.command.is_empty() {
        vec![
            std::env::var("SHELL")
                .ok()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "/bin/sh".into()),
        ]
    } else {
        args.command
    };
    let apps = if args.app.is_empty() {
        Vec::new()
    } else {
        if args.transparent {
            return Err(Fail::usage(
                "--app with --transparent",
                "nothing is drawn on a transparent stream",
            ));
        }
        let program = apps::program(apps::APP).ok_or_else(apps::not_found(apps::APP))?;
        // Each with what it declares: `app.start` asks for it.
        let words = |app: &String| {
            let mut argv = vec![program.clone()];
            argv.extend(app.split_whitespace().map(str::to_string));
            let declares = manage::declares(&argv);
            (argv, declares)
        };
        args.app.iter().map(words).collect()
    };
    let config = ptyrc_server::Config {
        argv,
        name: args.name,
        headless: args.headless,
        size: args.size,
        host_log: args.host_log,
        // Nothing looks at a transparent stream: no reason to hold it.
        coalesce_ms: if args.transparent {
            0
        } else {
            args.coalesce_ms
        },
        host_fg: args.host_fg,
        host_bg: args.host_bg,
        // A transparent stream is not touched: nothing is asked.
        ask_host_colors: !args.transparent,
        record: args.record,
        record_input: args.record_input,
        presets: !args.no_presets && !args.transparent,
        // Nothing is drawn on a transparent stream.
        hotkey: (!args.no_hotkey && !args.transparent).then(hotkey_command),
        hide: hide_key().filter(|_| !args.transparent),
        handoff: false,
        apps,
        transparent: args.transparent,
    };
    let exit = ptyrc_server::run(config, plugins::engine(args.transparent, !args.no_presets))?;
    Ok(ExitCode::from(exit.status.clamp(0, 255) as u8))
}

/// What ctrl+t ctrl+t runs: the words of `$PTYRC_HOTKEY`; else the menu
/// of this binary in a modal widget, `ptyrc manage --overlay`.
pub fn hotkey_command() -> Vec<String> {
    let words = std::env::var("PTYRC_HOTKEY").unwrap_or_default();
    let words: Vec<String> = words.split_whitespace().map(str::to_string).collect();
    if !words.is_empty() {
        return words;
    }
    let exe = std::env::current_exe().ok();
    let exe = exe.and_then(|p| p.into_os_string().into_string().ok());
    vec![
        exe.unwrap_or_else(|| "ptyrc".into()),
        "manage".into(),
        "--overlay".into(),
    ]
}

/// The key after ctrl+t that hides all: the one character of
/// `$PTYRC_HIDE_KEY`, a letter or a digit; empty: none; else `h`.
pub fn hide_key() -> Option<u8> {
    match std::env::var("PTYRC_HIDE_KEY")
        .as_deref()
        .map(str::as_bytes)
    {
        Ok(b"") => None,
        Ok(&[key]) if key.is_ascii_alphanumeric() => Some(key),
        _ => Some(b'h'),
    }
}

fn verb_ls(common: &Common) -> Result<ExitCode, Fail> {
    let mut rows = Vec::new();
    for s in session::list() {
        // A session that dies between the listing and the hello is skipped.
        if let Ok(client) = Client::connect(&s.path) {
            rows.push(client.hello().clone());
        }
    }
    if common.json {
        print_json(&Value::Array(rows), false);
        return Ok(ExitCode::SUCCESS);
    }
    let width = rows
        .iter()
        .filter_map(|r| r["session"].as_str())
        .map(str::len)
        .max()
        .unwrap_or(0)
        .max(7);
    if rows.is_empty() {
        eprintln!("ptyrc: no session\n  start one: ptyrc run -- CMD");
    } else {
        println!(
            "  {:width$}  {:>7}  {:>7}  {:>6}  COMMAND",
            "SESSION", "PID", "SIZE", "ACTIVE"
        );
    }
    // The one `-s auto` takes: typed in last; the only one.
    let dates = || rows.iter().map(|r| r["active_at"].as_u64());
    let last = dates().flatten().max();
    let auto = match rows.len() {
        1 => Some(0),
        _ => dates().rposition(|at| at.is_some() && at == last),
    };
    let now = unix_ms();
    for (i, row) in rows.iter().enumerate() {
        let size = format!("{}x{}", row["size"][0], row["size"][1]);
        let argv: Vec<&str> = row["argv"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let active = row["active_at"].as_u64();
        println!(
            "{} {:width$}  {:>7}  {:>7}  {:>6}  {}",
            if auto == Some(i) { '*' } else { ' ' },
            row["session"].as_str().unwrap_or("?"),
            row["pid"],
            size,
            active.map_or("-".into(), |at| ago(now.saturating_sub(at))),
            argv.join(" ")
        );
    }
    Ok(ExitCode::SUCCESS)
}

fn verb_events(common: &Common, topics: Vec<String>, snapshot: bool) -> Result<ExitCode, Fail> {
    let mut client = connect(common)?;
    let topics: Vec<&str> = if topics.is_empty() {
        // The mouse is asked of the host only when named; `move` is the
        // word of an app that moves.
        let asked = |t: &&str| !["mouse", "hover", "move"].contains(t);
        TOPICS.iter().copied().filter(asked).collect()
    } else {
        topics.iter().map(String::as_str).collect()
    };
    client.call("subscribe", json!({"topics": topics, "snapshot": snapshot}))?;
    loop {
        match client.next_event(None) {
            Ok(Some(event)) => {
                let exit = event.event == "exit";
                print_json(&json!({"event": event.event, "data": event.data}), false);
                if exit {
                    return Ok(ExitCode::SUCCESS);
                }
            }
            Ok(None) => {}
            Err(ClientError::Closed) => return Ok(ExitCode::SUCCESS),
            Err(e) => return Err(e.into()),
        }
    }
}
