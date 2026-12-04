// SPDX-License-Identifier: GPL-3.0-or-later
//! Steps of motion, grids, a composition kept across frames, caps.

use super::*;

/// Draws `n` glyphs a row apart; the same ones while `still`.
struct Dots {
    n: u16,
    still: bool,
    renders: u32,
}

impl Effect for Dots {
    fn render(&mut self, _t: Duration, canvas: &mut Canvas) -> bool {
        self.renders += 1;
        let shift = if self.still {
            0
        } else {
            self.renders as i32 % 2
        };
        for i in 0..self.n as i32 {
            canvas.put(
                i * 3 + shift,
                i % canvas.height().max(1) as i32,
                "*",
                &StyleSpec::default(),
            );
        }
        true
    }

    fn period(&self) -> Duration {
        Duration::from_millis(10)
    }
}

fn dots_scene(n: u16, still: bool) -> Scene {
    let mut scene = Scene::new();
    scene.register_effect(
        "dots",
        Box::new(move |_| {
            Ok(Box::new(Dots {
                n,
                still,
                renders: 0,
            }))
        }),
    );
    scene
        .add(1, spec(json!({"effect": {"name": "dots"}})), ms(0))
        .unwrap();
    scene
}

/// An effect that draws the picture it drew leaves the scene clean; the
/// canvas is cleared of the last picture whatever was drawn.
#[test]
fn an_effect_that_draws_the_same_is_not_dirty() {
    let mock = Mock::new();
    let grid = base();
    for (still, n) in [(true, 3), (false, 3), (true, 60), (false, 60)] {
        let mut scene = dots_scene(n, still);
        let mut seen = Vec::new();
        for k in 0..6 {
            scene.tick_on(ms(k * 10), &grid, &mock);
            let dirty = scene.take_dirty();
            assert_eq!(dirty, k == 0 || !still, "still {still}, {n} dots, tick {k}");
            let rows = scene.compose(&grid, &mock).text();
            let stars = rows
                .iter()
                .flat_map(|r| r.chars())
                .filter(|c| *c == '*')
                .count();
            seen.push((rows, stars));
        }
        // Nothing of an earlier picture stays on the canvas.
        assert!(
            seen.iter().all(|(_, stars)| *stars == seen[0].1),
            "{seen:?}"
        );
        assert_eq!(seen[0].0 == seen[1].0, still);
        assert_eq!(seen[1].0, seen[3].0);
    }
}

/// Cost of the tick of an effect that draws 50 cells of 300x80, best of
/// 25 rounds. `cargo test --release -p ptyrc-core cost_effect -- --ignored
/// --nocapture`.
#[test]
#[ignore = "timing"]
fn cost_effect_tick_300x80() {
    let mock = Mock {
        infos: vec![surface(RAW, Rect::new(0, 0, 300, 80), (0, 0))],
        ..Mock::new()
    };
    let grid = Grid::new(300, 80);
    let mut scene = dots_scene(50, false);
    let mut k = 0;
    let best = (0..25)
        .map(|_| {
            let start = std::time::Instant::now();
            for _ in 0..20 {
                k += 10;
                scene.tick_on(ms(k), &grid, &mock);
            }
            start.elapsed().as_secs_f64() * 1e6 / 20.0
        })
        .fold(f64::MAX, f64::min);
    println!("  effect tick, 50 cells of 300x80: {best:.1} us");
}

/// Sprites with a `motion` move together, 30 times a second, however
/// often the scene is ticked: a tick between two steps repaints nothing.
#[test]
fn what_moves_changes_at_the_steps_only() {
    let mock = Mock::new();
    let mut scene = Scene::new();
    // Particles: frames and lifetimes of their own, out of phase.
    for (i, at) in [0u64, 7, 19, 23].into_iter().enumerate() {
        let sprite = json!({
            "frames": [{"rows": ["o"], "ms": 40 + 9 * i}, {"rows": ["."], "ms": 31}],
            "loop": true, "ttl_ms": 500 + 77 * i,
            "motion": {"vx": 1.0 + i as f64, "ay": 9.0},
        });
        scene.add(1, spec(sprite), ms(at)).unwrap();
    }
    scene.tick(ms(23), &mock);
    scene.take_dirty();
    let (mut now, mut ticks, mut repaints) = (ms(23), 0, 0);
    while let Some(wake) = scene.next_wake() {
        assert!(wake > now, "{wake:?} at {now:?}");
        now = wake;
        scene.tick(now, &mock);
        ticks += 1;
        repaints += scene.take_dirty() as u32;
    }
    // All gone, each at the first step past its end.
    assert!(scene.is_empty());
    assert!(now >= ms(23 + 500 + 77 * 3) && now < ms(23 + 500 + 77 * 3) + MOTION_STEP);
    assert!((22..=24).contains(&ticks), "{ticks} ticks");
    assert!(repaints <= ticks);
    // At rest a sprite keeps its own times.
    let sprite = json!({
        "frames": [{"rows": ["o"], "ms": 40}, {"rows": ["."], "ms": 31}],
        "motion": {"vx": 0.0},
    });
    scene.add(1, spec(sprite), now).unwrap();
    scene.tick(now, &mock);
    assert_eq!(scene.next_wake(), Some(now + ms(40)));
}

#[test]
fn animations_at_rest_end_their_frames_together() {
    let mock = Mock::new();
    let mut scene = Scene::new();
    // Alone, an animation is woken at the end of each frame.
    let frames = json!([{"rows": ["o"], "ms": 40}, {"rows": ["."], "ms": 31}]);
    scene
        .add(1, spec(json!({"frames": frames, "loop": true})), ms(0))
        .unwrap();
    scene.tick(ms(0), &mock);
    for end in [40, 71, 111, 142] {
        assert_eq!(scene.next_wake(), Some(ms(end)));
        scene.tick(ms(end), &mock);
        assert!(scene.take_dirty());
    }
    // Many, out of phase: a wake half a step after the last at the soonest.
    for i in 0..40u64 {
        let now = ms(142 + i);
        scene
            .add(
                1,
                spec(json!({"frames": frames, "loop": true, "ttl_ms": 900 + i})),
                now,
            )
            .unwrap();
        scene.tick(now, &mock);
    }
    let (mut now, mut ticks) = (ms(181), 0);
    while now < ms(1181) {
        let wake = scene.next_wake().unwrap();
        assert!(wake > now, "{wake:?} at {now:?}");
        now = wake;
        scene.tick(now, &mock);
        ticks += 1;
    }
    assert!((50..=61).contains(&ticks), "{ticks} ticks in a second");
    assert_eq!(scene.list().len(), 1);
    // A tick that comes sooner ends what is due.
    let brief = json!({"content": {"rows": ["x"]}, "ttl_ms": 3});
    scene.add(1, spec(brief), now).unwrap();
    scene.tick(now + ms(3), &mock);
    assert_eq!(scene.list().len(), 1);
}

#[test]
fn motions_share_one_clock() {
    let mock = Mock::new();
    let mut scene = Scene::new();
    for (i, at) in [0u64, 7, 19].into_iter().enumerate() {
        let v = 40.0 + 20.0 * i as f64;
        let sprite = json!({"content": {"rows": ["o"]}, "motion": {"vx": v, "bounce": true}});
        scene.add(1, spec(sprite), ms(at)).unwrap();
    }
    scene.tick(ms(20), &mock);
    scene.take_dirty();
    let mut repaints = 0;
    for t in (21..=1020).step_by(3) {
        scene.tick(ms(t), &mock);
        let wake = scene.next_wake().unwrap();
        assert!(
            wake > ms(t) && wake <= ms(t) + MOTION_STEP,
            "{wake:?} at {t}"
        );
        repaints += scene.take_dirty() as u32;
    }
    assert!(
        (25..=31).contains(&repaints),
        "{repaints} repaints in a second"
    );
}

/// A row of `content.grid`: 16-byte cells, base64.
fn grid_row(cells: &[(u32, [u8; 4], [u8; 4], u16)]) -> String {
    let mut bytes = Vec::new();
    for &(v, fg, bg, attrs) in cells {
        bytes.extend(v.to_le_bytes());
        bytes.extend(fg);
        bytes.extend(bg);
        bytes.extend(attrs.to_le_bytes());
        bytes.extend([0, 0]);
    }
    let mut s = String::new();
    grid::encode(&bytes, &mut s);
    s
}

#[test]
fn grid_content_and_rows() {
    let mock = Mock::new();
    let mut base = base();
    for x in 0..20 {
        base.put(x, 0, Cell::narrow("=", Style::default()));
        base.put(x, 1, Cell::narrow("=", Style::default()));
    }
    let none = [0; 4];
    let red = [2, 1, 0, 0];
    let rgb = [3, 1, 2, 3];
    // A hole, a space without bg (a hole), a space with bg, a control
    // character (a space, no bg: a hole), a wide glyph and the cell it
    // covers, a combining mark (a space), a hidden one (a hole), a wide
    // glyph in the last column (a space).
    let row0 = grid_row(&[
        (0, red, red, 0),
        ('a' as u32, red, none, 1 | 16),
        (' ' as u32, none, none, 0),
        (' ' as u32, none, rgb, 0),
        (0x1b, red, none, 0),
        ('世' as u32, none, none, 0),
        ('x' as u32, none, none, 0),
        (0x301, none, none, 0),
        (0x202e, none, none, 0),
        (0xD800, none, rgb, 0),
        ('界' as u32, none, none, 0),
    ]);
    let row1 = grid_row(&[('b' as u32, none, none, 0)]);
    let mut scene = Scene::new();
    let id = scene
        .add(
            1,
            spec(json!({"anchor": {"at": [0, 0]}, "content": {"grid": [row0, row1]}, "layer": "front"})),
            ms(0),
        )
        .unwrap();
    scene.tick(ms(0), &mock);
    let out = scene.compose(&base, &mock);
    assert_eq!(out.row_text(0), "=a= =世== ==========");
    assert_eq!(out.row_text(1), "b===================");
    let a = out.cell(1, 0).style;
    assert_eq!(a.fg, Color::Indexed(1));
    assert!(a.attrs.contains(Attrs::BOLD | Attrs::INVERSE));
    assert_eq!(out.cell(3, 0).style.bg, Color::Rgb(1, 2, 3));
    assert_eq!(out.cell(5, 0).width, 2);

    // A row alone: the other kept; a short row leaves holes.
    let patch = |v| serde_json::from_value::<SpritePatch>(v).unwrap();
    let row = grid_row(&[('c' as u32, none, none, 0), ('d' as u32, none, none, 0)]);
    scene
        .update(id, patch(json!({"rows": {"0": row}})), ms(10))
        .unwrap();
    scene.tick(ms(10), &mock);
    let out = scene.compose(&base, &mock);
    assert_eq!(out.row_text(0), "cd==================");
    assert_eq!(out.row_text(1), "b===================");

    // Refused, nothing applied: past the last row, wider, not base64,
    // with content.
    let wide = grid_row(&[('e' as u32, none, none, 0); 12]);
    for bad in [
        json!({"rows": {"2": row1.clone()}}),
        json!({"rows": {"0": wide}}),
        json!({"rows": {"0": "AAA"}}),
        json!({"rows": {"1": row1.clone()}, "content": {"rows": ["z"]}}),
        json!({"rows": {"0": row1.clone(), "9": row1.clone()}}),
    ] {
        let err = scene.update(id, patch(bad.clone()), ms(20)).unwrap_err();
        assert_eq!(err.code(), "bad-params", "{bad}");
    }
    scene.tick(ms(20), &mock);
    assert_eq!(
        scene.compose(&base, &mock).row_text(0),
        "cd=================="
    );

    // Only a sprite showing a content takes rows.
    let anim = scene
        .add(
            1,
            spec(json!({"frames": [{"rows": ["a"]}, {"rows": ["b"]}]})),
            ms(0),
        )
        .unwrap();
    let err = scene.update(anim, patch(json!({"rows": {"0": row1}})), ms(20));
    assert_eq!(err.unwrap_err().code(), "bad-params");
    // Exclusive with rows and cells.
    let both = spec(json!({"content": {"grid": [], "rows": ["a"]}}));
    assert_eq!(scene.add(1, both, ms(0)).unwrap_err().code(), "bad-params");
}

/// A composition kept across frames (`compose_with`) equals a whole one
/// after any sequence of edits: of the scene, the app grid, the frames,
/// the cursor, the host colours, the clock.
#[test]
fn kept_compose_equals_whole() {
    let seed = std::cell::Cell::new(0x2545_f491_4f6c_dd1du64);
    let rnd = |n: u64| {
        let mut s = seed.get();
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        seed.set(s);
        s % n
    };
    let texts = [
        "ab",
        "世x",
        "  z ",
        "e\u{301}f",
        "█▓",
        "",
        "x\u{7}y",
        "界界界",
    ];
    let colors = ["red", "#102030", "default", "blue"];
    for round in 0..24 {
        let mut mock = Mock::new();
        let mut grid = Grid::new(20, 6);
        let mut scene = Scene::new();
        let mut kept = Composer::new();
        let mut ids: Vec<SpriteId> = Vec::new();
        let mut now = 0u64;
        for step in 0..300 {
            let style = || {
                let mut s = serde_json::Map::new();
                if rnd(2) == 0 {
                    s.insert("fg".into(), colors[rnd(4) as usize].into());
                }
                if rnd(2) == 0 {
                    s.insert("bg".into(), colors[rnd(4) as usize].into());
                }
                if rnd(4) == 0 {
                    s.insert("inverse".into(), true.into());
                }
                serde_json::Value::Object(s)
            };
            let content = || match rnd(3) {
                0 => json!({"rows": [texts[rnd(8) as usize], texts[rnd(8) as usize]],
                            "opaque": rnd(2) == 0}),
                1 => json!({"cells": [[{"t": texts[rnd(8) as usize], "style": style()}],
                                      [{"t": texts[rnd(8) as usize]}]]}),
                _ => {
                    let mut rows = Vec::new();
                    for _ in 0..1 + rnd(3) {
                        let mut b = vec![0u8; (1 + rnd(5) as usize) * grid::CELL];
                        for c in b.chunks_exact_mut(grid::CELL) {
                            let v = [0, 0x41, 0x20, 0x4e16, 0x301, 7][rnd(6) as usize] as u32;
                            c[..4].copy_from_slice(&v.to_le_bytes());
                            c[4] = rnd(4) as u8;
                            c[5] = rnd(256) as u8;
                            c[8] = rnd(4) as u8;
                            c[9] = rnd(256) as u8;
                            c[12] = rnd(32) as u8;
                        }
                        let mut s = String::new();
                        grid::encode_row(&b, rnd(2) == 0, &mut s);
                        rows.push(s);
                    }
                    json!({"grid": rows, "opaque": rnd(2) == 0})
                }
            };
            let place = || {
                let mut v = serde_json::Map::new();
                let at = [rnd(24) as i64 - 3, rnd(9) as i64 - 3];
                v.insert(
                    "anchor".into(),
                    match rnd(4) {
                        0 => json!({"at": at, "space": "view"}),
                        1 => json!({"cursor": {"dx": at[0] % 3, "dy": at[1] % 2}}),
                        _ => json!({"at": at}),
                    },
                );
                v.insert(
                    "frame".into(),
                    if rnd(2) == 0 {
                        json!("raw")
                    } else {
                        json!(PANE)
                    },
                );
                v.insert("layer".into(), [-2, -1, 1, 2][rnd(4) as usize].into());
                v.insert("z".into(), (rnd(3) as i32).into());
                if rnd(3) == 0 {
                    v.insert("blend".into(), "tint".into());
                }
                if rnd(3) == 0 {
                    v.insert("alpha".into(), 0.5.into());
                }
                if rnd(6) == 0 {
                    v.insert("panel".into(), "blue".into());
                }
                v
            };
            match rnd(14) {
                0 | 1 => {
                    let mut v = place();
                    if rnd(5) == 0 {
                        // Frames of one size: only the clock tells.
                        v.insert(
                            "frames".into(),
                            json!([{"rows": ["ab", "c "], "ms": 30},
                                   {"rows": ["xy", "z "], "ms": 50}]),
                        );
                    } else if rnd(5) == 0 {
                        v.insert("frames".into(), json!([content(), content()]));
                    } else if rnd(6) == 0 {
                        v.insert("effect".into(), json!({"name": "sparkle"}));
                        v.insert("size".into(), json!([4, 2]));
                    } else {
                        v.insert("content".into(), content());
                    }
                    if rnd(5) == 0 {
                        v.insert("ttl_ms".into(), (rnd(200) + 1).into());
                    }
                    if rnd(6) == 0 {
                        v.insert(
                            "motion".into(),
                            json!({"vx": 20.0, "vy": 10.0, "bounce": true}),
                        );
                    }
                    let owner = rnd(2) + 1;
                    if let Ok(id) = scene.add(owner, spec(serde_json::Value::Object(v)), ms(now)) {
                        ids.push(id);
                    }
                }
                2 | 3 if !ids.is_empty() => {
                    let id = ids[rnd(ids.len() as u64) as usize];
                    let mut v = serde_json::Map::new();
                    match rnd(4) {
                        0 => v = place(),
                        1 => {
                            v.insert("content".into(), content());
                        }
                        _ => {
                            let mut b = vec![0u8; (1 + rnd(3) as usize) * grid::CELL];
                            for c in b.chunks_exact_mut(grid::CELL) {
                                c[0] = [0, b'q', b' '][rnd(3) as usize];
                                c[4] = 3;
                                c[5] = rnd(256) as u8;
                            }
                            let mut s = String::new();
                            grid::encode_row(&b, true, &mut s);
                            v.insert("rows".into(), json!({rnd(2).to_string(): s}));
                        }
                    }
                    let patch: SpritePatch = serde_json::from_value(v.into()).unwrap();
                    let _ = scene.update(id, patch, ms(now));
                }
                4 if !ids.is_empty() => {
                    let id = ids.swap_remove(rnd(ids.len() as u64) as usize);
                    scene.remove(id);
                }
                5 => {
                    let text = texts[rnd(8) as usize];
                    let (x, y) = (rnd(20) as u16, rnd(6) as u16);
                    let st = Style {
                        bg: [Color::Default, Color::Indexed(4), Color::Rgb(1, 2, 3)]
                            [rnd(3) as usize],
                        attrs: {
                            let mut a = Attrs::default();
                            if rnd(4) == 0 {
                                a.insert(Attrs::INVERSE);
                            }
                            a
                        },
                        ..Style::default()
                    };
                    let mut col = x;
                    for ch in text.chars().filter(|c| !c.is_control()) {
                        let w = ptyrc_vt::char_width(ch) as u8;
                        if w > 0 && col < 20 {
                            grid.put(col, y, Cell::glyph(ch, w, st));
                            col += w as u16;
                        }
                    }
                }
                6 => grid.scroll_up(0, 6, 1, &Cell::default()),
                7 => mock.cursor = (rnd(20) as u16, rnd(6) as u16),
                8 => {
                    let pane = mock.pane();
                    match rnd(3) {
                        0 => pane.origin.y += rnd(3) as i64 - 1,
                        1 => pane.rect = Rect::new(rnd(12) as u16, rnd(3) as u16, 8, 3),
                        _ => pane.usable = !pane.usable,
                    }
                }
                9 => {
                    let owner = rnd(2) + 1;
                    let hidden = scene.owner_hidden(owner);
                    scene.hide_owner(owner, !hidden, ms(now));
                }
                10 if rnd(8) == 0 => scene.set_host_colors(HostColors {
                    fg: [rnd(256) as u8, 1, 2],
                    bg: [3, rnd(256) as u8, 5],
                }),
                11 if rnd(10) == 0 => {
                    scene.clear(Some(rnd(2) + 1));
                }
                _ => {}
            }
            now += rnd(50);
            if rnd(3) > 0 {
                scene.tick_on(ms(now), &grid, &mock);
            }
            let whole = scene.compose(&grid, &mock);
            let again = scene.compose_with(&grid, &mock, &mut kept);
            assert!(
                *again == whole,
                "round {round}, step {step}:\n{:?}\n{:?}",
                again.text(),
                whole.text()
            );
        }
    }
}

/// What changed is composed again, and no more.
#[test]
fn kept_compose_redoes_the_rows_that_changed() {
    let mock = Mock::new();
    let mut grid = Grid::new(20, 6);
    let mut scene = Scene::new();
    let mut kept = Composer::new();
    let row = |c: u8| {
        let mut b = vec![0u8; 4 * grid::CELL];
        b.chunks_exact_mut(grid::CELL).for_each(|cell| cell[0] = c);
        let mut s = String::new();
        grid::encode_row(&b, false, &mut s);
        s
    };
    let content = json!({"grid": [row(b'a'), row(b'b'), row(b'c')]});
    let id = scene
        .add(
            1,
            spec(json!({"anchor": {"at": [2, 1]}, "frame": "raw", "content": content})),
            ms(0),
        )
        .unwrap();
    let mut step = |scene: &mut Scene, grid: &Grid| {
        scene.tick_on(ms(0), grid, &mock);
        scene.compose_with(grid, &mock, &mut kept);
        assert!(*kept.grid() == scene.compose(grid, &mock));
        kept.recomposed()
    };
    assert_eq!(step(&mut scene, &grid), 6);
    assert_eq!(step(&mut scene, &grid), 0);
    let patch = serde_json::from_value(json!({"rows": {"1": row(b'x')}})).unwrap();
    scene.update(id, patch, ms(0)).unwrap();
    assert_eq!(step(&mut scene, &grid), 1);
    assert_eq!(scene.compose(&grid, &mock).row_text(2).trim_end(), "  xxxx");
    grid.put(0, 5, Cell::narrow("q", Style::default()));
    assert_eq!(step(&mut scene, &grid), 1);
    // Moved: where it was and where it is.
    let patch = serde_json::from_value(json!({"anchor": {"at": [2, 2]}})).unwrap();
    scene.update(id, patch, ms(0)).unwrap();
    assert_eq!(step(&mut scene, &grid), 4);
    scene.remove(id);
    assert_eq!(step(&mut scene, &grid), 3);
}

/// A sprite holds `MAX_CELLS` at most: width times height, the widest
/// row setting the width.
#[test]
fn sprite_cells_are_capped() {
    let mut scene = Scene::new();
    let long = "x".repeat(4096);
    let mut rows = vec![String::new(); 256];
    rows[0] = long.clone();
    scene
        .add(1, spec(json!({"content": {"rows": rows}})), ms(0))
        .unwrap();
    rows.push(String::new());
    let e = scene
        .add(1, spec(json!({"content": {"rows": rows}})), ms(0))
        .unwrap_err();
    assert!(e.to_string().contains("4096x257 is 1052672 cells"), "{e}");
    // Repeats: a few bytes a row, a large canvas.
    let mut cell = vec![0u8; grid::CELL];
    cell[0] = b'x';
    cell[14..16].copy_from_slice(&4095u16.to_le_bytes());
    let mut one = String::new();
    grid::encode(&cell, &mut one);
    let rows = vec![one; 60_000];
    let e = scene
        .add(1, spec(json!({"content": {"grid": rows}})), ms(0))
        .unwrap_err();
    assert!(e.to_string().contains("over 1048576 a sprite"), "{e}");
    let e = scene.add(
        1,
        spec(json!({"content": {"cells": [[{"t": long}], [], [], []]}, "frames": null})),
        ms(0),
    );
    assert!(e.is_ok());
    let e = scene
        .add(
            1,
            spec(json!({"effect": {"name": "sparkle"}, "size": [4096, 4096]})),
            ms(0),
        )
        .unwrap_err();
    assert!(e.to_string().starts_with("size: 4096x4096"), "{e}");
}

#[test]
fn composed_with_the_sprites_of_some_owners() {
    let mock = Mock::new();
    let mut scene = Scene::new();
    for (owner, x, row) in [(1, 0, "aa"), (2, 4, "bb")] {
        let s = spec(json!({"anchor": {"at": [x, 0]}, "content": {"rows": [row]}}));
        scene.add(owner, s, ms(0)).unwrap();
    }
    show(&mut scene, &mock, &base(), 0);
    assert!(scene.compose(&base(), &mock).text()[0].starts_with("aa  bb"));
    assert!(scene.compose_of(&base(), &mock, &[2]).text()[0].starts_with("    bb"));
    assert!(!scene.compose_of(&base(), &mock, &[]).text()[0].contains('a'));
}
