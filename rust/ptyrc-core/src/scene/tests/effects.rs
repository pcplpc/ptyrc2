// SPDX-License-Identifier: GPL-3.0-or-later
//! Effects: their life, what they see under them.

use super::*;

struct Blink(u32);

impl Effect for Blink {
    fn render(&mut self, t: Duration, canvas: &mut Canvas) -> bool {
        self.0 += 1;
        canvas.put(
            canvas.width() as i32 - 1,
            0,
            if self.0 % 2 == 1 { "#" } else { "." },
            &StyleSpec::default(),
        );
        t < Duration::from_millis(100)
    }

    fn period(&self) -> Duration {
        Duration::from_millis(30)
    }
}

#[test]
fn effect_lifecycle() {
    let mock = Mock::new();
    let mut scene = Scene::new();
    scene.register_effect("blink", Box::new(|_| Ok(Box::new(Blink(0)))));
    assert_eq!(scene.effects(), vec!["blink", "confetti", "sparkle"]);
    scene
        .add(
            1,
            spec(json!({"frame": PANE, "effect": {"name": "blink"}})),
            ms(1000),
        )
        .unwrap();
    assert_eq!(scene.next_wake(), Some(ms(1000)));
    // The canvas is the view: last column of the pane.
    assert_eq!(
        show(&mut scene, &mock, &base(), 1000)[1],
        "                   #"
    );
    assert_eq!(scene.list()[0].kind, "effect:blink");
    assert_eq!(scene.list()[0].size, [10, 4]);
    // Not rendered again before its period.
    assert_eq!(
        show(&mut scene, &mock, &base(), 1029)[1],
        "                   #"
    );
    assert_eq!(
        show(&mut scene, &mock, &base(), 1030)[1],
        "                   ."
    );
    assert_eq!(scene.next_wake(), Some(ms(1060)));
    show(&mut scene, &mock, &base(), 1060);
    show(&mut scene, &mock, &base(), 1090);
    assert_eq!(show(&mut scene, &mock, &base(), 1120), vec![""; 6]);
    assert!(scene.is_empty());

    // A fixed canvas.
    scene
        .add(
            1,
            spec(json!({"effect": {"name": "blink"}, "size": [3, 1], "anchor": {"at": [1, 1]}})),
            ms(0),
        )
        .unwrap();
    assert_eq!(show(&mut scene, &mock, &base(), 0)[1], "   #");
}

#[test]
fn confetti_is_deterministic_and_ends() {
    let mock = Mock::new();
    let run = |seed: u64| {
        let mut scene = Scene::new();
        scene
            .add(1, spec(json!({"effect": {"name": "confetti", "params": {"seed": seed, "count": 30, "duration_ms": 800}}})), ms(0))
            .unwrap();
        let mut shots = Vec::new();
        let mut t = 0;
        while !scene.is_empty() {
            shots.push(show(&mut scene, &mock, &base(), t));
            t += 40;
            assert!(t < 5000);
        }
        (shots, t)
    };
    let (a, end) = run(7);
    assert_eq!(end, 840);
    assert_eq!(a, run(7).0);
    assert_ne!(a, run(8).0);
    // Something is drawn, and it moves.
    let count = |rows: &Vec<String>| {
        rows.iter()
            .map(|r| r.chars().filter(|c| *c != ' ').count())
            .sum::<usize>()
    };
    assert!(count(&a[4]) > 5, "{:?}", a[4]);
    assert_ne!(a[4], a[8]);
    // Default params.
    assert!(confetti(&serde_json::Value::Null).is_ok());
    assert!(confetti(&json!({"count": "many"})).is_err());
}

#[test]
fn shift_moves_frame_rows() {
    let mut mock = Mock::new();
    mock.lines = vec!["".into(), "".into(), "a word".into()];
    let mut scene = Scene::new();
    let add = |scene: &mut Scene, v| scene.add(1, spec(v), ms(0)).unwrap();
    let fixed = add(
        &mut scene,
        json!({"frame": PANE, "anchor": {"at": [0, 2], "space": "frame"}, "content": {"rows": ["F"]}}),
    );
    let above = add(
        &mut scene,
        json!({"frame": PANE, "anchor": {"at": [1, 0], "space": "frame"}, "content": {"rows": ["A"]}}),
    );
    let hud = add(
        &mut scene,
        json!({"frame": PANE, "anchor": {"at": [0, 2], "space": "view"}, "content": {"rows": ["H"]}}),
    );
    let text = add(
        &mut scene,
        json!({"frame": PANE, "anchor": {"text": "word", "side": "over"}, "content": {"rows": ["T"]}}),
    );
    scene.tick(ms(0), &mock);
    scene.take_dirty();
    let at = |scene: &Scene, id| scene.list().iter().find(|s| s.id == id).unwrap().screen;
    assert_eq!(at(&scene, fixed), Some([10, 3]));
    assert_eq!(at(&scene, text), Some([12, 3]));

    // A line inserted above row 2: rows 2.. go down by one.
    scene.shift(PANE, 2, i64::MAX, 1);
    assert!(scene.dirty());
    mock.lines.insert(1, "".into());
    scene.tick(ms(10), &mock);
    assert_eq!(at(&scene, fixed), Some([10, 4]));
    assert_eq!(at(&scene, above), Some([11, 1]));
    assert_eq!(at(&scene, hud), Some([10, 3]));
    assert_eq!(at(&scene, text), Some([12, 4]));

    // Another frame's shift, or rows outside, change nothing.
    scene.take_dirty();
    scene.shift(RAW, 0, 100, 5);
    scene.shift(PANE, 50, 60, 5);
    assert!(!scene.dirty());
}

#[test]
fn sprite_text_is_storable() {
    let mock = Mock::new();
    let mut scene = Scene::new();
    // A tab and an escape are drawn as (transparent) spaces; marks beyond
    // what a cell stores are dropped.
    let marks = "\u{301}".repeat(40);
    scene
        .add(
            1,
            spec(json!({"content": {"rows": [format!("a\tb\u{1b}c e{marks}")]}, "layer": "front"})),
            ms(0),
        )
        .unwrap();
    let mut under = base();
    for col in 0..8 {
        under.put(col, 0, Cell::narrow("-", Style::default()));
    }
    scene.tick(ms(0), &mock);
    let out = scene.compose(&under, &mock);
    let row = out.row(0);
    assert_eq!(row[0].text, "a");
    assert_eq!(row[1].text, "-");
    assert_eq!(row[2].text, "b");
    assert_eq!(row[3].text, "-");
    assert_eq!(row[4].text, "c");
    assert!(row[6].text.starts_with('e'));
    assert!(row[6].text.len() <= 32 && row[6].text.len() > 1);
    for cell in row {
        assert!(!cell.text.chars().any(char::is_control));
    }
}

fn write(grid: &mut Grid, x: u16, y: u16, text: &str) {
    for (i, ch) in text.chars().enumerate() {
        let cell = Cell::narrow(&ch.to_string(), Style::default());
        grid.put(x + i as u16, y, cell);
    }
}

#[test]
fn an_effect_sees_the_text_and_the_cursor_under_it() {
    let mut mock = Mock::new();
    let mut grid = base();
    write(&mut grid, 12, 2, "word");
    let (mut scene, _) = echo_scene(Looks::Cells);
    let fx = json!({"frame": PANE, "layer": "front", "effect": {"name": "echo"}});
    scene.add(1, spec(fx), ms(0)).unwrap();
    // The cursor is outside the pane: nothing to draw at.
    assert_eq!(show(&mut scene, &mock, &grid, 0)[3], "");
    // Screen (13, 3) is the canvas cell (3, 2).
    mock.cursor = (13, 3);
    assert_eq!(show(&mut scene, &mock, &grid, 100)[3], "             w");
    write(&mut grid, 12, 2, "other");
    assert_eq!(show(&mut scene, &mock, &grid, 200)[3], "             o");
    // Not usable: the effect keeps what it saw.
    mock.pane().usable = false;
    show(&mut scene, &mock, &base(), 300);
    mock.pane().usable = true;
    assert_eq!(show(&mut scene, &mock, &grid, 301)[3], "             o");
}

#[test]
fn an_effect_sees_cells_not_strings() {
    // A tab and a wide glyph: columns are those of the screen.
    let mut vt = ptyrc_vt::Vt::new(20, 6);
    vt.feed("\x1b[3;11Ha\t世b\x1b[4;12H\x1b[4mu \x1b[0;8mh".as_bytes());
    let mock = Mock::new();
    let (mut scene, seen) = echo_scene(Looks::Cells);
    let fx = json!({"frame": PANE, "effect": {"name": "echo"}});
    scene.add(1, spec(fx), ms(0)).unwrap();
    scene.tick_on(ms(0), vt.grid(), &mock);
    // Canvas cells of the pane (screen 10.., 1..): `a` at (0, 1); the
    // tab stop 16 is canvas 6: both halves of the wide glyph, then `b`;
    // an underlined blank is ink, hidden text is not.
    assert_eq!(
        seen.lock().unwrap().inked,
        [(0, 1), (6, 1), (7, 1), (8, 1), (1, 2), (2, 2)]
    );
    assert_eq!(seen.lock().unwrap().size, (10, 4));
}

#[test]
fn an_effect_with_a_size_sees_what_is_under_its_canvas() {
    let mut mock = Mock::new();
    mock.pane().origin = FramePos { x: 0, y: 40 };
    let mut grid = base();
    write(&mut grid, 0, 2, "0123456789abcdefghij");
    write(&mut grid, 14, 4, "z");
    let (mut scene, seen) = echo_scene(Looks::Cells);
    // A 4x3 canvas at the frame cell (3, 41): screen (13, 2).
    let fx = json!({"frame": PANE, "size": [4, 3], "anchor": {"at": [3, 41]},
        "effect": {"name": "echo"}});
    scene.add(1, spec(fx), ms(0)).unwrap();
    scene.tick_on(ms(0), &grid, &mock);
    {
        let seen = seen.lock().unwrap();
        assert_eq!(seen.inked, [(0, 0), (1, 0), (2, 0), (3, 0), (1, 2)]);
        assert_eq!((seen.origin, seen.size), ((3, 41), (4, 3)));
    }
    // Scrolled by one row: its first row is out of the view, on the
    // chrome above the pane, and shows nothing.
    mock.pane().origin = FramePos { x: 0, y: 42 };
    write(&mut grid, 10, 0, "chrome");
    scene.tick_on(ms(60), &grid, &mock);
    let seen = seen.lock().unwrap();
    assert_eq!(seen.inked, [(0, 2), (1, 2), (2, 2), (3, 2)]);
    assert_eq!(seen.origin, (3, 41));
}

#[test]
fn a_view_that_changes_under_a_still_sprite_is_dirty() {
    let mut mock = Mock::new();
    let mut scene = Scene::new();
    let put = json!({
        "frame": PANE,
        "anchor": {"at": [0, 0], "space": "view"},
        "content": {"rows": ["abcdef"]},
    });
    scene.add(1, spec(put), ms(0)).unwrap();
    let shown = show(&mut scene, &mock, &base(), 0);
    assert!(scene.take_dirty());
    assert_eq!(show(&mut scene, &mock, &base(), 10), shown);
    assert!(!scene.take_dirty());
    // Same top-left cell, a narrower view: clipped otherwise.
    mock.pane().rect.w = 3;
    assert_ne!(show(&mut scene, &mock, &base(), 20), shown);
    assert!(scene.take_dirty());
}

#[test]
fn a_scroll_is_shown_to_an_effect_at_once() {
    let mut mock = Mock::new();
    let (mut scene, seen) = echo_scene(Looks::Cells);
    let fx = json!({"frame": PANE, "effect": {"name": "echo"}});
    scene.add(1, spec(fx), ms(0)).unwrap();
    scene.tick_on(ms(0), &base(), &mock);
    // Not due: no look, no render.
    scene.take_dirty();
    scene.tick_on(ms(10), &base(), &mock);
    assert_eq!(seen.lock().unwrap().looks, 1);
    assert!(!scene.take_dirty());
    // The app scrolls: looked at and drawn in the same tick; the pace
    // of the effect is kept.
    mock.pane().origin = FramePos { x: 0, y: 3 };
    scene.tick_on(ms(20), &base(), &mock);
    assert_eq!(seen.lock().unwrap().looks, 2);
    assert_eq!(seen.lock().unwrap().origin, (0, 3));
    // It drew what it had drawn: nothing to repaint.
    assert!(!scene.take_dirty());
    assert_eq!(scene.next_wake(), Some(ms(50)));
    // Without the screen an effect is shown nothing.
    scene.tick(ms(50), &mock);
    assert_eq!(seen.lock().unwrap().looks, 2);
}

fn heat_of(cols: u16, rows: u16, hot: &[(u16, u16)]) -> HeatView {
    let n = cols as usize * rows as usize;
    let mut heat = HeatView {
        cols,
        rows,
        safe: vec![1.0; n],
        activity: vec![0.0; n],
        occupancy: vec![0.0; n],
        still: vec![30.0; n],
        class: vec![HeatClass::Free; n],
    };
    for (x, y) in hot {
        heat.class[*y as usize * cols as usize + *x as usize] = HeatClass::Hot;
    }
    heat
}

#[test]
fn an_effect_is_shown_the_heat_when_it_asks() {
    let mut mock = Mock::new();
    mock.heat = Some(heat_of(10, 4, &[(2, 1), (9, 3)]));
    // Not asked: not given.
    let (mut scene, seen) = echo_scene(Looks::Cells);
    let fx = json!({"frame": PANE, "effect": {"name": "echo"}});
    scene.add(1, spec(fx.clone()), ms(0)).unwrap();
    scene.tick_on(ms(0), &base(), &mock);
    assert_eq!(seen.lock().unwrap().hot, []);
    // Asked: the cells of the view, in canvas cells.
    let (mut scene, seen) = echo_scene(Looks::Heat);
    scene.add(1, spec(fx), ms(0)).unwrap();
    scene.tick_on(ms(0), &base(), &mock);
    assert_eq!(seen.lock().unwrap().hot, [(2, 1), (9, 3)]);
    // Read again after 200 ms, not before.
    mock.heat = Some(heat_of(10, 4, &[]));
    scene.tick_on(ms(100), &base(), &mock);
    assert_eq!(seen.lock().unwrap().hot, [(2, 1), (9, 3)]);
    scene.tick_on(ms(200), &base(), &mock);
    assert_eq!(seen.lock().unwrap().hot, []);
    // A canvas smaller than the view: its own cells.
    mock.heat = Some(heat_of(10, 4, &[(2, 1), (9, 3)]));
    let (mut scene, seen) = echo_scene(Looks::Heat);
    let fx = json!({"frame": PANE, "size": [3, 2], "anchor": {"at": [1, 1]},
        "effect": {"name": "echo"}});
    scene.add(1, spec(fx), ms(0)).unwrap();
    scene.tick_on(ms(0), &base(), &mock);
    assert_eq!(seen.lock().unwrap().hot, [(1, 0)]);
}

#[test]
fn effects_leave_nothing_behind() {
    let mock = Mock::new();
    for (name, params) in [
        ("confetti", json!({"duration_ms": 600})),
        ("sparkle", json!({"duration_ms": 600, "count": 8})),
    ] {
        let mut scene = Scene::new();
        scene
            .add(
                1,
                spec(json!({"effect": {"name": name, "params": params}})),
                ms(0),
            )
            .unwrap();
        let mut seen = 0;
        let mut t = 0;
        while !scene.is_empty() {
            let rows = show(&mut scene, &mock, &base(), t);
            seen += rows.iter().filter(|r| !r.is_empty()).count();
            // The scene asks to be woken later, at animation rate.
            if !scene.is_empty() {
                let wake = scene.next_wake().expect(name);
                assert!(wake > ms(t) && wake <= ms(t + 250), "{name}: {wake:?}");
            }
            t += 33;
            assert!(t < 3000, "{name} never ends");
        }
        assert!(seen > 0, "{name} drew nothing");
        assert!(scene.next_wake().is_none());
        assert_eq!(scene.compose(&base(), &mock), base(), "{name} left cells");
    }
}

#[test]
fn sparkle_twinkles_in_place() {
    let mock = Mock::new();
    let mut scene = Scene::new();
    let p = json!({"count": 3, "life_ms": 700, "seed": 5});
    scene
        .add(
            1,
            spec(json!({"effect": {"name": "sparkle", "params": p}, "blend": "behind"})),
            ms(0),
        )
        .unwrap();
    // `behind`: text keeps its cells.
    let mut under = base();
    for row in 0..6 {
        for col in 0..20 {
            if (col + row) % 2 == 0 {
                under.put(col, row, Cell::narrow("#", Style::default()));
            }
        }
    }
    let glyphs = |rows: &[String]| -> Vec<char> {
        rows.iter()
            .flat_map(|r| r.chars())
            .filter(|c| !matches!(c, ' ' | '#'))
            .collect()
    };
    let mut kinds = std::collections::BTreeSet::new();
    for t in (0..4000).step_by(50) {
        scene.tick(ms(t), &mock);
        let out = scene.compose(&under, &mock);
        for row in 0..6 {
            for col in 0..20 {
                if (col + row) % 2 == 0 {
                    assert_eq!(out.cell(col, row).text, "#");
                }
            }
        }
        let g = glyphs(&out.text());
        assert!(g.len() <= 3);
        kinds.extend(g);
    }
    // It runs until removed, and goes through its shapes.
    assert!(!scene.is_empty());
    assert!(kinds.contains(&'✦') && kinds.contains(&'·'), "{kinds:?}");
    assert!(sparkle(&json!({"colors": []})).is_err());
}
