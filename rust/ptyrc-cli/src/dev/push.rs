// SPDX-License-Identifier: GPL-3.0-or-later
//! `ptyrc dev push`: an app to a registry server (`registry/API.md`);
//! `ptyrc dev build`: a Rust app's module, as the store builds it.

use super::{GitApp, dirty, git, git_app, git_raw, is_dir};
use crate::Fail;
use crate::store::io_text;
use clap::Args;
use ptyrc_store::install::StoreLock;
use ptyrc_store::push::{self, Pushed};
use ptyrc_store::registry::{self, Registry, read_pointer};
use ptyrc_store::sync::{self, Synced};
use ptyrc_store::{
    Checked, DirTree, Dirs, Entry, ErrorKind, Origin, Registries, Subset, Version, build,
    check_all, sha256_hex, tar, tokens, tree,
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::SystemTime;

/// The bound on a description, characters: one line of the registry's
/// page on a 375px screen.
const MAX_DESCRIPTION: usize = 64;

#[derive(Args)]
pub struct PushArgs {
    /// The apps' directories, each in turn [default: .]
    #[arg(value_name = "DIR")]
    dirs: Vec<PathBuf>,
    /// List the commit at HEAD of the app's repository, not an archive
    ///
    /// The commit is on its remote already; the origin is the remote's.
    #[arg(long)]
    git: bool,
    /// --git: the remote of the origin [default: origin, else the only one]
    #[arg(long, value_name = "NAME", requires = "git")]
    remote: Option<String>,
    /// The registry server of store.toml [default: the first `api`]
    #[arg(long, value_name = "NAME")]
    registry: Option<String>,
    /// What the registry shows, 64 characters at most [default: the
    /// manifest's summary]
    #[arg(long, value_name = "TEXT")]
    description: Option<String>,
    /// The name's token [default: the one tokens.toml holds]
    ///
    /// Accepted, it is kept there.
    #[arg(long, value_name = "TOKEN")]
    token: Option<String>,
    /// Print the token the registry answers to a first push
    #[arg(long)]
    show_token: bool,
    /// Check, build and pack; send nothing
    ///
    /// Printed: what is left out, the revision and the size, and how the
    /// registry lists that revision. Status 0: each the registry's
    /// latest; 3: one not, or the registry not read.
    #[arg(long)]
    dry_run: bool,
}

/// Every problem of `errors` on stderr, then the count; status 1.
pub(super) fn report(dir: &Path, errors: &[ptyrc_store::Error]) -> ExitCode {
    for e in errors {
        eprintln!("ptyrc: {}", e.message);
        if let Some(h) = &e.hint {
            eprintln!("  {h}");
        }
    }
    let n = errors.len();
    eprintln!(
        "ptyrc: {}: {n} problem{}",
        dir.display(),
        if n == 1 { "" } else { "s" }
    );
    ExitCode::from(1)
}

/// The tree at `dir` as the install checks it; a Rust app, its sources
/// by the rule of the build; `todo`: a `TODO` of the template refused.
fn checked(dir: &Path, todo: bool) -> Result<Checked, ExitCode> {
    let tree = DirTree::new(dir);
    let ok = check_all(&tree).map_err(|v| report(dir, &v))?;
    let mut problems = match ok.manifest.app.entry {
        Entry::Rust(_) => build::sources(&tree, &ok),
        Entry::Script(_) => Vec::new(),
    };
    if todo {
        for t in ptyrc_store::manifest::todos(&ok.manifest) {
            problems.push(
                ptyrc_store::Error::new(
                    ErrorKind::Manifest,
                    format!("{t}: starts with TODO; the install refuses it"),
                )
                .with_hint("replace each TODO of the template"),
            );
        }
    }
    match problems.is_empty() {
        true => Ok(ok),
        false => Err(report(dir, &problems)),
    }
}

/// The registry server pushed to: `name`, else the first `api` of
/// store.toml.
fn server<'a>(
    dirs: &Dirs,
    registries: &'a Registries,
    name: Option<&str>,
) -> Result<&'a Registry, Fail> {
    let store = dirs.store();
    let found = match name {
        Some(n) => {
            let r = registries.list.iter().find(|r| r.name == n);
            let r = r.ok_or_else(|| Fail {
                status: 4,
                message: format!("registry {n}: not in {}", store.display()),
                hint: Some("ptyrc store registry ls".into()),
            })?;
            if r.api.is_none() {
                return Err(Fail::usage(
                    format!("registry {n}: not a registry server"),
                    "one added with --api: ptyrc store registry add NAME URL --api",
                ));
            }
            r
        }
        None => registries
            .list
            .iter()
            .find(|r| r.api.is_some())
            .ok_or_else(|| {
                Fail::usage(
                    format!("no registry server in {}", store.display()),
                    "ptyrc store registry add NAME https://host --api",
                )
            })?,
    };
    Ok(found)
}

/// A refusal of the server, a 401 said plainly.
fn refused(name: &str, e: ptyrc_store::Error) -> Fail {
    // `http` says `URL: STATUS: what the server said`.
    if e.message.contains(": 401: ") {
        return Fail {
            status: 2,
            message: format!(
                "{name}: refused ({}): the name is someone else's, or its token is on another machine",
                e.message
            ),
            hint: Some(
                "another [app] id in ptyrc-app.toml; or --token TOKEN, from the tokens.toml of the first push".into(),
            ),
        };
    }
    Fail::from(e)
}

/// Status of a dry run: a revision not the registry's latest, or the
/// registry not read.
const NOT_LATEST: u8 = 3;

/// One app pushed, or dry run: its status and its object of `--json`.
struct Done {
    status: u8,
    sent: bool,
    value: Value,
}

impl Done {
    /// Problems said on stderr by [`report`]: status 1.
    fn problems(dir: &Path) -> Done {
        Done {
            status: 1,
            sent: false,
            value: json!({"dir": dir.display().to_string(), "status": 1, "error": "problems, on stderr"}),
        }
    }
}

/// The first status not 0, an error before [`NOT_LATEST`].
fn worse(a: u8, b: u8) -> u8 {
    match (a, b) {
        (0, x) | (x, 0) | (NOT_LATEST, x) => x,
        (a, _) => a,
    }
}

pub fn push(json: bool, args: PushArgs) -> Result<ExitCode, Fail> {
    let apps = match args.dirs.is_empty() {
        true => vec![PathBuf::from(".")],
        false => args.dirs.clone(),
    };
    if apps.len() > 1 && (args.token.is_some() || args.description.is_some()) {
        return Err(Fail::usage(
            format!("--token, --description: one app; {} given", apps.len()),
            "one DIR with --token or --description",
        ));
    }
    let dirs = Dirs::from_env()?;
    let registries = Registries::load(&dirs)?;
    let target = match (args.dry_run, &args.registry) {
        // A dry run names a registry only when asked to.
        (true, None) => registries.list.iter().find(|r| r.api.is_some()),
        _ => Some(server(&dirs, &registries, args.registry.as_deref())?),
    };
    let copy = match (args.dry_run, target) {
        (true, Some(r)) => Some(fetched(&dirs, r).map(|()| r)),
        _ => None,
    };
    let (mut status, mut sent, mut out) = (0, false, Vec::new());
    for dir in &apps {
        let done = one(&args, dir, &dirs, target, copy.as_ref(), json).unwrap_or_else(|f| {
            eprintln!("ptyrc: {}", f.message);
            if let Some(h) = f.hint.as_deref().filter(|h| !h.is_empty()) {
                eprintln!("  {h}");
            }
            Done {
                status: f.status,
                sent: false,
                value: json!({"dir": dir.display().to_string(), "status": f.status, "error": f.message}),
            }
        });
        status = worse(status, done.status);
        sent |= done.sent;
        out.push(done.value);
    }
    if let (true, Some(r)) = (sent, target) {
        resync(&dirs, r);
    }
    if json {
        crate::print_json(&Value::Array(out), false);
    }
    Ok(ExitCode::from(status))
}

/// The copy of `r` a dry run compares with: fetched unless younger than
/// [`Registry::max_age`]. `Err`: why it is not read.
fn fetched(dirs: &Dirs, r: &Registry) -> Result<(), String> {
    let _lock = StoreLock::take(dirs, || {
        eprintln!("ptyrc: another ptyrc is installing; waiting")
    })
    .map_err(|e| e.message)?;
    match sync::sync(r, SystemTime::now(), Some(r.max_age())) {
        Synced::Local | Synced::Fresh | Synced::Fetched { .. } => Ok(()),
        Synced::Stale { error, .. } | Synced::Missing { error } => Err(error.message),
    }
}

/// How the registry lists a revision.
enum Listed {
    /// No registry server to compare with.
    Nowhere,
    /// The registry not read: why.
    Unread(String),
    /// The name not listed: the first push answers its token.
    NewName,
    /// The name listed, not the revision; `token`: one held or given.
    New {
        latest: Option<Version>,
        token: bool,
    },
    /// The newest version not yanked.
    Latest,
    /// Listed, not the latest: yanked, or older.
    Older {
        yanked: bool,
        latest: Option<Version>,
    },
}

/// `rev` of `origin` in the copy `copy`.
fn listing(copy: &Result<&Registry, String>, origin: &Origin, rev: &str, token: bool) -> Listed {
    let r = match copy {
        Ok(r) => r,
        Err(e) => return Listed::Unread(e.clone()),
    };
    let Some(rel) = origin.registry_path() else {
        return Listed::Nowhere;
    };
    let p = match read_pointer(&r.dir, &rel, origin) {
        Err(e) => return Listed::Unread(e.message),
        Ok(None) => return Listed::NewName,
        Ok(Some(p)) => p,
    };
    let latest = registry::latest(&p).cloned();
    match p.versions.iter().find(|v| v.commit == rev) {
        None => Listed::New { latest, token },
        Some(_) if !p.yanked && latest.as_ref().is_some_and(|l| l.commit == rev) => Listed::Latest,
        Some(v) => Listed::Older {
            yanked: p.yanked || v.yanked,
            latest,
        },
    }
}

/// `SHORT (DATE, TIER)`.
fn named(v: &Version) -> String {
    match &v.date {
        Some(d) => format!("{} ({d}, {})", short(&v.commit), v.tier.as_str()),
        None => format!("{} ({})", short(&v.commit), v.tier.as_str()),
    }
}

fn version_json(v: Option<&Version>) -> Value {
    v.map_or(Value::Null, |v| {
        json!({"rev": v.commit, "tier": v.tier.as_str(), "date": v.date.map(|d| d.to_string())})
    })
}

impl Listed {
    fn status(&self) -> u8 {
        match self {
            Listed::Nowhere | Listed::Latest => 0,
            _ => NOT_LATEST,
        }
    }

    /// What follows `nothing sent`.
    fn text(&self) -> String {
        match self {
            Listed::Nowhere => String::new(),
            Listed::Unread(e) => format!("; the registry not read: {e}"),
            Listed::NewName => "; a new name: the first push answers its token".into(),
            Listed::New { latest, token } => {
                let mut s = match latest {
                    Some(l) => format!("; not listed: the latest is {}", named(l)),
                    None => "; not listed".into(),
                };
                if !token {
                    s.push_str("; no token here: refused without --token");
                }
                s
            }
            Listed::Latest => "; the registry's latest".into(),
            Listed::Older { yanked: true, .. } => "; listed, yanked".into(),
            Listed::Older { latest, .. } => match latest {
                Some(l) => format!("; listed, not the latest: {}", named(l)),
                None => "; listed, not the latest".into(),
            },
        }
    }

    fn json(&self) -> Value {
        let (listed, latest, token, error) = match self {
            Listed::Nowhere => return Value::Null,
            Listed::Unread(e) => ("unread", None, None, Some(e.as_str())),
            Listed::NewName => ("new-name", None, None, None),
            Listed::New { latest, token } => ("new", latest.as_ref(), Some(*token), None),
            Listed::Latest => ("latest", None, None, None),
            Listed::Older {
                yanked: true,
                latest,
            } => ("yanked", latest.as_ref(), None, None),
            Listed::Older { latest, .. } => ("older", latest.as_ref(), None, None),
        };
        json!({"listed": listed, "latest": version_json(latest), "token": token, "error": error})
    }
}

/// Whether a push of `name` would send a token: `--token`, or one of
/// tokens.toml.
fn has_token(args: &PushArgs, dirs: &Dirs, host: &str, name: &str) -> Result<bool, Fail> {
    Ok(args.token.is_some() || tokens::get(dirs, host, name)?.is_some())
}

/// The app at `dir`, pushed or dry run.
fn one(
    args: &PushArgs,
    dir: &Path,
    dirs: &Dirs,
    target: Option<&Registry>,
    copy: Option<&Result<&Registry, String>>,
    json: bool,
) -> Result<Done, Fail> {
    is_dir(dir)?;
    let ok = match checked(dir, true) {
        Ok(c) => c,
        Err(_) => return Ok(Done::problems(dir)),
    };
    let app = &ok.manifest.app;
    let description = args.description.as_deref().unwrap_or(&app.summary);
    let n = description.chars().count();
    if n > MAX_DESCRIPTION {
        return Err(Fail::usage(
            match &args.description {
                Some(_) => format!("--description: {n} characters"),
                None => format!(
                    "{}: the summary, the default description: {n} characters",
                    app.id
                ),
            },
            format!("{MAX_DESCRIPTION} at most; --description TEXT"),
        ));
    }
    if args.git {
        return push_git(args, dir, &ok, description, dirs, target, copy, json);
    }
    let (archive, left) = match pack_used(dir, &ok) {
        Ok(p) => p,
        Err(_) => return Ok(Done::problems(dir)),
    };
    if !left.is_empty() && !json {
        println!("left out: {}", left.join(", "));
    }
    let rev = sha256_hex(&archive);
    let host = target.and_then(Registry::api_host);
    let origin = match &host {
        Some(h) => Some(Origin::parse(&format!("{h}/{}", app.id))?),
        None => None,
    };
    let id = origin.as_ref().map_or_else(|| app.id.clone(), Origin::id);
    let mut value = json!({
        "dir": dir.display().to_string(),
        "kind": "tar",
        "id": id,
        "version": app.version,
        "rev": rev,
        "size": archive.len(),
        "left_out": left,
        "sent": false,
    });
    if args.dry_run {
        let listed = match (copy, &origin, &host) {
            (Some(c), Some(o), Some(h)) => listing(c, o, &rev, has_token(args, dirs, h, &app.id)?),
            _ => Listed::Nowhere,
        };
        if !json {
            println!(
                "{id} {}: revision {rev}, {} bytes; nothing sent{}",
                app.version,
                archive.len(),
                listed.text()
            );
        }
        value["registry"] = listed.json();
        return Ok(Done {
            status: listed.status(),
            sent: false,
            value,
        });
    }
    let r = target.expect("a registry when not a dry run");
    let (base, host) = (r.api.as_deref().expect("api"), host.expect("api host"));
    let token = match &args.token {
        Some(t) => Some(t.clone()),
        None => tokens::get(dirs, &host, &app.id)?,
    };
    let pushed = push::push_tar(base, &archive, Some(description), token.as_deref())
        .map_err(|e| refused(&id, e))?;
    let answered = keep_token(dirs, &host, &pushed, args.token.as_deref())?;
    if !json {
        println!(
            "pushed {id} {} at {}, {}, {} bytes{}",
            app.version,
            short(&pushed.rev),
            pushed.tier,
            archive.len(),
            if pushed.created {
                ""
            } else {
                "; listed already"
            }
        );
        println!("others install it: ptyrc store add {id}");
    }
    sent_json(
        &mut value,
        &pushed,
        answered.filter(|_| args.show_token),
        json,
    );
    Ok(Done {
        status: 0,
        sent: true,
        value,
    })
}

/// The fields of a push done; `token`, shown (`--show-token`).
fn sent_json(value: &mut Value, pushed: &Pushed, token: Option<String>, json: bool) {
    value["sent"] = json!(true);
    value["tier"] = json!(pushed.tier);
    value["created"] = json!(pushed.created);
    if let Some(t) = token {
        match json {
            true => value["token"] = json!(t),
            false => println!("token {t}"),
        }
    }
}

/// The archive of the files the app uses ([`tree::used`]), and those
/// left out. Text only. A Rust app: built when `rustc` is there (what
/// it read is what is used); else every file under the entry's
/// directory, said. The subset packed passes the check.
fn pack_used(dir: &Path, ok: &Checked) -> Result<(Vec<u8>, Vec<String>), ExitCode> {
    let tree = DirTree::new(dir);
    let fail = |e: ptyrc_store::Error| report(dir, &[e]);
    let bad = tree::text_only(&tree, ok);
    if !bad.is_empty() {
        return Err(report(dir, &bad));
    }
    let mut read = None;
    if matches!(ok.manifest.app.entry, Entry::Rust(_)) {
        match build::Toolchain::find() {
            Ok(t) => read = Some(build_temp(dir, ok, &t, true).map_err(fail)?.sources),
            Err(e) => eprintln!(
                "ptyrc: note: not built ({}): every file under the entry's directory packed; \
                 the registry builds it and refuses a file it does not read",
                e.message
            ),
        }
    }
    let mut keep = tree::used(&tree, ok, read.as_deref()).map_err(fail)?;
    let left: Vec<String> = (ok.files.iter())
        .filter(|f| keep.binary_search(&f.path).is_err())
        .map(|f| f.path.clone())
        .collect();
    keep.extend(ok.manifest.app.assets.clone());
    let view = Subset::new(&tree, keep);
    let packed = check_all(&view).map_err(|v| report(dir, &v))?;
    let archive = tar::pack(&view, &packed).map_err(fail)?;
    Ok((archive, left))
}

fn short(rev: &str) -> &str {
    &rev[..rev.len().min(12)]
}

/// A token answered: written to tokens.toml, said once, returned. None
/// answered: `given` (`--token`), which the registry took, is written
/// when tokens.toml holds another or none.
fn keep_token(
    dirs: &Dirs,
    host: &str,
    pushed: &Pushed,
    given: Option<&str>,
) -> Result<Option<String>, Fail> {
    let Some(t) = &pushed.token else {
        if let Some(g) = given
            && tokens::get(dirs, host, &pushed.name)?.as_deref() != Some(g)
        {
            tokens::set(dirs, host, &pushed.name, g)?;
            eprintln!(
                "ptyrc: the token of {} written to {}",
                pushed.name,
                dirs.tokens().display()
            );
        }
        return Ok(None);
    };
    tokens::set(dirs, host, &pushed.name, t)?;
    eprintln!(
        "ptyrc: the token of {} written to {}: every later push wants it",
        pushed.name,
        dirs.tokens().display()
    );
    Ok(Some(t.clone()))
}

/// The copy of `r` fetched again, the pushes in it; a failure is a
/// warning.
fn resync(dirs: &Dirs, r: &Registry) {
    let Ok(_lock) = StoreLock::take(dirs, || {
        eprintln!("ptyrc: another ptyrc is installing; waiting")
    }) else {
        return;
    };
    if let Synced::Stale { error, .. } | Synced::Missing { error } =
        sync::sync(r, SystemTime::now(), None)
    {
        eprintln!("ptyrc: warning: {}", error.message);
        eprintln!("  ptyrc store sync, later");
    }
}

/// `--git`: HEAD of the repository holding `dir`, clean and on its
/// remote.
#[allow(clippy::too_many_arguments)]
fn push_git(
    args: &PushArgs,
    dir: &Path,
    ok: &Checked,
    description: &str,
    dirs: &Dirs,
    target: Option<&Registry>,
    copy: Option<&Result<&Registry, String>>,
    json: bool,
) -> Result<Done, Fail> {
    let GitApp {
        remote,
        pointer,
        commit,
        manifest,
        ..
    } = git_app(dir, args.remote.clone())?;
    let origin = pointer.origin()?;
    let first = "commit and push it first";
    if dirty(dir)? {
        return Err(Fail::usage(
            format!(
                "{}: uncommitted changes; HEAD is what is pushed",
                dir.display()
            ),
            first,
        ));
    }
    let on = git(dir, &["branch", "-r", "--contains", "HEAD"])?;
    let prefix = format!("{remote}/");
    if !on.lines().any(|l| l.trim().starts_with(&prefix)) {
        return Err(Fail::usage(
            format!(
                "{}: not on remote {remote} (as last fetched)",
                short(&commit)
            ),
            format!("git push {remote}; others fetch it from there"),
        ));
    }
    let text = git_raw(dir, &["show", &format!("{commit}:{manifest}")])?;
    let id = origin.id();
    let version = &ok.manifest.app.version;
    let mut value = json!({
        "dir": dir.display().to_string(),
        "kind": "git",
        "id": id,
        "version": version,
        "rev": commit,
        "sent": false,
    });
    let host = target.and_then(Registry::api_host);
    if args.dry_run {
        let listed = match (copy, &host) {
            (Some(c), Some(h)) => listing(c, &origin, &commit, has_token(args, dirs, h, &id)?),
            _ => Listed::Nowhere,
        };
        if !json {
            println!(
                "{id} {version}: commit {commit}; nothing sent{}",
                listed.text()
            );
        }
        value["registry"] = listed.json();
        return Ok(Done {
            status: listed.status(),
            sent: false,
            value,
        });
    }
    let r = target.expect("a registry when not a dry run");
    let (base, host) = (r.api.as_deref().expect("api"), host.expect("api host"));
    let token = match &args.token {
        Some(t) => Some(t.clone()),
        None => tokens::get(dirs, &host, &id)?,
    };
    let pushed = push::push_git(
        base,
        &origin,
        &commit,
        &text,
        &manifest,
        Some(description),
        token.as_deref(),
    )
    .map_err(|e| refused(&id, e))?;
    let answered = keep_token(dirs, &host, &pushed, args.token.as_deref())?;
    if !json {
        println!(
            "pushed {id} {version} at {}, {}{}",
            short(&pushed.rev),
            pushed.tier,
            if pushed.created {
                ""
            } else {
                "; listed already"
            }
        );
        println!("others install it: ptyrc store add {id}");
    }
    sent_json(
        &mut value,
        &pushed,
        answered.filter(|_| args.show_token),
        json,
    );
    Ok(Done {
        status: 0,
        sent: true,
        value,
    })
}

/// The store's build of the checked tree at `dir`, in a new 0700
/// directory of the system's temporary one, removed after; `rustc`'s
/// messages and the profile said on stderr.
pub(super) fn build_temp(
    dir: &Path,
    ok: &Checked,
    toolchain: &build::Toolchain,
    force: bool,
) -> ptyrc_store::Result<build::Built> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    let base = std::env::temp_dir().join(format!("ptyrc-build-{}-{nanos}", std::process::id()));
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&base)
            .map_err(|e| {
                ptyrc_store::Error::new(
                    ErrorKind::Io,
                    format!("{}: {}", base.display(), io_text(&e)),
                )
                .with_hint("a writable TMPDIR for the build")
            })?;
    }
    let options = build::Options {
        unconfined: force,
        ..build::Options::default()
    };
    eprintln!(
        "ptyrc: building {} with rustc {}",
        ok.manifest.app.id, toolchain.release
    );
    let built = build::build(
        &DirTree::new(dir),
        ok,
        &base.join("work"),
        toolchain,
        &options,
    );
    let _ = std::fs::remove_dir_all(&base);
    let built = built?;
    if !built.messages.trim().is_empty() {
        eprintln!("{}", built.messages.trim_end());
    }
    match &built.missing {
        Some(why) => eprintln!("ptyrc: warning: built without an OS profile ({why}), by --force"),
        None => eprintln!(
            "ptyrc: built under the profile: {}",
            built.profile.join("; ")
        ),
    }
    Ok(built)
}

/// `bytes` to `out` by a rename of a file beside it.
pub(super) fn write_out(out: &Path, bytes: &[u8]) -> ptyrc_store::Result<()> {
    let name = out.file_name().ok_or_else(|| {
        ptyrc_store::Error::new(
            ErrorKind::Usage,
            format!("--out {}: not a file name", out.display()),
        )
        .with_hint("--out FILE")
    })?;
    let io = |e: std::io::Error| {
        ptyrc_store::Error::new(ErrorKind::Io, format!("{}: {}", out.display(), io_text(&e)))
            .with_hint("a writable directory for --out")
    };
    let mut next = name.to_os_string();
    next.push(format!(".new-{}", std::process::id()));
    let next = out.with_file_name(next);
    std::fs::write(&next, bytes).map_err(io)?;
    std::fs::rename(&next, out).map_err(|e| {
        let _ = std::fs::remove_file(&next);
        io(e)
    })
}

/// `ptyrc dev build DIR --out FILE`: [`build_temp`], the module written
/// by [`write_out`].
pub fn build_out(dir: &Path, out: &Path, force: bool) -> Result<ExitCode, Fail> {
    is_dir(dir)?;
    let ok = match checked(dir, false) {
        Ok(c) => c,
        Err(status) => return Ok(status),
    };
    if matches!(ok.manifest.app.entry, Entry::Script(_)) {
        return Err(Fail::usage(
            format!("{}: a script app: nothing to build", ok.manifest.app.id),
            "a Rust app: `rust = ...` in [app]",
        ));
    }
    let toolchain = build::Toolchain::find()?;
    let built = build_temp(dir, &ok, &toolchain, force)?;
    write_out(out, &built.wasm)?;
    eprintln!("ptyrc: wrote {}, {} bytes", out.display(), built.wasm.len());
    Ok(ExitCode::SUCCESS)
}
