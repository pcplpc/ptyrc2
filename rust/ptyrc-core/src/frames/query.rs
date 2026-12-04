// SPDX-License-Identifier: GPL-3.0-or-later
//! Queries on frames: text, heat, search, placement.

use super::*;

impl Frames {
    /// Text of the frame rows `[y0, y1)`: what is shown, else what is
    /// remembered, else empty. Trailing spaces trimmed. Column 0 of every
    /// string is the same frame column.
    pub fn text(&self, id: FrameId, y0: i64, y1: i64) -> Vec<String> {
        let y1 = y1.min(y0.saturating_add(100_000));
        if id == RAW {
            return (y0..y1)
                .map(|y| {
                    if y >= 0 && y < self.screen.rows as i64 {
                        self.screen.lines[y as usize]
                            .text
                            .trim_end_matches(' ')
                            .to_string()
                    } else {
                        String::new()
                    }
                })
                .collect();
        }
        let Some(p) = self.panes.get(&id) else {
            return Vec::new();
        };
        let shown = self.is_active(id) && !p.ext.rows.is_empty();
        let c = p.content();
        let top = p.top() as i64;
        let mut rows: Vec<(i64, String)> = Vec::new();
        for y in y0..y1 {
            let i = y - p.ext.oy;
            let stored = p.ext.lines.get(&y);
            if shown && i >= top && i < top + c.h as i64 {
                let row = &p.ext.rows[i as usize];
                match stored {
                    Some(s) if row.committed => rows.push((s.x0, s.line.text.clone())),
                    _ => rows.push((p.ext.ox, row.line.text.clone())),
                }
            } else if let Some(s) = stored {
                rows.push((s.x0, s.line.text.clone()));
            } else {
                rows.push((i64::MAX, String::new()));
            }
        }
        let base = rows.iter().map(|r| r.0).min().unwrap_or(0).min(p.ext.ox);
        rows.into_iter()
            .map(|(x0, t)| {
                if t.is_empty() || x0 == base {
                    t
                } else {
                    format!("{}{}", " ".repeat((x0 - base) as usize), t)
                }
            })
            .collect()
    }

    /// Heatmap of the frame's view, as of the last update or tick.
    pub fn heat(&self, id: FrameId) -> Option<HeatView> {
        self.heat_at(id, self.now)
    }

    /// Heatmap of the frame's view at `now`: time passes without a tick.
    pub fn heat_at(&self, id: FrameId, now: Duration) -> Option<HeatView> {
        let now = now.max(self.now);
        if id == RAW {
            return Some(
                self.raw_heat
                    .view(Rect::new(0, 0, self.screen.cols, self.screen.rows), now),
            );
        }
        let p = self.panes.get(&id)?;
        if !self.active.contains(&id) {
            // Not on screen: nothing is known of it now.
            return Some(Heat::default().view(Rect::new(0, 0, p.rect.w, p.rect.h), now));
        }
        Some(p.heat.view(self.heat_rect(p), now))
    }

    fn heat_rect(&self, p: &Pane) -> Rect {
        let c = p.content();
        Rect::new(c.x - p.rect.x, c.y - p.rect.y, c.w, c.h)
    }

    /// How much of the frame is static at `now`.
    pub fn idle(&self, id: FrameId, now: Duration) -> Option<Idle> {
        self.heat_at(id, now).map(|h| h.idle())
    }

    /// The innermost pane showing a screen cell, and the frame position
    /// there. The raw frame when no pane does.
    pub fn at(&self, col: u16, row: u16) -> Option<(FrameId, FramePos)> {
        if col >= self.screen.cols || row >= self.screen.rows {
            return None;
        }
        let hit = self
            .active
            .iter()
            .filter_map(|id| self.info(*id))
            .filter(|i| i.rect.contains(col, row))
            .min_by_key(|i| (i.kind != FrameKind::Pane, i.rect.w as u32 * i.rect.h as u32));
        match hit {
            Some(i) => Some((i.id, i.to_frame(col, row)?)),
            None => Some((
                RAW,
                FramePos {
                    x: col as i64,
                    y: row as i64,
                },
            )),
        }
    }

    /// As `Surfaces::find`, with the error of a bad regular expression.
    pub fn try_find(
        &self,
        id: FrameId,
        query: &TextQuery,
        known: bool,
    ) -> Result<Vec<TextMatch>, String> {
        let pattern = if query.regex {
            query.pattern.clone()
        } else {
            regex::escape(&query.pattern)
        };
        let re = regex::RegexBuilder::new(&pattern)
            .case_insensitive(query.ignore_case)
            .build()
            .map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        let mut scan = |line: &Line, x0: i64, y: i64, info: &SurfaceInfo| {
            // For a regular expression trailing blanks are not text: `$`
            // is the end of what is written. A literal is searched in the
            // row as it is, so `"$ "` finds a prompt.
            let hay = if query.regex {
                line.text.trim_end_matches(' ')
            } else {
                &line.text[..]
            };
            for m in re.find_iter(hay) {
                if m.is_empty() || out.len() >= 10_000 {
                    continue;
                }
                let k0 = line.text[..m.start()].chars().count();
                let k1 = k0 + m.as_str().chars().count();
                let c0 = line.col_of(k0);
                // The column after the match; at the end of the text, from
                // the width of its last glyph.
                let c1 = if k1 < line.text.chars().count() {
                    line.col_of(k1)
                } else {
                    let last = m.as_str().chars().next_back().unwrap_or(' ');
                    line.col_of(k1 - 1) + if is_wide(last) { 2 } else { 1 }
                };
                let pos = FramePos {
                    x: x0 + c0 as i64,
                    y,
                };
                out.push(TextMatch {
                    frame: info.id,
                    x: pos.x,
                    y,
                    len: c1.saturating_sub(c0).max(1),
                    text: m.as_str().to_string(),
                    screen: if info.state == FrameState::Inactive {
                        None
                    } else {
                        info.to_screen(pos)
                    },
                });
            }
        };
        let info = self.info(id).ok_or_else(|| format!("no frame {id}"))?;
        if id == RAW {
            for (r, line) in self.screen.lines.iter().enumerate() {
                scan(line, 0, r as i64, &info);
            }
            return Ok(out);
        }
        let p = &self.panes[&id];
        let shown = self.is_active(id);
        let c = p.content();
        let (first, last) = (info.origin.y, info.origin.y + c.h as i64);
        if known {
            for (y, s) in p.ext.lines.range(..first) {
                scan(&s.line, s.x0, *y, &info);
            }
        }
        if shown {
            for r in 0..c.h {
                let y = first + r as i64;
                let i = (y - p.ext.oy) as usize;
                match p.ext.rows.get(i) {
                    // The remembered line may be wider than the view.
                    Some(row) if known && row.committed && p.ext.lines.contains_key(&y) => {
                        let s = &p.ext.lines[&y];
                        scan(&s.line, s.x0, y, &info)
                    }
                    Some(row) => scan(&row.line, p.ext.ox, y, &info),
                    None => scan(
                        &self.screen.lines[(c.y + r) as usize].slice(c.x, c.right()),
                        p.ext.ox,
                        y,
                        &info,
                    ),
                }
            }
        }
        if known {
            let from = if shown { last } else { first };
            for (y, s) in p.ext.lines.range(from..) {
                scan(&s.line, s.x0, *y, &info);
            }
        }
        Ok(out)
    }
}

impl Surfaces for Frames {
    fn info(&self, id: FrameId) -> Option<SurfaceInfo> {
        if id == RAW {
            let ready = self.started && self.now >= self.raw_ready;
            return Some(SurfaceInfo {
                id,
                kind: FrameKind::Raw,
                state: if ready {
                    FrameState::Stable
                } else {
                    FrameState::Candidate
                },
                rect: Rect::new(0, 0, self.screen.cols, self.screen.rows),
                origin: FramePos::default(),
                usable: ready,
            });
        }
        let p = self.panes.get(&id)?;
        Some(SurfaceInfo {
            id,
            kind: p.kind,
            state: p.state,
            rect: p.content(),
            origin: p.origin(),
            usable: self.usable(p),
        })
    }

    fn resolve(&self, sel: &FrameSel) -> Option<FrameId> {
        let name = match sel {
            FrameSel::Id(id) => return (*id == RAW || self.panes.contains_key(id)).then_some(*id),
            FrameSel::Name(n) => n.as_str(),
        };
        let panes = || {
            self.active
                .iter()
                .map(|id| &self.panes[id])
                .filter(|p| p.kind == FrameKind::Pane)
        };
        let area = |p: &Pane| p.rect.w as u32 * p.rect.h as u32;
        match name {
            "raw" => Some(RAW),
            "active" => {
                let (c, r) = (self.cursor.col, self.cursor.row);
                Some(
                    panes()
                        .filter(|p| p.rect.contains(c, r))
                        .min_by_key(|p| area(p))
                        .map_or(RAW, |p| p.id),
                )
            }
            "largest" => Some(
                panes()
                    .max_by_key(|p| (area(p), std::cmp::Reverse(p.id)))
                    .map_or(RAW, |p| p.id),
            ),
            "quietest" => Some(
                panes()
                    .filter(|p| self.usable(p))
                    .min_by(|x, y| {
                        (x.heat.mean_activity(), std::cmp::Reverse(area(x)))
                            .partial_cmp(&(y.heat.mean_activity(), std::cmp::Reverse(area(y))))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .map_or(RAW, |p| p.id),
            ),
            "idle" => Some(
                panes()
                    .filter(|p| self.usable(p))
                    .map(|p| (p.heat.view(self.heat_rect(p), self.now).idle(), p))
                    .max_by(|(a, x), (b, y)| {
                        (a.score, a.free, area(x))
                            .partial_cmp(&(b.score, b.free, area(y)))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .map_or(RAW, |(_, p)| p.id),
            ),
            other => {
                let id: FrameId = other.parse().ok()?;
                (id == RAW || self.panes.contains_key(&id)).then_some(id)
            }
        }
    }

    fn heat(&self, id: FrameId, now: Duration) -> Option<HeatView> {
        self.heat_at(id, now)
    }

    fn find(&self, id: FrameId, query: &TextQuery, known: bool) -> Vec<TextMatch> {
        self.try_find(id, query, known).unwrap_or_default()
    }

    fn place(
        &self,
        id: FrameId,
        w: u16,
        h: u16,
        prefer: Prefer,
        taken: &[Rect],
    ) -> Option<(u16, u16)> {
        let view = self.heat(id)?;
        let best = view.best(w, h, prefer, taken)?;
        let now = self.now;
        let mut cache = self.placed.borrow_mut();
        let entries = cache.entry((id, w, h, prefer as u8)).or_default();
        for e in entries.iter_mut() {
            let r = Rect::new(e.pos.0, e.pos.1, w, h);
            if taken.iter().any(|t| t.intersects(&r)) {
                continue;
            }
            let Some(current) = view.score(e.pos.0, e.pos.1, w, h, prefer) else {
                continue;
            };
            e.used = now;
            if (best.0, best.1) == e.pos || best.2 <= current + self.cfg.replace_margin {
                e.better_since = None;
                return Some(e.pos);
            }
            let since = *e.better_since.get_or_insert(now);
            if now >= since + ms(self.cfg.replace_ms) {
                e.pos = (best.0, best.1);
                e.better_since = None;
            }
            return Some(e.pos);
        }
        entries.push(Placed {
            pos: (best.0, best.1),
            better_since: None,
            used: now,
        });
        Some((best.0, best.1))
    }

    fn ink_row(&self, id: FrameId, y: i64, x: i64, w: u16) -> Option<Vec<bool>> {
        let stored = self.panes.get(&id)?.ext.lines.get(&y)?;
        let mut ink = vec![false; w as usize];
        for (k, ch) in stored.line.text.chars().enumerate() {
            let col = stored.x0 + stored.line.col_of(k) as i64 - x;
            for col in col..col + if is_wide(ch) { 2 } else { 1 } {
                if ch != ' ' && col >= 0 && col < w as i64 {
                    ink[col as usize] = true;
                }
            }
        }
        Some(ink)
    }

    fn cursor(&self) -> (u16, u16) {
        (self.cursor.col, self.cursor.row)
    }

    fn cursor_trail(&self) -> Vec<CursorSample> {
        self.trail.iter().copied().collect()
    }
}
