// SPDX-License-Identifier: GPL-3.0-or-later
//! Widgets that ask, focus, chevrons.

use super::*;

/// Style of the composed cell at `(x, y)`.
fn style_at(rig: &Rig, x: u16, y: u16) -> Style {
    rig.scene.compose(&rig.grid, &rig.mock).cell(x, y).style
}

#[test]
fn asks_loud_then_quiet_in_the_order() {
    let mut rig = Rig::new(80, 20);
    for (owner, tag) in [(1, "a"), (1, "b"), (2, "c"), (2, "d")] {
        rig.declare(owner, tag, &[[6, 1]]);
    }
    let a = rig.show(1, Show::new("a"));
    let b = rig.show(1, Show::new("b"));
    let c = rig.show(2, Show::new("c"));
    let d = rig.show(2, Show::new("d"));
    assert!(rig.w.order().is_empty());
    assert_eq!(rig.w.next(), None);
    // Not its own, not there.
    assert_eq!(rig.w.ask(2, a, false), Err(WidgetError::NoWidget(a)));
    assert!(!rig.w.release(2, a));
    rig.w.ask(1, a, true).unwrap();
    rig.w.ask(1, b, false).unwrap();
    rig.w.ask(2, c, true).unwrap();
    rig.w.ask(2, d, false).unwrap();
    // The loud ones, then the quiet ones, by first ask.
    assert_eq!(rig.w.order(), [b, d, a, c]);
    rig.tick();
    assert_eq!(rig.info(a).asks, Some(Asks::Quiet));
    assert_eq!(rig.info(b).asks, Some(Asks::Loud));
    assert!(rig.events.iter().any(|e| e.id == b && e.asks.is_some()));
    // Asked again: the options change, the rank is kept.
    rig.w.ask(1, a, false).unwrap();
    assert_eq!(rig.w.order(), [a, b, d, c]);
    // Shown again: it still asks.
    rig.show(1, Show::new("a"));
    assert_eq!(rig.info(a).asks, Some(Asks::Loud));
    // A hidden owner is not in the order.
    rig.w.hide_owner(2, true);
    assert_eq!(rig.w.order(), [a, b]);
    rig.w.hide_owner(2, false);
    // Released, hidden: out.
    assert!(rig.w.release(1, a));
    rig.w.hide(2, d);
    assert_eq!(rig.w.order(), [b, c]);
    assert_eq!(rig.info(a).asks, None);
}

#[test]
fn focus_goes_down_the_order() {
    let mut rig = Rig::new(80, 20);
    rig.declare(1, "a", &[[6, 1]]);
    rig.declare(1, "b", &[[6, 1]]);
    rig.declare(2, "c", &[[6, 1]]);
    let a = rig.show(1, Show::new("a"));
    let b = rig.show(1, Show::new("b"));
    let c = rig.show(2, Show::new("c"));
    // One that does not ask, one that is not there.
    assert!(matches!(rig.w.focus(a), Err(WidgetError::NotUsable(_))));
    assert_eq!(rig.w.focus(99), Err(WidgetError::NoWidget(99)));
    rig.w.ask(1, a, true).unwrap();
    rig.w.ask(2, c, false).unwrap();
    assert_eq!(rig.w.focused(), None);
    assert_eq!(rig.w.next(), Some(c));
    rig.w.focus(c).unwrap();
    assert_eq!(rig.w.focused(), Some((c, 2)));
    assert_eq!(rig.w.next(), Some(a));
    rig.w.focus(a).unwrap();
    assert_eq!(rig.w.focused(), Some((a, 1)));
    rig.events.clear();
    rig.tick();
    assert!(rig.info(a).focused && !rig.info(c).focused);
    assert!(rig.events.iter().any(|e| e.id == a && e.focused));
    assert!(rig.events.iter().any(|e| e.id == c && !e.focused));
    // Past the last.
    assert_eq!(rig.w.next(), None);
    assert_eq!(rig.w.blur(), Some(a));
    assert_eq!(rig.w.blur(), None);
    // Ended by the app: release, hide, the connection.
    rig.w.focus(a).unwrap();
    rig.w.release(1, a);
    assert_eq!(rig.w.focused(), None);
    rig.w.focus(c).unwrap();
    rig.w.hide(2, c);
    assert_eq!(rig.w.focused(), None);
    rig.w.ask(1, b, false).unwrap();
    rig.w.focus(b).unwrap();
    rig.w.drop_owner(1);
    assert_eq!(rig.w.focused(), None);
}

#[test]
fn the_look_of_one_that_asks() {
    let mut rig = Rig::new(40, 12);
    rig.declare(1, "q", &[[10, 2]]);
    let id = rig.show(1, Show::new("q"));
    let [x, y, w, h] = rig.rect(id).unwrap();
    let cyan = Color::Indexed(14);
    let corner = |rig: &Rig| style_at(rig, x, y);
    // The title is on the bottom edge, right: ` q `.
    let title = |rig: &Rig| style_at(rig, x + w - 3, y + h - 1);
    let bold = ptyrc_vt::Attrs::BOLD;
    let dim = ptyrc_vt::Attrs::DIM;
    assert!(corner(&rig).attrs.contains(dim));
    // Quiet: its own border; the chevrons, next step in 200 ms.
    let step = Some(Duration::from_millis(20_200));
    rig.w.ask(1, id, true).unwrap();
    rig.tick();
    assert!(corner(&rig).attrs.contains(dim) && corner(&rig).fg == Color::Default);
    assert_eq!(rig.w.next_wake(), step);
    // Loud: bright cyan, not dim; the title bold. No chase.
    rig.w.ask(1, id, false).unwrap();
    rig.tick();
    assert_eq!(corner(&rig).fg, cyan);
    assert!(!corner(&rig).attrs.contains(dim) && !corner(&rig).attrs.contains(bold));
    assert!(title(&rig).attrs.contains(bold));
    assert_eq!(rig.w.next_wake(), step);
    assert_eq!(
        rig.shown()[y as usize],
        format!("{:x$}┌──────────┐", "", x = x as usize)
    );
    // Focused: bold, the title cyan too, a white chase of two runs.
    rig.w.focus(id).unwrap();
    rig.tick();
    assert_eq!(title(&rig).fg, cyan);
    assert!(title(&rig).attrs.contains(bold));
    assert_eq!(rig.w.next_wake(), Some(Duration::from_millis(20_050)));
    let white = |rig: &Rig| {
        let grid = rig.scene.compose(&rig.grid, &rig.mock);
        let cells = (0..h).flat_map(|dy| (0..w).map(move |dx| (x + dx, y + dy)));
        cells
            .filter(|(cx, cy)| grid.cell(*cx, *cy).style.fg == Color::Indexed(15))
            .count()
    };
    // Under the title: some of the 12 cells may be hidden by it.
    assert!((9..=12).contains(&white(&rig)), "{}", white(&rig));
    assert_eq!(
        rig.shown()[y as usize],
        format!("{:x$}┌──────────┐", "", x = x as usize)
    );
    // The focus lost: loud again, still; the lit chevron is white.
    rig.w.blur();
    rig.tick();
    assert_eq!(white(&rig), 1);
    assert_eq!(corner(&rig).fg, cyan);
    assert_eq!(rig.w.next_wake(), step);
    // Released: its own; nothing moves.
    rig.w.release(1, id);
    rig.tick();
    assert!(corner(&rig).attrs.contains(dim));
    assert_eq!(rig.w.next_wake(), None);
}

#[test]
fn focused_is_zoomed_then_back() {
    let mut rig = Rig::new(40, 12);
    rig.declare(1, "q", &[[6, 1], [20, 5]]);
    let small = Show {
        prefer: Prefer::TopLeft,
        fill: 0.1,
        ..Show::new("q")
    };
    let id = rig.show(1, small.clone());
    let place = rig.rect(id).unwrap();
    assert_eq!(place, [1, 1, 8, 3]);
    let layer = |rig: &Rig| rig.scene.list().into_iter().next().unwrap().layer;
    assert_eq!(layer(&rig), Layer::BACK.0);
    rig.w.ask(1, id, false).unwrap();
    rig.w.focus(id).unwrap();
    // At once: the largest variant, centred, the gap kept; over nothing,
    // no blackout.
    rig.tick();
    let info = rig.info(id);
    assert_eq!(info.variant.as_deref(), Some("20x5"));
    assert_eq!(info.rect, Some([9, 2, 22, 7]));
    assert!(!info.over && !info.modal && info.focused);
    assert_eq!(layer(&rig), Layer::HUD.0);
    // Text written under it: never pressed nor evicted, the text hidden.
    rig.write(12, 4, "TYPED");
    rig.run(3000);
    assert_eq!(rig.rect(id), Some([9, 2, 22, 7]));
    assert!(!rig.shown()[4].contains("TYPED"));
    // The focus lost: laid out again as a new one, by its own options.
    rig.w.blur();
    rig.tick();
    let info = rig.info(id);
    assert_eq!((info.rect, info.over), (Some(place), false));
    assert_eq!(info.variant.as_deref(), Some("6x1"));
    assert_eq!(layer(&rig), Layer::BACK.0);
    assert!(rig.shown()[4].contains("TYPED"));

    // A layer given is kept.
    let front = Show {
        layer: Some(Layer::FRONT),
        ..small
    };
    rig.show(1, front);
    rig.w.focus(id).unwrap();
    rig.tick();
    assert_eq!(layer(&rig), Layer::FRONT.0);
}

#[test]
fn zoomed_over_another_blacks_it_out_and_evicts_it() {
    let mut rig = Rig::new(40, 12);
    rig.declare(1, "q", &[[6, 1], [20, 5]]);
    rig.declare(2, "b", &[[6, 1]]);
    let small = Show {
        prefer: Prefer::TopLeft,
        fill: 0.1,
        ..Show::new("q")
    };
    let id = rig.show(1, small);
    let centre = Show {
        prefer: Prefer::Center,
        fill: 0.1,
        ..Show::new("b")
    };
    let b = rig.show(2, centre);
    let cover = [7, 1, 26, 9];
    assert!(overlaps(rig.rect(b).unwrap(), cover));
    rig.w.ask(1, id, true).unwrap();
    rig.w.focus(id).unwrap();
    rig.tick();
    let info = rig.info(id);
    assert_eq!((info.rect, info.over), (Some([9, 2, 22, 7]), true));
    // The other one, under it, is evicted.
    rig.run(1000);
    assert!(rig.rect(b).is_none_or(|r| !overlaps(r, cover)));
    // The focus lost: no blackout left behind.
    rig.w.blur();
    rig.tick();
    assert!(!rig.info(id).over);
    assert_eq!(rig.rect(id), Some([1, 1, 8, 3]));
}

#[test]
fn focused_hidden_is_put_over_the_text() {
    let mut rig = full(40, 12);
    rig.declare(1, "q", &[[10, 2], [30, 6]]);
    let id = rig.show(1, Show::new("q"));
    assert_eq!(rig.info(id).state, WidgetState::Hidden);
    rig.w.ask(1, id, false).unwrap();
    // Hidden for want of a room: in the order.
    assert_eq!(rig.w.order(), [id]);
    rig.w.focus(id).unwrap();
    // At once.
    rig.tick();
    let info = rig.info(id);
    assert!(info.over && info.focused && !info.modal);
    assert_eq!(info.rect, Some([4, 2, 32, 8]));
    assert_eq!(rig.shown()[1], format!("xx{}xx", " ".repeat(36)));
    rig.run(3000);
    assert_eq!(rig.rect(id), Some([4, 2, 32, 8]));
    // The focus lost: laid out again as a new one; no room, hidden.
    rig.w.blur();
    rig.tick();
    let info = rig.info(id);
    assert_eq!((info.state, info.over), (WidgetState::Hidden, false));
    assert_eq!(rig.shown()[1], "x".repeat(40));
    assert_eq!(info.asks, Some(Asks::Loud));
}

#[test]
fn focus_lost_with_the_owner_or_the_frame() {
    let mut rig = Rig::new(40, 12);
    rig.declare(1, "q", &[[10, 2]]);
    let id = rig.show(1, Show::new("q"));
    rig.w.ask(1, id, false).unwrap();
    rig.w.focus(id).unwrap();
    rig.w.hide_owner(1, true);
    assert_eq!(rig.w.focused(), None);
    assert!(rig.w.order().is_empty());
    assert!(matches!(rig.w.focus(id), Err(WidgetError::NotUsable(_))));
    rig.w.hide_owner(1, false);
    rig.tick();
    rig.w.focus(id).unwrap();
    // The raw frame not usable for a while: the focus is kept, the
    // widget is still in the order.
    rig.mock.infos[0].usable = false;
    rig.w.touch();
    rig.tick();
    assert_eq!(rig.w.focused(), Some((id, 1)));
    assert_eq!(rig.w.order(), [id]);
    rig.mock.infos[0].usable = true;
    rig.w.blur();

    // A pane not usable: the focus is kept, the widget comes back with
    // its frame; out of the order meanwhile, and not to be focused.
    rig.mock.infos.push(surface(PANE, Rect::new(0, 0, 40, 12)));
    rig.declare(2, "p", &[[10, 2]]);
    let show = Show {
        frame: FrameSel::Id(PANE),
        ..Show::new("p")
    };
    let p = rig.show(2, show);
    rig.w.ask(2, p, false).unwrap();
    rig.w.focus(p).unwrap();
    rig.tick();
    let place = rig.rect(p);
    rig.mock.infos[1].usable = false;
    rig.w.touch();
    rig.tick();
    assert_eq!(rig.w.focused(), Some((p, 2)));
    assert!(rig.info(p).focused);
    assert_eq!(rig.w.order(), [id]);
    rig.w.blur();
    assert!(matches!(rig.w.focus(p), Err(WidgetError::NotUsable(_))));
    rig.mock.infos[1].usable = true;
    rig.w.touch();
    rig.tick();
    assert_eq!(rig.w.order(), [id, p]);
    rig.w.focus(p).unwrap();
    rig.tick();
    assert_eq!(rig.rect(p), place);
    // The frame forgotten: the focus is lost.
    rig.mock.infos.pop();
    rig.w.touch();
    rig.tick();
    assert_eq!(rig.w.focused(), None);
    assert_eq!(rig.w.order(), [id]);
}

/// The bottom edge of a composed widget, and the styles of its cells.
fn bottom(c: &Content) -> (String, Vec<StyleSpec>) {
    let row = c.cells.as_ref().unwrap().last().unwrap();
    let text = row.iter().map(|r| r.t.as_str()).collect();
    let styles = row
        .iter()
        .flat_map(|r| r.t.chars().map(move |_| r.style))
        .collect();
    (text, styles)
}

#[test]
fn chevrons_before_the_title() {
    let plain = BorderSpec::default();
    let lit = Color::Indexed(15);
    let with = |accent, step| Motion {
        chase: None,
        chevrons: Some(Chevrons { accent, step }),
    };
    let loud = super::accent(Asks::Loud);
    let quiet = super::accent(Asks::Quiet);
    let c = compose_at(&plain, "clock", None, 12, 1, with(loud, 0), [0; 4]);
    let (text, styles) = bottom(&c);
    assert_eq!(text, "└─ >>> clock ┘");
    // The first lit, white and bold; the two others bright cyan.
    assert_eq!(styles[3].fg, Some(ColorSpec(lit)));
    assert!(styles[3].bold);
    for i in [4, 5] {
        assert_eq!(styles[i].fg, Some(ColorSpec(Color::Indexed(14))));
        assert!(!styles[i].dim);
    }
    // Quiet: cyan, dim. The highlight runs left to right.
    let c = compose_at(&plain, "clock", None, 12, 1, with(quiet, 4), [0; 4]);
    let (_, styles) = bottom(&c);
    assert_eq!(styles[4].fg, Some(ColorSpec(lit)));
    assert_eq!(styles[3].fg, Some(ColorSpec(Color::Indexed(6))));
    assert!(styles[3].dim && styles[5].dim);
    // Short of room: dropped first, the title cut after as without.
    let c = compose_at(&plain, "clock", None, 9, 1, with(loud, 0), [0; 4]);
    assert_eq!(bottom(&c).0, "└── clock ┘");
    assert!(!chevrons_fit(&plain, "clock", 9));
    assert!(chevrons_fit(&plain, "clock", 11));
    let c = compose_at(&plain, "a long title", None, 9, 1, with(loud, 0), [0; 4]);
    assert_eq!(
        bottom(&c).0,
        compose(&plain, "a long title", None, 9, 1).cells.unwrap()[2]
            .iter()
            .map(|r| r.t.as_str())
            .collect::<String>()
    );
    // No title: the chevrons alone. No border: nothing.
    let c = compose_at(&plain, "", None, 6, 1, with(loud, 0), [0; 4]);
    assert_eq!(bottom(&c).0, "└─ >>> ┘");
    assert!(!chevrons_fit(&BorderSpec::none(), "", 6));
    let none = compose_at(&BorderSpec::none(), "", None, 6, 1, with(loud, 0), [0; 4]);
    assert_eq!(none, compose(&BorderSpec::none(), "", None, 6, 1));
}

#[test]
fn chevron_step_is_a_function_of_time() {
    let at = Duration::from_millis;
    assert_eq!(Chevrons::step(at(0)), 0);
    assert_eq!(Chevrons::step(at(199)), 0);
    assert_eq!(Chevrons::step(at(200)), 1);
    assert_eq!(Chevrons::step(at(20_450)), 102);
    assert_eq!(Chevrons::next(at(20_450)), at(20_600));
    assert_eq!(Chevrons::next(at(20_400)), at(20_600));
}

#[test]
fn chevrons_of_the_widgets_that_ask() {
    let mut rig = Rig::new(40, 12);
    rig.declare(1, "q", &[[10, 2]]);
    let id = rig.show(1, Show::new("q"));
    let [x, y, w, h] = rig.rect(id).unwrap();
    let edge = |rig: &Rig| rig.shown()[(y + h - 1) as usize][x as usize..].to_string();
    // The lit chevron: which of the three, if any.
    let lit = |rig: &Rig| {
        (0..3).find(|i| style_at(rig, x + w - 7 + i, y + h - 1).fg == Color::Indexed(15))
    };
    let plain = "└─────── q ┘".to_string();
    let asking = "└─── >>> q ┘".to_string();
    assert_eq!(edge(&rig).trim_end(), plain);
    assert_eq!(rig.w.next_wake(), None);
    for quiet in [false, true] {
        rig.w.ask(1, id, quiet).unwrap();
        rig.tick();
        assert_eq!(edge(&rig).trim_end(), asking);
        assert_eq!(lit(&rig), Some(100 % 3));
        // A step: one content update, the next chevron lit.
        rig.run(200);
        assert_eq!(lit(&rig), Some(101 % 3));
        assert_eq!(rig.info(id).rect, Some([x, y, w, h]));
        rig.run(400);
        assert_eq!(lit(&rig), Some(103 % 3));
    }
    // Focused: the chase says it, no chevrons.
    rig.w.focus(id).unwrap();
    rig.tick();
    let focused = rig.rect(id).unwrap();
    let row = &rig.shown()[(focused[1] + focused[3] - 1) as usize];
    assert!(!row.contains(">>>"), "{row}");
    rig.w.blur();
    rig.tick();
    // Hidden owner: costs nothing.
    rig.w.hide_owner(1, true);
    rig.tick();
    assert_eq!(rig.w.next_wake(), None);
    rig.w.hide_owner(1, false);
    rig.tick();
    assert!(rig.shown().iter().any(|r| r.contains(">>>")));
    // Asks no more: nothing, and nothing to wake for.
    rig.w.release(1, id);
    rig.tick();
    assert!(!rig.shown().iter().any(|r| r.contains(">>>")));
    assert_eq!(rig.w.next_wake(), None);
}
