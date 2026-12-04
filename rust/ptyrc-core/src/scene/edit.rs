// SPDX-License-Identifier: GPL-3.0-or-later
//! Sprites added and changed: the requests, checked.

use super::*;

impl Scene {
    fn body(
        &self,
        content: &Option<Content>,
        frames: &Option<Vec<AnimFrame>>,
        looping: LoopSpec,
    ) -> Result<Anim, SceneError> {
        match (content, frames) {
            (Some(content), None) => Ok(Anim {
                frames: vec![Canvas::from_content(content)?],
                ms: vec![0],
                cur: 0,
                since: Duration::ZERO,
                plays: None,
                timed: false,
                style: first_style(content),
                base: content.style.unwrap_or_default(),
                opaque: content.opaque,
                row_rev: Vec::new(),
            }),
            (None, Some(list)) if !list.is_empty() => Ok(Anim {
                frames: list
                    .iter()
                    .map(|f| Canvas::from_content(&f.content))
                    .collect::<Result<_, _>>()?,
                ms: list.iter().map(|f| f.ms.max(1)).collect(),
                cur: 0,
                since: Duration::ZERO,
                plays: looping.plays(),
                timed: true,
                style: first_style(&list[0].content),
                base: StyleSpec::default(),
                opaque: false,
                row_rev: Vec::new(),
            }),
            (None, Some(_)) => Err(SceneError::BadParams("frames is empty".into())),
            _ => Err(SceneError::BadParams(
                "one of content, frames, effect required".into(),
            )),
        }
    }

    fn check_sel(sel: &FrameSel) -> Result<Option<FrameId>, SceneError> {
        match sel {
            FrameSel::Id(id) => Ok(Some(*id)),
            FrameSel::Name(name) if name == "raw" => Ok(Some(RAW)),
            FrameSel::Name(name) if FRAME_NAMES.contains(&name.as_str()) => Ok(None),
            FrameSel::Name(name) => Err(SceneError::NoFrame(name.clone())),
        }
    }

    fn check_anchor(anchor: &Anchor) -> Result<(), SceneError> {
        if let Anchor::Text { text, regex, .. } = anchor {
            if text.is_empty() {
                return Err(SceneError::BadParams("anchor: text is empty".into()));
            }
            if *regex && let Err(e) = regex::Regex::new(text) {
                return Err(SceneError::BadParams(format!("anchor: {e}")));
            }
        }
        Ok(())
    }

    fn check_motion(motion: &Motion) -> Result<(), SceneError> {
        if [motion.vx, motion.vy, motion.ax, motion.ay]
            .iter()
            .all(|v| v.is_finite())
        {
            Ok(())
        } else {
            Err(SceneError::BadParams("motion: not finite".into()))
        }
    }

    /// Add a sprite. A frame name other than `raw` is resolved at the next
    /// `tick`; a frame id that does not exist keeps the sprite hidden.
    pub fn add(
        &mut self,
        owner: OwnerId,
        spec: SpriteSpec,
        now: Duration,
    ) -> Result<SpriteId, SceneError> {
        let frame = Scene::check_sel(&spec.frame)?;
        Scene::check_anchor(&spec.anchor)?;
        if let Some(motion) = &spec.motion {
            Scene::check_motion(motion)?;
        }
        let alpha = Scene::check_alpha(spec.alpha)?;
        let body = match &spec.effect {
            Some(fx) => {
                if spec.content.is_some() || spec.frames.is_some() {
                    return Err(SceneError::BadParams(
                        "effect excludes content and frames".into(),
                    ));
                }
                let make = self
                    .effects
                    .get(&fx.name)
                    .ok_or_else(|| SceneError::BadParams(format!("unknown effect: {}", fx.name)))?;
                let [w, h] = spec.size.unwrap_or([0, 0]);
                raster::check_cells(w, h, "size")?;
                let effect = make(&fx.params).map_err(SceneError::BadParams)?;
                Body::Fx(Box::new(Fx {
                    name: fx.name.clone(),
                    effect,
                    canvas: Canvas::new(w, h),
                    before: Canvas::default(),
                    size: spec.size,
                    next: now,
                    origin: None,
                    heat: None,
                }))
            }
            None => {
                let mut anim = self.body(&spec.content, &spec.frames, spec.looping)?;
                anim.since = now;
                Body::Anim(anim)
            }
        };
        let id = self.next_id;
        self.next_id += 1;
        let sprite = Sprite {
            id,
            owner,
            sel: spec.frame,
            frame,
            anchor: spec.anchor,
            body,
            layer: spec.layer.map_or(spec.blend.default_layer(), |l| l.0),
            layer_set: spec.layer.is_some(),
            blend: spec.blend.canonical(),
            panel: spec.panel.map(|c| c.0),
            alpha,
            z: spec.z,
            persist: spec.persist,
            shown: false,
            born: now,
            expires: spec.ttl_ms.map(|ms| now + Duration::from_millis(ms)),
            mover: spec.motion.map(|motion| Mover {
                motion,
                vel: (motion.vx, motion.vy),
                off: (0.0, 0.0),
                last: now,
            }),
            auto: AutoState::default(),
            text_at: None,
            screen: None,
            clip: Rect::default(),
            hidden: self.hidden.contains(&owner).then_some(now),
            rev: self.bump(),
        };
        let at = self
            .sprites
            .partition_point(|s| (s.layer, s.z, s.id) < (sprite.layer, sprite.z, sprite.id));
        self.sprites.insert(at, sprite);
        self.dirty = true;
        Ok(id)
    }

    /// Change a sprite. Nothing is applied on error.
    pub fn update(
        &mut self,
        id: SpriteId,
        patch: SpritePatch,
        now: Duration,
    ) -> Result<(), SceneError> {
        let index = self
            .sprites
            .iter()
            .position(|s| s.id == id)
            .ok_or(SceneError::NoSprite(id))?;
        let frame = patch.frame.as_ref().map(Scene::check_sel).transpose()?;
        if let Some(anchor) = &patch.anchor {
            Scene::check_anchor(anchor)?;
        }
        if let Some(motion) = &patch.motion {
            Scene::check_motion(motion)?;
        }
        let alpha = patch
            .alpha
            .map(|a| Scene::check_alpha(Some(a)))
            .transpose()?;
        if patch.effect.is_some() && (patch.content.is_some() || patch.frames.is_some()) {
            return Err(SceneError::BadParams(
                "effect excludes content and frames".into(),
            ));
        }
        // An effect of the same name is tuned: it keeps its state.
        // Another one, or an effect in place of a content, starts.
        let started = self.start_effect(index, &patch, now)?;
        let rows = match &patch.rows {
            Some(rows) => Some(self.grid_rows(index, rows, &patch)?),
            None => None,
        };
        let only_rows = only_rows(&patch);
        let rev = self.bump();
        let body = if patch.content.is_some() || patch.frames.is_some() {
            let looping = patch.looping.unwrap_or_default();
            let mut anim = self.body(&patch.content, &patch.frames, looping)?;
            anim.since = now;
            Some(anim)
        } else {
            None
        };
        let sprite = &mut self.sprites[index];
        if !only_rows {
            sprite.rev = rev;
        }
        if let Some((name, effect)) = started {
            let size = match &sprite.body {
                Body::Fx(old) => old.size,
                Body::Anim(_) => None,
            };
            let [w, h] = size.unwrap_or([0, 0]);
            sprite.body = Body::Fx(Box::new(Fx {
                name,
                effect,
                canvas: Canvas::new(w, h),
                before: Canvas::default(),
                size,
                next: now,
                origin: None,
                heat: None,
            }));
            sprite.shown = false;
            sprite.born = now;
        }
        if let (Some(frame), Some(sel)) = (frame, patch.frame) {
            sprite.frame = frame;
            sprite.sel = sel;
            sprite.auto = AutoState::default();
            sprite.text_at = None;
        }
        if let Some(anchor) = patch.anchor {
            if anchor != sprite.anchor {
                sprite.auto = AutoState::default();
                sprite.text_at = None;
            }
            sprite.anchor = anchor;
        }
        if let (Some((all, rows)), Body::Anim(anim)) = (rows, &mut sprite.body) {
            let canvas = &mut anim.frames[0];
            anim.row_rev.resize(canvas.height() as usize, 0);
            for (y, at) in rows {
                canvas.grid_row(y, &all[at], &anim.base, anim.opaque);
                anim.row_rev[y as usize] = rev;
            }
        }
        match (body, &mut sprite.body) {
            (Some(anim), _) => sprite.body = Body::Anim(anim),
            (None, Body::Anim(anim)) => {
                if let Some(looping) = patch.looping {
                    anim.plays = looping.plays();
                }
            }
            _ => {}
        }
        let mut order = false;
        if let Some(blend) = patch.blend {
            sprite.blend = blend.canonical();
            if !sprite.layer_set && patch.layer.is_none() {
                order |= sprite.layer != blend.default_layer();
                sprite.layer = blend.default_layer();
            }
        }
        if let Some(layer) = patch.layer {
            order |= sprite.layer != layer.0;
            sprite.layer = layer.0;
            sprite.layer_set = true;
        }
        if let Some(panel) = patch.panel {
            sprite.panel = Some(panel.0);
        }
        if let Some(alpha) = alpha {
            sprite.alpha = alpha;
        }
        if let Some(persist) = patch.persist {
            sprite.persist = persist;
        }
        if let Some(ms) = patch.ttl_ms {
            sprite.expires = Some(now + Duration::from_millis(ms));
        }
        if let Some(motion) = patch.motion {
            let off = sprite.mover.as_ref().map(|m| m.off).unwrap_or((0.0, 0.0));
            sprite.mover = Some(Mover {
                motion,
                vel: (motion.vx, motion.vy),
                off,
                last: now,
            });
        }
        if let Some(z) = patch.z {
            order |= z != sprite.z;
            sprite.z = z;
        }
        if order {
            self.sprites.sort_by_key(|s| (s.layer, s.z, s.id));
        }
        self.dirty = true;
        Ok(())
    }

    /// `rows` of a patch, decoded and checked: the sprite shows one
    /// content, the patch replaces nothing else it shows, each row is in
    /// it and no wider.
    fn grid_rows(
        &self,
        index: usize,
        rows: &BTreeMap<u16, String>,
        patch: &SpritePatch,
    ) -> Result<GridRows, SceneError> {
        let bad = |what: &str| Err(SceneError::BadParams(format!("rows: {what}")));
        if patch.content.is_some() || patch.frames.is_some() || patch.effect.is_some() {
            return bad("excludes content, frames and effect");
        }
        let canvas = match &self.sprites[index].body {
            Body::Anim(anim) if !anim.timed && anim.frames.len() == 1 => &anim.frames[0],
            _ => return bad("the sprite shows no content"),
        };
        // All the rows in one buffer, each decoded in one reused.
        let mut all = Vec::with_capacity(rows.len() * canvas.width() as usize * grid::CELL);
        let mut out = Vec::with_capacity(rows.len());
        let mut cells = Vec::new();
        for (&y, text) in rows {
            if y >= canvas.height() {
                return bad(&format!("{y}: past the last row"));
            }
            grid::decode_row(text, &mut cells)?;
            if cells.len() / grid::CELL > canvas.width() as usize {
                return bad(&format!("{y}: wider than the content"));
            }
            out.push((y, all.len()..all.len() + cells.len()));
            all.extend_from_slice(&cells);
        }
        Ok((all, out))
    }

    /// Tunes the effect of a sprite of the same name, or makes the one
    /// that replaces it.
    fn start_effect(
        &mut self,
        index: usize,
        patch: &SpritePatch,
        now: Duration,
    ) -> Result<Option<Started>, SceneError> {
        let mut started = None;
        if let Some(fx) = &patch.effect {
            match &mut self.sprites[index].body {
                Body::Fx(old) if old.name == fx.name => {
                    old.effect.tune(&fx.params).map_err(SceneError::BadParams)?;
                    old.next = now;
                }
                _ => {
                    let make = self.effects.get(&fx.name).ok_or_else(|| {
                        SceneError::BadParams(format!("unknown effect: {}", fx.name))
                    })?;
                    started = Some((
                        fx.name.clone(),
                        make(&fx.params).map_err(SceneError::BadParams)?,
                    ));
                }
            }
        }
        Ok(started)
    }
}

/// An effect a patch starts: its name and the effect.
type Started = (String, Box<dyn Effect>);

/// Whether a patch changes the rows of a grid and nothing else.
fn only_rows(patch: &SpritePatch) -> bool {
    // Exhaustive: a new member is either a change of what the sprite
    // draws or said not to be.
    let SpritePatch {
        frame: f0,
        anchor: f1,
        content: f2,
        frames: f3,
        looping: f4,
        effect: f5,
        layer: f6,
        blend: f7,
        panel: f8,
        alpha: f9,
        z: f10,
        ttl_ms: f11,
        persist: f12,
        motion: f13,
        rows: _,
    } = patch;
    f0.is_none()
        && f1.is_none()
        && f2.is_none()
        && f3.is_none()
        && f4.is_none()
        && f5.is_none()
        && f6.is_none()
        && f7.is_none()
        && f8.is_none()
        && f9.is_none()
        && f10.is_none()
        && f11.is_none()
        && f12.is_none()
        && f13.is_none()
}
