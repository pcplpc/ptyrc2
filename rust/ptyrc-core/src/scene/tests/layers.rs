// SPDX-License-Identifier: GPL-3.0-or-later
//! Layers, alpha, what is listed.

use super::*;

#[test]
fn layer_names_and_defaults() {
    let layer = |v: serde_json::Value| spec(json!({"content": {"rows": ["x"]}, "layer": v})).layer;
    assert_eq!(layer(json!("back")), Some(Layer(-1)));
    assert_eq!(layer(json!("front")), Some(Layer(1)));
    assert_eq!(layer(json!(-7)), Some(Layer(-7)));
    for bad in [json!(0), json!("app"), json!(1.5)] {
        let v = json!({"content": {"rows": ["x"]}, "layer": bad});
        assert!(serde_json::from_value::<SpriteSpec>(v).is_err());
    }
    assert_eq!(
        serde_json::to_value(Layer(3)).unwrap(),
        serde_json::json!(3)
    );

    // Without a layer: behind; a tint in front. The draft names of
    // `blend` still say where.
    let mut scene = Scene::new();
    for (blend, layer) in [
        (json!(null), -1),
        (json!("normal"), -1),
        (json!("tint"), 1),
        (json!("over"), 1),
        (json!("behind"), -1),
    ] {
        let mut v = json!({"content": {"rows": ["x"]}});
        if !blend.is_null() {
            v["blend"] = blend.clone();
        }
        let id = scene.add(1, spec(v), ms(0)).unwrap();
        let info = scene.list().into_iter().find(|s| s.id == id).unwrap();
        assert_eq!(info.layer, layer, "{blend}");
        assert!(matches!(info.blend, Blend::Normal | Blend::Tint));
    }
    // A layer given wins over the draft name.
    let id = scene
        .add(
            1,
            spec(json!({"content": {"rows": ["x"]}, "blend": "over", "layer": -3})),
            ms(0),
        )
        .unwrap();
    assert_eq!(scene.list().iter().find(|s| s.id == id).unwrap().layer, -3);
}

#[test]
fn back_layer_shows_through_cells_without_ink() {
    let mock = Mock::new();
    let panel = Color::Indexed(8);
    let mut grid = Grid::from_lines(20, &["ab  cd      ", "", "", "", "", ""]);
    for x in 0..6 {
        grid.cell_mut(x, 0).style = styled(1, Color::Default);
    }
    // A grey panel: blank cells of another backdrop, one of them with text.
    for x in 6..10 {
        grid.cell_mut(x, 0).style = styled(1, panel);
    }
    grid.put(9, 0, Cell::narrow("p", styled(1, panel)));
    // Inverse video: a backdrop of the app's too.
    grid.cell_mut(10, 0).style = Style {
        attrs: Attrs(Attrs::INVERSE),
        ..styled(5, Color::Default)
    };

    let mut scene = Scene::new();
    scene
        .add(
            1,
            spec(json!({"content": {"rows": ["############"], "style": {"fg": "green"}}})),
            ms(0),
        )
        .unwrap();
    let out = render(&mut scene, &mock, &grid, 0);
    assert_eq!(out.text()[0], "ab##cd###p##");
    // Text of the app: untouched.
    assert_eq!(out.cell(0, 0), grid.cell(0, 0));
    assert_eq!(out.cell(9, 0), grid.cell(9, 0));
    // The glyph takes the backdrop it is seen on.
    assert_eq!(out.cell(2, 0).style, styled(2, Color::Default));
    assert_eq!(out.cell(6, 0).style, styled(2, panel));
    let inv = out.cell(10, 0).style;
    assert!(inv.attrs.contains(Attrs::INVERSE));
    assert_eq!((inv.fg, inv.bg), (Color::Indexed(5), Color::Indexed(2)));
    assert_eq!(out.cell(11, 0).style, styled(2, Color::Default));
}

#[test]
fn back_colour_is_a_sandwich() {
    let mock = Mock::new();
    let panel = Color::Indexed(8);
    let mut grid = Grid::from_lines(20, &["ab  cd  ", "", "", "", "", ""]);
    for x in 0..4 {
        grid.cell_mut(x, 0).style = styled(1, Color::Default);
    }
    for x in 4..8 {
        grid.cell_mut(x, 0).style = styled(1, panel);
    }
    let mut scene = Scene::new();
    scene
        .add(
            1,
            spec(json!({"content": {"rows": ["~~~~~~~~"], "style": {"fg": "cyan", "bg": "blue"}}})),
            ms(0),
        )
        .unwrap();
    let out = render(&mut scene, &mock, &grid, 0);
    assert_eq!(out.text()[0], "ab~~cd~~");
    // The app's glyph keeps its foreground and stands on the sprite's
    // background.
    assert_eq!(out.cell(0, 0).style, styled(1, Color::Indexed(4)));
    assert_eq!(out.cell(2, 0).style, styled(6, Color::Indexed(4)));
    // The panel's colour is the app's: it wins, under text and under the
    // sprite's glyph.
    assert_eq!(out.cell(4, 0).style, styled(1, panel));
    assert_eq!(out.cell(6, 0).style, styled(6, panel));

    // A tint behind the app is a colour of background and nothing else.
    let mut scene = Scene::new();
    scene
        .add(
            1,
            spec(json!({"content": {"rows": ["####"], "style": {"fg": "green", "bg": "yellow", "bold": true}}, "blend": "tint", "layer": "back"})),
            ms(0),
        )
        .unwrap();
    let out = render(&mut scene, &mock, &grid, 0);
    assert_eq!(out.text()[0], "ab  cd");
    assert_eq!(out.cell(0, 0).style, styled(1, Color::Indexed(3)));
    assert_eq!(out.cell(2, 0).style, styled(1, Color::Indexed(3)));
}

#[test]
fn back_layers_stack_and_wide_glyphs_need_room() {
    let mock = Mock::new();
    let grid = Grid::from_lines(20, &["    x     ", "", "", "", "", ""]);
    let mut scene = Scene::new();
    // Far back: a field of colour. Nearer: glyphs without a colour of
    // their own, seen on the field.
    scene
        .add(
            1,
            spec(json!({"content": {"rows": ["          "], "style": {"bg": "blue"}, "opaque": true}, "layer": -2})),
            ms(0),
        )
        .unwrap();
    scene
        .add(
            1,
            spec(json!({"content": {"rows": ["a 世界b"], "style": {"fg": "red"}}})),
            ms(0),
        )
        .unwrap();
    let out = render(&mut scene, &mock, &grid, 0);
    // 界 would cover the app's `x`: it is not drawn, by halves neither.
    assert_eq!(out.row_text(0).trim_end(), "a 世x b");
    assert_eq!((out.cell(2, 0).width, out.cell(3, 0).width), (2, 0));
    for x in 0..10 {
        assert_eq!(out.cell(x, 0).style.bg, Color::Indexed(4), "col {x}");
    }
    assert_eq!(out.cell(0, 0).style.fg, Color::Indexed(1));
    assert_eq!(out.cell(1, 0).text, " ");

    // A nearer wide glyph over the half of a farther one cuts it whole.
    let mut scene = Scene::new();
    scene
        .add(
            1,
            spec(json!({"content": {"rows": ["世界"]}, "layer": -2})),
            ms(0),
        )
        .unwrap();
    scene
        .add(
            1,
            spec(json!({"anchor": {"at": [1, 0]}, "content": {"rows": ["z"]}})),
            ms(0),
        )
        .unwrap();
    let out = render(&mut scene, &mock, &base(), 0);
    assert_eq!(out.row_text(0).trim_end(), " z界");
}

#[test]
fn four_layers() {
    let mock = Mock::new();
    let grid = Grid::from_lines(20, &["", "  the app's text", "", "  more text", "", ""]);
    let mut scene = Scene::new();
    // 1. A static background.
    scene
        .add(
            1,
            spec(json!({
                "content": {"rows": ["....................", "....................",
                                     "....................", "...................."],
                            "style": {"fg": "blue"}},
                "layer": -2,
            })),
            ms(0),
        )
        .unwrap();
    // 2. An animation in front of it.
    scene
        .add(
            1,
            spec(json!({
                "anchor": {"at": [0, 1]},
                "frames": [{"rows": ["<>"], "ms": 100}, {"rows": ["><"], "ms": 100}],
                "loop": true,
                "motion": {"vx": 10.0},
                "layer": "back",
            })),
            ms(0),
        )
        .unwrap();
    // 3. The app. 4. A head-up display in front of all.
    scene
        .add(
            1,
            spec(json!({
                "anchor": {"at": [-1, 1], "space": "view"},
                "content": {"rows": ["[12:00]"], "opaque": true},
                "layer": "front",
            })),
            ms(0),
        )
        .unwrap();
    let rows = show(&mut scene, &mock, &grid, 0);
    assert_eq!(rows[0], "....................");
    assert_eq!(rows[1], "<>the.app's.t[12:00]");
    assert_eq!(rows[2], "....................");
    assert_eq!(rows[3], "..more.text.........");
    // The fish swims behind the words and comes out between them.
    let rows = show(&mut scene, &mock, &grid, 300);
    assert_eq!(rows[1], "..the.app's.t[12:00]");
    let rows = show(&mut scene, &mock, &grid, 400);
    assert_eq!(rows[1], "..the>app's.t[12:00]");
}

#[test]
fn back_layers_never_touch_ink() {
    let mock = Mock::new();
    let mut rng = Rng::new(7);
    let colours = [
        Color::Default,
        Color::Indexed(1),
        Color::Indexed(8),
        Color::Rgb(9, 9, 9),
    ];
    for round in 0..200 {
        let mut grid = base();
        for y in 0..6 {
            for x in 0..20 {
                let mut style = Style {
                    fg: colours[below(&mut rng, 4) as usize],
                    bg: colours[below(&mut rng, 4) as usize],
                    ..Style::default()
                };
                if below(&mut rng, 8) == 0 {
                    style.attrs.insert(Attrs::INVERSE);
                }
                match below(&mut rng, 6) {
                    0 | 1 => {
                        grid.put(x, y, Cell::narrow("t", style));
                    }
                    2 if x < 19 => {
                        grid.put(x, y, Cell::wide("世", style));
                    }
                    // The half of a wide glyph keeps the style of its head.
                    _ if grid.cell(x, y).width == 0 => {}
                    _ => grid.cell_mut(x, y).style = style,
                }
            }
        }
        let mut scene = Scene::new();
        let mut named = Vec::new();
        for _ in 0..4 {
            let rows: Vec<String> = (0..3)
                .map(|_| {
                    (0..8)
                        .map(|_| ["#", " ", "界", "~"][below(&mut rng, 4) as usize])
                        .collect()
                })
                .collect();
            let mut style = json!({});
            if below(&mut rng, 2) == 0 {
                style["fg"] = json!("green");
            }
            if below(&mut rng, 2) == 0 {
                style["bg"] = json!("yellow");
            }
            let mut v = json!({
                "anchor": {"at": [below(&mut rng, 18), below(&mut rng, 5)]},
                "content": {"rows": rows, "style": style, "opaque": below(&mut rng, 2) == 0},
                "layer": -1 - below(&mut rng, 3) as i32,
                "blend": if below(&mut rng, 5) == 0 { "tint" } else { "normal" },
            });
            // A sprite on a panel may replace that backdrop, no other.
            if below(&mut rng, 3) == 0 {
                let panel = [Color::Indexed(1), Color::Indexed(8)][below(&mut rng, 2) as usize];
                v["panel"] = json!(ColorSpec(panel));
                named.push(panel);
            }
            scene.add(1, spec(v), ms(0)).unwrap();
        }
        let out = render(&mut scene, &mock, &grid, 0);
        for y in 0..6 {
            for x in 0..20 {
                let (app, got) = (grid.cell(x, y), out.cell(x, y));
                if app.has_ink() {
                    assert_eq!(
                        (&got.text, got.width, got.style.fg, got.style.attrs),
                        (&app.text, app.width, app.style.fg, app.style.attrs),
                        "round {round} at {x},{y}"
                    );
                }
                // A backdrop the app chose is kept, but the one a sprite
                // names as its panel; inverse cells are kept in any case.
                let inverse = app.style.attrs.contains(Attrs::INVERSE);
                let named = !inverse && named.contains(&app.style.bg);
                if inverse || (app.backdrop() != Color::Default && !named) {
                    assert_eq!(got.backdrop(), app.backdrop(), "round {round} at {x},{y}");
                }
                // Wide pairs stay whole.
                if got.width == 2 {
                    assert_eq!(out.cell(x + 1, y).width, 0, "round {round} at {x},{y}");
                    assert_eq!(
                        out.cell(x + 1, y).style,
                        got.style,
                        "round {round} at {x},{y}"
                    );
                }
            }
        }
    }
}

#[test]
fn layer_patch_reorders() {
    let mock = Mock::new();
    let grid = Grid::from_lines(20, &["ab", "", "", "", "", ""]);
    let mut scene = Scene::new();
    let id = scene
        .add(1, spec(json!({"content": {"rows": ["###"]}})), ms(0))
        .unwrap();
    assert_eq!(show(&mut scene, &mock, &grid, 0)[0], "ab#");
    scene
        .update(
            id,
            serde_json::from_value(json!({"layer": "front"})).unwrap(),
            ms(0),
        )
        .unwrap();
    assert_eq!(show(&mut scene, &mock, &grid, 0)[0], "###");
    assert_eq!(scene.list()[0].layer, 1);
    // Layers order before `z`.
    scene
        .add(
            1,
            spec(json!({"content": {"rows": ["x"]}, "layer": 2, "z": -5})),
            ms(0),
        )
        .unwrap();
    assert_eq!(show(&mut scene, &mock, &grid, 0)[0], "x##");
}

#[test]
fn a_show_waits_to_be_seen() {
    let mut mock = Mock::new();
    mock.pane().usable = false;
    let mut scene = Scene::new();
    scene
        .add(
            1,
            spec(json!({"frame": PANE, "frames": [{"rows": ["1"], "ms": 100}, {"rows": ["2"], "ms": 100}]})),
            ms(0),
        )
        .unwrap();
    // The frame is not usable yet: the clock is held and nothing wakes
    // the scene for the animation.
    assert_eq!(show(&mut scene, &mock, &base(), 150)[1], "");
    assert_eq!(scene.next_wake(), None);
    assert_eq!(show(&mut scene, &mock, &base(), 5000)[1], "");
    assert!(!scene.is_empty());
    mock.pane().usable = true;
    assert_eq!(show(&mut scene, &mock, &base(), 6000)[1].trim(), "1");
    assert_eq!(scene.next_wake(), Some(ms(6100)));
    assert_eq!(show(&mut scene, &mock, &base(), 6100)[1].trim(), "2");
    assert_eq!(show(&mut scene, &mock, &base(), 6200)[1], "");
    assert!(scene.is_empty());
    // Hidden again after it started, the clock runs: `ttl_ms` aside,
    // only the first showing is waited for.
}

#[test]
fn text_anchor_slides_to_stay_whole() {
    let mut mock = Mock::new();
    mock.lines = vec!["top".into(), "".into(), "".into(), "end".into()];
    let mut scene = Scene::new();
    let mut put = |text: &str, side: &str, rows: serde_json::Value| {
        let anchor = json!({"text": text, "side": side});
        scene
            .add(
                1,
                spec(json!({"frame": PANE, "anchor": anchor, "content": {"rows": rows}})),
                ms(0),
            )
            .unwrap()
    };
    // Centred on the first and on the last row of the view: three rows
    // would lose one; they slide inside.
    put("top", "right", json!(["1", "2", "3"]));
    put("end", "right", json!(["a", "b", "c"]));
    // Centred on a word at the left edge: slides right.
    put("top", "below", json!(["vvvvv"]));
    let rows = show(&mut scene, &mock, &base(), 0);
    // Rows 1..=3 and 2..=4 in column 14; the last one drawn wins.
    assert_eq!(
        rows,
        [
            "",
            "              1",
            "          vvvvv",
            "              b",
            "              c",
            ""
        ]
    );
    // The word leaves the view: nothing is dragged along. What is left
    // of its sprites is where a strict anchor puts it, clipped.
    mock.pane().origin = FramePos { x: 0, y: 1 };
    let rows = show(&mut scene, &mock, &base(), 1);
    assert_eq!(rows[1..3], ["          vvvv3", "              a"]);
}

#[test]
fn list_on_tells_what_shows() {
    let mock = Mock::new();
    let mut scene = Scene::new();
    let mut put = |v: serde_json::Value| scene.add(1, spec(v), ms(0)).unwrap();
    let back = put(json!({"anchor": {"at": [0, 0]}, "content": {"rows": ["abcd"]}}));
    let front =
        put(json!({"anchor": {"at": [0, 0]}, "layer": "front", "content": {"rows": ["abcd"]}}));
    let out = put(
        json!({"frame": PANE, "anchor": {"at": [0, 9], "space": "frame"}, "content": {"rows": ["x"]}}),
    );
    let mut base = base();
    base.put_ascii(0, 0, b"T", Style::default());
    scene.tick(ms(0), &mock);
    let of = |id| {
        let list = scene.list_on(&base, &mock);
        list.into_iter().find(|s| s.id == id).unwrap()
    };
    // One glyph of four under ink.
    assert!(of(back).visible);
    assert_eq!(of(back).covered, 0.25);
    assert!(of(front).visible);
    assert_eq!(of(front).covered, 0.0);
    // Below the view: a screen position, nothing shown.
    assert_eq!(of(out).screen, Some([10, 10]));
    assert!(!of(out).visible);
    scene.remove(front);
    assert_eq!(scene.compose(&base, &mock).text()[0], "Tbcd");
}

#[test]
fn forgotten_rows_and_frames_take_their_sprites() {
    let mock = Mock::new();
    let mut scene = Scene::new();
    let mut put = |frame: FrameId, y: i64| {
        let anchor = json!({"at": [0, y], "space": "frame"});
        scene
            .add(
                1,
                spec(json!({"frame": frame, "anchor": anchor, "content": {"rows": ["x"]}})),
                ms(0),
            )
            .unwrap()
    };
    let (here, far, other) = (put(PANE, 2), put(PANE, 100_005), put(RAW, 100_005));
    let hud = scene
        .add(
            1,
            spec(json!({"frame": PANE, "content": {"rows": ["h"]}})),
            ms(0),
        )
        .unwrap();
    scene.tick(ms(0), &mock);
    scene.take_dirty();
    // An island of the pane is forgotten: only what is fixed on its rows.
    assert_eq!(scene.forget_rows(PANE, 99_800, 100_220), vec![far]);
    assert!(scene.take_dirty());
    assert!(scene.forget_rows(PANE, 99_800, 100_220).is_empty());
    let ids = |scene: &Scene| scene.list().iter().map(|s| s.id).collect::<Vec<_>>();
    assert_eq!(ids(&scene), vec![here, other, hud]);
    // The frame itself: everything on it.
    assert_eq!(scene.drop_frame(PANE), vec![here, hud]);
    assert_eq!(ids(&scene), vec![other]);
}

#[test]
fn named_layers_are_ordered() {
    let order: Vec<i32> = ["wallpaper", "back", "front", "hud"]
        .iter()
        .map(|n| n.parse::<Layer>().unwrap().0)
        .collect();
    assert_eq!(order, vec![-100, -1, 1, 100]);
    assert!(order.is_sorted());
    assert_eq!(
        serde_json::from_value::<Layer>(json!("hud")).unwrap(),
        Layer::HUD
    );
    assert!("app".parse::<Layer>().unwrap_err().contains("the app's"));
    assert!(
        "sky"
            .parse::<Layer>()
            .unwrap_err()
            .contains("wallpaper, back, front, hud")
    );

    // A wallpaper is behind a back sprite added before it; a hud in
    // front of a front sprite added after it.
    let mock = Mock::new();
    let mut scene = Scene::new();
    for (layer, text) in [
        ("hud", "H"),
        ("front", "f"),
        ("back", "b"),
        ("wallpaper", "w"),
    ] {
        scene
            .add(
                1,
                spec(json!({"content": {"rows": [text]}, "layer": layer})),
                ms(0),
            )
            .unwrap();
    }
    assert_eq!(show(&mut scene, &mock, &base(), 0)[0], "H");
    let layers: Vec<i32> = scene.list().iter().map(|s| s.layer).collect();
    assert_eq!(layers, vec![-100, -1, 1, 100]);
}

#[test]
fn alpha_is_checked_and_listed() {
    let mut scene = Scene::new();
    for bad in [json!(-0.1), json!(1.5)] {
        let err = scene
            .add(
                1,
                spec(json!({"content": {"rows": ["x"]}, "alpha": bad})),
                ms(0),
            )
            .unwrap_err();
        assert_eq!(err.code(), "bad-params");
    }
    let id = scene
        .add(
            1,
            spec(json!({"content": {"rows": ["x"]}, "alpha": 0.25})),
            ms(0),
        )
        .unwrap();
    let plain = scene
        .add(1, spec(json!({"content": {"rows": ["x"]}})), ms(0))
        .unwrap();
    let alpha = |scene: &Scene, id| scene.list().iter().find(|s| s.id == id).unwrap().alpha;
    assert_eq!(alpha(&scene, id), 0.25);
    assert_eq!(alpha(&scene, plain), 1.0);
    let patch = |v| serde_json::from_value::<SpritePatch>(v).unwrap();
    assert!(scene.update(id, patch(json!({"alpha": 2})), ms(0)).is_err());
    assert_eq!(alpha(&scene, id), 0.25);
    scene.update(id, patch(json!({"alpha": 1})), ms(0)).unwrap();
    assert_eq!(alpha(&scene, id), 1.0);
    // The host colours repaint.
    scene.take_dirty();
    scene.set_host_colors(scene.host_colors());
    assert!(!scene.take_dirty());
    scene.set_host_colors(host());
    assert!(scene.take_dirty());
}

#[test]
fn back_alpha_mixes_with_the_backdrop() {
    let mock = Mock::new();
    let panel = rgb(100, 100, 100);
    let inverse = Style {
        attrs: Attrs(Attrs::INVERSE),
        ..Style::default()
    };
    let mut grid = Grid::from_lines(20, &["ab    z ", "", "", "", "", ""]);
    for x in 4..6 {
        grid.cell_mut(x, 0).style.bg = panel;
    }
    grid.cell_mut(6, 0).style = inverse;
    let mut scene = Scene::new();
    scene.set_host_colors(host());
    scene
        .add(
            1,
            spec(json!({"content": {"rows": ["       *"], "style": {"fg": "#ffffff", "bg": "#ff0000"}, "opaque": true}, "alpha": 0.5})),
            ms(0),
        )
        .unwrap();
    scene.tick(ms(0), &mock);
    let out = scene.compose(&grid, &mock);
    assert_eq!(out.text()[0], "ab    z*");
    // Under text and on an empty cell: half red on the host's default.
    let on_host = rgb(138, 10, 20);
    assert_eq!(out.cell(0, 0).style.bg, on_host);
    assert_eq!(out.cell(0, 0).style.fg, Color::Default);
    assert_eq!(out.cell(2, 0).style.bg, on_host);
    // On a panel of the app: half red on the panel.
    assert_eq!(out.cell(4, 0).style.bg, rgb(178, 50, 50));
    // Inverse video stays the app's.
    assert_eq!(out.cell(6, 0).style, inverse);
    // The glyph fades into what it stands on.
    assert_eq!(out.cell(7, 0).style.fg, rgb(197, 133, 138));
    assert_eq!(out.cell(7, 0).style.bg, on_host);

    // Two glazes stack; an opaque colour behind is their ground on open
    // cells and stays hidden under a panel.
    let mut scene = Scene::new();
    scene.set_host_colors(host());
    for (layer, bg, alpha) in [
        (-3, "#0000ff", json!(null)),
        (-2, "#ff0000", json!(0.5)),
        (-1, "#00ff00", json!(0.5)),
    ] {
        let mut v = json!({"content": {"rows": ["      "], "style": {"bg": bg}, "opaque": true}, "layer": layer});
        if !alpha.is_null() {
            v["alpha"] = alpha;
        }
        scene.add(1, spec(v), ms(0)).unwrap();
    }
    scene.tick(ms(0), &mock);
    let out = scene.compose(&grid, &mock);
    assert_eq!(out.cell(2, 0).style.bg, rgb(64, 128, 64));
    assert_eq!(out.cell(4, 0).style.bg, rgb(89, 153, 25));

    // A palette colour goes through the xterm table; a tint behind is a
    // glaze too.
    let mut scene = Scene::new();
    scene.set_host_colors(host());
    scene
        .add(
            1,
            spec(json!({"content": {"rows": ["##"], "style": {"bg": 196}}, "blend": "tint", "layer": "back", "alpha": 0.5})),
            ms(0),
        )
        .unwrap();
    scene.tick(ms(0), &mock);
    let out = scene.compose(&grid, &mock);
    assert_eq!(out.text()[0], "ab    z");
    assert_eq!(out.cell(1, 0).style.bg, on_host);
}

#[test]
fn front_alpha_is_glass_fade_and_tint() {
    let mock = Mock::new();
    let mut grid = Grid::from_lines(20, &["abcd", "", "", "", "", ""]);
    grid.cell_mut(1, 0).style = Style {
        fg: Color::Indexed(1),
        bg: Color::Indexed(4),
        attrs: Attrs(Attrs::INVERSE),
        ..Style::default()
    };
    let mut scene = Scene::new();
    scene.set_host_colors(host());
    // Glass: blanks with a colour, over the text.
    let glass = scene
        .add(
            1,
            spec(json!({"content": {"rows": ["  "], "style": {"bg": "#ffffff"}, "opaque": true}, "layer": "front", "alpha": 0.5})),
            ms(0),
        )
        .unwrap();
    scene.tick(ms(0), &mock);
    let out = scene.compose(&grid, &mock);
    assert_eq!(out.text()[0], "abcd");
    assert_eq!(out.cell(0, 0).style.bg, rgb(138, 138, 148));
    assert_eq!(out.cell(0, 0).style.fg, rgb(228, 228, 228));
    // An inverse cell: its colours as shown, then mixed; not inverse.
    let b = out.cell(1, 0).style;
    assert!(!b.attrs.contains(Attrs::INVERSE));
    assert_eq!(b.bg, rgb(230, 128, 128));
    assert_eq!(b.fg, rgb(128, 128, 247));
    assert_eq!(out.cell(2, 0).style, Style::default());
    scene.remove(glass);

    // A glyph replaces the text; its colour fades into the ground, and a
    // colour it does not set stays as the app wrote it.
    let id = scene
        .add(
            1,
            spec(json!({"content": {"rows": ["X"], "style": {"fg": "#ffffff"}}, "layer": "front", "alpha": 0.25})),
            ms(0),
        )
        .unwrap();
    scene.tick(ms(0), &mock);
    let out = scene.compose(&grid, &mock);
    assert_eq!(out.text()[0], "Xbcd");
    assert_eq!(out.cell(0, 0).style.fg, rgb(79, 79, 94));
    assert_eq!(out.cell(0, 0).style.bg, Color::Default);
    scene.remove(id);

    // A tint: each colour mixed with the one it replaces.
    scene
        .add(
            1,
            spec(json!({"content": {"rows": ["#"], "style": {"fg": "#000000", "bold": true}}, "blend": "tint", "alpha": 0.5})),
            ms(0),
        )
        .unwrap();
    scene.tick(ms(0), &mock);
    let out = scene.compose(&grid, &mock);
    assert_eq!(out.text()[0], "abcd");
    let a = out.cell(0, 0).style;
    assert_eq!(a.fg, rgb(100, 100, 100));
    assert_eq!(a.bg, Color::Default);
    assert!(a.attrs.contains(Attrs::BOLD));
}

#[test]
fn alpha_one_changes_nothing() {
    let mock = Mock::new();
    let grid = Grid::from_lines(20, &["ab  cd", "", "", "", "", ""]);
    let compose = |alpha: serde_json::Value| {
        let mut scene = Scene::new();
        for layer in ["back", "front"] {
            let mut v = json!({"anchor": {"at": [1, 0]}, "content": {"rows": ["* *"], "style": {"fg": "red", "bg": 17}, "opaque": true}, "layer": layer, "z": 1});
            if !alpha.is_null() {
                v["alpha"] = alpha.clone();
            }
            scene.add(1, spec(v), ms(0)).unwrap();
        }
        scene.tick(ms(0), &mock);
        scene.compose(&grid, &mock)
    };
    assert_eq!(compose(json!(1.0)), compose(json!(null)));
    assert_ne!(compose(json!(0.5)), compose(json!(null)));
}

#[test]
fn a_wide_front_glyph_needs_one_backdrop() {
    let mock = Mock::new();
    let mut grid = Grid::from_lines(20, &["abcdef", "", "", "", "", ""]);
    grid.cell_mut(3, 0).style.bg = Color::Indexed(4);
    let mut scene = Scene::new();
    let mut put = |x: i64, style: serde_json::Value| {
        let v = json!({"anchor": {"at": [x, 0]}, "content": {"rows": ["界"], "style": style}, "layer": "front"});
        scene.add(1, spec(v), ms(0)).unwrap();
    };
    // On one backdrop: drawn. Across two: not drawn, unless it brings
    // its own.
    put(0, json!({}));
    put(2, json!({}));
    put(4, json!({}));
    let out = render(&mut scene, &mock, &grid, 0);
    assert_eq!(out.text()[0], "界cd界");
    assert_eq!(out.cell(3, 0).style.bg, Color::Indexed(4));
    let mut scene = Scene::new();
    scene
        .add(
            1,
            spec(json!({"anchor": {"at": [2, 0]}, "content": {"rows": ["界"], "style": {"bg": "red"}}, "layer": "front"})),
            ms(0),
        )
        .unwrap();
    let out = render(&mut scene, &mock, &grid, 0);
    assert_eq!(out.text()[0], "ab界ef");
}
