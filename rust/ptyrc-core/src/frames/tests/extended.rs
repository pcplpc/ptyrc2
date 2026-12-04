// SPDX-License-Identifier: GPL-3.0-or-later
//! The raw and the extended frame.

use super::*;

// -- raw frame ---------------------------------------------------------

#[test]
fn raw_frame_text_find_cursor() {
    let mut s = Sim::new();
    let g = Grid::from_lines(COLS, &["hello world", "a flower here", "Flower again"]);
    s.cursor = (3, 1);
    s.feed(&g, 0);
    assert_eq!(
        s.f.text(RAW, 0, 4),
        vec!["hello world", "a flower here", "Flower again", ""]
    );
    let m = s.f.find(RAW, &lit("flower"), false);
    assert_eq!(m.len(), 1);
    assert_eq!(
        (m[0].x, m[0].y, m[0].len, m[0].screen),
        (2, 1, 6, Some((2, 1)))
    );
    let q = TextQuery {
        pattern: "f.ower".into(),
        regex: true,
        ignore_case: true,
    };
    assert_eq!(s.f.find(RAW, &q, false).len(), 2);
    assert!(
        s.f.try_find(
            RAW,
            &TextQuery {
                pattern: "(".into(),
                regex: true,
                ignore_case: false
            },
            false
        )
        .is_err()
    );
    assert_eq!(s.f.cursor(), (3, 1));
    s.cursor = (5, 2);
    s.feed(&g, 10);
    let t = s.f.cursor_trail();
    assert_eq!(t.len(), 2);
    assert_eq!(
        (t[1].col, t[1].row, t[1].at),
        (5, 2, Duration::from_millis(10))
    );
    // Raw is usable 250 ms after the first screen (a resize).
    assert!(!s.f.info(RAW).unwrap().usable);
    s.idle(300);
    assert!(s.f.info(RAW).unwrap().usable);
    s.alt = true;
    s.feed(&g, 10);
    assert!(!s.f.info(RAW).unwrap().usable);
    s.idle(300);
    assert!(s.f.info(RAW).unwrap().usable);
}

#[test]
fn wide_glyph_columns() {
    let mut s = Sim::new();
    let mut g = Grid::new(COLS, 3);
    g.put(0, 0, Cell::wide("世", Style::default()));
    g.put(2, 0, Cell::wide("界", Style::default()));
    put(&mut g, 4, 0, " flower");
    s.feed(&g, 0);
    let m = s.f.find(RAW, &lit("flower"), false);
    assert_eq!((m[0].x, m[0].len), (5, 6));
    let m = s.f.find(RAW, &lit("界"), false);
    assert_eq!((m[0].x, m[0].len), (2, 2));
    // A match ending the text on a wide glyph.
    let mut g = Grid::new(COLS, 3);
    put(&mut g, 0, 0, "ab");
    g.put(2, 0, Cell::wide("世", Style::default()));
    g.put(4, 0, Cell::wide("界", Style::default()));
    s.feed(&g, 10);
    let m = s.f.find(RAW, &lit("b世界"), false);
    assert_eq!((m[0].x, m[0].len), (1, 5));
}

// -- extended frame ----------------------------------------------------

#[test]
fn scroll_by_one_and_back() {
    let d = doc(200);
    let mut s = Sim::new();
    s.settle(&view(&d, 0, 20, &[]));
    let id = s.pane().id;
    assert_eq!(s.pane().origin, [0, 0]);
    for top in 1..=30 {
        let ev = s.feed(&view(&d, top, 20, &[]), 30);
        assert!(
            ev.contains(&FrameEvent::Scroll {
                frame: id,
                dx: 0,
                dy: 1
            }),
            "{top}: {ev:?}"
        );
        assert_eq!(s.pane().origin, [0, top as i64]);
    }
    for top in (0..30).rev() {
        s.feed(&view(&d, top, 20, &[]), 30);
        assert_eq!(s.pane().origin, [0, top as i64]);
    }
    assert_eq!(s.pane().id, id);
    assert!(s.pane().usable);
    s.idle(500);
    // Everything seen is remembered.
    let text = s.f.text(id, 0, 50);
    assert_eq!(text, d[..50].to_vec());
    assert_eq!(s.pane().extent, [0, 49]);
}

#[test]
fn half_pages_and_jumps_return_to_the_same_rows() {
    let d = doc(400);
    let mut s = Sim::new();
    s.settle(&view(&d, 0, 20, &[]));
    let id = s.pane().id;
    for top in [10, 20, 30, 40, 30, 20] {
        s.feed(&view(&d, top, 20, &[]), 200);
        assert_eq!(s.pane().origin[1], top as i64);
    }
    s.idle(300);
    // A jump to rows never seen: an island far away.
    let ev = s.feed(&view(&d, 300, 20, &[]), 200);
    assert!(ev.contains(&FrameEvent::Jump { frame: id }), "{ev:?}");
    let far = s.pane().origin[1];
    assert!(far >= ext::ISLAND_GAP);
    s.idle(300);
    // And back: the rows are recognised.
    let ev = s.feed(&view(&d, 25, 20, &[]), 200);
    assert!(ev.contains(&FrameEvent::Jump { frame: id }), "{ev:?}");
    assert_eq!(s.pane().origin[1], 25);
    // Forth again: the island too.
    s.feed(&view(&d, 300, 20, &[]), 200);
    assert_eq!(s.pane().origin[1], far);
    assert_eq!(s.pane().id, id);
    assert!(s.pane().usable, "a jump keeps the frame usable");
}

#[test]
fn frame_positions_follow_the_text() {
    let d = doc(100);
    let mut s = Sim::new();
    s.settle(&view(&d, 0, 20, &[]));
    let id = s.pane().id;
    let m = s.f.find(id, &lit("line 0012"), false);
    let pos = FramePos {
        x: m[0].x,
        y: m[0].y,
    };
    assert_eq!(s.f.info(id).unwrap().to_screen(pos), Some((0, 12)));
    s.feed(&view(&d, 5, 20, &[]), 50);
    assert_eq!(s.f.info(id).unwrap().to_screen(pos), Some((0, 7)));
    s.feed(&view(&d, 13, 20, &[]), 50);
    assert_eq!(s.f.info(id).unwrap().to_screen(pos), None);
    // Remembered, not shown.
    s.idle(300);
    let m = s.f.find(id, &lit("line 0012"), true);
    assert_eq!((m.len(), m[0].y, m[0].screen), (1, 12, None));
    assert!(s.f.find(id, &lit("line 0012"), false).is_empty());
    assert_eq!(s.f.at(3, 2), Some((id, FramePos { x: 3, y: 15 })));
}

#[test]
fn status_bar_stays_and_is_learned_as_chrome() {
    let d = doc(200);
    let mut s = Sim::new();
    // A ruler that changes with the position: not a bar, plain text.
    let ruler = |top: usize| format!("{top},1   {}%", top / 2);
    s.settle(&view(&d, 0, 20, &["", &ruler(0)]));
    let id = s.pane().id;
    assert_eq!(s.pane().rect, [0, 0, COLS, 22]);
    for top in 1..=6 {
        s.feed(&view(&d, top, 20, &["", &ruler(top)]), 50);
        assert_eq!(s.pane().origin[1], top as i64, "top {top}");
    }
    assert_eq!(s.pane().rect, [0, 0, COLS, 21], "the ruler row is chrome");
    for top in (0..6).rev() {
        s.feed(&view(&d, top, 20, &["", &ruler(top)]), 50);
        assert_eq!(s.pane().origin[1], top as i64);
    }
    s.idle(300);
    // The ruler never entered the remembered text.
    assert!(s.f.find(id, &lit("%"), true).is_empty());
    assert_eq!(s.f.text(id, 0, 3), d[..3].to_vec());
}

#[test]
fn top_chrome_shifts_origin_not_content() {
    let d = doc(200);
    let mut s = Sim::new();
    let screen = |top: usize| {
        let mut lines: Vec<&str> = vec!["File  Edit  View"];
        lines.extend(d.iter().skip(top).take(15).map(String::as_str));
        Grid::from_lines(COLS, &lines)
    };
    s.settle(&screen(0));
    let id = s.pane().id;
    let pos = {
        let m = s.f.find(id, &lit("line 0007"), false);
        FramePos {
            x: m[0].x,
            y: m[0].y,
        }
    };
    for top in 1..=5 {
        s.feed(&screen(top), 50);
    }
    assert_eq!(s.pane().rect, [0, 1, COLS, 15]);
    assert_eq!(s.f.info(id).unwrap().to_screen(pos), Some((0, 3)));
    let m = s.f.find(id, &lit("line 0007"), false);
    assert_eq!((m[0].x, m[0].y), (pos.x, pos.y));
}

#[test]
fn horizontal_scroll() {
    let pat = "0123456789abcdefghijklmnopqrstuvwxyz".repeat(6);
    let d: Vec<String> = (0..20)
        .map(|i| format!("{}: {}", (b'a' + i as u8) as char, &pat[i * 3..i * 3 + 140]))
        .collect();
    let mut s = Sim::new();
    let screen = |dx: usize| {
        let lines: Vec<String> = d.iter().map(|l| l.chars().skip(dx).collect()).collect();
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        Grid::from_lines(COLS, &refs)
    };
    s.settle(&screen(0));
    let id = s.pane().id;
    let ev = s.feed(&screen(7), 300);
    assert!(
        ev.contains(&FrameEvent::Scroll {
            frame: id,
            dx: 7,
            dy: 0
        }),
        "{ev:?}"
    );
    assert_eq!(s.pane().origin, [7, 0]);
    s.feed(&screen(20), 300);
    assert_eq!(s.pane().origin, [20, 0]);
    s.feed(&screen(3), 300);
    assert_eq!(s.pane().origin, [3, 0]);
    s.idle(300);
    // Both ends of the lines are remembered, at their columns.
    let text = s.f.text(id, 0, 1);
    assert_eq!(text[0], d[0][..80]);
    let m = s.f.find(id, &lit("a: 0123"), true);
    assert_eq!((m[0].x, m[0].screen), (0, None));
}

#[test]
fn splice_insert_and_delete() {
    let d = doc(100);
    let mut s = Sim::new();
    s.settle(&view(&d, 0, 20, &[]));
    let id = s.pane().id;
    // Scroll a little so rows below the view are known.
    s.feed(&view(&d, 5, 20, &[]), 300);
    s.feed(&view(&d, 0, 20, &[]), 300);
    s.idle(300);
    // Two lines inserted after row 7, cursor there.
    let mut e = d.clone();
    e.insert(8, "NEW one".into());
    e.insert(9, "NEW two".into());
    s.cursor = (0, 9);
    let ev = s.feed(&view(&e, 0, 20, &[]), 100);
    assert!(
        ev.contains(&FrameEvent::Shift {
            frame: id,
            from: 8,
            to: i64::MAX - ext::ISLAND_GAP,
            dy: 2
        }),
        "{ev:?}"
    );
    assert_eq!(s.pane().origin, [0, 0]);
    s.idle(300);
    assert_eq!(
        s.f.text(id, 0, 27),
        e[..27].to_vec(),
        "rows below the view moved too"
    );
    // And deleted again.
    s.cursor = (0, 8);
    let ev = s.feed(&view(&d, 0, 20, &[]), 100);
    assert!(
        ev.iter()
            .any(|x| matches!(x, FrameEvent::Shift { dy: -2, .. })),
        "{ev:?}"
    );
    s.idle(300);
    assert_eq!(s.f.text(id, 0, 25), d[..25].to_vec());
    // An edit in place is no splice.
    let mut e = d.clone();
    e[3] = "changed".into();
    e[4] = "changed too".into();
    let ev = s.feed(&view(&e, 0, 20, &[]), 100);
    assert!(ev.is_empty(), "{ev:?}");
    s.idle(300);
    assert_eq!(s.f.text(id, 3, 5), vec!["changed", "changed too"]);
}

#[test]
fn diagonal_scroll() {
    // Down half a page while the app re-centres sideways.
    let mut seed = 7u64;
    let d: Vec<String> = (0..80)
        .map(|i| {
            let text: String = (0..200)
                .map(|_| {
                    seed = seed
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    (b'a' + ((seed >> 33) % 26) as u8) as char
                })
                .collect();
            format!("{i:02}: {text}")
        })
        .collect();
    let mut s = Sim::new();
    let screen = |top: usize, dx: usize| {
        let lines: Vec<String> = d[top..top + 20]
            .iter()
            .map(|l| l.chars().skip(dx).collect())
            .collect();
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        Grid::from_lines(COLS, &refs)
    };
    s.settle(&screen(0, 40));
    let id = s.pane().id;
    s.feed(&screen(0, 60), 300);
    assert_eq!(s.pane().origin, [20, 0]);
    let ev = s.feed(&screen(10, 35), 300);
    assert!(
        ev.contains(&FrameEvent::Scroll {
            frame: id,
            dx: -25,
            dy: 10
        }),
        "{ev:?}"
    );
    assert_eq!(s.pane().origin, [-5, 10]);
    s.feed(&screen(4, 40), 300);
    assert_eq!(s.pane().origin, [0, 4]);
}

#[test]
fn number_column_under_a_plugin() {
    // The plugin gives top and bottom chrome; the numbers are still left
    // chrome, and toggling them is not a horizontal scroll.
    let d = doc(300);
    let mut s = Sim::with(FrameConfig::default(), vec![Box::new(Fake)]);
    let plain = |top: usize| view(&d[top..], 0, 20, &["FAKE a.txt x"]);
    let nu = |top: usize| {
        let mut lines: Vec<String> = (top..top + 20)
            .map(|i| format!("{:>3} {}", i + 1, d[i]))
            .collect();
        lines.push("FAKE a.txt x".into());
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        Grid::from_lines(COLS, &refs)
    };
    s.settle(&plain(0));
    let id = s.pane().id;
    s.feed(&nu(0), 300);
    assert_eq!(
        (s.pane().rect, s.pane().origin),
        ([4, 0, COLS - 4, 20], [0, 0])
    );
    // A jump is placed by the numbers.
    s.feed(&nu(120), 300);
    assert_eq!(s.pane().origin, [0, 120]);
    s.feed(&nu(0), 300);
    // Numbers off: the same rows, four columns to the left. Taken at
    // once, and not as a horizontal scroll or a jump.
    s.feed(&nu(120), 300);
    s.feed(&plain(120), 300);
    assert_eq!(
        (s.pane().rect, s.pane().origin),
        ([0, 0, COLS, 20], [0, 120])
    );
    s.feed(&plain(0), 300);
    s.feed(&plain(1), 300);
    assert_eq!((s.pane().rect, s.pane().origin), ([0, 0, COLS, 20], [0, 1]));
    s.idle(300);
    assert_eq!(s.f.text(id, 0, 21), d[..21].to_vec());
    assert_eq!(s.f.text(id, 120, 140), d[120..140].to_vec());
}

fn numbered(doc: &[String], top: usize, rows: usize) -> Grid {
    let lines: Vec<String> = doc
        .iter()
        .enumerate()
        .skip(top)
        .take(rows)
        .map(|(i, l)| format!("{:>4} {l}", i + 1))
        .collect();
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    Grid::from_lines(COLS, &refs)
}

#[test]
fn gutter_gives_absolute_rows() {
    let d = doc(5000);
    let mut s = Sim::new();
    s.settle(&numbered(&d, 0, 20));
    let id = s.pane().id;
    // The gutter is left chrome.
    assert_eq!(s.pane().rect, [5, 0, COLS - 5, 20]);
    assert_eq!(s.pane().origin, [0, 0]);
    for top in [3000, 17, 4200, 0] {
        let ev = s.feed(&numbered(&d, top, 20), 300);
        assert_eq!(s.pane().origin, [0, top as i64], "{ev:?}");
        assert_eq!(s.pane().id, id);
    }
    s.idle(300);
    assert_eq!(s.f.text(id, 4205, 4207), d[4205..4207].to_vec());
    assert!(s.f.list().iter().all(|i| i.state != FrameState::Inactive));
    // A line inserted above the view: the rows shown are renumbered.
    s.feed(&numbered(&d, 100, 20), 300);
    s.idle(300);
    let mut e = d.clone();
    e.insert(50, "inserted above".into());
    let ev = s.feed(&numbered(&e, 101, 20), 300);
    assert!(
        ev.iter().any(|x| matches!(
            x,
            FrameEvent::Shift {
                from: 100,
                dy: 1,
                ..
            }
        )),
        "{ev:?}"
    );
    assert_eq!(s.pane().origin, [0, 101]);
}

#[test]
fn islands_merge_when_they_touch() {
    let d = doc(400);
    let mut s = Sim::new();
    s.settle(&view(&d, 0, 20, &[]));
    let id = s.pane().id;
    s.idle(300);
    // Jump to 60: unknown, an island.
    s.feed(&view(&d, 60, 20, &[]), 300);
    let island = s.pane().origin[1];
    assert!(island >= ext::ISLAND_GAP);
    let m = s.f.find(id, &lit("line 0070"), false);
    assert_eq!(m[0].y, island + 10);
    s.idle(300);
    // Scroll up towards the start until both overlap.
    let mut merged = None;
    for top in (5..60).rev() {
        let ev = s.feed(&view(&d, top, 20, &[]), 200);
        if let Some(FrameEvent::Shift { from, to, dy, .. }) =
            ev.iter().find(|e| matches!(e, FrameEvent::Shift { .. }))
        {
            merged = Some((*from, *to, *dy, top));
            break;
        }
    }
    let (from, to, dy, top) = merged.expect("merge");
    assert_eq!(s.pane().origin[1], top as i64);
    assert!(from <= island && to >= island + 19, "{from} {to}");
    assert_eq!(island + dy, 60);
    s.idle(300);
    assert_eq!(s.f.text(id, 0, 80), d[..80].to_vec());
}

#[test]
fn walking_into_an_island_brings_it_home() {
    // The main island keeps its rows; the island met on the way joins it.
    let d = doc(400);
    let mut s = Sim::new();
    s.settle(&view(&d, 0, 20, &[]));
    let id = s.pane().id;
    s.feed(&view(&d, 150, 20, &[]), 300);
    assert!(s.pane().origin[1] >= ext::ISLAND_GAP);
    s.feed(&view(&d, 300, 20, &[]), 300);
    assert!(s.pane().origin[1] >= 2 * ext::ISLAND_GAP);
    // Back to the start, found in the buffer.
    s.feed(&view(&d, 0, 20, &[]), 300);
    assert_eq!(s.pane().origin, [0, 0]);
    for top in (10..=380).step_by(10) {
        s.feed(&view(&d, top, 20, &[]), 200);
        assert_eq!(s.pane().origin, [0, top as i64], "at {top}");
    }
    s.idle(300);
    assert_eq!(s.pane().extent, [0, 399]);
    assert_eq!(s.f.text(id, 0, 400), d);
}

#[test]
fn shell_output_scrolls_with_vt_events() {
    // One prompt line moving up: too little to align by content alone.
    let mut s = Sim::new();
    let mut g = Grid::new(COLS, 10);
    put(&mut g, 0, 9, "$ make");
    s.settle(&g);
    let id = s.pane().id;
    let mut g2 = Grid::new(COLS, 10);
    put(&mut g2, 0, 6, "$ make");
    put(&mut g2, 0, 7, "cc -o a a.c");
    put(&mut g2, 0, 9, "$");
    let ev = s.feed_ev(
        &g2,
        100,
        &[VtEvent::Scroll {
            region: Rect::new(0, 0, COLS, 10),
            dy: -3,
            scrollback: true,
        }],
    );
    assert!(
        ev.contains(&FrameEvent::Scroll {
            frame: id,
            dx: 0,
            dy: 3
        }),
        "{ev:?}"
    );
}

#[test]
fn wiped_pane_keeps_what_was_there() {
    let d = doc(50);
    let mut s = Sim::new();
    s.settle(&view(&d, 0, 20, &[]));
    let id = s.pane().id;
    s.idle(300);
    s.feed(&Grid::new(COLS, 20), 100);
    s.idle(1000);
    assert_eq!(s.pane().id, id);
    assert!(s.pane().origin[1] >= ext::ISLAND_GAP);
    assert_eq!(s.f.text(id, 0, 3), d[..3].to_vec());
}

#[test]
fn islands_are_collected() {
    // A shell cleared again and again: one island per clear, the oldest
    // forgotten; the extent is the island on screen.
    let mut s = Sim::new();
    let page =
        |k: usize| -> Vec<String> { (0..12).map(|i| format!("run {k:02} out {i:02}")).collect() };
    s.settle(&view(&page(0), 0, 20, &[]));
    let id = s.pane().id;
    for k in 1..=12 {
        s.feed(&Grid::new(COLS, 20), 300);
        s.feed(&view(&page(k), 0, 20, &[]), 300);
        s.idle(300);
    }
    let info = s.pane();
    assert_eq!(info.id, id);
    assert_eq!(info.extent[1] - info.extent[0], 19, "{info:?}");
    assert_eq!(info.extent[0], info.origin[1]);
    assert_eq!(s.f.text(id, info.extent[0], info.extent[0] + 12), page(12));
    // The first runs are gone, the last ones are found again.
    assert_eq!(s.f.text(id, 0, 3), vec!["", "", ""]);
    assert!(s.f.find(id, &lit("run 01 out 03"), true).is_empty());
    assert_eq!(s.f.find(id, &lit("run 09 out 03"), true).len(), 1);
    s.feed(&view(&page(9), 0, 20, &[]), 300);
    let back = s.pane().origin[1];
    assert!(back < info.origin[1] && back >= ext::ISLAND_GAP);
}

#[test]
fn island_merge_moves_the_rows_on_screen() {
    // The merge comes before the rows on screen are remembered: the shift
    // covers them all the same, drawings are fixed on them.
    let d = doc(400);
    let mut s = Sim::new();
    s.settle(&view(&d, 0, 20, &[]));
    let id = s.pane().id;
    s.idle(300);
    s.feed(&view(&d, 30, 20, &[]), 300);
    let island = s.pane().origin[1];
    assert!(island >= ext::ISLAND_GAP);
    let mut merged = None;
    for (k, top) in (5..30).rev().enumerate() {
        let ev = s.feed(&view(&d, top, 20, &[]), 20);
        if let Some(FrameEvent::Shift { from, to, dy, .. }) =
            ev.iter().find(|e| matches!(e, FrameEvent::Shift { .. }))
        {
            merged = Some((*from, *to, *dy, k as i64 + 1));
            break;
        }
    }
    let (from, to, dy, steps) = merged.expect("merge");
    // The view was at `island - steps`, twenty rows.
    assert!(
        from <= island - steps && to >= island - steps + 19,
        "{from} {to}"
    );
    assert_eq!(island + dy, 30);
    s.idle(300);
    assert_eq!(s.f.text(id, 0, 50), d[..50].to_vec());
}

#[test]
fn lines_inserted_away_from_the_cursor_are_an_edit() {
    // A splice is believed at the cursor only. Elsewhere the rows are
    // rewritten in place: nothing moves in the frame, the text is right.
    let d = doc(100);
    let mut s = Sim::new();
    s.settle(&view(&d, 0, 20, &[]));
    let id = s.pane().id;
    s.idle(300);
    let mut e = d.clone();
    e.insert(8, "NEW one".into());
    e.insert(9, "NEW two".into());
    s.cursor = (0, 18);
    let ev = s.feed(&view(&e, 0, 20, &[]), 100);
    assert!(
        !ev.iter()
            .any(|x| matches!(x, FrameEvent::Shift { .. } | FrameEvent::Scroll { .. })),
        "{ev:?}"
    );
    assert_eq!(s.pane().origin, [0, 0]);
    s.idle(300);
    assert_eq!(s.f.text(id, 0, 20), e[..20].to_vec());
}

#[test]
fn narrower_pane_keeps_its_frame() {
    // The terminal loses ten columns; the lines fit: same frame, same rows.
    let d = doc(300);
    let mut s = Sim::new();
    s.settle(&view(&d, 40, 20, &[]));
    let id = s.pane().id;
    for top in 41..=50 {
        s.feed(&view(&d, top, 20, &[]), 100);
    }
    s.idle(500);
    let origin = s.pane().origin;
    let lines: Vec<&str> = d[50..70].iter().map(String::as_str).collect();
    let ev = s.feed(&Grid::from_lines(COLS - 10, &lines), 100);
    assert!(ev.contains(&FrameEvent::Attached { frame: id }), "{ev:?}");
    assert_eq!(
        (s.pane().id, s.pane().origin, s.pane().rect),
        (id, origin, [0, 0, COLS - 10, 20])
    );
    s.idle(1600);
    assert!(s.pane().usable);
    let lines: Vec<&str> = d[55..75].iter().map(String::as_str).collect();
    s.feed(&Grid::from_lines(COLS - 10, &lines), 100);
    assert_eq!(s.pane().origin, [origin[0], origin[1] + 5]);
    assert_eq!(s.f.text(id, 0, 2), d[40..42].to_vec());
}

#[test]
fn layout_flaps_under_load() {
    // A border half redrawn every other burst while a pane scrolls: no
    // frame is allocated, the panes resume, the scroll is followed.
    let (a, b, c) = (doc(300), doc(100), doc(100));
    let mut s = Sim::new();
    let screen = |top: usize| tmux(&a[top..], &b, &c, "status");
    s.settle(&screen(0));
    let ids: Vec<_> = s.panes().iter().map(|p| p.id).collect();
    let all = s.f.list().len();
    let mut events = Vec::new();
    for top in 1..=40 {
        let mut broken = screen(top);
        put(&mut broken, 0, 10, &" ".repeat(40));
        events.extend(s.feed(&broken, 20));
        events.extend(s.feed(&screen(top), 20));
    }
    assert!(
        !events.iter().any(|e| matches!(
            e,
            FrameEvent::Added { .. } | FrameEvent::Dropped { .. } | FrameEvent::Layout { .. }
        )),
        "{events:?}"
    );
    assert_eq!(s.f.list().len(), all);
    assert_eq!(s.panes().iter().map(|p| p.id).collect::<Vec<_>>(), ids);
    assert!(s.panes().iter().all(|p| p.usable));
    assert_eq!(s.panes()[0].origin, [0, 40]);
}

#[test]
fn half_drawn_screens_are_not_remembered() {
    let d = doc(50);
    let mut s = Sim::new();
    s.settle(&view(&d, 0, 20, &[]));
    let id = s.pane().id;
    let mut g = view(&d, 0, 20, &[]);
    put(&mut g, 0, 4, "GARBAGE");
    s.feed(&g, 50);
    s.feed(&view(&d, 0, 20, &[]), 50);
    s.idle(500);
    assert!(s.f.find(id, &lit("GARBAGE"), true).is_empty());
}
