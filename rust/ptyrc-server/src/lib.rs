// SPDX-License-Identifier: GPL-3.0-or-later
//! The driver: owns the pty of the wrapped app, sits between it and the
//! host terminal, serves the protocol. See `plan/design.md`.
//!
//! The driver is transparent plumbing. What is drawn and what the protocol
//! methods answer is the `Engine`'s business.

mod apps;
pub mod confetti;
mod conn;
pub mod driver;
pub mod engine;
mod files;
pub mod focus;
mod grab;
mod grants;
pub use grab::{key_len, name as key_name, named_keys};
#[cfg(test)]
mod glyph_tests;
mod hands;
mod hints;
pub mod host;
pub mod hostcolors;
mod hostio;
mod hotkey;
pub mod keys;
pub mod layer;
mod lower;
pub mod mouse;
mod paging;
mod permissions;
pub mod player;
mod popup;
pub mod pty;
pub mod record;
mod rpc;
pub mod screen;
#[cfg(test)]
mod screen_tests;
pub mod start;
mod storage;
mod store;
pub mod veil;
use ptyrc_core::zone;

pub use driver::{Config, Exit, replay, run};
pub use engine::{ConnId, Ctx, Engine, Owned, PassThrough, Reply, SessionInfo, Token};
pub use layer::{AppChange, Before, Ear, Hit, How, Layer, Lx, Peer, Req, ReqId};
pub use player::Replay;
pub use record::Tape;
pub use screen::ScreenEngine;
pub use start::{RunError, RunErrorKind};
