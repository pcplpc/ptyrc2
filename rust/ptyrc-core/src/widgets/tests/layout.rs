// SPDX-License-Identifier: GPL-3.0-or-later
//! Layout: rooms ranked, margins, pressing, eviction, owners.

use super::*;

// Layout.

#[test]
fn alone_on_a_blank_screen_fill_and_centre() {
    let mut rig = Rig::new(80, 24);
    rig.declare(1, "t", &[[10, 3], [30, 8], [60, 16]]);
    let id = rig.show(1, Show::new("t"));
    // Room 1920 cells, half is 960: 62x18 (1116) is the nearest.
    let info = rig.info(id);
    assert_eq!(info.state, WidgetState::Placed);
    assert_eq!(info.variant.as_deref(), Some("60x16"));
    assert_eq!(info.size, Some([60, 16]));
    assert_eq!(info.rect, Some([9, 3, 62, 18]));
    assert_eq!(info.border.as_deref(), Some("plain"));
    assert_eq!(info.title, "t");
    let sprite = info.sprite.unwrap();
    assert!(rig.scene.contains(sprite));
    assert_eq!(rig.scene.list()[0].layer, -1);
    assert_eq!(
        rig.shown()[20],
        format!("{}└{} t ┘", " ".repeat(9), "─".repeat(57))
    );

    // fill 0.1: 192 cells: 32x10 (320) beats 12x5 (60).
    let mut show = Show::new("t");
    show.fill = 0.1;
    rig.show(1, show);
    assert_eq!(rig.rect(id), Some([24, 7, 32, 10]));
    assert_eq!(rig.w.list().len(), 1, "shown again: the same widget");
}

#[test]
fn text_cursor_panel_and_hot_cells_are_not_open() {
    let mut rig = Rig::new(40, 12);
    // Text on the left half, everywhere.
    for y in 0..12 {
        rig.write(0, y, &"x".repeat(18));
    }
    rig.run(2000);
    rig.declare(1, "t", &[[6, 2]]);
    let id = rig.show(1, Show::new("t"));
    // Room: columns 18..40 (22), gap 2 from the text, the margin 1 from
    // the edge: usable 19 columns, a widget of 8 centred: column 20 + 5.
    let [x, _, w, h] = rig.rect(id).unwrap();
    assert_eq!((x, w, h), (25, 8, 4));

    // The cursor row: never under a widget.
    let mut rig = Rig::new(20, 8);
    rig.cursor = Some((0, 2));
    rig.declare(1, "t", &[[16, 1]]);
    let id = rig.show(1, Show::new("t"));
    // Rows 0 and 1 are too few: under it, a row of gap, a row of margin
    // at the bottom.
    assert_eq!(rig.rect(id), Some([1, 4, 18, 3]));

    // A panel everywhere: hidden.
    let mut rig = Rig::new(20, 6);
    rig.mock.panel.push(Rect::new(0, 0, 20, 6));
    rig.declare(1, "t", &[[4, 1]]);
    let id = rig.show(1, Show::new("t"));
    assert_eq!(rig.info(id).state, WidgetState::Hidden);

    // Cells cleared just now: open after `quiet_ms`, with no change on
    // screen in between.
    let mut rig = Rig::new(20, 6);
    for y in 0..6 {
        rig.write(0, y, &"x".repeat(20));
    }
    rig.declare(1, "t", &[[4, 1]]);
    let id = rig.show(1, Show::new("t"));
    assert_eq!(rig.info(id).state, WidgetState::Hidden);
    for y in 0..6 {
        rig.clear(y);
    }
    rig.run(500);
    assert_eq!(rig.info(id).state, WidgetState::Hidden);
    rig.run(600);
    assert_eq!(rig.info(id).state, WidgetState::Placed);
}

#[test]
fn rooms_ranked_by_variant_then_prefer() {
    // Two rooms, left 30 columns, right 12: the left gives the larger.
    let mut rig = Rig::new(50, 10);
    for y in 0..10 {
        rig.write(30, y, &"x".repeat(8));
    }
    rig.run(2000);
    rig.declare(1, "t", &[[4, 2], [20, 4]]);
    let id = rig.show(1, Show::new("t"));
    assert_eq!(rig.info(id).variant.as_deref(), Some("20x4"));
    assert!(rig.rect(id).unwrap()[0] < 30);

    // Two equal rooms: `prefer` picks; `any`: the leftmost.
    let mut rig = Rig::new(50, 10);
    for y in 0..10 {
        rig.write(21, y, &"x".repeat(8));
    }
    rig.run(2000);
    rig.declare(1, "t", &[[6, 2]]);
    let id = rig.show(1, Show::new("t"));
    assert!(rig.rect(id).unwrap()[0] < 21);
    let mut show = Show::new("t");
    show.prefer = Prefer::TopRight;
    rig.show(1, show);
    assert!(rig.rect(id).unwrap()[0] > 29);
}

#[test]
fn prefer_names_the_side_of_the_room() {
    let mut rig = Rig::new(80, 24);
    rig.declare(1, "t", &[[10, 3]]);
    let mut at = |prefer: Prefer| {
        let mut show = Show::new("t");
        show.prefer = prefer;
        let id = rig.show(1, show);
        rig.rect(id).unwrap()
    };
    // The view less its margin of 1: 78x22 from (1, 1).
    assert_eq!(at(Prefer::Any), [34, 9, 12, 5]);
    assert_eq!(at(Prefer::Center), [34, 9, 12, 5]);
    assert_eq!(at(Prefer::TopRight), [67, 1, 12, 5]);
    assert_eq!(at(Prefer::Top), [34, 1, 12, 5]);
    assert_eq!(at(Prefer::Left), [1, 9, 12, 5]);
    assert_eq!(at(Prefer::BottomLeft), [1, 18, 12, 5]);

    // Not on an edge of the view: the gap is kept.
    let mut rig = Rig::new(80, 24);
    for y in 0..24 {
        rig.write(60, y, &"x".repeat(20));
    }
    rig.write(0, 0, &"x".repeat(60));
    rig.run(2000);
    rig.declare(1, "t", &[[10, 3]]);
    let mut show = Show::new("t");
    show.prefer = Prefer::TopRight;
    let id = rig.show(1, show);
    assert_eq!(rig.rect(id), Some([46, 2, 12, 5]));
}

#[test]
fn margin_from_the_edges_of_the_view() {
    let at = |margin: Option<u16>, prefer: Prefer| {
        let mut rig = Rig::new(30, 10);
        rig.declare(1, "t", &[[6, 2]]);
        let id = rig.show(
            1,
            Show {
                prefer,
                margin,
                ..Show::new("t")
            },
        );
        rig.rect(id)
    };
    // Default: one cell off every edge.
    assert_eq!(at(None, Prefer::TopLeft), Some([1, 1, 8, 4]));
    assert_eq!(at(None, Prefer::BottomRight), Some([21, 5, 8, 4]));
    assert_eq!(at(Some(1), Prefer::TopRight), Some([21, 1, 8, 4]));
    // 0: flush.
    assert_eq!(at(Some(0), Prefer::TopLeft), Some([0, 0, 8, 4]));
    assert_eq!(at(Some(0), Prefer::BottomRight), Some([22, 6, 8, 4]));
    assert_eq!(at(Some(3), Prefer::BottomLeft), Some([3, 3, 8, 4]));

    // The config's default, for a show that gives none.
    let mut rig = Rig::new(30, 10);
    rig.w = Widgets::new(WidgetConfig {
        margin: 0,
        ..WidgetConfig::default()
    });
    rig.declare(1, "t", &[[6, 2]]);
    let mut show = Show::new("t");
    show.prefer = Prefer::TopRight;
    let id = rig.show(1, show.clone());
    assert_eq!(rig.rect(id), Some([22, 0, 8, 4]));
    show.margin = Some(2);
    rig.show(1, show);
    assert_eq!(rig.rect(id), Some([20, 2, 8, 4]));

    // Out of bounds: refused.
    let mut rig = Rig::new(30, 10);
    rig.declare(1, "t", &[[6, 2]]);
    let mut show = Show::new("t");
    show.margin = Some(MAX_MARGIN + 1);
    assert!(
        matches!(rig.w.show(1, show), Err(WidgetError::BadParams(m)) if m.starts_with("margin"))
    );

    // From the view's edge, not the room's: ink on column 0, margin 4:
    // max(gap 2 from the ink, 4 - 1) from column 1.
    let mut rig = Rig::new(30, 14);
    for y in 0..14 {
        rig.write(0, y, "x");
    }
    rig.run(2000);
    rig.declare(1, "t", &[[6, 2]]);
    let mut show = Show::new("t");
    show.prefer = Prefer::TopLeft;
    show.margin = Some(4);
    let id = rig.show(1, show);
    assert_eq!(rig.rect(id), Some([4, 4, 8, 4]));

    // No border: kept from the content.
    let mut rig = Rig::new(30, 10);
    rig.declare(1, "t", &[[6, 2]]);
    let mut show = Show::new("t");
    show.prefer = Prefer::BottomRight;
    show.border = Some(Border::Name("none".into()));
    let id = rig.show(1, show);
    assert_eq!(rig.rect(id), Some([23, 7, 6, 2]));
}

#[test]
fn margin_too_large_for_the_view_hides() {
    // 8x4 outer in a 10x4 view: no room with the margin; never dropped.
    let mut rig = Rig::new(10, 4);
    rig.declare(1, "t", &[[6, 2]]);
    let id = rig.show(1, Show::new("t"));
    assert_eq!(rig.info(id).state, WidgetState::Hidden);
    let mut show = Show::new("t");
    show.margin = Some(0);
    rig.show(1, show);
    assert_eq!(rig.rect(id), Some([1, 0, 8, 4]));
}

#[test]
fn view_shrunk_into_the_margin_presses() {
    let mut rig = Rig::new(30, 10);
    rig.declare(1, "t", &[[6, 2]]);
    let mut show = Show::new("t");
    show.prefer = Prefer::TopRight;
    let id = rig.show(1, show);
    assert_eq!(rig.rect(id), Some([21, 1, 8, 4]));
    // One column less: still inside the view, not off its margin.
    rig.grid = Grid::new(29, 10);
    rig.mock.infos = vec![surface(RAW, Rect::new(0, 0, 29, 10))];
    rig.w.touch();
    rig.tick();
    rig.run(200);
    assert_eq!(rig.rect(id), Some([21, 1, 8, 4]));
    rig.run(200);
    assert_eq!(rig.rect(id), Some([20, 1, 8, 4]));
}

#[test]
fn placed_one_shrinks_to_let_a_hidden_one_in() {
    let mut rig = Rig::new(42, 10);
    rig.declare(1, "a", &[[10, 2], [30, 6]]);
    rig.declare(2, "b", &[[10, 2]]);
    let a = rig.show(1, Show::new("a"));
    assert_eq!(rig.info(a).variant.as_deref(), Some("30x6"));
    // No room around `a` for `b`: `a` takes its smaller variant.
    let b = rig.show(2, Show::new("b"));
    assert_eq!(rig.info(a).variant.as_deref(), Some("10x2"));
    assert_eq!(rig.info(b).state, WidgetState::Placed);
    let (ra, rb) = (rig.rect(a).unwrap(), rig.rect(b).unwrap());
    let [x, y, w, h] = ra;
    assert!(!overlaps(
        [x.saturating_sub(2), y.saturating_sub(1), w + 4, h + 2],
        rb
    ));
    assert!(rig.events.iter().any(|e| e.id == a && e.rect == Some(ra)));
    assert_eq!(rig.scene.list().len(), 2);
    // Settled: nothing moves.
    rig.run(5000);
    assert_eq!((rig.rect(a), rig.rect(b)), (Some(ra), Some(rb)));
    assert_eq!(rig.w.next_wake(), None);
    // `b` goes: `a` grows back.
    assert!(rig.w.hide(2, b));
    rig.run(2600);
    assert_eq!(rig.info(a).variant.as_deref(), Some("30x6"));

    // No smaller variant makes the room: the first stays, as it is.
    let mut rig = Rig::new(20, 6);
    rig.declare(1, "a", &[[14, 2]]);
    rig.declare(2, "b", &[[14, 2]]);
    let a = rig.show(1, Show::new("a"));
    let first = rig.rect(a);
    let b = rig.show(2, Show::new("b"));
    rig.run(1000);
    assert_eq!(rig.rect(a), first);
    assert_eq!(rig.info(b).state, WidgetState::Hidden);
}

#[test]
fn pressed_then_evicted_elsewhere_smaller_or_hidden() {
    let mut rig = Rig::new(40, 10);
    rig.declare(1, "t", &[[4, 1], [20, 4]]);
    let id = rig.show(1, Show::new("t"));
    let [x, y, w, _] = rig.rect(id).unwrap();
    assert_eq!(rig.info(id).variant.as_deref(), Some("20x4"));
    // Text under it: pressed, it stays drawn, the text shows over it.
    rig.write(x + 2, y + 2, "TEXT");
    rig.run(200);
    assert_eq!(rig.rect(id).unwrap()[..2], [x, y]);
    assert!(rig.shown()[(y + 2) as usize].contains("TEXT"));
    // Pressed 300 ms: laid out again, elsewhere.
    rig.run(150);
    let moved = rig.rect(id).unwrap();
    assert_ne!(moved[..2], [x, y]);
    assert!(!overlaps(moved, [x + 2, y + 2, 4, 1]));
    assert!(
        rig.events
            .iter()
            .any(|e| e.id == id && e.rect == Some(moved))
    );
    let _ = w;

    // Text on most of the screen: smaller (columns 31..40: the gap, 6,
    // the margin).
    for row in 0..10 {
        rig.write(0, row, &"x".repeat(31));
    }
    rig.run(400);
    assert_eq!(rig.info(id).variant.as_deref(), Some("4x1"));
    // Nothing left: hidden; the sprite goes.
    for row in 0..10 {
        rig.write(0, row, &"x".repeat(40));
    }
    rig.run(400);
    let info = rig.info(id);
    assert_eq!(info.state, WidgetState::Hidden);
    assert_eq!((info.rect, info.sprite, info.variant), (None, None, None));
    assert!(rig.scene.is_empty());
}

#[test]
fn grown_after_two_seconds_never_for_the_same_size() {
    let mut rig = Rig::new(60, 12);
    // A column of text keeps the widget in a small room on the right.
    for y in 0..12 {
        rig.write(0, y, &"x".repeat(44));
    }
    rig.run(2000);
    rig.declare(1, "t", &[[6, 2], [30, 6]]);
    let id = rig.show(1, Show::new("t"));
    assert_eq!(rig.info(id).variant.as_deref(), Some("6x2"));
    let small = rig.rect(id).unwrap();
    // The text goes: a larger variant fits, after 2 s of looks only.
    for y in 0..12 {
        rig.clear(y);
    }
    rig.run(1500);
    assert_eq!(rig.rect(id), Some(small));
    rig.run(1000);
    assert_eq!(rig.rect(id), Some(small));
    rig.run(1200);
    assert_eq!(rig.info(id).variant.as_deref(), Some("30x6"));
    // Settled: it stays; a quiet screen needs no wake.
    let big = rig.rect(id);
    rig.run(5000);
    assert_eq!(rig.rect(id), big);
    assert_eq!(rig.w.next_wake(), None);

    // Same size elsewhere: never moves.
    let mut rig = Rig::new(60, 12);
    for y in 0..12 {
        rig.write(0, y, &"x".repeat(44));
    }
    rig.run(2000);
    rig.declare(1, "t", &[[6, 2]]);
    let id = rig.show(1, Show::new("t"));
    let first = rig.rect(id);
    for y in 0..12 {
        rig.clear(y);
    }
    rig.run(6000);
    assert_eq!(rig.rect(id), first);
}

#[test]
fn two_owners_pave_without_overlap() {
    let mut rig = Rig::new(80, 24);
    rig.declare(1, "a", &[[10, 3], [30, 8]]);
    rig.declare(2, "b", &[[10, 3], [30, 8]]);
    rig.declare(2, "c", &[[10, 3], [30, 8]]);
    let a = rig.show(1, Show::new("a"));
    let b = rig.show(2, Show::new("b"));
    let c = rig.show(2, Show::new("c"));
    rig.run(500);
    let rects: Vec<[u16; 4]> = [a, b, c].iter().map(|id| rig.rect(*id).unwrap()).collect();
    for i in 0..3 {
        for j in i + 1..3 {
            // Apart by the gap at least.
            let [x, y, w, h] = rects[i];
            let grown = [x.saturating_sub(2), y.saturating_sub(1), w + 4, h + 2];
            assert!(!overlaps(grown, rects[j]), "{rects:?}");
        }
    }
    // One owner leaves: its widget goes, the others stay.
    rig.w.drop_owner(1);
    rig.tick();
    assert!(rig.w.info(a).is_none());
    assert!(
        rig.events
            .iter()
            .any(|e| e.id == a && e.state == WidgetState::Gone)
    );
    assert_eq!(rig.w.list().len(), 2);
    assert_eq!(rig.scene.list().len(), 2);
}

#[test]
fn declaration_replaced_lays_out_again() {
    let mut rig = Rig::new(60, 20);
    rig.declare(1, "t", &[[30, 8]]);
    let id = rig.show(1, Show::new("t"));
    assert_eq!(rig.info(id).size, Some([30, 8]));
    rig.declare(1, "t", &[[10, 2]]);
    rig.run(300);
    let info = rig.info(id);
    assert_eq!(info.size, Some([10, 2]));
    assert_eq!(
        info.variants,
        [VariantInfo {
            name: "10x2".into(),
            size: [10, 2]
        }]
    );
    // A variant of the same name and size, given no content, keeps its
    // own; another size is blank.
    let set = |rig: &mut Rig, name: &str, size: [u16; 2], rows: Option<&[&str]>| {
        let decl = Declare {
            widgets: vec![VariantDecl {
                tag: "k".into(),
                name: Some(name.into()),
                size,
                content: rows.map(Content::rows),
            }],
            border: Some(Border::Name("none".into())),
        };
        rig.w.declare(2, decl).unwrap();
        rig.run(300);
    };
    set(&mut rig, "v", [4, 1], Some(&["abcd"]));
    let k = rig.show(2, Show::new("k"));
    let text = |rig: &Rig| {
        let [x, y, w, _] = rig.rect(k).unwrap();
        let row = &rig.shown()[y as usize];
        row.chars()
            .skip(x as usize)
            .take(w as usize)
            .collect::<String>()
    };
    assert_eq!(text(&rig), "abcd");
    set(&mut rig, "v", [4, 1], None);
    assert_eq!(text(&rig), "abcd");
    set(&mut rig, "v", [3, 1], None);
    assert_eq!(text(&rig).trim_end(), "");

    // The connection's border, given at declare: the widget takes it.
    rig.w
        .declare(
            1,
            Declare {
                widgets: vec![],
                border: Some(Border::Name("none".into())),
            },
        )
        .unwrap();
    rig.run(300);
    let info = rig.info(id);
    assert_eq!(info.border.as_deref(), Some("none"));
    assert_eq!(info.rect.unwrap()[2..], [10, 2]);
}

#[test]
fn variant_gone_on_a_declare() {
    let mut rig = Rig::new(60, 20);
    rig.declare(1, "t", &[[4, 1], [10, 2], [30, 8]]);
    let id = rig.show(1, Show::new("t"));
    assert_eq!(rig.info(id).variant.as_deref(), Some("30x8"));
    // Fewer variants: the one shown is gone. Set and tick before the
    // next look.
    rig.declare(1, "t", &[[10, 2]]);
    let set = Set {
        id,
        content: Some(Content::rows(&["ab"])),
        ..Set::default()
    };
    assert_eq!(rig.w.set(1, set.clone()).unwrap_err().code(), "not-usable");
    rig.tick();
    assert_eq!(rig.info(id).variant.as_deref(), Some("10x2"));
    rig.w.set(1, set).unwrap();
    rig.tick();
    assert_eq!(rig.info(id).size, Some([10, 2]));

    // The same, the owner hidden: nothing shown, laid out when back.
    rig.declare(1, "t", &[[4, 1], [10, 2], [30, 8]]);
    rig.run(300);
    assert_eq!(rig.info(id).variant.as_deref(), Some("30x8"));
    rig.w.hide_owner(1, true);
    rig.tick();
    rig.declare(1, "t", &[[4, 1]]);
    rig.tick();
    assert_eq!(rig.info(id).state, WidgetState::Hidden);
    rig.w.hide_owner(1, false);
    rig.tick();
    assert_eq!(rig.info(id).variant.as_deref(), Some("4x1"));

    // A variant kept by name and size keeps the widget where it is
    // until the look, at its new index.
    rig.declare(1, "t", &[[10, 2], [30, 8]]);
    rig.run(300);
    assert_eq!(rig.info(id).variant.as_deref(), Some("30x8"));
    let at = rig.rect(id);
    rig.declare(1, "t", &[[30, 8]]);
    rig.tick();
    assert_eq!(rig.info(id).variant.as_deref(), Some("30x8"));
    assert_eq!(rig.rect(id), at);
}

#[test]
fn set_content_title_and_hide() {
    let mut rig = Rig::new(40, 10);
    let decl = Declare {
        widgets: vec![VariantDecl {
            tag: "clock".into(),
            name: Some("hm".into()),
            size: [5, 1],
            content: Some(Content::rows(&["--:--"])),
        }],
        border: Some(Border::Name("round".into())),
    };
    rig.w.declare(1, decl).unwrap();
    let id = rig.show(1, Show::new("clock"));
    let [x, y, _, _] = rig.rect(id).unwrap();
    let row = |rig: &Rig, dy: u16| {
        rig.shown()[(y + dy) as usize][x as usize..]
            .chars()
            .take(7)
            .collect::<String>()
    };
    assert_eq!(row(&rig, 1), "│--:--│");
    rig.w
        .set(
            1,
            Set {
                id,
                content: Some(Content::rows(&["12:34"])),
                title: Some("".into()),
                ..Set::default()
            },
        )
        .unwrap();
    assert!(rig.w.next_wake().is_some());
    rig.tick();
    assert_eq!(row(&rig, 0), "╭─────╮");
    assert_eq!(row(&rig, 1), "│12:34│");
    // The sprite was updated in place.
    assert_eq!(rig.scene.list().len(), 1);

    // Back layer: what the app writes over it shows.
    rig.write(x + 1, y + 1, "AB");
    rig.tick();
    assert_eq!(row(&rig, 1), "│AB:34│");

    assert!(!rig.w.hide(2, id));
    assert!(rig.w.hide(1, id));
    let out = rig.tick();
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].state, WidgetState::Gone);
    assert!(rig.scene.is_empty());
    assert!(rig.w.list().is_empty());
    // The declaration stays: shown again, a new widget.
    let again = rig.show(1, Show::new("clock"));
    assert_ne!(again, id);
}

#[test]
fn sprite_removed_by_hand_hides_the_widget() {
    let mut rig = Rig::new(40, 10);
    rig.declare(1, "t", &[[5, 1]]);
    let id = rig.show(1, Show::new("t"));
    let sprite = rig.info(id).sprite.unwrap();
    assert!(rig.scene.remove(sprite));
    let out = rig.tick();
    assert!(
        out.iter()
            .any(|e| e.id == id && e.state == WidgetState::Gone)
    );
    assert!(rig.w.info(id).is_none());
}

#[test]
fn frame_layer_and_view_cells() {
    let mut rig = Rig::new(40, 12);
    rig.mock.infos.push(surface(PANE, Rect::new(20, 2, 20, 10)));
    rig.declare(1, "t", &[[6, 2]]);
    let mut show = Show::new("t");
    show.frame = FrameSel::Id(PANE);
    show.layer = Some(Layer::FRONT);
    let id = rig.show(1, show);
    let info = rig.info(id);
    assert_eq!(info.frame, Some(PANE));
    let [x, y, w, h] = info.rect.unwrap();
    assert!(x >= 20 && y >= 2 && x + w <= 40 && y + h <= 12);
    let sprite = &rig.scene.list()[0];
    assert_eq!(sprite.layer, 1);
    assert_eq!(sprite.frame, Some(PANE));
    assert_eq!(
        sprite.anchor,
        Anchor::At {
            at: [(x - 20) as i64, (y - 2) as i64],
            space: Space::View
        }
    );
    // The frame not usable: kept, drawn again when it is.
    rig.mock.infos[1].usable = false;
    rig.w.touch();
    rig.run(1000);
    assert_eq!(rig.info(id).state, WidgetState::Placed);
    // The frame shrinks under it: out of the view, laid out again.
    rig.mock.infos[1].usable = true;
    rig.mock.infos[1].rect = Rect::new(20, 2, 12, 6);
    rig.w.touch();
    rig.run(1000);
    let [x, y, w, h] = rig.rect(id).unwrap();
    assert!(x + w <= 32 && y + h <= 8, "{:?}", rig.rect(id));
}

#[test]
fn moved_with_the_owner_to_another_pane() {
    let mut rig = Rig::new(40, 12);
    rig.mock.infos.push(surface(PANE, Rect::new(20, 2, 20, 10)));
    rig.mock.infos.push(surface(7, Rect::new(0, 2, 20, 10)));
    rig.declare(1, "t", &[[6, 2]]);
    rig.declare(2, "t", &[[6, 2]]);
    let mut show = Show::new("t");
    show.frame = FrameSel::Id(PANE);
    let mine = rig.show(1, show.clone());
    let other = rig.show(2, show);
    // The pane goes; owner 1 is moved to frame 7, owner 2 is not.
    rig.mock.infos.retain(|i| i.id != PANE);
    assert_eq!(rig.w.move_owner(1, PANE, 7), 1);
    assert_eq!(rig.w.move_owner(1, PANE, 7), 0);
    rig.w.touch();
    rig.run(1000);
    let info = rig.info(mine);
    assert_eq!((info.frame, info.state), (Some(7), WidgetState::Placed));
    let [x, y, w, h] = info.rect.unwrap();
    assert!(x + w <= 20 && y >= 2 && y + h <= 12, "{:?}", info.rect);
    let sprite = rig
        .scene
        .list()
        .into_iter()
        .find(|s| Some(s.id) == info.sprite);
    assert_eq!(sprite.unwrap().frame, Some(7));
    assert!(
        rig.events
            .iter()
            .any(|e| e.id == mine && e.frame == Some(7))
    );
    assert_eq!(rig.info(other).frame, Some(PANE));
}

/// A grid cell: scalar, fg, bg (kind, then bytes), attributes, repeats.
fn grid_cell(ch: char, fg: [u8; 4], bg: [u8; 4], attrs: u16, more: u16) -> Vec<u8> {
    let mut c = (ch as u32).to_le_bytes().to_vec();
    c.extend(fg);
    c.extend(bg);
    c.extend(attrs.to_le_bytes());
    c.extend(more.to_le_bytes());
    c
}

#[test]
fn a_grid_is_the_cells_it_spells() {
    let none = [0; 4];
    let mut row = grid_cell('A', [2, 1, 0, 0], [3, 0, 0, 255], 1, 0);
    row.extend(grid_cell('\0', none, none, 0, 0));
    row.extend(grid_cell('中', none, none, 0, 0));
    row.extend(grid_cell('\0', none, none, 0, 0));
    row.extend(grid_cell('x', none, none, 0, 2));
    let mut text = String::new();
    crate::scene::grid::encode(&row, &mut text);
    let grid = Content {
        grid: Some(vec![text]),
        ..Content::default()
    };
    let mut rig = Rig::new(40, 10);
    let decl = Declare {
        widgets: vec![VariantDecl {
            tag: "g".into(),
            size: [7, 1],
            content: Some(grid.clone()),
            ..VariantDecl::default()
        }],
        border: None,
    };
    rig.w.declare(1, decl).unwrap();
    let id = rig.show(1, Show::new("g"));
    let [x, y, _, _] = rig.rect(id).unwrap();
    let line = &rig.shown()[y as usize + 1];
    assert!(line.contains("│A 中xxx│"), "{line:?} at {x}");
    let out = rig.scene.compose(&rig.grid, &rig.mock);
    let a = out.cell(x + 1, y + 1).style;
    assert_eq!((a.fg, a.bg), (Color::Indexed(1), Color::Rgb(0, 0, 255)));
    assert!(a.attrs.contains(ptyrc_vt::Attrs::BOLD));
    assert!(!a.attrs.contains(ptyrc_vt::Attrs::DIM));
    // By `widget.set` too; with rows or cells, refused; bad base64, refused.
    let set = |content: Content| Set {
        id,
        content: Some(content),
        ..Set::default()
    };
    rig.w.set(1, set(grid.clone())).unwrap();
    let mut both = grid.clone();
    both.rows = Some(vec!["x".into()]);
    let e = rig.w.set(1, set(both)).unwrap_err();
    assert!(matches!(e, WidgetError::BadParams(m) if m.contains("exclusive")));
    let e = rig.w.set(
        1,
        set(Content {
            grid: Some(vec!["*".into()]),
            ..Content::default()
        }),
    );
    assert!(matches!(e, Err(WidgetError::BadParams(m)) if m.contains("base64")));
}

#[test]
fn quiet_screen_costs_nothing() {
    let mut rig = Rig::new(80, 24);
    assert_eq!(rig.w.next_wake(), None);
    rig.declare(1, "t", &[[10, 3]]);
    rig.show(1, Show::new("t"));
    rig.run(3000);
    assert_eq!(rig.w.next_wake(), None);
    // Changes: looks, `look_ms` apart.
    rig.write(0, 0, "x");
    rig.now += Duration::from_millis(10);
    rig.write(1, 0, "x");
    let wake = rig.w.next_wake().unwrap();
    assert_eq!(wake, rig.now + Duration::from_millis(240));
    rig.run(3000);
    assert_eq!(rig.w.next_wake(), None);
}

#[test]
#[ignore]
fn look_cost_at_200x60() {
    let mut rig = Rig::new(200, 60);
    for y in (0..60).step_by(3) {
        rig.write(y * 7 % 120, y, &"word ".repeat(12));
    }
    rig.run(2000);
    for owner in 1..=8 {
        rig.declare(owner, "t", &[[8, 2], [20, 5], [40, 10]]);
        rig.show(owner, Show::new("t"));
    }
    let started = std::time::Instant::now();
    for _ in 0..20 {
        rig.w.urgent = true;
        rig.tick();
    }
    eprintln!("look: {:?}", started.elapsed() / 20);

    // The worst case: a widget hidden, no smaller variant of the others
    // lets it in.
    rig.declare(9, "t", &[[150, 50]]);
    rig.show(9, Show::new("t"));
    let started = std::time::Instant::now();
    for _ in 0..20 {
        rig.w.urgent = true;
        rig.tick();
    }
    let placed = rig.w.list().iter().filter(|i| i.rect.is_some()).count();
    eprintln!(
        "look, one hidden: {:?}, {placed} of 9 placed",
        started.elapsed() / 20
    );
}
