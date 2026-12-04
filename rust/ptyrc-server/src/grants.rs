// SPDX-License-Identifier: GPL-3.0-or-later
//! What an app holds, for the parts of the app system still in the
//! driver; where a store app draws. The table and the check are
//! `ptyrc_rules::grants`; who asks and the check of a request are the
//! layer's (`confetti`).

pub(crate) use crate::confetti::check::denied;
pub(crate) use crate::confetti::identity::Identity;
#[cfg(test)]
pub(crate) use ptyrc_rules::grants::METHODS;
pub(crate) use ptyrc_rules::grants::{Degree, Grants, Hand, Permission, Verdict, Why, ladder};
use serde_json::Value;

/// Where a store app draws: `surface` of its manifest, with the frame
/// it was started on or moved to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Surface {
    /// Its widgets alone, placed on that frame: a bare sprite is shown
    /// nowhere.
    Widget(u32),
    /// Clipped to that frame.
    Frame(u32),
    /// Anywhere with `screen-wide`; else as `Frame`.
    Screen(u32),
}

impl Surface {
    /// Of the manifest, on `frame`.
    pub fn of(surface: ptyrc_store::manifest::Surface, frame: u32) -> Surface {
        use ptyrc_store::manifest::Surface as Of;
        match surface {
            Of::Widget => Surface::Widget(frame),
            Of::Frame => Surface::Frame(frame),
            Of::Screen => Surface::Screen(frame),
        }
    }

    /// Moved to `frame` (`app.move`).
    pub fn moved(self, frame: u32) -> Surface {
        match self {
            Surface::Widget(_) => Surface::Widget(frame),
            Surface::Frame(_) => Surface::Frame(frame),
            Surface::Screen(_) => Surface::Screen(frame),
        }
    }
}

/// The check of a request, for the parts that cut what they answer.
pub(crate) fn check(_who: &Identity, grants: &Grants, method: &str, params: &Value) -> Verdict {
    ptyrc_rules::grants::check(grants, method, params)
}
