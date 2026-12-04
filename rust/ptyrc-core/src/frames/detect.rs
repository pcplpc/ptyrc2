// SPDX-License-Identifier: GPL-3.0-or-later
//! Presets, segmentation and recognition of panes.

use super::*;

impl Frames {
    // -- internals -----------------------------------------------------

    pub(super) fn is_active(&self, id: FrameId) -> bool {
        self.active.contains(&id)
    }

    pub(super) fn usable(&self, p: &Pane) -> bool {
        p.state == FrameState::Stable && !p.suspended && self.is_active(p.id)
    }

    pub(super) fn chrome_dirty(&self, p: &Pane) -> bool {
        // Text only: a clock repainted with the same digits is no change.
        (0..p.rect.h).any(|r| {
            let row = (p.rect.y + r) as usize;
            self.screen.row_dirty[row]
                && Screen::hash_of(&self.screen.prev_lines[row], p.rect.x, p.rect.right())
                    != self.screen.row_hash(row as u16, p.rect.x, p.rect.right())
        })
    }

    pub(super) fn pane_view<'a>(&self, input: &'a ScreenInput<'a>, rect: Rect) -> PaneView<'a> {
        let cur = (input.cursor.col, input.cursor.row);
        PaneView {
            grid: input.grid,
            rect,
            area: self.areas.get(&r4(rect)).map_or(rect, |a| rect_of(*a)),
            cursor: rect.contains(cur.0, cur.1).then_some(cur),
            title: input.title,
            alt_screen: input.alt_screen,
        }
    }

    /// The row of `rect` that changed, when it is the only one.
    pub(super) fn lone_row(&self, rect: Rect) -> Option<u16> {
        let mut dirty = (rect.y..rect.bottom()).filter(|r| self.screen.row_dirty[*r as usize]);
        let first = dirty.next()?;
        dirty.next().is_none().then_some(first)
    }

    /// Is it time to look for presets again over `rect`: `last` is when
    /// they were, and the row that had changed alone then. The same row
    /// alone again waits (typing); another row is a paint that goes on.
    pub(super) fn detect_due(
        &self,
        rect: Rect,
        last: (Option<Duration>, Option<u16>),
        now: Duration,
    ) -> bool {
        let mut dirty = (rect.y..rect.bottom()).filter(|r| self.screen.row_dirty[*r as usize]);
        self.title_changed
            || last.0.is_none_or(|t| now >= t + DETECT_EVERY)
            || match (dirty.next(), dirty.next()) {
                (Some(_), Some(_)) => true,
                (Some(row), None) => last.1 != Some(row),
                _ => false,
            }
    }

    pub(super) fn detect(&self, pv: &PaneView) -> Option<usize> {
        let whole = pv.rect == Rect::new(0, 0, self.screen.cols, self.screen.rows)
            && self.screen_conf_at == Some(self.now)
            && self.screen_conf.len() == self.supports.len();
        let mut best: Option<(usize, f32)> = None;
        for (i, s) in self.supports.iter().enumerate() {
            let c = if whole {
                self.screen_conf[i]
            } else {
                s.detect(pv)
            };
            if c >= 0.5 && best.is_none_or(|b| c > b.1) {
                best = Some((i, c));
            }
        }
        best.map(|b| b.0)
    }

    /// What the preset `support` says of a pane.
    pub(super) fn advise(&self, pv: &PaneView, support: Option<usize>) -> Advice {
        match support {
            Some(s) => {
                let sup = &self.supports[s];
                Advice {
                    support,
                    chrome: sup.chrome(pv),
                    hint: sup.view_hint(pv),
                    key: sup.frame_key(pv),
                    tuning: sup.tuning(pv),
                }
            }
            None => Advice::default(),
        }
    }

    /// Key of a pane: what fills the screen first (a tmux window), then
    /// what the pane shows (a file).
    pub(super) fn full_key(&self, pane_key: Option<String>) -> Option<String> {
        match (&self.screen_key, pane_key) {
            (Some(s), Some(k)) if *s != k => Some(format!("{s}/{k}")),
            (Some(s), _) => Some(s.clone()),
            (None, k) => k,
        }
    }

    /// Leaves of the rectangles a preset made of `area`.
    fn preset_leaves(&self, rects: Vec<Rect>, area: Rect) -> Vec<Leaf> {
        let mut leaves: Vec<Leaf> = rects
            .into_iter()
            .map(|r| r.intersect(&area))
            .filter(|r| !r.is_empty())
            .map(|r| Leaf {
                rect: r4(r),
                kind: (r.h < self.cfg.min_pane_rows || r.w < self.cfg.min_pane_cols) as u8,
            })
            .collect();
        leaves.sort();
        leaves.dedup();
        leaves
    }

    /// The panes a preset makes of `rect`, a rectangle below the whole
    /// screen. Presets are looked for as on a pane (`detect_due`); those
    /// found are asked at every segmentation, `not` excepted: the preset
    /// that made `rect`. Returns the preset that answered.
    fn segment_nested(
        &self,
        input: &ScreenInput,
        rect: Rect,
        not: Option<usize>,
        now: Duration,
    ) -> Option<(usize, Vec<Leaf>)> {
        if rect.h < self.cfg.min_pane_rows || rect.w < self.cfg.min_pane_cols {
            return None;
        }
        let pv = PaneView {
            area: rect,
            ..self.pane_view(input, rect)
        };
        let mut nested = self.nested.borrow_mut();
        let last = nested
            .get(&r4(rect))
            .map_or((None, None), |n| (Some(n.0), n.1));
        if self.detect_due(rect, last, now) {
            let found = (0..self.supports.len())
                .filter(|i| self.supports[*i].detect(&pv) >= 0.5)
                .collect();
            if nested.len() >= 64 {
                nested.retain(|_, n| now < n.0 + NESTED_KEEP);
            }
            nested.insert(r4(rect), (now, self.lone_row(rect), found));
        }
        nested[&r4(rect)]
            .2
            .iter()
            .filter(|i| Some(**i) != not)
            .find_map(|i| Some((*i, self.supports[*i].segment(&pv)?)))
            .map(|(i, rects)| (i, self.preset_leaves(rects, rect)))
    }

    /// The panes of the preset `by`, each cut once more by another
    /// preset that knows it (an app in a pane of an app): two presets
    /// deep, no further. `areas` gets the area of every pane.
    fn nest(
        &self,
        input: &ScreenInput,
        leaves: Vec<Leaf>,
        area: Rect,
        by: usize,
        areas: &mut Areas,
        now: Duration,
    ) -> Vec<Leaf> {
        let mut out = Vec::with_capacity(leaves.len());
        for leaf in leaves {
            let inner = (leaf.kind == 0)
                .then(|| self.segment_nested(input, leaf.rect(), Some(by), now))
                .flatten();
            match inner {
                Some((_, inner)) => {
                    areas.extend(inner.iter().map(|l| (l.rect, leaf.rect)));
                    out.extend(inner);
                }
                None => {
                    areas.insert(leaf.rect, r4(area));
                    out.push(leaf);
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }

    pub(super) fn segment(
        &self,
        input: &ScreenInput,
        now: Duration,
    ) -> (Vec<Leaf>, Vec<Sep>, Areas) {
        let all = Rect::new(0, 0, self.screen.cols, self.screen.rows);
        let pv = self.pane_view(input, all);
        // The whole screen is cut by the preset surest of it, and no
        // other: an app at the top left of a tmux looks like the screen.
        let mut best: Option<(usize, f32)> = None;
        for (i, s) in self.supports.iter().enumerate() {
            let conf = match self.screen_conf.get(i) {
                Some(c) if self.screen_conf_at.is_some() => *c,
                _ => s.detect(&pv),
            };
            if conf >= 0.5 && best.is_none_or(|b| conf > b.1) {
                best = Some((i, conf));
            }
        }
        if let Some((i, _)) = best
            && let Some(rects) = self.supports[i].segment(&pv)
        {
            let leaves = self.preset_leaves(rects, all);
            let mut areas = Areas::new();
            let leaves = self.nest(input, leaves, all, i, &mut areas, now);
            return (leaves, Vec::new(), areas);
        }
        let areas = RefCell::new(Areas::new());
        let ask = |rect: Rect| {
            let (by, leaves) = self.segment_nested(input, rect, None, now)?;
            Some(self.nest(input, leaves, rect, by, &mut areas.borrow_mut(), now))
        };
        let (leaves, seps) = Segmenter {
            screen: &self.screen,
            cursor_row: Some(input.cursor.row),
            min_rows: self.cfg.min_pane_rows,
            min_cols: self.cfg.min_pane_cols,
            distrust: &self.distrust,
            now,
            leaves: Vec::new(),
            seps: Vec::new(),
            ask: (!self.supports.is_empty()).then_some(&ask),
        }
        .run();
        (leaves, seps, areas.into_inner())
    }

    /// Bring the layout in line with the last segmentation.
    pub(super) fn reconcile(
        &mut self,
        now: Duration,
        input: Option<&ScreenInput>,
        force: bool,
        ev: &mut Vec<FrameEvent>,
    ) {
        let Some(seg) = self.seg.clone() else { return };
        if seg == self.layout && self.layout_id != 0 && !force {
            self.pending = None;
            for id in self.active.clone() {
                self.resume(id);
            }
            return;
        }
        let start = match &self.pending {
            Some((p, since)) if *p == seg => *since,
            _ => now,
        };
        if force || self.layout_id == 0 || now >= start + ms(self.cfg.flap_ms) {
            self.pending = None;
            self.commit_layout(seg, now, input, ev);
        } else {
            for id in self.active.clone() {
                let p = &self.panes[&id];
                let leaf = Leaf {
                    rect: r4(p.rect),
                    kind: (p.kind != FrameKind::Pane) as u8,
                };
                if seg.contains(&leaf) {
                    self.resume(id);
                } else {
                    self.panes.get_mut(&id).unwrap().suspended = true;
                }
            }
            // The layout will be committed on a tick, without the screen:
            // ask the presets now, for the rectangles to come. A tick
            // while it is pending keeps what was asked.
            if let Some(inp) = input {
                self.advice.clear();
                for leaf in seg.iter().filter(|l| l.kind == 0) {
                    let pv = self.pane_view(inp, leaf.rect());
                    let advice = self.advise(&pv, self.detect(&pv));
                    self.advice.insert(leaf.rect, advice);
                }
            }
            self.pending = Some((seg, start));
        }
    }

    /// End a suspension: what the pane missed is looked at again.
    fn resume(&mut self, id: FrameId) {
        let p = self.panes.get_mut(&id).unwrap();
        if p.suspended {
            p.suspended = false;
            p.hashes_valid = false;
        }
    }

    pub(super) fn new_pane(&mut self, leaf: &Leaf, now: Duration) -> FrameId {
        let id = self.next_id;
        self.next_id += 1;
        self.panes.insert(
            id,
            Pane {
                id,
                kind: leaf.kind(),
                state: FrameState::Candidate,
                since: now,
                rect: leaf.rect(),
                ext: Ext::new(self.cfg.max_lines),
                heat: Heat::default(),
                key: None,
                support: None,
                support_at: None,
                cleared: None,
                found: None,
                found_at: None,
                found_row: None,
                suspended: false,
                fresh: true,
                reattach: false,
                last_active: now,
                cursor_seen: Duration::ZERO,
                alt: self.alt,
                churn: None,
                monitor: false,
                declared: false,
                covered: Vec::new(),
                repaint_cursor: None,
                fed: None,
                left: 0,
                right: 0,
                gutter_cand: (0, 0),
                gutter_row: None,
                status_row: None,
                status_bad: false,
                plugin_left: 0,
                fixed_tb: None,
                hint: None,
                hashes: Vec::new(),
                hashes_valid: false,
                settle: ms(self.cfg.settle_ms),
                commit: ms(self.cfg.commit_ms),
            },
        );
        id
    }

    fn hashes_for(&self, rect: Rect, left: u16, right: u16) -> Vec<u64> {
        let (a, b) = if left + right >= rect.w {
            (rect.x, rect.right())
        } else {
            (rect.x + left, rect.right() - right)
        };
        (rect.y..rect.bottom())
            .map(|r| self.screen.row_hash(r, a, b))
            .collect()
    }

    /// The remembered frame that this rectangle of the screen shows.
    pub(super) fn recognise(
        &self,
        leaf: &Leaf,
        input: Option<&ScreenInput>,
        skip: &[FrameId],
        by_content: bool,
        left_at: Option<Duration>,
    ) -> Option<FrameId> {
        let rect = leaf.rect();
        // `by_content`: the key cannot tell the candidates apart. Without
        // the screen (a tick), the key asked while the layout was pending.
        let key = if by_content {
            None
        } else if let Some(inp) = input {
            let pv = self.pane_view(inp, rect);
            self.full_key(
                self.detect(&pv)
                    .and_then(|s| self.supports[s].frame_key(&pv)),
            )
        } else {
            self.full_key(self.advice.get(&leaf.rect).and_then(|a| a.key.clone()))
        };
        // Same rectangle first; else a frame whose rectangle overlaps (a
        // pane resized keeps its identity).
        for exact in [true, false] {
            let mut best: Option<(FrameId, f32, (Duration, Duration))> = None;
            for p in self.panes.values() {
                if p.state != FrameState::Inactive
                    || p.kind != leaf.kind()
                    || p.alt != self.alt
                    || skip.contains(&p.id)
                {
                    continue;
                }
                if exact != (p.rect == rect) {
                    continue;
                }
                if !exact {
                    let x = p.rect.intersect(&rect);
                    let small =
                        (p.rect.w as u32 * p.rect.h as u32).min(rect.w as u32 * rect.h as u32);
                    if p.kind == FrameKind::Chrome || (x.w as u32 * x.h as u32) * 2 < small {
                        continue;
                    }
                }
                let score = if p.kind == FrameKind::Chrome {
                    1.0
                } else if key.is_some() && p.key == key {
                    2.0 + p.ext.share(&self.hashes_for(rect, p.left, p.right))
                } else if key.is_some() && p.key.is_some() {
                    0.0
                } else {
                    p.ext.share(&self.hashes_for(rect, p.left, p.right))
                };
                if score >= self.cfg.identity
                    && best.is_none_or(|b| {
                        // Equal scores: the frame the cursor was in last.
                        score > b.1 || (score == b.1 && (p.cursor_seen, p.last_active) > b.2)
                    })
                {
                    best = Some((p.id, score, (p.cursor_seen, p.last_active)));
                }
            }
            if best.is_some() {
                return best.map(|b| b.0);
            }
        }
        // Too little text to tell (an empty shell resized): the one pane
        // that left the screen at this very layout, of the same key and
        // overlapping, is this one.
        let now = left_at?;
        if leaf.kind() != FrameKind::Pane {
            return None;
        }
        let inked = self
            .hashes_for(rect, 0, 0)
            .iter()
            .filter(|h| **h != screen::BLANK)
            .count();
        if inked >= 2 {
            return None;
        }
        let mut heirs = self.panes.values().filter(|p| {
            p.state == FrameState::Inactive
                && p.kind == FrameKind::Pane
                && p.alt == self.alt
                && p.last_active == now
                && p.key == key
                && !skip.contains(&p.id)
                && {
                    let x = p.rect.intersect(&rect);
                    let small =
                        (p.rect.w as u32 * p.rect.h as u32).min(rect.w as u32 * rect.h as u32);
                    (x.w as u32 * x.h as u32) * 2 >= small
                }
        });
        match (heirs.next(), heirs.next()) {
            (Some(p), None) => Some(p.id),
            _ => None,
        }
    }

    pub(super) fn attach(
        &mut self,
        id: FrameId,
        rect: Rect,
        now: Duration,
        ev: &mut Vec<FrameEvent>,
    ) {
        let p = self.panes.get_mut(&id).unwrap();
        p.rect = rect;
        p.state = FrameState::Candidate;
        p.since = now;
        p.suspended = false;
        p.fresh = true;
        p.reattach = true;
        p.hashes_valid = false;
        p.support_at = None;
        ev.push(FrameEvent::Attached { frame: id });
    }

    pub(super) fn deactivate(&mut self, id: FrameId, now: Duration, ev: &mut Vec<FrameEvent>) {
        let p = self.panes.get_mut(&id).unwrap();
        p.ext.flush(now);
        p.ext.reset_view();
        p.state = FrameState::Inactive;
        p.suspended = false;
        p.last_active = now;
        ev.push(FrameEvent::Inactive { frame: id });
    }

    pub(super) fn prune(&mut self, ev: &mut Vec<FrameEvent>) {
        loop {
            let inactive: Vec<(Duration, FrameId)> = self
                .panes
                .values()
                .filter(|p| p.state == FrameState::Inactive)
                .map(|p| (p.last_active, p.id))
                .collect();
            if inactive.len() <= self.cfg.max_inactive {
                return;
            }
            let (_, id) = inactive.into_iter().min().unwrap();
            self.panes.remove(&id);
            ev.push(FrameEvent::Dropped { frame: id });
        }
    }

    fn commit_layout(
        &mut self,
        seg: Vec<Leaf>,
        now: Duration,
        input: Option<&ScreenInput>,
        ev: &mut Vec<FrameEvent>,
    ) {
        let old = std::mem::take(&mut self.active);
        // Panes whose rectangle is gone leave first: a new leaf may take
        // their identity.
        let mut kept: Vec<FrameId> = Vec::new();
        for id in old {
            let p = &self.panes[&id];
            let leaf = Leaf {
                rect: r4(p.rect),
                kind: (p.kind != FrameKind::Pane) as u8,
            };
            if seg.contains(&leaf) && !kept.iter().any(|k| self.panes[k].rect == p.rect) {
                kept.push(id);
            } else {
                self.deactivate(id, now, ev);
            }
        }
        let mut active: Vec<FrameId> = Vec::with_capacity(seg.len());
        for leaf in &seg {
            let keep = kept.iter().copied().find(|id| {
                let p = &self.panes[id];
                p.rect == leaf.rect() && p.kind == leaf.kind()
            });
            if let Some(id) = keep {
                self.resume(id);
                active.push(id);
            } else if let Some(id) = self.recognise(leaf, input, &active, false, Some(now)) {
                self.attach(id, leaf.rect(), now, ev);
                active.push(id);
            } else {
                let id = self.new_pane(leaf, now);
                ev.push(FrameEvent::Added { frame: id });
                active.push(id);
            }
        }
        self.active = active;
        self.layout_id = match self.layouts.iter().position(|l| *l == seg) {
            Some(i) => i as u32 + 1,
            None => {
                self.layouts.push(seg.clone());
                self.layouts.len() as u32
            }
        };
        self.layout = seg;
        ev.push(FrameEvent::Layout {
            layout: self.layout_id,
        });
        self.prune(ev);
    }

    pub(super) fn promote(&mut self, now: Duration, ev: &mut Vec<FrameEvent>) {
        for id in &self.active {
            let p = self.panes.get_mut(id).unwrap();
            if p.state == FrameState::Candidate && !p.suspended && now >= p.since + p.settle {
                p.state = FrameState::Stable;
                ev.push(FrameEvent::Stable { frame: *id });
            }
        }
    }
}
