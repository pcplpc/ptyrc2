// SPDX-License-Identifier: GPL-3.0-or-later
//! The scene advanced in time: lifetimes, animations, effects, motion,
//! anchors.

use super::*;

impl Scene {
    /// Advance to `now`: lifetimes, animations, effects, motion, anchors.
    /// Effects see nothing of the app.
    pub fn tick(&mut self, now: Duration, surfaces: &dyn Surfaces) {
        self.advance(now, None, surfaces);
    }

    /// `tick`, over the app's grid `base`: effects that look are shown it.
    pub fn tick_on(&mut self, now: Duration, base: &Grid, surfaces: &dyn Surfaces) {
        self.advance(now, Some(base), surfaces);
    }

    fn advance(&mut self, now: Duration, base: Option<&Grid>, surfaces: &dyn Surfaces) {
        self.last_tick = now;
        let step = now >= self.moved + MOTION_STEP;
        if step {
            self.moved = now;
        }
        let cursor = surfaces.cursor();
        let mut dirty = false;
        // A frame of an animation or a lifetime ended.
        let mut looked = false;
        let mut dead: Vec<SpriteId> = Vec::new();
        let mut rev = self.rev;

        // Spots held by auto sprites, for `taken`.
        let mut spots: Vec<(SpriteId, FrameId, Rect)> = self
            .sprites
            .iter()
            .filter(|s| s.hidden.is_none())
            .filter_map(|s| {
                let (x, y) = s.auto.spot?;
                let (w, h) = s.size();
                Some((s.id, s.frame?, Rect::new(x, y, w, h)))
            })
            .collect();

        for sprite in &mut self.sprites {
            if sprite.hidden.is_some() {
                continue;
            }
            // A sprite that moves changes at the steps of the motion only:
            // the frames of its animation and its end wait for the next.
            let held = !step && sprite.mover.as_ref().is_some_and(Mover::moving);
            if !held && sprite.expires.is_some_and(|at| now >= at) {
                dead.push(sprite.id);
                looked = true;
                continue;
            }
            if sprite.frame.is_none() {
                sprite.frame = surfaces.resolve(&sprite.sel);
            }
            let info = sprite.frame.and_then(|id| surfaces.info(id));

            if !sprite.shown {
                // Nothing was seen yet: the show starts when it is.
                match &mut sprite.body {
                    Body::Anim(anim) => anim.since = now,
                    Body::Fx(_) => sprite.born = now,
                }
            }

            // Where an effect that looks stands: screen cell, frame position.
            let stand = match (&sprite.body, info.as_ref().filter(|i| i.usable)) {
                (Body::Fx(fx), Some(i)) if base.is_some() && fx.effect.looks() != Looks::No => {
                    sprite.locate(i, cursor).map(|(x, y)| {
                        let origin = (
                            i.origin.x + x - i.rect.x as i64,
                            i.origin.y + y - i.rect.y as i64,
                        );
                        ((x, y), origin, *i)
                    })
                }
                _ => None,
            };

            match &mut sprite.body {
                Body::Anim(anim) if anim.timed && !held => {
                    let mut ended = false;
                    loop {
                        let end = anim.since + Duration::from_millis(anim.ms[anim.cur]);
                        if now < end {
                            break;
                        }
                        if anim.cur + 1 == anim.frames.len() {
                            match &mut anim.plays {
                                Some(left) if *left <= 1 => {
                                    ended = true;
                                    break;
                                }
                                Some(left) => *left -= 1,
                                None => {}
                            }
                            anim.cur = 0;
                        } else {
                            anim.cur += 1;
                        }
                        anim.since = end;
                        dirty = true;
                        looked = true;
                        rev += 1;
                        sprite.rev = rev;
                    }
                    if ended {
                        looked = true;
                        dead.push(sprite.id);
                        continue;
                    }
                }
                Body::Anim(_) => {}
                Body::Fx(fx) => {
                    // The app scrolled under it: grains fixed on the text
                    // move in the same repaint.
                    let moved = stand.is_some_and(|(_, origin, _)| fx.origin != Some(origin));
                    if now >= fx.next || moved {
                        let (w, h) = match (fx.size, &info) {
                            (Some([w, h]), _) => (w, h),
                            (None, Some(info)) => (info.rect.w, info.rect.h),
                            (None, None) => (0, 0),
                        };
                        std::mem::swap(&mut fx.canvas, &mut fx.before);
                        fx.canvas.resize(w, h);
                        fx.canvas.clear();
                        if let (Some(base), Some(((x, y), origin, info))) = (base, stand) {
                            if fx.effect.looks() == Looks::Heat {
                                let fresh = fx.heat.as_ref().is_some_and(|(at, heat)| {
                                    now.saturating_sub(*at) < HEAT_EVERY
                                        && (heat.cols, heat.rows) == (info.rect.w, info.rect.h)
                                });
                                if !fresh {
                                    fx.heat = surfaces.heat(info.id, now).map(|h| (now, h));
                                }
                            }
                            let (cx, cy) = (cursor.0 as i64 - x, cursor.1 as i64 - y);
                            let inside = cx >= 0 && cy >= 0 && cx < w as i64 && cy < h as i64;
                            let mut under = Under::new(base, (x, y), info.rect)
                                .with_heat(fx.heat.as_ref().map(|(_, heat)| heat))
                                .with_frame(surfaces, info.id);
                            under.size = (w, h);
                            under.cursor = inside.then_some((cx as u16, cy as u16));
                            under.origin = origin;
                            fx.effect.look(&under);
                            fx.origin = Some(origin);
                        }
                        if !fx
                            .effect
                            .render(now.saturating_sub(sprite.born), &mut fx.canvas)
                        {
                            dead.push(sprite.id);
                            continue;
                        }
                        if now >= fx.next {
                            fx.next = now + fx.effect.period().max(Duration::from_millis(1));
                        }
                        // The same picture again: nothing to repaint.
                        if !fx.canvas.same_as(&fx.before) {
                            dirty = true;
                            rev += 1;
                            sprite.rev = rev;
                        }
                    }
                }
            }

            if let Some(m) = &mut sprite.mover
                && step
            {
                let dt = now.saturating_sub(m.last).as_secs_f64();
                m.last = now;
                m.vel.0 += m.motion.ax * dt;
                m.vel.1 += m.motion.ay * dt;
                m.off.0 += m.vel.0 * dt;
                m.off.1 += m.vel.1 * dt;
            }

            match &sprite.anchor {
                Anchor::Text {
                    text,
                    regex,
                    ignore_case,
                    nth,
                    ..
                } => {
                    sprite.text_at = sprite.frame.and_then(|id| {
                        let query = TextQuery {
                            pattern: text.clone(),
                            regex: *regex,
                            ignore_case: *ignore_case,
                        };
                        let matches = surfaces.find(id, &query, true);
                        let near = sprite.text_at.and_then(|(old, _)| {
                            matches
                                .iter()
                                .filter(|m| (m.y - old.y).abs() <= TEXT_STICKY_ROWS)
                                .min_by_key(|m| ((m.y - old.y).abs(), (m.x - old.x).abs()))
                        });
                        near.or_else(|| matches.get(*nth))
                            .map(|m| (FramePos { x: m.x, y: m.y }, m.len))
                    });
                }
                Anchor::Auto { auto } => {
                    if let Some(info) = info.as_ref().filter(|i| i.usable) {
                        let (w, h) = sprite.size();
                        let fits =
                            |(x, y): (u16, u16)| x + w <= info.rect.w && y + h <= info.rect.h;
                        let state = &mut sprite.auto;
                        if state.spot.is_some_and(|s| !fits(s)) {
                            state.spot = None;
                        }
                        if state.spot.is_none() || now >= state.next_check {
                            state.next_check = now + PLACE_EVERY;
                            let taken: Vec<Rect> = spots
                                .iter()
                                .filter(|(id, frame, _)| *id != sprite.id && *frame == info.id)
                                .map(|(_, _, r)| *r)
                                .collect();
                            let found = surfaces
                                .place(info.id, w, h, auto.prefer, &taken)
                                .filter(|s| fits(*s));
                            match (state.spot, found) {
                                (None, found) => state.spot = found,
                                (Some(spot), Some(new)) if new != spot => match state.pending {
                                    Some((cand, since)) if cand == new => {
                                        if now.saturating_sub(since) >= REPLACE_AFTER {
                                            state.spot = Some(new);
                                            state.pending = None;
                                        }
                                    }
                                    _ => state.pending = Some((new, now)),
                                },
                                _ => state.pending = None,
                            }
                            spots.retain(|(id, _, _)| *id != sprite.id);
                            if let Some((x, y)) = state.spot {
                                spots.push((sprite.id, info.id, Rect::new(x, y, w, h)));
                            }
                        }
                    }
                }
                _ => {}
            }

            let mut screen = info
                .as_ref()
                .filter(|i| i.usable)
                .and_then(|i| sprite.locate(i, cursor));

            // Bounce on the edges of the view.
            if let (Some((x, y)), Some(info), Some(m)) = (screen, &info, &mut sprite.mover)
                && m.motion.bounce
            {
                let (w, h) = match &sprite.body {
                    Body::Anim(a) => (a.frames[a.cur].width(), a.frames[a.cur].height()),
                    Body::Fx(f) => (f.canvas.width(), f.canvas.height()),
                };
                let r = info.rect;
                let (mut nx, mut ny) = (x, y);
                if w <= r.w {
                    if x < r.x as i64 {
                        nx = r.x as i64;
                        m.vel.0 = m.vel.0.abs();
                    } else if x + w as i64 > r.right() as i64 {
                        nx = r.right() as i64 - w as i64;
                        m.vel.0 = -m.vel.0.abs();
                    }
                }
                if h <= r.h {
                    if y < r.y as i64 {
                        ny = r.y as i64;
                        m.vel.1 = m.vel.1.abs();
                    } else if y + h as i64 > r.bottom() as i64 {
                        ny = r.bottom() as i64 - h as i64;
                        m.vel.1 = -m.vel.1.abs();
                    }
                }
                m.off.0 += (nx - x) as f64;
                m.off.1 += (ny - y) as f64;
                screen = Some((nx, ny));
            }

            sprite.shown |= screen.is_some();
            let clip = info.map_or(sprite.clip, |i| i.rect);
            if screen != sprite.screen || (screen.is_some() && clip != sprite.clip) {
                sprite.screen = screen;
                sprite.clip = clip;
                dirty = true;
            }
        }

        if !dead.is_empty() {
            self.sprites.retain(|s| !dead.contains(&s.id));
            dirty = true;
        }
        self.rev = rev;
        self.dirty |= dirty;
        if looked {
            self.looked = now;
        }
    }

    /// When `tick` is next due; `None`: nothing changes by itself.
    pub fn next_wake(&self) -> Option<Duration> {
        let mut wake: Option<Duration> = None;
        let mut at = |t: Duration| wake = Some(wake.map_or(t, |w| w.min(t)));
        for s in self.sprites.iter().filter(|s| s.hidden.is_none()) {
            // What moves is looked at again at the next step, no sooner.
            let moving = s.mover.as_ref().is_some_and(Mover::moving);
            if moving {
                at(self.moved + MOTION_STEP);
            }
            let look = self.looked + LOOK_STEP;
            if let Some(t) = s.expires
                && !moving
            {
                at(t.max(look));
            }
            match &s.body {
                Body::Anim(a) if a.timed && s.shown && !moving => {
                    at((a.since + Duration::from_millis(a.ms[a.cur])).max(look))
                }
                Body::Anim(_) => {}
                Body::Fx(f) => at(f.next),
            }
            if matches!(s.anchor, Anchor::Auto { .. }) {
                at(s.auto.next_check.max(self.last_tick));
            }
            if s.frame.is_none() {
                at(self.last_tick + PLACE_EVERY);
            }
        }
        wake
    }
}
