// SPDX-License-Identifier: GPL-3.0-or-later
//! Dynamic frames, heat, placement, a plugin.

use super::*;

// -- dynamic frame -----------------------------------------------------

#[test]
fn tmux_layout() {
    let (a, b, c) = (doc(100), doc(100), doc(100));
    let mut s = Sim::new();
    s.feed(&tmux(&a, &b[20..], &c[40..], "[0] 0:zsh*"), 0);
    assert_eq!(
        s.rects(),
        vec![[0, 0, 29, 10], [30, 0, 30, 10], [0, 11, COLS, 12]]
    );
    let chrome: Vec<_> = s
        .on_screen()
        .into_iter()
        .filter(|i| i.kind == FrameKind::Chrome)
        .collect();
    assert_eq!(chrome.len(), 1);
    assert_eq!(chrome[0].rect, [0, 23, COLS, 1]);
    // Candidates first, stable after the settle time.
    assert!(
        s.panes()
            .iter()
            .all(|p| p.state == FrameState::Candidate && !p.usable)
    );
    s.idle(1400);
    assert!(s.panes().iter().all(|p| !p.usable));
    let ev = s.idle(200);
    assert_eq!(
        ev.iter()
            .filter(|e| matches!(e, FrameEvent::Stable { .. }))
            .count(),
        4
    );
    assert!(s.panes().iter().all(|p| p.usable));
    // One pane scrolls: the others do not move.
    let ids: Vec<_> = s.panes().iter().map(|p| p.id).collect();
    let ev = s.feed(&tmux(&a, &b[23..], &c[40..], "[0] 0:zsh*"), 100);
    assert_eq!(
        ev,
        vec![FrameEvent::Scroll {
            frame: ids[1],
            dx: 0,
            dy: 3
        }]
    );
    assert_eq!(s.panes()[0].origin, [0, 0]);
    assert_eq!(s.panes()[1].origin, [0, 3]);
    // Names.
    s.cursor = (40, 5);
    s.feed(&tmux(&a, &b[23..], &c[40..], "[0] 0:zsh*"), 100);
    assert_eq!(s.f.resolve(&FrameSel::Name("active".into())), Some(ids[1]));
    assert_eq!(s.f.resolve(&FrameSel::Name("largest".into())), Some(ids[2]));
    assert_eq!(s.f.resolve(&FrameSel::Name("raw".into())), Some(RAW));
    assert_eq!(
        s.f.resolve(&FrameSel::Name(ids[0].to_string())),
        Some(ids[0])
    );
    assert_eq!(s.f.resolve(&FrameSel::Id(999)), None);
    assert_eq!(s.f.resolve(&FrameSel::Name("nope".into())), None);
    s.idle(3000);
    assert_eq!(
        s.f.resolve(&FrameSel::Name("quietest".into())),
        Some(ids[2]),
        "largest of the calm ones"
    );
    assert_eq!(s.f.at(29, 3), Some((RAW, FramePos { x: 29, y: 3 })));
    assert_eq!(s.f.at(31, 3).unwrap().0, ids[1]);
}

#[test]
fn layout_switch_and_back_keeps_identities() {
    let (a, b, c, e) = (doc(100), doc(100), doc(100), doc(300));
    let mut s = Sim::new();
    let one = tmux(&a, &b[20..], &c[40..], "[0] 0:zsh* 1:vim-");
    s.settle(&one);
    let ids: Vec<_> = s.panes().iter().map(|p| p.id).collect();
    let layout = s.f.layout();
    // Window 1: a single pane.
    let mut two = view(&e[200..], 0, 23, &["[0] 0:zsh- 1:vim*"]);
    bg(&mut two, Rect::new(0, 23, COLS, 1), 2);
    let ev = s.feed(&two, 500);
    assert!(ev.is_empty(), "suspended first: {ev:?}");
    assert!(s.panes().iter().all(|p| !p.usable));
    let ev = s.idle(150);
    assert!(
        ev.iter().any(|x| matches!(x, FrameEvent::Layout { .. })),
        "{ev:?}"
    );
    assert_ne!(s.f.layout(), layout);
    let big = s.pane();
    assert!(!ids.contains(&big.id));
    assert_eq!(big.rect, [0, 0, COLS, 23]);
    assert_eq!(
        s.f.list()
            .iter()
            .filter(|i| i.state == FrameState::Inactive)
            .count(),
        3
    );
    s.idle(2000);
    // Back to window 0, the middle pane has scrolled meanwhile.
    s.feed(&tmux(&a, &b[22..], &c[40..], "[0] 0:zsh* 1:vim-"), 500);
    s.idle(150);
    assert_eq!(s.f.layout(), layout);
    assert_eq!(s.panes().iter().map(|p| p.id).collect::<Vec<_>>(), ids);
    assert_eq!(s.panes()[1].origin, [0, 2], "the origin is found again");
    assert!(s.panes().iter().all(|p| !p.usable));
    s.idle(1500);
    assert!(s.panes().iter().all(|p| p.usable));
    // And window 1 again.
    s.feed(&two, 500);
    s.idle(150);
    assert_eq!(s.pane().id, big.id);
}

#[test]
fn same_layout_other_window() {
    // Two windows with the same single pane: told apart by content, the
    // status bar says it is a switch and not a jump.
    let (a, b) = (doc(300), doc(600));
    let win = |d: &[String], status: &str| {
        let mut g = view(d, 0, 23, &[status]);
        bg(&mut g, Rect::new(0, 23, COLS, 1), 2);
        g
    };
    let mut s = Sim::new();
    s.settle(&win(&a, "0:a* 1:b-"));
    let first = s.pane().id;
    let ev = s.feed(&win(&b[300..], "0:a- 1:b*"), 500);
    let second = s.pane().id;
    assert_ne!(first, second);
    assert!(
        ev.contains(&FrameEvent::Inactive { frame: first })
            && ev.contains(&FrameEvent::Added { frame: second })
    );
    assert!(!s.pane().usable);
    s.idle(2000);
    let ev = s.feed(&win(&a, "0:a* 1:b-"), 500);
    assert_eq!(s.pane().id, first);
    assert!(ev.contains(&FrameEvent::Attached { frame: first }));
    s.idle(2000);
    s.feed(&win(&b[300..], "0:a- 1:b*"), 500);
    assert_eq!(s.pane().id, second);
    // Without a chrome change the same whole-pane change is a jump.
    s.idle(2000);
    let ev = s.feed(&win(&b[500..], "0:a- 1:b*"), 500);
    assert_eq!(s.pane().id, second);
    assert!(ev.contains(&FrameEvent::Jump { frame: second }), "{ev:?}");
    assert!(s.pane().usable);
}

#[test]
fn flapping_segmentation_only_suspends() {
    let (a, b, c) = (doc(100), doc(100), doc(100));
    let mut s = Sim::new();
    let g = tmux(&a, &b, &c, "status");
    s.settle(&g);
    let ids: Vec<_> = s.panes().iter().map(|p| p.id).collect();
    // The border is half redrawn for one burst.
    let mut broken = g.clone();
    put(&mut broken, 0, 10, &" ".repeat(40));
    s.feed(&broken, 100);
    assert!(!s.panes()[0].usable);
    let ev = s.feed(&g, 20);
    assert!(ev.is_empty(), "{ev:?}");
    assert!(s.panes().iter().all(|p| p.usable));
    assert_eq!(s.panes().iter().map(|p| p.id).collect::<Vec<_>>(), ids);
}

/// vim-like: two windows side by side with inverse status lines, a
/// command line.
fn vim(left: &[String], right: &[String]) -> Grid {
    let mut g = Grid::new(COLS, 24);
    for r in 0..22u16 {
        put(
            &mut g,
            0,
            r,
            &left[r as usize].chars().take(29).collect::<String>(),
        );
        put(&mut g, 29, r, "|");
        put(
            &mut g,
            30,
            r,
            &right[r as usize].chars().take(30).collect::<String>(),
        );
    }
    inverse(&mut g, Rect::new(29, 0, 1, 22));
    put(&mut g, 0, 22, "left.txt");
    put(&mut g, 30, 22, "right.txt");
    inverse(&mut g, Rect::new(0, 22, COLS, 1));
    paint(&mut g, Rect::new(0, 22, 30, 1), |s| {
        s.attrs.insert(Attrs::BOLD)
    });
    put(&mut g, 0, 23, ":set nu");
    g
}

#[test]
fn vim_splits() {
    let (a, b) = (doc(100), doc(100));
    let mut s = Sim::new();
    s.cursor = (3, 3);
    s.settle(&vim(&a, &b[50..]));
    assert_eq!(s.rects(), vec![[0, 0, 29, 22], [30, 0, 30, 22]]);
    let chrome: Vec<_> = s
        .on_screen()
        .into_iter()
        .filter(|i| i.kind == FrameKind::Chrome)
        .map(|i| i.rect)
        .collect();
    assert_eq!(chrome, vec![[0, 22, COLS, 1], [0, 23, COLS, 1]]);
    // A cursor line highlight is not a bar.
    let mut g = vim(&a, &b[50..]);
    bg(&mut g, Rect::new(0, 3, 29, 1), 8);
    let ev = s.feed(&g, 100);
    assert!(ev.is_empty(), "{ev:?}");
    assert_eq!(s.rects(), vec![[0, 0, 29, 22], [30, 0, 30, 22]]);
}

#[test]
fn boxes() {
    // Stacked boxes on the left, one on the right: guillotine.
    let mut g = Grid::new(COLS, 20);
    let draw = |g: &mut Grid, r: Rect| {
        put(g, r.x, r.y, &format!("┌{}┐", "─".repeat(r.w as usize - 2)));
        put(
            g,
            r.x,
            r.bottom() - 1,
            &format!("└{}┘", "─".repeat(r.w as usize - 2)),
        );
        for y in r.y + 1..r.bottom() - 1 {
            put(g, r.x, y, "│");
            put(g, r.right() - 1, y, "│");
        }
    };
    draw(&mut g, Rect::new(0, 0, 20, 10));
    draw(&mut g, Rect::new(0, 10, 20, 10));
    draw(&mut g, Rect::new(20, 0, 40, 20));
    put(&mut g, 2, 2, "files");
    put(&mut g, 22, 2, "diff");
    let mut s = Sim::new();
    s.settle(&g);
    assert_eq!(
        s.rects(),
        vec![[1, 1, 18, 8], [21, 1, 38, 18], [1, 11, 18, 8]]
    );
    // A box floating over text: a pane inside the pane.
    let d = doc(30);
    let mut g = view(&d, 0, 20, &[]);
    for y in 5..12 {
        put(&mut g, 10, y, &" ".repeat(30));
    }
    draw(&mut g, Rect::new(10, 5, 30, 7));
    put(&mut g, 12, 7, "Really quit?");
    let mut s = Sim::new();
    s.settle(&g);
    assert_eq!(s.rects(), vec![[0, 0, COLS, 20], [11, 6, 28, 5]]);
    let inner = s.panes()[1].id;
    assert_eq!(s.f.at(12, 7).unwrap().0, inner);
    s.cursor = (12, 7);
    s.feed(&g, 10);
    assert_eq!(s.f.resolve(&FrameSel::Name("active".into())), Some(inner));
}

#[test]
fn small_leaves_are_chrome() {
    let d = doc(30);
    let mut g = view(&d, 0, 20, &["", "> prompt", ""]);
    put(&mut g, 0, 20, &"─".repeat(COLS as usize));
    put(&mut g, 0, 22, &"─".repeat(COLS as usize));
    let mut s = Sim::new();
    s.settle(&g);
    assert_eq!(s.rects(), vec![[0, 0, COLS, 20]]);
    let chrome: Vec<_> = s
        .on_screen()
        .into_iter()
        .filter(|i| i.kind == FrameKind::Chrome)
        .map(|i| i.rect)
        .collect();
    assert_eq!(chrome, vec![[0, 21, COLS, 1]]);
}

#[test]
fn separator_that_scrolls_is_content() {
    // A rule inside a transcript.
    let mut d = doc(200);
    d[12] = "─".repeat(COLS as usize);
    let mut s = Sim::new();
    s.settle(&view(&d, 0, 20, &[]));
    assert_eq!(
        s.rects(),
        vec![[0, 0, COLS, 12], [0, 13, COLS, 7]],
        "believed while static"
    );
    s.feed(&view(&d, 1, 20, &[]), 100);
    s.idle(200);
    assert_eq!(
        s.rects(),
        vec![[0, 0, COLS, 20]],
        "demoted once it moved with the text"
    );
    // Other rules in the same place are not believed either.
    d[40] = "─".repeat(COLS as usize);
    s.feed(&view(&d, 30, 20, &[]), 100);
    s.idle(200);
    assert_eq!(s.rects(), vec![[0, 0, COLS, 20]]);
    // A border that moves alone (a resize) is still a border.
    let (a, b, c) = (doc(100), doc(100), doc(100));
    let mut s = Sim::new();
    s.settle(&tmux(&a, &b, &c, "st"));
    let mut g = tmux(&a, &b, &c, "st");
    for r in 10..13u16 {
        put(&mut g, 0, r, &" ".repeat(COLS as usize));
    }
    put(&mut g, 0, 12, &"─".repeat(COLS as usize));
    s.feed(&g, 100);
    s.idle(200);
    assert_eq!(s.rects().len(), 2, "{:?}", s.rects());
}

// -- heat, placement ---------------------------------------------------

#[test]
fn heat_converges() {
    let mut s = Sim::new();
    let mut g = Grid::new(COLS, 20);
    put(&mut g, 0, 0, "static text");
    s.settle(&g);
    let id = s.pane().id;
    // A spinner at (30, 10).
    for i in 0..40 {
        put(&mut g, 30, 10, ["|", "/", "-", "\\"][i % 4]);
        s.feed(&g, 100);
    }
    let h = s.f.heat(id).unwrap();
    assert!(h.safe_at(30, 10) < 0.05);
    assert!(h.safe_at(0, 0) < 0.05, "occupied");
    assert!(h.safe_at(40, 15) > 0.95);
    assert_eq!(h.digits()[15].as_bytes()[40], b'9');
    assert_eq!(h.digits()[10].as_bytes()[30], b'0');
    // It calms down, slowly.
    put(&mut g, 30, 10, " ");
    s.feed(&g, 100);
    s.idle(60_000);
    let mid = s.f.heat(id).unwrap().safe_at(30, 10);
    assert!(mid > 0.2 && mid < 0.8, "{mid}");
    s.idle(300_000);
    assert!(s.f.heat(id).unwrap().safe_at(30, 10) > 0.95);
    assert!(s.f.heat(RAW).unwrap().safe_at(30, 10) > 0.95);
}

#[test]
fn placement_and_hysteresis() {
    let mut s = Sim::new();
    let mut g = Grid::new(COLS, 20);
    for r in 0..10 {
        put(&mut g, 40, r, "busy busy busy busy");
    }
    s.settle(&g);
    let id = s.pane().id;
    assert_eq!(s.f.place(id, 18, 6, Prefer::TopLeft, &[]), Some((0, 0)));
    assert_eq!(
        s.f.place(id, 18, 6, Prefer::BottomRight, &[]),
        Some((42, 14))
    );
    // Top-right is occupied: next to it.
    let (x, y) = s.f.place(id, 18, 6, Prefer::TopRight, &[]).unwrap();
    assert!(x + 18 <= 40 || y >= 10, "{x},{y}");
    let first = (x, y);
    // Another sprite does not get the same spot.
    let other =
        s.f.place(id, 18, 6, Prefer::TopRight, &[Rect::new(x, y, 18, 6)])
            .unwrap();
    assert!(!Rect::new(other.0, other.1, 18, 6).intersects(&Rect::new(x, y, 18, 6)));
    assert_eq!(s.f.place(id, 18, 6, Prefer::TopRight, &[]), Some(first));
    assert_eq!(
        s.f.place(id, 18, 6, Prefer::TopRight, &[Rect::new(x, y, 18, 6)]),
        Some(other)
    );
    // The corner clears: a better spot, taken only after it stayed better.
    s.feed(&Grid::new(COLS, 20), 100);
    s.idle(400_000);
    assert_eq!(s.f.place(id, 18, 6, Prefer::TopRight, &[]), Some(first));
    s.idle(1900);
    assert_eq!(s.f.place(id, 18, 6, Prefer::TopRight, &[]), Some(first));
    s.idle(200);
    assert_eq!(s.f.place(id, 18, 6, Prefer::TopRight, &[]), Some((42, 0)));
    assert_eq!(s.f.place(id, 80, 6, Prefer::Any, &[]), None);
    assert_eq!(s.f.place(77, 8, 6, Prefer::Any, &[]), None);
}

#[test]
fn plugin_chrome_hint_key() {
    let (a, b) = (doc(1000), doc(2000));
    let mut s = Sim::with(FrameConfig::default(), vec![Box::new(Fake)]);
    let screen = |d: &[String], name: &str, top: usize| {
        view(&d[top..], 0, 20, &[&format!("FAKE {name} {top}")])
    };
    s.feed(&screen(&a, "a.txt", 0), 0);
    let first = s.pane();
    assert_eq!(first.support.as_deref(), Some("fake"));
    assert_eq!(first.key.as_deref(), Some("a.txt"));
    assert_eq!(first.rect, [0, 0, COLS, 20]);
    s.idle(900);
    assert!(!s.pane().usable);
    s.idle(200);
    assert!(s.pane().usable, "tuned settle time");
    // The hint places a jump exactly.
    s.feed(&screen(&a, "a.txt", 700), 300);
    assert_eq!((s.pane().id, s.pane().origin), (first.id, [0, 700]));
    // Another key: another frame, though the layout is the same.
    s.feed(&screen(&b[1000..], "b.txt", 0), 300);
    let second = s.pane();
    assert_ne!(second.id, first.id);
    assert_eq!(second.key.as_deref(), Some("b.txt"));
    // Back by key, even on rows never seen.
    s.feed(&screen(&a, "a.txt", 300), 300);
    assert_eq!((s.pane().id, s.pane().origin), (first.id, [0, 300]));
    s.idle(500);
    assert_eq!(s.f.text(first.id, 700, 702), a[700..702].to_vec());
}
