// SPDX-License-Identifier: GPL-3.0-or-later
//! The layout of widgets: rooms, placement, the sprites that show them.

use super::*;

/// One frame as a look sees it.
struct Look {
    info: SurfaceInfo,
    /// The view, clipped to the screen.
    view: Rect,
    /// Open cells of the view, row-major, before the widgets.
    open: Vec<bool>,
}

/// Order of the rooms: largest variant, nearest to `prefer`, largest
/// room, topmost, leftmost.
type Rank = (Reverse<u32>, i64, Reverse<u32>, u16, u16);

impl Widgets {
    /// Lay out, then add, move, update and remove the sprites. `cursor`:
    /// the screen cell of the cursor when it shows. Returns the widgets
    /// whose info changed, the gone ones included.
    pub fn tick(
        &mut self,
        now: Duration,
        base: &Grid,
        cursor: Option<(u16, u16)>,
        surfaces: &dyn Surfaces,
        scene: &mut Scene,
    ) -> Vec<WidgetInfo> {
        self.last_tick = now;
        let mut changed: Vec<WidgetInfo> = Vec::new();
        for (info, sprite) in std::mem::take(&mut self.gone) {
            if let Some(id) = sprite {
                scene.remove(id);
            }
            changed.push(info);
        }
        self.pending = false;
        if self.widgets.is_empty() {
            self.due = None;
            self.chase_due = None;
            self.dirty = false;
            self.urgent = false;
            return changed;
        }

        // A sprite removed by other means (`draw.remove`, `draw.clear`, a
        // frame forgotten) takes its widget away.
        let lost: Vec<WidgetId> = self
            .widgets
            .iter()
            .filter(|w| w.sprite.is_some_and(|s| !scene.contains(s)))
            .map(|w| w.id)
            .collect();
        for id in lost {
            if let Some(at) = self.widgets.iter().position(|w| w.id == id) {
                let w = self.widgets.remove(at);
                self.focus.take_if(|f| *f == id);
                changed.push(self.gone_info(&w));
                self.dirty = true;
            }
        }

        let focus = self.focus;
        // No variant left to show: it cannot be drawn.
        let mut forgotten =
            (self.widgets.iter()).any(|w| focus == Some(w.id) && self.variants_of(w).is_empty());
        for w in &mut self.widgets {
            if w.frame.is_none() {
                w.frame = surfaces.resolve(&w.sel);
            }
            let info = w.frame.and_then(|id| surfaces.info(id));
            w.live = info.is_some_and(|i| i.usable);
            w.seen = true;
            // Not usable for a while, the focus is kept; the frame gone,
            // it is lost.
            forgotten |= focus == Some(w.id) && w.frame.is_some() && info.is_none();
            if info.is_none() && w.place.is_some() {
                // The frame is no more.
                w.place = None;
                w.pressed = None;
                w.grow = None;
            }
            // A modal is laid out again when its view changes size.
            let size = info.map(|i| {
                let v = i.rect.intersect(&base.rect());
                (v.w, v.h)
            });
            if w.modal(focus) && w.live && w.place.is_some() && w.view != size {
                w.relayout = true;
                self.urgent = true;
            }
        }
        if forgotten {
            self.blur();
        }

        let timer = self.due.is_some_and(|d| now >= d);
        if self.dirty || self.urgent || timer {
            self.press(now, base, surfaces);
        }
        let paced = self
            .last_look
            .is_none_or(|l| now >= l + ms(self.cfg.look_ms));
        if self.urgent || timer || (self.dirty && paced) {
            self.look(now, base, cursor, surfaces);
            if self.widgets.iter().any(|w| w.modal(self.focus)) {
                // What a modal just covered is pressed from now.
                self.press(now, base, surfaces);
            }
            self.dirty = false;
            self.urgent = false;
            self.last_look = Some(now);
        }
        self.sync(now, surfaces, scene);
        self.schedule(now);

        for i in 0..self.widgets.len() {
            let info = self.info_of(&self.widgets[i]);
            if self.widgets[i].told.as_ref() != Some(&info) {
                self.widgets[i].told = Some(info.clone());
                changed.push(info);
            }
        }
        changed
    }

    /// Mark the placed widgets pressed or not: ink under them, or out of
    /// their view less its margin.
    fn press(&mut self, now: Duration, base: &Grid, surfaces: &dyn Surfaces) {
        // What the modals cover, in screen cells.
        let covers: Vec<Rect> = self
            .widgets
            .iter()
            .filter(|w| w.modal(self.focus) && w.live && !self.hidden.contains(&w.owner))
            .filter_map(|w| {
                let (p, info) = (w.place?, surfaces.info(w.frame?)?);
                let c = p.cover();
                Some(Rect::new(info.rect.x + c.x, info.rect.y + c.y, c.w, c.h))
            })
            .collect();
        let (hidden, focus) = (&self.hidden, self.focus);
        for w in self
            .widgets
            .iter_mut()
            .filter(|w| w.live && !w.modal(focus) && !hidden.contains(&w.owner))
        {
            let (Some(place), Some(info)) = (w.place, w.frame.and_then(|id| surfaces.info(id)))
            else {
                continue;
            };
            let view = info.rect.intersect(&base.rect());
            let r = place.rect();
            let m = w.margin;
            let out = r.right() + m > view.w
                || r.bottom() + m > view.h
                || view.x != info.rect.x
                || view.y != info.rect.y;
            let ink = !out
                && (r.y..r.bottom())
                    .any(|y| (r.x..r.right()).any(|x| base.cell(view.x + x, view.y + y).has_ink()));
            let under = !covers.is_empty() && {
                let on = Rect::new(info.rect.x + r.x, info.rect.y + r.y, r.w, r.h);
                covers.iter().any(|c| !c.intersect(&on).is_empty())
            };
            if out || ink || under {
                w.pressed.get_or_insert(now);
            } else {
                w.pressed = None;
            }
        }
    }

    /// The next timer: an eviction, a move, a cell turning quiet.
    fn schedule(&mut self, now: Duration) {
        let mut due: Option<Duration> = self.quiet_due.filter(|t| *t > now);
        let mut at = |t: Duration| {
            if t > now {
                due = Some(due.map_or(t, |d| d.min(t)));
            }
        };
        for w in self.widgets.iter().filter(|w| w.live) {
            if let Some(t) = w.pressed {
                at(t + ms(self.cfg.evict_ms));
            }
            if let Some((_, t)) = w.grow {
                at(t + ms(self.cfg.replace_ms));
            }
        }
        self.due = due;
    }

    /// The open cells of a frame's view before the widgets: no ink, not a
    /// panel, quiet, off the cursor's row. Also when the next cell that is
    /// otherwise open turns quiet.
    fn open_cells(
        &self,
        info: SurfaceInfo,
        base: &Grid,
        cursor: Option<(u16, u16)>,
        heat: Option<&HeatView>,
    ) -> (Look, Option<f32>) {
        let view = info.rect.intersect(&base.rect());
        let (w, h) = (view.w as usize, view.h as usize);
        let mut open = vec![false; w * h];
        let quiet = self.cfg.quiet_ms as f32 / 1000.0;
        let mut soonest: Option<f32> = None;
        if view.x == info.rect.x && view.y == info.rect.y {
            for y in 0..h {
                let sy = view.y + y as u16;
                if cursor.is_some_and(|(cx, cy)| cy == sy && cx >= view.x && cx < view.right()) {
                    continue;
                }
                for x in 0..w {
                    if base.cell(view.x + x as u16, sy).has_ink() {
                        continue;
                    }
                    let Some(heat) = heat.filter(|h| x < h.cols as usize && y < h.rows as usize)
                    else {
                        continue;
                    };
                    let i = y * heat.cols as usize + x;
                    if heat.class[i] == HeatClass::Panel {
                        continue;
                    }
                    let still = heat.still[i];
                    if still >= quiet {
                        open[y * w + x] = true;
                    } else {
                        let left = quiet - still;
                        soonest = Some(soonest.map_or(left, |s: f32| s.min(left)));
                    }
                }
            }
        }
        (Look { info, view, open }, soonest)
    }

    /// The best place for a widget as a new one, on `open` (view cells)
    /// less the rects `taken`. `cap`: only the variants of a smaller
    /// outer area.
    fn best(&self, w: &Widget, look: &Look, taken: &[Rect], cap: Option<u32>) -> Option<Place> {
        let (vw, vh) = (look.view.w as usize, look.view.h as usize);
        let mut open = look.open.clone();
        for t in taken {
            let t = t.intersect(&Rect::new(0, 0, look.view.w, look.view.h));
            for y in t.y..t.bottom() {
                open[y as usize * vw + t.x as usize..y as usize * vw + t.right() as usize]
                    .fill(false);
            }
        }
        let variants = self.variants_of(w);
        let thick = self.border_of(w).spec.thickness();
        let outer: Vec<(u16, u16)> = variants
            .iter()
            .map(|v| (v.size[0] + 2 * thick, v.size[1] + 2 * thick))
            .collect();
        let (gx, gy) = self.cfg.gap;
        let m = w.margin;
        let (vw16, vh16) = (look.view.w, look.view.h);
        let mut best: Option<(Rank, Place)> = None;
        for r in rooms::rooms(&open, vw, vh) {
            // The gap is kept from all but the edges of the view; the
            // margin from those.
            let keep = |gap: u16, edge: u16| {
                if edge == 0 {
                    m
                } else {
                    gap.max(m.saturating_sub(edge))
                }
            };
            let gl = keep(gx, r.x);
            let gr = keep(gx, vw16 - r.right());
            let gt = keep(gy, r.y);
            let gb = keep(gy, vh16 - r.bottom());
            if r.w < gl + gr || r.h < gt + gb {
                continue;
            }
            let (aw, ah) = (r.w - gl - gr, r.h - gt - gb);
            let target = w.fill * (r.w as f32 * r.h as f32);
            let pick = outer
                .iter()
                .enumerate()
                .filter(|(_, (ow, oh))| *ow <= aw && *oh <= ah)
                .filter(|(_, (ow, oh))| cap.is_none_or(|c| (*ow as u32 * *oh as u32) < c))
                .min_by(|(i, (aw_, ah_)), (j, (bw, bh))| {
                    let (a, b) = (*aw_ as u32 * *ah_ as u32, *bw as u32 * *bh as u32);
                    let (da, db) = ((a as f32 - target).abs(), (b as f32 - target).abs());
                    da.total_cmp(&db).then(b.cmp(&a)).then(i.cmp(j))
                });
            let Some((i, &(ow, oh))) = pick else {
                continue;
            };
            // On the side of the room `prefer` names; centred for `any`.
            let (fx, fy) = prefer_point(w.prefer).unwrap_or((1, 1));
            let at = (r.x + gl + (aw - ow) * fx / 2, r.y + gt + (ah - oh) * fy / 2);
            let dist = prefer_distance(w.prefer, at, (ow, oh), (vw16, vh16));
            let key = (
                Reverse(ow as u32 * oh as u32),
                dist,
                Reverse(r.w as u32 * r.h as u32),
                r.y,
                r.x,
            );
            if best.as_ref().is_none_or(|(k, _)| key < *k) {
                best = Some((
                    key,
                    Place {
                        variant: i,
                        at,
                        outer: (ow, oh),
                        over: None,
                    },
                ));
            }
        }
        best.map(|(_, p)| p)
    }

    /// Room for widget `i`, which has none: a widget placed in its frame,
    /// the largest first, takes a smaller variant, the largest that lets
    /// `i` in. `taken`: the obstacles, each with the index of its widget.
    /// Returns that widget, its new place, the place of `i`.
    fn squeeze(
        &self,
        i: usize,
        look: &Look,
        taken: &[(usize, Rect)],
    ) -> Option<(usize, Place, Place)> {
        let area = |p: &Place| p.outer.0 as u32 * p.outer.1 as u32;
        let w = &self.widgets[i];
        let mut placed: Vec<(usize, Place)> = self
            .widgets
            .iter()
            .enumerate()
            .filter(|(j, o)| {
                *j != i
                    && o.live
                    && !o.modal(self.focus)
                    && !self.hidden.contains(&o.owner)
                    && o.frame == w.frame
                    && !o.relayout
                    && o.pressed.is_none()
            })
            .filter_map(|(j, o)| Some((j, o.place?)))
            .collect();
        placed.sort_by_key(|(_, p)| Reverse(area(p)));
        for (j, place) in placed {
            let mut rects: Vec<Rect> = taken
                .iter()
                .filter(|(k, _)| *k != j)
                .map(|(_, r)| *r)
                .collect();
            let mut cap = area(&place);
            while let Some(small) = self.best(&self.widgets[j], look, &rects, Some(cap)) {
                rects.push(small.rect());
                let found = self.best(w, look, &rects, None);
                rects.pop();
                if let Some(found) = found {
                    return Some((j, small, found));
                }
                cap = area(&small);
            }
        }
        None
    }

    /// Lay the widgets out, the oldest first: those to place, those
    /// evicted, those that can grow.
    fn look(
        &mut self,
        now: Duration,
        base: &Grid,
        cursor: Option<(u16, u16)>,
        surfaces: &dyn Surfaces,
    ) {
        let mut looks: Vec<Look> = Vec::new();
        let mut soonest: Option<f32> = None;
        for i in 0..self.widgets.len() {
            let w = &self.widgets[i];
            if !w.live || self.hidden.contains(&w.owner) {
                continue;
            }
            let Some(info) = w.frame.and_then(|id| surfaces.info(id)) else {
                continue;
            };
            let evicted = w.pressed.is_some_and(|t| now >= t + ms(self.cfg.evict_ms));
            let mut fresh = w.place.is_none() || w.relayout || evicted;
            if !fresh && !w.recheck && (w.pressed.is_some() || w.modal(self.focus)) {
                // Pressed, not yet evicted: it stays. A modal stays.
                continue;
            }
            if !looks.iter().any(|l| l.info.id == info.id) {
                let heat = surfaces.heat(info.id, now);
                let (look, left) = self.open_cells(info, base, cursor, heat.as_ref());
                if let Some(left) = left {
                    soonest = Some(soonest.map_or(left, |s: f32| s.min(left)));
                }
                looks.push(look);
            }
            let look = looks.iter().find(|l| l.info.id == info.id).expect("looked");
            // Every other widget placed is an obstacle, in this view's
            // cells.
            let taken: Vec<(usize, Rect)> = self
                .widgets
                .iter()
                .enumerate()
                .filter(|(j, o)| *j != i && !self.hidden.contains(&o.owner))
                .filter_map(|(j, o)| {
                    let rect = o.screen?;
                    o.place?;
                    Some((j, obstacle(rect, look.view)?))
                })
                .collect();
            let rects: Vec<Rect> = taken.iter().map(|(_, r)| *r).collect();
            if w.recheck {
                // Back from a hidden owner: where it was, unless another
                // widget took the place meanwhile.
                let own = w.place.map(|p| p.rect());
                fresh |= own.is_some_and(|r| rects.iter().any(|t| !t.intersect(&r).is_empty()));
                self.widgets[i].recheck = false;
                let w = &self.widgets[i];
                if !fresh && (w.pressed.is_some() || w.modal(self.focus)) {
                    continue;
                }
            }
            let modal = self.widgets[i].modal(self.focus);
            let zoom = fresh && self.focus == Some(self.widgets[i].id);
            let mut found = match zoom {
                true => self.zoom(&self.widgets[i], look, &rects),
                false => self.best(&self.widgets[i], look, &rects, None),
            };
            let view = look.view;
            let on_screen = |p: Place| [view.x + p.at.0, view.y + p.at.1, p.outer.0, p.outer.1];
            if fresh && found.is_none() && modal {
                found = self.over(&self.widgets[i], view, self.widgets[i].prefer);
            } else if fresh
                && found.is_none()
                && let Some((j, small, place)) = self.squeeze(i, look, &taken)
            {
                let o = &mut self.widgets[j];
                o.place = Some(small);
                o.screen = Some(on_screen(small));
                o.grow = None;
                o.rev += 1;
                found = Some(place);
            }
            let w = &mut self.widgets[i];
            if fresh {
                if found != w.place {
                    w.rev += 1;
                }
                w.place = found;
                w.view = Some((view.w, view.h));
                w.pressed = None;
                w.grow = None;
                w.relayout = false;
            } else if let (Some(place), Some(new)) = (w.place, found) {
                let area = |p: &Place| p.outer.0 as u32 * p.outer.1 as u32;
                if area(&new) > area(&place) {
                    match w.grow {
                        Some((cand, since)) if cand == new => {
                            if now >= since + ms(self.cfg.replace_ms) {
                                w.place = Some(new);
                                w.grow = None;
                                w.rev += 1;
                            }
                        }
                        _ => w.grow = Some((new, now)),
                    }
                } else {
                    w.grow = None;
                }
            } else {
                w.grow = None;
            }
            w.screen = w.place.map(on_screen);
        }
        self.quiet_due = soonest.map(|s| now + Duration::from_secs_f32(s).max(ms(1)));
    }

    /// The place of a focused widget: as a modal over the text, centred,
    /// whatever its options. The blackout only when it is over text or
    /// other widgets: its rect and gap not all open cells, or meeting
    /// one of `taken`.
    fn zoom(&self, w: &Widget, look: &Look, taken: &[Rect]) -> Option<Place> {
        let mut place = self.over(w, look.view, Prefer::Center)?;
        let (vw, vh) = (look.view.w, look.view.h);
        let c = place.cover().intersect(&Rect::new(0, 0, vw, vh));
        let vw = vw as usize;
        let open = (c.y..c.bottom())
            .all(|y| (c.x..c.right()).all(|x| look.open[y as usize * vw + x as usize]));
        if open && !taken.iter().any(|t| t.intersects(&c)) {
            place.over = None;
        }
        Some(place)
    }

    /// The place of a modal no room takes, over the text: the largest
    /// variant that fits the view with the gap, at least the margin,
    /// around it; with the margin only when none does; with nothing when
    /// none does; the smallest, clipped, when none does. At `prefer`,
    /// centred for `any`.
    fn over(&self, w: &Widget, view: Rect, prefer: Prefer) -> Option<Place> {
        let thick = self.border_of(w).spec.thickness();
        let outer = |v: &Variant| (v.size[0] + 2 * thick, v.size[1] + 2 * thick);
        let area = |v: &Variant| outer(v).0 as u32 * outer(v).1 as u32;
        let variants = self.variants_of(w);
        let (gx, gy) = self.cfg.gap;
        let m = w.margin;
        let largest = |gx: u16, gy: u16| {
            variants
                .iter()
                .enumerate()
                .filter(|(_, v)| outer(v).0 + 2 * gx <= view.w && outer(v).1 + 2 * gy <= view.h)
                .max_by_key(|(i, v)| (area(v), Reverse(*i)))
        };
        let (gx, gy) = (gx.max(m), gy.max(m));
        let found = largest(gx, gy)
            .map(|f| (f, (gx, gy)))
            .or_else(|| largest(m, m).map(|f| (f, (m, m))))
            .or_else(|| largest(0, 0).map(|f| (f, (0, 0))));
        let (index, v, (gx, gy)) = match found {
            Some(((i, v), g)) => (i, v, g),
            None => {
                let (i, v) = variants
                    .iter()
                    .enumerate()
                    .min_by_key(|(i, v)| (area(v), *i))?;
                (i, v, (0, 0))
            }
        };
        let (ow, oh) = outer(v);
        let (fx, fy) = prefer_point(prefer).unwrap_or((1, 1));
        let at = (
            gx + view.w.saturating_sub(ow + 2 * gx) * fx / 2,
            gy + view.h.saturating_sub(oh + 2 * gy) * fy / 2,
        );
        // The blackout: the gap, as far as the view goes.
        let (bx, by) = self.cfg.gap;
        let over = [
            bx.min(at.0),
            by.min(at.1),
            bx.min(view.w.saturating_sub(at.0 + ow)),
            by.min(view.h.saturating_sub(at.1 + oh)),
        ];
        Some(Place {
            variant: index,
            at,
            outer: (ow, oh),
            over: Some(over),
        })
    }

    /// Bring the sprites in line with the places.
    fn sync(&mut self, now: Duration, surfaces: &dyn Surfaces, scene: &mut Scene) {
        let mut chase_due: Option<Duration> = None;
        for i in 0..self.widgets.len() {
            let w = &self.widgets[i];
            let info = w.frame.and_then(|id| surfaces.info(id));
            let screen = match (w.place, info) {
                (Some(p), Some(info)) => Some([
                    info.rect.x + p.at.0,
                    info.rect.y + p.at.1,
                    p.outer.0,
                    p.outer.1,
                ]),
                _ => None,
            };
            let spec = self.spec_of(w);
            let chase = spec.chasing().copied();
            let focused = self.focus == Some(w.id);
            let shown = (w.place)
                .and_then(|p| Some((p, self.variants_of(w).get(p.variant)?)))
                .filter(|_| !self.hidden.contains(&w.owner));
            let want = match (shown, w.frame) {
                (Some((p, v)), Some(frame)) => {
                    let cover = p.cover();
                    // Asking, not focused: the chevrons, when they fit.
                    let chevrons = (w.asks)
                        .filter(|_| !focused && chevrons_fit(&spec, &self.title_of(w), v.size[0]))
                        .map(|(asks, _)| Chevrons {
                            accent: accent(asks),
                            step: Chevrons::step(now),
                        });
                    let mut wake = |t: Duration| {
                        chase_due = Some(chase_due.map_or(t, |d: Duration| d.min(t)));
                    };
                    if w.live {
                        if let Some(c) = chase {
                            wake(c.next(now));
                        }
                        if chevrons.is_some() {
                            wake(Chevrons::next(now));
                        }
                    }
                    Some(Drawn {
                        frame,
                        at: (cover.x, cover.y),
                        layer: match focused && !w.layer_given {
                            true => Layer::HUD.0,
                            false => w.layer.0,
                        },
                        rev: w.rev,
                        motion: Motion {
                            chase: chase.map(|c| c.step(now)),
                            chevrons,
                        },
                    })
                }
                _ => None,
            };
            if want == w.drawn && w.sprite.is_some() == want.is_some() {
                self.widgets[i].screen = screen;
                continue;
            }
            let content = want.and_then(|d| self.content_of(w, d.motion));
            let w = &mut self.widgets[i];
            w.screen = screen;
            match (want, w.sprite) {
                (None, Some(id)) => {
                    scene.remove(id);
                    w.sprite = None;
                }
                (None, None) => {}
                (Some(d), sprite) => {
                    let anchor = Anchor::At {
                        at: [d.at.0 as i64, d.at.1 as i64],
                        space: Space::View,
                    };
                    let updated = sprite.is_some_and(|id| {
                        let old = w.drawn;
                        let patch = SpritePatch {
                            frame: (old.map(|o| o.frame) != Some(d.frame))
                                .then_some(FrameSel::Id(d.frame)),
                            anchor: Some(anchor.clone()),
                            content: (old.map(|o| (o.rev, o.motion)) != Some((d.rev, d.motion)))
                                .then(|| content.clone())
                                .flatten(),
                            layer: Some(Layer(d.layer)),
                            ..SpritePatch::default()
                        };
                        scene.update(id, patch, now).is_ok()
                    });
                    if !updated {
                        let spec = SpriteSpec {
                            frame: FrameSel::Id(d.frame),
                            anchor,
                            content,
                            layer: Some(Layer(d.layer)),
                            ..SpriteSpec::default()
                        };
                        w.sprite = scene.add(w.owner, spec, now).ok();
                    }
                }
            }
            w.drawn = if w.sprite.is_some() { want } else { None };
        }
        self.chase_due = chase_due;
    }

    /// The sprite content of a placed widget; none when not placed on a
    /// variant of its tag.
    fn content_of(&self, w: &Widget, motion: Motion) -> Option<Content> {
        let place = w.place?;
        let v = self.variants_of(w).get(place.variant)?;
        Some(compose_at(
            &self.spec_of(w),
            &self.title_of(w),
            v.content.as_ref(),
            v.size[0],
            v.size[1],
            motion,
            place.over.unwrap_or_default(),
        ))
    }
}

/// The point `prefer` names, in halves of a span: 0 the start, 1 the
/// middle, 2 the end. None for `any`.
fn prefer_point(prefer: Prefer) -> Option<(u16, u16)> {
    Some(match prefer {
        Prefer::TopLeft => (0, 0),
        Prefer::Top => (1, 0),
        Prefer::TopRight => (2, 0),
        Prefer::Left => (0, 1),
        Prefer::Center => (1, 1),
        Prefer::Right => (2, 1),
        Prefer::BottomLeft => (0, 2),
        Prefer::Bottom => (1, 2),
        Prefer::BottomRight => (2, 2),
        Prefer::Any => return None,
    })
}

/// How far a rect is from the point `prefer` names in a `vw x vh` view,
/// each axis scaled by the view's size; 0 for `any`.
fn prefer_distance(prefer: Prefer, at: (u16, u16), outer: (u16, u16), view: (u16, u16)) -> i64 {
    let Some((fx, fy)) = prefer_point(prefer) else {
        return 0;
    };
    let (fx, fy) = (fx as i64, fy as i64);
    let (vw, vh) = (view.0 as i64, view.1 as i64);
    // Doubled: the centre of the rect, the point in the view.
    let cx = 2 * at.0 as i64 + outer.0 as i64;
    let cy = 2 * at.1 as i64 + outer.1 as i64;
    (cx - fx * vw).abs() * vh + (cy - fy * vh).abs() * vw
}
