// SPDX-License-Identifier: GPL-3.0-or-later
//! The layer: a policy above the driver, given to [`run`](crate::run)
//! beside the engine.
//!
//! Unstable: hooks and calls change until an embedder has lived on them.
//!
//! A hook is called on the loop and must not block. A hook is never
//! called for what the layer does through [`Lx`]. What [`Lx::call`]
//! makes happen (events, completions) is held until the hook returns,
//! then delivered as if the driver had done it.

use crate::engine::ConnId;
use crate::mouse;
use ptyrc_proto::RpcError;
use serde_json::Value;
use std::os::fd::BorrowedFd;
use std::time::Duration;

pub use crate::driver::{Lx, Start};

/// A request, numbered by the driver: the same number in
/// [`Layer::after`] and [`Lx::answer`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ReqId(pub u64);

/// The process at the other end of a connection, as the kernel tells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Peer {
    pub pid: Option<u32>,
    pub uid: Option<u32>,
}

/// A request before the driver answers it.
pub struct Req<'a> {
    pub conn: ConnId,
    pub id: ReqId,
    /// May be replaced: the driver answers the method found here.
    pub method: &'a mut String,
    pub params: &'a mut Value,
    /// One call of a `batch`.
    pub in_batch: bool,
    /// The first request of the connection.
    pub first: bool,
}

/// What [`Layer::before`] decides of a request.
#[derive(Debug)]
pub enum Before {
    /// The driver answers it.
    Pass,
    /// Answered so, without the driver; still passed to [`Layer::after`].
    Answer(Result<Value, RpcError>),
    /// Answered later by [`Lx::answer`]. In a batch: `bad-request`.
    Hold,
}

/// The path of an event to a connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// A topic it subscribed to.
    Topic,
    /// `subscribe {snapshot}`, after the answer.
    Snapshot,
    /// What it missed while its app was paused.
    Resume,
    /// To it alone: its keys, its widget, a move.
    Direct,
}

/// What a connection is told of an event.
#[derive(Clone, Debug, PartialEq)]
pub enum Ear {
    Whole,
    /// This data in place of the event's.
    Cut(Value),
    Deaf,
}

/// What a listener is told of a report of the mouse on a sprite.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    /// The event's data; `None`: not told.
    pub told: Option<Value>,
    /// Taken from the program.
    pub takes: bool,
}

/// A change in the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppChange {
    /// Its info changed: started, a connection, a state.
    Changed,
    /// Left the table.
    Gone,
}

/// A policy above the driver. Every hook has a default that changes
/// nothing.
pub trait Layer {
    /// Told in `hello.layer`.
    fn name(&self) -> &'static str;
    /// The methods it answers itself.
    fn methods(&self) -> &'static [&'static str] {
        &[]
    }

    /// Once, before the first connection.
    fn on_start(&mut self, _lx: &mut Lx) {}
    /// The `hello` of a new connection, before it is written. Nothing
    /// else reaches the connection yet: what is sent to it is lost.
    fn on_hello(&mut self, _conn: ConnId, _peer: Peer, _hello: &mut Value, _lx: &mut Lx) {}
    fn on_disconnect(&mut self, _conn: ConnId, _lx: &mut Lx) {}

    /// A request, before the driver answers it.
    fn before(&mut self, _req: &mut Req, _lx: &mut Lx) -> Before {
        Before::Pass
    }
    /// Its answer, before it is written; also when a pending answer
    /// completes. Not called for [`Lx::answer`].
    fn after(
        &mut self,
        _conn: ConnId,
        _id: ReqId,
        _method: &str,
        _answer: &mut Result<Value, RpcError>,
        _lx: &mut Lx,
    ) {
    }

    /// Pure. False: this topic of this connection wakes nothing.
    fn hears(&self, _conn: ConnId, _topic: &str) -> bool {
        true
    }
    /// Every event to a connection, whatever its path. `Whole`: told as
    /// without a layer.
    fn on_event(&mut self, _conn: ConnId, _topic: &str, _data: &Value, _how: How, _lx: &Lx) -> Ear {
        Ear::Whole
    }
    /// `mouse` or `hover` on a sprite; `hit` has `owner`, `widget`,
    /// `layer`. `None`: the driver's rule.
    fn on_hit(&mut self, _conn: ConnId, _topic: &str, _hit: &Value, _lx: &Lx) -> Option<Hit> {
        None
    }
    /// A report of the host mouse. True: taken from the program.
    fn on_pointer(&mut self, _report: mouse::Report, _lx: &mut Lx) -> bool {
        false
    }
    /// The data of each `frames` event, heard or not.
    fn on_frames(&mut self, _frames: &Value, _lx: &mut Lx) {}
    fn on_app(&mut self, _app: u64, _change: AppChange, _lx: &mut Lx) {}
    fn on_resize(&mut self, _cols: u16, _rows: u16, _lx: &mut Lx) {}

    /// A descriptor polled by the loop: readable calls [`Layer::on_wake`].
    fn wake_fd(&self) -> Option<BorrowedFd<'_>> {
        None
    }
    /// A deadline on the clock of [`Lx::now`].
    fn next_wake(&self) -> Option<Duration> {
        None
    }
    fn on_wake(&mut self, _lx: &mut Lx) {}
}
