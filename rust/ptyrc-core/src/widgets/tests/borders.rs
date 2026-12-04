// SPDX-License-Identifier: GPL-3.0-or-later
//! Borders, content, declarations.

use super::*;

// Borders.

#[test]
fn border_title_cut_and_absent() {
    let plain = BorderSpec::default();
    let c = compose(&plain, "clock", Some(&Content::rows(&["12:00"])), 9, 1);
    // Bottom right by default.
    assert_eq!(text_of(&c), ["┌─────────┐", "│12:00    │", "└── clock ┘"]);
    // Cut: room is 9 - 2 = 7 cells.
    let c = compose(&plain, "a long title", None, 9, 1);
    assert_eq!(text_of(&c)[2], "└ a long… ┘");
    // Under 3 cells of room: no title.
    let c = compose(&plain, "clock", None, 4, 1);
    assert_eq!(text_of(&c)[2], "└────┘");
    let c = compose(&plain, "clock", None, 5, 1);
    assert_eq!(text_of(&c)[2], "└ cl… ┘");
    // Empty title: none.
    let c = compose(&plain, "", None, 6, 1);
    assert_eq!(text_of(&c)[2], "└──────┘");
    // Aligned left and centred.
    let mut other = plain.clone();
    other.title.align = Align::Left;
    assert_eq!(
        text_of(&compose(&other, "ab", None, 10, 1))[2],
        "└ ab ──────┘"
    );
    other.title.align = Align::Center;
    assert_eq!(
        text_of(&compose(&other, "ab", None, 10, 1))[2],
        "└─── ab ───┘"
    );
    // On the top edge.
    other.title.side = Side::Top;
    assert_eq!(
        text_of(&compose(&other, "ab", None, 10, 1)),
        ["┌─── ab ───┐", "│          │", "└──────────┘"]
    );
    let top: BorderPatch =
        serde_json::from_str(r#"{"title": {"side": "top", "align": "left"}}"#).unwrap();
    assert_eq!(
        text_of(&compose(&top.apply(&plain), "ab", None, 10, 1))[0],
        "┌ ab ──────┐"
    );
}

#[test]
fn border_patterns_style_and_none() {
    let mut b = BorderSpec::lines("╔╗╚╝", "═╤", "║╟");
    b.bottom = "═╧".into();
    b.right = "║╢".into();
    let c = compose(&b, "", None, 5, 3);
    assert_eq!(
        text_of(&c),
        ["╔═╤═╤═╗", "║     ║", "╟     ╢", "║     ║", "╚═╧═╧═╝"]
    );
    // The title keeps the phase of the pattern around it.
    let c = compose(&b, "x", None, 8, 1);
    assert_eq!(text_of(&c)[2], "╚═╧═╧═ x ╝");
    b.title.align = Align::Left;
    let c = compose(&b, "x", None, 8, 1);
    assert_eq!(text_of(&c)[2], "╚ x ╧═╧═╧╝");
    // Dim border, opaque inside: every cell has a background.
    let c = compose(
        &BorderSpec::default(),
        "t",
        Some(&Content::rows(&["hi"])),
        4,
        1,
    );
    let cells = c.cells.as_ref().unwrap();
    assert!(cells[0][0].style.dim);
    assert!(c.opaque);
    assert!(cells.iter().flatten().all(|r| r.style.bg.is_some()));
    // `none`: the outer size is the inner one, no title.
    let c = compose(
        &BorderSpec::none(),
        "clock",
        Some(&Content::rows(&["abcdef", "x"])),
        4,
        2,
    );
    assert_eq!(text_of(&c), ["abcd", "x   "]);
}

#[test]
fn content_clipped_padded_and_styled() {
    let content = Content {
        cells: Some(vec![
            vec![
                Run {
                    t: "ab".into(),
                    style: StyleSpec::fg(ptyrc_vt::Color::Indexed(1)),
                },
                Run {
                    t: "c日".into(),
                    style: StyleSpec::default(),
                },
            ],
            vec![],
            vec![Run {
                t: "beyond".into(),
                style: StyleSpec::default(),
            }],
        ]),
        ..Content::default()
    };
    // A wide glyph that does not fit is a blank; rows past the size go.
    let c = compose(&BorderSpec::none(), "", Some(&content), 4, 2);
    assert_eq!(text_of(&c), ["abc ", "    "]);
    let row = &c.cells.as_ref().unwrap()[0];
    assert_eq!(row[0].t, "ab");
    assert_eq!(
        row[0].style.fg,
        Some(crate::scene::ColorSpec(ptyrc_vt::Color::Indexed(1)))
    );
    let c = compose(&BorderSpec::none(), "", Some(&content), 5, 1);
    assert_eq!(text_of(&c), ["abc日"]);
}

#[test]
fn presets_are_single_cell_glyphs() {
    let w = Widgets::new(WidgetConfig::default());
    assert_eq!(
        w.borders(),
        [
            "plain", "round", "heavy", "double", "ascii", "alert", "none"
        ]
    );
    for (name, spec) in presets() {
        spec.check().unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    let wide = BorderPatch {
        top: Some("日".into()),
        ..BorderPatch::default()
    };
    assert!(wide.apply(&BorderSpec::default()).check().is_err());
    let partial = BorderPatch {
        base: Some("none".into()),
        top: Some("-".into()),
        ..BorderPatch::default()
    };
    assert!(partial.apply(&BorderSpec::none()).check().is_err());
}

// Declarations.

#[test]
fn declare_checks_and_replaces() {
    let mut w = Widgets::new(WidgetConfig::default());
    let v = |tag: &str, size: [u16; 2], name: Option<&str>| VariantDecl {
        tag: tag.into(),
        name: name.map(String::from),
        size,
        content: None,
    };
    let decl = |widgets| Declare {
        widgets,
        border: None,
    };
    let err = |r: Result<Vec<String>, WidgetError>| match r {
        Err(WidgetError::BadParams(m)) => m,
        other => panic!("{other:?}"),
    };
    assert!(err(w.declare(1, decl(vec![v("a", [0, 1], None)]))).contains("from 1x1 to 200x60"));
    assert!(err(w.declare(1, decl(vec![v("a", [201, 1], None)]))).contains("200x60"));
    assert!(
        err(w.declare(1, decl(vec![v("a", [3, 1], None), v("a", [3, 1], None)])))
            .contains("declared twice")
    );
    assert!(err(w.declare(1, decl(vec![v("", [3, 1], None)]))).contains("tag"));
    let many = (0..17).map(|i| v("a", [i + 1, 1], None)).collect();
    assert!(err(w.declare(1, decl(many))).contains("16 at most"));
    let bad_border = Declare {
        widgets: vec![],
        border: Some(Border::Name("paintng".into())),
    };
    assert!(err(w.declare(1, bad_border)).contains("no such border: paintng"));
    // Nothing was applied.
    assert!(w.tags_of(1).is_empty());

    let tags = w
        .declare(
            1,
            decl(vec![
                v("clock", [5, 1], None),
                v("clock", [8, 3], Some("big")),
            ]),
        )
        .unwrap();
    assert_eq!(tags, ["clock"]);
    let tags = w.declare(1, decl(vec![v("disk", [10, 2], None)])).unwrap();
    assert_eq!(tags, ["clock", "disk"]);
    let id = w.show(1, Show::new("clock")).unwrap();
    assert_eq!(w.variants_named(id), ["5x1", "big"]);
    w.declare(1, decl(vec![v("clock", [4, 1], None)])).unwrap();
    assert_eq!(w.variants_named(id), ["4x1"]);
    let many: Vec<VariantDecl> = (0..63).map(|i| v(&format!("t{i}"), [1, 1], None)).collect();
    assert!(err(w.declare(1, decl(many))).contains("64 a connection"));
    // Tags are per connection.
    assert!(matches!(
        w.show(2, Show::new("clock")),
        Err(WidgetError::BadParams(m)) if m == "no such tag: clock"
    ));
}

#[test]
fn null_members_are_absent() {
    let show: Show = serde_json::from_value(serde_json::json!({
        "tag": "t", "frame": null, "prefer": null, "fill": null, "title": null,
        "border": null, "layer": null,
    }))
    .unwrap();
    assert_eq!(show, Show::new("t"));
    let decl: Declare =
        serde_json::from_value(serde_json::json!({"widgets": null, "border": null})).unwrap();
    assert_eq!(decl, Declare::default());
    let set: Set = serde_json::from_value(
        serde_json::json!({"id": 1, "variant": null, "content": null, "title": "x"}),
    )
    .unwrap();
    assert_eq!(set.title.as_deref(), Some("x"));
    assert!(serde_json::from_value::<Show>(serde_json::json!({"tag": "t", "rows": []})).is_err());
}

#[test]
fn show_and_set_errors() {
    let mut rig = Rig::new(40, 10);
    rig.declare(1, "clock", &[[5, 1]]);
    let mut show = Show::new("clock");
    show.fill = 0.05;
    assert!(matches!(
        rig.w.show(1, show),
        Err(WidgetError::BadParams(_))
    ));
    let mut show = Show::new("clock");
    show.frame = FrameSel::Name("activ".into());
    assert_eq!(
        rig.w.show(1, show),
        Err(WidgetError::NoFrame("activ".into()))
    );
    let mut show = Show::new("clock");
    show.border = Some(Border::Object(Box::new(BorderPatch {
        corners: Some("++".into()),
        ..BorderPatch::default()
    })));
    assert!(
        matches!(rig.w.show(1, show), Err(WidgetError::BadParams(m)) if m.contains("four glyphs"))
    );

    // A screen full of text: hidden.
    for y in 0..10 {
        rig.write(0, y, &"x".repeat(40));
    }
    let id = rig.show(1, Show::new("clock"));
    assert_eq!(rig.info(id).state, WidgetState::Hidden);
    let set = |content: Option<Content>, variant: Option<&str>, title: Option<&str>| Set {
        id,
        variant: variant.map(String::from),
        content,
        title: title.map(String::from),
    };
    assert!(matches!(
        rig.w.set(1, set(Some(Content::rows(&["x"])), None, None)),
        Err(WidgetError::NotUsable(_))
    ));
    assert!(matches!(
        rig.w.set(1, set(None, None, None)),
        Err(WidgetError::BadParams(_))
    ));
    assert!(matches!(
        rig.w.set(1, set(Some(Content::rows(&["x"])), Some("6x1"), None)),
        Err(WidgetError::BadParams(m)) if m == "no such variant: 6x1"
    ));
    rig.w
        .set(1, set(Some(Content::rows(&["x"])), Some("5x1"), None))
        .unwrap();
    rig.w.set(1, set(None, None, Some("time"))).unwrap();
    assert_eq!(
        rig.w.set(2, set(None, None, Some("t"))),
        Err(WidgetError::NoWidget(id))
    );
    let mut wrong = set(None, None, Some("t"));
    wrong.id = 99;
    assert_eq!(rig.w.set(1, wrong), Err(WidgetError::NoWidget(99)));
    assert_eq!(WidgetError::NoWidget(99).code(), "no-sprite");
    rig.tick();
    assert_eq!(rig.info(id).title, "time");
}
