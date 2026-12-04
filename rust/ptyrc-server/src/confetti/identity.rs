// SPDX-License-Identifier: GPL-3.0-or-later
//! Who a connection is: `auth` binds it to the app whose token it
//! presents. A connection never bound is the user's.

use crate::engine::ConnId;
use crate::layer::{Lx, Req};
use ptyrc_proto::{ErrorCode, RpcError};
use ptyrc_rules::grants::Grants;
use serde_json::{Value, json};
use std::collections::HashMap;

/// Who an app is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Identity {
    /// A shipped app, or any program the driver started: `native/NAME`.
    Native(String),
    /// A store app: its origin, `host/owner/repo[#path]`.
    Store(String),
}

impl Identity {
    /// The key of `permissions.toml`.
    pub fn key(&self) -> String {
        match self {
            Identity::Native(name) => format!("native/{name}"),
            Identity::Store(origin) => origin.clone(),
        }
    }
}

/// A connection bound by `auth`.
struct Bound {
    app: u64,
    /// Its grants as last read, for `hears`; `None`: the app left.
    held: Option<Grants>,
}

/// The connections bound by `auth`.
#[derive(Default)]
pub(super) struct Who {
    bound: HashMap<ConnId, Bound>,
}

impl Who {
    /// The app `conn` is bound to. `None`: the user's.
    pub fn app(&self, conn: ConnId) -> Option<u64> {
        self.bound.get(&conn).map(|b| b.app)
    }

    /// What `conn` holds, as last read. `None`: the user's;
    /// `Some(None)`: its app left the table.
    pub fn held(&self, conn: ConnId) -> Option<Option<&Grants>> {
        self.bound.get(&conn).map(|b| b.held.as_ref())
    }

    /// `auth`: the first request of a connection, not in a batch.
    pub fn auth(&mut self, req: &Req, lx: &mut Lx) -> Result<Value, RpcError> {
        if req.in_batch || !req.first {
            return Err(RpcError::new(
                ErrorCode::BadRequest,
                "auth: the first request of a connection, or none",
            ));
        }
        let token = (req.params.get("token").and_then(Value::as_str))
            .ok_or_else(|| RpcError::bad_params("token: a string"))?;
        let found = lx.auth(req.conn, token).and_then(|app| {
            let (who, held) = lx.identity(app)?;
            Some((app, who.key(), held.clone()))
        });
        let Some((app, key, held)) = found else {
            // Answered, then closed.
            lx.close(req.conn);
            return Err(
                RpcError::new(ErrorCode::Denied, "auth: token not known").with_hint(
                    "a token is of one app the driver started or enrolled, for its own \
                     connections ($PTYRC_TOKEN, with $PTYRC_SOCKET); without one a connection \
                     is the user's",
                ),
            );
        };
        let held = Some(held);
        self.bound.insert(req.conn, Bound { app, held });
        lx.refresh();
        Ok(json!({"app": app, "identity": key}))
    }

    /// Read again what the connections of `app` hold. True: one is
    /// bound to it.
    pub fn reread(&mut self, app: u64, lx: &Lx) -> bool {
        let mut any = false;
        for bound in self.bound.values_mut().filter(|b| b.app == app) {
            bound.held = lx.identity(app).map(|(_, held)| held.clone());
            any = true;
        }
        any
    }

    pub fn forget(&mut self, conn: ConnId) {
        self.bound.remove(&conn);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identities_are_keys() {
        assert_eq!(Identity::Native("cat".into()).key(), "native/cat");
        assert_eq!(
            Identity::Store("example.org/a/b".into()).key(),
            "example.org/a/b"
        );
    }
}
