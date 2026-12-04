// SPDX-License-Identifier: GPL-3.0-or-later
//! The check of a request against what its app holds; what a
//! connection hears of a topic; the `hello` of an app. The table and
//! the check are `ptyrc_rules::grants`, shared with the headless runner.

use super::identity::Who;
use crate::engine::ConnId;
use crate::layer::{Before, Ear, Lx, Req};
use ptyrc_proto::{ErrorCode, RpcError, TOPICS};
use ptyrc_rules::grants::{Grants, Verdict, Why, check, check_topic};
use ptyrc_rules::lower;
use serde_json::Value;

/// A request of `req.conn`: every request of an app, the calls of a
/// batch one by one. A connection not bound is the user's.
pub(super) fn request(who: &Who, req: &Req, lx: &Lx) -> Before {
    let Some(app) = who.app(req.conn) else {
        return Before::Pass;
    };
    let Some((_, held)) = lx.identity(app) else {
        return Before::Answer(Err(denied(req.method.as_str(), Why::Gone)));
    };
    if let Verdict::Denied(why) = check(held, req.method.as_str(), req.params) {
        return Before::Answer(Err(denied(req.method.as_str(), why)));
    }
    if req.method == "subscribe" {
        return subscribe(held, req.params);
    }
    Before::Pass
}

/// `subscribe`: a closed topic is refused. One not held is subscribed
/// and silent (`ear`, at each event: a grant given later is heard).
/// Topics the driver refuses are left to it.
fn subscribe(held: &Grants, params: &Value) -> Before {
    let topics = params.get("topics").and_then(Value::as_array);
    let topics = topics.into_iter().flatten().filter_map(Value::as_str);
    let topics: Vec<&str> = topics.collect();
    if topics.iter().any(|t| !TOPICS.contains(t)) {
        return Before::Pass;
    }
    for topic in topics {
        if let Verdict::Denied(why) = check_topic(held, topic) {
            return Before::Answer(Err(denied(&format!("subscribe: {topic}"), why)));
        }
    }
    Before::Pass
}

/// What `conn` is told of an event; asked at each event: a change of
/// the grants holds from the next.
pub(super) fn ear(who: &Who, conn: ConnId, topic: &str, data: &Value, lx: &Lx) -> Ear {
    let Some(app) = who.app(conn) else {
        return Ear::Whole;
    };
    let Some((_, held)) = lx.identity(app) else {
        return Ear::Deaf;
    };
    match (check_topic(held, topic), held.cut()) {
        (Verdict::Allow, None) => Ear::Whole,
        // Of the topics, `lower::event` cuts `frames` alone.
        (Verdict::Allow, Some(_)) if topic != "frames" => Ear::Whole,
        (Verdict::Allow, Some(degree)) => Ear::Cut(lower::event(topic, data.clone(), degree)),
        _ => Ear::Deaf,
    }
}

/// `ear` of the grants last read: a topic an app does not hold wakes
/// nothing.
pub(super) fn hears(who: &Who, conn: ConnId, topic: &str) -> bool {
    match who.held(conn) {
        None => true,
        Some(None) => false,
        Some(Some(held)) => matches!(check_topic(held, topic), Verdict::Allow),
    }
}

/// The `hello` of a connection of an app that holds less than `text`
/// tells no more, token or not: not `layer` either.
pub(super) fn hello(conn: ConnId, hello: &mut Value, lx: &Lx) {
    let held = lx.app_of(conn).and_then(|app| lx.identity(app));
    let Some(degree) = held.and_then(|(_, held)| held.cut()) else {
        return;
    };
    *hello = lower::hello(std::mem::take(hello), degree);
}

/// The error `denied` of `what`, a method or a topic.
pub fn denied(what: &str, why: Why) -> RpcError {
    let hint = match why {
        Why::Lacks(permission) => format!(
            "the app does not hold `{}`: declared by the app, granted by the user",
            permission.name()
        ),
        Why::Never => "closed to apps, whatever they hold: the user's hand only".to_string(),
        Why::Unlisted => "not open to apps".to_string(),
        Why::Gone => "the app of this connection has left the table".to_string(),
    };
    RpcError::new(ErrorCode::Denied, format!("{what}: denied")).with_hint(hint)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ptyrc_rules::grants::{METHODS, Permission};

    #[test]
    fn every_method_is_listed_once() {
        let mut listed: Vec<&str> = METHODS.iter().map(|m| m.0).collect();
        let mut known: Vec<&str> = ptyrc_proto::METHODS.to_vec();
        listed.sort_unstable();
        known.sort_unstable();
        assert_eq!(listed, known);
    }

    #[test]
    fn denied_names_the_permission() {
        let error = denied("input.grab", Why::Lacks(Permission::KeysGrab));
        assert_eq!(error.code.as_str(), "denied");
        assert_eq!(error.message, "input.grab: denied");
        assert!(error.hint.unwrap().contains("`keys-grab`"));
    }
}
