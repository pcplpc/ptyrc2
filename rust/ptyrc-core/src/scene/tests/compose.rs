// SPDX-License-Identifier: GPL-3.0-or-later
//! Fades, panels, the wire, wide glyphs composed.

use super::*;

/// Two glyphs, one whole and one at half opacity; counts its renders.
struct Fade(u32);

impl Effect for Fade {
    fn render(&mut self, _t: Duration, canvas: &mut Canvas) -> bool {
        self.0 += 1;
        let style = StyleSpec::fg(rgb(255, 255, 255));
        canvas.put(0, 0, "a", &style);
        canvas.put_faded(1, 0, "b", &style, 0.5);
        canvas.put(2, 0, &self.0.to_string(), &style);
        true
    }
}

#[test]
fn an_effect_fades_its_own_glyphs() {
    let mock = Mock::new();
    let mut scene = Scene::new();
    scene.set_host_colors(host());
    scene.register_effect("fade", Box::new(|_| Ok(Box::new(Fade(0)))));
    for (layer, alpha) in [("back", 1.0), ("front", 1.0), ("front", 0.5)] {
        scene.clear(None);
        let fx = json!({"layer": layer, "alpha": alpha, "effect": {"name": "fade"}});
        scene.add(1, spec(fx), ms(0)).unwrap();
        scene.tick(ms(0), &mock);
        let out = scene.compose(&base(), &mock);
        assert_eq!(out.text()[0], "ab1");
        // White at `alpha` on the host's background (20, 20, 40); the
        // faded glyph at half of it.
        let on = |a: f32| {
            let mix = |bg: u8| (bg as f32 + (255.0 - bg as f32) * a).round() as u8;
            rgb(mix(20), mix(20), mix(40))
        };
        let whole = if alpha < 1.0 {
            on(alpha)
        } else {
            rgb(255, 255, 255)
        };
        assert_eq!(out.cell(0, 0).style.fg, whole, "{layer} {alpha}");
        assert_eq!(
            out.cell(1, 0).style.fg,
            on(alpha * 128.0 / 255.0),
            "{layer} {alpha}"
        );
    }
}

#[test]
fn a_running_effect_is_tuned_in_place() {
    let mock = Mock::new();
    let (mut scene, seen) = echo_scene(Looks::Cells);
    scene.register_effect("fade", Box::new(|_| Ok(Box::new(Fade(0)))));
    let id = scene
        .add(1, spec(json!({"effect": {"name": "echo"}})), ms(0))
        .unwrap();
    scene.tick_on(ms(0), &base(), &mock);
    scene.tick_on(ms(60), &base(), &mock);
    assert_eq!(seen.lock().unwrap().looks, 2);
    let patch = |v| serde_json::from_value::<SpritePatch>(v).unwrap();
    // Same name: the effect is told, and keeps what it has.
    let tune = json!({"effect": {"name": "echo", "params": {"rate": 3}}});
    scene.update(id, patch(tune), ms(70)).unwrap();
    assert_eq!(seen.lock().unwrap().params, json!({"rate": 3}));
    assert_eq!(seen.lock().unwrap().looks, 2);
    // Drawn again at once.
    scene.tick_on(ms(71), &base(), &mock);
    assert_eq!(seen.lock().unwrap().looks, 3);
    // Refused by the effect: nothing changes, not the layer either.
    let bad = json!({"layer": "front", "effect": {"name": "echo", "params": {"bad": 1}}});
    assert_eq!(
        scene.update(id, patch(bad), ms(80)).unwrap_err().code(),
        "bad-params"
    );
    assert_eq!(scene.list()[0].layer, -1);
    assert_eq!(seen.lock().unwrap().params, json!({"rate": 3}));
    // An effect that takes no change says so.
    for wrong in [
        json!({"effect": {"name": "nope"}}),
        json!({"effect": {"name": "echo"}, "content": {"rows": ["x"]}}),
    ] {
        assert!(scene.update(id, patch(wrong), ms(80)).is_err());
    }
    // Another effect starts in its place, with the sprite's fields.
    scene
        .update(id, patch(json!({"effect": {"name": "fade"}})), ms(90))
        .unwrap();
    assert_eq!(scene.list()[0].kind, "effect:fade");
    assert_eq!(show(&mut scene, &mock, &base(), 90)[0], "ab1");
    let again = json!({"effect": {"name": "fade", "params": {}}});
    let err = scene.update(id, patch(again), ms(95)).unwrap_err();
    assert!(err.to_string().contains("cannot be changed"), "{err}");
    // A content becomes an effect.
    let text = scene
        .add(
            1,
            spec(json!({"content": {"rows": ["zz"]}, "anchor": {"at": [0, 2]}})),
            ms(0),
        )
        .unwrap();
    scene
        .update(text, patch(json!({"effect": {"name": "fade"}})), ms(100))
        .unwrap();
    assert_eq!(show(&mut scene, &mock, &base(), 100)[2], "ab1");
}

/// Notes the shifts it is told and the rows it is shown out of the view.
struct Rows(std::sync::Arc<std::sync::Mutex<Vec<String>>>);

impl Effect for Rows {
    fn render(&mut self, _t: Duration, _canvas: &mut Canvas) -> bool {
        true
    }

    fn looks(&self) -> Looks {
        Looks::Cells
    }

    fn look(&mut self, under: &Under) {
        let show = |y: i64| match under.row(y) {
            Some(ink) => ink.iter().map(|i| if *i { '#' } else { '.' }).collect(),
            None => "none".to_string(),
        };
        let mut notes = self.0.lock().unwrap();
        notes.push(format!("{} {} {}", show(-1), show(0), show(4)));
    }

    fn shift(&mut self, from: i64, to: i64, dy: i64) {
        self.0
            .lock()
            .unwrap()
            .push(format!("shift {from} {to} {dy}"));
    }
}

/// `Mock`, remembering one row of ink under the pane.
struct Remembers(Mock);

impl Surfaces for Remembers {
    fn info(&self, id: FrameId) -> Option<SurfaceInfo> {
        self.0.info(id)
    }
    fn resolve(&self, sel: &FrameSel) -> Option<FrameId> {
        self.0.resolve(sel)
    }
    fn find(&self, id: FrameId, query: &TextQuery, known: bool) -> Vec<TextMatch> {
        self.0.find(id, query, known)
    }
    fn place(&self, id: FrameId, w: u16, h: u16, p: Prefer, t: &[Rect]) -> Option<(u16, u16)> {
        self.0.place(id, w, h, p, t)
    }
    fn ink_row(&self, id: FrameId, y: i64, x: i64, w: u16) -> Option<Vec<bool>> {
        (id == PANE && y == 4).then(|| (x..x + w as i64).map(|x| x % 2 == 0).collect())
    }
    fn cursor(&self) -> (u16, u16) {
        self.0.cursor()
    }
    fn cursor_trail(&self) -> Vec<CursorSample> {
        self.0.cursor_trail()
    }
}

#[test]
fn an_effect_is_shown_rows_out_of_the_view_and_told_a_shift() {
    let mock = Remembers(Mock::new());
    let grid = base();
    let notes = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut scene = Scene::new();
    let shared = notes.clone();
    scene.register_effect(
        "rows",
        Box::new(move |_| Ok(Box::new(Rows(shared.clone())))),
    );
    let fx = json!({"frame": PANE, "effect": {"name": "rows"}});
    scene.add(1, spec(fx), ms(0)).unwrap();
    scene.tick_on(ms(0), &grid, &mock);
    // Above: not remembered. A row of the view: not given. Under the
    // view: what the frame remembers.
    assert_eq!(notes.lock().unwrap()[..], ["none none #.#.#.#.#."]);

    // A shift is told to the effects of the frame, which then look and
    // render off their period.
    scene.take_dirty();
    scene.shift(RAW, 0, 9, 1);
    assert!(!scene.dirty());
    scene.shift(PANE, 2, 9, 3);
    assert!(scene.dirty());
    scene.tick_on(ms(1), &grid, &mock);
    assert_eq!(
        notes.lock().unwrap()[1..],
        ["shift 2 9 3", "none none #.#.#.#.#."]
    );
}

#[test]
fn a_back_sprite_on_a_panel_is_clipped_to_it_and_replaces_its_colour() {
    let mock = Mock::new();
    let mut grid = base();
    let blue = Style {
        bg: Color::Indexed(4),
        ..Style::default()
    };
    // A blue panel, columns 4..10 of rows 1..3, with a word on it.
    for y in 1..3 {
        for x in 4..10 {
            grid.put(x, y, Cell::narrow(" ", blue));
        }
    }
    grid.put(5, 1, Cell::narrow("w", blue));
    let rows = ["####################"; 4];
    let v = json!({
        "anchor": {"at": [0, 0]},
        "content": {"rows": rows, "style": {"fg": "green", "bg": "red"}},
    });

    // Not on the panel: the colour stops at it, the glyphs show on blue.
    let mut scene = Scene::new();
    let id = scene.add(1, spec(v.clone()), ms(0)).unwrap();
    let out = render(&mut scene, &mock, &grid, 0);
    assert_eq!(out.cell(3, 1).style.bg, Color::Indexed(1));
    assert_eq!(out.cell(4, 1).style.bg, Color::Indexed(4));
    assert_eq!(out.cell(4, 1).text, "#");

    // On the panel: nothing outside; inside, red replaces blue, under
    // the word too, which keeps its glyph.
    let patch = serde_json::from_value(json!({"panel": "blue"})).unwrap();
    scene.update(id, patch, ms(0)).unwrap();
    let out = render(&mut scene, &mock, &grid, 0);
    assert_eq!(out.cell(3, 1), grid.cell(3, 1));
    assert_eq!(out.cell(4, 0), grid.cell(4, 0));
    assert_eq!(out.cell(4, 1).text, "#");
    assert_eq!(out.cell(4, 1).style.bg, Color::Indexed(1));
    assert_eq!(out.cell(5, 1).text, "w");
    assert_eq!(out.cell(5, 1).style.bg, Color::Indexed(1));
    assert_eq!(out.cell(9, 2).style.bg, Color::Indexed(1));
    assert_eq!(out.cell(10, 2), grid.cell(10, 2));
    let info = &scene.list()[0];
    assert_eq!(info.panel, Some(ColorSpec(Color::Indexed(4))));

    // In front: clipped the same way.
    let mut front = v.clone();
    front["layer"] = json!("front");
    front["panel"] = json!("blue");
    let mut scene = Scene::new();
    scene.add(1, spec(front), ms(0)).unwrap();
    let out = render(&mut scene, &mock, &grid, 0);
    assert_eq!(out.cell(3, 1), grid.cell(3, 1));
    assert_eq!(out.cell(5, 1).text, "#");

    // A glaze on the panel is mixed with the colour laid there.
    let mut glaze = v.clone();
    glaze["panel"] = json!("blue");
    glaze["alpha"] = json!(0.5);
    glaze["content"] = json!({"rows": rows, "opaque": true, "style": {"bg": "#ffffff"}});
    glaze["layer"] = json!(-1);
    let mut under = v;
    under["panel"] = json!("blue");
    under["layer"] = json!(-2);
    under["content"] = json!({"rows": rows, "opaque": true, "style": {"bg": "#000000"}});
    let mut scene = Scene::new();
    scene.add(1, spec(under), ms(0)).unwrap();
    scene.add(1, spec(glaze), ms(0)).unwrap();
    let out = render(&mut scene, &mock, &grid, 0);
    assert_eq!(out.cell(6, 2).style.bg, Color::Rgb(128, 128, 128));
}

#[test]
fn a_back_glyph_fades_on_an_inverse_cell() {
    let mock = Mock::new();
    let mut grid = base();
    let mut bar = Style {
        fg: Color::Rgb(0, 0, 200),
        ..Style::default()
    };
    bar.attrs.insert(Attrs::INVERSE);
    grid.put(2, 0, Cell::narrow(" ", bar));
    let v = json!({
        "anchor": {"at": [2, 0]}, "alpha": 0.5,
        "content": {"rows": ["#"], "style": {"fg": "#ffffff"}},
    });
    let mut scene = Scene::new();
    scene.add(1, spec(v), ms(0)).unwrap();
    let got = render(&mut scene, &mock, &grid, 0).cell(2, 0).clone();
    // Still inverse on the bar's colour; the glyph half way to white.
    assert_eq!(got.text, "#");
    assert!(got.style.attrs.contains(Attrs::INVERSE));
    assert_eq!(got.style.fg, Color::Rgb(0, 0, 200));
    assert_eq!(got.style.bg, Color::Rgb(128, 128, 228));
}

#[test]
fn a_client_declares_layer_names() {
    let mut scene = Scene::new();
    scene.define_layer("stage", -50).unwrap();
    scene.define_layer("lights", 50).unwrap();
    scene.define_layer("stage", -40).unwrap();
    let names: Vec<(String, i32)> = scene.layers();
    let names: Vec<(&str, i32)> = names.iter().map(|(n, z)| (n.as_str(), *z)).collect();
    assert_eq!(
        names,
        [
            ("wallpaper", -100),
            ("stage", -40),
            ("back", -1),
            ("front", 1),
            ("lights", 50),
            ("hud", 100)
        ]
    );
    for (name, z) in [
        ("app", 3),
        ("stage", 0),
        ("back", -1),
        ("12", 4),
        ("", 1),
        ("a b", 1),
    ] {
        assert!(scene.define_layer(name, z).is_err(), "{name} {z}");
    }
    // On the wire a declared name becomes its integer; others are left.
    let mut v = json!({"content": {"rows": ["x"]}, "layer": "stage"});
    scene.name_layer(&mut v);
    assert_eq!(spec(v).layer, Some(Layer(-40)));
    let mut v = json!({"layer": "front"});
    scene.name_layer(&mut v);
    assert_eq!(v, json!({"layer": "front"}));
}

#[test]
fn hidden_owner_stands_still() {
    let mock = Mock::new();
    let frames = json!([{"rows": ["1"], "ms": 100}, {"rows": ["2"], "ms": 100}]);
    let mut scene = Scene::new();
    scene
        .add(
            1,
            spec(json!({"frames": frames, "loop": true, "ttl_ms": 1000})),
            ms(0),
        )
        .unwrap();
    scene
        .add(
            2,
            spec(json!({"anchor": {"at": [3, 0], "space": "view"},
                        "content": {"rows": ["o"]}})),
            ms(0),
        )
        .unwrap();
    assert_eq!(show(&mut scene, &mock, &base(), 50)[0], "1  o");
    scene.take_dirty();
    scene.hide_owner(1, true, ms(50));
    assert!(scene.take_dirty() && scene.owner_hidden(1));
    // Nothing of it is drawn, nothing is due; the other goes on.
    assert_eq!(show(&mut scene, &mock, &base(), 5000)[0], "   o");
    assert_eq!(scene.next_wake(), None);
    assert_eq!(scene.list().len(), 2);
    // Added while hidden: hidden.
    scene
        .add(
            1,
            spec(json!({"anchor": {"at": [5, 0], "space": "view"},
                        "content": {"rows": ["x"]}})),
            ms(6000),
        )
        .unwrap();
    assert_eq!(show(&mut scene, &mock, &base(), 6000)[0], "   o");
    // Shown again: the clocks go on from where they were.
    scene.hide_owner(1, false, ms(10_050));
    assert_eq!(show(&mut scene, &mock, &base(), 10_149)[0], "1  o x");
    assert_eq!(show(&mut scene, &mock, &base(), 10_150)[0], "2  o x");
    assert_eq!(show(&mut scene, &mock, &base(), 10_999)[0], "2  o x");
    assert_eq!(show(&mut scene, &mock, &base(), 11_000)[0], "   o x");
}

#[test]
fn colours_and_runs_on_the_wire() {
    let color = |v: serde_json::Value| serde_json::from_value::<ColorSpec>(v);
    assert_eq!(color(json!(196)).unwrap().0, Color::Indexed(196));
    assert_eq!(color(json!("red")).unwrap().0, Color::Indexed(1));
    assert_eq!(color(json!("#0a0b0c")).unwrap().0, Color::Rgb(10, 11, 12));
    assert_eq!(
        serde_json::from_str::<ColorSpec>("\"bright-red\"")
            .unwrap()
            .0,
        Color::Indexed(9)
    );
    for (bad, message) in [
        (json!("gren"), "bad colour: gren"),
        (json!(256), "bad colour: 256"),
        (json!(-1), "bad colour: -1"),
    ] {
        assert_eq!(color(bad).unwrap_err().to_string(), message);
    }
    assert!(color(json!(true)).is_err());
    assert!(color(json!(1.5)).is_err());

    let wire = json!({"t": "ab", "fg": 196, "bg": "blue", "bold": true});
    let run: Run = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(run.t, "ab");
    assert_eq!(run.style.fg, Some(ColorSpec(Color::Indexed(196))));
    assert_eq!(run.style.bg, Some(ColorSpec(Color::Indexed(4))));
    assert!(run.style.bold && !run.style.dim);
    assert_eq!(serde_json::to_value(&run).unwrap(), wire);
    // Unknown keys are ignored, as before; the text is required.
    assert!(serde_json::from_value::<Run>(json!({"t": "a", "x": 1})).is_ok());
    assert!(serde_json::from_value::<Run>(json!({"fg": 1})).is_err());
}

/// A full-view sprite of braille runs, as an app redraws it each frame:
/// `cols x rows`, a run of 1 to 8 dots then a gap, a colour per run.
fn braille_patch(cols: usize, rows: usize, seed: u64) -> serde_json::Value {
    let mut rng = Rng::new(seed);
    let cells: Vec<serde_json::Value> = (0..rows)
        .map(|_| {
            let mut runs = Vec::new();
            let mut x = 0;
            while x < cols {
                let gap = (rng.next_u64() % 12) as usize;
                let n = 1 + (rng.next_u64() % 8) as usize;
                let n = n.min(cols - x);
                let dots: String = (0..n)
                    .map(|_| char::from_u32(0x2801 + (rng.next_u64() % 255) as u32).unwrap())
                    .collect();
                runs.push(json!({"t": dots, "fg": 16 + rng.next_u64() % 216}));
                x += n;
                let gap = gap.min(cols - x);
                if gap > 0 {
                    runs.push(json!({"t": " ".repeat(gap)}));
                    x += gap;
                }
            }
            json!(runs)
        })
        .collect();
    json!({"content": {"cells": cells}})
}

/// Cost of a sprite update and of a repaint at 200x60, best of 25
/// rounds. `cargo test --release -p ptyrc-core cost_scene -- --ignored
/// --nocapture`.
#[test]
#[ignore = "timing"]
fn cost_scene_200x60() {
    use std::time::Instant;
    let (cols, rows) = (200u16, 60u16);
    let mock = Mock {
        infos: vec![surface(RAW, Rect::new(0, 0, cols, rows), (0, 0))],
        ..Mock::new()
    };
    let lines: Vec<String> = (0..rows)
        .map(|y| format!("{y:3} words in the way, more words here"))
        .collect();
    let lines: Vec<&str> = lines.iter().map(|s| s.as_str()).collect();
    let base = Grid::from_lines(cols, &lines);
    let patches: Vec<serde_json::Value> = (0..8)
        .map(|i| braille_patch(cols as usize, rows as usize, i))
        .collect();
    let bytes = serde_json::to_string(&patches[0]).unwrap().len();
    let best = |f: &mut dyn FnMut()| {
        (0..25)
            .map(|_| {
                let start = Instant::now();
                for _ in 0..8 {
                    f();
                }
                start.elapsed().as_secs_f64() * 1e6 / 8.0
            })
            .fold(f64::MAX, f64::min)
    };
    for (name, layer) in [("back", -1), ("front", 1)] {
        let mut scene = Scene::new();
        let mut first = spec(patches[0].clone());
        first.layer = Some(Layer(layer));
        let id = scene.add(1, first, ms(0)).unwrap();
        let mut k = 0usize;
        let parse = best(&mut || {
            k += 1;
            let patch: SpritePatch =
                serde_json::from_value(patches[k % patches.len()].clone()).unwrap();
            std::hint::black_box(patch);
        });
        let clone = best(&mut || {
            k += 1;
            std::hint::black_box(patches[k % patches.len()].clone());
        });
        let parsed: Vec<SpritePatch> = patches
            .iter()
            .map(|p| serde_json::from_value(p.clone()).unwrap())
            .collect();
        let update = best(&mut || {
            k += 1;
            scene
                .update(id, parsed[k % parsed.len()].clone(), ms(k as u64))
                .unwrap();
        });
        let patch_clone = best(&mut || {
            k += 1;
            std::hint::black_box(parsed[k % parsed.len()].clone());
        });
        let tick = best(&mut || {
            k += 1;
            scene.tick_on(ms(k as u64), &base, &mock);
        });
        let compose = best(&mut || {
            std::hint::black_box(scene.compose(&base, &mock));
        });
        let grid_clone = best(&mut || {
            std::hint::black_box(base.clone());
        });
        // The host shows a frame; the next one is composed and repaired.
        let mut host = ptyrc_vt::Vt::new(cols, rows);
        let mut sent = 0;
        let repair = best(&mut || {
            k += 1;
            scene
                .update(id, parsed[k % parsed.len()].clone(), ms(k as u64))
                .unwrap();
            scene.tick_on(ms(k as u64), &base, &mock);
            let desired = scene.compose(&base, &mock);
            let mut out = Vec::new();
            ptyrc_vt::repair(&mut host, &desired, &mut out);
            sent = out.len();
        });
        println!("  {name:5} update to host {repair:6.1} us, {sent} B sent");
        println!(
            "  {name:5} {bytes} B  parse {:6.1} us   update {:6.1} us   tick {:5.1} us   compose {:6.1} us (grid clone {:5.1})",
            parse - clone,
            update - patch_clone,
            tick,
            compose,
            grid_clone
        );
    }
}

/// A wide glyph of the app has one style: a translucent front cell over
/// one of its halves veils both, and the host is repaired once.
#[test]
fn front_alpha_veils_a_wide_glyph_whole() {
    use ptyrc_vt::{Vt, repair};
    let mock = Mock::new();
    for (at, blend, content) in [
        (
            2,
            "normal",
            json!({"rows": [" "], "style": {"bg": "red"}, "opaque": true}),
        ),
        (
            3,
            "normal",
            json!({"rows": [" "], "style": {"bg": "red"}, "opaque": true}),
        ),
        (2, "tint", json!({"rows": ["x"], "style": {"bg": "red"}})),
        (3, "tint", json!({"rows": ["x"], "style": {"fg": "red"}})),
        (3, "tint", json!({"rows": ["界"], "style": {"bg": "red"}})),
    ] {
        let mut grid = base();
        grid.put(2, 0, Cell::wide("世", Style::default()));
        grid.put(4, 0, Cell::wide("世", Style::default()));
        let mut scene = Scene::new();
        let sprite = json!({
            "anchor": {"at": [at, 0], "space": "view"},
            "content": content,
            "layer": 1,
            "blend": blend,
            "alpha": 0.5,
        });
        scene.add(1, spec(sprite.clone()), ms(0)).unwrap();
        scene.tick_on(ms(0), &grid, &mock);
        let out = scene.compose(&grid, &mock);
        assert_eq!(out.row_text(0).trim_end(), "  世世", "{sprite}");
        for head in [2, 4] {
            assert_eq!(
                out.cell(head, 0).style,
                out.cell(head + 1, 0).style,
                "{sprite}: the halves at {head} differ"
            );
        }
        // Over the head, both halves; over the other half alone, none.
        assert_eq!(
            out.cell(2, 0).style == Style::default(),
            at == 3,
            "{sprite}"
        );
        let mut host = Vt::new(20, 6);
        host.set_grid(&grid);
        let mut bytes = Vec::new();
        repair(&mut host, &out, &mut bytes);
        bytes.clear();
        repair(&mut host, &out, &mut bytes);
        assert!(bytes.is_empty(), "{sprite}: repaired again: {bytes:?}");
    }
}

/// Whatever the sprites, a wide glyph composed has one style on its two
/// halves, a spacer follows a head, and the host is repaired at once.
#[test]
fn composed_wide_pairs_are_whole() {
    use ptyrc_vt::{Vt, repair};
    let mock = Mock::new();
    let mut rng = Rng::new(11);
    let mut pick = |n: u64| (rng.next_u64() % n) as usize;
    let colours = [Color::Default, Color::Indexed(1), Color::Rgb(9, 9, 9)];
    for round in 0..300 {
        let mut grid = base();
        for y in 0..6 {
            for x in 0..20 {
                let mut style = Style {
                    fg: colours[pick(3)],
                    bg: colours[pick(3)],
                    ..Style::default()
                };
                if pick(8) == 0 {
                    style.attrs.insert(Attrs::INVERSE);
                }
                match pick(5) {
                    0 => {
                        grid.put(x, y, Cell::narrow("t", style));
                    }
                    1 | 2 if x < 19 => {
                        grid.put(x, y, Cell::wide("世", style));
                    }
                    _ => {}
                }
            }
        }
        let mut scene = Scene::new();
        for _ in 0..4 {
            let rows: Vec<String> = (0..3)
                .map(|_| (0..8).map(|_| ["#", " ", "界", "~"][pick(4)]).collect())
                .collect();
            let mut style = json!({});
            if pick(2) == 0 {
                style["fg"] = json!("green");
            }
            if pick(2) == 0 {
                style["bg"] = json!("yellow");
            }
            let frame = [RAW, PANE][pick(2)];
            let at = [pick(22) as i64 - 3, pick(7) as i64 - 2];
            let layer = [-2, -1, 1, 2][pick(4)];
            let blend = ["normal", "tint"][pick(2)];
            let opaque = pick(2) == 0;
            let mut v = json!({
                "frame": frame,
                "anchor": {"at": at, "space": "view"},
                "content": {"rows": rows, "style": style, "opaque": opaque},
                "layer": layer,
                "blend": blend,
            });
            if pick(2) == 0 {
                let alpha = [0.0, 0.3, 0.5, 1.0][pick(4)];
                v["alpha"] = json!(alpha);
            }
            scene.add(1, spec(v), ms(0)).unwrap();
        }
        scene.tick_on(ms(0), &grid, &mock);
        let out = scene.compose(&grid, &mock);
        for y in 0..6 {
            for x in 0..20 {
                let cell = out.cell(x, y);
                match cell.width {
                    2 => {
                        assert!(x < 19, "round {round}: a head on the last column");
                        let next = out.cell(x + 1, y);
                        assert_eq!(next.width, 0, "round {round} ({x}, {y}): no spacer");
                        assert_eq!(next.style, cell.style, "round {round} ({x}, {y}): halves");
                    }
                    0 => assert!(
                        x > 0 && out.cell(x - 1, y).width == 2,
                        "round {round} ({x}, {y}): a spacer alone"
                    ),
                    _ => {}
                }
            }
        }
        let mut host = Vt::new(20, 6);
        host.set_grid(&grid);
        let mut bytes = Vec::new();
        repair(&mut host, &out, &mut bytes);
        assert!(host.grid() == &out, "round {round}: host not repaired");
        bytes.clear();
        repair(&mut host, &out, &mut bytes);
        assert!(bytes.is_empty(), "round {round}: repaired twice");
    }
}
