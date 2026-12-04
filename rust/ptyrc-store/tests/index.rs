// SPDX-License-Identifier: GPL-3.0-or-later
//! The colours of permissions; `index.json` written and read back.

use ptyrc_store::Tier;
use ptyrc_store::index::{Index, IndexApp, IndexPermission, IndexVersion};
use ptyrc_store::manifest::{COLOURS, Colour, PERMISSIONS, colour};

#[test]
fn colours() {
    let names: Vec<&str> = COLOURS.iter().map(|(n, _)| *n).collect();
    assert_eq!(names, PERMISSIONS);
    assert_eq!(colour("text"), Colour::Red);
    assert_eq!(colour("front"), Colour::Amber);
    assert_eq!(colour("keys-arrows"), Colour::Amber);
    assert_eq!(colour("shape"), Colour::Plain);
    assert_eq!(colour("no-such"), Colour::Red);
}

#[test]
fn index_read_back() {
    let c1 = "1".repeat(40);
    let ix = Index {
        format: 1,
        apps: vec![IndexApp {
            origin: "example.org/a/sand".into(),
            url: "https://example.org/a/sand".into(),
            manifest: "ptyrc-app.toml".into(),
            yanked: false,
            id: Some("sand-garden".into()),
            summary: Some("Sand".into()),
            version: Some("0.3.0".into()),
            license: Some("MIT".into()),
            surface: Some("widget".into()),
            tape: None,
            commit: Some(c1.clone()),
            tier: Some(Tier::Approved),
            permissions: vec![IndexPermission {
                name: "shape".into(),
                why: "draws".into(),
                colour: Colour::Plain,
                words: Vec::new(),
            }],
            versions: vec![IndexVersion {
                commit: c1,
                tier: Tier::Approved,
                by: None,
                date: None,
                yanked: false,
                version: Some("0.3.0".into()),
                error: None,
                entry: None,
                wasm: None,
                size: None,
            }],
            kind: Some("git".into()),
            description: None,
        }],
    };
    assert_eq!(Index::parse(&ix.to_json()).unwrap(), ix);
    assert_eq!(
        ix.get("example.org/a/sand").unwrap().id.as_deref(),
        Some("sand-garden")
    );
    assert!(ix.get("example.org/a/none").is_none());
    assert!(Index::parse("{\"format\":2,\"apps\":[]}").is_err());
}
