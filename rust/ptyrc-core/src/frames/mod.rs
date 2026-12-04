// SPDX-License-Identifier: GPL-3.0-or-later
//! Frames: raw, extended, dynamic; heatmap, pool, placement.
//!
//! `Frames` is fed the screen once per burst (`update`) and the time
//! between bursts (`tick`). It holds no clock.

mod detect;
mod ext;
mod heat;
mod observe;
mod query;
mod screen;
mod segment;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_heat;

pub use heat::{HeatClass, HeatView, IDLE_SECS, IDLE_SHARE, Idle};

use crate::plugin::{Chrome, PaneView, TuiSupport, Tuning, ViewHint};
use crate::types::*;
use ext::{Ext, Obs, Outcome, Row};
use heat::Heat;
use ptyrc_vt::{Cursor, Grid, Rect, VtEvent};
use screen::{Line, Screen, fnv};
use segment::{Distrust, Leaf, Segmenter, Sep, r4, rect_of, scrolled_seps};
use serde::Serialize;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::time::Duration;

/// Tunables. Times in milliseconds.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameConfig {
    /// A candidate pane is stable after this long without structural change.
    pub settle_ms: u32,
    /// A view row is remembered after this long unchanged.
    pub commit_ms: u32,
    /// A new segmentation replaces the layout after this long; until then
    /// the panes it touches are only suspended.
    pub flap_ms: u32,
    /// The raw frame is usable this long after a resize or a screen switch.
    pub raw_settle_ms: u32,
    pub min_pane_rows: u16,
    pub min_pane_cols: u16,
    /// A placed sprite moves when another spot is better by
    /// `replace_margin` for this long.
    pub replace_ms: u32,
    pub replace_margin: f32,
    /// Remembered lines per frame.
    pub max_lines: usize,
    /// Frames kept off screen.
    pub max_inactive: usize,
    /// Cursor samples kept.
    pub trail: usize,
    /// A kind of separator seen scrolling is ignored this long.
    pub distrust_ms: u32,
    /// Share of view rows found in a remembered frame to attach it again.
    pub identity: f32,
}

impl Default for FrameConfig {
    fn default() -> FrameConfig {
        FrameConfig {
            settle_ms: 1500,
            commit_ms: 150,
            flap_ms: 100,
            raw_settle_ms: 250,
            min_pane_rows: 3,
            min_pane_cols: 8,
            replace_ms: 2000,
            replace_margin: 0.05,
            max_lines: 50_000,
            max_inactive: 64,
            trail: 256,
            distrust_ms: 300_000,
            identity: 0.5,
        }
    }
}

/// The screen at the end of a burst.
#[derive(Clone, Copy, Debug)]
pub struct ScreenInput<'a> {
    pub grid: &'a Grid,
    pub cursor: Cursor,
    pub alt_screen: bool,
    pub title: &'a str,
    pub events: &'a [VtEvent],
}

/// What changed, in order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum FrameEvent {
    /// The set of panes changed.
    Layout {
        layout: u32,
    },
    /// A new frame, candidate.
    Added {
        frame: FrameId,
    },
    /// A remembered frame is on screen again, candidate.
    Attached {
        frame: FrameId,
    },
    Stable {
        frame: FrameId,
    },
    /// Left the screen; remembered.
    Inactive {
        frame: FrameId,
    },
    /// Forgotten.
    Dropped {
        frame: FrameId,
    },
    /// The origin moved: the view shows other rows or columns.
    Scroll {
        frame: FrameId,
        dx: i64,
        dy: i64,
    },
    /// The frame rows `[from, to]` moved by `dy` (splice, island merge,
    /// renumbering). Drawings fixed on those rows move with them.
    Shift {
        frame: FrameId,
        from: i64,
        to: i64,
        dy: i64,
    },
    /// The frame rows `[from, to]` are forgotten (an island collected).
    /// Drawings fixed on those rows go with them.
    Forgotten {
        frame: FrameId,
        from: i64,
        to: i64,
    },
    /// The view went elsewhere in the frame.
    Jump {
        frame: FrameId,
    },
    /// The content rect changed (chrome learned).
    Rect {
        frame: FrameId,
    },
}

/// A frame, as on the wire.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FrameInfo {
    pub id: FrameId,
    pub kind: FrameKind,
    pub state: FrameState,
    pub usable: bool,
    /// `[x, y, w, h]` on screen.
    pub rect: [u16; 4],
    /// Frame position of the top-left cell of `rect`.
    pub origin: [i64; 2],
    /// `[y_min, y_max]` of the known rows.
    pub extent: [i64; 2],
    pub key: Option<String>,
    pub support: Option<String>,
    /// Share of the view static for `IDLE_SECS`, `0..=1`.
    pub idle: f32,
    /// `idle >= IDLE_SHARE`.
    pub is_idle: bool,
}

struct Pane {
    id: FrameId,
    kind: FrameKind,
    state: FrameState,
    since: Duration,
    rect: Rect,
    ext: Ext,
    heat: Heat,
    key: Option<String>,
    support: Option<usize>,
    support_at: Option<Duration>,
    /// The screen was cleared at this time: what is fed right after is a
    /// repaint, not a scroll.
    cleared: Option<Duration>,
    /// Last answer of `detect`, and when it was asked.
    found: Option<usize>,
    found_at: Option<Duration>,
    /// The only row that had changed then, if one.
    found_row: Option<u16>,
    suspended: bool,
    /// New or attached again: not observed yet.
    fresh: bool,
    reattach: bool,
    last_active: Duration,
    /// Last time the cursor was seen inside, while on screen.
    cursor_seen: Duration,
    /// Born on the alternate screen.
    alt: bool,
    /// Replacements in a row over whole-pane changes that led to this
    /// frame, and the time of the last.
    churn: Option<(Duration, u8)>,
    /// Repaints itself: every change is an edit of the rows in view,
    /// until one that is neither in place nor of the same shape.
    monitor: bool,
    /// Its preset says so: `monitor` without a way out.
    declared: bool,
    /// Pane rows `[a, b)` under a smaller pane of the last segmentation
    /// (a palette, a modal): not read while they are.
    covered: Vec<(u16, u16)>,
    /// Feeds that are pieces of one write: when the last came, their
    /// sum, and the last row before the first (`BLANK`: no bottom chrome
    /// known, time alone tells).
    fed: Option<(Duration, i64, u64)>,
    /// The pane was repainted in place around a cursor shown on this
    /// cell, at this time, this long after the repaint before; nothing
    /// moved since.
    repaint_cursor: Option<((u16, u16), Duration, Option<Duration>)>,
    left: u16,
    right: u16,
    gutter_cand: (u16, u8),
    gutter_row: Option<i64>,
    /// Frame row of the first content row, read on a status row.
    status_row: Option<i64>,
    /// The status row does not count screen rows: not read any more.
    status_bad: bool,
    /// Left chrome a plugin asked for.
    plugin_left: u16,
    fixed_tb: Option<(u16, u16)>,
    hint: Option<crate::plugin::ViewHint>,
    hashes: Vec<u64>,
    hashes_valid: bool,
    settle: Duration,
    commit: Duration,
}

impl Pane {
    fn content(&self) -> Rect {
        let (mut t, mut b) = (self.ext.top, self.ext.bottom);
        if t + b >= self.rect.h {
            (t, b) = (0, 0);
        }
        let (mut l, mut r) = (self.left, self.right);
        if l + r >= self.rect.w {
            (l, r) = (0, 0);
        }
        Rect::new(
            self.rect.x + l,
            self.rect.y + t,
            self.rect.w - l - r,
            self.rect.h - t - b,
        )
    }

    fn top(&self) -> u16 {
        self.content().y - self.rect.y
    }

    fn origin(&self) -> FramePos {
        FramePos {
            x: self.ext.ox,
            y: self.ext.oy + self.top() as i64,
        }
    }
}

/// What a preset said of a pane.
#[derive(Clone, Default)]
struct Advice {
    support: Option<usize>,
    chrome: Option<Chrome>,
    hint: Option<ViewHint>,
    key: Option<String>,
    tuning: Tuning,
}

struct Placed {
    pos: (u16, u16),
    better_since: Option<Duration>,
    used: Duration,
}

/// Spots handed out, by `(frame, w, h, prefer)`.
type PlaceCache = HashMap<(FrameId, u16, u16, u8), Vec<Placed>>;

/// Pane of a preset, by rectangle: the area the preset segmented.
type Areas = HashMap<segment::Rect4, segment::Rect4>;

/// Presets found on a rectangle: when asked, the only row that had
/// changed then, the presets.
type Nested = (Duration, Option<u16>, Vec<usize>);

/// How long a rectangle no longer reached keeps its presets.
const NESTED_KEEP: Duration = Duration::from_secs(10);

/// Every frame of a screen.
pub struct Frames {
    cfg: FrameConfig,
    supports: Vec<Box<dyn TuiSupport>>,
    screen: Screen,
    now: Duration,
    raw_heat: Heat,
    raw_ready: Duration,
    panes: BTreeMap<FrameId, Pane>,
    active: Vec<FrameId>,
    layout: Vec<Leaf>,
    layout_id: u32,
    layouts: Vec<Vec<Leaf>>,
    pending: Option<(Vec<Leaf>, Duration)>,
    seg: Option<Vec<Leaf>>,
    seg_cursor: Option<u16>,
    seps: Vec<Sep>,
    distrust: Vec<Distrust>,
    cursor: Cursor,
    trail: VecDeque<CursorSample>,
    next_id: FrameId,
    title_hash: u64,
    alt: bool,
    started: bool,
    /// Identity of what fills the whole screen, from a plugin: prefixes
    /// the key of every pane.
    screen_key: Option<String>,
    /// Confidence of every preset on the whole screen, and when asked.
    screen_conf: Vec<f32>,
    screen_conf_at: Option<Duration>,
    screen_conf_row: Option<u16>,
    title_changed: bool,
    /// Preset answers for the leaves of the pending layout.
    advice: HashMap<segment::Rect4, Advice>,
    /// Panes made by a preset in the last segmentation, and the area it
    /// segmented.
    areas: Areas,
    /// Presets found on the rectangles the segmentation reached, and when
    /// asked.
    nested: RefCell<HashMap<segment::Rect4, Nested>>,
    placed: RefCell<PlaceCache>,
    /// The user paged up, down.
    paged: [Option<Paged>; 2],
}

/// Replacements closer than this are in a row.
const CHURN: Duration = Duration::from_secs(3);

/// A preset is looked for again on a change of the one row that had
/// changed alone the last time only this long after. A change of two
/// rows or more, of another row (a paint that comes in pieces), of the
/// title or of the layout asks at once.
const DETECT_EVERY: Duration = Duration::from_secs(1);

/// Pieces of one write, the first of which did not end on the prompt,
/// come within this long of one another.
const PIECES: Duration = Duration::from_millis(100);

/// A repaint that follows a clear may come in several bursts, this long.
const REPAINT: Duration = Duration::from_millis(100);
/// How long a page key or a wheel notch is believed to explain a change.
const PAGED: Duration = Duration::from_millis(300);
/// When the user last paged, and the screen cell of the wheel.
type Paged = (Duration, Option<(u16, u16)>);

/// A pane replaced whole is the same one repainted when, on average over
/// its rows, this share of the cells kept their glyph and this share kept
/// their class. Two views of a listing pass too: see `repainted`'s caller.
const REPAINT_SAME: f32 = 0.3;
const REPAINT_ALIKE: f32 = 0.7;

/// How long a preset outlives its last detection.
const SUPPORT_HOLD: Duration = Duration::from_secs(4);

/// A glyph that takes two cells, by its block: enough to size a match.
fn is_wide(ch: char) -> bool {
    matches!(ch as u32,
        0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF
        | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6
        | 0x1F300..=0x1FAFF | 0x20000..=0x3FFFD)
}

/// `line N` or `lines N-M` in a status row: `N - 1`.
/// `(END)` at the end of a prompt, or a percentage as its last word
/// (`45%`, `(20%)`), as a share.
fn progress_of(text: &str) -> Option<f32> {
    let t = text.trim_end();
    if t.ends_with("(END)") {
        return Some(1.0);
    }
    let word = t.rsplit(|c: char| c.is_whitespace() || c == '(').next()?;
    let digits = word.strip_suffix("%)").or_else(|| word.strip_suffix('%'))?;
    if digits.is_empty() || digits.len() > 3 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: u32 = digits.parse().ok()?;
    (n <= 100).then_some(n as f32 / 100.0)
}

fn status_line(text: &str) -> Option<i64> {
    let lower = text.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut from = 0;
    while let Some(k) = lower[from..].find("line") {
        let at = from + k;
        from = at + 4;
        if at > 0 && bytes[at - 1].is_ascii_alphanumeric() {
            continue;
        }
        let mut i = at + 4;
        if bytes.get(i) == Some(&b's') {
            i += 1;
        }
        let digits = i + bytes[i..].iter().take_while(|b| **b == b' ').count();
        if digits == i {
            continue;
        }
        let end = digits
            + bytes[digits..]
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .count();
        if end == digits || end - digits > 9 || bytes.get(end).is_some_and(u8::is_ascii_alphabetic)
        {
            continue;
        }
        let n: i64 = lower[digits..end].parse().ok()?;
        return (n >= 1).then_some(n - 1);
    }
    None
}

/// Is the new content of a pane the old one repainted: the same shape
/// with other values, as a monitor refreshes a table or a meter. Row by
/// row, cell by cell: the share of equal glyphs, and of glyphs of the same
/// class (digit, letter, or the same sign).
fn repainted(old: &[Row], new: &dyn Fn(usize) -> Line) -> bool {
    fn class(c: char) -> char {
        if c.is_ascii_digit() {
            '0'
        } else if c.is_alphabetic() {
            'a'
        } else {
            c
        }
    }
    let (mut rows, mut same, mut alike) = (0usize, 0f32, 0f32);
    for (i, row) in old.iter().enumerate() {
        let was = row.line.text.trim_end_matches(' ');
        let line = new(i);
        let is = line.text.trim_end_matches(' ');
        if was.is_empty() && is.is_empty() {
            continue;
        }
        rows += 1;
        let (mut n, mut eq, mut cl) = (0usize, 0usize, 0usize);
        let (mut a, mut b) = (was.chars(), is.chars());
        loop {
            let (x, y) = match (a.next(), b.next()) {
                (None, None) => break,
                (x, y) => (x.unwrap_or(' '), y.unwrap_or(' ')),
            };
            n += 1;
            eq += (x == y) as usize;
            cl += (class(x) == class(y)) as usize;
        }
        same += eq as f32 / n as f32;
        alike += cl as f32 / n as f32;
    }
    rows >= 2 && same >= REPAINT_SAME * rows as f32 && alike >= REPAINT_ALIKE * rows as f32
}

fn ms(v: u32) -> Duration {
    Duration::from_millis(v as u64)
}

impl Frames {
    pub fn new(cfg: FrameConfig, supports: Vec<Box<dyn TuiSupport>>) -> Frames {
        Frames {
            cfg,
            supports,
            screen: Screen::default(),
            now: Duration::ZERO,
            raw_heat: Heat::default(),
            raw_ready: Duration::ZERO,
            paged: [None; 2],
            panes: BTreeMap::new(),
            active: Vec::new(),
            layout: Vec::new(),
            layout_id: 0,
            layouts: Vec::new(),
            pending: None,
            seg: None,
            seg_cursor: None,
            seps: Vec::new(),
            distrust: Vec::new(),
            cursor: Cursor::default(),
            trail: VecDeque::new(),
            next_id: 1,
            title_hash: 0,
            alt: false,
            started: false,
            screen_key: None,
            screen_conf: Vec::new(),
            screen_conf_at: None,
            screen_conf_row: None,
            title_changed: false,
            advice: HashMap::new(),
            areas: HashMap::new(),
            nested: RefCell::new(HashMap::new()),
            placed: RefCell::new(HashMap::new()),
        }
    }

    pub fn config(&self) -> &FrameConfig {
        &self.cfg
    }

    /// Id of the current layout. A layout seen before gets its id back.
    pub fn layout(&self) -> u32 {
        self.layout_id
    }

    /// The user asked for a page or turned the wheel: `dy < 0` up,
    /// `dy > 0` down; `at`: the screen cell of the wheel. A hint for the
    /// changes of the next `PAGED`, of the pane at `at` or of any pane.
    pub fn paged(&mut self, dy: i8, at: Option<(u16, u16)>, now: Duration) {
        if dy != 0 {
            self.paged[(dy > 0) as usize] = Some((now, at));
        }
    }

    /// Take the screen in, once per burst.
    pub fn update(&mut self, input: &ScreenInput, now: Duration) -> Vec<FrameEvent> {
        let mut ev = Vec::new();
        self.now = now;
        let resized = self.screen.scan(input.grid);
        let alt_changed = self.started && input.alt_screen != self.alt
            || input
                .events
                .iter()
                .any(|e| matches!(e, VtEvent::AltScreen(_)));
        if resized || alt_changed {
            self.raw_ready = now + ms(self.cfg.raw_settle_ms);
        }
        self.alt = input.alt_screen;
        let title_hash = fnv(input.title.as_bytes());
        let title_changed = self.started && title_hash != self.title_hash;
        self.title_hash = title_hash;
        if !self.started
            || (self.cursor.col, self.cursor.row) != (input.cursor.col, input.cursor.row)
        {
            self.trail.push_back(CursorSample {
                at: now,
                col: input.cursor.col,
                row: input.cursor.row,
            });
            while self.trail.len() > self.cfg.trail.max(1) {
                self.trail.pop_front();
            }
        }
        self.cursor = input.cursor;
        self.started = true;
        self.title_changed = title_changed;
        let mut screen_presets = false;
        if !self.supports.is_empty() && (self.screen.any_change || title_changed) {
            let all = Rect::new(0, 0, self.screen.cols, self.screen.rows);
            let pv = self.pane_view(input, all);
            let last = (self.screen_conf_at, self.screen_conf_row);
            if resized || alt_changed || self.detect_due(all, last, now) {
                self.screen_conf = self.supports.iter().map(|s| s.detect(&pv)).collect();
                self.screen_conf_at = Some(now);
                self.screen_conf_row = self.lone_row(all);
            }
            screen_presets = self.screen_conf.iter().any(|c| *c >= 0.5);
            self.screen_key = self
                .supports
                .iter()
                .zip(&self.screen_conf)
                .filter(|(_, c)| **c >= 0.5)
                .find_map(|(s, _)| s.frame_key(&pv));
        }

        // Segmentation, when something structural may have changed.
        let cursor_row = Some(input.cursor.row);
        let expired = self.distrust.iter().any(|d| d.until <= now);
        // A plugin that knows the screen may segment on anything it sees.
        let plugins = screen_presets || (self.screen.any_change && !self.areas.is_empty());
        if self.seg.is_none()
            || self.screen.class_change
            || cursor_row != self.seg_cursor
            || expired
            || plugins
        {
            self.distrust.retain(|d| d.until > now);
            let (mut leaves, mut seps, mut areas) = self.segment(input, now);
            let moved = {
                let s = &self.screen;
                let prev = |r: u16| {
                    if s.row_dirty[r as usize] {
                        s.prev_lines[r as usize].clone()
                    } else {
                        s.lines[r as usize].clone()
                    }
                };
                let next = |r: u16| s.lines[r as usize].clone();
                if resized {
                    Vec::new()
                } else {
                    scrolled_seps(&self.seps, &seps, &prev, &next)
                }
            };
            if !moved.is_empty() {
                for m in moved {
                    self.distrust.push(Distrust {
                        bar: m.bar,
                        area: m.parent,
                        until: now + ms(self.cfg.distrust_ms),
                    });
                }
                (leaves, seps, areas) = self.segment(input, now);
            }
            self.areas = areas;
            self.seps = seps;
            self.seg = Some(leaves);
            self.seg_cursor = cursor_row;
        }
        if alt_changed {
            // The other screen is other documents: every frame leaves, and
            // the ones of this screen are looked for again.
            for id in std::mem::take(&mut self.active) {
                self.deactivate(id, now, &mut ev);
            }
        }
        self.reconcile(now, Some(input), resized || alt_changed, &mut ev);

        // Panes.
        let chrome_changed = title_changed
            || alt_changed
            || self.active.iter().any(|id| {
                let p = &self.panes[id];
                p.kind == FrameKind::Chrome
                    && (p.rect.y..p.rect.bottom()).any(|r| self.screen.row_dirty[r as usize])
                    && self.chrome_dirty(p)
            });
        for id in self.active.clone() {
            self.observe(id, Some(input), now, chrome_changed, &mut ev);
        }

        // Heat.
        let all = Rect::new(0, 0, self.screen.cols, self.screen.rows);
        self.raw_heat.update(&self.screen, all, now);
        for id in &self.active {
            let p = self.panes.get_mut(id).unwrap();
            p.heat.update(&self.screen, p.rect, now);
        }
        self.promote(now, &mut ev);
        self.screen.settle();
        self.placed.borrow_mut().retain(|_, v| {
            v.retain(|e| e.used + Duration::from_secs(10) > now);
            !v.is_empty()
        });
        ev
    }

    /// Let time pass without a burst: promotions, commits, pending layout.
    pub fn tick(&mut self, now: Duration) -> Vec<FrameEvent> {
        let mut ev = Vec::new();
        if now < self.now || !self.started {
            return ev;
        }
        self.now = now;
        self.reconcile(now, None, false, &mut ev);
        for id in self.active.clone() {
            let p = &self.panes[&id];
            if p.fresh {
                self.observe(id, None, now, false, &mut ev);
            }
            let p = self.panes.get_mut(&id).unwrap();
            if !p.suspended {
                p.ext.commit_due(now, p.commit);
            }
        }
        let all = Rect::new(0, 0, self.screen.cols, self.screen.rows);
        self.raw_heat.update(&self.screen, all, now);
        for id in &self.active {
            let p = self.panes.get_mut(id).unwrap();
            p.heat.update(&self.screen, p.rect, now);
        }
        self.promote(now, &mut ev);
        ev
    }

    /// Next time `tick` has something to do.
    pub fn next_wake(&self) -> Option<Duration> {
        let mut wake: Option<Duration> = None;
        let mut at = |t: Duration| wake = Some(wake.map_or(t, |w: Duration| w.min(t)));
        if let Some((_, since)) = &self.pending {
            at(*since + ms(self.cfg.flap_ms));
        }
        if self.raw_ready > self.now {
            at(self.raw_ready);
        }
        for id in &self.active {
            let p = &self.panes[id];
            if p.fresh {
                at(self.now);
            }
            if p.state == FrameState::Candidate && !p.suspended {
                at(p.since + p.settle);
            }
            if !p.suspended
                && p.kind == FrameKind::Pane
                && let Some(t) = p.ext.next_commit(p.commit)
            {
                at(t);
            }
        }
        wake
    }

    /// Every frame, on screen or remembered, by id.
    pub fn list(&self) -> Vec<FrameInfo> {
        self.list_at(self.now)
    }

    /// `list`, with `idle` as it stands at `now`.
    pub fn list_at(&self, now: Duration) -> Vec<FrameInfo> {
        let idle = |id| self.idle(id, now).unwrap_or_default();
        let raw_idle = idle(RAW);
        let mut out = vec![FrameInfo {
            id: RAW,
            kind: FrameKind::Raw,
            state: if self.now >= self.raw_ready {
                FrameState::Stable
            } else {
                FrameState::Candidate
            },
            usable: self.started && self.now >= self.raw_ready,
            rect: [0, 0, self.screen.cols, self.screen.rows],
            origin: [0, 0],
            extent: [0, (self.screen.rows as i64 - 1).max(0)],
            key: None,
            support: None,
            idle: raw_idle.score,
            is_idle: raw_idle.idle,
        }];
        for p in self.panes.values() {
            let c = p.content();
            let o = p.origin();
            let (lo, hi) = if p.kind == FrameKind::Pane {
                p.ext.extent()
            } else {
                (o.y, o.y + c.h as i64 - 1)
            };
            let calm = idle(p.id);
            out.push(FrameInfo {
                id: p.id,
                kind: p.kind,
                state: p.state,
                usable: self.usable(p),
                rect: [c.x, c.y, c.w, c.h],
                origin: [o.x, o.y],
                extent: [lo, hi],
                key: p.key.clone(),
                support: p.support.map(|s| self.supports[s].name().to_string()),
                idle: calm.score,
                is_idle: calm.idle,
            });
        }
        out
    }
}
