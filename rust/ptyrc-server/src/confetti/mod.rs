// SPDX-License-Identifier: GPL-3.0-or-later
//! The confetti layer: the app system above the driver, built on
//! [`Layer`] and [`Lx`] alone. Moved here part by part; what has not
//! moved still runs in the driver.

pub mod check;
mod cut;
pub mod identity;
mod own;

use crate::engine::ConnId;
use crate::layer::{AppChange, Before, Ear, Hit, How, Layer, Lx, Peer, Req, ReqId};
use ptyrc_proto::RpcError;
use serde_json::Value;

/// The layer of `ptyrc run`.
pub fn layer() -> Box<dyn Layer> {
    Box::new(Confetti::default())
}

#[derive(Default)]
pub struct Confetti {
    who: identity::Who,
    objects: own::Objects,
    cuts: cut::Cuts,
}

impl Layer for Confetti {
    fn name(&self) -> &'static str {
        "confetti"
    }

    fn on_hello(&mut self, conn: ConnId, _: Peer, hello: &mut Value, lx: &mut Lx) {
        check::hello(conn, hello, lx);
    }

    fn on_disconnect(&mut self, conn: ConnId, _: &mut Lx) {
        self.who.forget(conn);
        self.objects.forget(conn);
        self.cuts.forget(conn);
    }

    fn before(&mut self, req: &mut Req, lx: &mut Lx) -> Before {
        match req.method.as_str() {
            "auth" => Before::Answer(self.who.auth(req, lx)),
            _ => match check::request(&self.who, req, lx) {
                Before::Pass => self.cuts.before(&self.who, &self.objects, req, lx),
                refused => refused,
            },
        }
    }

    fn after(
        &mut self,
        _: ConnId,
        id: ReqId,
        _: &str,
        answer: &mut Result<Value, RpcError>,
        lx: &mut Lx,
    ) {
        self.cuts.after(&mut self.objects, id, answer, lx);
    }

    fn hears(&self, conn: ConnId, topic: &str) -> bool {
        check::hears(&self.who, conn, topic)
    }

    fn on_event(&mut self, conn: ConnId, topic: &str, data: &Value, how: How, lx: &Lx) -> Ear {
        match how {
            // Its keys, its widget, a move: told whole.
            How::Direct => Ear::Whole,
            // Of `widgets`, its own alone.
            _ => match check::ear(&self.who, conn, topic, data, lx) {
                Ear::Whole if topic == "widgets" => match own::Own::of(&self.who, conn, lx) {
                    Some(own) => own::widget_to(&own, data).map_or(Ear::Deaf, Ear::Cut),
                    None => Ear::Whole,
                },
                ear => ear,
            },
        }
    }

    fn on_hit(&mut self, conn: ConnId, topic: &str, hit: &Value, lx: &Lx) -> Option<Hit> {
        self.objects.hit(&self.who, conn, topic, hit, lx)
    }

    fn on_app(&mut self, app: u64, _: AppChange, lx: &mut Lx) {
        if self.who.reread(app, lx) {
            lx.refresh();
        }
    }
}
