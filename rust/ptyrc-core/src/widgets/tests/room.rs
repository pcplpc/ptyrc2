// SPDX-License-Identifier: GPL-3.0-or-later
//! Rooms: the open rectangles of a view.

use super::*;

// Rooms.

fn brute_rooms(open: &[bool], w: usize, h: usize) -> Vec<Rect> {
    let all = |x0: usize, y0: usize, x1: usize, y1: usize| {
        (y0..y1).all(|y| (x0..x1).all(|x| open[y * w + x]))
    };
    let mut out = Vec::new();
    for y0 in 0..h {
        for x0 in 0..w {
            for y1 in y0 + 1..=h {
                for x1 in x0 + 1..=w {
                    if !all(x0, y0, x1, y1) {
                        continue;
                    }
                    let grows = (x0 > 0 && all(x0 - 1, y0, x1, y1))
                        || (x1 < w && all(x0, y0, x1 + 1, y1))
                        || (y0 > 0 && all(x0, y0 - 1, x1, y1))
                        || (y1 < h && all(x0, y0, x1, y1 + 1));
                    if !grows {
                        out.push(Rect::new(
                            x0 as u16,
                            y0 as u16,
                            (x1 - x0) as u16,
                            (y1 - y0) as u16,
                        ));
                    }
                }
            }
        }
    }
    out
}

fn sorted(mut v: Vec<Rect>) -> Vec<(u16, u16, u16, u16)> {
    let mut out: Vec<_> = v.drain(..).map(|r| (r.x, r.y, r.w, r.h)).collect();
    out.sort();
    out
}

#[test]
fn rooms_are_the_maximal_rectangles() {
    // An L of text: two rooms.
    let rows = ["#.....", "#.....", "......"];
    let open: Vec<bool> = rows
        .iter()
        .flat_map(|r| r.chars().map(|c| c == '.'))
        .collect();
    assert_eq!(sorted(rooms(&open, 6, 3)), vec![(0, 2, 6, 1), (1, 0, 5, 3)]);
    // Random masks against brute force, each room once.
    let mut seed = 7u64;
    for _ in 0..300 {
        let (w, h) = (1 + (seed % 7) as usize, 1 + (seed / 7 % 6) as usize);
        let open: Vec<bool> = (0..w * h)
            .map(|_| {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                !(seed >> 33).is_multiple_of(4)
            })
            .collect();
        let found = sorted(rooms(&open, w, h));
        let mut unique = found.clone();
        unique.dedup();
        assert_eq!(found, unique, "a room twice");
        assert_eq!(found, sorted(brute_rooms(&open, w, h)), "{w}x{h} {open:?}");
    }
    assert!(rooms(&[false; 12], 4, 3).is_empty());
    assert_eq!(sorted(rooms(&[true; 12], 4, 3)), vec![(0, 0, 4, 3)]);
}

#[test]
fn rooms_of_a_large_screen_are_cheap() {
    // 200x60, text on every other row: one pass, no blow-up.
    let (w, h) = (200, 60);
    let open: Vec<bool> = (0..w * h)
        .map(|i| (i / w) % 2 == 1 || i % w > 120)
        .collect();
    let started = std::time::Instant::now();
    let found = rooms(&open, w, h);
    assert!(started.elapsed() < Duration::from_millis(50));
    assert!(found.len() < 64);
}
