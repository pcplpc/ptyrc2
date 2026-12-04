// SPDX-License-Identifier: GPL-3.0-or-later
//! `index.json`: what a registry lists, with what each listed version's
//! manifest says; written by [`crate::sync`] from the server's index,
//! read by `store search` and `show` to go fast. Never trusted: an
//! install reads the manifest itself.

use serde::{Deserialize, Serialize};

use crate::error::{Error, ErrorKind, Result};
use crate::manifest::Colour;
use crate::registry::{Registry, Tier};

/// The format written.
pub const FORMAT: u32 = 1;
/// The file's name, at the registry's root.
pub const INDEX: &str = "index.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Index {
    pub format: u32,
    pub apps: Vec<IndexApp>,
}

/// One pointer file. The fields of the manifest are those of the version
/// the client would pick (`choose`); `None` when there is none, or its
/// manifest could not be read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IndexApp {
    /// The identity: `host/owner/repo[#path]`.
    pub origin: String,
    pub url: String,
    pub manifest: String,
    #[serde(default)]
    pub yanked: bool,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub surface: Option<String>,
    #[serde(default)]
    pub tape: Option<String>,
    /// The commit the client would pick, and its tier.
    #[serde(default)]
    pub commit: Option<String>,
    #[serde(default)]
    pub tier: Option<Tier>,
    #[serde(default)]
    pub permissions: Vec<IndexPermission>,
    #[serde(default)]
    pub versions: Vec<IndexVersion>,
    /// A registry server's: `tar` or `git`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// A registry server's: what the pusher said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IndexPermission {
    pub name: String,
    pub why: String,
    pub colour: Colour,
    /// `words` only: the words declared.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IndexVersion {
    pub commit: String,
    pub tier: Tier,
    #[serde(default)]
    pub by: Option<String>,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub yanked: bool,
    /// `[app] version` at that commit.
    #[serde(default)]
    pub version: Option<String>,
    /// Why the manifest could not be read.
    #[serde(default)]
    pub error: Option<String>,
    /// A registry server's: `script` or `rust`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
    /// A registry server's: the sha256 of the module it built.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wasm: Option<String>,
    /// A registry server's: the archive's size, bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
}

impl Index {
    pub fn to_json(&self) -> String {
        let mut s = serde_json::to_string_pretty(self).expect("an index serialises");
        s.push('\n');
        s
    }

    /// Parses `index.json`; another `format`: an error.
    pub fn parse(src: &str) -> Result<Index> {
        let ix: Index = serde_json::from_str(src)
            .map_err(|e| Error::new(ErrorKind::Registry, format!("{INDEX}: {e}")))?;
        if ix.format != FORMAT {
            return Err(Error::new(
                ErrorKind::Registry,
                format!("{INDEX}: format {}", ix.format),
            ));
        }
        Ok(ix)
    }

    /// `<dir>/index.json` when present and readable; else none.
    pub fn load(reg: &Registry) -> Option<Index> {
        let src = std::fs::read_to_string(reg.dir.join(INDEX)).ok()?;
        Index::parse(&src).ok()
    }

    pub fn get(&self, origin: &str) -> Option<&IndexApp> {
        self.apps.iter().find(|a| a.origin == origin)
    }
}
