// SPDX-License-Identifier: GPL-3.0-or-later
//! What an app holds, and the check of a request against it. See
//! `plan/design.md`, "Permissions". No clock, no state: the table and
//! pure functions.

use serde_json::Value;
use std::collections::BTreeSet;

/// What an app learns of the screen: a ladder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Degree {
    None,
    Layout,
    Shape,
    Words,
    Text,
}

impl Degree {
    pub fn name(self) -> &'static str {
        match self {
            Degree::None => "none",
            Degree::Layout => "layout",
            Degree::Shape => "shape",
            Degree::Words => "words",
            Degree::Text => "text",
        }
    }
}

macro_rules! permissions {
    ($($variant:ident $name:literal,)*) => {
        /// What the user grants, one yes or no each: in
        /// `permissions.toml` or at the pop-up (`ptyrc-server`).
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
        pub enum Permission { $($variant,)* }

        impl Permission {
            pub const ALL: &[Permission] = &[$(Permission::$variant,)*];

            pub fn name(self) -> &'static str {
                match self { $(Permission::$variant => $name,)* }
            }

            pub fn parse(name: &str) -> Option<Permission> {
                match name { $($name => Some(Permission::$variant),)* _ => None }
            }
        }
    };
}

permissions! {
    Layout "layout",
    Shape "shape",
    Words "words",
    Text "text",
    FrontWidget "front-widget",
    Front "front",
    ScreenWide "screen-wide",
    KeysArrows "keys-arrows",
    KeysGrab "keys-grab",
    KeysRead "keys-read",
    KeysSend "keys-send",
    Pointer "pointer",
    Clicks "clicks",
    ClicksGrab "clicks-grab",
    Clock "clock",
    Storage "storage",
    Files "files",
    FilesWrite "files-write",
    ProbeGit "probe-git",
    ProbeSystem "probe-system",
    LimitMemory "limit-memory",
    LimitTime "limit-time",
}

impl Permission {
    /// The degree of the screen it is, when it is one.
    pub fn degree(self) -> Option<Degree> {
        match self {
            Permission::Layout => Some(Degree::Layout),
            Permission::Shape => Some(Degree::Shape),
            Permission::Words => Some(Degree::Words),
            Permission::Text => Some(Degree::Text),
            _ => None,
        }
    }
}

/// What the user gave at the start (principle 4): words held for the
/// run whatever the degree, patterns `screen.find` is held to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hand {
    pub words: Vec<String>,
    /// `(pattern, regex)`.
    pub patterns: Vec<(String, bool)>,
}

/// What an identity holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grants {
    /// Everything, the closed methods too: the session, as the user.
    whole: bool,
    held: BTreeSet<Permission>,
    /// The words of `words`, as declared.
    pub words: Vec<String>,
    /// The user's words and patterns.
    pub hand: Hand,
}

impl Grants {
    /// The whole session.
    pub fn whole() -> Grants {
        Grants {
            whole: true,
            held: BTreeSet::new(),
            words: Vec::new(),
            hand: Hand::default(),
        }
    }

    /// These and the default profile.
    pub fn of(held: impl IntoIterator<Item = Permission>) -> Grants {
        Grants {
            whole: false,
            held: held.into_iter().collect(),
            words: Vec::new(),
            hand: Hand::default(),
        }
    }

    /// Less than the whole session: it sees its own alone.
    pub fn narrowed(&self) -> bool {
        !self.whole
    }

    pub fn holds(&self, permission: Permission) -> bool {
        self.whole || self.held.contains(&permission)
    }

    /// The degree its answers are cut to: None when nothing is cut,
    /// the whole session or `text`.
    pub fn cut(&self) -> Option<Degree> {
        Some(self.degree()).filter(|d| !self.whole && *d < Degree::Text)
    }

    /// The highest degree held.
    pub fn degree(&self) -> Degree {
        if self.whole {
            return Degree::Text;
        }
        let degrees = self.held.iter().filter_map(|p| p.degree());
        degrees.max().unwrap_or(Degree::None)
    }
}

/// What opens a method or a topic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    /// The default profile: had without asking.
    Open,
    /// An answer of this degree: below it, lowered to the degree held.
    Read(Degree),
    /// An act with no lesser form; a topic: no event without it.
    Needs(Permission),
    /// Answered without it, in a lesser form (`"degree": "none"`);
    /// never `denied`.
    Lowered(Permission),
    /// Closed to apps whatever they hold: the user's and the driver's.
    Never,
}

/// The answer of the check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    /// Answered as at this degree; a topic: subscribed, no event comes.
    Lower(Degree),
    Denied(Why),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Not held.
    Lacks(Permission),
    /// `Gate::Never`.
    Never,
    /// Not in the table.
    Unlisted,
    /// The app of the connection left the table.
    Gone,
}

use Degree::{Layout, Shape, Text};
use Gate::{Lowered, Needs, Never, Open, Read};

/// Every method of the protocol. One not listed is closed to apps.
/// `gate` refines some by their params.
pub const METHODS: &[(&str, Gate)] = &[
    ("auth", Open),
    ("batch", Open),
    ("subscribe", Open),
    ("session.info", Read(Text)),
    ("session.resize", Never),
    ("session.colors", Never),
    ("session.handoff", Never),
    ("screen.text", Read(Text)),
    ("screen.cells", Read(Text)),
    ("screen.find", Read(Text)),
    ("screen.shape", Read(Shape)),
    ("screen.cursor", Read(Shape)),
    ("screen.wait", Read(Text)),
    // Moves alone (`gate`); else never.
    ("input.send", Needs(Permission::KeysSend)),
    ("input.click", Never),
    ("input.grab", Needs(Permission::KeysGrab)),
    ("input.release", Open),
    ("tape.status", Never),
    ("tape.step", Never),
    ("tape.seek", Never),
    ("tape.play", Never),
    ("tape.pause", Never),
    ("tape.quit", Never),
    ("frame.list", Read(Layout)),
    ("frame.get", Read(Layout)),
    ("frame.at", Read(Layout)),
    ("frame.text", Read(Text)),
    ("frame.heat", Read(Shape)),
    ("frame.idle", Read(Shape)),
    ("draw.put", Open),
    ("draw.update", Open),
    ("draw.remove", Open),
    ("draw.clear", Open),
    ("draw.list", Open),
    ("draw.ext", Open),
    ("draw.exts", Open),
    ("layer.define", Never),
    ("layer.list", Never),
    ("widget.declare", Open),
    ("widget.show", Open),
    ("widget.set", Open),
    ("widget.hide", Open),
    ("widget.ask", Open),
    ("widget.release", Open),
    ("widget.focus", Never),
    ("widget.blur", Never),
    ("widget.list", Open),
    ("widget.borders", Open),
    ("app.list", Open),
    ("app.start", Never),
    ("app.enrol", Never),
    ("app.stop", Never),
    ("app.pause", Never),
    ("app.resume", Never),
    ("app.restart", Never),
    ("app.forget", Never),
    ("app.move", Never),
    ("app.permissions", Never),
    ("app.result", Open),
    ("clock.now", Lowered(Permission::Clock)),
    ("clock.zone", Lowered(Permission::Clock)),
    ("storage.get", Needs(Permission::Storage)),
    ("storage.set", Needs(Permission::Storage)),
    ("storage.remove", Needs(Permission::Storage)),
    ("storage.list", Needs(Permission::Storage)),
    ("file.stat", Open),
    ("file.read", Open),
    ("file.list", Open),
    ("file.write", Needs(Permission::FilesWrite)),
    ("probe.git", Lowered(Permission::ProbeGit)),
    ("probe.system", Lowered(Permission::ProbeSystem)),
    ("debug.overlay", Never),
    ("debug.dump", Never),
];

/// Every topic of `subscribe`.
pub const TOPICS: &[(&str, Gate)] = &[
    ("screen", Read(Shape)),
    ("cursor", Read(Shape)),
    ("frames", Read(Layout)),
    ("text", Read(Shape)),
    ("idle", Read(Shape)),
    ("draw", Open),
    // Every key; those of its focused widget and of its grab come
    // without a topic.
    ("input", Needs(Permission::KeysRead)),
    // Told event by event (`driver::own`): on its own things by
    // default, elsewhere with `clicks`, `pointer`.
    ("mouse", Open),
    ("hover", Open),
    ("size", Open),
    ("colors", Read(Shape)),
    ("widgets", Open),
    ("apps", Never),
    ("move", Open),
    ("exit", Open),
];

/// Named keys that are not text: a grab of these alone is `keys-arrows`.
const NOT_TEXT: &[&str] = &[
    "up", "down", "left", "right", "home", "end", "pageup", "pagedown", "insert", "delete",
];

/// Keys that move, typed into the program: `input.send` of these alone
/// is `keys-send`.
const MOVES: &[&str] = &[
    "up", "down", "left", "right", "home", "end", "pageup", "pagedown",
];

/// `input.send` of `keys` alone, all in [`MOVES`], not as the host.
fn moves_only(params: &Value) -> bool {
    let only_keys = params.as_object().is_some_and(|p| {
        p.iter().all(|(k, v)| match k.as_str() {
            "keys" => true,
            "host" => v.is_null() || *v == Value::Bool(false),
            _ => v.is_null(),
        })
    });
    let keys = params.get("keys").and_then(Value::as_array);
    only_keys
        && keys.is_some_and(|keys| {
            !keys.is_empty()
                && keys
                    .iter()
                    .all(|k| k.as_str().is_some_and(|k| MOVES.contains(&k)))
        })
}

fn not_text(key: &str) -> bool {
    let function = |k: &str| {
        k.strip_prefix('f')
            .and_then(|n| n.parse::<u8>().ok())
            .is_some_and(|n| (1..=12).contains(&n))
    };
    NOT_TEXT.contains(&key) || function(key)
}

/// What opens `method` with these params. None: not listed.
pub fn gate(method: &str, params: &Value) -> Option<Gate> {
    let listed = METHODS.iter().find(|(name, _)| *name == method)?.1;
    let has = |member: &str| params.get(member).is_some_and(|v| !v.is_null());
    Some(match method {
        "screen.shape"
            if params
                .get("words")
                .and_then(Value::as_array)
                .is_some_and(|w| !w.is_empty()) =>
        {
            Read(Degree::Words)
        }
        "screen.wait" if !has("pattern") => Read(Shape),
        "input.send" if !moves_only(params) => Never,
        "input.grab" => {
            let keys = params.get("keys").and_then(Value::as_array);
            let arrows = keys.is_some_and(|keys| {
                !keys.is_empty() && keys.iter().all(|k| k.as_str().is_some_and(not_text))
            });
            Needs(match arrows {
                true => Permission::KeysArrows,
                false => Permission::KeysGrab,
            })
        }
        // A modal takes the keys while shown.
        "widget.show" if params.get("modal") == Some(&Value::Bool(true)) => {
            Needs(Permission::KeysGrab)
        }
        _ => listed,
    })
}

/// The verdict of `gate` for `grants`; `None`: not listed.
pub fn judge(grants: &Grants, gate: Option<Gate>) -> Verdict {
    if grants.whole {
        return Verdict::Allow;
    }
    match gate {
        None => Verdict::Denied(Why::Unlisted),
        Some(Open) => Verdict::Allow,
        Some(Read(degree)) if grants.degree() >= degree => Verdict::Allow,
        Some(Read(_)) => Verdict::Lower(grants.degree()),
        Some(Needs(permission)) if grants.holds(permission) => Verdict::Allow,
        Some(Needs(permission)) => Verdict::Denied(Why::Lacks(permission)),
        Some(Lowered(permission)) if grants.holds(permission) => Verdict::Allow,
        Some(Lowered(_)) => Verdict::Lower(Degree::None),
        Some(Never) => Verdict::Denied(Why::Never),
    }
}

/// The check of a request. Every request of a connection that
/// presented a token goes through it; one without a token is the
/// user's and is not asked.
pub fn check(grants: &Grants, method: &str, params: &Value) -> Verdict {
    judge(grants, gate(method, params))
}

/// The check of one topic of `subscribe`. A topic not held is
/// subscribed and silent (`Lower`); a closed one is `Denied`.
pub fn check_topic(grants: &Grants, topic: &str) -> Verdict {
    let gate = TOPICS.iter().find(|(name, _)| *name == topic).map(|t| t.1);
    match judge(grants, gate) {
        Verdict::Denied(Why::Lacks(_)) => Verdict::Lower(grants.degree()),
        verdict => verdict,
    }
}

/// The ladder: a degree of the screen is held only with every
/// declared degree below it. A no to a degree is a no to those above.
pub fn ladder(declared: impl IntoIterator<Item = Permission>, held: &mut BTreeSet<Permission>) {
    let lowest_lacking = (declared.into_iter())
        .filter(|p| !held.contains(p))
        .filter_map(Permission::degree)
        .min();
    if let Some(lacking) = lowest_lacking {
        held.retain(|p| p.degree().is_none_or(|d| d < lacking));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ask(grants: &Grants, method: &str, params: Value) -> Verdict {
        check(grants, method, &params)
    }

    #[test]
    fn names_go_both_ways() {
        for p in Permission::ALL {
            assert_eq!(Permission::parse(p.name()), Some(*p));
        }
        assert_eq!(Permission::parse("type"), None);
    }

    #[test]
    fn the_degree_is_the_highest_held() {
        assert_eq!(Grants::of([]).degree(), Degree::None);
        assert_eq!(Grants::of([Permission::Pointer]).degree(), Degree::None);
        let grants = Grants::of([Permission::Layout, Permission::Words]);
        assert_eq!(grants.degree(), Degree::Words);
        assert_eq!(Grants::whole().degree(), Degree::Text);
        assert!(Degree::None < Degree::Layout && Degree::Words < Degree::Text);
    }

    #[test]
    fn whole_grants_allow_all() {
        let whole = Grants::whole();
        for (method, _) in METHODS {
            assert_eq!(ask(&whole, method, json!({})), Verdict::Allow, "{method}");
        }
        assert_eq!(ask(&whole, "no.such", json!({})), Verdict::Allow);
        for (topic, _) in TOPICS {
            assert_eq!(check_topic(&whole, topic), Verdict::Allow);
        }
    }

    #[test]
    fn the_default_profile() {
        let none = Grants::of([]);
        assert_eq!(ask(&none, "draw.put", json!({})), Verdict::Allow);
        assert_eq!(
            ask(&none, "screen.text", json!({})),
            Verdict::Lower(Degree::None)
        );
        assert_eq!(
            ask(&none, "input.send", json!({})),
            Verdict::Denied(Why::Never)
        );
        assert_eq!(
            ask(&none, "no.such", json!({})),
            Verdict::Denied(Why::Unlisted)
        );
        assert_eq!(
            ask(&none, "input.grab", json!({})),
            Verdict::Denied(Why::Lacks(Permission::KeysGrab))
        );
    }

    #[test]
    fn reading_is_lowered_to_the_degree_held() {
        let shape = Grants::of([Permission::Shape]);
        assert_eq!(
            ask(&shape, "screen.text", json!({})),
            Verdict::Lower(Degree::Shape)
        );
        assert_eq!(ask(&shape, "screen.shape", json!({})), Verdict::Allow);
        assert_eq!(
            ask(&shape, "screen.shape", json!({"words": ["fish"]})),
            Verdict::Lower(Degree::Shape)
        );
        assert_eq!(
            ask(&shape, "screen.shape", json!({"words": []})),
            Verdict::Allow
        );
        assert_eq!(ask(&shape, "frame.list", json!({})), Verdict::Allow);
        assert_eq!(
            ask(&shape, "screen.wait", json!({"stable_ms": 5})),
            Verdict::Allow
        );
        assert_eq!(
            ask(&shape, "screen.wait", json!({"pattern": "x"})),
            Verdict::Lower(Degree::Shape)
        );
        let text = Grants::of([Permission::Text]);
        assert_eq!(ask(&text, "screen.find", json!({})), Verdict::Allow);
        assert_eq!(
            ask(&text, "debug.dump", json!({})),
            Verdict::Denied(Why::Never)
        );
    }

    #[test]
    fn moves_typed_are_keys_send() {
        let send = Grants::of([Permission::KeysSend]);
        let ask_send = |params: Value| ask(&send, "input.send", params);
        assert_eq!(
            ask_send(json!({"keys": ["down", "up", "pagedown"]})),
            Verdict::Allow
        );
        assert_eq!(
            ask_send(json!({"keys": ["up"], "host": false})),
            Verdict::Allow
        );
        let never = Verdict::Denied(Why::Never);
        assert_eq!(ask_send(json!({"keys": ["up", "enter"]})), never);
        assert_eq!(ask_send(json!({"keys": ["delete"]})), never);
        assert_eq!(ask_send(json!({"keys": []})), never);
        assert_eq!(ask_send(json!({"keys": ["up"], "host": true})), never);
        assert_eq!(ask_send(json!({"keys": ["up"], "text": "x"})), never);
        assert_eq!(ask_send(json!({"keys": ["up"], "bytes": "eA=="})), never);
        assert_eq!(ask_send(json!({"text": "up"})), never);
        assert_eq!(
            ask(&Grants::of([]), "input.send", json!({"keys": ["up"]})),
            Verdict::Denied(Why::Lacks(Permission::KeysSend))
        );
    }

    #[test]
    fn a_grab_is_told_by_its_keys() {
        let arrows = Grants::of([Permission::KeysArrows]);
        let grab = |keys: Value| ask(&arrows, "input.grab", json!({"keys": keys}));
        assert_eq!(grab(json!(["up", "down", "f5"])), Verdict::Allow);
        let lacks = Verdict::Denied(Why::Lacks(Permission::KeysGrab));
        assert_eq!(grab(json!(["up", "q"])), lacks);
        assert_eq!(grab(json!(["f13"])), lacks);
        assert_eq!(grab(json!([])), lacks);
        assert_eq!(ask(&arrows, "input.grab", json!({})), lacks);
        assert_eq!(ask(&arrows, "widget.show", json!({"modal": true})), lacks);
        assert_eq!(
            ask(&arrows, "widget.show", json!({"modal": false})),
            Verdict::Allow
        );
    }

    #[test]
    fn the_host_functions() {
        let none = Grants::of([]);
        let lowered = Verdict::Lower(Degree::None);
        assert_eq!(ask(&none, "clock.now", json!({})), lowered);
        assert_eq!(
            ask(&Grants::of([Permission::Text]), "clock.zone", json!({})),
            lowered
        );
        let clock = Grants::of([Permission::Clock]);
        assert_eq!(ask(&clock, "clock.now", json!({})), Verdict::Allow);
        for m in [
            "storage.get",
            "storage.set",
            "storage.remove",
            "storage.list",
        ] {
            let lacks = Verdict::Denied(Why::Lacks(Permission::Storage));
            assert_eq!(ask(&clock, m, json!({})), lacks);
            assert_eq!(
                ask(&Grants::of([Permission::Storage]), m, json!({})),
                Verdict::Allow
            );
        }
        assert_eq!(ask(&none, "app.result", json!({})), Verdict::Allow);
    }

    #[test]
    fn a_topic_not_held_is_silent() {
        let none = Grants::of([]);
        let topic = |grants: &Grants, t: &str| check_topic(grants, t);
        assert_eq!(topic(&none, "size"), Verdict::Allow);
        assert_eq!(topic(&none, "text"), Verdict::Lower(Degree::None));
        assert_eq!(topic(&none, "input"), Verdict::Lower(Degree::None));
        assert_eq!(topic(&none, "apps"), Verdict::Denied(Why::Never));
        assert_eq!(topic(&none, "nope"), Verdict::Denied(Why::Unlisted));
        let keys = Grants::of([Permission::KeysRead, Permission::Shape]);
        assert_eq!(topic(&keys, "input"), Verdict::Allow);
        assert_eq!(topic(&keys, "hover"), Verdict::Allow);
        assert_eq!(topic(&none, "mouse"), Verdict::Allow);
    }

    #[test]
    fn every_method_and_topic_is_listed_once() {
        let mut listed: Vec<&str> = METHODS.iter().map(|m| m.0).collect();
        listed.sort_unstable();
        listed.dedup();
        assert_eq!(listed.len(), METHODS.len());
        let topics: Vec<&str> = TOPICS.iter().map(|t| t.0).collect();
        assert_eq!(topics, ptyrc_proto::TOPICS);
    }

    #[test]
    fn a_no_to_a_degree_is_a_no_above_it() {
        use Permission::{Clock, Layout as L, Shape as S, Text as T, Words as W};
        let held = |declared: &[Permission], denied: &[Permission]| {
            let mut held: BTreeSet<Permission> = declared
                .iter()
                .filter(|p| !denied.contains(p))
                .copied()
                .collect();
            ladder(declared.iter().copied(), &mut held);
            Grants::of(held).degree()
        };
        assert_eq!(held(&[S, W], &[]), Degree::Words);
        assert_eq!(held(&[S, W], &[S]), Degree::None);
        assert_eq!(held(&[S, T], &[S]), Degree::None);
        assert_eq!(held(&[S, W, T], &[W]), Degree::Shape);
        // Not declared: not below.
        assert_eq!(held(&[T], &[]), Degree::Text);
        assert_eq!(held(&[L, Clock], &[Clock]), Degree::Layout);
    }
}
