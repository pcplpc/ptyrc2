// SPDX-License-Identifier: GPL-3.0-or-later
//! `Lx`: the driver as a layer sees it, and the queue of what a hook
//! makes happen.

use super::{Driver, Effects};
use crate::confetti::identity::Identity;
use crate::engine::{ConnId, Ctx, Engine, Owned, SessionInfo};
use crate::layer::{How, Peer, ReqId};
use ptyrc_proto::envelope::event;
use ptyrc_proto::{ErrorCode, RpcError};
use ptyrc_rules::grants::Grants;
use serde_json::Value;
use std::time::Duration;

/// The driver, inside a hook of the layer.
pub struct Lx<'a> {
    d: &'a mut Driver,
    e: &'a mut dyn Engine,
}

/// What the table keeps of the start of an entry. Until starts and
/// the surface move to the layer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Start {
    /// A store app.
    pub store: bool,
    /// Of a store app; of a native app below `layout`, the frame the
    /// user gave.
    pub surface: Option<ptyrc_rules::surface::Surface>,
    /// The launcher's options: `--front` or `--back`, `--prefer`,
    /// `--alpha`, `--border`.
    pub front: Option<bool>,
    pub prefer: Option<String>,
    pub alpha: Option<f64>,
    pub border: Option<String>,
}

/// What happens while a hook runs, delivered once it returns.
pub(super) enum Queued {
    Fx(Effects),
    Emit(String, Value),
    Tell(ConnId, String, Value, How),
}

impl<'a> Lx<'a> {
    pub(super) fn new(d: &'a mut Driver, e: &'a mut dyn Engine) -> Lx<'a> {
        Lx { d, e }
    }

    /// Answer a request as the driver does, not passed through the
    /// layer: the objects it makes belong to `as_conn`. Its events are
    /// delivered when the hook returns. A method that would wait is
    /// refused, as in a batch.
    pub fn call(
        &mut self,
        as_conn: ConnId,
        method: &str,
        params: Value,
    ) -> Result<Value, RpcError> {
        let outer = std::mem::take(&mut self.d.after);
        let answer = self.d.answer(as_conn, method, params, self.e, true);
        let snapshot = std::mem::replace(&mut self.d.after, outer);
        let snapshot = snapshot.into_iter();
        (self.d.queued).extend(snapshot.map(|(c, t, d)| Queued::Tell(c, t, d, How::Snapshot)));
        answer.unwrap_or_else(|| {
            Err(RpcError::new(
                ErrorCode::BadRequest,
                format!("{method}: not allowed in a layer's call"),
            ))
        })
    }

    /// Answer a request held by `Before::Hold`; not passed through
    /// `after`. False: no such request, or its connection is gone.
    pub fn answer(&mut self, id: ReqId, result: Result<Value, RpcError>) -> bool {
        match self.d.held.remove(&id) {
            Some((conn, rid)) => {
                self.d.respond(conn, &rid, result);
                true
            }
            None => false,
        }
    }

    /// An event to one connection, not passed through `on_event`.
    pub fn send(&mut self, conn: ConnId, topic: &str, data: Value) {
        if let Some(conn) = self.d.conns.get_mut(&conn) {
            conn.send(&event(topic, data));
        }
    }

    /// Close a connection once the answer of its request is written.
    pub fn close(&mut self, conn: ConnId) {
        self.d.closing.push(conn);
    }

    /// The entry of the table whose token `conn` presents, with an
    /// identity; `conn` is bound to it in the driver too. Until starts
    /// move to the layer: the table makes the tokens.
    pub fn auth(&mut self, conn: ConnId, token: &str) -> Option<u64> {
        let now = self.d.now();
        let app = self.d.apps.as_mut()?.auth(conn, token, now)?;
        let id = app.identity.is_some().then_some(app.id)?;
        if let Some(conn) = self.d.conns.get_mut(&conn) {
            conn.app = Some(id);
        }
        Some(id)
    }

    /// Who an entry is and what it holds. Until starts move to the
    /// layer: the table keeps them.
    pub fn identity(&self, app: u64) -> Option<(&Identity, &Grants)> {
        let app = self.d.apps.as_ref()?.get(app)?;
        Some((app.identity.as_ref()?, &app.grants))
    }

    /// What the table keeps of the start of an entry. Until starts and
    /// the surface move to the layer.
    pub fn start(&self, app: u64) -> Option<Start> {
        use crate::grants::Surface as In;
        use ptyrc_rules::surface::Surface as Out;
        let app = self.d.apps.as_ref()?.get(app)?;
        let surface = super::heir::surface(app).map(|s| match s {
            In::Widget(frame) => Out::Widget(frame),
            In::Frame(frame) => Out::Frame(frame),
            In::Screen(frame) => Out::Screen(frame),
        });
        let given = &app.given;
        Some(Start {
            store: app.store().is_some(),
            surface,
            front: given.front,
            prefer: given.prefer.clone(),
            alpha: given.alpha,
            border: given.border.clone(),
        })
    }

    /// The entry of the table a connection belongs to.
    pub fn app_of(&self, conn: ConnId) -> Option<u64> {
        self.d.apps.as_ref()?.of_conn(conn)
    }

    /// The connections of an entry.
    pub fn conns_of(&self, app: u64) -> Vec<ConnId> {
        let app = self.d.apps.as_ref().and_then(|apps| apps.get(app));
        app.map(|app| app.conns.iter().copied().collect())
            .unwrap_or_default()
    }

    /// The process of a connection, as told at accept.
    pub fn peer(&self, conn: ConnId) -> Option<Peer> {
        self.d.peers.get(&conn).copied()
    }

    /// The info of an entry, as `app.list` tells it.
    pub fn app(&self, id: u64) -> Option<Value> {
        self.d.app_info(id, None, self.e)
    }

    /// The info of an entry is told again on the topic `apps`.
    pub fn touch(&mut self, app: u64) {
        if let Some(apps) = &mut self.d.apps {
            apps.touch_id(app);
        }
    }

    /// A line in the log of an entry.
    pub fn note(&self, app: u64, line: &str) {
        if let Some(apps) = &self.d.apps {
            apps.note(app, line);
        }
    }

    /// What a connection owns in the engine.
    pub fn owned(&self, conn: ConnId) -> Owned {
        self.e.owned(conn)
    }

    /// The widgets placed: owner, sprite, screen corner.
    pub fn placed_widgets(&self) -> Vec<(u64, u64, [i64; 2])> {
        self.e.placed_widgets()
    }

    /// The view of a frame: screen cell of its corner, its origin.
    pub fn view_of(&self, frame: u32) -> Option<([u16; 2], [i64; 2])> {
        self.e.view_of(frame)
    }

    /// Move the widgets of `conn` from frame `from` to frame `to`.
    pub fn move_widgets(&mut self, conn: ConnId, from: u32, to: u32) {
        let (d, engine) = (&mut *self.d, &mut *self.e);
        let now = d.now();
        hook!(d, engine, now, |ctx| engine
            .move_widgets(conn, from, to, ctx));
    }

    /// The topics a connection subscribed to.
    pub fn topics_of(&self, conn: ConnId) -> Vec<String> {
        let conn = self.d.conns.get(&conn);
        conn.map(|c| c.topics.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// The topics the layer hears itself, in the union of the
    /// subscribed ones: in place of those it gave before.
    pub fn listen(&mut self, topics: &[&str]) {
        self.d.listens = topics.iter().map(|t| t.to_string()).collect();
        self.d.refresh_topics();
    }

    /// Ask `hears` again of every subscribed topic.
    pub fn refresh(&mut self) {
        self.d.refresh_topics();
    }

    pub fn info(&self) -> &SessionInfo {
        &self.d.info
    }

    /// The session's clock: since the start.
    pub fn now(&self) -> Duration {
        self.d.now()
    }

    /// Ask for a repaint.
    pub fn repaint(&mut self) {
        self.d.repaint = true;
    }
}
