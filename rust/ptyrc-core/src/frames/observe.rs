// SPDX-License-Identifier: GPL-3.0-or-later
//! The tracker of one pane, fed once per burst or tick.

use super::*;

impl Frames {
    /// Line-number gutter of a pane: `(width, frame row of pane row 0)`.
    fn gutter(&self, rect: Rect) -> Option<(u16, i64)> {
        let mut run: Option<(usize, i64, u16, usize)> = None; // first row, number, end col, length
        let mut best: Option<(usize, i64, u16, usize)> = None;
        let mut nonblank = 0usize;
        for i in 0..rect.h as usize {
            let line = self.screen.lines[rect.y as usize + i].slice(rect.x, rect.right());
            if !line.text.trim_end_matches(' ').is_empty() {
                nonblank += 1;
            }
            let mut end = 0u16;
            let mut n: i64 = 0;
            let mut digits = 0;
            let mut ok = false;
            for (k, ch) in line.text.chars().enumerate() {
                if ch == ' ' && digits == 0 {
                    continue;
                }
                if ch.is_ascii_digit() && digits < 8 {
                    n = n * 10 + (ch as u8 - b'0') as i64;
                    digits += 1;
                    end = line.col_of(k) + 1;
                    continue;
                }
                ok = digits > 0 && ch == ' ';
                break;
            }
            let numbered = digits > 0
                && (ok || line.text.trim_end_matches(' ').chars().count() == end as usize);
            run = match run {
                Some((first, n0, e, len))
                    if numbered && e == end && n == n0 + (i - first) as i64 =>
                {
                    Some((first, n0, e, len + 1))
                }
                _ if numbered => Some((i, n, end, 1)),
                _ => None,
            };
            if let Some(r) = run
                && best.is_none_or(|b| r.3 > b.3)
            {
                best = Some(r);
            }
        }
        let (first, n0, end, len) = best?;
        if len < 3 || len * 10 < nonblank * 6 || end + 1 >= rect.w {
            return None;
        }
        // Numbers with nothing beside them are content (a counter, a
        // listing), not a gutter.
        let beside = (first..first + len)
            .filter(|i| {
                let line = self.screen.lines[rect.y as usize + i].slice(rect.x + end, rect.right());
                !line.text.trim_matches(' ').is_empty()
            })
            .count();
        if beside * 2 < len {
            return None;
        }
        Some((end + 1, n0 - 1 - first as i64))
    }

    /// Share of the document above the last row shown, as a prompt
    /// tells it: `45%`, `--More--(20%)`, `(END)`. The row is the last of
    /// the pane and holds the cursor.
    fn progress(&self, input: &ScreenInput, rect: Rect) -> Option<f32> {
        let (col, row) = (input.cursor.col, input.cursor.row);
        if rect.h < 2 || row + 1 != rect.bottom() || col < rect.x || col >= rect.right() {
            return None;
        }
        let line = self.screen.lines[row as usize].slice(rect.x, rect.right());
        progress_of(&line.text)
    }

    /// Position shown by a status row, as pagers print it: `line 30`,
    /// `lines 30-58/300`. The row is the last of the pane or the one
    /// below it, holds the cursor, starts in standout, on the alternate
    /// screen. Returns the frame row of the first content row.
    fn status(&self, input: &ScreenInput, rect: Rect) -> Option<i64> {
        let (col, row) = (input.cursor.col, input.cursor.row);
        if !input.alt_screen
            || rect.h == 0
            || col < rect.x
            || col >= rect.right()
            || row + 1 < rect.bottom()
            || row > rect.bottom()
            || row >= self.screen.rows
        {
            return None;
        }
        let first = (rect.x..rect.right()).find(|c| !input.grid.cell(*c, row).is_blank())?;
        if !input
            .grid
            .cell(first, row)
            .style
            .attrs
            .contains(ptyrc_vt::Attrs::INVERSE)
        {
            return None;
        }
        let line = self.screen.lines[row as usize].slice(rect.x, rect.right());
        status_line(&line.text)
    }

    /// Feed a pane's tracker with the screen. `input` is absent on a tick:
    /// plugins are not consulted then.
    pub(super) fn observe(
        &mut self,
        id: FrameId,
        input: Option<&ScreenInput>,
        now: Duration,
        chrome_changed: bool,
        ev: &mut Vec<FrameEvent>,
    ) {
        let Some(mut p) = self.panes.remove(&id) else {
            return;
        };
        if p.suspended {
            self.panes.insert(id, p);
            return;
        }
        if p.rect.contains(self.cursor.col, self.cursor.row) {
            p.cursor_seen = now;
        }
        if p.kind == FrameKind::Pane {
            self.cover(&mut p);
        }
        let dirty = !p.hashes_valid
            || (p.rect.y..p.rect.bottom()).any(|r| self.screen.row_dirty[r as usize]);
        if p.kind != FrameKind::Pane {
            p.fresh = false;
            p.hashes_valid = true;
            self.panes.insert(id, p);
            return;
        }
        let old_content = p.content();
        let mut new_key = p.key.clone();

        // Plugin knowledge: asked on a burst; on a tick, what was asked
        // for this rectangle while its layout was pending.
        let consult = self.consult(&mut p, input, dirty, now, &mut new_key);

        // Generic gutter: a number column is left chrome, with or without
        // a plugin. The plugin's own left chrome is a minimum.
        if dirty || consult {
            self.track_gutter(&mut p, input);
        }

        let (a, b) = self.rehash(&mut p);
        let hidden = hide_covered(&mut p);

        let screen = &self.screen;
        let rect = p.rect;
        let line = move |i: usize| {
            if let Some(l) = hidden.get(&i) {
                return l.clone();
            }
            let mut l = screen.lines[rect.y as usize + i].slice(a, b);
            l.trim_end();
            l
        };
        let (seed, seed_real, travel, room, cleared, seed_rows) = scrolls(input, rect);
        if cleared {
            p.cleared = Some(now);
        }
        let (hint_oy, hint_ox, hint_soft) = hints(&p);
        let cur = (self.cursor.col, self.cursor.row);
        let (pages, overfed) = feed(&mut p, (seed, travel, room), dirty, now);
        let obs = Obs {
            hashes: &p.hashes,
            line: &line,
            width: b - a,
            seed,
            seed_real,
            seed_tape: p.cleared.is_none_or(|t| now >= t + REPAINT)
                && travel == seed.abs()
                && (seed.abs() < room || pages),
            seed_rows,
            overfed,
            cursor_row: rect
                .contains(cur.0, cur.1)
                .then(|| (cur.1 - rect.y) as usize),
            hint_oy,
            hint_ox,
            hint_soft,
            bottom_floor: (hint_soft && self.cursor.row + 1 == rect.bottom()) as u16,
            side_pending: p.gutter_cand.1 > 0,
            fixed_tb: p.fixed_tb,
            alt: p.alt,
            progress: input.and_then(|inp| self.progress(inp, rect)),
            paged: self.paged_live(rect, now),
            now,
        };
        if p.reattach {
            p.ext.reattach(&obs);
            p.reattach = false;
        }
        let key_changed = p.key.is_some() && new_key.is_some() && p.key != new_key && !p.fresh;
        // A monitor is told by a repaint where the cells are: no clear, no
        // scroll. A pager or an editor showing another part of a listing
        // does one or the other, or is placed by a hint.
        // Nor does it show a cursor in the pane: nothing is read or edited
        // there.
        let still = !cleared && travel == 0 && p.cleared.is_none_or(|t| now >= t + REPAINT);
        let shown = self.cursor.visible && p.rect.contains(self.cursor.col, self.cursor.row);
        let in_place = still && !shown;
        let scrolled = monitor_scrolled(
            &mut p.monitor,
            (&p.ext.rows, &p.hashes),
            &line,
            (cleared, dirty),
            (seed, travel),
        );
        let out = if (p.declared || p.monitor && !scrolled) && !p.fresh {
            p.ext.rewrite(&obs)
        } else if p.fresh || dirty || consult || p.ext.rows.is_empty() {
            p.ext.observe(&obs)
        } else {
            Outcome::Same
        };
        p.fresh = false;
        if std::mem::take(&mut p.ext.hint_refused) {
            p.status_bad = true;
            p.status_row = None;
        }
        report(id, &mut p, out, old_content, now, ev);

        let other_doc = out == Outcome::Other;
        let same_shape =
            out == Outcome::Lost && !key_changed && still && repainted(&p.ext.rows, &line);
        // A cursor is shown: an editor paints a jump in a table this way,
        // when a key is pressed. Three repaints at even intervals (one
        // part in ten), the cursor on the same cell, no scroll nor jump
        // between them, are a monitor's, however far apart.
        let again = repaint_again(&mut p, out, cleared, same_shape, shown, cur, now);
        let repaint = same_shape && (in_place || again);
        if !matches!(out, Outcome::Lost | Outcome::Other) && !key_changed {
            p.key = new_key;
            self.panes.insert(id, p);
            return;
        }
        let change = Change {
            p,
            new_key,
            key_changed,
            other_doc,
            repaint,
        };
        self.replace(id, input, now, chrome_changed, change, ev);
    }

    /// Tells whether each direction was paged lately over `rect`.
    fn paged_live(&self, rect: Rect, now: Duration) -> (bool, bool) {
        let live = |p: Option<Paged>| {
            p.is_some_and(|(t, at)| now <= t + PAGED && at.is_none_or(|(x, y)| rect.contains(x, y)))
        };
        (live(self.paged[0]), live(self.paged[1]))
    }

    /// Records the rows of a pane that smaller frames cover.
    fn cover(&self, p: &mut Pane) {
        let area = |r: Rect| r.w as u32 * r.h as u32;
        let covered: Vec<(u16, u16)> = self
            .seg
            .iter()
            .flatten()
            .map(|l| l.rect())
            .filter(|r| *r != p.rect && area(*r) < area(p.rect))
            .map(|r| r.intersect(&p.rect))
            .filter(|x| !x.is_empty())
            .map(|x| (x.y - p.rect.y, x.bottom() - p.rect.y))
            .collect();
        if covered != p.covered {
            p.covered = covered;
            p.hashes_valid = false;
        }
    }

    /// Takes the plugin's advice for a pane; returns whether it was
    /// consulted.
    fn consult(
        &self,
        p: &mut Pane,
        input: Option<&ScreenInput>,
        dirty: bool,
        now: Duration,
        new_key: &mut Option<String>,
    ) -> bool {
        let consult = input.is_some() && (dirty || p.fresh || p.support_at.is_none());
        let advice = if let Some(inp) = input
            && consult
        {
            let pv = self.pane_view(inp, p.rect);
            // Looked for on every change; once found, a preset is kept
            // through `SUPPORT_HOLD` of not being seen (a command line
            // hides the ruler vim is known by).
            let last = (p.found_at, p.found_row);
            if p.fresh || !p.hashes_valid || self.detect_due(p.rect, last, now) {
                p.found = self.detect(&pv);
                p.found_at = Some(now);
                p.found_row = self.lone_row(p.rect);
            }
            let found = p.found;
            let held = p.support.is_some() && p.support_at.is_some_and(|t| now < t + SUPPORT_HOLD);
            let support = found.or(if held { p.support } else { None });
            if found.is_some() || !held {
                p.support_at = Some(now);
            }
            Some(self.advise(&pv, support))
        } else if input.is_none() && p.fresh {
            let advice = self.advice.get(&r4(p.rect)).cloned();
            if advice.is_some() {
                p.support_at = Some(now);
            }
            advice
        } else {
            None
        };
        if let Some(advice) = advice {
            let t = advice.tuning;
            p.settle = ms(t.settle_ms.unwrap_or(self.cfg.settle_ms));
            p.commit = ms(t.commit_ms.unwrap_or(self.cfg.commit_ms));
            p.declared = t.monitor;
            p.support = advice.support;
            p.fixed_tb = advice.chrome.map(|c| (c.top, c.bottom));
            let (l, r) = advice.chrome.map_or((0, 0), |c| (c.left, c.right));
            p.plugin_left = l;
            if r != p.right {
                p.right = r;
                p.ext.reset_view();
                p.hashes_valid = false;
            }
            p.hint = advice.hint;
            *new_key = self.full_key(advice.key);
        }
        consult || (input.is_none() && p.fresh)
    }

    /// Follows the number column of a pane and its status row.
    fn track_gutter(&self, p: &mut Pane, input: Option<&ScreenInput>) {
        let found = self.gutter(p.rect).filter(|g| g.0 >= p.plugin_left);
        let width = found.map_or(p.plugin_left, |g| g.0);
        if width == p.left {
            p.gutter_cand = (width, 0);
        } else {
            p.gutter_cand = if p.gutter_cand.0 == width {
                (width, p.gutter_cand.1 + 1)
            } else {
                (width, 1)
            };
            // A number column is taken at once; its loss is believed
            // the second time (a half-drawn screen has none).
            // Sooner when the rows are the old ones moved left by the
            // width of the column.
            let moved_left = found.is_none() && p.left > width && {
                let (mut same, mut all) = (0usize, 0usize);
                for (i, row) in p.ext.rows.iter().enumerate().take(p.rect.h as usize) {
                    if row.line.text.is_empty() {
                        continue;
                    }
                    all += 1;
                    let x = p.rect.x + width;
                    let end = p.rect.right().saturating_sub(p.left - width).max(x);
                    let mut now_there = self.screen.lines[p.rect.y as usize + i].slice(x, end);
                    now_there.trim_end();
                    same += (now_there.text == row.line.text) as usize;
                }
                all >= 2 && same * 10 >= all * 6
            };
            if found.is_some() || moved_left || p.ext.lines.is_empty() || p.gutter_cand.1 >= 2 {
                p.gutter_cand = (width, 0);
                p.left = width;
                p.ext.reset_view();
                p.hashes_valid = false;
            }
        }
        p.gutter_row = found.filter(|g| g.0 == p.left).map(|g| g.1);
        if let Some(inp) = input {
            p.status_row = if p.status_bad {
                None
            } else {
                self.status(inp, p.rect)
            };
        }
    }

    /// Hashes the rows of a pane's content columns; returns the columns.
    fn rehash(&self, p: &mut Pane) -> (u16, u16) {
        // Row hashes of the content columns.
        let (a, b) = {
            let (l, r) = if p.left + p.right >= p.rect.w {
                (0, 0)
            } else {
                (p.left, p.right)
            };
            (p.rect.x + l, p.rect.right() - r)
        };
        if !p.hashes_valid || p.hashes.len() != p.rect.h as usize {
            p.hashes = (p.rect.y..p.rect.bottom())
                .map(|r| self.screen.row_hash(r, a, b))
                .collect();
            p.hashes_valid = true;
        } else {
            for r in 0..p.rect.h {
                if self.screen.row_dirty[(p.rect.y + r) as usize] {
                    p.hashes[r as usize] = self.screen.row_hash(p.rect.y + r, a, b);
                }
            }
        }
        (a, b)
    }

    /// Replaces a pane that shows something else, then observes the
    /// frame that now holds the rectangle.
    fn replace(
        &mut self,
        id: FrameId,
        input: Option<&ScreenInput>,
        now: Duration,
        chrome_changed: bool,
        change: Change,
        ev: &mut Vec<FrameEvent>,
    ) {
        let Change {
            p,
            new_key,
            key_changed,
            other_doc,
            repaint,
        } = change;
        // The pane shows something else entirely.
        let leaf = Leaf {
            rect: r4(p.rect),
            kind: 0,
        };
        let same_key = p.key.is_some() && p.key == new_key;
        self.panes.insert(id, p);
        let other = if same_key && !other_doc {
            None
        } else {
            self.recognise(&leaf, input, &self.active, same_key, None)
        };
        let next = if let Some(other) = other {
            self.deactivate(id, now, ev);
            self.attach(other, leaf.rect(), now, ev);
            Some(other)
        } else if !key_changed
            && !other_doc
            && (repaint
                || self.panes[&id]
                    .churn
                    .is_some_and(|(t, n)| n >= 2 && now < t + CHURN))
        {
            // The same shape with other values, or replaced twice in a row
            // and whole again: a pane that repaints itself (a monitor), not
            // documents taking turns. Rewritten in place.
            let p = self.panes.get_mut(&id).unwrap();
            p.churn = Some((now, 2));
            p.monitor = true;
            p.ext.reset_view();
            p.fresh = true;
            None
        } else if key_changed || other_doc || (chrome_changed && !same_key) {
            let before = self.panes[&id]
                .churn
                .filter(|(t, _)| now < *t + CHURN)
                .map_or(0, |(_, n)| n);
            self.deactivate(id, now, ev);
            let fresh = self.new_pane(&leaf, now);
            self.panes.get_mut(&fresh).unwrap().churn = Some((now, before + 1));
            ev.push(FrameEvent::Added { frame: fresh });
            Some(fresh)
        } else {
            // A jump inside the same frame, to rows never seen.
            let p = self.panes.get_mut(&id).unwrap();
            p.ext.island();
            p.fresh = true;
            ev.push(FrameEvent::Jump { frame: id });
            None
        };
        let target = match next {
            Some(n) => {
                let slot = self.active.iter().position(|x| *x == id).unwrap();
                self.active[slot] = n;
                self.prune(ev);
                n
            }
            None => id,
        };
        self.observe(target, input, now, false, ev);
    }
}

/// What `observe` found when a pane shows something else.
struct Change {
    p: Pane,
    new_key: Option<String>,
    key_changed: bool,
    other_doc: bool,
    repaint: bool,
}

/// Holds the rows of a pane under an overlay as they were.
fn hide_covered(p: &mut Pane) -> HashMap<usize, Line> {
    // Rows under an overlay keep what they showed: they do not vote
    // for a scroll or a jump, and are not rewritten. Never seen
    // before, they are blank: the overlay's text is not the pane's.
    let known = p.ext.rows.len() == p.hashes.len();
    let mut hidden: HashMap<usize, Line> = HashMap::new();
    for (a, b) in &p.covered {
        for i in *a as usize..*b as usize {
            let (hash, line) = if known {
                (p.ext.rows[i].hash, p.ext.rows[i].line.clone())
            } else {
                (screen::BLANK, Line::blank())
            };
            p.hashes[i] = hash;
            hidden.insert(i, line);
        }
    }
    hidden
}

/// Sums the scrolls of a burst over `rect`: `(seed, seed_real, travel,
/// room, cleared, seed_rows)`.
fn scrolls(
    input: Option<&ScreenInput>,
    rect: Rect,
) -> (i64, bool, i64, i64, bool, Option<(usize, usize)>) {
    let mut seed = 0i64;
    let mut seed_real = true;
    let (mut travel, mut room, mut cleared) = (0i64, i64::MAX, false);
    let mut seed_rows: Option<(usize, usize)> = None;
    if let Some(inp) = input {
        for e in inp.events {
            if let VtEvent::Scroll {
                region,
                dy,
                scrollback,
            } = e
            {
                let x = region.intersect(&rect);
                if x.w as u32 * 5 >= rect.w as u32 * 4 && x.h as u32 * 5 >= rect.h as u32 * 4 {
                    seed -= *dy as i64;
                    seed_real &= *scrollback;
                    travel += (*dy as i64).abs();
                    room = room.min(x.h as i64);
                    let (a, b) = ((x.y - rect.y) as usize, (x.bottom() - rect.y) as usize);
                    seed_rows = Some(seed_rows.map_or((a, b), |(c, d)| (a.min(c), b.max(d))));
                }
            } else if matches!(e, VtEvent::Clear | VtEvent::AltScreen(_)) {
                cleared = true;
            }
        }
    }
    (seed, seed_real, travel, room, cleared, seed_rows)
}

/// Places a pane by its hints: `(row offset, column, soft)`.
fn hints(p: &Pane) -> (Option<i64>, Option<i64>, bool) {
    let (hint_oy, hint_ox) = match (p.fixed_tb, p.hint) {
        (Some((t, _)), Some(h)) => (h.row.map(|r| r - t as i64), h.col),
        (None, Some(h)) => (h.row.map(|r| r - p.ext.top as i64), h.col),
        _ => (None, None),
    };
    // Numbers on screen are the better witness; a status row is read
    // when nothing else tells.
    let hint_oy = p.gutter_row.or(hint_oy);
    let top = p.fixed_tb.map_or(p.ext.top, |tb| tb.0) as i64;
    let (hint_oy, hint_soft) = match hint_oy {
        Some(oy) => (Some(oy), false),
        None => (p.status_row.map(|r| r - top), p.status_row.is_some()),
    };
    (hint_oy, hint_ox, hint_soft)
}

/// Tells pages and feeds in pieces: `(pages, overfed)`.
fn feed(
    p: &mut Pane,
    (seed, travel, room): (i64, i64, i64),
    dirty: bool,
    now: Duration,
) -> (bool, bool) {
    // Whole pages fed in one burst (a key held): a pager feeds a page
    // as the region less its prompt rows, a jump as a whole region
    // or by a clear. Two to four pages are told from a jump by the
    // count.
    let page = room - p.fixed_tb.map_or(p.ext.bottom, |tb| tb.1) as i64;
    let paged = |fed: i64| {
        page >= 2 && page < room && fed.abs() % page == 0 && (1..=4).contains(&(fed.abs() / page))
    };
    let pages = seed.abs() >= room && paged(seed);
    // A feed of a screen or more that came in pieces is a jump as
    // well: no piece tells, their sum does.
    // A piece ends where the write was cut. A feed that is whole
    // ends on the prompt as it was: the bottom chrome, once learned,
    // tells a piece from a feed, and time does not (a page and part
    // of the next, a wheel flick). Without it, pieces are feeds less
    // than `FEED_GAP` apart.
    let mut overfed = false;
    if seed != 0 && travel == seed.abs() {
        let last = p.hashes.last().copied().unwrap_or(screen::BLANK);
        let before = match p.ext.rows.last() {
            Some(r) if p.ext.rows.len() == p.hashes.len() && p.ext.bottom > 0 => r.hash,
            _ => screen::BLANK,
        };
        let (sum, prompt) = match p.fed {
            Some((t, sum, prompt))
                if sum.signum() == seed.signum()
                    && now
                        <= t + if prompt == screen::BLANK {
                            ext::FEED_GAP
                        } else {
                            PIECES
                        } =>
            {
                (sum + seed, prompt)
            }
            _ => (seed, before),
        };
        overfed = sum != seed && sum.abs() >= room && !paged(sum);
        let whole = prompt != screen::BLANK && last == prompt;
        p.fed = (!overfed && !whole).then_some((now, sum, prompt));
    } else if dirty {
        p.fed = None;
    }
    (pages, overfed)
}

/// Drops a monitor that stopped repainting in place; returns whether it
/// scrolled.
fn monitor_scrolled(
    monitor: &mut bool,
    (rows, hashes): (&[Row], &[u64]),
    line: &dyn Fn(usize) -> Line,
    (cleared, dirty): (bool, bool),
    (seed, travel): (i64, i64),
) -> bool {
    if *monitor && dirty && rows.len() == hashes.len() {
        let (mut inked, mut changed) = (0usize, 0usize);
        for (row, hash) in rows.iter().zip(hashes) {
            inked += (row.hash != screen::BLANK || *hash != screen::BLANK) as usize;
            changed += (row.hash != *hash) as usize;
        }
        if cleared || (changed * 2 >= inked && !repainted(rows, line)) {
            *monitor = false;
        }
    }
    // A monitor that scrolls its list says so, and the rows agree.
    *monitor && seed != 0 && travel == seed.abs() && {
        let h = hashes.len() as i64;
        let (mut all, mut moved) = (0usize, 0usize);
        for i in 0..h {
            let j = i + seed;
            if (0..h).contains(&j) && hashes[i as usize] != screen::BLANK {
                all += 1;
                moved +=
                    (rows.get(j as usize).map(|r| r.hash) == Some(hashes[i as usize])) as usize;
            }
        }
        all >= 2 && moved * 10 >= all * 9
    }
}

/// Pushes the events of an observation.
fn report(
    id: FrameId,
    p: &mut Pane,
    out: Outcome,
    old_content: Rect,
    now: Duration,
    ev: &mut Vec<FrameEvent>,
) {
    for s in p.ext.shifts.drain(..) {
        ev.push(match s.dy {
            Some(dy) => FrameEvent::Shift {
                frame: id,
                from: s.from,
                to: s.to,
                dy,
            },
            None => FrameEvent::Forgotten {
                frame: id,
                from: s.from,
                to: s.to,
            },
        });
    }
    match out {
        Outcome::Scroll { dx, dy } => ev.push(FrameEvent::Scroll { frame: id, dx, dy }),
        Outcome::Jump => ev.push(FrameEvent::Jump { frame: id }),
        _ => {}
    }
    p.ext.commit_due(now, p.commit);
    if p.content() != old_content || p.ext.rect_changed {
        ev.push(FrameEvent::Rect { frame: id });
    }
}

/// Follows the repaints under a shown cursor; returns whether this one
/// came at the interval of the two before.
fn repaint_again(
    p: &mut Pane,
    out: Outcome,
    cleared: bool,
    same_shape: bool,
    shown: bool,
    cur: (u16, u16),
    now: Duration,
) -> bool {
    let mut again = false;
    if cleared
        || matches!(
            out,
            Outcome::Scroll { .. } | Outcome::Splice { .. } | Outcome::Jump
        )
    {
        p.repaint_cursor = None;
    } else if same_shape && shown {
        let since = match p.repaint_cursor {
            Some((at, t, every)) if at == cur => {
                let d = now.saturating_sub(t);
                again = every.is_some_and(|e| e.abs_diff(d) * 10 <= e.max(d));
                Some(d)
            }
            _ => None,
        };
        p.repaint_cursor = Some((cur, now, since));
    }
    again
}
