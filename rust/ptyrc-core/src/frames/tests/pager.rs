// SPDX-License-Identifier: GPL-3.0-or-later
//! Pagers, monitors, overlays, the wire, the cost.

use super::*;

// -- wire, cost --------------------------------------------------------

#[test]
fn hinted_view_of_another_document_is_another_frame() {
    // The app says "row 0" for both files (a tab switch at the top of
    // each): the first frame is not overwritten, and comes back.
    let a = doc(300);
    let b: Vec<String> = (0..300).map(|i| format!("other {i:04} zzz")).collect();
    let mut s = Sim::with(FrameConfig::default(), vec![Box::new(Fake)]);
    let screen = |d: &[String], top: usize| view(&d[top..], 0, 20, &[&format!("FAKE x {top}")]);
    s.settle(&screen(&a, 0));
    let first = s.pane().id;
    s.feed(&screen(&a, 10), 300);
    s.feed(&screen(&a, 0), 300);
    s.feed(&screen(&b, 0), 300);
    let second = s.pane().id;
    assert_ne!(second, first);
    s.feed(&screen(&b, 5), 300);
    s.idle(300);
    s.feed(&screen(&a, 0), 300);
    assert_eq!((s.pane().id, s.pane().origin), (first, [0, 0]));
    s.idle(300);
    assert_eq!(s.f.text(first, 0, 30), a[..30].to_vec());
    assert_eq!(s.f.text(second, 0, 25), b[..25].to_vec());
}

#[test]
fn regex_anchors_are_the_ends_of_the_text() {
    let d = doc(40);
    let mut s = Sim::new();
    s.settle(&view(&d, 0, 19, &["  indented foo"]));
    let re = |p: &str| TextQuery {
        pattern: p.into(),
        regex: true,
        ignore_case: false,
    };
    for id in [RAW, s.pane().id] {
        let m = s.f.find(id, &re("foo$"), false);
        assert_eq!(m.len(), 1, "frame {id}");
        assert_eq!((m[0].x, m[0].y), (11, 19));
        assert_eq!(s.f.find(id, &re("^line 0005"), false).len(), 1);
        assert_eq!(s.f.find(id, &re("^indented"), false).len(), 0);
    }
}

#[test]
fn a_column_of_numbers_is_not_a_gutter() {
    // `seq 1 200`: numbers with nothing beside them.
    let mut s = Sim::new();
    let screen = |top: usize| {
        let lines: Vec<String> = (top..top + 20).map(|i| format!("{i}")).collect();
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        Grid::from_lines(COLS, &refs)
    };
    s.settle(&screen(1));
    s.feed(&screen(2), 300);
    s.feed(&screen(3), 300);
    assert_eq!(s.pane().rect, [0, 0, COLS, 20]);
    assert_eq!(s.pane().origin, [0, 2]);
}

#[test]
fn scroll_further_than_the_view_by_vt_events() {
    // A long command output in one burst: no row survives, the emulator
    // counted the lines.
    let d = doc(400);
    let mut s = Sim::new();
    s.settle(&view(&d, 0, 20, &[]));
    let id = s.pane().id;
    let scroll = |n: i16| VtEvent::Scroll {
        region: Rect::new(0, 0, COLS, 20),
        dy: -n,
        scrollback: true,
    };
    let ev = s.feed_ev(&view(&d, 150, 20, &[]), 300, &[scroll(150)]);
    assert!(
        ev.contains(&FrameEvent::Scroll {
            frame: id,
            dx: 0,
            dy: 150
        }),
        "{ev:?}"
    );
    assert_eq!(s.pane().origin, [0, 150]);
    s.idle(300);
    assert_eq!(s.pane().extent, [0, 169]);
    assert_eq!(s.f.text(id, 0, 20), d[..20].to_vec());
}

#[test]
fn output_added_to_a_nearly_empty_pane_is_an_edit() {
    let mut s = Sim::new();
    let mut lines = vec!["$ seq 1 10".to_string()];
    let screen = |lines: &[String]| {
        let mut refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        refs.resize(20, "");
        Grid::from_lines(COLS, &refs)
    };
    s.settle(&screen(&lines));
    let id = s.pane().id;
    lines.extend((1..=10).map(|i| i.to_string()));
    lines.push("$ ".into());
    let ev = s.feed(&screen(&lines), 300);
    assert!(
        !ev.iter().any(|e| matches!(e, FrameEvent::Jump { .. })),
        "{ev:?}"
    );
    assert_eq!((s.pane().id, s.pane().origin), (id, [0, 0]));
}

#[test]
fn the_alternate_screen_has_its_own_frames() {
    let d = doc(100);
    let other: Vec<String> = (0..100).map(|i| format!("editor {i:03}")).collect();
    let mut s = Sim::new();
    s.settle(&view(&d, 0, 20, &[]));
    let shell = s.pane().id;
    s.alt = true;
    s.feed_ev(&view(&other, 0, 20, &[]), 300, &[VtEvent::AltScreen(true)]);
    s.idle(2000);
    let editor = s.pane().id;
    assert_ne!(editor, shell);
    s.feed(&view(&other, 5, 20, &[]), 300);
    s.alt = false;
    s.feed_ev(&view(&d, 0, 20, &[]), 300, &[VtEvent::AltScreen(false)]);
    assert_eq!((s.pane().id, s.pane().origin), (shell, [0, 0]));
    // An empty alternate screen does not take the shell's frame either.
    s.alt = true;
    s.feed_ev(&Grid::new(COLS, 20), 300, &[VtEvent::AltScreen(true)]);
    assert_ne!(s.pane().id, shell);
    s.idle(300);
    assert_eq!(s.f.text(shell, 0, 20), d[..20].to_vec());
    assert_eq!(s.f.text(editor, 0, 25), other[..25].to_vec());
}

#[test]
fn a_pager_page_without_overlap_is_a_scroll() {
    // A page down feeds one line less than the screen has rows: every
    // line that went through is seen, the distance is exact.
    let mut p = Pager::open(doc(300), 20, false);
    let id = p.s.pane().id;
    let ev = p.down(19);
    assert!(ev.contains(&FrameEvent::Scroll {
        frame: id,
        dx: 0,
        dy: 19
    }));
    assert_eq!(p.origin(), 19);
    p.down(19);
    p.down(19);
    assert_eq!(p.origin(), 57);
    let ev = p.up(19);
    assert!(ev.contains(&FrameEvent::Scroll {
        frame: id,
        dx: 0,
        dy: -19
    }));
    p.up(19);
    p.up(19);
    assert_eq!((p.s.pane().id, p.origin()), (id, 0));
    p.s.idle(300);
    let info = p.s.pane();
    assert_eq!(info.extent[0], 0);
    assert!(info.extent[1] < 100, "no island: {info:?}");
    assert_eq!(p.s.f.text(id, 0, 76), p.doc[..76].to_vec());
}

#[test]
fn a_pager_page_in_two_bursts_keeps_the_prompt_out() {
    // The last row is blank between the two bursts: it says nothing of
    // the chrome, and the prompt is never remembered.
    for split in 1..=4 {
        for cut in [1, 7, 18] {
            let mut p = Pager::open(doc(300), 20, false);
            let id = p.s.pane().id;
            for page in 1..=4 {
                if page == split {
                    p.down_split(19, cut);
                } else {
                    p.down(19);
                }
            }
            p.s.idle(300);
            let info = p.s.pane();
            assert_eq!(info.origin[1], 76, "split {split} cut {cut}");
            assert_eq!(info.extent, [0, 94], "split {split} cut {cut}");
            assert_eq!(p.s.f.text(id, 0, 95), p.doc[..95].to_vec());
        }
    }
    // The prompt erased alone, then the page; pages up tell the chrome
    // as well.
    for late in 1..=4 {
        let mut p = Pager::open(doc(300), 20, false);
        let id = p.s.pane().id;
        for page in 1..=4 {
            if page == late {
                p.down_late(19);
            } else {
                p.down(19);
            }
        }
        p.s.idle(300);
        assert_eq!(p.s.pane().extent, [0, 94], "late {late}");
        p.up(19);
        p.s.idle(300);
        assert_eq!(p.s.pane().extent, [0, 94], "late {late}");
        assert_eq!(p.s.f.text(id, 0, 95), p.doc[..95].to_vec());
    }
    let mut p = Pager::open(doc(300), 20, false);
    p.down_late(19);
    p.down(19);
    p.up(19);
    p.s.idle(300);
    assert_eq!(p.s.pane().extent, [0, 56]);
}

#[test]
fn pager_pages_in_one_burst_are_a_scroll() {
    // A key held: two or three pages reach the driver at once. Each is
    // the screen less the prompt row; a jump feeds a whole screen.
    let mut p = Pager::open(doc(300), 20, false);
    let id = p.s.pane().id;
    p.down(19);
    p.down(19);
    let from = p.top + p.rows - 1;
    p.top += 38;
    let out = format!(
        "\r\x1b[K{}{}\r\x1b[K{}{}",
        p.lines(from, 19),
        p.prompt(),
        p.lines(from + 19, 19),
        p.prompt()
    );
    let ev = p.step(&out);
    assert!(ev.contains(&FrameEvent::Scroll {
        frame: id,
        dx: 0,
        dy: 38
    }));
    assert_eq!((p.s.pane().id, p.origin()), (id, 76));
    let mut out = String::new();
    for _ in 0..3 {
        out += "\r\x1b[K";
        for i in (p.top - 19..p.top).rev() {
            out += &format!("\x1b[H\x1bM{}\r\n", p.doc[i]);
        }
        p.top -= 19;
        out += &format!("\x1b[{};1H\r\x1b[K{}", p.rows, p.prompt());
    }
    p.step(&out);
    assert_eq!(p.origin(), 19);
    p.s.idle(300);
    let info = p.s.pane();
    assert_eq!(info.extent, [0, 94], "no island: {info:?}");
    // Rows that went through unseen are not known.
    assert_eq!(p.s.f.text(id, 19, 38), p.doc[19..38].to_vec());
    assert_eq!(p.s.f.text(id, 76, 95), p.doc[76..95].to_vec());
    assert!(p.s.f.text(id, 60, 70).iter().all(String::is_empty));
}

#[test]
fn a_pager_jump_is_not_a_scroll() {
    // A far jump feeds a whole screen or more: a line went through unseen.
    // The view goes to an island; a clear and a repaint find the top again.
    let mut p = Pager::open(doc(300), 20, false);
    let id = p.s.pane().id;
    p.down(19);
    p.skip_to(250);
    assert_eq!(p.s.pane().id, id);
    assert!(p.origin() >= ext::ISLAND_GAP);
    p.jump_top();
    assert_eq!(p.origin(), 0);
    p.skip_to(250);
    assert!(p.origin() >= ext::ISLAND_GAP);
    p.repaint_at(10);
    assert_eq!(p.origin(), 10);
}

#[test]
fn a_pager_jump_fed_in_pieces_is_not_a_scroll() {
    // The feed of a whole screen cut in two or three bursts: each piece
    // is shorter than the screen, their sum is not.
    // The pieces do not end on the prompt: they are told from feeds
    // however far apart, within 100 ms.
    for (cuts, gap) in [
        (vec![1], 2),
        (vec![7], 2),
        (vec![19], 2),
        (vec![5, 12], 2),
        (vec![7], 40),
        (vec![5, 12], 40),
    ] {
        let mut p = Pager::open(doc(300), 20, false);
        let id = p.s.pane().id;
        p.down(19);
        p.top = 250;
        let mut lines: Vec<String> = vec!["...skipping...\r\n".into()];
        lines.extend((250..269).map(|i| format!("{}\r\n", p.doc[i])));
        let mut from = 0;
        for (k, cut) in cuts.iter().chain([&20]).enumerate() {
            let mut out = if k == 0 {
                "\r\x1b[K".to_string()
            } else {
                String::new()
            };
            out += &lines[from..*cut].concat();
            if *cut == 20 {
                out += &p.prompt();
            }
            from = *cut;
            p.step_after(&out, if k == 0 { 300 } else { gap });
        }
        assert_eq!(p.s.pane().id, id);
        assert!(
            p.origin() >= ext::ISLAND_GAP,
            "cuts {cuts:?}: {}",
            p.origin()
        );
        p.jump_top();
        assert_eq!(p.origin(), 0);
        p.s.idle(300);
        assert_eq!(p.s.f.text(id, 0, 38), p.doc[..38].to_vec(), "cuts {cuts:?}");
    }
    // Lines fed one by one as a key repeats, however many, are scrolls.
    let mut p = Pager::open(doc(300), 20, false);
    for n in 1..=45 {
        p.step_after(&format!("\r\x1b[K{}{}", p.lines(18 + n, 1), p.prompt()), 30);
        p.top += 1;
        assert_eq!(p.origin(), n as i64);
    }
}

#[test]
fn a_clear_and_its_repaint_in_two_bursts() {
    // The clear comes alone; the repaint that follows is fed by reverse
    // indexes, fewer than a screen: not a scroll, the rows are looked up.
    let mut p = Pager::open(doc(300), 20, false);
    let id = p.s.pane().id;
    p.down(19);
    p.down(19);
    p.s.idle(300);
    p.step("\r\x1b[K\x1b[H\x1b[J");
    assert!(p.origin() >= ext::ISLAND_GAP);
    let mut out = String::new();
    for i in (0..19).rev() {
        out += &format!("\x1b[H\x1bM{}\r\n", p.doc[i]);
    }
    out += "\x1b[20;1H\r\x1b[K:\x1b[K";
    p.vt.feed(out.as_bytes());
    let events = p.vt.take_events();
    let grid = p.vt.grid().clone();
    p.s.feed_ev(&grid, 5, &events);
    assert_eq!((p.s.pane().id, p.origin()), (id, 0));
    p.top = 0;
    p.down(19);
    assert_eq!(p.origin(), 19);
    p.s.idle(300);
    assert_eq!(p.s.pane().extent, [0, 56]);
}

#[test]
fn a_status_row_places_a_pager_jump() {
    // `line N` in a standout prompt under the cursor: rows are absolute.
    let mut p = Pager::open(doc(300), 20, true);
    let id = p.s.pane().id;
    p.down(19);
    assert_eq!(p.origin(), 19);
    let ev = p.skip_to(250);
    assert!(ev.contains(&FrameEvent::Jump { frame: id }));
    assert_eq!(p.origin(), 250);
    p.up(19);
    assert_eq!(p.origin(), 231);
    p.repaint_at(120);
    assert_eq!(p.origin(), 120);
    p.jump_top();
    assert_eq!((p.s.pane().id, p.origin()), (id, 0));
    p.s.idle(300);
    assert_eq!(p.s.f.text(id, 231, 269), p.doc[231..269].to_vec());
    assert_eq!(p.s.pane().extent, [0, 268]);
}

#[test]
fn a_pager_jump_fed_in_two_bursts_is_placed_by_the_status_row() {
    // The marker and a few lines, then the rest: two feeds that look like
    // scrolls. The status row says further: a jump.
    let mut p = Pager::open(doc(300), 20, true);
    let id = p.s.pane().id;
    p.down(19);
    let first = format!("\r\x1b[K...skipping...\r\n{}", p.lines(250, 6));
    p.step(&first);
    p.top = 250;
    let rest = format!("{}{}", p.lines(256, 13), p.prompt());
    let ev = p.step(&rest);
    assert!(ev.contains(&FrameEvent::Jump { frame: id }));
    assert_eq!(p.origin(), 250);
}

#[test]
fn a_pager_jump_fed_in_pieces_leaves_no_marker() {
    // With a status row the jump is placed; the marker line that went
    // through between two bursts is not remembered.
    for cut in [1, 7, 19] {
        let mut p = Pager::open(doc(300), 20, true);
        let id = p.s.pane().id;
        p.down(19);
        p.top = 250;
        let mut lines: Vec<String> = vec!["...skipping...\r\n".into()];
        lines.extend((250..269).map(|i| format!("{}\r\n", p.doc[i])));
        p.step(&format!("\r\x1b[K{}", lines[..cut].concat()));
        p.step_after(&format!("{}{}", lines[cut..].concat(), p.prompt()), 2);
        assert_eq!(p.origin(), 250, "cut {cut}");
        p.jump_top();
        p.s.idle(300);
        let known = p.s.f.find(id, &lit("skipping"), true);
        assert!(known.is_empty(), "cut {cut}: {known:?}");
    }
}

#[test]
fn a_status_row_that_counts_wrapped_lines_is_dropped() {
    // The number moves less than the rows do: it counts file lines. It is
    // not read any more; the frame keeps screen rows.
    let mut p = Pager::open(doc(300), 20, true);
    p.down(5);
    assert_eq!(p.origin(), 5);
    p.top -= 2;
    p.down(5);
    assert_eq!(p.origin(), 10);
    p.down(19);
    assert_eq!(p.origin(), 29);
    p.skip_to(250);
    assert!(p.origin() >= ext::ISLAND_GAP);
}

#[test]
fn status_rows_are_parsed() {
    assert_eq!(
        status_line(" Manual page bash(1) line 30 (press h for help)"),
        Some(29)
    );
    assert_eq!(status_line("lines 30-58/300 9%"), Some(29));
    assert_eq!(status_line("long.txt line 6180/6208 (END)"), Some(6179));
    assert_eq!(status_line("outline 3"), None);
    assert_eq!(status_line("line 3rd"), None);
    assert_eq!(status_line("line: 3"), None);
    assert_eq!(status_line("--More--(20%)"), None);
}

#[test]
fn a_monitor_is_rewritten_in_place() {
    // A pane repainted whole every second under a status line that ticks:
    // two frames are spent, then it is one frame, stable.
    let mut s = Sim::new();
    let screen = |n: usize| {
        let lines: Vec<String> = (0..23)
            .map(|i| {
                format!(
                    "{:5} proc-{} {}.{}%",
                    n * 97 + i * 13,
                    (n * 7 + i * 3) % 50,
                    n + i,
                    n % 10
                )
            })
            .collect();
        let mut refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        let status = format!("load {n}");
        refs.push(&status);
        let mut g = Grid::from_lines(COLS, &refs);
        bg(&mut g, Rect::new(0, 23, COLS, 1), 2);
        g
    };
    s.settle(&screen(0));
    let mut seen = vec![s.pane().id];
    for n in 1..12 {
        s.feed(&screen(n), 1000);
        seen.push(s.pane().id);
    }
    seen.dedup();
    assert!(seen.len() <= 3, "{seen:?}");
    assert!(s.pane().usable, "stable after the churn");
    // A lone switch later is still a switch.
    s.idle(5000);
    let id = s.pane().id;
    let d = doc(100);
    let mut g = view(&d, 0, 23, &["other window"]);
    bg(&mut g, Rect::new(0, 23, COLS, 1), 2);
    s.feed(&g, 10);
    assert_ne!(s.pane().id, id);
}

#[test]
fn a_slow_monitor_with_a_cursor_spends_two_islands() {
    // A table repainted every 5 s with the cursor shown, left on the same
    // cell: two repaints may be an editor's jumps, the third, as long
    // after the second as the second after the first, is a monitor's.
    let table = |n: usize| {
        let lines: Vec<String> = (0..20)
            .map(|i| {
                format!(
                    "{:5} proc-{} {}.{}%",
                    n * 97 + i * 13,
                    (n * 7 + i * 3) % 50,
                    n + i,
                    n % 10
                )
            })
            .collect();
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        Grid::from_lines(COLS, &refs)
    };
    let mut s = Sim::new();
    s.cursor = (0, 20);
    s.settle(&table(0));
    let id = s.pane().id;
    s.feed(&table(1), 5000);
    s.feed(&table(2), 5050);
    let second = s.pane().origin[1];
    for n in 3..9 {
        s.feed(&table(n), 4950 + 20 * n as u64);
        assert_eq!(
            (s.pane().id, s.pane().origin[1]),
            (id, second),
            "refresh {n}"
        );
    }
    assert!(s.pane().usable);

    // The cursor moves with each repaint, or the repaints come as keys
    // do: jumps in a table, an island each.
    for moving in [true, false] {
        let mut s = Sim::new();
        s.cursor = (0, 3);
        s.settle(&table(0));
        let mut origins = vec![s.pane().origin[1]];
        for (n, dt) in [4000, 9000, 5000, 16000].into_iter().enumerate() {
            if moving {
                s.cursor = (n as u16 + 1, 4 + n as u16);
            }
            s.feed(&table(n + 1), if moving { 5000 } else { dt });
            origins.push(s.pane().origin[1]);
        }
        origins.dedup();
        assert_eq!(origins.len(), 5, "{origins:?}");
    }
}

/// A process monitor: meters, a header bar, a table sorted anew at each
/// refresh `n`, shown from row `first` of its list.
fn monitor(n: usize, first: usize) -> Grid {
    let mut lines: Vec<String> = (0..4)
        .map(|i| {
            let load = (n * 37 + i * 11) % 100;
            format!("  {i}[{:<20}{load:5}.{}%]", "|".repeat(load / 5), n % 10)
        })
        .collect();
    lines.push(format!("  Tasks: {}, {} running", 400 + n, n % 7));
    lines.push("    PID USER   PRI  VIRT   RES  CPU%  TIME+  Command".into());
    for k in first..first + 14 {
        let p = (k * 7 + n * 5) % 23;
        lines.push(format!(
            "{:7} user    20 {:5}M {:4}M {:3}.{} 0:{:02}.{:02} proc-{}",
            1000 + p * 131,
            100 + p * 17,
            10 + p * 3,
            (p * 9 + n) % 100,
            (p + n) % 10,
            (p + n) % 60,
            (p * 3 + n * 7) % 100,
            p % 9
        ));
    }
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    let mut g = Grid::from_lines(COLS, &refs);
    bg(&mut g, Rect::new(0, 5, COLS, 1), 2);
    g
}

#[test]
fn a_monitor_keeps_its_frames_from_the_first_refresh() {
    // No cursor, cells rewritten where they are, the same shape with
    // other values: the panes are repainted, not replaced.
    let mut s = Sim::new();
    s.hidden = true;
    s.feed(&monitor(0, 0), 10);
    let ids: Vec<FrameId> = s.panes().iter().map(|p| p.id).collect();
    let rects = s.rects();
    assert_eq!(rects, vec![[0, 0, COLS, 5], [0, 6, COLS, 14]]);
    for n in 1..8 {
        let ev = s.feed(&monitor(n, 0), 1500);
        assert!(
            !ev.iter().any(|e| matches!(
                e,
                FrameEvent::Added { .. } | FrameEvent::Jump { .. } | FrameEvent::Scroll { .. }
            )),
            "refresh {n}: {ev:?}"
        );
        assert_eq!(s.panes().iter().map(|p| p.id).collect::<Vec<_>>(), ids);
        assert_eq!(s.rects(), rects);
        assert!(s.panes().iter().all(|p| p.usable && p.origin == [0, 0]));
    }
    // What it shows is what is remembered.
    s.idle(500);
    let text = s.f.text(ids[1], 0, 1);
    assert_eq!(text[0], s.f.text(RAW, 6, 7)[0]);
    // Another document in its place is still another frame.
    let d = doc(100);
    s.feed(&view(&d, 0, 20, &[]), 4000);
    s.idle(300);
    assert!(s.panes().iter().all(|p| !ids.contains(&p.id)));
}

#[test]
fn a_monitor_that_scrolls_its_list_keeps_its_rows() {
    // The list follows the selection: a scroll of the table by the
    // emulator, and the rows sorted anew. Rows that did not move are not
    // chrome.
    let mut s = Sim::new();
    s.hidden = true;
    s.feed(&monitor(0, 0), 10);
    let rects = s.rects();
    let table = Rect::new(0, 6, COLS, 14);
    s.feed(&monitor(1, 0), 1500);
    let mut first = 0;
    for n in 2..9 {
        first += 3;
        let ev = [VtEvent::Scroll {
            region: table,
            dy: -3,
            scrollback: false,
        }];
        s.feed_ev(&monitor(n, first), 1500, &ev);
        assert_eq!(s.rects(), rects, "refresh {n}");
        assert!(s.panes().iter().all(|p| p.usable));
    }
}

#[test]
fn rows_the_emulator_scrolled_are_not_chrome() {
    // A scroll by the emulator over the whole pane; the first rows are
    // repainted with what they showed (a sticky header would be outside
    // the region).
    let mut s = Sim::new();
    let d = doc(200);
    let screen = |top: usize| {
        let mut lines: Vec<&str> = vec![&d[0], &d[1]];
        lines.extend(d.iter().skip(top + 2).take(18).map(String::as_str));
        Grid::from_lines(COLS, &lines)
    };
    s.settle(&screen(0));
    let all = Rect::new(0, 0, COLS, 20);
    for top in 1..6 {
        let ev = [VtEvent::Scroll {
            region: all,
            dy: -1,
            scrollback: false,
        }];
        s.feed_ev(&screen(top), 300, &ev);
    }
    assert_eq!(s.pane().rect, [0, 0, COLS, 20]);
    // Without the emulator's word the same rows are chrome.
    let mut s = Sim::new();
    s.settle(&screen(0));
    for top in 1..6 {
        s.feed(&screen(top), 300);
    }
    assert_eq!(s.pane().rect, [0, 2, COLS, 18]);
}

struct Declared;

impl TuiSupport for Declared {
    fn name(&self) -> &'static str {
        "declared"
    }

    fn detect(&self, _pane: &PaneView) -> f32 {
        1.0
    }

    fn tuning(&self, _pane: &PaneView) -> crate::plugin::Tuning {
        crate::plugin::Tuning {
            monitor: true,
            ..Default::default()
        }
    }
}

#[test]
fn a_preset_declares_a_pane_rewritten_in_place() {
    // Whole rewrites of other shapes, under a cursor, some of them
    // shifted: nothing but edits.
    let mut s = Sim::with(FrameConfig::default(), vec![Box::new(Declared)]);
    let d = doc(400);
    s.settle(&view(&d, 0, 20, &[]));
    let id = s.pane().id;
    for top in [200, 3, 120, 121, 123, 300] {
        let ev = s.feed(&view(&d, top, 20, &[]), 700);
        assert!(
            !ev.iter().any(|e| matches!(
                e,
                FrameEvent::Added { .. }
                    | FrameEvent::Jump { .. }
                    | FrameEvent::Scroll { .. }
                    | FrameEvent::Rect { .. }
            )),
            "top {top}: {ev:?}"
        );
        let p = s.pane();
        assert_eq!((p.id, p.origin, p.usable), (id, [0, 0], true));
    }
    s.idle(500);
    assert_eq!(s.f.text(id, 0, 1), vec![d[300].clone()]);
}

#[test]
fn rows_under_an_overlay_do_not_vote() {
    // A palette opens over the only rows that hold text: the pane under
    // it does not jump, and finds its rows again when it closes.
    let mut s = Sim::new();
    let d = doc(40);
    let home = || {
        let mut g = Grid::new(COLS, 24);
        for (i, l) in d.iter().take(6).enumerate() {
            put(&mut g, 4, 8 + i as u16, l);
        }
        g
    };
    let palette = || {
        let mut g = home();
        let r = Rect::new(10, 6, 40, 12);
        for y in r.y..r.bottom() {
            put(&mut g, r.x, y, &" ".repeat(r.w as usize));
            put(&mut g, r.x + 2, y, &format!("command {y}"));
        }
        bg(&mut g, r, 8);
        g
    };
    s.settle(&home());
    let under = s.pane();
    let mut ev = s.feed(&palette(), 1000);
    ev.extend(s.idle(2000));
    assert!(
        !ev.iter().any(|e| matches!(e, FrameEvent::Jump { .. })),
        "{ev:?}"
    );
    let panes = s.panes();
    assert_eq!(panes.len(), 2, "{panes:#?}");
    let still = panes.iter().find(|p| p.id == under.id).expect("kept");
    assert_eq!((still.origin, still.extent), (under.origin, under.extent));
    assert!(panes.iter().any(|p| p.rect == [10, 6, 40, 12]));
    // What the palette hides is still known.
    assert_eq!(s.f.text(under.id, 8, 9)[0].trim(), d[0]);
    let mut ev = s.feed(&home(), 1000);
    ev.extend(s.idle(2000));
    assert!(
        !ev.iter().any(|e| matches!(e, FrameEvent::Jump { .. })),
        "{ev:?}"
    );
    let back = s.pane();
    assert_eq!(
        (back.id, back.origin, back.usable),
        (under.id, under.origin, true)
    );
}

#[test]
fn a_pane_first_seen_under_an_overlay_does_not_take_its_rows() {
    // The app starts with its palette open: the rows it hides are not
    // known, and are not the palette's.
    let mut s = Sim::new();
    let d = doc(40);
    let home = || {
        let mut g = Grid::new(COLS, 24);
        for (i, l) in d.iter().take(14).enumerate() {
            put(&mut g, 4, 2 + i as u16, l);
        }
        g
    };
    let palette = || {
        let mut g = home();
        let r = Rect::new(10, 6, 40, 8);
        for y in r.y..r.bottom() {
            put(&mut g, r.x, y, &" ".repeat(r.w as usize));
            put(&mut g, r.x + 2, y, &format!("command {y}"));
        }
        bg(&mut g, r, 8);
        g
    };
    s.settle(&palette());
    let panes = s.panes();
    assert_eq!(panes.len(), 2, "{panes:#?}");
    let under = panes.iter().find(|p| p.rect[3] == 24).expect("under");
    let text = s.f.text(under.id, 0, 24);
    assert_eq!(text[2].trim(), d[0]);
    assert!(text[6..14].iter().all(String::is_empty), "{text:?}");
    assert!(s.f.find(under.id, &lit("command"), true).is_empty());
    let mut ev = s.feed(&home(), 1000);
    ev.extend(s.idle(2000));
    assert!(
        !ev.iter().any(|e| matches!(e, FrameEvent::Jump { .. })),
        "{ev:?}"
    );
    let back = s.pane();
    assert_eq!((back.id, back.origin), (under.id, under.origin));
    let text = s.f.text(under.id, 0, 24);
    for i in 0..14 {
        assert_eq!(text[2 + i].trim(), d[i]);
    }
}

#[test]
fn wire_forms() {
    let mut s = Sim::new();
    s.settle(&view(&doc(30), 0, 20, &[]));
    let v = serde_json::to_value(s.f.list()).unwrap();
    assert_eq!(
        v[1],
        serde_json::json!({"id": 1, "kind": "pane", "state": "stable", "usable": true,
            "rect": [0, 0, 60, 20], "origin": [0, 0], "extent": [0, 19], "key": null, "support": null,
            "idle": 0.0, "is_idle": false})
    );
    assert_eq!(v[0]["kind"], "raw");
    let e = serde_json::to_value(FrameEvent::Scroll {
        frame: 1,
        dx: 0,
        dy: 2,
    })
    .unwrap();
    assert_eq!(
        e,
        serde_json::json!({"type": "scroll", "frame": 1, "dx": 0, "dy": 2})
    );
}

#[test]
fn ids_are_never_reused_and_inactive_frames_are_capped() {
    let cfg = FrameConfig {
        max_inactive: 3,
        ..FrameConfig::default()
    };
    let mut s = Sim::with(cfg, Vec::new());
    let mut seen = Vec::new();
    for i in 0..8 {
        let d: Vec<String> = (0..30).map(|k| format!("window {i} row {k}")).collect();
        let mut g = view(&d, 0, 20, &[&format!("status {i}")]);
        bg(&mut g, Rect::new(0, 20, COLS, 1), 4);
        // Slower than a monitor repaints: these are switches.
        s.feed(&g, 4000);
        let id = s.pane().id;
        assert!(!seen.contains(&id));
        seen.push(id);
    }
    assert_eq!(
        s.f.list()
            .iter()
            .filter(|i| i.state == FrameState::Inactive)
            .count(),
        3
    );
}

/// `cargo test -p ptyrc-core --release frames::tests::pager::bench -- --ignored --nocapture`
#[test]
#[ignore]
fn bench_update_cost() {
    let cols = 200u16;
    let d: Vec<String> = (0..5000)
        .map(|i| format!("{i:05} {}", "lorem ipsum dolor sit amet ".repeat(6)))
        .collect();
    let screens: Vec<Grid> = (0..200)
        .map(|top| {
            let lines: Vec<&str> = d.iter().skip(top).take(60).map(String::as_str).collect();
            Grid::from_lines(cols, &lines)
        })
        .collect();
    let mut f = Frames::new(FrameConfig::default(), Vec::new());
    let cursor = Cursor::default();
    let mut now = Duration::ZERO;
    let start = std::time::Instant::now();
    let rounds = 10;
    for _ in 0..rounds {
        for g in &screens {
            now += Duration::from_millis(16);
            f.update(
                &ScreenInput {
                    grid: g,
                    cursor,
                    alt_screen: false,
                    title: "",
                    events: &[],
                },
                now,
            );
        }
    }
    let scroll = start.elapsed() / (rounds * screens.len() as u32);
    let start = std::time::Instant::now();
    for _ in 0..2000 {
        now += Duration::from_millis(16);
        f.update(
            &ScreenInput {
                grid: &screens[0],
                cursor,
                alt_screen: false,
                title: "",
                events: &[],
            },
            now,
        );
    }
    let idle = start.elapsed() / 2000;
    eprintln!("200x60: full scroll {scroll:?} per update, unchanged {idle:?} per update");
    assert!(scroll < Duration::from_millis(1));
}
