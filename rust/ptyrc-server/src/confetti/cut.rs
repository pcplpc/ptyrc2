// SPDX-License-Identifier: GPL-3.0-or-later
//! A narrowed app sees its own, and below `text` its answers are cut to
//! its degree (`ptyrc_rules::lower`, shared with the headless runner):
//! the request rewritten in `before`, the answer cut in `after`, also
//! when it completes later.

use super::check::denied;
use super::identity::Who;
use super::own::{self, Objects, Own};
use crate::engine::ConnId;
use crate::layer::{Before, Lx, Req, ReqId};
use ptyrc_proto::{ErrorCode, RpcError};
use ptyrc_rules::grants::{Degree, Verdict, Why, check};
use ptyrc_rules::lower::{self, Cut, Plan};
use serde_json::{Value, json};
use std::collections::HashMap;

/// Below `layout`, the frame an app reads and the corner of its view on
/// the screen.
type ReadView = (u32, [u16; 2]);

/// What `after` makes of the answer of a request of a narrowed app.
struct Pending {
    conn: ConnId,
    /// As asked, before a plan replaced it.
    method: String,
    own: Own,
    cut: Option<(Cut, Degree)>,
    view: Option<ReadView>,
}

#[derive(Default)]
pub(super) struct Cuts {
    pending: HashMap<ReqId, Pending>,
}

/// Served by the driver as host functions: neither owned nor cut.
fn is_host(method: &str) -> bool {
    matches!(
        method,
        "clock.now"
            | "clock.zone"
            | "storage.get"
            | "storage.set"
            | "storage.remove"
            | "storage.list"
            | "app.result"
            | "file.stat"
            | "file.read"
            | "file.list"
            | "file.write"
            | "probe.git"
            | "probe.system"
    )
}

impl Cuts {
    pub fn forget(&mut self, conn: ConnId) {
        self.pending.retain(|_, p| p.conn != conn);
    }

    /// A request that passed the check: its params made its own, its
    /// limits, its plan at its degree.
    pub fn before(&mut self, who: &Who, objects: &Objects, req: &mut Req, lx: &mut Lx) -> Before {
        if is_host(req.method) {
            return Before::Pass;
        }
        let Some(own) = Own::of(who, req.conn, lx) else {
            return Before::Pass;
        };
        let (conn, method) = (req.conn, req.method.clone());
        let params = &mut *req.params;
        if let Err(e) = objects.params(&own, &method, params) {
            return Before::Answer(Err(e));
        }
        // Its frame gone: what it draws is shown nowhere, not refused.
        let frame = params.get("frame").and_then(Value::as_u64);
        if let Some(frame) = frame.filter(|f| *f != 0 && own.frame() == Some(*f as u32))
            && frame_info(conn, json!(frame), lx).is_err()
        {
            params["frame"] = json!(ptyrc_core::NOWHERE);
        }
        if let Err(e) = own::limits(conn, &own, &method, params, lx) {
            return Before::Answer(Err(e));
        }
        // Below `shape`, told unscrolled: its frame cells, the view's.
        if own.degree < Degree::Shape
            && matches!(method.as_str(), "draw.put" | "draw.update" | "draw.ext")
        {
            let frame = params.get("frame").and_then(Value::as_u64);
            let frame = (frame.and_then(|f| u32::try_from(f).ok())).or(own.frame());
            let origin = lx.view_of(frame.unwrap_or(ptyrc_core::RAW));
            lower::in_view(params, origin.map_or([0, 0], |(_, origin)| origin));
        }
        // Below `layout`: its reads of its surface, told as frame 0.
        let view = read_view(conn, &own, lx);
        let held = lx.identity(own.app).map(|(_, held)| held);
        let lowered = held.is_some_and(|h| matches!(check(h, &method, params), Verdict::Lower(_)));
        let plan = held.and_then(|held| {
            let degree = held.cut()?;
            let read = view.map_or(ptyrc_core::RAW, |(frame, _)| frame);
            Some((
                lower::plan(&method, params, degree, &held.words, &held.hand, read),
                degree,
            ))
        });
        let mut pending = Pending {
            conn,
            method,
            own,
            cut: None,
            view,
        };
        let before = match plan {
            None => Before::Pass,
            // Fail closed: lowered by the table, not planned.
            Some((Plan::Pass, _)) if lowered => {
                Before::Answer(Err(denied(&pending.method, Why::Unlisted)))
            }
            Some((Plan::Pass, _)) => Before::Pass,
            Some((Plan::Answer(mut value), degree)) => {
                value["degree"] = json!(degree.name());
                Before::Answer(Ok(value))
            }
            Some((Plan::Ask(method, params, cut), degree)) => {
                *req.method = method.to_string();
                *req.params = params;
                pending.cut = Some((cut, degree));
                Before::Pass
            }
        };
        self.pending.insert(req.id, pending);
        before
    }

    /// The answer of a request `before` kept: cut, its own, in its
    /// cells.
    pub fn after(
        &mut self,
        objects: &mut Objects,
        id: ReqId,
        answer: &mut Result<Value, RpcError>,
        lx: &Lx,
    ) {
        let Some(p) = self.pending.remove(&id) else {
            return;
        };
        let value = match answer {
            Ok(value) => value,
            Err(error) => {
                *error = lower::scrub(error.clone());
                return;
            }
        };
        if let Some((cut, degree)) = &p.cut {
            *value = cut.apply(std::mem::take(value), *degree);
        }
        let held = lx.identity(p.own.app).map(|(_, held)| held);
        let cut = held.and_then(|h| Some((h.cut()?, h.words.as_slice(), &h.hand)));
        objects.answer(p.conn, &p.own, &p.method, value, cut);
        if p.own.degree < Degree::Shape {
            let origin = |f: u64| Some(lx.view_of(u32::try_from(f).ok()?)?.1);
            lower::unscrolled(value, &origin);
        }
        if let Some((_, at)) = p.view {
            lower::on_surface(value, at);
        }
    }
}

/// The info of `frame`, as `frame.get` tells it to the user.
fn frame_info(conn: ConnId, frame: Value, lx: &mut Lx) -> Result<Value, RpcError> {
    let mut found = lx.call(conn, "frame.get", json!({"frame": frame}))?;
    let found = found["frame"].take();
    match found["id"].is_u64() {
        true => Ok(found),
        false => Err(RpcError::new(ErrorCode::Internal, "frame.get: no id")),
    }
}

/// Below `layout`, the frame its reads are of and the corner of its
/// view on the screen; `None`: the raw one, or its frame gone.
fn read_view(conn: ConnId, own: &Own, lx: &mut Lx) -> Option<ReadView> {
    let frame = own.read().filter(|_| own.degree < Degree::Layout)?;
    let info = frame_info(conn, json!(frame), lx).ok()?;
    let corner = |i: usize| info["rect"][i].as_u64().and_then(|v| u16::try_from(v).ok());
    Some((frame, [corner(0)?, corner(1)?]))
}
