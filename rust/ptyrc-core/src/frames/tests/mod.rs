// SPDX-License-Identifier: GPL-3.0-or-later
//! Sessions simulated as sequences of screens.

use super::*;
use crate::plugin::{Chrome, ViewHint};
use ptyrc_vt::{Attrs, Cell, Color, Style};

mod dynamic;
mod extended;
mod pager;
mod presets;

const COLS: u16 = 60;

struct Sim {
    f: Frames,
    now: Duration,
    cursor: (u16, u16),
    alt: bool,
    title: String,
    /// The app hides the cursor.
    hidden: bool,
}

impl Sim {
    fn new() -> Sim {
        Sim::with(FrameConfig::default(), Vec::new())
    }

    fn with(cfg: FrameConfig, supports: Vec<Box<dyn TuiSupport>>) -> Sim {
        Sim {
            f: Frames::new(cfg, supports),
            now: Duration::ZERO,
            cursor: (0, 0),
            alt: false,
            title: String::new(),
            hidden: false,
        }
    }

    /// Advance `dt` ms, then show `g`.
    fn feed(&mut self, g: &Grid, dt: u64) -> Vec<FrameEvent> {
        self.feed_ev(g, dt, &[])
    }

    fn feed_ev(&mut self, g: &Grid, dt: u64, events: &[VtEvent]) -> Vec<FrameEvent> {
        let mut ev = self.idle(dt);
        let cursor = Cursor {
            col: self.cursor.0,
            row: self.cursor.1,
            visible: !self.hidden,
            pending_wrap: false,
        };
        let input = ScreenInput {
            grid: g,
            cursor,
            alt_screen: self.alt,
            title: &self.title,
            events,
        };
        ev.extend(self.f.update(&input, self.now));
        ev
    }

    /// Let `dt` ms pass, ticking when the frames ask.
    fn idle(&mut self, dt: u64) -> Vec<FrameEvent> {
        let end = self.now + Duration::from_millis(dt);
        let mut ev = Vec::new();
        while let Some(w) = self.f.next_wake() {
            if w > end {
                break;
            }
            let at = w.max(self.now);
            let before = self.f.next_wake();
            ev.extend(self.f.tick(at));
            self.now = at;
            if self.f.next_wake() == before {
                break;
            }
        }
        self.now = end;
        ev.extend(self.f.tick(end));
        ev
    }

    /// Show `g` and wait until everything is stable.
    fn settle(&mut self, g: &Grid) {
        self.feed(g, 10);
        self.idle(2000);
    }

    fn on_screen(&self) -> Vec<FrameInfo> {
        self.f
            .list()
            .into_iter()
            .filter(|i| i.state != FrameState::Inactive && i.id != RAW)
            .collect()
    }

    fn panes(&self) -> Vec<FrameInfo> {
        self.on_screen()
            .into_iter()
            .filter(|i| i.kind == FrameKind::Pane)
            .collect()
    }

    fn pane(&self) -> FrameInfo {
        let p = self.panes();
        assert_eq!(p.len(), 1, "one pane expected: {p:#?}");
        p.into_iter().next().unwrap()
    }

    fn rects(&self) -> Vec<[u16; 4]> {
        self.panes().iter().map(|p| p.rect).collect()
    }
}

fn doc(n: usize) -> Vec<String> {
    (0..n)
        .map(|i| format!("line {i:04} {}", "abcdefghij".repeat(1 + i % 3)))
        .collect()
}

/// `rows` lines of `doc` from `top`, then `tail` lines.
fn view(doc: &[String], top: usize, rows: usize, tail: &[&str]) -> Grid {
    let mut lines: Vec<&str> = doc
        .iter()
        .skip(top)
        .take(rows)
        .map(String::as_str)
        .collect();
    lines.resize(rows, "");
    lines.extend_from_slice(tail);
    Grid::from_lines(COLS, &lines)
}

fn paint(g: &mut Grid, r: Rect, f: impl Fn(&mut Style)) {
    for y in r.y..r.bottom() {
        for x in r.x..r.right() {
            f(&mut g.cell_mut(x, y).style);
        }
    }
}

fn inverse(g: &mut Grid, r: Rect) {
    paint(g, r, |s| s.attrs.insert(Attrs::INVERSE));
}

fn bg(g: &mut Grid, r: Rect, c: u8) {
    paint(g, r, |s| s.bg = Color::Indexed(c));
}

fn put(g: &mut Grid, x: u16, y: u16, text: &str) {
    for (i, ch) in text.chars().enumerate() {
        let style = g.cell(x + i as u16, y).style;
        g.put(x + i as u16, y, Cell::narrow(&ch.to_string(), style));
    }
}

fn lit(p: &str) -> TextQuery {
    TextQuery {
        pattern: p.to_string(),
        regex: false,
        ignore_case: false,
    }
}

/// tmux-like: two panes side by side over one, a status bar.
fn tmux(left: &[String], right: &[String], below: &[String], status: &str) -> Grid {
    let mut g = Grid::new(COLS, 24);
    for r in 0..10u16 {
        put(
            &mut g,
            0,
            r,
            &left[r as usize].chars().take(29).collect::<String>(),
        );
        put(&mut g, 29, r, "│");
        put(
            &mut g,
            30,
            r,
            &right[r as usize].chars().take(30).collect::<String>(),
        );
    }
    put(&mut g, 0, 10, &"─".repeat(COLS as usize));
    put(&mut g, 29, 10, "┴");
    for r in 0..12u16 {
        put(&mut g, 0, 11 + r, &below[r as usize]);
    }
    put(&mut g, 0, 23, status);
    bg(&mut g, Rect::new(0, 23, COLS, 1), 2);
    g
}

// -- plugins -----------------------------------------------------------

struct Fake;

impl TuiSupport for Fake {
    fn name(&self) -> &'static str {
        "fake"
    }

    fn detect(&self, pane: &PaneView) -> f32 {
        if pane.row_text(pane.rect.h - 1).starts_with("FAKE") {
            1.0
        } else {
            0.0
        }
    }

    fn chrome(&self, _pane: &PaneView) -> Option<Chrome> {
        Some(Chrome {
            top: 0,
            bottom: 1,
            left: 0,
            right: 0,
        })
    }

    fn view_hint(&self, pane: &PaneView) -> Option<ViewHint> {
        let t = pane.row_text(pane.rect.h - 1);
        let row = t.split_whitespace().nth(2)?.parse().ok()?;
        Some(ViewHint {
            row: Some(row),
            col: None,
        })
    }

    fn frame_key(&self, pane: &PaneView) -> Option<String> {
        pane.row_text(pane.rect.h - 1)
            .split_whitespace()
            .nth(1)
            .map(str::to_string)
    }

    fn tuning(&self, _pane: &PaneView) -> crate::plugin::Tuning {
        crate::plugin::Tuning {
            settle_ms: Some(1000),
            commit_ms: None,
            monitor: false,
        }
    }
}

/// A pager on the alternate screen, painting as `less` 710 was recorded
/// to: a page down feeds lines at the bottom row, a page up reverse-indexes
/// at the top, a far jump forward feeds a marker and a screenful, a jump
/// to the top clears, a search repaints by cursor addressing.
struct Pager {
    vt: ptyrc_vt::Vt,
    s: Sim,
    doc: Vec<String>,
    top: usize,
    rows: usize,
    /// Standout `line N` prompt, as `man` shows; else `:`.
    status: bool,
    /// The prompt, when not `:`.
    says: Option<&'static str>,
}

impl Pager {
    fn open(doc: Vec<String>, rows: usize, status: bool) -> Pager {
        let mut p = Pager {
            vt: ptyrc_vt::Vt::new(COLS, rows as u16),
            s: Sim::new(),
            doc,
            top: 0,
            rows,
            status,
            says: None,
        };
        let mut out = format!("\x1b[?1049h\x1b[{rows};1H\r");
        out += &p.lines(0, rows - 1);
        out += &p.prompt();
        p.step(&out);
        p.s.idle(2000);
        p
    }

    fn lines(&self, from: usize, n: usize) -> String {
        (from..from + n)
            .map(|i| format!("{}\r\n", self.doc.get(i).map_or("~", String::as_str)))
            .collect()
    }

    fn prompt(&self) -> String {
        if self.status {
            format!(
                "\x1b[7m Manual page line {} (press h)\x1b[27m\x1b[K",
                self.top + 1
            )
        } else {
            format!("{}\x1b[K", self.says.unwrap_or(":"))
        }
    }

    fn step(&mut self, bytes: &str) -> Vec<FrameEvent> {
        self.step_after(bytes, 300)
    }

    fn step_after(&mut self, bytes: &str, dt: u64) -> Vec<FrameEvent> {
        self.vt.feed(bytes.as_bytes());
        let c = self.vt.cursor();
        self.s.cursor = (c.col, c.row);
        self.s.alt = self.vt.modes().alt_screen;
        let events = self.vt.take_events();
        let grid = self.vt.grid().clone();
        self.s.feed_ev(&grid, dt, &events)
    }

    /// A page down that reaches the driver in two bursts, cut after `cut`
    /// lines.
    fn down_split(&mut self, n: usize, cut: usize) {
        let from = self.top + self.rows - 1;
        self.top += n;
        let first = format!("\r\x1b[K{}", self.lines(from, cut));
        let rest = format!("{}{}", self.lines(from + cut, n - cut), self.prompt());
        self.step(&first);
        self.step_after(&rest, 3);
    }

    /// A page down whose first burst only erases the prompt, as a key
    /// echo goes out alone.
    fn down_late(&mut self, n: usize) {
        let from = self.top + self.rows - 1;
        self.top += n;
        self.step("\r\x1b[K");
        let out = format!("{}{}", self.lines(from, n), self.prompt());
        self.step_after(&out, 3);
    }

    fn down(&mut self, n: usize) -> Vec<FrameEvent> {
        let from = self.top + self.rows - 1;
        self.top += n;
        let out = format!("\r\x1b[K{}{}", self.lines(from, n), self.prompt());
        self.step(&out)
    }

    fn up(&mut self, n: usize) -> Vec<FrameEvent> {
        let mut out = "\r\x1b[K".to_string();
        for i in (self.top - n..self.top).rev() {
            out += &format!("\x1b[H\x1bM{}\r\n", self.doc[i]);
        }
        self.top -= n;
        out += &format!("\x1b[{};1H\r\x1b[K{}", self.rows, self.prompt());
        self.step(&out)
    }

    /// `G`, `40g`: a marker line, then a screenful, all fed at the bottom.
    fn skip_to(&mut self, top: usize) -> Vec<FrameEvent> {
        self.top = top;
        let out = format!(
            "\r\x1b[K...skipping...\r\n{}{}",
            self.lines(top, self.rows - 1),
            self.prompt()
        );
        self.step(&out)
    }

    /// `g`: a clear, then the first screenful reverse-indexed in.
    fn jump_top(&mut self) -> Vec<FrameEvent> {
        self.top = 0;
        let mut out = "\r\x1b[K\x1b[H\x1b[2J".to_string();
        for i in (0..self.rows - 1).rev() {
            out += &format!("\x1b[H\x1bM{}\r\n", self.doc[i]);
        }
        out += &format!("\x1b[{};1H\r\x1b[K{}", self.rows, self.prompt());
        self.step(&out)
    }

    /// A search hit: every row addressed and rewritten.
    fn repaint_at(&mut self, top: usize) -> Vec<FrameEvent> {
        self.top = top;
        let mut out = String::new();
        for r in 0..self.rows - 1 {
            let text = self.doc.get(top + r).map_or("~", String::as_str);
            out += &format!("\x1b[{};1H\x1b[K{text}", r + 1);
        }
        out += &format!("\x1b[{};1H\r\x1b[K{}", self.rows, self.prompt());
        self.step(&out)
    }

    fn origin(&self) -> i64 {
        self.s.pane().origin[1]
    }
}
