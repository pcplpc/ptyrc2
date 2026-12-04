// SPDX-License-Identifier: GPL-3.0-or-later
//! Extended frame: a sparse buffer of remembered lines and the view on it.
//! Scroll, splice, jump and edit detection from row hashes.

use super::screen::{BLANK, Line};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::time::Duration;

mod observe;

/// Distance between islands, in rows.
pub(crate) const ISLAND_GAP: i64 = 100_000;
/// One write of the app may reach the driver in several bursts, this far
/// apart; keys repeat more slowly. A row that leaves the view sooner
/// than this after it came was on its way through: not remembered.
pub(crate) const FEED_GAP: Duration = Duration::from_millis(10);
/// Islands kept per frame; the least recently shown goes first.
const MAX_ISLANDS: usize = 8;
/// Rows at an end of a pane with no chrome known there that a page
/// asked by the keyboard may leave out of its stitch.
const STITCH_CHROME: usize = 2;
/// Glyphs of a row that tells where a page went.
const STITCH_INK: usize = 4;

/// A run of frame rows whose place relative to the others is unknown.
#[derive(Clone, Copy, Debug, Default)]
struct Island {
    lo: i64,
    hi: i64,
    /// When the view was last on it, on the frame's own counter.
    used: u64,
    /// Where it is in the document, as last estimated (`Obs::progress`).
    share: Option<f32>,
}

#[derive(Clone, Debug)]
pub(crate) struct Row {
    pub hash: u64,
    pub since: Duration,
    pub committed: bool,
    pub line: Line,
}

#[derive(Clone, Debug)]
pub(crate) struct Stored {
    pub x0: i64,
    pub line: Line,
    pub hash: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Same,
    Edit,
    Scroll {
        dx: i64,
        dy: i64,
    },
    /// Rows `[from, to]` of the buffer moved by `dy`.
    Splice {
        from: i64,
        dy: i64,
    },
    Jump,
    /// Whole change, origin unknown. Nothing was applied.
    Lost,
    /// Whole change, and the app places the view on rows remembered with
    /// other content: another document. Nothing was applied.
    Other,
}

/// A change of the remembered buffer the scene must follow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shift {
    pub from: i64,
    pub to: i64,
    /// `None`: the rows are forgotten, not moved.
    pub dy: Option<i64>,
}

/// One observation of the pane.
pub(crate) struct Obs<'a> {
    /// Hash per pane row, content columns only.
    pub hashes: &'a [u64],
    /// Trimmed text of a pane row, content columns only.
    pub line: &'a dyn Fn(usize) -> Line,
    /// Content width, in columns.
    pub width: u16,
    /// Sum of the emulator scroll events over the pane, as a `dy`.
    pub seed: i64,
    /// Every one of those events pushed rows into the host scrollback: a
    /// real scroll of the main screen, not a repaint by line feeds.
    pub seed_real: bool,
    /// The scroll is a tape feed: one direction, less than the height of
    /// the region it moved, and no clear in the burst. Every line that
    /// went through the region is on screen before or after.
    pub seed_tape: bool,
    /// Pane rows `[a, b)` those events moved: no top chrome among them.
    pub seed_rows: Option<(usize, usize)>,
    /// This feed and those just before it sum to the height of the
    /// region or more: lines went through unseen, the distance is not
    /// known.
    pub overfed: bool,
    /// Cursor row inside the pane.
    pub cursor_row: Option<usize>,
    /// Absolute frame row of pane row 0, when the app shows it.
    pub hint_oy: Option<i64>,
    pub hint_ox: Option<i64>,
    /// `hint_oy` was read by a generic rule, not given by a plugin: it
    /// places a jump, and is refused when it contradicts a scroll.
    pub hint_soft: bool,
    /// Rows at the bottom known as chrome (the status row read).
    pub bottom_floor: u16,
    /// The side chrome is about to change: a horizontal move of the
    /// content is not a scroll.
    pub side_pending: bool,
    /// Top and bottom chrome imposed by a plugin.
    pub fixed_tb: Option<(u16, u16)>,
    /// The pane is on the alternate screen.
    pub alt: bool,
    /// Share of the document above the last row shown, `0..=1`, read on
    /// a prompt: an estimate.
    pub progress: Option<f32>,
    /// A page key or the wheel was just used on this pane: `(up, down)`.
    pub paged: (bool, bool),
    pub now: Duration,
}

#[derive(Default)]
pub(crate) struct Ext {
    pub lines: BTreeMap<i64, Stored>,
    index: HashMap<u64, Vec<i64>>,
    /// Frame row of pane row 0, frame column of the first content column.
    pub oy: i64,
    pub ox: i64,
    pub rows: Vec<Row>,
    pub top: u16,
    pub bottom: u16,
    chrome_obs: VecDeque<(u16, u16)>,
    pub absolute: bool,
    islands: Vec<Island>,
    cur: usize,
    uses: u64,
    width: u16,
    /// Set when `top` or `bottom` changed in the last observation.
    pub rect_changed: bool,
    pub shifts: Vec<Shift>,
    pub max_lines: usize,
    /// A soft hint contradicted the rows seen scrolling.
    pub hint_refused: bool,
    bottom_floor: u16,
    /// Rows of the document, estimated where rows and a share were both
    /// known, and that share: the largest tells best.
    total: Option<(f32, i64)>,
    /// The last row as it was before it alone was erased, in the last
    /// observation: a prompt taken away before a feed.
    erased: Option<u64>,
}

fn need(nb: usize, percent: usize, floor: usize) -> usize {
    floor.max((nb * percent).div_ceil(100))
}

impl Ext {
    pub fn new(max_lines: usize) -> Ext {
        Ext {
            islands: vec![Island::default()],
            max_lines,
            ..Ext::default()
        }
    }

    fn band(&self, h: usize) -> (usize, usize) {
        let (t, b) = (self.top as usize, self.bottom as usize);
        if t + b >= h { (0, h) } else { (t, h - b) }
    }

    fn view_rows(&self) -> (i64, i64) {
        let (a, b) = self.band(self.rows.len());
        (self.oy + a as i64, self.oy + (b as i64 - 1).max(a as i64))
    }

    /// Known rows of the island the view is on: `(min, max)`.
    pub fn extent(&self) -> (i64, i64) {
        let (lo, hi) = self.view_rows();
        let isl = &self.islands[self.cur];
        let known = self.lines.range(isl.lo..=isl.hi);
        let first = known.clone().next().map_or(lo, |(k, _)| *k);
        let last = known.last().map_or(hi, |(k, _)| *k);
        (lo.min(first), hi.max(last))
    }

    /// Known rows of every island.
    fn extent_all(&self) -> (i64, i64) {
        let (mut lo, mut hi) = self.view_rows();
        if let Some((k, _)) = self.lines.first_key_value() {
            lo = lo.min(*k);
        }
        if let Some((k, _)) = self.lines.last_key_value() {
            hi = hi.max(*k);
        }
        (lo, hi)
    }

    /// Last row that belongs to the current island: the row before the
    /// next island.
    fn island_limit(&self) -> i64 {
        let hi = self.islands[self.cur].hi;
        self.islands
            .iter()
            .filter(|i| i.lo > hi)
            .map(|i| i.lo - 1)
            .min()
            .unwrap_or(i64::MAX - ISLAND_GAP)
    }

    fn enter(&mut self, i: usize) {
        self.cur = i;
        self.uses += 1;
        self.islands[i].used = self.uses;
    }

    /// Forget the islands shown least recently.
    fn collect(&mut self) {
        while self.islands.len() > MAX_ISLANDS {
            let Some(old) = (0..self.islands.len())
                .filter(|i| *i != self.cur)
                .min_by_key(|i| self.islands[*i].used)
            else {
                return;
            };
            let Island { lo, hi, .. } = self.islands[old];
            let keys: Vec<i64> = self.lines.range(lo..=hi).map(|(k, _)| *k).collect();
            for k in keys {
                self.remove_line(k);
            }
            self.islands.remove(old);
            // Not a move: what is drawn on these rows goes with them.
            self.shifts.push(Shift {
                from: lo - 200,
                to: hi + 200,
                dy: None,
            });
            if old < self.cur {
                self.cur -= 1;
            }
        }
    }

    fn fresh(&self, o: &Obs, i: usize) -> Row {
        Row {
            hash: o.hashes[i],
            since: o.now,
            committed: false,
            line: (o.line)(i),
        }
    }

    /// Forget the view rows; the next observation starts anew.
    pub fn reset_view(&mut self) {
        self.rows.clear();
    }

    // -- buffer --------------------------------------------------------

    fn unindex(&mut self, hash: u64, y: i64) {
        if hash == BLANK {
            return;
        }
        if let Some(v) = self.index.get_mut(&hash) {
            v.retain(|r| *r != y);
            if v.is_empty() {
                self.index.remove(&hash);
            }
        }
    }

    fn remove_line(&mut self, y: i64) {
        if let Some(old) = self.lines.remove(&y) {
            self.unindex(old.hash, y);
        }
    }

    fn insert_line(&mut self, y: i64, s: Stored) {
        self.remove_line(y);
        if s.hash != BLANK {
            self.index.entry(s.hash).or_default().push(y);
        }
        self.lines.insert(y, s);
    }

    /// Remember a view row at frame row `y`.
    fn store(&mut self, y: i64, line: &Line, hash: u64) {
        let x0 = self.ox;
        let merged = match self.lines.get(&y) {
            Some(old) if old.x0 != x0 && old.line.trivial() && line.trivial() => {
                Some(merge(old, x0, line, self.width))
            }
            _ => None,
        };
        let stored = match merged {
            Some((mx0, text)) => {
                let ascii = text.is_ascii();
                Stored {
                    x0: mx0,
                    line: Line {
                        text,
                        cols: None,
                        ascii,
                    },
                    hash,
                }
            }
            None => Stored {
                x0,
                line: line.clone(),
                hash,
            },
        };
        self.insert_line(y, stored);
        let isl = &mut self.islands[self.cur];
        isl.lo = isl.lo.min(y);
        isl.hi = isl.hi.max(y);
        if self.lines.len() > self.max_lines {
            let mid = self.oy;
            let first = *self.lines.first_key_value().unwrap().0;
            let last = *self.lines.last_key_value().unwrap().0;
            self.remove_line(if mid - first > last - mid {
                first
            } else {
                last
            });
        }
    }

    /// Move the rows `[from, to]` by `dy`, over what is there.
    fn shift_rows(&mut self, from: i64, to: i64, dy: i64) {
        if dy == 0 || from > to {
            return;
        }
        let keys: Vec<i64> = self.lines.range(from..=to).map(|(k, _)| *k).collect();
        let mut moved = Vec::with_capacity(keys.len());
        for k in keys {
            let s = self.lines.remove(&k).unwrap();
            self.unindex(s.hash, k);
            moved.push((k + dy, s));
        }
        for (k, s) in moved {
            self.insert_line(k, s);
        }
        let isl = &mut self.islands[self.cur];
        if from <= isl.hi && to >= isl.lo {
            isl.lo = isl.lo.min(from.max(isl.lo) + dy);
            isl.hi = isl.hi.max(to.min(isl.hi) + dy);
        }
        self.shifts.push(Shift {
            from,
            to,
            dy: Some(dy),
        });
    }

    fn commit_row(&mut self, i: usize) {
        let (a, b) = self.band(self.rows.len());
        if i < a || i >= b || self.rows[i].committed {
            return;
        }
        self.rows[i].committed = true;
        let (line, hash) = (self.rows[i].line.clone(), self.rows[i].hash);
        self.store(self.oy + i as i64, &line, hash);
    }

    /// Remember the view rows unchanged for `commit` or longer.
    pub fn commit_due(&mut self, now: Duration, commit: Duration) {
        for i in 0..self.rows.len() {
            if !self.rows[i].committed && now >= self.rows[i].since + commit {
                self.commit_row(i);
            }
        }
    }

    /// Remember every view row seen before `now`: the frame leaves.
    pub fn flush(&mut self, now: Duration) {
        for i in 0..self.rows.len() {
            if self.rows[i].since < now {
                self.commit_row(i);
            }
        }
    }

    pub fn next_commit(&self, commit: Duration) -> Option<Duration> {
        let (a, b) = self.band(self.rows.len());
        self.rows[a..b]
            .iter()
            .filter(|r| !r.committed)
            .map(|r| r.since + commit)
            .min()
    }

    // -- lookups -------------------------------------------------------

    /// Origin (`oy`) that puts the most view rows on remembered lines.
    fn lookup(&self, hashes: &[u64], skip: Option<(i64, i64)>) -> Option<(i64, usize)> {
        let (a, b) = self.band(hashes.len());
        let mut votes: HashMap<i64, usize> = HashMap::new();
        for (i, h) in hashes.iter().enumerate().take(b).skip(a) {
            if *h == BLANK {
                continue;
            }
            if let Some(rows) = self.index.get(h) {
                for r in rows.iter().take(16) {
                    if skip.is_some_and(|(lo, hi)| *r >= lo && *r <= hi) {
                        continue;
                    }
                    *votes.entry(*r - i as i64).or_default() += 1;
                }
            }
        }
        votes.into_iter().max_by_key(|(o, n)| {
            (
                *n,
                std::cmp::Reverse((*o - self.oy).abs()),
                std::cmp::Reverse(*o),
            )
        })
    }

    /// Share of the non-blank view rows found in the buffer, anywhere.
    pub fn share(&self, hashes: &[u64]) -> f32 {
        let nb = hashes.iter().filter(|h| **h != BLANK).count();
        if nb < 2 {
            return 0.0;
        }
        let hit = hashes
            .iter()
            .filter(|h| **h != BLANK && self.index.contains_key(h))
            .count();
        hit as f32 / nb as f32
    }

    /// Start a new island far below what is known.
    pub fn island(&mut self) {
        let (_, hi) = self.extent_all();
        self.oy = (hi.max(0) / ISLAND_GAP + 2) * ISLAND_GAP;
        self.islands.push(Island {
            lo: self.oy,
            hi: self.oy,
            used: 0,
            share: None,
        });
        self.enter(self.islands.len() - 1);
        self.absolute = false;
        self.rows.clear();
        self.collect();
    }

    /// The view was placed at `oy`: on the island that holds these rows,
    /// or the one they are nearest to (rows given by the app are of one
    /// numbering, known or not in between).
    fn enter_island(&mut self, h: usize) {
        let (lo, hi) = (self.oy, self.oy + h as i64);
        let reach = ISLAND_GAP / 2;
        let found = self
            .islands
            .iter()
            .position(|i| lo <= i.hi && hi >= i.lo)
            .or_else(|| {
                self.islands
                    .iter()
                    .position(|i| lo <= i.hi + reach && hi >= i.lo - reach)
            });
        match found {
            Some(i) => {
                let isl = &mut self.islands[i];
                isl.lo = isl.lo.min(lo);
                isl.hi = isl.hi.max(lo);
                self.enter(i);
            }
            None => {
                self.islands.push(Island {
                    lo,
                    hi: lo,
                    used: 0,
                    share: None,
                });
                self.enter(self.islands.len() - 1);
                self.collect();
            }
        }
    }

    /// First rows on an island that holds nothing yet (the pane was wiped,
    /// then repainted): when they are remembered elsewhere the view is
    /// there, and the island is given back.
    fn rejoin(&mut self, o: &Obs) -> bool {
        let Island { lo, hi, .. } = self.islands[self.cur];
        if self.islands.len() < 2 || self.lines.range(lo..=hi).any(|(_, s)| s.hash != BLANK) {
            return false;
        }
        let h = o.hashes.len();
        let (a, b) = self.band(h);
        let nb = o.hashes[a..b].iter().filter(|x| **x != BLANK).count();
        let Some((oy, votes)) = self.lookup(o.hashes, None) else {
            return false;
        };
        if votes < need(nb, 50, 3) {
            return false;
        }
        let keys: Vec<i64> = self.lines.range(lo..=hi).map(|(k, _)| *k).collect();
        for k in keys {
            self.remove_line(k);
        }
        self.islands.remove(self.cur);
        self.cur = 0;
        self.oy = oy;
        self.enter_island(h);
        self.rows = (0..h).map(|i| self.fresh(o, i)).collect();
        self.mark_known(a, b);
        true
    }

    /// A share of the document read on screen. An island that holds
    /// nothing yet is put by it when first shown (`place`): among the others in the order of their
    /// shares when a slot is free between them, and at the estimated
    /// row within its slot. An estimate: islands stay `ISLAND_GAP`
    /// apart and are merged exactly when walked into. On the rows that
    /// start at 0 it tells the length of the document.
    fn estimate(&mut self, o: &Obs, place: bool) {
        let Some(share) = o.progress else { return };
        if o.hint_oy.is_some() || self.absolute {
            return;
        }
        let h = o.hashes.len();
        let (_, b) = self.band(h);
        let slot = |y: i64| y.div_euclid(ISLAND_GAP);
        let Island { lo, hi, .. } = self.islands[self.cur];
        let empty = self.islands.len() > 1 && self.lines.range(lo..=hi).next().is_none();
        if place && empty {
            let others = || {
                self.islands
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != self.cur)
                    .map(|(_, i)| i)
            };
            let before = others()
                .filter(|i| i.share.is_some_and(|s| s <= share))
                .map(|i| slot(i.hi))
                .max();
            let after = others()
                .filter(|i| i.share.is_some_and(|s| s > share))
                .map(|i| slot(i.lo))
                .min();
            let free = |s: i64| !others().any(|i| slot(i.lo) <= s && s <= slot(i.hi));
            let mine = slot(self.oy);
            let fits = |s: i64| before.is_none_or(|x| s > x) && after.is_none_or(|x| s < x);
            let to = if fits(mine) {
                Some(mine)
            } else {
                let from = before.map_or(0, |x| x + 1);
                let end = after.unwrap_or(from + 1);
                (from..end).find(|s| free(*s))
            };
            if let Some(to) = to {
                let row = self
                    .total
                    .map_or(0, |(_, t)| (share as f64 * t as f64) as i64 - b as i64)
                    .clamp(0, ISLAND_GAP / 2);
                self.oy = to * ISLAND_GAP + row;
                self.islands[self.cur].lo = self.oy;
                self.islands[self.cur].hi = self.oy;
            }
        } else if slot(lo) == 0
            && lo >= 0
            && share >= 0.05
            && self.total.is_none_or(|(s, _)| share >= s)
        {
            let seen = self.oy + b as i64;
            self.total = Some((share, (seen as f64 / share as f64) as i64));
        }
        self.islands[self.cur].share = Some(share);
    }

    /// Attach to a screen again: find the origin in the buffer.
    pub fn reattach(&mut self, o: &Obs) {
        self.rows.clear();
        let nb = o.hashes.iter().filter(|h| **h != BLANK).count();
        if let Some((oy, votes)) = self.lookup(o.hashes, None)
            && votes >= need(nb, 30, 2)
        {
            self.oy = oy;
            self.enter_island(o.hashes.len());
        }
    }
}

/// Merge a new view row at `x0` (authoritative over `width` columns) into a
/// stored line. Both trivial.
fn merge(old: &Stored, x0: i64, new: &Line, width: u16) -> (i64, String) {
    let o: Vec<char> = old.line.text.chars().collect();
    let n: Vec<char> = new.text.chars().collect();
    let start = old.x0.min(x0);
    let end = (old.x0 + o.len() as i64).max(x0 + n.len() as i64);
    let mut text = String::new();
    for x in start..end {
        let ch = if x >= x0 && x < x0 + width as i64 {
            n.get((x - x0) as usize).copied().unwrap_or(' ')
        } else if x >= old.x0 {
            o.get((x - old.x0) as usize).copied().unwrap_or(' ')
        } else {
            ' '
        };
        text.push(ch);
    }
    text.truncate(text.trim_end_matches(' ').len());
    (start, text)
}
