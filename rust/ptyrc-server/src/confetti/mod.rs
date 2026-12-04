// SPDX-License-Identifier: GPL-3.0-or-later
//! The confetti layer: the app system above the driver, built on
//! [`Layer`] and [`Lx`] alone. Moved here part by part; what has not
//! moved still runs in the driver.

pub mod check;
pub mod identity;

use crate::engine::ConnId;
use crate::layer::{AppChange, Before, Ear, How, Layer, Lx, Peer, Req};
use serde_json::Value;

/// The layer of `ptyrc run`.
pub fn layer() -> Box<dyn Layer> {
    Box::new(Confetti::default())
}

#[derive(Default)]
pub struct Confetti {
    who: identity::Who,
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
    }

    fn before(&mut self, req: &mut Req, lx: &mut Lx) -> Before {
        match req.method.as_str() {
            "auth" => Before::Answer(self.who.auth(req, lx)),
            _ => check::request(&self.who, req, lx),
        }
    }

    fn hears(&self, conn: ConnId, topic: &str) -> bool {
        check::hears(&self.who, conn, topic)
    }

    fn on_event(&mut self, conn: ConnId, topic: &str, data: &Value, how: How, lx: &Lx) -> Ear {
        match how {
            // Its keys, its widget, a move: told whole.
            How::Direct => Ear::Whole,
            _ => check::ear(&self.who, conn, topic, data, lx),
        }
    }

    fn on_app(&mut self, app: u64, _: AppChange, lx: &mut Lx) {
        if self.who.reread(app, lx) {
            lx.refresh();
        }
    }
}
