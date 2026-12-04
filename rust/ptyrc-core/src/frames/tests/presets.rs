// SPDX-License-Identifier: GPL-3.0-or-later
//! Identity through changes of shape, robustness, presets, pages.

use super::*;

// -- identity through changes of shape -----------------------------------

#[test]
fn resized_pane_keeps_its_frame() {
    let d = doc(300);
    let mut s = Sim::new();
    s.settle(&view(&d, 40, 20, &[]));
    let id = s.pane().id;
    for top in 41..=50 {
        s.feed(&view(&d, top, 20, &[]), 100);
    }
    s.idle(500);
    let origin = s.pane().origin;
    // The terminal grows by four rows: more of the same text.
    let ev = s.feed(&view(&d, 50, 24, &[]), 100);
    assert!(ev.contains(&FrameEvent::Attached { frame: id }), "{ev:?}");
    assert_eq!(
        (s.pane().id, s.pane().origin, s.pane().rect),
        (id, origin, [0, 0, COLS, 24])
    );
    assert!(!s.pane().usable);
    s.idle(1600);
    assert!(s.pane().usable);
    assert_eq!(s.f.text(id, 0, 2), d[40..42].to_vec());
}

#[test]
fn resized_pane_with_little_text_keeps_its_frame() {
    // An empty shell: one prompt row cannot tell the pane by content.
    let shell = |cols: u16, rows: u16| {
        let mut g = Grid::new(cols, rows);
        put(&mut g, 0, 0, "$ ");
        g
    };
    let mut s = Sim::new();
    s.settle(&shell(COLS, 14));
    let id = s.pane().id;
    let ev = s.feed(&shell(COLS - 20, 10), 100);
    assert!(ev.contains(&FrameEvent::Attached { frame: id }), "{ev:?}");
    assert_eq!(s.pane().id, id);
    assert_eq!(s.panes().len(), 1);
}

#[test]
fn transcript_with_prompt_box() {
    // A coding-agent TUI: a transcript that scrolls, a prompt between two
    // rules, a status line.
    let mut d = doc(300);
    let rule = "─".repeat(COLS as usize);
    let screen = |d: &[String], top: usize| {
        view(
            &d[top..],
            0,
            18,
            &[&rule, "> ask anything", &rule, "  ? for shortcuts"],
        )
    };
    let mut s = Sim::new();
    s.settle(&screen(&d, 0));
    let id = s.pane().id;
    assert_eq!(s.pane().rect, [0, 0, COLS, 18]);
    for top in 1..40 {
        let ev = s.feed(&screen(&d, top), 60);
        assert_eq!(
            ev,
            vec![FrameEvent::Scroll {
                frame: id,
                dx: 0,
                dy: 1
            }]
        );
    }
    assert!(s.pane().usable);
    s.idle(300);
    // A rule inside the transcript scrolls by: rules are no longer
    // believed, the frame survives in a larger rectangle.
    d[60] = rule.clone();
    for top in 40..50 {
        s.feed(&screen(&d, top), 60);
    }
    s.idle(2000);
    for top in 50..56 {
        s.feed(&screen(&d, top), 60);
    }
    let p = s.pane();
    assert_eq!(p.id, id);
    assert_eq!(p.origin, [0, 55]);
    assert_eq!(
        p.rect,
        [0, 0, COLS, 18],
        "the prompt box is learned as chrome"
    );
    assert_eq!(s.f.text(id, 3, 5), d[3..5].to_vec());
}

// -- robustness --------------------------------------------------------

struct Lcg(u64);

impl Lcg {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

#[test]
fn random_screens_do_not_break_anything() {
    let glyphs = [
        "a", "b", " ", " ", " ", "│", "─", "┌", "┐", "└", "┘", "┼", "|", "-", "1", "2", "世",
    ];
    for seed in 0..12u64 {
        let mut rng = Lcg(seed * 7919 + 1);
        let mut s = Sim::new();
        let (mut cols, mut rows) = (1 + rng.next(40) as u16, 1 + rng.next(16) as u16);
        let mut g = Grid::new(cols, rows);
        let mut max_id = 0;
        for _ in 0..120 {
            match rng.next(10) {
                0 => {
                    (cols, rows) = (1 + rng.next(40) as u16, 1 + rng.next(16) as u16);
                    g = Grid::new(cols, rows);
                }
                1 => g = Grid::new(cols, rows),
                2 => {
                    // Scroll up by one.
                    let mut n = Grid::new(cols, rows);
                    for r in 1..rows {
                        for c in 0..cols {
                            *n.cell_mut(c, r - 1) = g.cell(c, r).clone();
                        }
                    }
                    g = n;
                }
                3 => {
                    let r = rng.next(rows as u64) as u16;
                    let c = glyphs[rng.next(glyphs.len() as u64) as usize];
                    for x in 0..cols {
                        g.put(
                            x,
                            r,
                            Cell::narrow(if c == "世" { "x" } else { c }, Style::default()),
                        );
                    }
                    if rng.next(2) == 0 {
                        inverse(&mut g, Rect::new(0, r, cols, 1));
                    }
                }
                4 => {
                    let c = rng.next(cols as u64) as u16;
                    for y in 0..rows {
                        g.put(c, y, Cell::narrow("│", Style::default()));
                    }
                }
                _ => {
                    for _ in 0..1 + rng.next(30) {
                        let (c, r) = (rng.next(cols as u64) as u16, rng.next(rows as u64) as u16);
                        let t = glyphs[rng.next(glyphs.len() as u64) as usize];
                        if t == "世" {
                            g.put(c, r, Cell::wide(t, Style::default()));
                        } else {
                            g.put(c, r, Cell::narrow(t, Style::default()));
                        }
                    }
                }
            }
            s.cursor = (rng.next(cols as u64) as u16, rng.next(rows as u64) as u16);
            s.alt = rng.next(20) == 0;
            let ev = s.feed(&g, rng.next(400));
            for e in &ev {
                if let FrameEvent::Added { frame } = e {
                    assert!(*frame > max_id, "ids grow");
                    max_id = *frame;
                }
            }
            // Every query answers, every frame on screen is inside it.
            for i in s.f.list() {
                let info = s.f.info(i.id).unwrap();
                if i.state != FrameState::Inactive {
                    assert!(
                        info.rect.right() <= cols && info.rect.bottom() <= rows,
                        "{i:?}"
                    );
                    assert!(!info.rect.is_empty() || cols == 0);
                }
                s.f.text(i.id, i.extent[0] - 2, i.extent[0] + 5);
                s.f.find(i.id, &lit("a"), true);
                s.f.heat(i.id).unwrap().digits();
                s.f.place(i.id, 2, 1, Prefer::TopRight, &[]);
            }
            for name in ["active", "largest", "quietest"] {
                assert!(s.f.resolve(&FrameSel::Name(name.into())).is_some());
            }
            s.f.at(s.cursor.0, s.cursor.1).unwrap();
            // The wake time moves on.
            if let Some(w) = s.f.next_wake() {
                assert!(w > s.now, "wake {w:?} at {:?}", s.now);
            }
        }
    }
}

/// Counts how often it is asked; knows a screen by its first row.
struct Counting(std::sync::Arc<std::sync::atomic::AtomicUsize>);

impl TuiSupport for Counting {
    fn name(&self) -> &'static str {
        "counting"
    }

    fn detect(&self, pane: &PaneView) -> f32 {
        self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if pane.row_text(0).starts_with("APP") {
            1.0
        } else {
            0.0
        }
    }
}

#[test]
fn presets_are_not_looked_for_on_every_key() {
    use std::sync::atomic::Ordering;
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut s = Sim::with(
        FrameConfig::default(),
        vec![Box::new(Counting(calls.clone()))],
    );
    let d = doc(40);
    let screen = |typed: &str| {
        let mut g = view(&d, 0, 19, &[""]);
        put(&mut g, 0, 19, typed);
        g
    };
    s.settle(&screen("$"));
    assert_eq!(s.pane().support, None);
    // Keys echoed on one row, 10 ms apart: asked on the first, the
    // last time being two seconds ago, then not.
    s.feed(&screen("$ w"), 10);
    let before = calls.load(Ordering::Relaxed);
    for n in 1..=20 {
        s.feed(&screen(&format!("$ {}", "x".repeat(n))), 10);
    }
    assert_eq!(calls.load(Ordering::Relaxed), before);
    // A second later one key asks again, once for the screen.
    s.feed(&screen("$ y"), 1100);
    assert_eq!(calls.load(Ordering::Relaxed), before + 1);
    // An app that paints several rows is seen in the same burst.
    let mut g = screen("$ y");
    put(&mut g, 0, 0, "APP header                  ");
    put(&mut g, 0, 1, "second row                  ");
    s.feed(&g, 10);
    assert_eq!(s.pane().support.as_deref(), Some("counting"));
}

struct Halves;

impl TuiSupport for Halves {
    fn name(&self) -> &'static str {
        "halves"
    }

    fn detect(&self, pane: &PaneView) -> f32 {
        if pane.title == "halves" { 1.0 } else { 0.0 }
    }

    fn segment(&self, area: &PaneView) -> Option<Vec<Rect>> {
        let w = area.rect.w / 2;
        Some(vec![
            Rect::new(0, 0, w, area.rect.h),
            Rect::new(w, 0, area.rect.w - w, area.rect.h),
        ])
    }
}

#[test]
fn plugin_segmentation_replaces_the_generic_one() {
    let mut s = Sim::with(FrameConfig::default(), vec![Box::new(Halves)]);
    let g = view(&doc(30), 0, 20, &[]);
    s.settle(&g);
    assert_eq!(s.rects(), vec![[0, 0, COLS, 20]]);
    s.title = "halves".into();
    let mut g2 = g.clone();
    put(&mut g2, 0, 0, "x");
    s.feed(&g2, 10);
    s.idle(200);
    assert_eq!(s.rects(), vec![[0, 0, 30, 20], [30, 0, 30, 20]]);
    // Panes born on a tick meet the plugins at the next burst.
    s.feed(&g2, 10);
    assert_eq!(s.panes()[0].support.as_deref(), Some("halves"));
}

/// An app told by `MILLER` on its first row: a title row, a list and a
/// preview, side by side with no rule.
struct Miller;

impl Miller {
    fn area(pane: &PaneView) -> Option<Rect> {
        [pane.rect, pane.area].into_iter().find(|a| {
            let row: String = (a.x..a.right())
                .map(|x| pane.grid.cell(x, a.y).text.as_str())
                .collect();
            row.starts_with("MILLER")
        })
    }

    fn parts(a: Rect) -> [Rect; 3] {
        let w = a.w / 2;
        [
            Rect::new(a.x, a.y, a.w, 1),
            Rect::new(a.x, a.y + 1, w, a.h - 1),
            Rect::new(a.x + w, a.y + 1, a.w - w, a.h - 1),
        ]
    }
}

impl TuiSupport for Miller {
    fn name(&self) -> &'static str {
        "miller"
    }

    fn detect(&self, pane: &PaneView) -> f32 {
        if Miller::area(pane).is_some() {
            1.0
        } else {
            0.0
        }
    }

    fn frame_key(&self, pane: &PaneView) -> Option<String> {
        let a = Miller::area(pane)?;
        (pane.rect == Miller::parts(a)[1]).then(|| "miller:list".into())
    }

    fn segment(&self, area: &PaneView) -> Option<Vec<Rect>> {
        let a = Miller::area(area).filter(|a| *a == area.rect)?;
        Some(Miller::parts(a).to_vec())
    }

    fn tuning(&self, pane: &PaneView) -> crate::plugin::Tuning {
        crate::plugin::Tuning {
            monitor: Miller::area(pane).is_some_and(|a| pane.rect == Miller::parts(a)[2]),
            ..Default::default()
        }
    }
}

/// A rule down column 30; `MILLER` right of it, showing `list` and
/// `preview` from their tops.
fn beside(d: &[String], list: usize, preview: usize) -> Grid {
    let mut g = view(d, 0, 20, &[]);
    for y in 0..20 {
        put(&mut g, 29, y, " │");
        put(&mut g, 31, y, &" ".repeat(29));
    }
    put(&mut g, 31, 0, "MILLER");
    for y in 1..20usize {
        put(&mut g, 31, y as u16, &format!("entry {:03}", list + y));
        put(&mut g, 45, y as u16, &format!("word {:03} x", preview + y));
    }
    g
}

#[test]
fn a_preset_splits_a_pane_of_another_app() {
    let mut s = Sim::with(FrameConfig::default(), vec![Box::new(Miller)]);
    let d = doc(400);
    s.settle(&beside(&d, 0, 0));
    assert_eq!(
        s.rects(),
        vec![[0, 0, 30, 20], [31, 1, 14, 19], [45, 1, 15, 19]]
    );
    let p = s.panes();
    assert_eq!(p[0].support, None);
    assert_eq!(p[1].support.as_deref(), Some("miller"));
    assert_eq!(p[1].key.as_deref(), Some("miller:list"));
    assert_eq!(p[2].key, None);
    // The title row is chrome: one row is below a pane.
    assert!(s.f.list().iter().any(|f| {
        f.kind == FrameKind::Chrome && f.state != FrameState::Inactive && f.rect == [31, 0, 29, 1]
    }));
    // The tuning is the pane's: the preview is rewritten in place, the
    // list scrolls.
    let (list, preview) = (p[1].id, p[2].id);
    for (top, shown) in [(1, 150), (2, 7), (3, 300)] {
        s.feed(&beside(&d, top, shown), 700);
        let p = s.panes();
        assert_eq!((p[1].id, p[1].origin), (list, [0, top as i64]));
        assert_eq!((p[2].id, p[2].origin), (preview, [0, 0]));
    }
    // The app leaves: the pane is whole again.
    let mut g = view(&d, 0, 20, &[]);
    for y in 0..20 {
        put(&mut g, 29, y, " │");
        put(&mut g, 31, y, &" ".repeat(29));
        put(&mut g, 31, y, "$");
    }
    s.settle(&g);
    assert_eq!(s.rects(), vec![[0, 0, 30, 20], [31, 0, 29, 20]]);
}

/// A paint cut in two bursts: the rows, then the one row a preset is
/// known by (a ruler), and nothing after.
#[test]
fn preset_sign_alone_in_a_second_burst() {
    let mut s = Sim::with(FrameConfig::default(), vec![Box::new(Fake)]);
    let d = doc(100);
    s.settle(&view(&d, 0, 0, &[""; 20]));
    assert_eq!(s.pane().support, None);
    s.feed(&view(&d, 0, 20, &[]), 50);
    assert_eq!(s.pane().support, None);
    s.feed(&view(&d, 0, 19, &["FAKE a.txt 0"]), 20);
    assert_eq!(s.pane().support.as_deref(), Some("fake"));
    assert_eq!(s.pane().key.as_deref(), Some("a.txt"));
    s.idle(3000);
    assert_eq!(s.pane().support.as_deref(), Some("fake"));
}

/// The same in three: a row alone, then the sign alone on another.
#[test]
fn preset_sign_after_another_lone_row() {
    let mut s = Sim::with(FrameConfig::default(), vec![Box::new(Fake)]);
    let d = doc(100);
    s.settle(&view(&d, 0, 0, &[""; 20]));
    s.feed(&view(&d, 0, 18, &["", ""]), 50);
    let mut g = view(&d, 0, 18, &["", ""]);
    put(&mut g, 0, 18, "a row alone");
    s.feed(&g, 20);
    put(&mut g, 0, 19, "FAKE a.txt 0");
    s.feed(&g, 20);
    assert_eq!(s.pane().support.as_deref(), Some("fake"));
}

#[test]
fn the_first_page_tells_the_prompt_row() {
    // On the alternate screen one page is enough: the prompt is not
    // remembered between the first page and the second.
    let mut p = Pager::open(doc(300), 20, false);
    let id = p.s.pane().id;
    p.down(19);
    p.s.idle(300);
    let info = p.s.pane();
    assert_eq!(info.rect, [0, 0, COLS, 19]);
    assert_eq!(info.extent, [0, 37]);
    assert_eq!(p.s.f.text(id, 0, 38), p.doc[..38].to_vec());
    // The prompt erased in a burst of its own, as a key does: the row
    // that was erased did not travel.
    let mut p = Pager::open(doc(300), 20, false);
    p.down_late(19);
    p.s.idle(300);
    let info = p.s.pane();
    assert_eq!((info.rect, info.extent), ([0, 0, COLS, 19], [0, 37]));
}

#[test]
fn feeds_that_end_on_the_prompt_are_not_pieces() {
    // A page and part of the next, 2 ms apart.
    let mut p = Pager::open(doc(300), 20, false);
    let id = p.s.pane().id;
    p.down(19);
    p.down(19);
    let out = format!("\r\x1b[K{}{}", p.lines(p.top + 19, 5), p.prompt());
    p.step_after(&out, 2);
    p.top += 5;
    assert_eq!(p.origin(), 43);
    // A wheel flick: three lines at a time, a millisecond apart, two
    // screens in all.
    for n in 1..=14 {
        let out = format!("\r\x1b[K{}{}", p.lines(p.top + 19, 3), p.prompt());
        p.step_after(&out, 1);
        p.top += 3;
        assert_eq!(p.origin(), 43 + 3 * n);
    }
    p.s.idle(300);
    let info = p.s.pane();
    assert_eq!(info.extent, [0, 103], "no island: {info:?}");
    // Rows that went through in less than 10 ms are not remembered.
    assert_eq!(p.s.f.text(id, 0, 38), p.doc[..38].to_vec());
    assert_eq!(p.s.f.text(id, 85, 104), p.doc[85..104].to_vec());
}

#[test]
fn a_share_on_the_prompt_orders_the_islands() {
    let slot = |oy: i64| oy / ext::ISLAND_GAP;
    let mut p = Pager::open(doc(300), 20, false);
    let id = p.s.pane().id;
    p.says = Some("12%");
    p.down(19);
    // The end, then the top again, then the middle: the middle island
    // is put between the two, each near its rows (38 rows are 12 %).
    p.says = Some("(END)");
    p.skip_to(281);
    let end = p.origin();
    assert_eq!((slot(end), end % ext::ISLAND_GAP), (2, 316 - 19));
    p.says = None;
    p.jump_top();
    assert_eq!(p.origin(), 0);
    p.says = Some("50%");
    p.skip_to(140);
    let mid = p.origin();
    assert_eq!((slot(mid), mid % ext::ISLAND_GAP), (1, 158 - 19));
    // No share: below everything, as before.
    p.says = None;
    p.jump_top();
    p.skip_to(200);
    assert_eq!(slot(p.origin()), 4);
    // Walked into, the middle island is merged exactly.
    p.jump_top();
    p.down(19);
    p.says = Some("50%");
    p.skip_to(140);
    assert_eq!(p.origin(), mid);
    p.says = None;
    while p.top > 19 {
        let n = (p.top - 19).min(19);
        p.up(n);
    }
    assert_eq!(p.origin(), 19);
    p.s.idle(300);
    assert_eq!(p.s.f.text(id, 0, 159), p.doc[..159].to_vec());
}

#[test]
fn shares_read_on_a_prompt() {
    assert_eq!(progress_of("(END)"), Some(1.0));
    assert_eq!(progress_of("long.txt (END)  "), Some(1.0));
    assert_eq!(progress_of("--More--(20%)"), Some(0.2));
    assert_eq!(progress_of("long.txt lines 1-28/300 9%"), Some(0.09));
    assert_eq!(progress_of("50%"), Some(0.5));
    assert_eq!(progress_of(":"), None);
    assert_eq!(progress_of("load 250%"), None);
    assert_eq!(progress_of("100% done"), None);
    assert_eq!(progress_of("%"), None);
}

/// Knows a rectangle by `STACK` on its first row: four rows, then the
/// rest.
struct Stack;

impl TuiSupport for Stack {
    fn name(&self) -> &'static str {
        "stack"
    }

    fn detect(&self, pane: &PaneView) -> f32 {
        if pane.row_text(0).starts_with("STACK") {
            1.0
        } else {
            0.0
        }
    }

    fn segment(&self, area: &PaneView) -> Option<Vec<Rect>> {
        let r = area.rect;
        Some(vec![
            Rect::new(r.x, r.y, r.w, 4),
            Rect::new(r.x, r.y + 4, r.w, r.h - 4),
        ])
    }
}

#[test]
fn a_preset_inside_a_pane_of_a_preset() {
    let mut s = Sim::with(
        FrameConfig::default(),
        vec![Box::new(Halves), Box::new(Stack)],
    );
    s.title = "halves".into();
    let d = doc(40);
    let mut g = view(&d, 0, 20, &[]);
    s.settle(&g);
    let rects = |s: &Sim| s.panes().iter().map(|p| p.rect).collect::<Vec<_>>();
    assert_eq!(rects(&s), [[0, 0, 30, 20], [30, 0, 30, 20]]);
    // An app the second preset knows starts in the left pane: cut once
    // more, and no further (its first pane starts with `STACK` too).
    put(&mut g, 0, 0, "STACK of two          ");
    put(&mut g, 0, 1, "another row           ");
    s.settle(&g);
    assert_eq!(rects(&s), [[0, 0, 30, 4], [30, 0, 30, 20], [0, 4, 30, 16]]);
    assert!(s.panes().iter().all(|p| p.usable));
    // It leaves: the pane of the first preset again.
    put(&mut g, 0, 0, "line 0000 abcdefghij  ");
    put(&mut g, 0, 1, "line 0001 abcdefghij  ");
    s.settle(&g);
    assert_eq!(rects(&s), [[0, 0, 30, 20], [30, 0, 30, 20]]);
}

/// Knows the screen by its title, cuts nothing.
struct Host;

impl TuiSupport for Host {
    fn name(&self) -> &'static str {
        "host"
    }

    fn detect(&self, pane: &PaneView) -> f32 {
        if pane.title == "host" { 1.0 } else { 0.0 }
    }
}

#[test]
fn the_screen_is_cut_by_the_surest_preset_only() {
    // An app at the top left of a host that fills the screen: the app's
    // preset takes the screen for its own, the host's is surer or first.
    let mut s = Sim::with(
        FrameConfig::default(),
        vec![Box::new(Host), Box::new(Stack)],
    );
    let d = doc(40);
    let mut g = view(&d, 0, 20, &[]);
    put(&mut g, 0, 0, "STACK of two          ");
    s.settle(&g);
    assert_eq!(s.panes().len(), 2);
    s.title = "host".into();
    put(&mut g, 0, 1, "another row           ");
    s.settle(&g);
    assert_eq!(s.panes().len(), 1);
    assert_eq!(s.pane().support.as_deref(), Some("host"));
}

#[test]
fn a_rule_from_top_to_bottom_cuts_before_a_preset_is_asked() {
    // An app left of a rule, above a status bar: its preset is asked of
    // its side, not of the two.
    let mut s = Sim::with(
        FrameConfig::default(),
        vec![Box::new(Host), Box::new(Stack)],
    );
    s.title = "host".into();
    let d = doc(40);
    let mut g = view(&d, 0, 19, &["status"]);
    inverse(&mut g, Rect::new(0, 19, COLS, 1));
    for y in 0..19 {
        put(&mut g, 30, y, "│");
    }
    put(&mut g, 0, 0, "STACK of two");
    s.settle(&g);
    let rects: Vec<_> = s.panes().iter().map(|p| p.rect).collect();
    assert_eq!(rects, [[0, 0, 30, 4], [31, 0, 29, 19], [0, 4, 30, 15]]);
}

#[test]
fn ink_of_a_row_out_of_the_view_is_remembered() {
    let d = doc(200);
    let mut s = Sim::new();
    s.settle(&view(&d, 0, 20, &[]));
    let id = s.pane().id;
    for top in 1..=30 {
        s.feed(&view(&d, top, 20, &[]), 30);
    }
    s.idle(500);
    // Row 3 left by the top; row 60 was never seen.
    let text: Vec<char> = s.f.text(id, 3, 4)[0].chars().collect();
    let ink = s.f.ink_row(id, 3, 2, 12).unwrap();
    for (k, got) in ink.iter().enumerate() {
        assert_eq!(*got, text.get(k + 2).is_some_and(|c| *c != ' '), "{k}");
    }
    assert!(ink.contains(&true));
    assert_eq!(s.f.ink_row(id, 60, 0, 12), None);
    assert_eq!(s.f.ink_row(RAW, 3, 0, 12), None);
}

#[test]
fn a_page_with_two_rows_of_overlap_is_a_scroll() {
    // An editor's page down keeps the last two rows at the top, and
    // repaints: no scroll counted, two rows of twenty align.
    let d = doc(200);
    let mut s = Sim::new();
    s.settle(&view(&d, 0, 20, &[]));
    let id = s.pane().id;
    for page in 1..=3 {
        let ev = s.feed(&view(&d, 18 * page, 20, &[]), 300);
        assert!(ev.contains(&FrameEvent::Scroll {
            frame: id,
            dx: 0,
            dy: 18
        }));
        assert_eq!(s.pane().origin, [0, 18 * page as i64]);
    }
    s.feed(&view(&d, 36, 20, &[]), 300);
    assert_eq!(s.pane().origin, [0, 36]);
    s.idle(300);
    assert_eq!(s.pane().extent, [0, 73]);
    // One row in common is not enough.
    s.feed(&view(&d, 150, 20, &[]), 300);
    s.feed(&view(&d, 169, 20, &[]), 300);
    assert_ne!(s.pane().origin, [0, 169]);
}

fn scrolled(ev: &[FrameEvent]) -> Option<i64> {
    ev.iter().find_map(|e| match e {
        FrameEvent::Scroll { dy, .. } => Some(*dy),
        _ => None,
    })
}

#[test]
fn a_page_asked_by_a_key_is_stitched_on_one_row() {
    let d = doc(400);
    let mut s = Sim::new();
    s.settle(&view(&d, 150, 20, &[]));
    let id = s.pane().id;
    let oy = s.pane().origin[1];
    s.f.paged(1, None, s.now);
    let ev = s.feed(&view(&d, 169, 20, &[]), 30);
    assert_eq!(scrolled(&ev), Some(19), "{ev:?}");
    // The wheel, on the pane.
    s.idle(500);
    s.f.paged(-1, Some((3, 3)), s.now);
    let ev = s.feed(&view(&d, 150, 20, &[]), 30);
    assert_eq!(scrolled(&ev), Some(-19), "{ev:?}");
    assert_eq!((s.pane().id, s.pane().origin[1]), (id, oy));
    // Clamped at the end: more rows in common.
    s.idle(500);
    s.f.paged(1, None, s.now);
    let ev = s.feed(&view(&d, 155, 20, &[]), 30);
    assert_eq!(scrolled(&ev), Some(5), "{ev:?}");
}

#[test]
fn a_page_is_not_stitched_the_other_way_nor_late_nor_elsewhere() {
    let d = doc(400);
    let page = |s: &mut Sim, dy: i8, at: Option<(u16, u16)>, wait: u64| {
        s.settle(&view(&d, 150, 20, &[]));
        s.f.paged(dy, at, s.now);
        let ev = s.feed(&view(&d, 169, 20, &[]), wait);
        scrolled(&ev)
    };
    assert_eq!(page(&mut Sim::new(), 1, None, 30), Some(19));
    assert_eq!(page(&mut Sim::new(), -1, None, 30), None);
    assert_eq!(page(&mut Sim::new(), 1, None, 400), None);
    assert_eq!(page(&mut Sim::new(), 1, Some((3, 40)), 30), None);
    // No row in common: given up.
    let mut s = Sim::new();
    s.settle(&view(&d, 150, 20, &[]));
    s.f.paged(1, None, s.now);
    assert_eq!(scrolled(&s.feed(&view(&d, 170, 20, &[]), 30)), None);
}

#[test]
fn a_page_is_not_stitched_on_a_row_that_tells_nothing() {
    // The row in common is short, or shown twice.
    for weak in ["}", "the same line"] {
        let mut d = doc(400);
        d[169] = weak.to_string();
        d[160] = "the same line".to_string();
        let mut s = Sim::new();
        s.settle(&view(&d, 150, 20, &[]));
        s.f.paged(1, None, s.now);
        let ev = s.feed(&view(&d, 169, 20, &[]), 30);
        assert_eq!(scrolled(&ev), None, "{weak}: {ev:?}");
    }
}

#[test]
fn a_page_is_stitched_under_chrome_not_learned() {
    let d = doc(400);
    let mut s = Sim::new();
    s.settle(&view(&d, 150, 19, &["150,1    37%"]));
    let oy = s.pane().origin[1];
    s.f.paged(1, None, s.now);
    let ev = s.feed(&view(&d, 168, 19, &["168,1    42%"]), 30);
    assert_eq!(scrolled(&ev), Some(18), "{ev:?}");
    s.idle(500);
    s.f.paged(1, None, s.now);
    let ev = s.feed(&view(&d, 186, 19, &["186,1    46%"]), 30);
    assert_eq!(scrolled(&ev), Some(18), "{ev:?}");
    // The ruler is chrome from now on.
    assert_eq!(s.pane().rect[3], 19);
    assert_eq!(s.pane().origin[1], oy + 36);
}
